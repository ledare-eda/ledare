// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the proof lacks of the spaces that objects declare (`declared`),
//! which no rule between two layers by name asks.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use exact::Ordered;
use failures::By;
use geometry::Rect;
use lowered_rows::Object;
use placing::Footprint;
use shapes::Shape;
use spacing::WidePiece;
use tech::{Tech, WideStubs};

use super::facing::{ByLayer, same_gds};
use super::joints::pieces;
use super::separation::{At, Failed, Lacked, One, unseparated};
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
    // Each pair is read in the order in which every object and every shape
    // was, each lacking what it did: the routing's shapes by layer (`ByLayer`)
    // give an object those of the layers that it keeps a space on, a cell's
    // shape those that its row's bound or its holder asks of, and the rest,
    // which ask nothing before any call that could fail or answer, are
    // never read. A routing shape is where the solve put it once, the first
    // time that a pair asks, or else for the wide metal (`at`, the same
    // answer for the same shape).
    let routed = Routed {
        footprints,
        layered: ByLayer::of(footprints),
        placed: vec![OnceCell::new(); footprints.len()],
        at,
    };
    let mut asking = Asking {
        one,
        apart,
        found: Vec::new(),
    };
    objects_lacked(&routed, objects, object_joints, &mut asking)?;
    let base = Base::of(base, at)?;
    seams_lacked(tech, &routed, &base, owned, objects, &mut asking)?;
    wide_metal_lacked(tech, &routed, &base, &mut asking)?;
    aliases_lacked(tech, &routed, &base, objects, &mut asking)?;
    Ok(asking.found)
}

/// The routing's shapes as [`declared`] reads them: by layer, and each where
/// the solve put it.
struct Routed<'a> {
    footprints: &'a [Footprint],
    layered: ByLayer<'a>,
    placed: Vec<OnceCell<Shape>>,
    at: At<'a>,
}

impl Routed<'_> {
    /// `footprints[i]` where the solve put it (`at`), placed the first time
    /// that it is asked and kept in `placed` for every later asking: `at`
    /// gives the same shape for the same footprint, and a failure is met the
    /// first time, as it was where each asking placed it.
    fn at(&self, i: usize) -> Result<&Shape, Failed> {
        if let Some(shape) = self.placed[i].get() {
            return Ok(shape);
        }
        let shape = (self.at)(&self.footprints[i]).map_err(Failed::Layout)?;
        Ok(self.placed[i].get_or_init(|| shape))
    }
}

/// The shapes drawn before the routing as [`declared`] reads them.
struct Base<'a> {
    footprints: &'a [Footprint],
    /// Each where it stands.
    drawn: Vec<Shape>,
    /// The piece of merged metal that each is of ([`pieces`]).
    piece: Vec<usize>,
    /// Their layers, each once, and each shape's place among them.
    names: Vec<&'a str>,
    layer: Vec<usize>,
}

impl<'a> Base<'a> {
    fn of(footprints: &'a [Footprint], at: At) -> Result<Base<'a>, Failed> {
        let drawn: Vec<Shape> = footprints
            .iter()
            .map(|b| at(b).map_err(Failed::Layout))
            .collect::<Result<_, Failed>>()?;
        let ByLayer { names, of, .. } = ByLayer::of(footprints);
        Ok(Base {
            footprints,
            piece: pieces(&drawn),
            drawn,
            names,
            layer: of,
        })
    }

    /// Whether metal of `a`'s net and layer, `a` standing at `r`, merges, as
    /// drawn, with a piece of these that overlaps the shape at `s`.
    fn encloses(&self, a: &Footprint, r: &Rect, s: &Rect) -> bool {
        self.drawn.iter().enumerate().any(|(k, m)| {
            m.layer == a.layer
                && m.net == a.net
                && m.rect.touches(r)
                && self
                    .drawn
                    .iter()
                    .zip(&self.piece)
                    .any(|(n, p)| *p == self.piece[k] && n.rect.overlaps(s))
        })
    }
}

/// What [`declared`] asks of each pair, and what the pairs lack so far.
struct Asking<'a, 'p> {
    one: One<'a>,
    apart: &'a mut Apart<'p>,
    found: Vec<Lacked>,
}

impl Asking<'_, '_> {
    /// Holds `a`, at `r`, `gap` from `b`, at `s`: a lack where they don't
    /// stand so far apart.
    fn apart(
        &mut self,
        a: &Footprint,
        b: &Footprint,
        gap: i64,
        r: &Rect,
        s: &Rect,
    ) -> Result<(), Failed> {
        if !(self.apart)(a, b, gap, r, s)? {
            self.lack(a, b, gap);
        }
        Ok(())
    }

