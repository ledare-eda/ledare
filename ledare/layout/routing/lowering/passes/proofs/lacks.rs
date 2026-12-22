// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Everything that the separation proof of a drawing lacks (`lacks`), pair
//! by pair in `facing`'s order, and what the MIM capacitors' bottom plates
//! lack as the decks grow them (`deck_plates_lacked`).

use std::collections::{BTreeSet, HashMap};

use constraints::Constraints;
use exact::Ordered;
use failures::By;
use geometry::Rect;
use graph_order::{Holders, Places, UNHELD};
use lowered_rows::Object;
use metric::Solver;
use placing::Footprint;
use request::Request;
use results::Clusters;
use shapes::Shape;
use spacing::DeckPlate;
use spacings::Asked;
use tech::Tech;

use super::declared::declared;
use super::facing::facing;
use super::merged_metal::{Metal, corners, unfilled};
use super::separated;
use super::separation::{At, Failed, Lacked, One, Pairs, Placed, Separation, unseparated};

/// The row that owns each of `base_shapes`, the shapes drawn before the
/// routing, by its place among them, of the request's rows' owners
/// (`Rows::owners`), a row of cells' cells' shapes among them; None of one
/// that no row owns (`owned_rows`).
pub fn owned_rows(request: &Request, base_shapes: &[Shape]) -> Vec<Option<String>> {
    let owners = request.placed.native_rows.as_ref().map(|n| &n.owners);
    base_shapes
        .iter()
        .map(|s| owners.and_then(|o| o.get(s)).cloned())
        .collect()
}

/// Every separation that the proof lacks (`lacks`), of two of `footprints`,
/// and of one of them and a shape drawn before the routing, each with its
/// `joints` (`native_joints`), but those that it takes as one conductor
/// (`one`), of one net as of two, or of one of them and a capacitor's
/// plate's edge; of two that it takes as one, a gap between them that no
/// fill closes (`unfilled`); where a net's merged metal meets itself
/// corner to corner (`corners`); of each room of an end pad (`rooms`), its
/// separation from the shapes and rooms of other nets, as a pad's, though
/// the lowering draws no room, but from a shape drawn before the routing
/// that no placed object holds, which no order can keep it from
/// (decisions/routing.md, "The lowering keeps the room of the end
/// pad ..."); and how many pairs lack one, a fill's lack being one for each
/// of its objects. Each shape where
/// the solve put it (`at`), each proof by `constraints`, in the order of
/// `facing`'s pairs, the rooms' last.
#[allow(clippy::too_many_arguments)]
pub fn lacks<S: Solver + Clone>(
    tech: &Tech,
    constraints: &mut Constraints<S>,
    footprints: &[Footprint],
    rooms: &[Footprint],
    base_shapes: &[Shape],
    joints: &[BTreeSet<String>],
    owned: &[Option<String>],
    objects: &Ordered<String, Object>,
    object_joints: &Ordered<String, BTreeSet<String>>,
    places: &Places,
    spaced: &Asked,
    clustered: &Clusters,
    at: At,
    one: One,
) -> Result<(Vec<Lacked>, usize), Failed> {
    let mut proof = Proof {
        tech,
        pairs: Pairs::new(tech, constraints, Some(clustered), at),
        one,
        metal: Metal::new(footprints, base_shapes, at),
        given: Separation {
            spaced: Some(spaced),
            clustered: Some(clustered),
            ..Separation::default()
        },
        spaced,
        lacks: Vec::new(),
        lacking: 0,
    };
    let routed = proof.pairs.placed(footprints);
    let rooms = proof.pairs.placed(rooms);
    proof.routed(&routed)?;
    let before = Before::of(tech, base_shapes, joints, &Holders::of(objects, places));
    let base = proof.pairs.placed(&before.footprints);
    proof.drawn_before(&routed, &before, &base)?;
    let found = deck_plates_lacked(tech, &mut proof.pairs, &routed, &rooms, &before, one)?;
    proof.each_lacks(found);
    let mut apart = |a: &Footprint, b: &Footprint, gap: i64, r: &Rect, s: &Rect| {
        Ok(separated(
            proof.pairs.constraints,
            a,
            b,
            gap.into(),
            Some((r, s)),
        )?)
    };
    let found = declared(
        tech,
        footprints,
        before.shaped(),
        owned,
        objects,
        object_joints,
        at,
        one,
        &mut apart,
    )?;
    proof.each_lacks(found);
    proof.rooms(&rooms, &routed)?;
    proof.rooms_from_before(&rooms, &before, &base)?;
    let found = corners(tech, footprints, before.shaped(), at)?;
    let named: BTreeSet<(&str, &str)> = found
        .iter()
        .map(|(lack, _)| (lack.first.as_str(), lack.second.as_str()))
        .collect();
    proof.lacking += named.len();
    proof.lacks.extend(found);
    Ok((proof.lacks, proof.lacking))
}

