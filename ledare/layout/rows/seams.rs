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
//! [`extras`] gives what the decks ask beyond those,
//! each with the rules that ask it, read from the decks and the rule
//! ledgers (third_party/drc/sky130A/rules.txtpb, third_party/drc/gf180mcuD/rules.txtpb). A rule
//! that measures a shape within a layer, as a gate within poly or a poly
//! contact within its contact, is held between that layer and the other:
//! a shape within a layer stands at least as far from another as the layer
//! does. A rule whose shapes only one marker makes, as a poly resistor's
//! poly, which resistor poly is wherever it touches the marker, holds where
//! either side draws that marker (`Extra.when`); and a marker that makes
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
//! (`instances::bound_spaces`, `instances::no_cuts`); [`plate_cuts`] gives
//! the cuts that a PDK's decks refuse on a MIM capacitor's bottom plate
//! metal, which no space holds.

use std::collections::{BTreeMap, BTreeSet};

use devices::{Rect, Shape};
use tech::{LeastRows, Tech};

use crate::Result;
use crate::stacking::reached;

/// A space that a PDK's decks ask between two layers beyond its descriptor's
/// figures: `space_nm` between shapes on `layer` and `other`, either way,
/// and on every layer of the same GDS layer, where either side draws one of
/// `when`, or always where `when` is empty; `rules`, the rules that ask it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extra {
    pub layer: &'static str,
    pub other: &'static str,
    pub space_nm: i64,
    pub when: &'static [&'static str],
    pub rules: &'static [&'static str],
}

const fn extra(
    layer: &'static str,
    other: &'static str,
    space_nm: i64,
    when: &'static [&'static str],
    rules: &'static [&'static str],
) -> Extra {
    Extra {
        layer,
        other,
        space_nm,
        when,
        rules,
    }
}

/// sky130A's: the periphery rules (third_party/drc/sky130A/rules.txtpb) and the manual's
/// assumptions, by their table names.
const SKY130A: &[Extra] = &[
    extra("capm", "m3", 500, &[], &["capm.11"]),
    extra("capm", "via2", 140, &[], &["capm.8"]),
    extra(
        "contact",
        "contact",
        510,
        &[],
        &["licon.2b", "licon.2c", "licon.2d"],
    ),
    extra("contact", "diff", 190, &[], &["licon.14"]),
    extra(
        "contact",
        "poly",
        250,
        &[],
        &["varac.4", "licon.10", "licon.11"],
    ),
    extra("contact", "pplus", 110, &[], &["licon.9"]),
    extra("diff", "nplus", 130, &[], &["n/psd.7"]),
    extra("diff", "pplus", 130, &[], &["n/psd.7"]),
    extra("tap", "nplus", 130, &[], &["n/psd.7"]),
    extra("tap", "pplus", 130, &[], &["n/psd.7"]),
    extra("npc", "poly", 90, &[], &["npc.4"]),
    extra("rpm", "nplus", 200, &[], &["rpm.6"]),
    extra("rpm", "poly", 200, &[], &["rpm.7"]),
    extra("nwell", "tap", 230, &[], &["NPNWLU"]),
    extra("poly", "tap", 300, &[], &["poly.6"]),
    extra("poly", "poly", 480, &["polyres"], &["poly.9"]),
    extra("poly", "diff", 480, &["polyres"], &["poly.9"]),
    extra("poly", "tap", 480, &["polyres"], &["poly.9"]),
    // poly.res makes resistor poly of all poly that it touches.
    extra("polyres", "poly", 480, &[], &["poly.9"]),
];

