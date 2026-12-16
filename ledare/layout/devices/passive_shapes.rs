// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The strips of a PDK's resistors and the plates of its MIM capacitors
//! among a cell's shapes, as the descriptor's layout rules draw them, which
//! passive_shapes.py calls through ledare.layout._core
//! (proposals/done/layout_in_rust.md, step 3; passive_shapes.py's docstring
//! says who reads them and why).
//!
//! The words and the orders are the Python's: the body layers, and the
//! plate and bottom layers, in their names' order, as Python's `sorted`
//! orders strs, each layer's shapes by their indices, a strip's sides left,
//! right, bottom and top, and the nets of a refusal in their names' order.
//!
//! It also gives the markers that tell apart PDK classes drawn on the same
//! layers, which the electromigration inlets and the passives' units read
//! over a strip or a plate (`distinguishing_markers`).

use geometry::Rect;
use pdk_rust_proto::ledare::{CapacitorLayout, ResistorLayout, marker};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A shape as these read it: its layer, rectangle and net, "" for none.
#[derive(Clone, Copy, Debug)]
pub struct Shape<'a> {
    pub layer: &'a str,
    pub rect: Rect,
    pub net: &'a str,
}

/// Which way a strip's current runs: along x, from a head on its left to one
/// on its right, or along y, from below to above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    X,
    Y,
}

impl Direction {
    /// Its word, Python's `Direction`.
    pub fn word(self) -> &'static str {
        match self {
            Direction::X => "x",
            Direction::Y => "y",
        }
    }

    /// The ends that a strip's heads are on, its start first (`ENDS`).
    fn ends(self) -> (Side, Side) {
        match self {
            Direction::X => (Side::Left, Side::Right),
            Direction::Y => (Side::Bottom, Side::Top),
        }
    }
}

/// A side of a body, in the order that the Python's `SIDES` gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Bottom,
    Top,
}

const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Bottom, Side::Top];

impl Side {
    /// How a problem names it (`NAMES`).
    fn name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
            Side::Bottom => "lower end",
            Side::Top => "upper end",
        }
    }
}

/// A resistor's strip, by its shapes' indices: its body, and the heads on
/// its start and on its end, each end's of one net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strip {
    pub body: usize,
    pub direction: Direction,
    pub start: Vec<usize>,
    pub end: Vec<usize>,
}

/// A MIM capacitor's top plate and the shapes of its bottom plate under it,
/// of one net, by their indices, the first lowest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plate {
    pub top: usize,
    pub bottoms: Vec<usize>,
}

