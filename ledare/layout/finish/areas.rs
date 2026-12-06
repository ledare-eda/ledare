// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check of the routing conductors' least area, which the drawing
//! program's `finish` runs on every cell once its connectivity holds
//! (draw/finishing_checks.rs; decisions/layout_library.md, "Every piece of
//! a finished cell's merged routing metal holds its layer's least area,
//! ...").
//!
//! It measures as the PDKs' decks do (gf180mcuD's M1.3 and sky130A's li.6
//! and met1.6, and their metals' rules alike): a layer's shapes merged, whatever their nets
//! and whoever drew them, the cell's own, its subcells' and its placed
//! blocks' alike, and the area of each piece against the layer's least
//! (`Layer.min_area_nm2`), a piece at the least passing. A layer whose
//! descriptor gives no least area has no rule. Shapes join where they share
//! area or a stretch of edge (`Rect::touches`, `geometry::regions`): the
//! decks join two that meet at a corner alone too, but one net's metal that
//! meets itself so is refused by the corner check before this one runs,
//! and two nets' by the decks' space, so that no piece that the decks
//! measure whole is measured here in parts. The pieces are found by a
//! sweep and each one's area by another, so that its work is n log n of
//! the n shapes of a layer.
//!
//! It reads the routing's conductors (`Tech::conductors`, li and m1 to m5
//! on sky130A, m1 to m5 on gf180mcuD), whose pieces the routing joins, so
//! that a piece's area is what the routing made of it; diffusion, taps,
//! poly and the implants are drawn whole by the rows and the devices, and
//! the rows' matrix holds them to each PDK's decks (decisions/rows.md, "A
//! matrix of rows is checked with each PDK's signoff DRC, ...").

use geometry::{Rect, regions, union_area};
use spacing::Shape;
use tech::Tech;

/// A piece of one layer's merged metal under the layer's least area: its
/// layer, its net (its first shape's, as connectivity has found no short
/// before this check runs), its shapes by their places among those given,
/// ascending, its bounding box, its area and the least, in nm^2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Small<'a> {
    pub layer: &'a str,
    pub net: &'a str,
    pub shapes: Vec<usize>,
    pub bounds: Rect,
    pub area: i128,
    pub least: i64,
}

/// Each piece of `shapes`' merged metal on a routing conductor of `tech`
/// whose area is under the layer's least: the layers in `Tech::conductors`'
/// order, bottom up, each layer's pieces in the order of their first
/// shapes. A piece whose area passes 128 bits passes any least. An error of
/// the rules' where a conductor has no rules.
pub fn small<'a>(shapes: &[Shape<'a>], tech: &Tech) -> Result<Vec<Small<'a>>, tech::Error> {
    let mut found = Vec::new();
    for layer in tech.conductors() {
        let least = tech.area(layer)?;
        if least <= 0 {
            continue;
        }
        let on: Vec<usize> = (0..shapes.len())
            .filter(|&k| shapes[k].layer == layer)
            .collect();
        if on.is_empty() {
            continue;
        }
        let rects: Vec<Rect> = on.iter().map(|&k| shapes[k].rect).collect();
        for group in regions(&rects) {
            let members: Vec<Rect> = group.iter().map(|&i| rects[i]).collect();
            let Some(area) = union_area(&members) else {
                continue;
            };
            if area >= i128::from(least) {
                continue;
            }
            let first = shapes[on[group[0]]];
            found.push(Small {
                layer: first.layer,
                net: first.net,
                shapes: group.iter().map(|&i| on[i]).collect(),
                bounds: Rect::bounding(members).expect("a piece has a shape"),
                area,
                least,
            });
        }
    }
    Ok(found)
}

/// An area in nm^2 in um^2, exactly: its whole um^2 and, where there are
/// any, its decimals without the zeros that end them.
pub fn um2(nm2: i128) -> String {
    let (whole, part) = (nm2 / 1_000_000, (nm2 % 1_000_000).abs());
    if part == 0 {
        return format!("{whole} um^2");
    }
    let decimals = format!("{part:06}");
    format!("{whole}.{} um^2", decimals.trim_end_matches('0'))
}

/// A row's contact that a small piece holds, as its words name it: the row
/// as the code that declares it, after the place that wrote it where it has
/// one (`rows::declarations::located`), the row's name, by which a diagram
/// takes its contacts, and the contact's name.
#[derive(Clone, Copy, Debug)]
pub struct Contact<'a> {
    pub row: &'a str,
    pub name: &'a str,
    pub contact: &'a str,
}

/// The words of `piece`: of a row's contact where it holds one, at the
/// row's place, with the ways to give it its area; else of the piece, by
/// its layer, net, box and area.
pub fn words(piece: &Small<'_>, contact: Option<Contact<'_>>) -> String {
    let (layer, net) = (piece.layer, piece.net);
    let (area, least) = (um2(piece.area), um2(i128::from(piece.least)));
    match contact {
        Some(c) => format!(
            "{row}: its contact {contact} on {net} is {layer} at {bounds} of {area}, under \
             {layer}'s least area, {least}, which DRC finds, as no wire, rail or strap takes it: \
             take it by a wire, `track(wire(\"{net}\", contacts({name}, \"{net}\")))`, or join it \
             to more of {net}'s {layer}",
            row = c.row,
            contact = c.contact,
            bounds = piece.bounds,
            name = c.name,
        ),
        None => format!(
            "a piece of net {net}'s {layer} within {bounds}, {count} shape{s}, covers {area}, \
             under {layer}'s least area, {least}, which DRC finds: draw it larger, or join it to \
             more of {net}'s {layer}",
            bounds = piece.bounds,
            count = piece.shapes.len(),
            s = if piece.shapes.len() == 1 { "" } else { "s" },
        ),
    }
}

#[cfg(test)]
#[path = "areas_tests.rs"]
mod tests;
