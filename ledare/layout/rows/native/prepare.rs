// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A frame prepared: its declarations checked, its passive rows and its rows
//! of cells drawn, each in its own coordinates, and its rows of transistors
//! and taps planned, before any row is stacked.

use std::collections::BTreeSet;

use devices::mos;
use devices::passives::Drawing;
use ledare_literals::quoted;
use placed::Gap;
use tech::Tech;

use super::images::check_images;
use super::meets::neighbours;
use super::mixed::MixedFrame;
use super::passive_rows::{
    capacitor_row, diode_row, resistor_image_partners, resistor_row, units_counted, units_row,
};
use super::records::spacing_shapes;
use super::tap_rows::holes;
use super::{Failure, Given, Native, Placing, StatedGap, cell_name, refused, wrong_gap};
use crate::checking;
use crate::declarations::{CapacitorUnits, CellRow, LineUp, Meet, RowImage, located};
use crate::instances::{self as cells, Named};
use crate::planning::{self, MosRow};
use crate::text::Value;
use crate::{Error, mirroring};

/// A frame whose declarations have been validated and whose transistor and
/// tap rows have been planned, ready for width checking and drawing.
pub(super) struct PreparedFrame<'r> {
    pub(super) rows: &'r [Native],
    pub(super) cells: Vec<&'r CellRow>,
    pub(super) passive: Vec<&'r Native>,
    pub(super) rising: BTreeSet<usize>,
    pub(super) words: Vec<(String, String)>,
    pub(super) rail_widths: Vec<(String, i64)>,
    pub(super) actual: Vec<i64>,
    pub(super) replay: bool,
    pub(super) stated_words: Vec<String>,
    pub(super) stated: Vec<Gap>,
    pub(super) instance_rows: Vec<Named<'r>>,
    pub(super) pairs: Vec<cells::Pairs>,
    pub(super) drawings: Vec<(String, Drawing)>,
    pub(super) spaces: Vec<(String, Vec<(String, i64)>)>,
    pub(super) planned: Vec<planning::Row>,
    pub(super) meets: &'r [Meet],
    pub(super) images: Vec<RowImage>,
    pub(super) what: String,
    pub(super) frame: String,
    pub(super) index: usize,
    /// The single MOSFET class of the frame's transistor rows, if any.
    pub(super) device_class: Option<String>,
    /// The frame's layout rules view (`tech.of_class(cls)` when it has a
    /// MOSFET class, else the base `tech`, which a mixed frame reads where
    /// no marker changes a figure).
    pub(super) tech: Tech,
    /// Of a frame whose rows stand under two sets of MOSFET markers or more,
    /// each row's markers and views (proposals/done/mosfet_classes.md, "Step 6
    /// design"); None of any other frame.
    pub(super) mixed: Option<MixedFrame>,
}

impl PreparedFrame<'_> {
    /// The view of the row at `k` among the frame's rows of transistors and
    /// taps, top down: its own in a mixed frame, else the frame's.
    pub(super) fn view(&self, k: usize) -> &Tech {
        match &self.mixed {
            Some(mixed) => mixed.view(k),
            None => &self.tech,
        }
    }

    /// Its rows of transistors' and taps' views, bottom up.
    pub(super) fn views(&self) -> Vec<&Tech> {
        (0..self.cells.len()).rev().map(|k| self.view(k)).collect()
    }

    /// The index of its row `name` among its rows from the bottom up, as the
    /// stacking counts them.
    pub(super) fn index_of(&self, name: &str) -> usize {
        let k = (self.rows.iter())
            .position(|r| r.name() == name)
            .expect("a row");
        self.rows.len() - 1 - k
    }

    /// Its row of transistors `name`'s plan; None of any other row.
    pub(super) fn plan_of(&self, name: &str) -> Option<&MosRow> {
        (self.planned.iter())
            .zip(self.cells.iter().rev())
            .find_map(|(plan, cell)| match plan {
                planning::Row::Mos(plan) if cell_name(cell) == name => Some(plan),
                _ => None,
            })
    }

    /// The markers over its row of transistors or taps `name` in a mixed
    /// frame (`Row::markers`); none in any other.
    pub(super) fn markers_of(&self, name: &str) -> Vec<String> {
        (self.mixed.as_ref())
            .zip(self.cells.iter().position(|c| cell_name(c) == name))
            .map(|(mixed, k)| mixed.markers[k].clone())
            .unwrap_or_default()
    }

    /// Its row of cells `name`, as placed across.
    pub(super) fn row_of_cells(&self, name: &str) -> &Named<'_> {
        (self.instance_rows.iter())
            .find(|r| r.name == name)
            .expect("a row of cells as placed")
    }

    /// Its passive row `name`'s drawing, in its own coordinates.
    pub(super) fn drawing(&self, name: &str) -> &Drawing {
        (self.drawings.iter())
            .find(|(n, _)| n == name)
            .map(|(_, d)| d)
            .expect("a passive row's drawing")
    }
}

