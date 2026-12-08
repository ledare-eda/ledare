// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check of the routing conductors' least area, which the drawing
//! program's `finish` runs on every cell once its connectivity holds
//! (draw/finishing_checks.rs; decisions/layout_library.md, "Every piece of
//! a finished cell's merged routing metal holds its layer's least area,
//! ...").
//!
//! It is an early check, not the judge: the decks are, and it refuses no
//! layout that they pass. It measures as they do (gf180mcuD's M1.3 and
//! sky130A's li.6 and met1.6, and their metals' rules alike): a layer's
//! shapes merged, whatever their nets and whoever drew them, the cell's
//! own, its subcells' and its placed blocks' alike, and the area of each
//! piece against the layer's least (`Layer.min_area_nm2`), a piece at the
//! least passing. A layer whose descriptor gives no least area has no rule.
//! Shapes join as the decks merge a layer: where they share area or a
//! stretch of edge (`Rect::touches`, `geometry::regions`, a sweep), and
//! where they meet at a corner alone, the one point that two rectangles
//! share where they meet so, a corner of each, found by a hash of the
//! corners, each rectangle joined to the first that has its corner, so that
//! each piece is the decks' piece. Connectivity joins no two shapes at a
//! corner alone, so a piece may hold two nets' shapes that meet so, which
//! connectivity passed and the decks merge, a short at that point, which
//! the decks find by their other rules (gf180mcuD's M1.1 and M1.2a): such a
//! piece is not measured, and the check names each pair of nets that meet
//! so (`Found.corners`) in its place, as connectivity names each pair of a
//! short. One net's metal that meets itself at a corner alone, which the
//! corner check refuses before this one runs, is measured merged, as the
//! decks measure it. Each piece's area is found by another sweep, so that
//! the work is n log n of the n shapes of a layer.
//!
//! What it can't see it leaves to the decks: a placed cell drawn elsewhere
//! (`ExternalGds`), whose metal the walk holds its pins in place of, so that
//! its caller passes a piece that holds such a pin (`Windows`). It reads
//! no marker: sky130A's li in `areaid.ce` the decks hold to no least area
//! (li.6), and the descriptor names no layer of that marker, so this check
//! holds every li to li.6. No Ledare layout draws it, but a cell drawn
//! elsewhere may: the parent's li under such a cell's `areaid.ce` is
//! refused here where the decks pass it, which is to be settled when a
//! generator first places such cells.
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
pub fn small<'a>(shapes: &[Shape<'a>], tech: &Tech) -> Result<Found<'a>, tech::Error> {
    let mut found = Found::default();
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
        let (groups, joins) = merged(&rects);
        let mut group_of = vec![0; rects.len()];
        for (g, group) in groups.iter().enumerate() {
            for &i in group {
                group_of[i] = g;
            }
        }
        // Each group's joins at a corner of two nets' shapes, the first of
        // each pair of nets, as connectivity names each pair of a short.
        let mut shorted: Vec<Vec<Corner<'a>>> = vec![Vec::new(); groups.len()];
        let mut paired: std::collections::HashSet<(usize, &str, &str)> =
            std::collections::HashSet::new();
        for &(a, b, at) in &joins {
            let (na, nb) = (shapes[on[a]].net, shapes[on[b]].net);
            if na == nb {
                continue;
            }
            let g = group_of[a];
            if paired.insert((g, na.min(nb), na.max(nb))) {
                shorted[g].push(Corner {
                    layer: shapes[on[a]].layer,
                    first: on[a.min(b)],
                    second: on[a.max(b)],
                    at,
                });
            }
        }
        for (g, group) in groups.into_iter().enumerate() {
            let first = shapes[on[group[0]]];
            if !shorted[g].is_empty() {
                found.corners.append(&mut shorted[g]);
                continue;
            }
            let members: Vec<Rect> = group.iter().map(|&i| rects[i]).collect();
            let Some(area) = union_area(&members) else {
                continue;
            };
            if area >= i128::from(least) {
                continue;
            }
            found.small.push(Small {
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

/// What the check finds: the pieces under their layer's least area, and
/// where two nets' shapes meet at a corner alone, which the decks merge into
/// one piece, each such piece's first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found<'a> {
    pub small: Vec<Small<'a>>,
    pub corners: Vec<Corner<'a>>,
}

/// Two shapes of a layer on two nets that meet at a corner alone, `at`, by
/// their places among the shapes given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Corner<'a> {
    pub layer: &'a str,
    pub first: usize,
    pub second: usize,
    pub at: (i64, i64),
}

/// The words of `corner` of `shapes`.
pub fn corner_words(corner: &Corner<'_>, shapes: &[Shape<'_>]) -> String {
    let (a, b) = (&shapes[corner.first], &shapes[corner.second]);
    let um = |nm: i64| python_format::format_g(python_format::true_divide(nm, 1000));
    format!(
        "{a_net}'s {layer} at {a_rect} and {b_net}'s at {b_rect} meet at a corner alone, at \
         ({x}, {y}) um, which connectivity doesn't join but the decks merge into one piece, \
         {a_net} and {b_net} shorted there: move them apart",
        a_net = a.net,
        b_net = b.net,
        layer = corner.layer,
        a_rect = a.rect,
        b_rect = b.rect,
        x = um(corner.at.0),
        y = um(corner.at.1),
    )
}