    /// Takes that `a` and `b` lack `gap`.
    fn lack(&mut self, a: &Footprint, b: &Footprint, gap: i64) {
        let one_net = a.net == b.net;
        self.found
            .extend(unseparated(a, b, gap, By::None, String::new(), one_net));
    }
}

/// Each object's spaces of its own from the routing's shapes.
fn objects_lacked(
    routed: &Routed,
    objects: &Ordered<String, Object>,
    object_joints: &Ordered<String, BTreeSet<String>>,
    asking: &mut Asking,
) -> Result<(), Failed> {
    for (name, o) in objects.iter() {
        if o.no_layers || o.spaces.iter().all(|(_, &nm)| nm <= 0) {
            continue;
        }
        // Its spaces on each layer of the routing's, read once
        // (`Object::space_on`).
        let spaces: Vec<lowered_rows::SpaceOn> = routed
            .layered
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
        for &i in routed.layered.on(&keeping).iter() {
            let a = &routed.footprints[i];
            #[cfg(test)]
            testing::count(|c| c.objects += 1);
            let Some(space) = spaces[routed.layered.of[i]].from(&a.net) else {
                continue;
            };
            if space <= 0 || a.owner == *name {
                continue;
            }
            let b = held[routed.layered.of[i]].get_or_init(|| {
                #[cfg(test)]
                testing::count(|c| c.held += 1);
                let mut b = placing::fixed(name, &Shape::new(&a.layer, o.rect, &o.net));
                if let Some(joints) = object_joints.get(name.as_str()) {
                    b.joins = joints.clone();
                }
                b
            });
            if (asking.one)(a, b) {
                continue;
            }
            let r = routed.at(i)?.rect;
            // Inside a bound, the cells' own shapes answer (`crosses`).
            if o.net.is_empty() && r.overlaps(&o.rect) {
                continue;
            }
            asking.apart(a, b, space, &r, &o.rect)?;
        }
    }
    Ok(())
}

/// Each cell's shape of a row of cells, the shapes drawn before that its
/// row owns, against the routing's shapes at the seam's spaces between
/// their layers (`Object.crosses`); a routing metal that merges, as drawn,
/// with metal of its net and layer that overlaps the cell's shape, as a
/// landing's pad on a bottom plate's metal does under its top plate, is of
/// that metal, which encloses the shape, and keeps nothing from it.
fn seams_lacked(
    tech: &Tech,
    routed: &Routed,
    base: &Base,
    owned: &[Option<String>],
    objects: &Ordered<String, Object>,
    asking: &mut Asking,
) -> Result<(), Failed> {
    for (name, o) in objects.iter() {
        if o.crosses.is_empty() || o.row.is_empty() {
            continue;
        }
        // Of a cell's shape on each layer, the routing's shapes, in their
        // order, that the seam's spaces hold it from, each at the first
        // space that `crosses` gives between the two layers; made when a
        // shape of the layer first asks.
        let crossing: Vec<OnceCell<Vec<(usize, i64)>>> = vec![OnceCell::new(); base.names.len()];
        let crossing_of = |k: usize| {
            crossing[k].get_or_init(|| {
                #[cfg(test)]
                testing::count(|c| c.lists += 1);
                let by: Vec<Option<i64>> = routed
                    .layered
                    .names
                    .iter()
                    .map(|layer| {
                        o.crosses
                            .iter()
                            .find(|(l, other, _)| l == base.names[k] && other == layer)
                            .map(|&(_, _, nm)| nm)
                    })
                    .collect();
                (0..routed.footprints.len())
                    .filter_map(|i| by[routed.layered.of[i]].map(|nm| (i, nm)))
                    .collect()
            })
        };
        for (j, b) in base.footprints.iter().enumerate() {
            if owned.get(j).and_then(|r| r.as_deref()) != Some(o.row.as_str()) {
                continue;
            }
            let s = base.drawn[j].rect;
            for &(i, nm) in crossing_of(base.layer[j]) {
                let a = &routed.footprints[i];
                #[cfg(test)]
                testing::count(|c| c.crossing += 1);
                if a.owner == *name || (asking.one)(a, b) {
                    continue;
                }
                let r = routed.at(i)?.rect;
                if tech.is_conductor(&a.layer) && base.encloses(a, &r, &s) {
                    continue;
                }
                asking.apart(a, b, nm, &r, &s)?;
            }
        }
    }
    Ok(())
}

/// The routing's metal and the shapes drawn before it, merged as drawn.
struct Merged<'a> {
    /// How many of the shapes are the routing's, which come first.
    routed: usize,
    footprints: Vec<&'a Footprint>,
    views: Vec<spacing::Shape<'a>>,
    /// The piece of wide metal that each is of, if any.
    wide: Vec<Option<WidePiece>>,
}

impl Merged<'_> {
    /// Whether both shapes were drawn before the routing.
    fn drawn_before(&self, i: usize, j: usize) -> bool {
        i >= self.routed && j >= self.routed
    }
}

/// The routing's metal and the shapes drawn before it, merged as drawn,
/// where the decks hold a stub of wide metal to the wide metal's space
/// (`spacing::wide_pieces`, `Layer.wide_stubs`), where the pair proof
/// takes each rectangle by its own width (`check_separation`) and holds
/// a shape wide both ways itself to its space.
fn wide_metal_lacked(
    tech: &Tech,
    routed: &Routed,
    base: &Base,
    asking: &mut Asking,
) -> Result<(), Failed> {
    let shapes: Vec<&Shape> = (0..routed.footprints.len())
        .map(|i| routed.at(i))
        .collect::<Result<_, Failed>>()?;
    let views: Vec<spacing::Shape> = shapes
        .into_iter()
        .chain(&base.drawn)
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let wide = spacing::wide_pieces(tech, &views)?;
    if wide.iter().all(Option::is_none) {
        return Ok(());
    }
    let merged = Merged {
        routed: routed.footprints.len(),
        footprints: routed.footprints.iter().chain(base.footprints).collect(),
        views,
        wide,
    };
    whole_stubs_lacked(&merged, asking)?;
    halo_stubs_lacked(tech, &merged, asking)
}