/// One frame as the placement is asked for it: its rows from the top down and
/// the gaps between them, or where a lowering places them again, the gaps that
/// it found, and then `stated`, the gaps as the layout stated them; the tap
/// rows' rail widths that its call gives; the meets and the line-ups between
/// its rows of cells; the rows that its symmetry statements make each other's
/// images; its call, `what`, which its refusals name; and its name and its
/// index among the frames.
#[derive(Clone, Copy)]
pub(super) struct AskedFrame<'r, 'a> {
    pub(super) rows: &'r [Native],
    pub(super) gaps: &'a [StatedGap],
    pub(super) stated: Option<&'a [StatedGap]>,
    pub(super) rail_widths: &'a [(String, Value)],
    pub(super) meets: &'r [Meet],
    pub(super) line_ups: &'a [LineUp],
    pub(super) images: &'a [RowImage],
    pub(super) what: &'a str,
    pub(super) frame: &'a str,
    pub(super) index: usize,
}

/// Validate one frame's declarations, draw its passive and instance rows,
/// and plan its transistor and tap rows.
pub(super) fn prepare_frame<'r>(
    given: &Given<'_>,
    asked: &AskedFrame<'r, '_>,
) -> Placing<PreparedFrame<'r>> {
    let tech = given.tech;
    let AskedFrame {
        rows, meets, what, ..
    } = *asked;
    check_names(rows, what)?;
    let cells: Vec<&CellRow> = rows
        .iter()
        .filter_map(|r| match r {
            Native::Cell(c) => Some(c),
            _ => None,
        })
        .collect();
    let owned_cells: Vec<CellRow> = cells.iter().map(|c| (*c).clone()).collect();
    let passive: Vec<&Native> = rows.iter().filter(|r| r.passives().is_some()).collect();
    let unit_rows: Vec<&CapacitorUnits> = rows
        .iter()
        .filter_map(|r| match r {
            Native::CapacitorUnits(u) => Some(u),
            _ => None,
        })
        .collect();
    drawn_once(&passive, &unit_rows, what)?;
    placed_once(rows, what)?;
    ringless(rows)?;
    let breaks = well_breaks(rows, cells.len());
    // A frame of rows of cells or of passive rows may hold tap rows and no
    // transistors: each a substrate tie beside them.
    let beside = rows.iter().any(Native::drawn_whole);
    if !cells.is_empty() || !beside {
        let problems = checking::native_problems(
            tech,
            &owned_cells,
            given.devices,
            given.grounds,
            &breaks,
            beside,
        );
        if !problems.is_empty() {
            return Err(Failure::Problems {
                problems,
                frame: asked.frame.to_string(),
                index: asked.index,
            });
        }
    }
    let rising: BTreeSet<usize> = breaks.iter().map(|k| cells.len() - k).collect();
    check_gaps(rows, asked.gaps, what)?;
    check_rail_widths(&cells, asked.rail_widths, what)?;
    // The widths in the mapping's order, as `_tap_row` reads them, and as
    // the description writes them, by their reprs.
    let words: Vec<(String, String)> = asked
        .rail_widths
        .iter()
        .map(|(n, w)| (n.clone(), w.repr()))
        .collect();
    let rail_widths: Vec<(String, i64)> = asked
        .rail_widths
        .iter()
        .filter_map(|(n, w)| w.whole().map(|w| (n.clone(), w)))
        .collect();
    let given_gaps: Vec<StatedGap> = if asked.gaps.is_empty() {
        vec![StatedGap::AtLeast(0); rows.len().saturating_sub(1)]
    } else {
        asked.gaps.to_vec()
    };
    let actual: Vec<i64> = given_gaps.iter().map(StatedGap::nm).collect();
    let stated: &[StatedGap] = asked.stated.unwrap_or(&given_gaps);
    // The gaps as stated, and as their reprs write them, an int's of a
    // subclass of int's by its own.
    let stated_words: Vec<String> = stated.iter().map(StatedGap::repr).collect();
    let stated: Vec<Gap> = stated
        .iter()
        .map(|g| g.gap().unwrap_or(Gap::Pinned(0)))
        .collect();
    let (instance_rows, pairs) = met_rows_of_cells(given, rows, meets, asked.line_ups)?;
    neighbours(rows, meets, &stated, &stated_words)?;
    let (drawings, spaces) = passive_drawings(given, rows, &passive, asked.images)?;
    units_counted(given, &unit_rows, what)?;
    check_images(given, rows, asked.images, &drawings, what)?;
    let planned = planned_rows(given, &owned_cells)?;
    // A frame whose rows stand under two sets of MOSFET markers or more
    // reads each row's view; any other its class's
    // (proposals/done/mosfet_classes.md, "Step 6 design").
    let mixed = if cells.is_empty() {
        None
    } else {
        MixedFrame::of(tech, &owned_cells, given.devices, &breaks)?
    };
    let first_class: Option<String> = planned.iter().find_map(|row| match row {
        planning::Row::Mos(plan) => plan.groups.first().map(|g| g.device_class.clone()),
        planning::Row::Tap(_) => None,
    });
    let device_class = if mixed.is_some() { None } else { first_class };
    let frame_tech = match &device_class {
        Some(cls) => tech.of_class(cls)?,
        None => tech.clone(),
    };
    if beside && let Some(cls) = marked_class(tech, &planned) {
        return refused(format!(
            "{what}: a frame of {cls} transistors cannot also hold passive rows or rows of cells; \
             put passive rows and rows of cells in a frame of their own"
        ));
    }
    Ok(PreparedFrame {
        rows,
        cells,
        passive,
        rising,
        words,
        rail_widths,
        actual,
        replay: asked.stated.is_some(),
        stated_words,
        stated,
        instance_rows,
        pairs,
        drawings,
        spaces,
        planned,
        meets,
        images: asked.images.to_vec(),
        what: what.to_string(),
        frame: asked.frame.to_string(),
        index: asked.index,
        device_class,
        tech: frame_tech,
        mixed,
    })
}