/// Each strip of `shapes`, by `resistors`, each resistor layout's body
/// layer and head layer, and each other body, by its index, with what is
/// wrong with it. A strip is a shape of a body layer without a net, with
/// shapes of a head layer of a layout that draws that body, of a net,
/// touching it at each of two opposite ends; heads on one end alone, on
/// more than two sides, or of two nets on one end, are no strip's.
pub fn strips(
    shapes: &[Shape<'_>],
    resistors: &[(&str, &str)],
) -> (Vec<Strip>, Vec<(usize, String)>) {
    let mut found = Vec::new();
    let mut problems = Vec::new();
    // Each body layer with the head layers of every layout that draws it,
    // in the body layers' order.
    let mut layers: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (body, head) in resistors {
        layers.entry(body).or_default().insert(head);
    }
    for (body_layer, head_layers) in &layers {
        let heads: Vec<usize> = (shapes.iter().enumerate())
            .filter(|(_, s)| head_layers.contains(s.layer) && !s.net.is_empty())
            .map(|(k, _)| k)
            .collect();
        for (k, shape) in shapes.iter().enumerate() {
            if shape.layer != *body_layer || !shape.net.is_empty() {
                continue;
            }
            let beside = |side: Side| -> Vec<usize> {
                (heads.iter().copied())
                    .filter(|&j| touching(&shape.rect, side, &shapes[j].rect))
                    .collect()
            };
            let by_side: Vec<(Side, Vec<usize>)> = SIDES.iter().map(|&s| (s, beside(s))).collect();
            let at = |side: Side| &by_side.iter().find(|(s, _)| *s == side).expect("a side").1;
            let ends: Vec<Direction> = ([Direction::X, Direction::Y].into_iter())
                .filter(|d| {
                    let (first, second) = d.ends();
                    !at(first).is_empty() && !at(second).is_empty()
                })
                .collect();
            let others: Vec<Side> = (by_side.iter())
                .filter(|(_, heads)| !heads.is_empty())
                .map(|(side, _)| *side)
                .collect();
            if ends.len() != 1 || others.len() != 2 {
                let mut names: Vec<&str> = others.iter().map(|s| s.name()).collect();
                if names.is_empty() {
                    names.push("no side");
                }
                let where_ = match names.split_last() {
                    Some((last, rest)) if !rest.is_empty() => {
                        format!("{} and {last}", rest.join(", "))
                    }
                    _ => names[0].to_owned(),
                };
                problems.push((k, format!("heads on {where_}, not on two opposite ends")));
                continue;
            }
            let direction = ends[0];
            let (first, second) = direction.ends();
            let mut wrong = false;
            for side in [first, second] {
                let nets: BTreeSet<&str> = at(side).iter().map(|&j| shapes[j].net).collect();
                if nets.len() > 1 {
                    let nets: Vec<&str> = nets.into_iter().collect();
                    problems.push((
                        k,
                        format!("heads of {} on its {}", nets.join(" and "), side.name()),
                    ));
                    wrong = true;
                    break;
                }
            }
            if !wrong {
                found.push(Strip {
                    body: k,
                    direction,
                    start: at(first).clone(),
                    end: at(second).clone(),
                });
            }
        }
    }
    (found, problems)
}

/// Each MIM capacitor's top plate of `shapes`, by `capacitors`, each
/// capacitor layout's plate layer and bottom layer, over its bottom plate,
/// and each other top plate, by its index, with what is wrong with it. A
/// plate is a shape of a plate layer, of a net, whose shapes of its layout's
/// bottom layer that overlap it by a positive area are all of one net: they
/// need not enclose it (the fill's exclusion checks its own containment).
pub fn plates(
    shapes: &[Shape<'_>],
    capacitors: &[(&str, &str)],
) -> (Vec<Plate>, Vec<(usize, String)>) {
    let mut found = Vec::new();
    let mut problems = Vec::new();
    let layouts: BTreeSet<(&str, &str)> = capacitors.iter().copied().collect();
    for (plate_layer, bottom_layer) in layouts {
        let bottoms: Vec<usize> = (shapes.iter().enumerate())
            .filter(|(_, s)| s.layer == bottom_layer && !s.net.is_empty())
            .map(|(k, _)| k)
            .collect();
        for (k, shape) in shapes.iter().enumerate() {
            if shape.layer != plate_layer || shape.net.is_empty() {
                continue;
            }
            let under: Vec<usize> = (bottoms.iter().copied())
                .filter(|&j| shapes[j].rect.overlaps(&shape.rect))
                .collect();
            let nets: BTreeSet<&str> = under.iter().map(|&j| shapes[j].net).collect();
            if nets.len() != 1 {
                let nets: Vec<&str> = nets.into_iter().collect();
                let named = if nets.is_empty() {
                    "no".to_owned()
                } else {
                    nets.join(" and ")
                };
                problems.push((
                    k,
                    format!("over {named} {bottom_layer} of a net, its bottom plate, not one"),
                ));
                continue;
            }
            found.push(Plate {
                top: k,
                bottoms: under,
            });
        }
    }
    (found, problems)
}

/// Marker layers that cover a resistor layout's body rectangle (BODY and STRIP
/// markers; HEADS markers stop at the body's ends).
pub fn resistor_body_markers(layout: &ResistorLayout) -> BTreeSet<&str> {
    layout
        .markers
        .iter()
        .filter(|m| {
            matches!(
                m.part.as_known(),
                Some(marker::Part::BODY | marker::Part::STRIP)
            )
        })
        .map(|m| m.layer.as_str())
        .collect()
}

/// Marker layers declared on a capacitor layout.
pub fn capacitor_markers(layout: &CapacitorLayout) -> BTreeSet<&str> {
    layout.markers.iter().map(|m| m.layer.as_str()).collect()
}

/// Whether `rects` on one marker layer completely cover `rect`.
pub fn layer_covers(rects: &[Rect], rect: &Rect) -> bool {
    let mut overlapping = Vec::new();
    for &r in rects {
        if r.contains(rect) {
            return true;
        }
        if r.overlaps(rect) {
            overlapping.push(r);
        }
    }
    if overlapping.is_empty() {
        return false;
    }
    geometry::covered::<()>(rect, overlapping.into_iter().map(Ok)).unwrap_or(false)
}

/// Marker layers that differ across `competing` entries (present in some,
/// absent in others).
pub fn distinguishing_markers<'a, T>(competing: &[(T, BTreeSet<&'a str>)]) -> BTreeSet<&'a str> {
    let mut all: BTreeSet<&str> = BTreeSet::new();
    for (_, markers) in competing {
        all.extend(markers.iter().copied());
    }
    all.into_iter()
        .filter(|layer| !competing.iter().all(|(_, m)| m.contains(layer)))
        .collect()
}

/// Marker layers in `diff` that completely cover `rect`, of `by_layer`, the
/// unlabelled shapes' rectangles by their layer.
pub fn present_markers<'a>(
    diff: &BTreeSet<&'a str>,
    by_layer: &HashMap<&str, Vec<Rect>>,
    rect: &Rect,
) -> BTreeSet<&'a str> {
    diff.iter()
        .copied()
        .filter(|layer| {
            by_layer
                .get(layer)
                .is_some_and(|rects| layer_covers(rects, rect))
        })
        .collect()
}

/// Whether `markers` agrees with `present` on every distinguishing layer in
/// `diff`.
pub fn markers_match(
    markers: &BTreeSet<&str>,
    diff: &BTreeSet<&str>,
    present: &BTreeSet<&str>,
) -> bool {
    diff.iter()
        .all(|layer| markers.contains(layer) == present.contains(layer))
}

/// Whether `head` touches `body` on `side`: reaches its edge there from
/// outside, along a stretch of it.
fn touching(body: &Rect, side: Side, head: &Rect) -> bool {
    let (c, r) = (body, head);
    let overlap =
        |a0: i64, a1: i64, b0: i64, b1: i64| i128::from(a1.min(b1)) - i128::from(a0.max(b0)) > 0;
    match side {
        Side::Left => overlap(r.y0, r.y1, c.y0, c.y1) && r.x0 < c.x0 && c.x0 <= r.x1,
        Side::Right => overlap(r.y0, r.y1, c.y0, c.y1) && r.x0 <= c.x1 && c.x1 < r.x1,
        Side::Bottom => overlap(r.x0, r.x1, c.x0, c.x1) && r.y0 < c.y0 && c.y0 <= r.y1,
        Side::Top => overlap(r.x0, r.x1, c.x0, c.x1) && r.y0 <= c.y1 && c.y1 < r.y1,
    }
}

#[cfg(test)]
#[path = "passive_shapes_tests.rs"]
mod tests;
