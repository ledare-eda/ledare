// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rules that a placed cell's shapes keep from what they face, which no
//! cell's own margins hold, as the rows' placement keeps them: between two
//! cells side by side or one above the other, across a seam
//! (rows/seams.rs, `instances::beside_cells`), and between a row of cells
//! and another row (`stacking::cells_gap`); and as frames side by side keep
//! them where a frame's rows of cells face another frame (facing.rs). One
//! implementation for each caller, the placement's crate and the
//! lowering's, which depends on this crate alone (decisions/routing.md,
//! "Frames of rows stand side by side, ..."):
//!
//! - the seam's table ([`space`]): between a shape on one layer and one on
//!   another, the largest space that any rule of the PDK asks between their
//!   layers, whatever the shapes' widths, nets, overlaps or merging, as the
//!   decks read layers, by their GDS layers;
//! - a MIM capacitor's bottom plate's space from other metal of its layer,
//!   which every shape of the plate's piece of metal keeps, and no other
//!   ([`bottom_plates`], of [`pieces`]);
//! - the reach past which two cuts of a layer whose PDK holds an array's cuts
//!   further apart stand, where they face across a seam that a lowering may
//!   widen, which widens a cluster that it doesn't part into an array
//!   ([`array_keep`]).

use geometry::Rect;
use std::collections::BTreeSet;
use tech::{LeastRows, Tech};

/// Of `rects`, each one's piece, by the index of one rectangle of it: the
/// rectangles that touch or overlap, at an edge or a corner, join, as do
/// those that join one of a piece.
pub fn pieces(rects: &[Rect]) -> Vec<usize> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..rects.len()).collect();
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_by_key(|&i| rects[i].x0);
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if rects[j].x0 > rects[i].x1 {
                break;
            }
            if rects[j].y0 <= rects[i].y1 && rects[i].y0 <= rects[j].y1 {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a] = b;
            }
        }
    }
    (0..rects.len()).map(|i| root(&mut parent, i)).collect()
}

/// Of shapes on `layers` with rectangles `rects`, by index, the space that a
/// MIM capacitor's bottom plate keeps from other metal of its layer for each
/// shape of the plate, 0 for any other: a piece of the shapes on a
/// capacitor's bottom layer ([`pieces`]) that holds a shape under one of its
/// top plates is its bottom plate, every shape of it, as the decks measure
/// the plate merged (`spacing::capacitor_spaces` gives the space only where a
/// shape overlaps the top plate); other metal of the layer, which joins no
/// top plate's, isn't, though its cell draws a capacitor.
pub fn bottom_plates(tech: &Tech, layers: &[&str], rects: &[Rect]) -> Vec<i64> {
    let mut spaces = vec![0; rects.len()];
    for c in &tech.pdk().layout.capacitors {
        let plates: Vec<Rect> = (0..rects.len())
            .filter(|&i| layers[i] == c.plate)
            .map(|i| rects[i])
            .collect();
        if plates.is_empty() {
            continue;
        }
        let at: Vec<usize> = (0..rects.len())
            .filter(|&i| layers[i] == c.bottom)
            .collect();
        let on: Vec<Rect> = at.iter().map(|&i| rects[i]).collect();
        let piece = pieces(&on);
        let under: BTreeSet<usize> = (0..at.len())
            .filter(|&k| plates.iter().any(|p| on[k].overlaps(p)))
            .map(|k| piece[k])
            .collect();
        for (k, &i) in at.iter().enumerate() {
            if under.contains(&piece[k]) {
                spaces[i] = spaces[i].max(c.space_nm);
            }
        }
    }
    spaces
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
/// bottom plate's, which its piece decides ([`bottom_plates`]).
fn own(tech: &Tech, least: LeastRows, layer: &str, by_pieces: bool) -> Result<i64, tech::Error> {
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
/// `LayoutRules.seam_spaces` whose `when` one of `present` meets, `present`
/// the layers that either side draws.
pub fn space(
    tech: &Tech,
    least: LeastRows,
    layer: &str,
    other: &str,
    present: &BTreeSet<&str>,
) -> Result<i64, tech::Error> {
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
pub fn beyond_pieces(
    tech: &Tech,
    least: LeastRows,
    layer: &str,
    present: &BTreeSet<&str>,
) -> Result<i64, tech::Error> {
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
) -> Result<i64, tech::Error> {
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
    for e in &tech.pdk().layout.seam_spaces {
        let applies = e.when.is_empty() || e.when.iter().any(|w| present.contains(w.as_str()));
        let named = |x: &str, y: &str| here.contains(&x) && there.contains(&y);
        if applies && (named(&e.layer, &e.other) || named(&e.other, &e.layer)) {
            best = best.max(e.space_nm);
        }
    }
    Ok(best)
}

/// How far apart two cuts that face across a seam keep, of a cut layer
/// whose PDK holds an array's cuts further apart than others, its array's
/// space `space_nm` (`Cut::array_space_nm`, GF180MCU's V*.2b) and the reach
/// at which its decks join two cuts into one cluster `reach_nm`
/// (`array_reach_nm`): past the reach by a grid step, or the array's space
/// where the descriptor gives no reach.
pub fn array_keep(tech: &Tech, reach_nm: i64, space_nm: i64) -> i64 {
    if reach_nm > 0 {
        reach_nm + tech.grid()
    } else {
        space_nm
    }
}

/// [`array_keep`] of the cut layer `layer`, where its PDK holds an array's
/// cuts further apart than others; None of any other layer, cut or not,
/// whose cuts keep their ordinary space ([`space`]).
pub fn array_keep_of(tech: &Tech, layer: &str) -> Option<i64> {
    tech.pdk()
        .layout
        .cuts
        .iter()
        .find(|c| c.name == layer && c.array_space_nm > 0)
        .map(|c| array_keep(tech, c.array_reach_nm, c.array_space_nm))
}