/// Refuse an item of `rows` that is no declaration, a row without a plain
/// name of its own, and a row of transistors that states no side for its
/// sources and drains, `what` naming the frame's call.
fn check_names(rows: &[Native], what: &str) -> Placing<()> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for row in rows {
        if matches!(row, Native::Other(_)) {
            return refused(format!(
                "{what} accepts only named row(...), tap(...), resistors(...), capacitors(...) \
                 and instances(...) declarations"
            ));
        }
        let name = row.name();
        if !matches!(row.name_value(), Value::Str(_)) || !plain(&name) {
            return refused(format!(
                "{what} requires each row and tap to have a name of letters, digits or '_'"
            ));
        }
        if !names.insert(name.clone()) {
            return refused(format!("{what} repeats row name {}", quoted(&name)));
        }
        if let Native::Cell(CellRow::Transistors(t)) = row
            && t.sd == Value::None
        {
            return refused(format!(
                "row {}: {what} requires sd='up' or sd='down'",
                quoted(&name)
            ));
        }
    }
    Ok(())
}

/// Refuse a passive device that two rows draw, `what` naming the frame's
/// call: of `passive`, the frame's passive rows, and `unit_rows`, those of
/// them of capacitor units. A row of units draws some of a capacitor's
/// units, and other rows of units the rest; every other passive row draws
/// its devices whole.
fn drawn_once(passive: &[&Native], unit_rows: &[&CapacitorUnits], what: &str) -> Placing<()> {
    let whole_passive: Vec<&Native> = passive
        .iter()
        .copied()
        .filter(|r| !matches!(r, Native::CapacitorUnits(_)))
        .collect();
    let mut twice: BTreeSet<String> = BTreeSet::new();
    for r in &whole_passive {
        for n in r.passives().unwrap_or_default() {
            let count = whole_passive
                .iter()
                .filter(|p| p.passives().unwrap_or_default().contains(&n))
                .count();
            if count > 1 {
                twice.insert(n);
            }
        }
    }
    if !twice.is_empty() {
        let twice: Vec<String> = twice.into_iter().collect();
        return refused(format!(
            "{what} draws {} in two passive rows; a resistor or a capacitor is drawn once",
            twice.join(", ")
        ));
    }
    let mut both: BTreeSet<String> = BTreeSet::new();
    for u in unit_rows {
        for n in u.names() {
            if whole_passive
                .iter()
                .any(|p| p.passives().unwrap_or_default().contains(&n))
            {
                both.insert(n);
            }
        }
    }
    if !both.is_empty() {
        let both: Vec<String> = both.into_iter().collect();
        return refused(format!(
            "{what} draws {} in a row of its own and in rows of capacitor units; a capacitor is \
             drawn whole or as units",
            both.join(", ")
        ));
    }
    Ok(())
}

