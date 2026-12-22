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
use super::{Failure, Given, Native, Placing, StatedGap, refused, wrong_gap};
use crate::checking;
use crate::declarations::{CapacitorUnits, CellRow, LineUp, Meet, RowImage, located};
use crate::instances::{self as cells, Named};
use crate::planning;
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
}

/// Validate one frame's declarations, draw its passive and instance rows,
/// and plan its transistor and tap rows.
#[allow(clippy::too_many_arguments)]
pub(super) fn prepare_frame<'r>(
    given: &Given<'_>,
    rows: &'r [Native],
    gaps: &[StatedGap],
    stated: Option<&[StatedGap]>,
    rail_widths: &[(String, Value)],
    meets: &'r [Meet],
    line_ups: &[LineUp],
    images: &[RowImage],
    what: &str,
    frame: &str,
    index: usize,
) -> Placing<PreparedFrame<'r>> {
    let tech = given.tech;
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
    let cells: Vec<&CellRow> = rows
        .iter()
        .filter_map(|r| match r {
            Native::Cell(c) => Some(c),
            _ => None,
        })
        .collect();
    let passive: Vec<&Native> = rows.iter().filter(|r| r.passives().is_some()).collect();
    // A row of units draws some of a capacitor's units, and other rows of
    // units the rest; every other passive row draws its devices whole.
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
    let unit_rows: Vec<&CapacitorUnits> = rows
        .iter()
        .filter_map(|r| match r {
            Native::CapacitorUnits(u) => Some(u),
            _ => None,
        })
        .collect();
    let mut both: BTreeSet<String> = BTreeSet::new();
    for u in &unit_rows {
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
    placed_once(rows, what)?;
    ringless(rows)?;
    // The rows that stack as one drawing each, outside wells, which end a
    // run of rows of transistors and taps in a well: passive rows and rows
    // of cells.
    let whole: Vec<&Native> = rows.iter().filter(|r| r.drawn_whole()).collect();
    let mut breaks: BTreeSet<usize> = BTreeSet::new();
    let mut seen = 0;
    for row in rows {
        if !row.drawn_whole() {
            seen += 1;
        } else if 0 < seen && seen < cells.len() {
            breaks.insert(seen);
        }
    }
    // A frame of rows of cells or of passive rows may hold tap rows and no
    // transistors: each a substrate tie beside them.
    let beside = !whole.is_empty();
    if !cells.is_empty() || whole.is_empty() {
        let owned_cells: Vec<CellRow> = cells.iter().map(|c| (*c).clone()).collect();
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
                frame: frame.to_string(),
                index,
            });
        }
    }
    let rising: BTreeSet<usize> = breaks.iter().map(|k| cells.len() - k).collect();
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
    let taps: BTreeSet<String> = cells
        .iter()
        .filter_map(|c| match c {
            CellRow::Taps(t) => Some(t.name.clone()),
            CellRow::Transistors(_) => None,
        })
        .collect();
    let mut sorted_widths: Vec<&(String, Value)> = rail_widths.iter().collect();
    sorted_widths.sort_by(|a, b| a.0.cmp(&b.0));
    let mut widths: Vec<(String, i64)> = Vec::new();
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
        let nm = match width.int() {
            Some(nm) if nm > 0 => nm,
            _ => {
                return refused(format!(
                    "{what} rail_widths gives {} {}: a rail's width is a whole number of \
                     nanometres",
                    quoted(name),
                    width.repr()
                ));
            }
        };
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
        widths.push((name.clone(), nm));
    }
    // The widths in the mapping's order, as `_tap_row` reads them, and as
    // the description writes them, by their reprs.
    let words: Vec<(String, String)> = rail_widths
        .iter()
        .map(|(n, w)| (n.clone(), w.repr()))
        .collect();
    let rail_widths: Vec<(String, i64)> = rail_widths
        .iter()
        .filter_map(|(n, w)| w.whole().map(|w| (n.clone(), w)))
        .collect();
    let given_gaps: Vec<StatedGap> = if gaps.is_empty() {
        vec![StatedGap::AtLeast(0); rows.len().saturating_sub(1)]
    } else {
        gaps.to_vec()
    };
    let actual: Vec<i64> = given_gaps.iter().map(StatedGap::nm).collect();
    let replay = stated.is_some();
    let stated: &[StatedGap] = stated.unwrap_or(&given_gaps);
    // The gaps as stated, and as their reprs write them, an int's of a
    // subclass of int's by its own.
    let stated_words: Vec<String> = stated.iter().map(StatedGap::repr).collect();
    let stated: Vec<Gap> = stated
        .iter()
        .map(|g| g.gap().unwrap_or(Gap::Pinned(0)))
        .collect();
    // Each row of cells, top to bottom, in its own coordinates, and placed
    // across by the meets, which join neighbouring rows across a pinned
    // gap, and the line-ups, which join nothing.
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
    neighbours(rows, meets, &stated, &stated_words)?;
    // Each passive row's drawing, in its own coordinates, and of a row of a
    // capacitor or of its units, its bound's spaces of its own.
    let resistor_partners = resistor_image_partners(given, rows, images);
    let mut drawings: Vec<(String, Drawing)> = Vec::new();
    let mut spaces: Vec<(String, Vec<(String, i64)>)> = Vec::new();
    for r in &passive {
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
    units_counted(given, &unit_rows, what)?;
    check_images(given, rows, images, &drawings, what)?;
    let planned: Vec<planning::Row> = if !cells.is_empty() {
        let owned_cells: Vec<CellRow> = cells.iter().map(|c| (*c).clone()).collect();
        let (device_image, net_image) =
            mirroring::mirror_map(&owned_cells, given.devices).map_err(Error::Rows)?;
        let plan_given = planning::Given {
            tech,
            devices: given.devices,
            net_image: &net_image.into_iter().collect(),
            device_image: &device_image.into_iter().collect(),
            matched: given.matched,
            current: given.current,
            grounds: given.grounds,
        };
        let planned = planning::plan(&owned_cells, &plan_given).map_err(planning_failure)?;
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
        planned
    } else {
        Vec::new()
    };
    // A frame whose rows stand under two sets of MOSFET markers or more
    // reads each row's view; any other its class's
    // (proposals/done/mosfet_classes.md, "Step 6 design").
    let mixed = if cells.is_empty() {
        None
    } else {
        let owned: Vec<CellRow> = cells.iter().map(|c| (*c).clone()).collect();
        MixedFrame::of(tech, &owned, given.devices, &breaks)?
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
    let marked_class: Option<String> = planned.iter().find_map(|row| match row {
        planning::Row::Mos(plan) => plan.groups.first().and_then(|g| {
            let entry = tech.mos_class_layout(&g.device_class)?;
            (!entry.markers.is_empty()).then(|| g.device_class.clone())
        }),
        planning::Row::Tap(_) => None,
    });
    if let Some(cls) = marked_class.filter(|_| !whole.is_empty()) {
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
        replay,
        stated_words,
        stated,
        instance_rows,
        pairs,
        drawings,
        spaces,
        planned,
        meets,
        images: images.to_vec(),
        what: what.to_string(),
        frame: frame.to_string(),
        index,
        device_class,
        tech: frame_tech,
        mixed,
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