/// [`lacks`] as it asks its pairs in turn: what every pair is asked by, and
/// what they lack so far.
struct Proof<'p, 'a, S: Solver + Clone> {
    tech: &'a Tech,
    pairs: Pairs<'p, 'a, S>,
    one: One<'a>,
    /// Each net's metal, which closes a gap between two shapes of one
    /// conductor.
    metal: Metal<'a>,
    /// What a pair of the routing's shapes is asked by.
    given: Separation<'a>,
    spaced: &'a Asked,
    lacks: Vec<Lacked>,
    /// How many pairs lack one: a fill's lack is one for each of its objects.
    lacking: usize,
}

impl<'a, S: Solver + Clone> Proof<'_, 'a, S> {
    /// Takes what one pair lacks.
    fn pair_lacks(&mut self, found: Vec<Lacked>) {
        self.lacking += usize::from(!found.is_empty());
        self.lacks.extend(found);
    }

    /// Takes `found`, each of a pair of its own.
    fn each_lacks(&mut self, found: Vec<Lacked>) {
        self.lacking += found.len();
        self.lacks.extend(found);
    }

    /// What a pair with an end pad's room is asked by: no arrays' gap, as a
    /// room is a pad's metal.
    fn room_given(&self) -> Separation<'a> {
        Separation {
            clustered: None,
            ..self.given
        }
    }

    /// Whether the room `a` is kept from `b`, another net's shape or room: but
    /// where a shield statement pairs the nets (`Asked::room_kept`).
    fn room_kept(&self, a: &Footprint, b: &Footprint) -> bool {
        a.net != b.net && self.spaced.room_kept(&a.net, &b.net)
    }

    /// Each two of the routing's shapes: the gap that no fill closes of two
    /// of one conductor, else their separation.
    fn routed(&mut self, routed: &Placed) -> Result<(), Failed> {
        for (i, j) in facing(self.tech, routed.footprints, None)? {
            let (a, b) = (&routed.footprints[i], &routed.footprints[j]);
            let found = if (self.one)(a, b) {
                unfilled(self.tech, a, b, self.pairs.at, &self.metal)?
            } else {
                self.pairs
                    .lacked(routed.shape(i), routed.shape(j), &self.given)?
            };
            self.pair_lacks(found);
        }
        Ok(())
    }

    /// Each of the routing's shapes from each shape drawn before it, and from
    /// each top plate's projection on its layer.
    fn drawn_before(
        &mut self,
        routed: &Placed,
        before: &Before,
        base: &Placed,
    ) -> Result<(), Failed> {
        for (i, j) in facing(self.tech, routed.footprints, Some(base.footprints))? {
            let (a, b) = (&routed.footprints[i], &base.footprints[j]);
            let edge = j >= before.shapes.len();
            if edge && a.layer != b.layer {
                continue;
            }
            // A shape drawn before the routing of the footprint's own net is
            // held apart from it as another routed shape of its net is, the
            // layer's space, unless the proof takes the two as one conductor,
            // where a fill closes a notch that they leave, or the proof lacks
            // it.
            if !edge && a.net == b.net && (self.one)(a, b) {
                let found = unfilled(self.tech, a, b, self.pairs.at, &self.metal)?;
                self.pair_lacks(found);
                continue;
            }
            // A routed via's cut keeps the arrays' gap from the cuts drawn
            // before the routing that the rule holds it apart from.
            let given = Separation {
                plate: before.plate_space(self.tech, a, j),
                edge,
                drawn_before: true,
                ..self.given
            };
            let found = self.pairs.lacked(routed.shape(i), base.shape(j), &given)?;
            self.pair_lacks(found);
        }
        Ok(())
    }

    /// Each room of an end pad from the shapes and the rooms of other nets.
    fn rooms(&mut self, rooms: &Placed, routed: &Placed) -> Result<(), Failed> {
        let given = self.room_given();
        let count = routed.footprints.len();
        let others = [routed.footprints, rooms.footprints].concat();
        for (i, j) in facing(self.tech, rooms.footprints, Some(&others))? {
            let (a, b) = (&rooms.footprints[i], &others[j]);
            // Each pair of rooms once, the earlier first.
            if !self.room_kept(a, b) || (j >= count && j - count <= i) {
                continue;
            }
            let other = if j < count {
                routed.shape(j)
            } else {
                rooms.shape(j - count)
            };
            let found = self.pairs.lacked(rooms.shape(i), other, &given)?;
            self.pair_lacks(found);
        }
        Ok(())
    }

    /// Each room of an end pad from the shapes of other nets drawn before the
    /// routing.
    fn rooms_from_before(
        &mut self,
        rooms: &Placed,
        before: &Before,
        base: &Placed,
    ) -> Result<(), Failed> {
        let given = Separation {
            drawn_before: true,
            ..self.room_given()
        };
        for (i, j) in facing(self.tech, rooms.footprints, Some(before.shaped()))? {
            let (a, b) = (&rooms.footprints[i], &base.footprints[j]);
            // Of a shape drawn before the routing, one that a placed object
            // holds, which an order can keep the room from: one that none
            // holds is no order's (`graph_order::UNHELD`), and the room only
            // as far from it as the solve happens to stand them.
            if b.owner == UNHELD || !self.room_kept(a, b) {
                continue;
            }
            let found = self.pairs.lacked(rooms.shape(i), base.shape(j), &given)?;
            self.pair_lacks(found);
        }
        Ok(())
    }
}