/// Each narrow shape of a wide piece that the decks hold whole (gf180mcuD's
/// MT.2b), as a short stub of a wide plate: it keeps the piece's wide space
/// from each shape of its layer that isn't of the piece, routed or drawn
/// before, which the orders keep of the routing's own pieces
/// (`placing::PieceWidths`), proven as any other. Two shapes drawn before the
/// routing are their cells' to keep apart.
fn whole_stubs_lacked(merged: &Merged, asking: &mut Asking) -> Result<(), Failed> {
    let Merged { views, wide, .. } = merged;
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
                || merged.drawn_before(i, j)
            {
                continue;
            }
            let most = kept.entry((i.min(j), i.max(j))).or_insert(0);
            *most = (*most).max(p.space);
        }
    }
    for ((i, j), space) in kept {
        let (a, b) = (merged.footprints[i], merged.footprints[j]);
        if (asking.one)(a, b) {
            continue;
        }
        asking.apart(a, b, space, &views[i].rect, &views[j].rect)?;
    }
    Ok(())
}

/// Each stub of wide metal that the decks hold within a halo (sky130A's
/// m1.3a, m2.3a, m3.3c, m4.5a): its metal within the space of the wide shape
/// keeps the space, which no order keeps, as the orders read a footprint as
/// one rectangle, which the halo cuts: measured as drawn, as `finish`
/// measures it (`spacing::wide_stubs`). Two shapes drawn before the routing
/// are their cells' to keep apart, but where the routing makes them a stub
/// and other metal, which it keeps as drawn too.
fn halo_stubs_lacked(tech: &Tech, merged: &Merged, asking: &mut Asking) -> Result<(), Failed> {
    let Merged {
        footprints,
        views,
        wide,
        ..
    } = merged;
    // Two shapes drawn before the routing that are a stub and other
    // metal only with it, as a routed plate makes a cell's narrow stub
    // of its net wide, are the routing's to keep: what they were before
    // it, as they stand, is their cells'.
    let n = merged.routed;
    let before: BTreeSet<(usize, usize)> = spacing::wide_stubs(tech, &views[n..])?
        .into_iter()
        .map(|s| (s.stub + n, s.other + n))
        .collect();
    for stub in spacing::wide_stubs(tech, views)? {
        let (i, j) = (stub.stub, stub.other);
        let made = merged.drawn_before(i, j) && !before.contains(&(i, j));
        // Of two shapes drawn before the routing, `wide_stubs` found the
        // stub and the other in different pieces, which the decks space
        // whatever `one` takes of their owners, two shapes that no
        // object holds among them.
        if !made
            && (stub.reading != WideStubs::Halo
                || merged.drawn_before(i, j)
                || wide[j].as_ref().is_some_and(|q| q.own)
                || (asking.one)(footprints[i], footprints[j]))
        {
            continue;
        }
        asking.lack(footprints[i.min(j)], footprints[i.max(j)], stub.space);
    }
    Ok(())
}

/// Each of the routing's shapes against a shape drawn before it on another
/// layer of its GDS layer ([`same_gds`]), which an object that stands for
/// the routing shape's layer too holds.
fn aliases_lacked(
    tech: &Tech,
    routed: &Routed,
    base: &Base,
    objects: &Ordered<String, Object>,
    asking: &mut Asking,
) -> Result<(), Failed> {
    let layered = &routed.layered;
    // Of a shape drawn before on each layer, the routing's layers of its
    // GDS layer but its own.
    let aliased: Vec<Vec<usize>> = base
        .names
        .iter()
        .map(|&b| {
            (0..layered.names.len())
                .filter(|&l| layered.names[l] != b && same_gds(tech, layered.names[l], b))
                .collect()
        })
        .collect();
    for (j, b) in base.footprints.iter().enumerate() {
        let Some(holder) = objects.get(b.owner.as_str()) else {
            continue;
        };
        let held: Vec<usize> = aliased[base.layer[j]]
            .iter()
            .copied()
            .filter(|&l| holder.layers.iter().any(|h| h == layered.names[l]))
            .collect();
        for &i in layered.on(&held).iter() {
            let a = &routed.footprints[i];
            #[cfg(test)]
            testing::count(|c| c.aliased += 1);
            if a.net == b.net && (asking.one)(a, b) {
                continue;
            }
            let gap = spacing::layer_space(tech, &a.layer, &a.layer)?
                .max(spacing::layer_space(tech, &b.layer, &b.layer)?);
            asking.apart(a, b, gap, &routed.at(i)?.rect, &base.drawn[j].rect)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "declared_tests.rs"]
mod tests;
