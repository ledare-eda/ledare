// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A frame's `exclude_fill` groups: which one names each passive row, and
//! the refusal of one whose fill exclusion is past the PDK's area limit as
//! placed.

use std::collections::BTreeMap;

use devices::Rect;
use placed::{Apart, Gap};
use tech::Tech;

use super::prepare::PreparedFrame;
use super::stacked::StackedRows;
use super::{FillGroup, Given, Native, Placing, refused, um2};
use crate::declarations::{CellRow, located};
use crate::instances as cells;
use crate::stacking::Stacked;
use crate::text::Value;

/// For each of `rows`, bottom up, the `exclude_fill` that names it, where
/// it is a passive row that one names (`Given::fill_groups`, by its row's
/// name in `FillGroup.rows`, falling back to legacy passive device names in
/// `FillGroup.instances` so saved declarations match drawing replay): two rows
/// of one, neighbours or not, keep no space between their fill exclusions,
/// which the layout merges over what stands between them
/// (`stacking::native_offsets_abutting`).
pub(super) fn fill_groups(given: &Given<'_>, rows: &[Native]) -> Vec<Option<usize>> {
    let group = |row: &Native| -> Option<usize> {
        let passives = row.passives()?;
        let name = match row.name_value() {
            Value::Str(name) => Some(name),
            _ => None,
        };
        if let Some(name) = name.as_deref()
            && let Some(idx) = given
                .fill_groups
                .iter()
                .position(|g| g.rows.iter().any(|r| r == name))
        {
            return Some(idx);
        }
        given
            .fill_groups
            .iter()
            .position(|g| passives.iter().any(|p| g.instances.iter().any(|i| i == p)))
    };
    rows.iter().rev().map(group).collect()
}

/// Format a `FillGroup`'s statement header (`exclude_fill(...)`) using the row
/// names that authored it (falling back to raw members if none matched), after
/// its source where it has one.
fn fill_group_code(group: &FillGroup, statement_rows: &[&str]) -> String {
    let names: Vec<String> = if !statement_rows.is_empty() {
        statement_rows.iter().map(|r| (*r).to_string()).collect()
    } else {
        (group.instances.iter())
            .chain(&group.rows)
            .map(|m| format!("\"{m}\""))
            .collect()
    };
    located(
        &group.source,
        &format!("exclude_fill({})", names.join(", ")),
    )
}

/// Refuse an `exclude_fill` group whose merged fill exclusion already exceeds
/// the PDK's area limit (`LayoutRules.fill_exclusion_limit`) as placed, before
/// lowering runs.
///
/// Checks only subsets whose merged area is a sound lower bound on what
/// `finish` (`fill_exclusion::oversized`) will measure:
/// - for a blocks-only group, each maximal contiguous run of non-transistor
///   rows joined only by pinned gaps (`Gap::Pinned`) keeps fixed relative cell
///   positions through lowering, so any bridge cluster formed by
///   `placed::cell_rules::bridges` within such a run, unioned with connected
///   `fill_exclusion` shapes in the run, can only stay the same or grow;
/// - for a group naming any passive row (or legacy passive device), `finish`
///   draws one bounding box over its named passive rows' drawn bounds and
///   named blocks' stated areas; within each maximal contiguous run of
///   non-transistor rows whose consecutive gaps are either pinned or outside
///   every `beyond` bound (which lowering may not shrink via gap trading,
///   `row_gaps::floor`), that run's contributor bounding box (unioned with
///   connected `fill_exclusion` shapes of its contributing cells) can only
///   stay the same or grow.
///
/// Cross-row merges across free gaps, spans across tradable `beyond` or
/// transistor-intervening gaps, gaps widened by lowering, and ungrouped shapes
/// are left to `finish` as the complete backstop.
pub(super) fn check_fill_exclusion_limit(
    given: &Given<'_>,
    prepared: &PreparedFrame<'_>,
    stacked: &StackedRows<'_>,
    beyond: &[Apart],
) -> Placing<()> {
    let Some(limit) = FillLimit::of(given.tech) else {
        return Ok(());
    };
    if given.fill_groups.is_empty() {
        return Ok(());
    }
    let rows = limit.fills(prepared, stacked);
    let bounded = bounded_gaps(prepared.rows, beyond);
    let pinned = |gap: usize| matches!(prepared.stated[gap], Gap::Pinned(_));
    let pinned_runs = runs(&rows, &pinned);
    let non_shrinking_runs = runs(&rows, &|gap| pinned(gap) || !bounded[gap]);
    for (k, group) in given.fill_groups.iter().enumerate() {
        if group.instances.is_empty() && group.rows.is_empty() {
            continue;
        }
        let statement = Statement::of(group, &rows);
        if statement.boxed {
            for &(lo, hi) in &non_shrinking_runs {
                limit.check_box(&statement, &rows[lo..=hi])?;
            }
        } else if limit.stated.is_some() {
            for &(lo, hi) in &pinned_runs {
                limit.check_bridges(&statement, k, &rows[lo..=hi])?;
            }
        }
    }
    Ok(())
}

