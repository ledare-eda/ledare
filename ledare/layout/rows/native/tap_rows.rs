// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tap rows, as tall and wide as their rails and contacts ask, and the
//! guard rings that they close: the rings' columns and their pieces beside
//! each row.

use std::collections::BTreeSet;

use devices::{Rect, Shape, mos, primitives};
use ledare_literals::quoted;
use tech::Tech;

use super::mixed::MixedFrame;
use super::{ByShape, Given, Native, Ring, cell_name};
use crate::declarations::{CellRow, Taps, located};
use crate::planning;
use crate::text::Value;
use crate::{Error, Result, rings};

/// The least width that a tap row of `width` (its own, None for none),
/// around a ring where `around`, is drawn at across its length, 0 for what
/// its contacts need: at least the PDK's width for a second ring
/// (`rows::native::tap_width`).
pub fn tap_width(tech: &Tech, width: &Value, around: bool) -> i64 {
    let mut found = if width.truthy() {
        width.whole().unwrap_or(0)
    } else {
        0
    };
    if around && let Some(second) = tech.pdk().layout.second_ring.as_option() {
        found = found.max(second.width_nm);
    }
    found
}

fn taps_width(tech: &Tech, taps: &Taps) -> i64 {
    tap_width(tech, &taps.width, !taps.around.is_empty())
}

/// How tall a tap's rail is drawn: as `stated`, else `least`, but on a
/// matched group's net no less than holds as many rows of a first via's
/// cuts at the PDK's figure as of another via's at the layers' own
/// enclosure (native.py's `_rail_width`).
fn rail_width(tech: &Tech, stated: i64, matched: bool, least: i64) -> Result<i64> {
    if !matched {
        return Ok(stated);
    }
    let conductors = tech.conductors();
    let m1 = conductors
        .iter()
        .position(|c| *c == "m1")
        .ok_or_else(|| Error::value("'m1' is not in list"))?;
    let above = conductors
        .get(m1 + 1)
        .ok_or_else(|| Error::Devices(devices::Error::Index("list index out of range".into())))?;
    let via1 = tech.pdk().layout.cuts[tech.cut_between("m1", above)?].clone();
    let layers = ["m1", via1.above.as_str()];
    let figures: Vec<(String, i64)> = layers
        .iter()
        .map(|layer| {
            Ok((
                layer.to_string(),
                tech.matched_enclosure(layer, &via1.name)?,
            ))
        })
        .collect::<Result<_>>()?;
    let own = primitives::array_inset(tech, &via1.name, &layers, None)?;
    let held = primitives::array_inset(tech, &via1.name, &layers, Some(&figures))?;
    if held <= own {
        return Ok(stated);
    }
    let height = if stated != 0 { stated } else { least };
    let pitch = via1.size_nm + via1.space_nm;
    let rows = devices::floor(height - 2 * own + via1.space_nm, pitch)?.max(1);
    if devices::floor(height - 2 * held + via1.space_nm, pitch)? >= rows {
        return Ok(stated);
    }
    let need = rows * via1.size_nm + (rows - 1) * via1.space_nm + 2 * held;
    let step = 2 * tech.grid();
    Ok(devices::ceil(need, step)? * step)
}