/// The shapes drawn before the routing, `shapes`, as the proof reads them.
struct Before<'a> {
    shapes: &'a [Shape],
    views: Vec<spacing::Shape<'a>>,
    /// Each shape as a footprint of the object that holds it, with its joints,
    /// then each top plate's projection onto a layer that it keeps shapes
    /// from straddling, as a shape of the plate's net on that layer.
    footprints: Vec<Footprint>,
    /// The space that each shape that is a capacitor's bottom plate keeps, by
    /// its place.
    plates: HashMap<usize, i64>,
}

impl<'a> Before<'a> {
    fn of(
        tech: &Tech,
        shapes: &'a [Shape],
        joints: &[BTreeSet<String>],
        holders: &Holders,
    ) -> Before<'a> {
        let views: Vec<spacing::Shape> = shapes
            .iter()
            .map(|s| spacing::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let plates = spacing::capacitor_spaces(tech, &views)
            .into_iter()
            .collect();
        let footprint = |shape: &Shape| placing::fixed(holders.holder(shape), shape);
        let mut footprints: Vec<Footprint> = shapes
            .iter()
            .enumerate()
            .map(|(i, shape)| Footprint {
                joins: joints[i].clone(),
                ..footprint(shape)
            })
            .collect();
        footprints.extend(
            spacing::plate_obstacles(tech, &views)
                .into_iter()
                .map(|o| footprint(&Shape::new(o.layer, o.rect, &shapes[o.of].net))),
        );
        Before {
            shapes,
            views,
            footprints,
            plates,
        }
    }

