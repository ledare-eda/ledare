// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What each pin holds: the window within its terminal of what lands on it
//! (`windows`), a terminal that isn't a rectangle by `site_windows`; and the
//! nodes where the continuations of strips and rails start
//! (`anchored_nodes`).

use std::collections::{BTreeSet, HashMap};

use constraints::Constraints;
use exact::{Ordered, floor_div_wide};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use metric::Solver;
use placing::{Region, Wide};
use proofs::um;
use reading::{Read, RowsHeld};
use shapes::Shape;
use tech::Tech;
use via_rows::{OptionRows, Pick};

use super::pad_sets::{Pads, picked};
use super::site_windows::nonrectangular_window;
use super::{Error, names};

/// The window that `name`'s pin holds what lands on it in (its rects about
/// the pin's point, `native`, exact): its terminal shrunk by them, across
/// the rows from the row's offset, which the pin moves with, across the
/// frames from its frame's; `centred` in an axis, at its middle across a
/// rail in it, y where the rail lies across, x where it stands upright
/// (`Rows::rails`), whose size across a conflict says (`rail`). Refused
/// where that middle passes the 64 bits in which the rules take it, before
/// they take it.
fn window(
    tech: &Tech,
    held_rows: &RowsHeld,
    name: &str,
    terminal: &Shape,
    native: &[Region],
    centred: Option<&str>,
    rail: &str,
) -> Result<Vec<Wide>, via_rows::Error> {
    let mut out = Vec::new();
    let pad = native.iter().copied().reduce(|a, b| Region {
        x0: a.x0.min(b.x0),
        y0: a.y0.min(b.y0),
        x1: a.x1.max(b.x1),
        y1: a.y1.max(b.y1),
    });
    let row = held_rows.pin_rows.get(name).map_or("$zero", String::as_str);
    let frame = held_rows
        .pin_frames
        .get(name)
        .map_or("$zero", String::as_str);
    let t = Region::of(&terminal.rect);
    let shrunk = |edge: i128, by: Option<i128>| edge - by.unwrap_or(0);
    for (axis, mut low, mut high, base) in [
        (
            "x",
            shrunk(t.x0, pad.map(|p| p.x0)),
            shrunk(t.x1, pad.map(|p| p.x1)),
            frame,
        ),
        (
            "y",
            shrunk(t.y0, pad.map(|p| p.y0)),
            shrunk(t.y1, pad.map(|p| p.y1)),
            row,
        ),
    ] {
        let at = i128::from(held_rows.rows_at.get(base).copied().unwrap_or(0));
        if centred == Some(axis) && low < high {
            // The rules take the middle in 64 bits (`Tech::snap_down`):
            // refused past them, before they take it.
            let middle = floor_div_wide(low + high, 2);
            let Ok(taken) = i64::try_from(middle) else {
                return Err(via_rows::Error::Layout(format!(
                    "{name}: the middle of its native {} pin window, {middle} nm, past the 64 \
                     bits in which the rules take a length",
                    terminal.layer
                )));
            };
            let snapped = tech.snap_down(taken)?;
            low = snapped.into();
            high = snapped.into();
        }
        // Where what lands on the pin is wider than its window, the two
        // contradict whatever else holds: say both sizes.
        let mut why = rail.to_string();
        if low > high
            && let Some(pad) = pad
        {
            let (size, landing, word, more) = if axis == "x" {
                (t.width(), pad.width(), "wide", "wider")
            } else {
                (t.height(), pad.height(), "tall", "taller")
            };
            why += &format!(
                " (the {} that lands on it, {} um {word}, is {more} than the window, {} um)",
                terminal.layer,
                um(landing),
                um(size)
            );
        }
        out.push(Wide::new(
            base,
            &format!("{name}.{axis}"),
            low - at,
            &format!(
                "{name}: native {} pin window lower {axis}{why}",
                terminal.layer
            ),
            &[name],
        ));
        out.push(Wide::new(
            &format!("{name}.{axis}"),
            base,
            at - high,
            &format!(
                "{name}: native {} pin window upper {axis}{why}",
                terminal.layer
            ),
            &[name],
        ));
    }
    Ok(out)
}