/// The tap row of `declaration` from x0 to x1, in place of `placeholder`:
/// as many rows of contacts as it states, its rail as tall as it states,
/// or the legacy `rail_widths` does, else the least, but on a `matched`
/// group's net as tall as [`rail_width`] asks (native.py's `_tap_row`); its
/// size records name it (`devices::named`).
pub(super) fn tap_row(
    given: &Given<'_>,
    placeholder: &mos::Row,
    declaration: &Taps,
    x0: i64,
    x1: i64,
    rail_widths: &[(String, i64)],
    matched: bool,
) -> Result<mos::Row> {
    let tech = given.tech;
    let mut rows = declaration.contact_rows.whole().unwrap_or(1);
    let height = taps_width(tech, declaration);
    if height != 0 {
        rows = rows.max(mos::contact_rows_within(tech, height)?);
    }
    let options = |rail_width: i64| mos::TapOptions {
        rail_width,
        contact_rows: rows,
        array_across: false,
        height,
    };
    let least = mos::tap_row(
        tech,
        given.least,
        &placeholder.kind,
        &placeholder.net,
        x0,
        x1,
        options(0),
    )?;
    let rail = least.rail.ok_or_else(|| Error::Assertion(String::new()))?;
    let stated = match &declaration.rail_width {
        Value::None => rail_widths
            .iter()
            .find(|(n, _)| *n == declaration.name)
            .map_or(0, |(_, w)| *w),
        width => width.whole().unwrap_or(0),
    };
    let width = rail_width(tech, stated, matched, rail.height())?;
    let mut drawn = if width == 0 {
        least
    } else {
        mos::tap_row(
            tech,
            given.least,
            &placeholder.kind,
            &placeholder.net,
            x0,
            x1,
            options(width),
        )?
    };
    devices::named(&mut drawn.sized, &declaration.name);
    Ok(drawn)
}

/// A `RowsError` for a ring of an n-well's taps around a ring of the
/// substrate's on a PDK whose deck allows no hole in an n-well but over a
/// deep n-well (native.py's `_holes`).
pub(super) fn holes(tech: &Tech, planned: &[planning::Row]) -> Result<()> {
    let rule = &tech.pdk().layout.nwell_hole_rule;
    if rule.is_empty() {
        return Ok(());
    }
    for row in planned {
        if let planning::Row::Tap(row) = row
            && !row.around.is_empty()
            && row.kind == "ntap"
        {
            let name = tech.name();
            return Err(Error::Rows(located(
                &row.source,
                &format!(
                    "ring {}, of an n-well's taps on {}, surrounds ring {} of the \
                     substrate's, which needs an n-well with a hole in it, and {name}'s \
                     deck allows a hole in an n-well only over a deep n-well ({rule}): \
                     leave the second ring out on {name}",
                    quoted(&row.ring),
                    row.net,
                    quoted(&row.around),
                ),
            )));
        }
    }
    Ok(())
}

/// Each guard ring's top and bottom tap rows, by its name, by their index
/// in `cells`, from the top, as stated: a ring around a ring after the
/// rest (native.py's `_ring_taps`).
pub(super) fn ring_taps(cells: &[&CellRow]) -> Vec<(String, (usize, usize))> {
    let mut at: Vec<(String, Vec<usize>)> = Vec::new();
    let mut outer: BTreeSet<String> = BTreeSet::new();
    for (k, row) in cells.iter().enumerate() {
        if let CellRow::Taps(t) = row
            && !t.ring.is_empty()
        {
            match at.iter_mut().find(|(n, _)| *n == t.ring) {
                Some((_, ks)) => ks.push(k),
                None => at.push((t.ring.clone(), vec![k])),
            }
            if !t.around.is_empty() {
                outer.insert(t.ring.clone());
            }
        }
    }
    let mut found: Vec<(String, (usize, usize))> = at
        .into_iter()
        .map(|(name, ks)| (name, (ks[0], ks[ks.len() - 1])))
        .collect();
    found.sort_by_key(|(name, _)| outer.contains(name));
    found
}

/// A ring's tap row `row`, which spans its columns' taps, with its
/// conductors that run its length on to the columns' conductors' outer
/// edges (native.py's `_closing`).
fn closing(tech: &Tech, row: mos::Row, found: &rings::Columns) -> Result<mos::Row> {
    let tap = row.active;
    let reaching = |rect: &Rect| {
        Rect::checked(
            rect.x0.min(found.outer_left),
            rect.y0,
            rect.x1.max(found.outer_right),
            rect.y1,
        )
    };
    let conductors = tech.conductors();
    let mut shapes = Vec::with_capacity(row.shapes.len());
    for s in &row.shapes {
        if conductors.contains(&s.layer.as_str())
            && !tech.is_cut(&s.layer)
            && s.rect.x0 <= tap.x0
            && tap.x1 <= s.rect.x1
        {
            shapes.push(Shape::new(&s.layer, reaching(&s.rect)?, &s.net));
        } else {
            shapes.push(s.clone());
        }
    }
    let rail = row.rail.as_ref().map(reaching).transpose()?;
    Ok(mos::Row {
        shapes,
        rail,
        ..row
    })
}