/// A cell's stated areas and its fill exclusions, where its row stands.
struct CellFill {
    instance: String,
    stated: Vec<Rect>,
    ndmy: Vec<Rect>,
}

/// What a placed row brings to a merged fill exclusion: a row of cells its
/// cells' areas, a passive row its drawn bound and its fill exclusions. A row
/// of transistors ends a run of rows.
enum RowFill {
    Cells {
        name: String,
        cells: Vec<CellFill>,
    },
    Passive {
        name: String,
        passives: Vec<String>,
        bound: Option<Rect>,
        ndmy: Vec<Rect>,
    },
    Transistor,
    Other,
}

/// Of each gap of `rows` (top to bottom, gap `k` between `rows[k]` and
/// `rows[k + 1]`), whether a bound of `beyond` spans it: a free gap here can
/// shrink in lowering as another gap in the same bound widens
/// (`lowered_rows::floors`).
fn bounded_gaps(rows: &[Native], beyond: &[Apart]) -> Vec<bool> {
    let mut bounded = vec![false; rows.len().saturating_sub(1)];
    for apart in beyond {
        if let (Some(u), Some(l)) = (
            rows.iter().position(|r| r.name() == apart.upper),
            rows.iter().position(|r| r.name() == apart.lower),
        ) {
            for flag in &mut bounded[u.min(l)..u.max(l)] {
                *flag = true;
            }
        }
    }
    bounded
}

/// The maximal contiguous runs of `rows` that hold no row of transistors and
/// whose every gap `gap_allows`, each its first and its last row.
fn runs(rows: &[RowFill], gap_allows: &dyn Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start: Option<usize> = None;
    for (k, row) in rows.iter().enumerate() {
        if matches!(row, RowFill::Transistor) {
            if let Some(lo) = start.take() {
                found.push((lo, k - 1));
            }
            continue;
        }
        if let Some(lo) = start {
            if !gap_allows(k - 1) {
                found.push((lo, k - 1));
                start = Some(k);
            }
        } else {
            start = Some(k);
        }
    }
    if let Some(lo) = start {
        found.push((lo, rows.len() - 1));
    }
    found
}

/// Adds `name` to `names`, once.
fn note<'n>(names: &mut Vec<&'n str>, name: &'n str) {
    if !names.contains(&name) {
        names.push(name);
    }
}

/// An `exclude_fill` statement as the frame's rows hold its members: its
/// group, the rows that hold any, top to bottom, and whether it draws one box
/// over them all, as it does where it names a passive row or device.
struct Statement<'s> {
    group: &'s FillGroup,
    rows: Vec<&'s str>,
    boxed: bool,
}

impl<'s> Statement<'s> {
    fn of(group: &'s FillGroup, rows: &'s [RowFill]) -> Statement<'s> {
        let mut found = Statement {
            group,
            rows: Vec::new(),
            boxed: !group.rows.is_empty(),
        };
        for row in rows {
            match row {
                RowFill::Cells { name, cells } => {
                    if cells.iter().any(|c| group.instances.contains(&c.instance)) {
                        note(&mut found.rows, name);
                    }
                }
                RowFill::Passive { name, passives, .. } => {
                    let matched_passive = passives.iter().any(|d| group.instances.contains(d));
                    if matched_passive {
                        found.boxed = true;
                    }
                    if group.rows.contains(name) || matched_passive {
                        note(&mut found.rows, name);
                    }
                }
                RowFill::Transistor | RowFill::Other => {}
            }
        }
        found
    }
}

/// One merged fill exclusion of a statement's: the shapes that merge into
/// it, and the rows and the cells of the statement that it covers.
struct Piece<'p> {
    shapes: Vec<Rect>,
    rows: Vec<&'p str>,
    cells: Vec<&'p str>,
}

/// The PDK's area limit on a merged fill exclusion, with the layers that
/// make one.
struct FillLimit<'t> {
    tech: &'t Tech,
    /// The fill exclusion's layer.
    exclusion: &'t str,
    /// The layer of the areas that cells state for their fill exclusion.
    stated: Option<&'t str>,
    most: i128,
    rule: &'t str,
}

