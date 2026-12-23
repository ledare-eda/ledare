// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the rows of transistors are held to and give beyond their drawing:
//! their fingers' widths, the room of their untaken contacts, the heads that
//! statements of single cuts name, and their dummies' MOSFETs.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use circuit_rust_proto::ledare::Mosfet;
use devices::{Rect, Shape, mos};
use python_format::{format_g, true_divide};
use tech::{LeastRows, Tech};

use super::prepare::PreparedFrame;
use super::{Failure, Given, Placing, um2};
use crate::checking::Problem;
use crate::planning::{self, MosRow};
use crate::{Error, Result, building};

/// Check every planned transistor row in `prepared` for fingers too narrow
/// for their contacts or butted taps on `tech`, returning structured
/// [`Problem`]s in declaration row order and left-to-right first-appearance
/// order within each row (upgrading a repeated device's problem to its
/// strictest limit in that row).
pub(super) fn check_frame_widths(
    tech: &Tech,
    prepared: &PreparedFrame<'_>,
) -> Result<Vec<Problem>> {
    let mut problems: Vec<Problem> = Vec::new();
    // `prepared.planned` stands in reverse order of `prepared.cells` (bottom up).
    for (cell_index, row) in prepared.planned.iter().rev().enumerate() {
        let planning::Row::Mos(plan) = row else {
            continue;
        };
        // A mixed frame's row by its own view (proposals/done/mosfet_classes.md,
        // step 6).
        let tech = if prepared.mixed.is_some() {
            prepared.view(cell_index)
        } else {
            tech
        };
        // Record every device's first appearance in left-to-right declaration
        // order across the full planned row so repeated devices keep their
        // declaration order even when an earlier occurrence passes and a
        // later one fails.
        let mut order: Vec<String> = Vec::new();
        let mut first_seen: BTreeSet<String> = BTreeSet::new();
        let mut note = |device: &str| {
            if first_seen.insert(device.to_string()) {
                order.push(device.to_string());
            }
        };
        if plan.symmetric {
            for g in &plan.groups {
                note(&g.device);
            }
            for g in plan.images.iter().rev() {
                note(&g.device);
            }
        } else {
            for g in &plan.groups {
                note(&g.device);
            }
        }
        let mut strictest: BTreeMap<String, mos::NarrowFinger> = BTreeMap::new();
        let mut record = |found: mos::NarrowFinger| match strictest.get_mut(&found.device) {
            Some(existing) if found.least > existing.least => *existing = found,
            Some(_) => {}
            None => {
                strictest.insert(found.device.clone(), found);
            }
        };
        if plan.symmetric {
            for found in mos::narrow_fingers(tech, &plan.groups, &plan.marks, plan.butted, true)? {
                record(found);
            }
            for found in mos::narrow_fingers(tech, &plan.images, &plan.marks, plan.butted, true)?
                .into_iter()
                .rev()
            {
                record(found);
            }
        } else {
            for found in mos::narrow_fingers(tech, &plan.groups, &plan.marks, plan.butted, false)? {
                record(found);
            }
        }
        for device in order {
            if let Some(found) = strictest.remove(&device) {
                problems.push(Problem {
                    path: format!("rows[{cell_index}]"),
                    wrong: format!(
                        "{} has fingers {} nm wide, {}",
                        found.device, found.width, found.reason
                    ),
                    valid: format!("widen its fingers to at least {} nm", found.least),
                });
            }
        }
    }
    Ok(problems)
}

