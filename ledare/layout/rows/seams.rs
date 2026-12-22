// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The spaces that a row of cells keeps between two cells across a seam
//! (decisions/routing.md, "At a seam between two cells, each pair of their
//! shapes keeps the largest space ..."): between a shape of one cell and a shape of the other, the largest
//! space that any rule of the PDK asks between their layers, whatever the
//! shapes' widths, nets, overlaps or merging, as the decks read layers, by
//! their GDS layers ([`space`]). Over-spacing is safe; a cell that must sit
//! tight beside another states it, edge to edge.
//!
//! The descriptor's own figures give most of them: a layer's least space,
//! its wide metal's (whatever the metal's width), the relaxed space at
//! which the layout draws metal, a cut's and its arrays' space, a rule's
//! space between two layers, and a MIM capacitor's top plate's spaces. A
//! MIM capacitor's bottom plate's space from other metal of its layer is
//! the one rule that the table reads by the shapes, not their layers
//! alone: it holds of a shape of a piece of metal that holds a shape under
//! a top plate, the plate as the decks merge it, and of no other metal of
//! the layer, though its cell draws a capacitor (`stacking::bottom_plates`,
//! read as `spacing::capacitor_spaces` reads a plate, [`apart`], [`reach`]).
//! `LayoutRules.seam_spaces` gives what the decks ask beyond those,
//! each with the rules that ask it, read from the decks and the rule
//! ledgers. A rule
//! that measures a shape within a layer, as a gate within poly or a poly
//! contact within its contact, is held between that layer and the other:
//! a shape within a layer stands at least as far from another as the layer
//! does. A rule whose shapes only one marker makes, as a poly resistor's
//! poly, which resistor poly is wherever it touches the marker, holds where
//! either side draws that marker (`SeamSpace.when`); and a marker that makes
//! of what it touches a shape of its own rules, as poly.res makes resistor
//! poly of all the poly that it touches, keeps from the other cell's shapes
//! of that layer the space that its rules ask of what it makes, so that it
//! touches none of them and no cell's shape is another's marked shape: the
//! scoping by `when` then holds for the cells' own shapes. A parent draws no
//! marker over its children, only its wires.
//!
//! Rows one above the other, where a row of cells is one of them or stands
//! between them, keep the same spaces between their shapes where they face
//! ([`clearance_above`]), a row of transistors' or taps' implant and well
//! among them as drawn, but the metal of a meet's pins, which joins.
//!
//! The via arrays' reach is the cuts' own fixed point
//! (`stacking::clear_of_arrays`), past these. A row of cells' bound keeps
//! these spaces from the routing too, by the routing's layer, and a cell's
//! pin refuses a via's cut that its cell's shapes stand too near
//! (`instances::bound_spaces`, `instances::no_cuts`);
//! `CapacitorLayout.forbidden_bottom_cuts` gives
//! the cuts that a PDK's decks refuse on a MIM capacitor's bottom plate
//! metal, which no space holds.

use std::collections::{BTreeMap, BTreeSet};

use devices::{Rect, Shape};
use geometry::Intervals;
use placed::cell_rules;
use tech::{LeastRows, Tech};

use crate::Result;
use crate::stacking::reached;

/// `layer` and every layer of the descriptor on its GDS layer, which the
/// decks can't tell apart from it (`placed::cell_rules::aliases`).
pub fn aliases<'a>(tech: &'a Tech, layer: &'a str) -> Vec<&'a str> {
    cell_rules::aliases(tech, layer)
}

/// The largest space that any rule of `tech`'s PDK asks between a shape on
/// `layer` and one on `other` of another cell, whatever their widths, nets,
/// overlaps or merging, `present` the layers that either side draws: the
/// seam's table, which the frames' facing reads too
/// (`placed::cell_rules::space`).
pub fn space(
    tech: &Tech,
    least: LeastRows,
    layer: &str,
    other: &str,
    present: &BTreeSet<&str>,
) -> Result<i64> {
    Ok(cell_rules::space(tech, least, layer, other, present)?)
}

