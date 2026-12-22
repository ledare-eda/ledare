// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the proof lacks of the spaces that objects declare (`declared`),
//! which no rule between two layers by name asks.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use exact::Ordered;
use failures::{By, Lacking, Unseparated};
use geometry::Rect;
use lowered_rows::Object;
use placing::Footprint;
use shapes::Shape;
use tech::{Tech, WideStubs};

use super::facing::{ByLayer, same_gds};
use super::joints::pieces;
use super::separation::{At, Failed, Lacked, One, lacked};
#[cfg(test)]
use super::testing;

/// Whether two shapes, the first at `r`, the second at `s`, stand `gap`
/// apart, which the proof finds by its differences and the drawing by the
/// rectangles as drawn ([`declared`]).
pub type Apart<'a> =
    dyn FnMut(&Footprint, &Footprint, i64, &Rect, &Rect) -> Result<bool, Failed> + 'a;

/// Whether `r` and `s` stand `gap` apart along x or along y, as drawn.
pub fn apart_drawn(r: &Rect, s: &Rect, gap: i64) -> bool {
    let w = i128::from;
    let gap = w(gap);
    w(s.x0) - w(r.x1) >= gap
        || w(r.x0) - w(s.x1) >= gap
        || w(s.y0) - w(r.y1) >= gap
        || w(r.y0) - w(s.y1) >= gap
}

