// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Everything that the separation proof of a drawing lacks (`lacks`), pair
//! by pair in `facing`'s order, and what the MIM capacitors' bottom plates
//! lack as the decks grow them (`deck_plates_lacked`).

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap};

use constraints::Constraints;
use exact::Ordered;
use failures::{By, Lacking, Unseparated};
use geometry::Rect;
use graph_order::{Holders, Places, UNHELD};
use lowered_rows::Object;
use metric::Solver;
use placing::Footprint;
use request::Request;
use results::Clusters;
use shapes::Shape;
use spacings::Asked;
use tech::Tech;

use super::declared::declared;
use super::facing::facing;
use super::merged_metal::{Metal, corners, unfilled};
use super::separated;
use super::separation::{
    At, Failed, Lacked, LayerSpaceCache, One, Separation, check_separation_cached, lacked,
    rect_once,
};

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
    let mut lacks: Vec<Lacked> = Vec::new();
    // How many pairs lack one: a fill's lack is one for each of its objects.
    let mut pairs = 0;
    let metal = Metal::new(footprints, base_shapes, at);
    let clustered_idx = clustered.index();
    let mut layer_spaces = LayerSpaceCache::new(tech);
    let placed_routed: Vec<OnceCell<Rect>> = vec![OnceCell::new(); footprints.len()];
    let wide_routed: Vec<OnceCell<Option<i64>>> = vec![OnceCell::new(); footprints.len()];
    let placed_rooms: Vec<OnceCell<Rect>> = vec![OnceCell::new(); rooms.len()];
    let wide_rooms: Vec<OnceCell<Option<i64>>> = vec![OnceCell::new(); rooms.len()];
    let routed_layers: Vec<usize> = footprints
        .iter()
        .map(|f| layer_spaces.id(&f.layer))
        .collect();
    let room_layers: Vec<usize> = rooms.iter().map(|f| layer_spaces.id(&f.layer)).collect();
    for (i, j) in facing(tech, footprints, None)? {
        let (a, b) = (&footprints[i], &footprints[j]);
        let found = if one(a, b) {
            unfilled(tech, a, b, at, &metal)?
        } else {
            let given = Separation {
                spaced: Some(spaced),
                clustered: Some(clustered),
                ..Separation::default()
            };
            check_separation_cached(
                tech,
                constraints,
                a,
                b,
                routed_layers[i],
                routed_layers[j],
                &placed_routed[i],
                &placed_routed[j],
                &wide_routed[i],
                &wide_routed[j],
                &mut layer_spaces,
                Some(&clustered_idx),
                at,
                &given,
            )?
        };
        pairs += usize::from(!found.is_empty());
        lacks.extend(found);
    }
    let views: Vec<spacing::Shape> = base_shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let bottom: HashMap<usize, i64> = spacing::capacitor_spaces(tech, &views)
        .into_iter()
        .collect();
    // Each top plate's projection onto a layer that it keeps shapes from
    // straddling, as a shape of the plate's net on that layer.
    let projected: Vec<Shape> = spacing::plate_obstacles(tech, &views)
        .into_iter()
        .map(|o| Shape::new(o.layer, o.rect, &base_shapes[o.of].net))
        .collect();
    // Whether the decks measure a capacitor's bottom plate on `layer` as
    // drawn, of every net, as they don't grow it.
    let drawn_plate = |layer: &str| {
        tech.pdk()
            .layout
            .capacitors
            .iter()
            .any(|c| c.bottom == layer && c.plate_reach_nm == 0)
    };
    let mut base: Vec<Footprint> = Vec::new();
    let mut plates: HashMap<usize, i64> = HashMap::new();
    let holders = Holders::of(objects, places);
    for (i, shape) in base_shapes.iter().chain(&projected).enumerate() {
        let mut footprint = placing::fixed(holders.holder(shape), shape);
        if i < base_shapes.len() {
            footprint.joins = joints[i].clone();
            if let Some(&space) = bottom.get(&i) {
                plates.insert(i, space);
            }
        }
        base.push(footprint);
    }
    let base_layers: Vec<usize> = base.iter().map(|f| layer_spaces.id(&f.layer)).collect();
    let placed_base: Vec<OnceCell<Rect>> = vec![OnceCell::new(); base.len()];
    let wide_base: Vec<OnceCell<Option<i64>>> = vec![OnceCell::new(); base.len()];
    for (i, j) in facing(tech, footprints, Some(&base))? {
        let (a, b) = (&footprints[i], &base[j]);
        let edge = j >= base_shapes.len();
        if edge && a.layer != b.layer {
            continue;
        }
        // A shape drawn before the routing of the footprint's own net is
        // held apart from it as another routed shape of its net is, the
        // layer's space, unless the proof takes the two as one conductor,
        // where a fill closes a notch that they leave, or the proof lacks
        // it.
        if !edge && a.net == b.net && one(a, b) {
            let found = unfilled(tech, a, b, at, &metal)?;
            pairs += usize::from(!found.is_empty());
            lacks.extend(found);
            continue;
        }
        // A MIM capacitor's bottom plate keeps its space from other nets,
        // and, where the decks measure the plate as drawn, from its own net
        // too, but for what the proof takes as one conductor with it, above:
        // sky130A's capm.2b_a holds every met3 polygon that doesn't touch the
        // plate 1.2 um from it, whatever its net. Where the decks grow the
        // plate (`CapacitorLayout.plate_reach_nm`, gf180mcuD's MIMTM.1),
        // `deck_plates_lacked` holds the grown plate from every shape.
        let plate = if a.layer == b.layer && (a.net != b.net || drawn_plate(&b.layer)) {
            plates.get(&j).copied().unwrap_or(0)
        } else {
            0
        };
        // A routed via's cut keeps the arrays' gap from the cuts drawn
        // before the routing that the rule holds it apart from.
        let given = Separation {
            spaced: Some(spaced),
            plate,
            edge,
            clustered: Some(clustered),
            drawn_before: true,
        };
        let found = check_separation_cached(
            tech,
            constraints,
            a,
            b,
            routed_layers[i],
            base_layers[j],
            &placed_routed[i],
            &placed_base[j],
            &wide_routed[i],
            &wide_base[j],
            &mut layer_spaces,
            Some(&clustered_idx),
            at,
            &given,
        )?;
        pairs += usize::from(!found.is_empty());
        lacks.extend(found);
    }
    let found = deck_plates_lacked(
        tech,
        constraints,
        footprints,
        rooms,
        &placed_routed,
        &placed_rooms,
        base_shapes,
        &base[..base_shapes.len()],
        &views,
        at,
        one,
    )?;
    pairs += found.len();
    lacks.extend(found);
    let found = {
        let mut apart = |a: &Footprint, b: &Footprint, gap: i64, r: &Rect, s: &Rect| {
            Ok(separated(constraints, a, b, gap.into(), Some((r, s)))?)
        };
        declared(
            tech,
            footprints,
            &base[..base_shapes.len()],
            owned,
            objects,
            object_joints,
            at,
            one,
            &mut apart,
        )?
    };
    pairs += found.len();
    lacks.extend(found);
    let given = Separation {
        spaced: Some(spaced),
        ..Separation::default()
    };
    let mut others: Vec<Footprint> = footprints.to_vec();
    others.extend(rooms.iter().cloned());
    for (i, j) in facing(tech, rooms, Some(&others))? {
        let (a, b) = (&rooms[i], &others[j]);
        // Each pair of rooms once, the earlier first.
        if a.net == b.net
            || !spaced.room_kept(&a.net, &b.net)
            || (j >= footprints.len() && j - footprints.len() <= i)
        {
            continue;
        }
        let (b_layer, b_placed, b_wide) = if j < footprints.len() {
            (routed_layers[j], &placed_routed[j], &wide_routed[j])
        } else {
            let k = j - footprints.len();
            (room_layers[k], &placed_rooms[k], &wide_rooms[k])
        };
        let found = check_separation_cached(
            tech,
            constraints,
            a,
            b,
            room_layers[i],
            b_layer,
            &placed_rooms[i],
            b_placed,
            &wide_rooms[i],
            b_wide,
            &mut layer_spaces,
            None,
            at,
            &given,
        )?;
        pairs += usize::from(!found.is_empty());
        lacks.extend(found);
    }
    for (i, j) in facing(tech, rooms, Some(&base[..base_shapes.len()]))? {
        let (a, b) = (&rooms[i], &base[j]);
        // Of a shape drawn before the routing, one that a placed object
        // holds, which an order can keep the room from: one that none holds
        // is no order's (`graph_order::UNHELD`), and the room only as far
        // from it as the solve happens to stand them.
        if a.net == b.net || b.owner == UNHELD || !spaced.room_kept(&a.net, &b.net) {
            continue;
        }
        let given = Separation {
            drawn_before: true,
            ..given
        };
        let found = check_separation_cached(
            tech,
            constraints,
            a,
            b,
            room_layers[i],
            base_layers[j],
            &placed_rooms[i],
            &placed_base[j],
            &wide_rooms[i],
            &wide_base[j],
            &mut layer_spaces,
            None,
            at,
            &given,
        )?;
        pairs += usize::from(!found.is_empty());
        lacks.extend(found);
    }
    let found = corners(tech, footprints, &base[..base_shapes.len()], at)?;
    let named: BTreeSet<(&str, &str)> = found
        .iter()
        .map(|(lack, _)| (lack.first.as_str(), lack.second.as_str()))
        .collect();
    pairs += named.len();
    lacks.extend(found);
    Ok((lacks, pairs))
}