impl<'t> FillLimit<'t> {
    /// The PDK's; None where it has no limit or no fill exclusion.
    fn of(tech: &'t Tech) -> Option<FillLimit<'t>> {
        let rules = &tech.pdk().layout;
        let limit = rules.fill_exclusion_limit.as_option()?;
        if rules.fill_exclusion.is_empty() {
            return None;
        }
        Some(FillLimit {
            tech,
            exclusion: rules.fill_exclusion.as_str(),
            stated: rules.stated_fill_exclusions.first().map(String::as_str),
            most: i128::from(limit.area_nm2),
            rule: limit.rule.as_str(),
        })
    }

    /// What each of the frame's rows brings, top to bottom, where it stands.
    fn fills(&self, prepared: &PreparedFrame<'_>, stacked: &StackedRows<'_>) -> Vec<RowFill> {
        let n = prepared.rows.len();
        (prepared.rows.iter().enumerate())
            .map(|(k, row)| {
                let bottom_up = n - 1 - k;
                match row {
                    Native::Instances(_) => {
                        let name = row.name();
                        let dy = stacked.offsets[bottom_up];
                        let drawn = &prepared.row_of_cells(&name).drawn;
                        let cells = (drawn.cells.iter())
                            .map(|cell| self.cell_fill(cell, dy))
                            .collect();
                        RowFill::Cells { name, cells }
                    }
                    Native::Cell(CellRow::Transistors(_)) => RowFill::Transistor,
                    _ => match &stacked.placed[bottom_up] {
                        Stacked::Drawing(d) => RowFill::Passive {
                            name: row.name(),
                            passives: row.passives().unwrap_or_default(),
                            bound: Rect::bounding(d.shapes.iter().map(|s| s.rect)),
                            ndmy: d
                                .shapes
                                .iter()
                                .filter(|s| s.layer == self.exclusion)
                                .map(|s| s.rect)
                                .collect(),
                        },
                        Stacked::Row(_) | Stacked::Cells(_) => RowFill::Other,
                    },
                }
            })
            .collect()
    }

    /// What `cell` brings, its row moved up by `dy`.
    fn cell_fill(&self, cell: &cells::Placed, dy: i64) -> CellFill {
        let mut stated = Vec::new();
        let mut ndmy = Vec::new();
        for shape in &cell.shapes {
            if self.stated == Some(shape.layer.as_str()) {
                stated.push(shape.rect.moved(0, dy));
            }
            if shape.layer == self.exclusion {
                ndmy.push(shape.rect.moved(0, dy));
            }
        }
        CellFill {
            instance: cell.instance.clone(),
            stated,
            ndmy,
        }
    }

    /// The area of `piece` in words where it is past the limit; None where it
    /// isn't.
    fn past(&self, piece: &[Rect]) -> Option<String> {
        match geometry::union_area(piece) {
            Some(area) if area <= self.most => None,
            Some(area) => Some(um2(area)),
            None => Some("an area past 128 bits of nm^2".to_string()),
        }
    }

    /// Refuse a blocks-only `statement`, the frame's `index`th group, where
    /// the bridges that it draws between its cells' stated areas in `run`,
    /// rows across pinned gaps alone, merge into a fill exclusion past the
    /// limit.
    fn check_bridges(
        &self,
        statement: &Statement<'_>,
        index: usize,
        run: &[RowFill],
    ) -> Placing<()> {
        let mut run_areas: Vec<(usize, Rect)> = Vec::new();
        let mut cell_areas: Vec<(&str, &str, Rect)> = Vec::new();
        for row in run {
            if let RowFill::Cells { name, cells } = row {
                for cell in cells {
                    if !statement.group.instances.contains(&cell.instance) {
                        continue;
                    }
                    for &rect in &cell.stated {
                        run_areas.push((index, rect));
                        cell_areas.push((name.as_str(), cell.instance.as_str(), rect));
                    }
                }
            }
        }
        if run_areas.len() < 2 {
            return Ok(());
        }
        let run_bridges: Vec<Rect> = placed::cell_rules::bridges(self.tech, &run_areas)
            .into_iter()
            .map(|(_, rect)| rect)
            .collect();
        if run_bridges.is_empty() {
            return Ok(());
        }
        let bridge_count = run_bridges.len();
        let mut all_rects = run_bridges;
        for row in run {
            match row {
                RowFill::Cells { cells, .. } => {
                    for cell in cells {
                        all_rects.extend_from_slice(&cell.ndmy);
                    }
                }
                RowFill::Passive { ndmy, .. } => all_rects.extend_from_slice(ndmy),
                RowFill::Transistor | RowFill::Other => {}
            }
        }
        let roots = placed::cell_rules::pieces(&all_rects);
        let mut by_root: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, &root) in roots.iter().enumerate() {
            by_root.entry(root).or_default().push(i);
        }
        let mut components: Vec<Vec<usize>> = by_root.into_values().collect();
        components.sort_by_key(|c| c[0]);
        for indices in components {
            if indices[0] >= bridge_count {
                continue;
            }
            let shapes: Vec<Rect> = indices.iter().map(|&i| all_rects[i]).collect();
            let Some(area) = self.past(&shapes) else {
                continue;
            };
            let mut piece = Piece {
                shapes,
                rows: Vec::new(),
                cells: Vec::new(),
            };
            for &(row_name, inst_name, rect) in &cell_areas {
                if piece.shapes.iter().any(|p| p.meets(&rect)) {
                    note(&mut piece.rows, row_name);
                    note(&mut piece.cells, inst_name);
                }
            }
            return self.refuse(statement, &piece, &area);
        }
        Ok(())
    }