/// What the proof lacks of the spaces that objects declare (`declared`),
/// which no rule between two layers by name asks, so that a missed or
/// ruled-out order is refused, never drawn (decisions/routing.md, "An order
/// keeps a shape's wide-metal space from what it faces on its layer, ..."):
/// each of the routing's shapes, `footprints`, where the solve put it, at
/// an object's space of its own on the shape's layer (`Object::spaces`)
/// from the object's rectangle, but of an object that the proof takes the
/// shape as one conductor with, by its joints (`object_joints`), and of a
/// shape that overlaps an object of no net, a row's bound, whose inside its
/// cells' own shapes answer; each of the routing's shapes against each
/// cell's shape of a row of cells, a shape drawn before that the row owns
/// (`owned`, by its index in `base`), as drawn, at the seam's space between
/// their layers that the bound gives (`Object::crosses`), but one that the
/// proof takes as one conductor with it, and a routing metal that merges, as
/// drawn, with metal of its net and layer that overlaps the cell's shape, the
/// metal that encloses it, as a landing's pad on a MIM capacitor's bottom
/// plate's metal is under the top plate (capm.11 measures the m3 that the
/// plate's doesn't enclose), so that a landing on a
/// cell's pin, or a wire between two cells, passes where it keeps what the
/// decks ask of the cells' shapes, and a cut that straddles the bound's
/// edge, or lands too near a cell's top plate, is refused; each narrow
/// shape of a piece of wide metal, the routing's merged as drawn with the
/// shapes drawn before it, whose metal the decks hold to the wide metal's
/// space (`spacing::wide_pieces`): the whole shape where they hold it so,
/// as gf180mcuD's MT.2b holds a short stub of a wide plate, proven at the
/// piece's wide space from each shape of its layer that isn't of the
/// piece, routed or drawn before; its metal within a halo of the space,
/// as sky130A's m3.3c holds it, measured as drawn (`spacing::wide_stubs`);
/// but of two drawn before, unless the routing makes them a stub and other
/// metal, measured as drawn; where the pair proof takes each rectangle by
/// its own width; and
/// each of the routing's shapes at the larger of the two layers' own spaces
/// from a shape drawn before it (`base`, each its holder's) on another
/// layer of the same GDS layer ([`same_gds`]), where the object that holds
/// it stands for the routing shape's layer too, as a row of cells' bound
/// stands for via3 over a cell's top plate's cut, `capm_via`, on sky130A,
/// but one that the
/// proof takes as one conductor with it. Two shapes stand far enough apart
/// where `apart` says so: the proof by its differences, the drawing by the
/// final geometry, the cuts that the drawing fills among it. A lack names
/// the shape and the object, or the shape drawn before.
#[allow(clippy::too_many_arguments)]
pub fn declared(
    tech: &Tech,
    footprints: &[Footprint],
    base: &[Footprint],
    owned: &[Option<String>],
    objects: &Ordered<String, Object>,
    object_joints: &Ordered<String, BTreeSet<String>>,
    at: At,
    one: One,
    apart: &mut Apart<'_>,
) -> Result<Vec<Lacked>, Failed> {
    let mut found = Vec::new();
    let lack = |found: &mut Vec<Lacked>, a: &Footprint, b: &Footprint, gap: i64| {
        found.extend(lacked(
            a,
            b,
            Lacking::Unseparated(Unseparated {
                first: a.owner.clone(),
                first_layer: a.layer.clone(),
                first_net: a.net.clone(),
                second: b.owner.clone(),
                second_layer: b.layer.clone(),
                second_net: b.net.clone(),
                by: By::None,
                gap,
                statement: String::new(),
                one_net: a.net == b.net,
            }),
        ));
    };
    // Each pair is read in the order in which every object and every shape
    // was, each lacking what it did: the routing's shapes by layer (`ByLayer`)
    // give an object those of the layers that it keeps a space on, a cell's
    // shape those that its row's bound or its holder asks of, and the rest,
    // which ask nothing before any call that could fail or answer, are
    // never read. A routing shape is where the solve put it once, the first
    // time that a pair asks, or else for the wide metal (`at`, the same
    // answer for the same shape).
    let layered = ByLayer::of(footprints);
    let placed: Vec<OnceCell<Shape>> = vec![OnceCell::new(); footprints.len()];
    let at_routed = |i: usize| placed_once(&placed, footprints, at, i).map(|s| s.rect);
    for (name, o) in objects.iter() {
        if o.no_layers || o.spaces.iter().all(|(_, &nm)| nm <= 0) {
            continue;
        }
        // Its spaces on each layer of the routing's, read once
        // (`Object::space_on`).
        let spaces: Vec<lowered_rows::SpaceOn> = layered
            .names
            .iter()
            .map(|layer| {
                #[cfg(test)]
                testing::count(|c| c.spaces += 1);
                o.space_on(layer)
            })
            .collect();
        let keeping: Vec<usize> = (0..spaces.len()).filter(|&l| spaces[l].any()).collect();
        if keeping.is_empty() {
            continue;
        }
        // The object as a shape on each layer, made when a pair first asks.
        let held: Vec<OnceCell<Footprint>> = vec![OnceCell::new(); spaces.len()];
        for &i in layered.on(&keeping).iter() {
            let a = &footprints[i];
            #[cfg(test)]
            testing::count(|c| c.objects += 1);
            let Some(space) = spaces[layered.of[i]].from(&a.net) else {
                continue;
            };
            if space <= 0 || a.owner == *name {
                continue;
            }
            let b = held[layered.of[i]].get_or_init(|| {
                #[cfg(test)]
                testing::count(|c| c.held += 1);
                let mut b = placing::fixed(name, &Shape::new(&a.layer, o.rect, &o.net));
                if let Some(joints) = object_joints.get(name.as_str()) {
                    b.joins = joints.clone();
                }
                b
            });
            if one(a, b) {
                continue;
            }
            let r = at_routed(i)?;
            // Inside a bound, the cells' own shapes answer (`crosses`).
            if o.net.is_empty() && r.overlaps(&o.rect) {
                continue;
            }
            if !apart(a, b, space, &r, &o.rect)? {
                lack(&mut found, a, b, space);
            }
        }
    }
    // Each cell's shape of a row of cells, the shapes drawn before that its
    // row owns, against the routing's shapes at the seam's spaces between
    // their layers (`Object.crosses`); a routing metal that merges, as drawn,
    // with metal of its net and layer that overlaps the cell's shape, as a
    // landing's pad on a bottom plate's metal does under its top plate, is of
    // that metal, which encloses the shape, and keeps nothing from it.
    let drawn_base: Vec<Shape> = base
        .iter()
        .map(|b| at(b).map_err(Failed::Layout))
        .collect::<Result<_, Failed>>()?;
    let piece = pieces(&drawn_base);
    // The layers of the shapes drawn before, each numbered once.
    let mut base_layers: BTreeMap<&str, usize> = BTreeMap::new();
    let base_layer: Vec<usize> = base
        .iter()
        .map(|b| {
            let next = base_layers.len();
            *base_layers.entry(b.layer.as_str()).or_insert(next)
        })
        .collect();
    let mut base_names: Vec<&str> = vec![""; base_layers.len()];
    for (&layer, &k) in &base_layers {
        base_names[k] = layer;
    }
    for (name, o) in objects.iter() {
        if o.crosses.is_empty() || o.row.is_empty() {
            continue;
        }
        // Of a cell's shape on each layer, the routing's shapes, in their
        // order, that the seam's spaces hold it from, each at the first
        // space that `crosses` gives between the two layers; made when a
        // shape of the layer first asks.
        let crossing: Vec<OnceCell<Vec<(usize, i64)>>> = vec![OnceCell::new(); base_names.len()];
        let crossing_of = |k: usize| {
            crossing[k].get_or_init(|| {
                #[cfg(test)]
                testing::count(|c| c.lists += 1);
                let by: Vec<Option<i64>> = layered
                    .names
                    .iter()
                    .map(|layer| {
                        o.crosses
                            .iter()
                            .find(|(l, other, _)| l == base_names[k] && other == layer)
                            .map(|&(_, _, nm)| nm)
                    })
                    .collect();
                (0..footprints.len())
                    .filter_map(|i| by[layered.of[i]].map(|nm| (i, nm)))
                    .collect()
            })
        };
        for (j, b) in base.iter().enumerate() {
            if owned.get(j).and_then(|r| r.as_deref()) != Some(o.row.as_str()) {
                continue;
            }
            let s = drawn_base[j].rect;
            for &(i, nm) in crossing_of(base_layer[j]) {
                let (a, nm) = (&footprints[i], &nm);
                #[cfg(test)]
                testing::count(|c| c.crossing += 1);
                if a.owner == *name || one(a, b) {
                    continue;
                }
                let r = at_routed(i)?;
                let encloses = tech.is_conductor(&a.layer)
                    && drawn_base.iter().enumerate().any(|(k, m)| {
                        m.layer == a.layer
                            && m.net == a.net
                            && m.rect.touches(&r)
                            && drawn_base
                                .iter()
                                .zip(&piece)
                                .any(|(n, p)| *p == piece[k] && n.rect.overlaps(&s))
                    });
                if encloses {
                    continue;
                }
                if !apart(a, b, *nm, &r, &s)? {
                    lack(&mut found, a, b, *nm);
                }
            }
        }
    }
    // The routing's metal and the shapes drawn before it, merged as drawn,
    // where the decks hold a stub of wide metal to the wide metal's space
    // (`spacing::wide_pieces`, `Layer.wide_stubs`), where the pair proof
    // takes each rectangle by its own width ([`check_separation`]) and holds
    // a shape wide both ways itself to its space. Held whole (gf180mcuD's
    // MT.2b), a narrow shape of a wide piece, as a short stub of a wide
    // plate, keeps the piece's wide space from each shape of its layer that
    // isn't of the piece, routed or drawn before, which the orders keep of
    // the routing's own pieces (`placing::PieceWidths`), proven as any
    // other. Held within a halo (sky130A's m1.3a, m2.3a, m3.3c, m4.5a), its
    // metal within the space of the wide shape keeps the space, which no
    // order keeps, as the orders read a footprint as one rectangle, which
    // the halo cuts: measured as drawn, as `finish` measures it
    // (`spacing::wide_stubs`).
    // Two shapes drawn before the routing are their cells' to keep apart,
    // but where the routing makes them a stub and other metal, which it
    // keeps as drawn too.
    let routed: Vec<Shape> = (0..footprints.len())
        .map(|i| placed_once(&placed, footprints, at, i).cloned())
        .collect::<Result<_, Failed>>()?;
    let views: Vec<spacing::Shape> = routed
        .iter()
        .chain(&drawn_base)
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let wide = spacing::wide_pieces(tech, &views)?;
    if wide.iter().any(Option::is_some) {
        let all: Vec<&Footprint> = footprints.iter().chain(base).collect();
        let drawn_before = |i: usize, j: usize| i >= routed.len() && j >= routed.len();
        let mut kept: BTreeMap<(usize, usize), i64> = BTreeMap::new();
        for (i, p) in wide.iter().enumerate() {
            let Some(p) = p
                .as_ref()
                .filter(|p| !p.own && p.reading == WideStubs::Whole)
            else {
                continue;
            };
            for (j, other) in views.iter().enumerate() {
                if j == i
                    || other.layer != views[i].layer
                    || wide[j]
                        .as_ref()
                        .is_some_and(|q| q.piece == p.piece || q.own)
                    || drawn_before(i, j)
                {
                    continue;
                }
                let most = kept.entry((i.min(j), i.max(j))).or_insert(0);
                *most = (*most).max(p.space);
            }
        }
        for ((i, j), space) in kept {
            let (a, b) = (all[i], all[j]);
            if one(a, b) {
                continue;
            }
            if !apart(a, b, space, &views[i].rect, &views[j].rect)? {
                lack(&mut found, a, b, space);
            }
        }
        // Two shapes drawn before the routing that are a stub and other
        // metal only with it, as a routed plate makes a cell's narrow stub
        // of its net wide, are the routing's to keep: what they were before
        // it, as they stand, is their cells'.
        let n = routed.len();
        let before: BTreeSet<(usize, usize)> = spacing::wide_stubs(tech, &views[n..])?
            .into_iter()
            .map(|s| (s.stub + n, s.other + n))
            .collect();
        for stub in spacing::wide_stubs(tech, &views)? {
            let (i, j) = (stub.stub, stub.other);
            let made = drawn_before(i, j) && !before.contains(&(i, j));
            // Of two shapes drawn before the routing, `wide_stubs` found the
            // stub and the other in different pieces, which the decks space
            // whatever `one` takes of their owners, two shapes that no
            // object holds among them.
            if !made
                && (stub.reading != WideStubs::Halo
                    || drawn_before(i, j)
                    || wide[j].as_ref().is_some_and(|q| q.own)
                    || one(all[i], all[j]))
            {
                continue;
            }
            let (a, b) = if i < j {
                (all[i], all[j])
            } else {
                (all[j], all[i])
            };
            lack(&mut found, a, b, stub.space);
        }
    }
    // Of a shape drawn before on each layer, the routing's layers of its
    // GDS layer but its own.
    let aliased: Vec<Vec<usize>> = base_names
        .iter()
        .map(|&b| {
            (0..layered.names.len())
                .filter(|&l| layered.names[l] != b && same_gds(tech, layered.names[l], b))
                .collect()
        })
        .collect();
    for (j, b) in base.iter().enumerate() {
        let Some(holder) = objects.get(b.owner.as_str()) else {
            continue;
        };
        let held: Vec<usize> = aliased[base_layer[j]]
            .iter()
            .copied()
            .filter(|&l| holder.layers.iter().any(|h| h == layered.names[l]))
            .collect();
        for &i in layered.on(&held).iter() {
            let a = &footprints[i];
            #[cfg(test)]
            testing::count(|c| c.aliased += 1);
            if a.net == b.net && one(a, b) {
                continue;
            }
            let gap = spacing::layer_space(tech, &a.layer, &a.layer)?
                .max(spacing::layer_space(tech, &b.layer, &b.layer)?);
            // Both where `routed` and `drawn_base` placed them.
            let (r, s) = (routed[i].rect, drawn_base[j].rect);
            if !apart(a, b, gap, &r, &s)? {
                lack(&mut found, a, b, gap);
            }
        }
    }
    Ok(found)
}

/// `footprints[i]` where the solve put it (`at`), placed the first time that
/// it is asked and kept in `placed` for every later asking: `at` gives the
/// same shape for the same footprint, and a failure is met the first time,
/// as it was where each asking placed it.
fn placed_once<'p>(
    placed: &'p [OnceCell<Shape>],
    footprints: &[Footprint],
    at: At,
    i: usize,
) -> Result<&'p Shape, Failed> {
    if let Some(shape) = placed[i].get() {
        return Ok(shape);
    }
    let shape = at(&footprints[i]).map_err(Failed::Layout)?;
    Ok(placed[i].get_or_init(|| shape))
}

#[cfg(test)]
#[path = "declared_tests.rs"]
mod tests;