/// Each guard ring's columns, by the ring's name.
pub(super) type ColumnsByRing = Vec<(String, rings::Columns)>;

/// `built` (bottom up, `cells` top down), with each guard ring's tap rows
/// on its net spanning its columns, and where its columns stand, by its
/// name (native.py's `_ringed`).
pub(super) fn ringed(
    given: &Given<'_>,
    cells: &[&CellRow],
    built: Vec<mos::Row>,
    rail_widths: &[(String, i64)],
    matched: &BTreeSet<String>,
    mixed: Option<&MixedFrame>,
) -> Result<(Vec<mos::Row>, ColumnsByRing)> {
    let mut out = built;
    let n = cells.len();
    let mut columns = Vec::new();
    for (name, (top, bottom)) in ring_taps(cells) {
        // A mixed frame's ring by its class's view, and the n-well between
        // its columns and the rows beside them at its connected well's
        // figures, of whichever of the two stands in it
        // (proposals/done/mosfet_classes.md, "Step 6 design").
        let (tech, well): (&Tech, Vec<&Tech>) = match mixed {
            Some(m) => {
                let mut well = m.well_views(top);
                if top + 1 < n {
                    well.extend(m.well_views(top + 1));
                }
                (m.view(top), well)
            }
            None => (given.tech, Vec::new()),
        };
        let given = &Given { tech, ..*given };
        let CellRow::Taps(declaration) = cells[top] else {
            return Err(Error::Assertion(String::new()));
        };
        let inner: Vec<mos::Row> = (top + 1..bottom)
            .filter(|&k| match cells[k] {
                CellRow::Transistors(_) => true,
                CellRow::Taps(_) => !declaration.around.is_empty(),
            })
            .map(|k| out[n - 1 - k].clone())
            .collect();
        let first = &out[n - 1 - top];
        let rail = first.rail.ok_or_else(|| Error::Assertion(String::new()))?;
        let column = rings::Column {
            kind: &first.kind,
            net: &declaration.net,
            contact_rows: first.contact_rows,
            rail_width: rail.height(),
            tap_width: taps_width(tech, declaration),
        };
        let found = rings::of_in(tech, given.least, &inner, &column, &well)?;
        let (x0, x1) = (found.left, found.right + found.width);
        for (k, cell) in cells.iter().enumerate().take(bottom + 1).skip(top) {
            if let CellRow::Taps(tap) = cell
                && tap.net == declaration.net
            {
                let i = n - 1 - k;
                let on = matched.contains(&out[i].net);
                let drawn = tap_row(given, &out[i], tap, x0, x1, rail_widths, on)?;
                out[i] = closing(tech, drawn, &found)?;
            }
        }
        columns.push((name, found));
    }
    Ok((out, columns))
}