/// Each pin's window, which holds what lands on it, by option where the
/// solve chooses the cuts of what lands on it (`pin_windows`). Returns the
/// indices of end-aligned `within` relations already enforced inside
/// multi-orientation nonrectangular site choices so `withins` skips them.
pub(super) fn windows<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    pad_sets: &Pads,
    within: &Ordered<String, Vec<Region>>,
    option_rows: &mut OptionRows,
    dry: bool,
    constraints: &mut Constraints<S>,
) -> Result<BTreeSet<usize>, Error> {
    let (tech, terminals, rails, widened_by) =
        (read.tech, &read.terminals, &read.rails, &read.widened_by);
    // Every pin is a landing window, shrunk by its selected native
    // footprints. An exported pin needs no routing of its own: its point is
    // in its window, whether the export names it first or among its parts.
    // Nor does a pin that an unchosen site's alternative reaches during
    // partial materialization (`sites::materialized(..., false)`).
    let mut exported: BTreeSet<String> = read
        .graph
        .exports
        .iter()
        .flat_map(|e| std::iter::once(&e.segment).chain(&e.parts))
        .cloned()
        .collect();
    for alternative in read.graph.sites.iter().flat_map(|s| &s.alternatives) {
        for s in &alternative.segments {
            exported.extend([s.start.clone(), s.end.clone()]);
        }
        exported.extend(alternative.accesses.iter().map(|a| a.pin.clone()));
        for n in &alternative.nodes {
            if let Some(Kind::Via(v)) = &n.kind
                && let Some(at) = &v.at
            {
                exported.insert(at.clone());
            }
        }
    }
    // How far a rail is across its length, or a non-rail terminal pin's
    // dimensions, where a via of a stated width's arrays lands on it, as a
    // conflict says, as the pin holds the via's pads.
    let mut held: HashMap<String, String> = HashMap::new();
    for n in &read.graph.nodes {
        let Some(Kind::Via(via)) = &n.kind else {
            continue;
        };
        let Some(at) = &via.at else {
            continue;
        };
        let Some(terminal) = terminals.get(at.as_str()) else {
            continue;
        };
        if rails.contains(at) && widened_by.contains_key(via.name.as_str()) {
            let up = read.upright.contains(at);
            let word = if up { "wide" } else { "tall" };
            let across = lowered_rows::across(&terminal.rect, up);
            held.insert(at.clone(), format!(", in a rail {} um {word}", um(across)));
        } else if read.terminal_pins.contains(at) && pad_sets.array_at.contains(at.as_str()) {
            let width = i128::from(terminal.rect.x1) - i128::from(terminal.rect.x0);
            let height = i128::from(terminal.rect.y1) - i128::from(terminal.rect.y0);
            held.insert(
                at.clone(),
                format!(", in a pin {} by {} um", um(width), um(height)),
            );
        }
    }
    let continuation_outward: HashMap<&str, &'static str> = read
        .continuation_anchors
        .iter()
        .map(|a| (a.pin.as_str(), a.outward))
        .collect();
    let window_of =
        |name: &str, terminal: &Shape, pick: &Pick| -> Result<Vec<Wide>, via_rows::Error> {
            let outward = continuation_outward.get(name).copied();
            let mut native: Vec<Region> = pad_sets
                .caps_of(name, pick)
                .iter()
                .filter(|s| s.layer == terminal.layer)
                .map(|s| {
                    let mut r = Region::of(&s.rect);
                    // A continuation segment leaves its anchor pin in `outward`
                    // direction; do not shrink the landing window against the
                    // outward half of the cap so short strips (`w/2 <= d < w`,
                    // including `d = w/2` with inset 0) stay feasible.
                    match outward {
                        Some("right") => r.x1 = r.x1.min(0),
                        Some("left") => r.x0 = r.x0.max(0),
                        Some("up") => r.y1 = r.y1.min(0),
                        Some("down") => r.y0 = r.y0.max(0),
                        _ => {}
                    }
                    r
                })
                .collect();
            native.extend(within.get(name).into_iter().flatten().copied());
            let mut centred = false;
            for v in pad_sets.choice_at.get(name).into_iter().flatten() {
                let (choice, cuts) = pad_sets.chosen_of.get(v.as_str()).expect("a via's choice");
                let Some(k) = picked(pick, &choice.name) else {
                    continue;
                };
                let inner = pad_sets
                    .option_within
                    .get(v.as_str())
                    .expect("a via's squares")[k];
                if let Some(inner) = inner {
                    native.push(inner);
                }
                centred |= rails.contains(name)
                    && !widened_by.contains_key(v.as_str())
                    && !via_choices::axes_of(&choice.options[k], cuts).is_empty();
            }
            let rail = held.get(name).map_or("", String::as_str);
            // Across the rail: in x where it stands upright, else in y.
            let axis = if read.upright.contains(name) {
                "x"
            } else {
                "y"
            };
            let centred = centred.then_some(axis);
            window(tech, held_rows, name, terminal, &native, centred, rail)
        };
    let landings = |name: &str| pad_sets.choices_at(&[name]);
    let has_nonrect = terminals
        .iter()
        .any(|(name, _)| read.nonrectangular_site(name).is_some());
    if !has_nonrect {
        via_rows::pin_windows(
            terminals,
            &landings,
            &pad_sets.caps,
            &exported,
            rails,
            &window_of,
            option_rows,
            constraints,
        )?;
        return Ok(BTreeSet::new());
    }
    let mut rect_terminals: Ordered<String, Shape> = Ordered::new();
    for (name, terminal) in terminals.iter() {
        if read.nonrectangular_site(name).is_none() {
            rect_terminals.insert(name.clone(), terminal.clone());
        }
    }
    via_rows::pin_windows(
        &rect_terminals,
        &landings,
        &pad_sets.caps,
        &exported,
        rails,
        &window_of,
        option_rows,
        constraints,
    )?;
    let mut handled_withins: BTreeSet<usize> = BTreeSet::new();
    for (name, terminal) in terminals.iter() {
        let Some(site) = read.nonrectangular_site(name) else {
            continue;
        };
        nonrectangular_window(
            read,
            held_rows,
            name,
            terminal,
            site,
            continuation_outward.get(name.as_str()).copied(),
            pad_sets,
            within,
            &exported,
            dry,
            &mut handled_withins,
            option_rows,
            constraints,
        )?;
    }
    Ok(handled_withins)
}