/// Where a run of the frame's `n` rows of transistors and taps in a well
/// ends, by how many of them stand above: at the rows that stack as one
/// drawing each, outside wells, passive rows and rows of cells.
fn well_breaks(rows: &[Native], n: usize) -> BTreeSet<usize> {
    let mut breaks: BTreeSet<usize> = BTreeSet::new();
    let mut seen = 0;
    for row in rows {
        if !row.drawn_whole() {
            seen += 1;
        } else if 0 < seen && seen < n {
            breaks.insert(seen);
        }
    }
    breaks
}

/// Refuse `gaps` where they aren't one for each two neighbours of `rows`, or
/// where one is wrong (`StatedGap::wrong`), `what` naming the frame's call.
fn check_gaps(rows: &[Native], gaps: &[StatedGap], what: &str) -> Placing<()> {
    if !gaps.is_empty() && gaps.len() + 1 != rows.len() {
        return refused(format!(
            "{what} needs one gap per adjacent row pair, from top to bottom"
        ));
    }
    if let Some(k) = gaps.iter().position(StatedGap::wrong) {
        // At the source of the row above the first wrong gap, where the
        // diagram declares it, its derived source's line, as a row's own
        // refusal stands, where the gap has no place of its own: a stated
        // gap's statement is refused at its own place before the rows are
        // placed (messages.rs, `declared`).
        let words = wrong_gap(what, rows, k, &gaps[k]);
        return refused(located(&rows[k].source().map(str::to_string), &words));
    }
    Ok(())
}

/// Refuse a rail width of `rail_widths`, the frame's call's, `what`, that
/// names no tap row of `cells`, is no whole number of nm above 0, or is of a
/// tap row that states its own.
fn check_rail_widths(
    cells: &[&CellRow],
    rail_widths: &[(String, Value)],
    what: &str,
) -> Placing<()> {
    let taps: BTreeSet<String> = cells
        .iter()
        .filter_map(|c| match c {
            CellRow::Taps(t) => Some(t.name.clone()),
            CellRow::Transistors(_) => None,
        })
        .collect();
    let mut sorted_widths: Vec<&(String, Value)> = rail_widths.iter().collect();
    sorted_widths.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, width) in sorted_widths {
        if !taps.contains(name) {
            let all: Vec<&str> = taps.iter().map(String::as_str).collect();
            let listed = if all.is_empty() {
                "there are none".to_string()
            } else {
                all.join(", ")
            };
            return refused(format!(
                "{what} rail_widths names {}, which is no tap row's name ({listed})",
                quoted(name)
            ));
        }
        if width.int().is_none_or(|nm| nm <= 0) {
            return refused(format!(
                "{what} rail_widths gives {} {}: a rail's width is a whole number of \
                 nanometres",
                quoted(name),
                width.repr()
            ));
        }
        let declaration = cells
            .iter()
            .find_map(|c| match c {
                CellRow::Taps(t) if t.name == *name => Some(t),
                _ => None,
            })
            .expect("a tap row of the name");
        if declaration.rail_width != Value::None {
            return refused(format!(
                "{}: rail_width is also given by {what}'s rail_widths; state a tap row's \
                 width once, on tap(...)",
                CellRow::Taps(declaration.clone()).code()
            ));
        }
    }
    Ok(())
}