/// gf180mcuD's: its rules outside Dualgate, the LV column, as the descriptor
/// draws no Dualgate (third_party/drc/gf180mcuD/rules.txtpb).
const GF180MCUD: &[Extra] = &[
    extra("contact", "poly", 150, &[], &["CO.7"]),
    extra(
        "contact",
        "sab",
        220,
        &[],
        &["SB.4", "PRES.7", "LRES.7", "HRES.8"],
    ),
    extra("diff", "nplus", 160, &[], &["NP.3a", "NP.3c"]),
    extra("diff", "pplus", 160, &[], &["PP.3a", "PP.3c"]),
    extra("diff", "sab", 220, &[], &["SB.3"]),
    extra("diff", "hres", 300, &[], &["HRES.6"]),
    // RESISTOR makes high-resistance poly of the poly that it touches.
    extra("hres", "poly", 400, &[], &["HRES.5", "HRES.3"]),
    extra("nplus", "poly", 320, &[], &["NP.4a", "NP.4b"]),
    extra("pplus", "poly", 320, &[], &["PP.4a", "PP.4b"]),
    extra("nplus", "sab", 320, &[], &["NP.7", "SB.15a", "SB.15b"]),
    extra("pplus", "sab", 320, &[], &["PP.7", "SB.15a", "SB.15b"]),
    // SAB and RES_MK make resistor poly of the implanted poly that they
    // touch.
    extra(
        "poly",
        "sab",
        600,
        &[],
        &[
            "SB.5a", "SB.5b", "SB.14b", "PRES.3", "PRES.4", "LRES.3", "LRES.4",
        ],
    ),
    extra(
        "res_mk",
        "poly",
        600,
        &[],
        &["PRES.3", "PRES.4", "LRES.3", "LRES.4"],
    ),
    extra(
        "res_mk",
        "res_mk",
        20000,
        &[],
        &["PRES.9b", "LRES.9b", "HRES.12b"],
    ),
    extra("nwell", "pplus", 430, &[], &["PP.5d"]),
    extra("sab", "sab", 560, &[], &["SB.14a"]),
    extra("poly", "poly", 400, &["hres"], &["HRES.3"]),
    extra(
        "poly",
        "poly",
        600,
        &["res_mk"],
        &["PRES.2", "PRES.4", "LRES.2", "LRES.4"],
    ),
    extra("poly", "diff", 600, &["res_mk"], &["PRES.3", "LRES.3"]),
];

/// The spaces that `pdk`'s decks ask across a seam beyond its descriptor's
/// figures; none for a PDK that has no table here.
pub fn extras(pdk: &str) -> &'static [Extra] {
    match pdk {
        "sky130A" => SKY130A,
        "gf180mcuD" => GF180MCUD,
        _ => &[],
    }
}

/// A cut that a PDK's decks refuse on a MIM capacitor's bottom plate metal,
/// on `bottom`, and on all metal of that layer merged with it, outside the
/// top plate, however far from the plate, as the plate is reached from
/// above alone: `cut`, for the capacitor whose bottom plate is on `bottom`;
/// `rules`, the rules that refuse it. No space holds it, as a parent's wire
/// joined to the plate on its layer is the plate to the decks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlateCut {
    pub bottom: &'static str,
    pub cut: &'static str,
    pub rules: &'static [&'static str],
}

/// gf180mcuD's: its own deck's coding of MIMTM.10, Via3 on Metal4 that
/// touches FuseTop, outside FuseTop (third_party/drc/gf180mcuD/sections/metal.drc), as
/// the manual says that the plate is reached through Via4 alone.
const GF180MCUD_PLATE_CUTS: &[PlateCut] = &[PlateCut {
    bottom: "m4",
    cut: "via3",
    rules: &["MIMTM.10"],
}];

/// The cuts that `pdk`'s decks refuse on a MIM capacitor's bottom plate
/// metal ([`PlateCut`]); none for a PDK that has no table here, as
/// sky130A, whose bottom plate takes via2 from below, held 0.14 um from
/// the top plate (capm.8, in [`extras`]).
pub fn plate_cuts(pdk: &str) -> &'static [PlateCut] {
    match pdk {
        "gf180mcuD" => GF180MCUD_PLATE_CUTS,
        _ => &[],
    }
}

/// The GDS layer of `layer` as the decks read it, `None` where the
/// descriptor gives none, and so the layer by its name alone.
fn gds(tech: &Tech, layer: &str) -> Option<(i32, i32)> {
    tech.pdk()
        .layout
        .layers
        .iter()
        .find(|l| l.name == layer)
        .and_then(|l| l.gds.as_option())
        .map(|g| (g.layer, g.datatype))
}

/// `layer` and every layer of the descriptor on its GDS layer, which the
/// decks can't tell apart from it: gf180mcuD's diff and tap on COMP, a
/// resistor's body on poly, a top plate's cuts among the vias.
pub fn aliases<'a>(tech: &'a Tech, layer: &'a str) -> Vec<&'a str> {
    let Some(found) = gds(tech, layer) else {
        return vec![layer];
    };
    let mut names: Vec<&str> = tech
        .pdk()
        .layout
        .layers
        .iter()
        .filter(|l| l.gds.as_option().map(|g| (g.layer, g.datatype)) == Some(found))
        .map(|l| l.name.as_str())
        .collect();
    if !names.contains(&layer) {
        names.push(layer);
    }
    names
}