/// `rects`' indices grouped as the decks merge a layer: rectangles that
/// share area or a stretch of edge (`geometry::regions`), or that meet at a
/// corner alone, the point that is a corner of both; each group in the
/// order of its indices, the groups in the order of their first; with each
/// rectangle that meets the first with one of its corners there alone, its
/// index, that first's and the point: one record a rectangle and corner at
/// most, n of them for n rectangles at most four times.
#[allow(clippy::type_complexity)]
pub fn merged(rects: &[Rect]) -> (Vec<Vec<usize>>, Vec<(usize, usize, (i64, i64))>) {
    let mut parent: Vec<usize> = (0..rects.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    fn union(parent: &mut [usize], a: usize, b: usize) {
        let (a, b) = (find(parent, a), find(parent, b));
        if a != b {
            parent[a.max(b)] = a.min(b);
        }
    }
    for group in regions(rects) {
        for pair in group.windows(2) {
            union(&mut parent, pair[0], pair[1]);
        }
    }
    // The first rectangle with each corner: each later one with that corner
    // meets it there, at that point alone where they share no edge, which
    // joins them; one that shares an edge with it is one piece with it
    // already, and so with whatever met it at the corner before, so that
    // the first alone is enough for the groups, and each rectangle reads a
    // corner once.
    let mut at: std::collections::HashMap<(i64, i64), usize> = std::collections::HashMap::new();
    let mut joins = Vec::new();
    for (i, r) in rects.iter().enumerate() {
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            continue;
        }
        for point in [(r.x0, r.y0), (r.x0, r.y1), (r.x1, r.y0), (r.x1, r.y1)] {
            match at.get(&point) {
                Some(&j) => {
                    if !r.touches(&rects[j]) {
                        union(&mut parent, i, j);
                        joins.push((i, j, point));
                    }
                }
                None => {
                    at.insert(point, i);
                }
            }
        }
    }
    let mut group_of = vec![usize::MAX; rects.len()];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..rects.len() {
        let root = find(&mut parent, i);
        if group_of[root] == usize::MAX {
            group_of[root] = groups.len();
            groups.push(Vec::new());
        }
        groups[group_of[root]].push(i);
    }
    (groups, joins)
}

/// Windows of a layer and a net, a row's contacts' or a placed cell's pins,
/// found through a spatial index, so that each small piece reads those near
/// its own shapes alone.
pub struct Windows<'a> {
    items: Vec<(&'a str, &'a str, Rect)>,
    index: cut_connections::Index,
}

impl<'a> Windows<'a> {
    /// The windows `items`, each its layer, its net and its rectangle.
    pub fn new(items: Vec<(&'a str, &'a str, Rect)>) -> Windows<'a> {
        let rects: Vec<Rect> = items.iter().map(|(_, _, r)| *r).collect();
        Windows {
            index: cut_connections::Index::new(&rects),
            items,
        }
    }

    /// The first window, by its place among the items, that a shape of
    /// `piece` overlaps on the piece's layer, of the piece's net where
    /// `same_net`; None where none does.
    pub fn holding(
        &self,
        piece: &Small<'_>,
        shapes: &[Shape<'_>],
        same_net: bool,
    ) -> Option<usize> {
        piece
            .shapes
            .iter()
            .flat_map(|&k| {
                self.index
                    .near(&shapes[k].rect)
                    .into_iter()
                    .map(move |j| (k, j))
            })
            .filter(|&(k, j)| {
                let (layer, net, rect) = self.items[j];
                layer == piece.layer
                    && (!same_net || net == piece.net)
                    && rect.overlaps(&shapes[k].rect)
            })
            .map(|(_, j)| j)
            .min()
    }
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
/// or a script takes its contacts, the contact's name, and whether the
/// layout is a script's, whose words say how a script takes it.
#[derive(Clone, Copy, Debug)]
pub struct Contact<'a> {
    pub row: &'a str,
    pub name: &'a str,
    pub contact: &'a str,
    pub script: bool,
}

/// The words of `piece`: of a row's contact where it holds one, at the
/// row's place, with the ways to give it its area; else of the piece, by
/// its layer, net, box and area.
pub fn words(piece: &Small<'_>, contact: Option<Contact<'_>>) -> String {
    let (layer, net) = (piece.layer, piece.net);
    let (area, least) = (um2(piece.area), um2(i128::from(piece.least)));
    match contact {
        Some(c) => {
            let take = if c.script {
                format!(
                    "take it by routing of its own, a segment or an access from \
                     `contacts(\"{name}\", \"{net}\")`",
                    name = c.name
                )
            } else {
                format!(
                    "take it by a wire, `track(wire(\"{net}\", contacts({name}, \"{net}\")))`",
                    name = c.name
                )
            };
            format!(
                "{row}: its contact {contact} on {net} is {layer} at {bounds} of {area}, under \
                 {layer}'s least area, {least}, which DRC finds, as no wire, rail or strap takes \
                 it: {take}, or join it to more of {net}'s {layer}",
                row = c.row,
                contact = c.contact,
                bounds = piece.bounds,
            )
        }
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