/// Each guard ring of `cells` (top down) as `placed` (bottom up) stand,
/// its columns' conductors in a piece beside each of its rows, owned by it
/// (`owners`), its cuts with the piece that they stand on, and its tap
/// whole (native.py's `_rings`); and of each piece whose top stands at the
/// bottom of the ring's row above its own, that row's name (`tops`), which
/// its top edge stands by, so that where a lowering moves the rows apart
/// the piece reaches the next as the placement draws it again
/// (decisions/rows.md, "A block states a guard ring around rows, ...").
pub(super) fn placed_rings(
    given: &Given<'_>,
    cells: &[&CellRow],
    placed: &[mos::Row],
    columns: &[(String, rings::Columns)],
    owners: &mut ByShape<String>,
    tops: &mut Vec<(Shape, String)>,
    mixed: Option<&MixedFrame>,
) -> Result<Vec<Ring>> {
    let n = cells.len();
    let mut out = Vec::new();
    for (name, (top, bottom)) in ring_taps(cells) {
        // A mixed frame's ring drawn by the view that sized its columns, its
        // class's (`ringed`).
        let tech = mixed.map_or(given.tech, |m| m.view(top));
        let found = &columns
            .iter()
            .find(|(n, _)| *n == name)
            .ok_or_else(|| Error::Devices(devices::Error::Key(name.clone())))?
            .1;
        let net = &found.net;
        let CellRow::Taps(ring_top) = cells[top] else {
            return Err(Error::Assertion(String::new()));
        };
        let taps: Vec<mos::Row> = (0..n)
            .rev()
            .filter(|&k| {
                top <= k && k <= bottom && matches!(cells[k], CellRow::Taps(t) if t.net == *net)
            })
            .map(|k| placed[n - 1 - k].clone())
            .collect();
        let beside: Vec<(String, i64)> = (top..=bottom)
            .rev()
            .map(|k| (cell_name(cells[k]), placed[n - 1 - k].bottom))
            .collect();
        let mut shapes = Vec::new();
        for shape in rings::drawn(found, tech, given.least, &taps)? {
            let r = shape.rect;
            if shape.layer == "tap" {
                shapes.push(shape);
                continue;
            }
            let lows: Vec<i64> = std::iter::once(r.y0)
                .chain(beside[1..].iter().map(|(_, b)| *b))
                .collect();
            let highs: Vec<i64> = beside[1..]
                .iter()
                .map(|(_, b)| *b)
                .chain(std::iter::once(r.y1))
                .collect();
            for (k, ((row_name, _), (low, high))) in
                beside.iter().zip(lows.into_iter().zip(highs)).enumerate()
            {
                if tech.is_cut(&shape.layer) {
                    if low <= r.cy() && r.cy() < high {
                        shapes.push(shape.clone());
                        owners.insert(&shape, row_name.clone());
                    }
                    continue;
                }
                let (lo, hi) = (low.max(r.y0), high.min(r.y1));
                if lo < hi {
                    let piece =
                        Shape::new(&shape.layer, Rect::checked(r.x0, lo, r.x1, hi)?, &shape.net);
                    owners.insert(&piece, row_name.clone());
                    // Its top at the next row's bottom, which it reaches
                    // wherever that row stands.
                    if let Some((above, _)) = beside.get(k + 1).filter(|_| hi == high) {
                        tops.push((piece.clone(), above.clone()));
                    }
                    shapes.push(piece);
                }
            }
        }
        let (y0, y1) = (taps[0].active.y0, taps[taps.len() - 1].active.y1);
        out.push(Ring {
            name: name.clone(),
            net: net.clone(),
            kind: found.kind.clone(),
            taps: (cell_name(cells[top]), cell_name(cells[bottom])),
            rows: (top + 1..bottom).map(|k| cell_name(cells[k])).collect(),
            columns: (
                Rect::checked(found.left, y0, found.left + found.width, y1)?,
                Rect::checked(found.right, y0, found.right + found.width, y1)?,
            ),
            shapes,
            around: ring_top.around.clone(),
        });
    }
    Ok(out)
}

/// The nets of `rows`' tap rows, a ring's among them.
pub(super) fn tap_nets<'r>(
    rows: impl IntoIterator<Item = &'r Native>,
) -> impl Iterator<Item = &'r str> {
    rows.into_iter().filter_map(|row| match row {
        Native::Cell(CellRow::Taps(tap)) => Some(tap.net.as_str()),
        _ => None,
    })
}

#[cfg(test)]
#[path = "tap_rows_tests.rs"]
mod tests;