/// What a row drawn with the untaken nets `nets`, row `name`, lacks of
/// them, in words that say how to give it room or take it, a diagram's
/// words, or a script's where `script`; None where it lacks nothing. Of each
/// net, in turn: a shape of its contacts' top strap, `m1`, that stands
/// nearer another net's `m1` of the whole row than Ledare's drawn space,
/// which the rows draw all of their metal at (`least`'s, as a block's
/// `allow_min_space` states it of the rows' poly and diffusion, never of their
/// metal), or nearer another of its own net's, which it doesn't touch, than
/// the layer's space, as a half row's growth can't see across its axis,
/// which the placement and the lowering then take as drawn; and a piece of
/// the net's `m1`, merged, under the layer's least area, as its region held
/// no pad that kept those spaces within the half row
/// (`mos::RowOptions::untaken`). The row's other metal is found through an
/// index, each untaken shape against those near it alone.
pub(super) fn untaken_room(
    tech: &Tech,
    least: LeastRows,
    built: &mos::Row,
    nets: &[String],
    name: &str,
    script: bool,
) -> Placing<Option<String>> {
    let layer = "m1";
    let area_least = tech.area(layer).map_err(Error::from)?;
    if area_least <= 0 || nets.is_empty() {
        return Ok(None);
    }
    let space = tech.space(layer, None).map_err(Error::from)?;
    let drawn = tech.drawn_space(layer, None, least).map_err(Error::from)?;
    let take = |net: &str| {
        if script {
            format!(
                "or take it by routing of its own, a segment or an access from \
                 `contacts({name}, \"{net}\")`"
            )
        } else {
            format!(
                "or take it by a wire of its own, \
                 `track(wire(net(\"{net}\"), contacts({name})))`"
            )
        }
    };
    let metal: Vec<&Shape> = built.shapes.iter().filter(|s| s.layer == layer).collect();
    let rects: Vec<Rect> = metal.iter().map(|s| s.rect).collect();
    let index = cut_connections::Index::new(&rects);
    let reach = drawn.max(space);
    let um = |nm: i64| format_g(true_divide(nm, 1000));
    let mut by_net: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, shape) in metal.iter().enumerate() {
        by_net.entry(shape.net.as_str()).or_default().push(k);
    }
    for net in nets {
        let own = by_net
            .get(net.as_str())
            .map(Vec::as_slice)
            .unwrap_or_default();
        for &k in own {
            let shape = metal[k];
            let near = index.near(&shape.rect.grown(reach, reach).map_err(Failure::from)?);
            for j in near {
                let other = metal[j];
                let same = other.net == *net;
                if j == k || (same && shape.rect.touches(&other.rect)) {
                    continue;
                }
                let by = if same { space } else { drawn };
                let (gx, gy) = shape.rect.gaps(&other.rect);
                let squared = u128::from(gx) * u128::from(gx) + u128::from(gy) * u128::from(gy);
                if !shape.rect.touches(&other.rect)
                    && squared >= u128::from(by.unsigned_abs()).pow(2)
                {
                    continue;
                }
                let (figure, whose) = if same {
                    (format!("{layer}'s space"), format!("more of {net}'s"))
                } else {
                    (
                        "the space at which the rows draw it".to_string(),
                        format!("{}'s", other.net),
                    )
                };
                return Ok(Some(format!(
                    "its contact on {net}, which no wire, rail or strap takes, has {layer} \
                     that stands {} um from {whose}, under {figure}, {} um, where its pad grew \
                     to {layer}'s least area: give it room, with wider fingers or apart from \
                     that metal, {}",
                    format_g(true_divide((squared as f64).sqrt().round() as i64, 1000)),
                    um(by),
                    take(net),
                )));
            }
        }
        let piece_rects: Vec<Rect> = own.iter().map(|&k| rects[k]).collect();
        for group in geometry::regions(&piece_rects) {
            let piece: Vec<Rect> = group.iter().map(|&k| piece_rects[k]).collect();
            let area = geometry::union_area(&piece).unwrap_or(i128::MAX);
            if area >= i128::from(area_least) {
                continue;
            }
            return Ok(Some(format!(
                "its contact on {net}, which no wire, rail or strap takes, has {layer} of {} \
                 over it, under {layer}'s least area, {}, and its region of diffusion holds \
                 none that keeps its space from the row's other {layer}: give it room, with \
                 wider fingers, {}",
                um2(area),
                um2(i128::from(area_least)),
                take(net),
            )));
        }
    }
    Ok(None)
}

/// The pins of `terminals`, a transistor row's named `name`, as the rows
/// name them: each `<name>.<net>.<side>.<i>`, `i` its place among them all
/// from 0, sorted by side, net and its strap's centre across, so that a
/// head's pin is "pair.inp.gate.0", and a row's gate terminals of a net
/// stand left to right.
pub(super) fn pin_names<'t>(
    name: &str,
    terminals: &'t [mos::Terminal],
) -> Vec<(String, &'t mos::Terminal)> {
    let mut sorted: Vec<&mos::Terminal> = terminals.iter().collect();
    sorted.sort_by(|a, b| (a.side, &a.net, a.strap.cx()).cmp(&(b.side, &b.net, b.strap.cx())));
    sorted
        .into_iter()
        .enumerate()
        .map(|(i, t)| (format!("{name}.{}.{}.{i}", t.net, t.side), t))
        .collect()
}