    /// The shapes' own footprints, without the projections.
    fn shaped(&self) -> &[Footprint] {
        &self.footprints[..self.shapes.len()]
    }

    /// The space that a MIM capacitor's bottom plate keeps, where the
    /// footprint at `j` is one, from `a` on its layer: from other nets, and,
    /// where the decks measure the plate as drawn, from its own net too, but
    /// for what the proof takes as one conductor with it, which
    /// [`Proof::drawn_before`] never asks of: sky130A's capm.2b_a holds every
    /// met3 polygon that doesn't touch the plate 1.2 um from it, whatever its
    /// net. Where the decks grow the plate (`CapacitorLayout.plate_reach_nm`,
    /// gf180mcuD's MIMTM.1), `deck_plates_lacked` holds the grown plate from
    /// every shape.
    fn plate_space(&self, tech: &Tech, a: &Footprint, j: usize) -> i64 {
        let b = &self.footprints[j];
        // Whether the decks measure a capacitor's bottom plate on the layer
        // as drawn, of every net, as they don't grow it.
        let drawn_plate = || {
            tech.pdk()
                .layout
                .capacitors
                .iter()
                .any(|c| c.bottom == b.layer && c.plate_reach_nm == 0)
        };
        if a.layer == b.layer && (a.net != b.net || drawn_plate()) {
            self.plates.get(&j).copied().unwrap_or(0)
        } else {
            0
        }
    }
}

/// What the proof lacks of the MIM capacitors' bottom plates as the decks
/// grow them (`spacing::deck_plates`, of the shapes drawn before the
/// routing, `before`): each of the routing's shapes, `routed`, on a plate's
/// layer, where the solve put it, the capacitor's space from each part of the
/// plate, whatever its net, the plate's own and one that the proof takes
/// as one conductor with it (`one`) too, as gf180mcuD's MIMTM.1 holds every
/// Metal4 1.2 um from its virtual bottom plate; but a shape of the plate's
/// net that continues a part out of the plate's reach, as the routing's
/// metal runs on from a leg's foot past where the decks' plate ends
/// (`spacing::continues`), a segment's and never a via's pad, where it
/// touches a shape of the plate's piece
/// drawn before it, within the part in the part's reach, only out of the
/// plate's other reaches. So no routed
/// shape of the layer stands within the reach but one that the plate's
/// space holds, and no routed cut on it, on the cut's GDS layer, within
/// the reach where MIMTM.2 asks 0.4 um of Metal4 around it
/// (decisions/routing.md, "The proof holds a MIM capacitor's bottom plate
/// as its decks grow it ..."). Each room of an end pad (`rooms`) on a
/// plate's layer is held so too, never as continuing a part, so that the
/// pad that G13 draws in it keeps the plate's space where an order against
/// a bound doesn't hold the room. Each lack says the plate's space and
/// reach, the second shape the plate's part, by the object that holds it.
fn deck_plates_lacked<S: Solver + Clone>(
    tech: &Tech,
    pairs: &mut Pairs<S>,
    routed: &Placed,
    rooms: &Placed,
    before: &Before,
    one: One,
) -> Result<Vec<Lacked>, Failed> {
    let mut lacks = Vec::new();
    // The vias, whose pads never continue a part: a cut within the reach
    // stands where MIMTM.2 asks 0.4 um of Metal4 around it.
    let vias: BTreeSet<&str> = routed
        .footprints
        .iter()
        .filter(|f| tech.is_cut(&f.layer))
        .map(|f| f.owner.as_str())
        .collect();
    for plate in spacing::deck_plates(tech, &before.views) {
        let plate = GrownPlate::of(plate, before);
        let shapes = routed.shapes().map(|a| (a, false));
        for (a, room) in shapes
            .chain(rooms.shapes().map(|a| (a, true)))
            .filter(|(a, _)| a.footprint.layer == plate.plate.layer)
        {
            let r = a.rect(pairs.at)?;
            let a = a.footprint;
            // The reach of the part that the shape continues, if it does:
            // never a room's.
            let continued = if !room && !vias.contains(a.owner.as_str()) {
                plate.continued(a, &r, before.shapes, one)
            } else {
                None
            };
            for (b, s, gap) in plate.asked(continued) {
                if separated(pairs.constraints, a, b, gap.into(), Some((&r, s)))? {
                    continue;
                }
                let (space, statement) = (plate.plate.space, plate.statement.clone());
                lacks.extend(unseparated(a, b, space, By::BottomPlate, statement, false));
            }
        }
    }
    Ok(lacks)
}