/// What the proof lacks of the MIM capacitors' bottom plates as the decks
/// grow them (`spacing::deck_plates`, of the shapes drawn before the
/// routing, `base_shapes`, as `views`, with their footprints, `base`):
/// each of the routing's shapes, `footprints`, on a plate's layer, where
/// the solve put it (`at`), the capacitor's space from each part of the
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
#[allow(clippy::too_many_arguments)]
fn deck_plates_lacked<S: Solver + Clone>(
    tech: &Tech,
    constraints: &mut Constraints<S>,
    footprints: &[Footprint],
    rooms: &[Footprint],
    placed_routed: &[OnceCell<Rect>],
    placed_rooms: &[OnceCell<Rect>],
    base_shapes: &[Shape],
    base: &[Footprint],
    views: &[spacing::Shape],
    at: At,
    one: One,
) -> Result<Vec<Lacked>, Failed> {
    let mut lacks = Vec::new();
    // The vias, whose pads never continue a part: a cut within the reach
    // stands where MIMTM.2 asks 0.4 um of Metal4 around it.
    let vias: BTreeSet<&str> = footprints
        .iter()
        .filter(|f| tech.is_cut(&f.layer))
        .map(|f| f.owner.as_str())
        .collect();
    for plate in spacing::deck_plates(tech, views) {
        let statement = format!(
            "as the decks grow it {} um from its top plate, whatever the net",
            placing::um(plate.reach.into())
        );
        let footprint_of = |i: usize, rect: &Rect| {
            let shape = &base_shapes[i];
            Footprint {
                joins: base[i].joins.clone(),
                ..placing::fixed(&base[i].owner, &Shape::new(&shape.layer, *rect, &shape.net))
            }
        };
        let parts: Vec<Footprint> = plate
            .parts
            .iter()
            .map(|(i, part, _)| footprint_of(*i, part))
            .collect();
        let routed = footprints
            .iter()
            .enumerate()
            .map(|(idx, f)| (f, &placed_routed[idx], false));
        let roomed = rooms
            .iter()
            .enumerate()
            .map(|(idx, f)| (f, &placed_rooms[idx], true));
        for (a, cell, room) in routed
            .chain(roomed)
            .filter(|(f, _, _)| f.layer == plate.layer)
        {
            let r = rect_once(cell, a, at)?;
            // The reach of the part that the shape continues, if it does:
            // never a room's.
            let continued = if !room && !vias.contains(a.owner.as_str()) {
                plate
                    .parts
                    .iter()
                    .zip(&parts)
                    .find(|((_, part, reach), p)| {
                        spacing::continues(&r, part, reach)
                            && one(a, p)
                            && plate.piece.iter().any(|&j| base_shapes[j].rect.touches(&r))
                    })
                    .map(|((_, _, reach), _)| *reach)
            } else {
                None
            };
            // Out of the plate's every other reach, or the space from every
            // part.
            match continued {
                Some(own) => {
                    let owner = &parts[0];
                    for reach in plate.reaches.iter().filter(|k| **k != own) {
                        let b = Footprint {
                            joins: owner.joins.clone(),
                            ..placing::fixed(
                                &owner.owner,
                                &Shape::new(&owner.layer, *reach, &owner.net),
                            )
                        };
                        if separated(constraints, a, &b, 0, Some((&r, reach)))? {
                            continue;
                        }
                        let unseparated = Unseparated {
                            first: a.owner.clone(),
                            first_layer: a.layer.clone(),
                            first_net: a.net.clone(),
                            second: b.owner.clone(),
                            second_layer: b.layer.clone(),
                            second_net: b.net.clone(),
                            by: By::BottomPlate,
                            gap: plate.space,
                            statement: statement.clone(),
                            one_net: false,
                        };
                        lacks.extend(lacked(a, &b, Lacking::Unseparated(unseparated)));
                    }
                }
                None => {
                    let gap = i128::from(plate.space);
                    for (b, (_, part, _)) in parts.iter().zip(&plate.parts) {
                        if separated(constraints, a, b, gap, Some((&r, part)))? {
                            continue;
                        }
                        let unseparated = Unseparated {
                            first: a.owner.clone(),
                            first_layer: a.layer.clone(),
                            first_net: a.net.clone(),
                            second: b.owner.clone(),
                            second_layer: b.layer.clone(),
                            second_net: b.net.clone(),
                            by: By::BottomPlate,
                            gap: plate.space,
                            statement: statement.clone(),
                            one_net: false,
                        };
                        lacks.extend(lacked(a, b, Lacking::Unseparated(unseparated)));
                    }
                }
            }
        }
    }
    Ok(lacks)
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