/// The [`space`] that the seam's table holds between shapes on `layer`
/// itself, but for what a shape's piece of metal or its cuts' arrays
/// decide (`placed::cell_rules::beyond_pieces`).
pub(crate) fn beyond_pieces(
    tech: &Tech,
    least: LeastRows,
    layer: &str,
    present: &BTreeSet<&str>,
) -> Result<i64> {
    Ok(cell_rules::beyond_pieces(tech, least, layer, present)?)
}

/// How far `right` must move right, from where it stands, for each of its
/// shapes to stand from each of `left`'s that it faces, nearer vertically
/// than that space, the [`space`] between their layers, as
/// `spacing::clearance` holds a space. Only the shapes within the largest
/// such space of the seam's two sides can ask for anything, which the
/// search keeps to. 0 where none asks for more; refused past
/// [`crate::stacking::REACH`].
pub fn clearance(tech: &Tech, least: LeastRows, left: &[Shape], right: &[Shape]) -> Result<i64> {
    apart(tech, least, left, right, false, &|_, _| false)
}

/// How far `above` must move up, from where it stands, for each of its
/// shapes to stand above each of `below`'s that it faces, nearer across
/// than that space, the [`space`] between their layers, as [`clearance`]
/// holds cells side by side: rows one above the other where a row of cells
/// is one of them or stands between them (`stacking::cells_gap`), `below`
/// and `above` each a row's shapes, a row of transistors' or taps' with its
/// implant and well as drawn, so that the layers that either draws are
/// those present. But a shape of `below` and one of `above` that `joined`
/// takes for one conductor, by their indices, keep none, as the metal
/// of a meet's pins, which the meet's own check holds where the rows
/// meet (`native::meets::touching`); `joined` a relation, as [`apart`] reads
/// it. 0 where none asks for more; refused past [`crate::stacking::REACH`].
pub fn clearance_above(
    tech: &Tech,
    least: LeastRows,
    below: &[Shape],
    above: &[Shape],
    joined: &dyn Fn(usize, usize) -> bool,
) -> Result<i64> {
    apart(tech, least, below, above, true, joined)
}

/// The [`space`] between each layer of `first` and each of `second`, the
/// layers that either draws present.
fn spaces<'a>(
    tech: &Tech,
    least: LeastRows,
    first: &'a [Shape],
    second: &'a [Shape],
) -> Result<BTreeMap<(&'a str, &'a str), i64>> {
    let present: BTreeSet<&str> = first
        .iter()
        .chain(second)
        .map(|s| s.layer.as_str())
        .collect();
    let before: BTreeSet<&str> = first.iter().map(|s| s.layer.as_str()).collect();
    let after: BTreeSet<&str> = second.iter().map(|s| s.layer.as_str()).collect();
    let mut found = BTreeMap::new();
    for a in &before {
        for b in &after {
            found.insert((*a, *b), space(tech, least, a, b, &present)?);
        }
    }
    Ok(found)
}

/// The largest [`space`] between a layer of `first` and one of `second`,
/// and a MIM capacitor's bottom plate's space where either side's bottom
/// plate metal ([`plates`]) is on a layer that the other draws: two of
/// their shapes that stand that far apart or more keep every rule between
/// them. 0 where either draws nothing.
pub fn reach(tech: &Tech, least: LeastRows, first: &[Shape], second: &[Shape]) -> Result<i64> {
    let mut most = spaces(tech, least, first, second)?
        .into_values()
        .max()
        .unwrap_or(0);
    for (side, other) in [(first, second), (second, first)] {
        for (s, space) in side.iter().zip(plates(tech, side)) {
            if space > most && other.iter().any(|t| t.layer == s.layer) {
                most = space;
            }
        }
    }
    Ok(most)
}

/// Of `shapes`, each one's space as a MIM capacitor's bottom plate metal
/// from other metal of its layer, 0 where it is none: a shape of a piece of
/// its layer's metal that holds a shape under a top plate, as the decks
/// merge the plate, and no other ([`crate::stacking::bottom_plates`]).
fn plates(tech: &Tech, shapes: &[Shape]) -> Vec<i64> {
    crate::stacking::bottom_plates(tech, shapes)
}