/// Each node where `anchors` holds it, across the rows from its pin's
/// row's offset, across the frames from its frame's, together with transverse
/// alignment and coinciding-bridge checks for opposing continuation anchors.
pub(super) fn anchored_nodes<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    for (node, axis, value, reason) in graph_rows::anchors(&read.continuation_anchors) {
        let variable = format!("{node}.{axis}");
        // A wire that continues a strip or rail starts at the strip's middle
        // across (moving with its row or frame) and inset along its end.
        let bases = if axis == "y" {
            &held_rows.pin_rows
        } else {
            &held_rows.pin_frames
        };
        let base = bases.get(node.as_str()).map_or("$zero", String::as_str);
        let value = value - i128::from(held_rows.rows_at.get(base).copied().unwrap_or(0));
        let named = names(&[&node]);
        constraints.add(base, &variable, value, &reason, &named, "")?;
        constraints.add(&variable, base, -value, &reason, &named, "")?;
    }
    if !read.continuation_anchors.is_empty() {
        let fixed = row_places::fixed_bases(held_rows.placed, &held_rows.free_rows)
            .map_err(Error::Layout)?;
        let by_pin: HashMap<&str, &proofs::ContinuationAnchor> = read
            .continuation_anchors
            .iter()
            .map(|a| (a.pin.as_str(), a))
            .collect();
        let mut checked_pairs: BTreeSet<(String, String)> = BTreeSet::new();
        for a in &read.continuation_anchors {
            let Some((other_pin, seg_count)) = &a.meets_pin else {
                continue;
            };
            let Some(&b) = by_pin.get(other_pin.as_str()) else {
                continue;
            };
            let pair_key = if a.pin <= b.pin {
                (a.pin.clone(), b.pin.clone())
            } else {
                (b.pin.clone(), a.pin.clone())
            };
            if !checked_pairs.insert(pair_key) {
                continue;
            }
            // Canonical ordering of offers for order-independent diagnostics.
            let (first, second) = if (&a.offer_label, &a.pin) <= (&b.offer_label, &b.pin) {
                (a, b)
            } else {
                (b, a)
            };
            let (ax, ay, _) = graph_rows::anchor_point(first);
            let (bx, by, _) = graph_rows::anchor_point(second);

            // 1. Transverse alignment across shared continuation path.
            let (transverse_axis, at, bt, span_a, span_b) = if first.upright {
                (
                    "x",
                    ax,
                    bx,
                    (first.strip.x0, first.strip.x1),
                    (second.strip.x0, second.strip.x1),
                )
            } else {
                (
                    "y",
                    ay,
                    by,
                    (first.strip.y0, first.strip.y1),
                    (second.strip.y0, second.strip.y1),
                )
            };
            let t_bases = if transverse_axis == "y" {
                &held_rows.pin_rows
            } else {
                &held_rows.pin_frames
            };
            let base_a = t_bases
                .get(first.pin.as_str())
                .map_or("$zero", String::as_str);
            let base_b = t_bases
                .get(second.pin.as_str())
                .map_or("$zero", String::as_str);
            let off_a = i128::from(held_rows.rows_at.get(base_a).copied().unwrap_or(0));
            let off_b = i128::from(held_rows.rows_at.get(base_b).copied().unwrap_or(0));
            let a_in_base = at - off_a;
            let b_in_base = bt - off_b;
            if let Some(fixed_delta) = fixed.fixed_delta(transverse_axis, base_a, base_b) {
                let actual_diff = (b_in_base + fixed_delta) - a_in_base;
                if actual_diff != 0 {
                    return Err(Error::Layout(format!(
                        "shared continuation path between {} (terminal {}, {transverse_axis} = \
                         [{} um, {} um]) and {} (terminal {}, {transverse_axis} = [{} um, {} um]) \
                         cannot align: their relative {transverse_axis} positions are fixed and \
                         differ by {} um",
                        first.offer_label,
                        first.pin,
                        um(i128::from(span_a.0)),
                        um(i128::from(span_a.1)),
                        second.offer_label,
                        second.pin,
                        um(i128::from(span_b.0)),
                        um(i128::from(span_b.1)),
                        um(actual_diff.abs())
                    )));
                }
            } else {
                let reason = format!(
                    "continuations of {} ({}) and {} ({}) align on {transverse_axis}",
                    first.offer_label, first.pin, second.offer_label, second.pin
                );
                let named = names(&[&first.pin, &second.pin]);
                let rhs = a_in_base - b_in_base;
                constraints.add(base_a, base_b, rhs, &reason, &named, "")?;
                constraints.add(base_b, base_a, -rhs, &reason, &named, "")?;
            }

            // 2. Longitudinal coinciding / too-short explicit bridge check when fixed.
            let (low_end, high_end) = if matches!(a.outward, "right" | "up") {
                (a, b)
            } else {
                (b, a)
            };
            let (lx, ly, _) = graph_rows::anchor_point(low_end);
            let (hx, hy, _) = graph_rows::anchor_point(high_end);
            let (long_axis, lo_coord, hi_coord) = if low_end.upright {
                ("y", ly, hy)
            } else {
                ("x", lx, hx)
            };
            let l_bases = if long_axis == "y" {
                &held_rows.pin_rows
            } else {
                &held_rows.pin_frames
            };
            let base_lo = l_bases
                .get(low_end.pin.as_str())
                .map_or("$zero", String::as_str);
            let base_hi = l_bases
                .get(high_end.pin.as_str())
                .map_or("$zero", String::as_str);
            let off_lo = i128::from(held_rows.rows_at.get(base_lo).copied().unwrap_or(0));
            let off_hi = i128::from(held_rows.rows_at.get(base_hi).copied().unwrap_or(0));
            if let Some(fixed_delta) = fixed.fixed_delta(long_axis, base_lo, base_hi) {
                let delta = ((hi_coord - off_hi) + fixed_delta) - (lo_coord - off_lo);
                let grid = i128::from(read.tech.grid());
                let min_len = i128::try_from(*seg_count).unwrap_or(1) * grid;
                if delta == 0 {
                    return Err(Error::Layout(format!(
                        "explicit continuation bridge between {} (terminal {}) and {} (terminal \
                         {}): both continuation anchors coincide at {long_axis} = {} um (strip \
                         depth equals half width); join the abutting ends directly at the seam \
                         without an explicit bridge segment, or leave a gap of at least one grid \
                         step ({} nm)",
                        first.offer_label,
                        first.pin,
                        second.offer_label,
                        second.pin,
                        um(lo_coord),
                        read.tech.grid()
                    )));
                }
                if delta < min_len {
                    return Err(Error::Layout(format!(
                        "explicit continuation bridge between {} (terminal {}, anchor {long_axis} \
                         = {} um) and {} (terminal {}, anchor {long_axis} = {} um) has fixed \
                         anchor separation {} um, less than the minimum positive bridge length \
                         ({} nm)",
                        low_end.offer_label,
                        low_end.pin,
                        um(lo_coord),
                        high_end.offer_label,
                        high_end.pin,
                        um(hi_coord),
                        um(delta),
                        min_len
                    )));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "pin_windows_tests.rs"]
mod tests;
