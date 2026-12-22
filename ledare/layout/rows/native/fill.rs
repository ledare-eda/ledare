// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A frame's `exclude_fill` groups: which one names each passive row, and
//! the refusal of one whose fill exclusion is past the PDK's area limit as
//! placed.

use std::collections::BTreeMap;

use devices::Rect;
use placed::{Apart, Gap};

use super::{FillGroup, Given, Native, Placing, refused, um2};
use crate::declarations::{CellRow, located};
use crate::instances::Named;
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
    rows: &[Native],
    stated: &[Gap],
    beyond: &[Apart],
    placed: &[Stacked],
    offsets: &[i64],
    instance_rows: &[Named<'_>],
) -> Placing<()> {
    let rules = &given.tech.pdk().layout;
    let exclusion = rules.fill_exclusion.as_str();
    let Some(limit) = rules.fill_exclusion_limit.as_option() else {
        return Ok(());
    };
    if exclusion.is_empty() || given.fill_groups.is_empty() {
        return Ok(());
    }
    let most = i128::from(limit.area_nm2);
    let allowed = um2(most);
    let rule = limit.rule.as_str();
    let stated_layer = rules.stated_fill_exclusions.first().map(String::as_str);

    struct CellFill {
        instance: String,
        stated: Vec<Rect>,
        ndmy: Vec<Rect>,
    }

    enum RowPlaced {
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

    let n = rows.len();
    let row_placed: Vec<RowPlaced> = (0..n)
        .map(|k| {
            let bottom_up = n - 1 - k;
            match &rows[k] {
                Native::Instances(_) => {
                    let name = rows[k].name();
                    let dy = offsets[bottom_up];
                    let drawn = &instance_rows
                        .iter()
                        .find(|r| r.name == name)
                        .expect("a row of cells as placed")
                        .drawn;
                    let cells = drawn
                        .cells
                        .iter()
                        .map(|cell| {
                            let mut stated = Vec::new();
                            let mut ndmy = Vec::new();
                            for shape in &cell.shapes {
                                if stated_layer == Some(shape.layer.as_str()) {
                                    stated.push(shape.rect.moved(0, dy));
                                }
                                if shape.layer == exclusion {
                                    ndmy.push(shape.rect.moved(0, dy));
                                }
                            }
                            CellFill {
                                instance: cell.instance.clone(),
                                stated,
                                ndmy,
                            }
                        })
                        .collect();
                    RowPlaced::Cells { name, cells }
                }
                Native::Cell(CellRow::Transistors(_)) => RowPlaced::Transistor,
                _ => match &placed[bottom_up] {
                    Stacked::Drawing(d) => RowPlaced::Passive {
                        name: rows[k].name(),
                        passives: rows[k].passives().unwrap_or_default(),
                        bound: Rect::bounding(d.shapes.iter().map(|s| s.rect)),
                        ndmy: d
                            .shapes
                            .iter()
                            .filter(|s| s.layer == exclusion)
                            .map(|s| s.rect)
                            .collect(),
                    },
                    Stacked::Row(_) | Stacked::Cells(_) => RowPlaced::Other,
                },
            }
        })
        .collect();

    // Gaps (top-to-bottom, index `k` between `rows[k]` and `rows[k + 1]`)
    // spanned by a `beyond` bound: a free gap here can shrink in lowering as
    // another gap in the same bound widens (`lowered_rows::floors`).
    let mut bounded = vec![false; n.saturating_sub(1)];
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

    let is_transistor = |k: usize| matches!(row_placed[k], RowPlaced::Transistor);
    let runs = |gap_allows: &dyn Fn(usize) -> bool| -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let mut start: Option<usize> = None;
        for k in 0..n {
            if is_transistor(k) {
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
            found.push((lo, n - 1));
        }
        found
    };
    let pinned_runs = runs(&|gap| matches!(stated[gap], Gap::Pinned(_)));
    let non_shrinking_runs = runs(&|gap| matches!(stated[gap], Gap::Pinned(_)) || !bounded[gap]);

    let refuse_piece = |group: &FillGroup,
                        statement_rows: &[&str],
                        piece_rows: &[&str],
                        piece_cells: &[&str],
                        is_passive_or_mixed: bool,
                        piece: &[Rect],
                        total: Option<i128>| {
        let bbox = Rect::bounding(piece.iter().copied()).expect("a piece has a shape");
        let code = fill_group_code(group, statement_rows);
        let subset_rows = if statement_rows.len() > 1
            && !piece_rows.is_empty()
            && piece_rows.len() < statement_rows.len()
        {
            Some(if piece_rows.len() == 1 {
                format!("row {}", piece_rows[0])
            } else {
                format!("rows {}", piece_rows.join(", "))
            })
        } else {
            None
        };
        let cells_label = (!piece_cells.is_empty()).then(|| {
            if piece_cells.len() == 1 {
                format!("cell {}", piece_cells[0])
            } else {
                format!("cells {}", piece_cells.join(", "))
            }
        });
        let detail = match (subset_rows, cells_label) {
            (Some(rows_label), Some(cells_label)) => format!(" ({rows_label}: {cells_label})"),
            (Some(rows_label), None) => format!(" ({rows_label})"),
            (None, Some(cells_label)) => format!(" ({cells_label})"),
            (None, None) => String::new(),
        };
        let offending_rows = if piece_rows.is_empty() {
            statement_rows.len()
        } else {
            piece_rows.len()
        };
        let remedy = if offending_rows > 1 {
            "split the exclusion across smaller groups of rows or leave rows ungrouped"
        } else if is_passive_or_mixed && piece_cells.is_empty() {
            "leave the row ungrouped or split it into smaller rows"
        } else {
            "leave the row ungrouped or split its cells across separate rows"
        };
        let total_words = total.map_or_else(|| "an area past 128 bits of nm^2".to_string(), um2);
        refused(format!(
            "{code}{detail}: {exclusion} at {bbox}, one merged fill exclusion as placed, is \
             {total_words}, past the {allowed} that {rule} allows: {remedy}",
        ))
    };

    for (group_idx, group) in given.fill_groups.iter().enumerate() {
        if group.instances.is_empty() && group.rows.is_empty() {
            continue;
        }
        let mut statement_rows: Vec<&str> = Vec::new();
        let mut is_passive_or_mixed = !group.rows.is_empty();
        for rp in &row_placed {
            match rp {
                RowPlaced::Cells { name, cells } => {
                    if cells.iter().any(|c| group.instances.contains(&c.instance))
                        && !statement_rows.contains(&name.as_str())
                    {
                        statement_rows.push(name.as_str());
                    }
                }
                RowPlaced::Passive { name, passives, .. } => {
                    let matched_passive = passives.iter().any(|d| group.instances.contains(d));
                    if matched_passive {
                        is_passive_or_mixed = true;
                    }
                    if (group.rows.contains(name) || matched_passive)
                        && !statement_rows.contains(&name.as_str())
                    {
                        statement_rows.push(name.as_str());
                    }
                }
                RowPlaced::Transistor | RowPlaced::Other => {}
            }
        }
        if !is_passive_or_mixed {
            if stated_layer.is_none() {
                continue;
            }
            for &(lo, hi) in &pinned_runs {
                let mut run_areas: Vec<(usize, Rect)> = Vec::new();
                let mut cell_areas: Vec<(&str, &str, Rect)> = Vec::new();
                for rp in &row_placed[lo..=hi] {
                    if let RowPlaced::Cells { name, cells } = rp {
                        for cell in cells {
                            if !group.instances.contains(&cell.instance) {
                                continue;
                            }
                            for &rect in &cell.stated {
                                run_areas.push((group_idx, rect));
                                cell_areas.push((name.as_str(), cell.instance.as_str(), rect));
                            }
                        }
                    }
                }
                if run_areas.len() < 2 {
                    continue;
                }
                let run_bridges: Vec<Rect> = placed::cell_rules::bridges(given.tech, &run_areas)
                    .into_iter()
                    .map(|(_, rect)| rect)
                    .collect();
                if run_bridges.is_empty() {
                    continue;
                }
                let bridge_count = run_bridges.len();
                let mut all_rects = run_bridges;
                for rp in &row_placed[lo..=hi] {
                    match rp {
                        RowPlaced::Cells { cells, .. } => {
                            for cell in cells {
                                all_rects.extend_from_slice(&cell.ndmy);
                            }
                        }
                        RowPlaced::Passive { ndmy, .. } => all_rects.extend_from_slice(ndmy),
                        RowPlaced::Transistor | RowPlaced::Other => {}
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
                    let piece: Vec<Rect> = indices.iter().map(|&i| all_rects[i]).collect();
                    let total = geometry::union_area(&piece);
                    if !total.is_some_and(|a| a <= most) {
                        let mut piece_rows: Vec<&str> = Vec::new();
                        let mut piece_cells: Vec<&str> = Vec::new();
                        for &(row_name, inst_name, rect) in &cell_areas {
                            if piece.iter().any(|p| p.meets(&rect)) {
                                if !piece_rows.contains(&row_name) {
                                    piece_rows.push(row_name);
                                }
                                if !piece_cells.contains(&inst_name) {
                                    piece_cells.push(inst_name);
                                }
                            }
                        }
                        return refuse_piece(
                            group,
                            &statement_rows,
                            &piece_rows,
                            &piece_cells,
                            false,
                            &piece,
                            total,
                        );
                    }
                }
            }
        } else {
            for &(lo, hi) in &non_shrinking_runs {
                let mut contributors: Vec<Rect> = Vec::new();
                let mut cell_ndmy: Vec<Rect> = Vec::new();
                let mut piece_rows: Vec<&str> = Vec::new();
                let mut piece_cells: Vec<&str> = Vec::new();
                for rp in &row_placed[lo..=hi] {
                    match rp {
                        RowPlaced::Passive {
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
                                if !piece_rows.contains(&name.as_str()) {
                                    piece_rows.push(name.as_str());
                                }
                            }
                        }
                        RowPlaced::Cells { name, cells } => {
                            if stated_layer.is_none() {
                                continue;
                            }
                            for cell in cells {
                                if !group.instances.contains(&cell.instance)
                                    || cell.stated.is_empty()
                                {
                                    continue;
                                }
                                contributors.extend_from_slice(&cell.stated);
                                if !piece_rows.contains(&name.as_str()) {
                                    piece_rows.push(name.as_str());
                                }
                                if !piece_cells.contains(&cell.instance.as_str()) {
                                    piece_cells.push(cell.instance.as_str());
                                }
                                cell_ndmy.extend_from_slice(&cell.ndmy);
                            }
                        }
                        RowPlaced::Transistor | RowPlaced::Other => {}
                    }
                }
                let Some(area) = Rect::bounding(contributors) else {
                    continue;
                };
                let mut all_rects = Vec::with_capacity(1 + cell_ndmy.len());
                all_rects.push(area);
                all_rects.extend(cell_ndmy);
                let roots = placed::cell_rules::pieces(&all_rects);
                let root = roots[0];
                let piece: Vec<Rect> = all_rects
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| roots[*i] == root)
                    .map(|(_, &r)| r)
                    .collect();
                let total = geometry::union_area(&piece);
                if !total.is_some_and(|a| a <= most) {
                    return refuse_piece(
                        group,
                        &statement_rows,
                        &piece_rows,
                        &piece_cells,
                        true,
                        &piece,
                        total,
                    );
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "fill_tests.rs"]
mod tests;