/// A MIM capacitor's bottom plate as the decks grow it, its parts and its
/// reaches as footprints of the objects that hold them.
struct GrownPlate<'a> {
    plate: DeckPlate<'a>,
    /// Each of the plate's parts, in their order.
    parts: Vec<Footprint>,
    /// Each of the plate's reaches, in their order, by the first part's
    /// holder.
    reaches: Vec<Footprint>,
    /// What a lack says of the plate.
    statement: String,
}

impl<'a> GrownPlate<'a> {
    fn of(plate: DeckPlate<'a>, before: &Before) -> GrownPlate<'a> {
        let footprint = |i: usize, rect: Rect| {
            let shape = &before.shapes[i];
            let base = &before.footprints[i];
            Footprint {
                joins: base.joins.clone(),
                ..placing::fixed(&base.owner, &Shape::new(&shape.layer, rect, &shape.net))
            }
        };
        let parts = plate
            .parts
            .iter()
            .map(|&(i, part, _)| footprint(i, part))
            .collect();
        let reaches = plate
            .parts
            .first()
            .into_iter()
            .flat_map(|&(i, _, _)| plate.reaches.iter().map(move |&reach| (i, reach)))
            .map(|(i, reach)| footprint(i, reach))
            .collect();
        let statement = format!(
            "as the decks grow it {} um from its top plate, whatever the net",
            placing::um(plate.reach.into())
        );
        GrownPlate {
            plate,
            parts,
            reaches,
            statement,
        }
    }

    /// The reach of the part that `a`, at `r`, continues, if it does, of a
    /// piece among `shapes`.
    fn continued(&self, a: &Footprint, r: &Rect, shapes: &[Shape], one: One) -> Option<Rect> {
        self.plate
            .parts
            .iter()
            .zip(&self.parts)
            .find(|((_, part, reach), p)| {
                spacing::continues(r, part, reach)
                    && one(a, p)
                    && self.plate.piece.iter().any(|&j| shapes[j].rect.touches(r))
            })
            .map(|((_, _, reach), _)| *reach)
    }

    /// What a shape is held from, each with its rectangle and the gap: out of
    /// the plate's every other reach where it continues the part of one,
    /// `continued`, or the space from every part.
    fn asked(&self, continued: Option<Rect>) -> Vec<(&Footprint, &Rect, i64)> {
        match continued {
            Some(own) => self
                .reaches
                .iter()
                .zip(&self.plate.reaches)
                .filter(|(_, reach)| **reach != own)
                .map(|(b, reach)| (b, reach, 0))
                .collect(),
            None => self
                .parts
                .iter()
                .zip(&self.plate.parts)
                .map(|(b, (_, part, _))| (b, part, self.plate.space))
                .collect(),
        }
    }
}

/// Each of `base_shapes`, a shape drawn before the routing, as a footprint
/// of the object that holds it (`graph_order::Holders`), with its `joints`
/// (`base_footprints`), fixed where it stands.
pub fn base_footprints(
    base_shapes: &[Shape],
    joints: &[BTreeSet<String>],
    objects: &Ordered<String, Object>,
    places: &Places,
) -> Vec<Footprint> {
    let holders = Holders::of(objects, places);
    base_shapes
        .iter()
        .zip(joints)
        .map(|(shape, j)| {
            let mut f = placing::fixed(holders.holder(shape), shape);
            f.joins = j.clone();
            f
        })
        .collect()
}

#[cfg(test)]
#[path = "lacks_tests.rs"]
mod tests;