    /// Refuse a `statement` that names a passive row where the box that it
    /// draws over its members in `run`, rows whose gaps no lowering shrinks,
    /// is past the limit, merged with the fill exclusions of its cells that
    /// it meets.
    fn check_box(&self, statement: &Statement<'_>, run: &[RowFill]) -> Placing<()> {
        let group = statement.group;
        let mut contributors: Vec<Rect> = Vec::new();
        let mut cell_ndmy: Vec<Rect> = Vec::new();
        let mut piece = Piece {
            shapes: Vec::new(),
            rows: Vec::new(),
            cells: Vec::new(),
        };
        for row in run {
            match row {
                RowFill::Passive {
                    name,
                    passives,
                    bound,
                    ..
                } => {
                    if (group.rows.contains(name)
                        || passives.iter().any(|d| group.instances.contains(d)))
                        && let Some(bound) = bound
                    {
                        contributors.push(*bound);
                        note(&mut piece.rows, name);
                    }
                }
                RowFill::Cells { name, cells } => {
                    if self.stated.is_none() {
                        continue;
                    }
                    for cell in cells {
                        if !group.instances.contains(&cell.instance) || cell.stated.is_empty() {
                            continue;
                        }
                        contributors.extend_from_slice(&cell.stated);
                        note(&mut piece.rows, name);
                        note(&mut piece.cells, &cell.instance);
                        cell_ndmy.extend_from_slice(&cell.ndmy);
                    }
                }
                RowFill::Transistor | RowFill::Other => {}
            }
        }
        let Some(area) = Rect::bounding(contributors) else {
            return Ok(());
        };
        let mut all_rects = Vec::with_capacity(1 + cell_ndmy.len());
        all_rects.push(area);
        all_rects.extend(cell_ndmy);
        let roots = placed::cell_rules::pieces(&all_rects);
        let root = roots[0];
        piece.shapes = all_rects
            .iter()
            .enumerate()
            .filter(|(i, _)| roots[*i] == root)
            .map(|(_, &r)| r)
            .collect();
        match self.past(&piece.shapes) {
            Some(area) => self.refuse(statement, &piece, &area),
            None => Ok(()),
        }
    }

    /// Refuse `statement` for its `piece`, whose `area`, in words, is past
    /// the limit, naming the rows and cells that it covers where these are
    /// some of the statement's, and what to leave out.
    fn refuse(&self, statement: &Statement<'_>, piece: &Piece<'_>, area: &str) -> Placing<()> {
        let bbox = Rect::bounding(piece.shapes.iter().copied()).expect("a piece has a shape");
        let code = fill_group_code(statement.group, &statement.rows);
        let subset_rows = if statement.rows.len() > 1
            && !piece.rows.is_empty()
            && piece.rows.len() < statement.rows.len()
        {
            Some(if piece.rows.len() == 1 {
                format!("row {}", piece.rows[0])
            } else {
                format!("rows {}", piece.rows.join(", "))
            })
        } else {
            None
        };
        let cells_label = (!piece.cells.is_empty()).then(|| {
            if piece.cells.len() == 1 {
                format!("cell {}", piece.cells[0])
            } else {
                format!("cells {}", piece.cells.join(", "))
            }
        });
        let detail = match (subset_rows, cells_label) {
            (Some(rows_label), Some(cells_label)) => format!(" ({rows_label}: {cells_label})"),
            (Some(rows_label), None) => format!(" ({rows_label})"),
            (None, Some(cells_label)) => format!(" ({cells_label})"),
            (None, None) => String::new(),
        };
        let offending_rows = if piece.rows.is_empty() {
            statement.rows.len()
        } else {
            piece.rows.len()
        };
        let remedy = if offending_rows > 1 {
            "split the exclusion across smaller groups of rows or leave rows ungrouped"
        } else if statement.boxed && piece.cells.is_empty() {
            "leave the row ungrouped or split it into smaller rows"
        } else {
            "leave the row ungrouped or split its cells across separate rows"
        };
        refused(format!(
            "{code}{detail}: {} at {bbox}, one merged fill exclusion as placed, is \
             {area}, past the {} that {} allows: {remedy}",
            self.exclusion,
            um2(self.most),
            self.rule
        ))
    }
}

#[cfg(test)]
#[path = "fill_tests.rs"]
mod tests;