/// Of each of `upright`'s rows, `rows` in turn (each a transistor row's
/// plan or a tap row's) and named as `names` gives, the heads that
/// `single_at` names by their pins ([`pin_names`]), which the row draws with
/// one cut: each by its gate net and its place among the row's gate
/// terminals of that net, left to right (`building::build_mos_with`); none
/// of a tap row. A mirrored row's named head whose image across its axis,
/// the gate terminal at the mirrored place, is neither named nor on a net
/// of `single`, is refused at the row's declaration, as the halves of a
/// mirrored row are drawn alike: each problem in `refused`'s words.
pub(super) fn named_heads(
    upright: &[mos::Row],
    rows: &[planning::Row],
    names: &[String],
    single_at: &[String],
    single: &[String],
    refused: impl Fn(usize, String) -> Failure,
) -> Placing<Vec<Vec<(String, usize)>>> {
    let mut found = Vec::with_capacity(upright.len());
    for (k, (row, plan)) in upright.iter().zip(rows).enumerate() {
        let planning::Row::Mos(plan) = plan else {
            found.push(Vec::new());
            continue;
        };
        let pins: Vec<(String, &mos::Terminal)> = pin_names(&names[k], &row.terminals)
            .into_iter()
            .filter(|(_, t)| t.side == "gate")
            .collect();
        let named = |pin: &str| single_at.iter().any(|n| n == pin);
        let mut heads = Vec::new();
        for (pin, terminal) in pins.iter().filter(|(pin, _)| named(pin)) {
            if plan.symmetric
                && let Some((image, held)) = pins.iter().find(|(_, t)| {
                    (t.strap.x0, t.strap.x1) == (-terminal.strap.x1, -terminal.strap.x0)
                })
                && !named(image)
                && !single.contains(&held.net)
            {
                return Err(refused(
                    k,
                    format!(
                        "the layout's single cuts name its head {pin} but not that head's \
                         image across the row's axis, {image}: name it too, as a mirrored \
                         row's halves are drawn alike"
                    ),
                ));
            }
            let place = (pins.iter())
                .filter(|(_, t)| t.net == terminal.net)
                .position(|(p, _)| p == pin)
                .expect("a pin of its own net");
            heads.push((terminal.net.clone(), place));
        }
        found.push(heads);
    }
    Ok(found)
}

/// The rows' MOSFETs of their dummies, those on one set of nets and of one
/// size as one with their fingers added up (`building::gathered`).
pub(super) fn gathered(dummies: &[Mosfet]) -> Vec<Mosfet> {
    let keys: Vec<(building::DummyKey, i64)> = dummies
        .iter()
        .map(|m| {
            (
                (
                    m.d.clone(),
                    m.g.clone(),
                    m.s.clone(),
                    m.b.clone(),
                    m.cell.clone(),
                    m.device_class.clone(),
                    i64::from(m.polarity.to_i32()),
                    m.finger_width_nm,
                    m.length_nm,
                ),
                i64::from(m.fingers),
            )
        })
        .collect();
    building::gathered(&keys)
        .into_iter()
        .map(|(first, fingers)| {
            let mut mosfet = dummies[first].clone();
            mosfet.fingers = i32::try_from(fingers).expect("fingers within 32 bits");
            mosfet
        })
        .collect()
}

/// A row's dummies' MOSFETs: a group that it was given, by its index among
/// the row's groups and then its images, the schematic's MOSFET of its
/// device, else the one that the row made (mos.py's `_dummy`).
pub(super) fn dummies_of(given: &Given<'_>, row: &mos::Row, plan: Option<&MosRow>) -> Vec<Mosfet> {
    let groups: Vec<&devices::mos::Group> = plan
        .map(|p| p.groups.iter().chain(&p.images).collect())
        .unwrap_or_default();
    row.dummies
        .iter()
        .map(|dummy| match dummy {
            mos::Dummy::Given(i) => given.devices[&groups[*i].device].clone(),
            mos::Dummy::Made(g) => Mosfet {
                d: g.d.clone(),
                g: g.g.clone(),
                s: g.s.clone(),
                b: g.b.clone(),
                cell: g.cell.clone(),
                device_class: g.device_class.clone(),
                polarity: buffa::EnumValue::from(g.polarity),
                finger_width_nm: g.width,
                length_nm: g.length,
                fingers: i32::try_from(g.fingers).expect("fingers within 32 bits"),
                multiplier: 1,
                ..Default::default()
            },
        })
        .collect()
}

#[cfg(test)]
#[path = "transistor_rows_tests.rs"]
mod tests;