/// How far `second` must move right, or where `up`, up, from where it
/// stands, for each of its shapes to stand the [`space`] between their
/// layers from each of `first`'s that it faces, nearer across the way that
/// it moves than that space, but those that `joined` takes for one
/// conductor ([`clearance`], [`clearance_above`]). Only the shapes within
/// the largest such space of the seam's two sides can ask for anything,
/// and of those only two within it of each other across, which the search
/// keeps to ([`Intervals`]); each pair's space is read by its layers' places
/// among each side's, not their names. `joined` is a relation, the same
/// answer for the same two shapes whenever it is asked, as every caller's
/// is: it is asked of the pairs that the search reads alone, in no order
/// that the answer depends on.
pub(crate) fn apart(
    tech: &Tech,
    least: LeastRows,
    first: &[Shape],
    second: &[Shape],
    up: bool,
    joined: &dyn Fn(usize, usize) -> bool,
) -> Result<i64> {
    let spaces = spaces(tech, least, first, second)?;
    // A MIM capacitor's bottom plate's space from other metal of its layer,
    // which a shape of the plate's piece of metal keeps, and no other.
    let (first_plates, second_plates) = (plates(tech, first), plates(tech, second));
    let w = i128::from;
    // A rectangle's ends along the way that `second` moves, and across it.
    let along = |r: &Rect| {
        if up {
            (w(r.y0), w(r.y1))
        } else {
            (w(r.x0), w(r.x1))
        }
    };
    let across = |r: &Rect| {
        if up {
            (w(r.x0), w(r.x1))
        } else {
            (w(r.y0), w(r.y1))
        }
    };
    let most = w(spaces
        .values()
        .chain(&first_plates)
        .chain(&second_plates)
        .copied()
        .max()
        .unwrap_or(0));
    let (Some(edge), Some(start)) = (
        first.iter().map(|s| along(&s.rect).1).max(),
        second.iter().map(|s| along(&s.rect).0).min(),
    ) else {
        return Ok(0);
    };
    let near_first: Vec<(usize, &Shape)> = first
        .iter()
        .enumerate()
        .filter(|(_, s)| along(&s.rect).1 + most > start)
        .collect();
    let near_second: Vec<(usize, &Shape)> = second
        .iter()
        .enumerate()
        .filter(|(_, s)| along(&s.rect).0 < edge + most)
        .collect();
    // Each side's layers by place, and each pair's space and whether the
    // two are one layer (a bottom plate's space holds only there), by the
    // pair's places.
    let before: Vec<&str> = first
        .iter()
        .map(|s| s.layer.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let after: Vec<&str> = second
        .iter()
        .map(|s| s.layer.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let place =
        |layers: &[&str], layer: &str| layers.binary_search(&layer).expect("a layer of its side");
    let mut pairs = Vec::with_capacity(before.len() * after.len());
    for a in &before {
        for b in &after {
            pairs.push((spaces[&(*a, *b)], a == b));
        }
    }
    let mut need: i128 = 0;
    let index = Intervals::of(near_second.iter().map(|&(_, b)| {
        if up {
            (b.rect.x0, b.rect.x1)
        } else {
            (b.rect.y0, b.rect.y1)
        }
    }));
    for &(i, a) in &near_first {
        let la = place(&before, &a.layer) * after.len();
        let (a0, a1) = across(&a.rect);
        index.within(a0 - most, a1 + most, |k| {
            let (j, b) = near_second[k];
            let (space, one) = pairs[la + place(&after, &b.layer)];
            let plate = if one {
                first_plates[i].max(second_plates[j])
            } else {
                0
            };
            let s = w(space.max(plate));
            if s == 0 || joined(i, j) {
                return;
            }
            let (b0, b1) = across(&b.rect);
            if b0 < a1 + s && a0 < b1 + s {
                need = need.max(along(&a.rect).1 + s - along(&b.rect).0);
            }
        });
    }
    let what = if up {
        "a row clear of the shapes below it"
    } else {
        "a cell clear of the shapes before it"
    };
    reached(need, what)
}

#[cfg(test)]
#[path = "seams_tests.rs"]
mod tests;
