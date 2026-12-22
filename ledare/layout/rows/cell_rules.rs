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
//!   ([`array_keep`]);
//! - the fill exclusion that an `exclude_fill` group's statement draws over
//!   the box of its cells' stated areas that stand near each other
//!   ([`bridges`]), and whether a box that cells form or grow stands its
//!   space from every other fill exclusion ([`crowded`]), where cells side
//!   by side waive the space between two markers of one group, which the
//!   layout merges (`instances::beside_cells`); frames side by side keep a
//!   group's boxes, which they hold within each frame
//!   (`native::frames::held_bridges`), a group's areas in two rows as a band
//!   across (facing.rs, `facing_bands`), and a statement's members in one frame
//!   (`native::frames::one_frame_each`).

use geometry::Rect;
use std::collections::{BTreeMap, BTreeSet};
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
    let mut best = 0;
    if tech.is_mos_marker(layer) {
        best = best.max(tech.marker_space(layer, other)?);
    } else if tech.is_mos_marker(other) {
        best = best.max(tech.marker_space(other, layer)?);
    }
    let (here, there) = (aliases(tech, layer), aliases(tech, other));
    let one = here.iter().any(|l| there.contains(l));
    let active_markers: Vec<&str> = present
        .iter()
        .copied()
        .filter(|l| tech.is_mos_marker(l))
        .collect();
    let marked = if active_markers.is_empty() {
        None
    } else {
        Some(tech.under(active_markers)?)
    };
    let mut check_view = |view: &Tech| -> Result<(), tech::Error> {
        if one {
            for l in &here {
                best = best.max(own(view, least, l, by_pieces)?);
            }
        }
        for a in &here {
            for b in &there {
                let ruled = [view.rule_space(a, b), view.rule_space(b, a)];
                best = best.max(ruled.into_iter().flatten().max().unwrap_or(0));
            }
        }
        Ok(())
    };
    check_view(tech)?;
    if let Some(marked) = &marked {
        check_view(marked)?;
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

/// The PDK's fill exclusion (`LayoutRules.fill_exclusion`), the first layer
/// of those that keep its fill out of an area that a block states
/// fill-sensitive (`stated_fill_exclusions`), and the fill exclusion's space,
/// where it has all three: GF180MCU's NDMY, PMNDMY and 20 um (DE.4). None on
/// a PDK without them, as SKY130, which has no fill exclusion.
pub fn fill_exclusion(tech: &Tech) -> Option<(&str, &str, i64)> {
    let layout = &tech.pdk().layout;
    let stated = layout.stated_fill_exclusions.first()?;
    let space = tech.layer(&layout.fill_exclusion).ok()?.min_space_nm;
    Some((layout.fill_exclusion.as_str(), stated.as_str(), space))
}

/// Of `areas`, each the group of an `exclude_fill` statement and a stated
/// area of one of its cells, the box of each cluster of one group's areas, a
/// cluster or a lone area joining another where its box stands nearer the
/// other's than the fill exclusion's space, transitively, with its group:
/// the fill exclusion that the group's statement draws over them
/// (`fill_exclusion::bridges`), by group, then cluster. None on a PDK
/// without a fill exclusion ([`fill_exclusion`]).
pub fn bridges(tech: &Tech, areas: &[(usize, Rect)]) -> Vec<(usize, Rect)> {
    let Some((_, _, space)) = fill_exclusion(tech) else {
        return Vec::new();
    };
    let mut by_group: BTreeMap<usize, Vec<Rect>> = BTreeMap::new();
    for &(group, area) in areas {
        by_group.entry(group).or_default().push(area);
    }
    let square = u128::from(space.unsigned_abs()).pow(2);
    let near = |a: &[Rect], b: &[Rect]| {
        let (x, y) = (
            Rect::bounding(a.iter().copied()).expect("a box"),
            Rect::bounding(b.iter().copied()).expect("a box"),
        );
        x.squared_distance(&y).is_some_and(|d| d < square)
    };
    let mut found = Vec::new();
    for (group, areas) in by_group {
        let mut clusters: Vec<Vec<Rect>> = areas.into_iter().map(|a| vec![a]).collect();
        'merge: loop {
            for i in 0..clusters.len() {
                for j in i + 1..clusters.len() {
                    if near(&clusters[i], &clusters[j]) {
                        let joined = clusters.remove(j);
                        clusters[i].extend(joined);
                        continue 'merge;
                    }
                }
            }
            break;
        }
        for cluster in clusters.into_iter().filter(|c| c.len() > 1) {
            found.push((group, Rect::bounding(cluster).expect("a box")));
        }
    }
    found
}

/// Of the boxes that [`bridges`] gives of `areas`, the groups of those that
/// `theirs`, areas among `areas`, form or grow, a box holding one of `theirs`
/// of its group, and that stand nearer than the fill exclusion's space
/// (GF180MCU's DE.4, 20 um) to a shape of the fill exclusion among `markers`
/// not of the box's group, or to another box. Each of `markers` is a shape
/// on the fill exclusion with its group where its group's stated areas cover
/// it (`fill_tags`), which the box merges, None of every other. One that
/// touches or overlaps a box counts as nearer: the two would merge, and a
/// merge alone doesn't show the merged outline free of notches, which this
/// doesn't measure. `Layout.finish` measures what this doesn't see, on the
/// fill exclusion of the cell and its blocks, merged.
pub fn crowded(
    tech: &Tech,
    areas: &[(usize, Rect)],
    theirs: &[(usize, Rect)],
    markers: &[(Rect, Option<usize>)],
) -> BTreeSet<usize> {
    let Some((_, _, space)) = fill_exclusion(tech) else {
        return BTreeSet::new();
    };
    let square = u128::from(space.unsigned_abs()).pow(2);
    let near = |a: &Rect, b: &Rect| a.squared_distance(b).is_some_and(|d| d < square);
    let boxes = bridges(tech, areas);
    let mut found = BTreeSet::new();
    for (k, (group, bridge)) in boxes.iter().enumerate() {
        if !theirs.iter().any(|(g, a)| g == group && bridge.contains(a)) {
            continue;
        }
        let crowds = (markers.iter()).any(|(r, tag)| *tag != Some(*group) && near(bridge, r))
            || (boxes.iter().enumerate()).any(|(m, (_, other))| m != k && near(bridge, other));
        if crowds {
            found.insert(*group);
        }
    }
    found
}