/// The descriptor's space between shapes on `layer` itself: its least
/// space, its wide metal's, the relaxed space at which the layout draws it
/// as metal, a cut's and its arrays' space, and a MIM capacitor's top
/// plate's. Where `by_pieces`, not the wide metal's or the arrays', which a
/// shape's piece or its cuts' arrays decide ([`beyond_pieces`]). Not a
/// bottom plate's, which its piece decides ([`apart`]).
fn own(tech: &Tech, least: LeastRows, layer: &str, by_pieces: bool) -> Result<i64> {
    let mut best = 0;
    if let Ok(rule) = tech.layer(layer) {
        best = best.max(rule.min_space_nm);
        if !by_pieces {
            best = best.max(rule.wide_space_nm);
        }
        if tech.is_metal(layer) {
            best = best.max(tech.drawn_space(layer, None, least)?);
        }
    }
    if tech.is_cut(layer) {
        let cut = tech.cut(layer)?;
        best = best.max(cut.space_nm);
        if !by_pieces {
            best = best.max(cut.array_space_nm);
        }
    }
    for c in &tech.pdk().layout.capacitors {
        if c.plate == layer {
            best = best.max(c.plate_space_nm);
        }
    }
    Ok(best)
}

/// The largest space that any rule of `tech`'s PDK asks between a shape on
/// `layer` and one on `other` of another cell, whatever their widths, nets,
/// overlaps or merging, as the decks read layers, by their GDS layers
/// ([`aliases`]): of each layer of the two, its own spaces where the two
/// are one layer ([`own`]), the descriptor's rules between the two either
/// way, a MIM capacitor's space from its top plate to its plate's cuts
/// (`spacing::plate_cut_space`, which the lowering's proof reads too), and
/// [`extras`] whose `when` one of `present` meets, `present` the layers
/// that either side draws.
pub fn space(
    tech: &Tech,
    least: LeastRows,
    layer: &str,
    other: &str,
    present: &BTreeSet<&str>,
) -> Result<i64> {
    space_of(tech, least, layer, other, present, false)
}

/// The [`space`] that the seam's table holds between shapes on `layer`
/// itself, but for what a shape's piece of metal or its cuts' arrays
/// decide: the wide metal's space, a cut's arrays', and a MIM capacitor's
/// bottom plate's, which the table holds of every shape of their layers,
/// whatever its width, its cuts' arrays or its plate. So what it holds
/// beyond the layer's least is what every shape of the layer asks, as
/// sky130A's slotted contacts' 510 nm (licon.2c), which the table can't
/// tell from square ones, or a resistor's marked poly's, where either side
/// draws the marker (`stacking::asking_more`).
pub(crate) fn beyond_pieces(
    tech: &Tech,
    least: LeastRows,
    layer: &str,
    present: &BTreeSet<&str>,
) -> Result<i64> {
    space_of(tech, least, layer, layer, present, true)
}

/// [`space`], or where `by_pieces`, [`beyond_pieces`]'s.
fn space_of(
    tech: &Tech,
    least: LeastRows,
    layer: &str,
    other: &str,
    present: &BTreeSet<&str>,
    by_pieces: bool,
) -> Result<i64> {
    let (here, there) = (aliases(tech, layer), aliases(tech, other));
    let one = here.iter().any(|l| there.contains(l));
    let mut best = 0;
    if one {
        for l in &here {
            best = best.max(own(tech, least, l, by_pieces)?);
        }
    }
    for a in &here {
        for b in &there {
            let ruled = [tech.rule_space(a, b), tech.rule_space(b, a)];
            best = best.max(ruled.into_iter().flatten().max().unwrap_or(0));
        }
    }
    // A MIM capacitor's top plate and a cut on its plate cut's GDS layer,
    // by the rule that the lowering's proof reads too.
    best = best.max(spacing::plate_cut_space(tech, layer, other));
    for e in extras(&tech.pdk().name) {
        let applies = e.when.is_empty() || e.when.iter().any(|w| present.contains(w));
        let named = |x: &str, y: &str| here.contains(&x) && there.contains(&y);
        if applies && (named(e.layer, e.other) || named(e.other, e.layer)) {
            best = best.max(e.space_nm);
        }
    }
    Ok(best)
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
/// meet (`native::touching`). 0 where none asks for more; refused past
/// [`crate::stacking::REACH`].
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
/// which the search keeps to.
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
    let plate = |i: usize, a: &Shape, j: usize, b: &Shape| -> i64 {
        if a.layer == b.layer {
            first_plates[i].max(second_plates[j])
        } else {
            0
        }
    };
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
    let mut need: i128 = 0;
    for &(i, a) in &near_first {
        for &(j, b) in &near_second {
            let s = w(spaces[&(a.layer.as_str(), b.layer.as_str())].max(plate(i, a, j, b)));
            if s == 0 || joined(i, j) {
                continue;
            }
            let ((a0, a1), (b0, b1)) = (across(&a.rect), across(&b.rect));
            if b0 < a1 + s && a0 < b1 + s {
                need = need.max(along(&a.rect).1 + s - along(&b.rect).0);
            }
        }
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