/// Each row of cells, top to bottom, in its own coordinates, and placed
/// across by the meets, which join neighbouring rows across a pinned gap,
/// and the line-ups, which join nothing; and each meet's pairs of pins.
fn met_rows_of_cells<'r>(
    given: &Given<'_>,
    rows: &'r [Native],
    meets: &[Meet],
    line_ups: &[LineUp],
) -> Placing<(Vec<Named<'r>>, Vec<cells::Pairs>)> {
    let tech = given.tech;
    let mut instance_rows: Vec<Named<'_>> = Vec::new();
    for r in rows {
        if let Native::Instances(declared) = r {
            instance_rows.push(Named {
                name: r.name(),
                declared,
                drawn: cells::drawn_in(
                    tech,
                    given.least,
                    &given.children,
                    declared,
                    given.fill_groups,
                )?,
            });
        }
    }
    let pairs = cells::met(tech, given.least, &mut instance_rows, meets, line_ups)?;
    // A pin refuses what the pins that its meets join it to refuse. A
    // line-up joins no pins, and nothing past here reads it: its rows stack
    // and are checked as any two rows are.
    cells::met_no_cuts(tech, &mut instance_rows, meets, &pairs)?;
    Ok((instance_rows, pairs))
}

/// Passive rows' drawings, by their names, and the spaces of their bounds'
/// own, by layer, of those that keep any.
type Drawings = (Vec<(String, Drawing)>, Vec<(String, Vec<(String, i64)>)>);

/// Each passive row's drawing, in its own coordinates, and of a row of a
/// capacitor or of its units, its bound's spaces of its own.
fn passive_drawings(
    given: &Given<'_>,
    rows: &[Native],
    passive: &[&Native],
    images: &[RowImage],
) -> Placing<Drawings> {
    let tech = given.tech;
    let resistor_partners = resistor_image_partners(given, rows, images);
    let mut drawings: Vec<(String, Drawing)> = Vec::new();
    let mut spaces: Vec<(String, Vec<(String, i64)>)> = Vec::new();
    for r in passive {
        let (drawing, bottom) = match r {
            Native::Resistors(declaration) => {
                let mut drawing =
                    resistor_row(given, declaration, resistor_partners.get(&r.name()))?;
                devices::named(&mut drawing.sized, &r.name());
                drawings.push((r.name(), drawing));
                continue;
            }
            Native::Diodes(declaration) => {
                let mut drawing = diode_row(given, declaration)?;
                devices::named(&mut drawing.sized, &r.name());
                drawings.push((r.name(), drawing));
                continue;
            }
            Native::Capacitors(declaration) => capacitor_row(given, declaration)?,
            Native::CapacitorUnits(declaration) => units_row(given, declaration)?,
            _ => continue,
        };
        let mut by: Vec<(String, i64)> = vec![(bottom, drawing.clearance)];
        for o in spacing::plate_obstacles(tech, &spacing_shapes(&drawing.shapes)) {
            match by.iter_mut().find(|(l, _)| l == o.layer) {
                Some((_, v)) => *v = 0,
                None => by.push((o.layer.to_string(), 0)),
            }
        }
        spaces.push((r.name(), by));
        drawings.push((r.name(), drawing));
    }
    Ok((drawings, spaces))
}

/// The plan of the frame's rows of transistors and taps, `cells`, bottom up.
fn planned_rows(given: &Given<'_>, cells: &[CellRow]) -> Placing<Vec<planning::Row>> {
    if cells.is_empty() {
        return Ok(Vec::new());
    }
    let tech = given.tech;
    let (device_image, net_image) =
        mirroring::mirror_map(cells, given.devices).map_err(Error::Rows)?;
    let plan_given = planning::Given {
        tech,
        devices: given.devices,
        net_image: &net_image.into_iter().collect(),
        device_image: &device_image.into_iter().collect(),
        matched: given.matched,
        current: given.current,
        grounds: given.grounds,
    };
    let planned = planning::plan(cells, &plan_given).map_err(planning_failure)?;
    // Reject forbidden nested n-well guard rings and ineligible butted
    // rows before aggregating finger-width problems, so neither is hidden
    // behind a widening hint that leaves the frame unplaceable.
    holes(tech, &planned)?;
    for row in planned.iter().rev() {
        if let planning::Row::Mos(plan) = row
            && plan.butted
        {
            mos::check_butted_row(tech, &plan.groups, plan.dummies, plan.symmetric)?;
            if plan.symmetric {
                mos::check_butted_row(tech, &plan.images, plan.dummies, true)?;
            }
        }
    }
    Ok(planned)
}

/// The class of the first of the frame's `planned` rows of transistors that
/// stands under MOSFET markers, if any.
fn marked_class(tech: &Tech, planned: &[planning::Row]) -> Option<String> {
    planned.iter().find_map(|row| match row {
        planning::Row::Mos(plan) => plan.groups.first().and_then(|g| {
            let entry = tech.mos_class_layout(&g.device_class)?;
            (!entry.markers.is_empty()).then(|| g.device_class.clone())
        }),
        planning::Row::Tap(_) => None,
    })
}

/// Python's `re.fullmatch(r"[A-Za-z0-9_]+", name)`.
pub(super) fn plain(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// instance is one cell, placed once, as a device is drawn once.
pub(super) fn placed_once(rows: &[Native], what: &str) -> Placing<()> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut twice: BTreeSet<String> = BTreeSet::new();
    for row in rows {
        let Native::Instances(declared) = row else {
            continue;
        };
        let names: BTreeSet<String> = declared.names().into_iter().collect();
        for name in names {
            if !seen.insert(name.clone()) {
                twice.insert(name);
            }
        }
    }
    if twice.is_empty() {
        return Ok(());
    }
    let twice: Vec<String> = twice.into_iter().collect();
    refused(format!(
        "{what} places {} in two rows of cells; an instance is placed once",
        twice.join(", ")
    ))
}

/// Refuse a passive row or a row of cells of `rows` that stands between a
/// guard ring's two tap rows, as the rows are declared, after its source
/// and its code: a ring surrounds rows of transistors and taps alone
/// (decisions/rows.md, under "What a ring surrounds"), and an outer ring
/// around a ring surrounds that ring alone, so that one between the outer
/// ring's tap and the inner's stands in the outer ring. The rows' checks
/// (`checking::native_problems`) see the rows of transistors and taps
/// alone, in which such a row stands nowhere.
fn ringless(rows: &[Native]) -> Placing<()> {
    // Each ring by its name, and the first and the last of its tap rows.
    let mut spans: Vec<(&str, usize, usize)> = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        if let Native::Cell(CellRow::Taps(t)) = row
            && !t.ring.is_empty()
        {
            match spans.iter_mut().find(|(n, _, _)| *n == t.ring) {
                Some(span) => span.2 = k,
                None => spans.push((&t.ring, k, k)),
            }
        }
    }
    for (k, row) in rows.iter().enumerate() {
        if !row.drawn_whole() {
            continue;
        }
        if let Some((ring, _, _)) = spans
            .iter()
            .find(|(_, top, bottom)| *top < k && k < *bottom)
        {
            return refused(located(
                &row.source().map(str::to_string),
                &format!(
                    "{}: it stands in ring {}, between its tap rows, and a ring surrounds rows \
                     of transistors and taps alone: put it outside the ring",
                    row.code(),
                    quoted(ring)
                ),
            ));
        }
    }
    Ok(())
}

/// Python's own error of the planning's, or its `RowsError`.
fn planning_failure(error: planning::Error) -> Failure {
    match error {
        planning::Error::Rows(words) => Failure::Error(Error::Rows(words)),
        planning::Error::Key(key) => Failure::Error(Error::Devices(devices::Error::Key(key))),
        planning::Error::Index(words) => {
            Failure::Error(Error::Devices(devices::Error::Index(words)))
        }
        planning::Error::Value(words) => Failure::Error(Error::value(words)),
        planning::Error::StopIteration => Failure::Raised("StopIteration", String::new()),
        planning::Error::Unshared { index, facing } => Failure::Raised(
            "RuntimeError",
            format!("unshared at {index}, facing {facing:?}"),
        ),
    }
}

#[cfg(test)]
#[path = "prepare_tests.rs"]
mod tests;
