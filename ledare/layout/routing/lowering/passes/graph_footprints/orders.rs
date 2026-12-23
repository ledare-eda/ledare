// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The graph's orders, its correspondences and its reaching ends' pulls
//! (`orders`), and what the orders keep apart: the footprints of each node,
//! segment and object (`extents`) and the rooms of their end pads
//! (`room_extents`).

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use constraints::Constraints;
use exact::Ordered;
use graph_rows::{OrderSpaces, OverhangEnd, landing_layer};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::SpatialOrder;
use metric::Solver;
use placing::{Expr, Footprint, PieceWidths};
use reading::{Read, RowsHeld};
use results::{Clusters, CutChoice};
use tech::LeastRows;

use super::copper_groups::copper_token;
use super::pad_sets::Pads;
use super::{Error, of};

/// The footprints of each node, segment and object, which the orders keep
/// apart (`OrderSpaces`): a node's pads, then its wires' caps, the pads first,
/// as a meeting reads them (`graph_rows::order_differences`), a segment's own
/// and its ends', and
/// an object's box, which moves with its row and frame; and each segment's
/// own, which an order of its items' own shapes keeps apart
/// (`SpatialOrder.own`).
type Extents = (
    Ordered<String, Vec<Footprint>>,
    Ordered<String, Vec<Footprint>>,
);

pub(super) fn extents(
    read: &Read,
    held_rows: &RowsHeld,
    pad_sets: &Pads,
    footprints: &[Footprint],
    local_segments: &Ordered<String, Footprint>,
) -> Extents {
    let mut extents: Ordered<String, Vec<Footprint>> = Ordered::new();
    for n in &read.names {
        extents.insert(n.clone(), Vec::new());
    }
    let routed = footprints
        .iter()
        .filter(|f| !local_segments.contains_key(f.owner.as_str()))
        .chain(local_segments.iter().map(|(_, f)| f));
    for f in routed {
        // A routed footprint belongs to a checked node or segment, each
        // initialized in `extents` from `read.names` above.
        let owner = f.object();
        extents
            .get_mut(owner)
            .unwrap_or_else(|| panic!("footprint owner {owner} is absent from the checked graph"))
            .push(f.clone());
    }
    for n in &read.graph.nodes {
        let name = proofs::name(n);
        let joins = BTreeSet::from([of(&read.alias, name).clone()]);
        let mut found: Vec<Footprint> = pad_sets
            .fixed_caps(name)
            .map(|s| placing::at(name, name, s, joins.clone()))
            .collect();
        for v in pad_sets.fixed_orient_at.get(name).into_iter().flatten() {
            let layers = read.layers.get(name).expect("a node's metals");
            for f in of(&pad_sets.fixed_orient_fps, v) {
                if name == v {
                    found.push(f.clone());
                } else if layers.contains(&f.layer) {
                    found.push(Footprint {
                        owner: name.to_string(),
                        ..f.clone()
                    });
                }
            }
        }
        for v in pad_sets.choice_at.get(name).into_iter().flatten() {
            let layers = read.layers.get(name).expect("a node's metals");
            for f in of(&pad_sets.choice_fps, v) {
                if name == v {
                    found.push(f.clone());
                } else if layers.contains(&f.layer) {
                    found.push(Footprint {
                        owner: name.to_string(),
                        ..f.clone()
                    });
                }
            }
        }
        extents
            .get_mut(name)
            .expect("a node's extents")
            .extend(found);
    }
    let mut own: Ordered<String, Vec<Footprint>> = Ordered::new();
    for s in &read.graph.segments {
        own.insert(s.name.clone(), of(&extents, &s.name).clone());
    }
    for s in &read.graph.segments {
        let mut ends = of(&extents, &s.start).clone();
        ends.extend(of(&extents, &s.end).iter().cloned());
        extents
            .get_mut(s.name.as_str())
            .expect("a segment's extents")
            .extend(ends);
    }
    for (name, _) in read.objects.iter() {
        let footprint = object_footprint(read, held_rows, name);
        extents.insert(name.clone(), vec![footprint]);
    }
    (extents, own)
}

/// Footprint of placed object `name` moving with its frame and row: across the
/// rows, from the offset of the row that the object is of; across the frames,
/// from its frame's.
pub(super) fn object_footprint(read: &Read, held_rows: &RowsHeld, name: &str) -> Footprint {
    let o = read.objects.get(name).expect("an object's box");
    let rect = o.rect;
    let row = held_rows.object_rows.get(name).filter(|r| !r.is_empty());
    let at = row.map_or(0, |r| {
        held_rows.rows_at.get(r.as_str()).copied().unwrap_or(0)
    });
    let across = held_rows
        .object_frames
        .get(name)
        .map_or("$zero", String::as_str);
    let dx = i128::from(held_rows.rows_at.get(across).copied().unwrap_or(0));
    let at = i128::from(at);
    let up = row.map_or("$zero", String::as_str);
    Footprint {
        owner: name.to_string(),
        layer: String::new(),
        net: String::new(),
        x0: Expr::new(across, i128::from(rect.x0) - dx),
        y0: Expr::new(up, i128::from(rect.y0) - at),
        x1: Expr::new(across, i128::from(rect.x1) - dx),
        y1: Expr::new(up, i128::from(rect.y1) - at),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// The rooms of the end pads of each node and segment, which the orders
/// keep apart from other nets' shapes as they keep the items' footprints
/// (`room_extents`; `graph_rows::OrderSpaces`): a via's at the via, and
/// those on the metals that its pin or junction reaches there too, as its
/// pads are; and a segment's ends', as its extents hold its ends' pads.
/// None of an object's.
pub(super) fn room_extents(read: &Read, pad_sets: &Pads) -> Ordered<String, Vec<Footprint>> {
    let mut rooms: Ordered<String, Vec<Footprint>> = Ordered::new();
    if pad_sets.end_rooms.is_empty() {
        return rooms;
    }
    for n in &read.graph.nodes {
        let Some(Kind::Via(via)) = &n.kind else {
            continue;
        };
        let Some(found) = pad_sets.end_rooms.get(via.name.as_str()) else {
            continue;
        };
        rooms
            .setdefault(via.name.clone(), Vec::new)
            .extend(found.iter().cloned());
        if let Some(at) = &via.at {
            let layers = read.layers.get(at.as_str()).expect("a node's metals");
            let held: Vec<Footprint> = found
                .iter()
                .filter(|f| layers.contains(&f.layer))
                .map(|f| Footprint {
                    owner: at.clone(),
                    ..f.clone()
                })
                .collect();
            if !held.is_empty() {
                rooms.setdefault(at.clone(), Vec::new).extend(held);
            }
        }
    }
    for s in &read.graph.segments {
        let mut ends: Vec<Footprint> = Vec::new();
        for node in [&s.start, &s.end] {
            ends.extend(rooms.get(node.as_str()).into_iter().flatten().cloned());
        }
        if !ends.is_empty() {
            rooms.insert(s.name.clone(), ends);
        }
    }
    rooms
}

/// The routing's pieces of metal as the graph joins them, on the layers
/// whose decks hold a wide piece wide whole.
/// A segment joins the nodes at its ends on its layer; a via at a pin or
/// a junction (`Via.at`) is that point's metal on each of its layers, as
/// a stub that ends at the junction ends at the via; a track landing
/// (`Via.on`) joins its track's ends on its track's layer (`landing_layer`);
/// and a copper group joins its members and covers on its layer.
fn piece_widths(
    read: &Read,
    extents: &Ordered<String, Vec<Footprint>>,
) -> Result<PieceWidths, Error> {
    let aliased: Vec<(&str, &str, &str)> = read
        .alias
        .iter()
        .filter(|(node, point)| node != point)
        .flat_map(|(node, point)| {
            read.layers
                .get(node.as_str())
                .into_iter()
                .flatten()
                .map(move |layer| (node.as_str(), point.as_str(), layer.as_str()))
        })
        .collect();
    let landing_joins: Vec<(&str, &str, &str, &str)> = read
        .landings
        .iter()
        .filter_map(|(name, landing)| {
            let layer = landing_layer(landing)?;
            let track = of(&read.tracks, name);
            Some((
                name.as_str(),
                track.ends.0.as_str(),
                track.ends.1.as_str(),
                layer,
            ))
        })
        .collect();
    let copper_cover_owners: Vec<(String, &str, &str)> = read
        .graph
        .copper_groups
        .iter()
        .flat_map(|group| {
            let token = copper_token(&group.name);
            let first = group.members[0].as_str();
            let layer = group.layer.as_str();
            (0..group.covers.len()).map(move |k| (format!("{token}:{k}"), first, layer))
        })
        .collect();
    let copper_member_joins = read.graph.copper_groups.iter().flat_map(|group| {
        let first = group.members[0].as_str();
        let layer = group.layer.as_str();
        group
            .members
            .iter()
            .skip(1)
            .map(move |member| (first, member.as_str(), member.as_str(), layer))
    });
    let widths = PieceWidths::new(
        read.tech,
        read.graph
            .segments
            .iter()
            .map(|s| {
                (
                    s.name.as_str(),
                    s.start.as_str(),
                    s.end.as_str(),
                    s.layer.as_str(),
                )
            })
            .chain(
                aliased
                    .iter()
                    .map(|&(node, point, layer)| (node, node, point, layer)),
            )
            .chain(landing_joins.iter().copied())
            .chain(copper_member_joins)
            .chain(
                copper_cover_owners
                    .iter()
                    .map(|(cover, first, layer)| (cover.as_str(), *first, *first, *layer)),
            ),
        extents.iter().flat_map(|(_, fs)| fs.iter()),
    )?;
    Ok(widths)
}

/// The graph's orders (`graph_orders`), its correspondences, with the
/// wires' far ends past the runs' free ends (`overhangs`), and its
/// reaching ends' pulls, which break the solve's ties after the cell's
/// edges; the space that a layerless object keeps, what the orders keep
/// apart by, and the orders that the layout states of those that a picture
/// leaves open (`held_orders`).
#[allow(clippy::too_many_arguments)]
pub(super) fn orders<'a, S: Solver + Clone>(
    read: &'a Read,
    held_rows: &RowsHeld,
    constraints: &mut Constraints<S>,
    extents: Ordered<String, Vec<Footprint>>,
    own: Ordered<String, Vec<Footprint>>,
    rooms: Ordered<String, Vec<Footprint>>,
    overhangs: &[OverhangEnd],
    clustered: Option<&Clusters>,
    choices: &[CutChoice],
    completing: bool,
) -> Result<(OrderSpaces<'a>, Vec<SpatialOrder>), Error> {
    let tech = read.tech;
    // The space that a layerless object keeps from everything, as the
    // layout draws two nets' shapes apart (`Tech::drawn_space`).
    let mut default_space: Option<i64> = None;
    for s in &read.graph.segments {
        let space = tech.drawn_space(&s.layer, None, LeastRows::default())?;
        default_space = Some(default_space.map_or(space, |most| most.max(space)));
    }
    let default_space = default_space.unwrap_or(tech.grid());
    // The arrays' rule, held by the rooms that the pass takes.
    let clusters = clustered.cloned().unwrap_or_default().held(choices);
    let widths = piece_widths(read, &extents)?;
    let order_spaces = OrderSpaces {
        tech,
        extents,
        own,
        rooms,
        widened_by: &read.widened_by,
        objects: &read.objects,
        default_space,
        spaced: &read.spaced,
        clustered: clusters,
        gaps: RefCell::new(HashMap::new()),
        wide: RefCell::new(HashMap::new()),
        widths,
    };
    let stated_held = open_orders::held_orders(read.request, &read.graph, completing);
    graph_rows::graph_orders(constraints, &read.graph, &order_spaces, &stated_held)?;
    graph_rows::correspondences(
        constraints,
        &read.graph,
        &read.nodes,
        &read.terminals,
        &read.checked_pins,
        &held_rows.pin_rows,
        &held_rows.pin_frames,
        &held_rows.rows_at,
        overhangs,
    )?;
    let pulls = graph_rows::reach(constraints, &read.graph, &read.reaching);
    // The solve's own variables break its ties before the graph's
    // coordinates: the cell's edges, by side, then the pulls' distances as
    // reach adds them.
    let mut ties: Vec<String> = ["bottom", "left", "right", "top"]
        .iter()
        .map(|side| format!("${side}"))
        .collect();
    ties.extend(pulls);
    ties.append(&mut constraints.ties);
    constraints.ties = ties;
    let accesses = &read.graph.accesses;
    let unique: BTreeSet<&str> = accesses.iter().map(|a| a.name.as_str()).collect();
    if unique.len() != accesses.len()
        || accesses
            .iter()
            .any(|a| a.name.is_empty() || a.name.starts_with('$'))
    {
        return Err(Error::Layout("native accesses need unique names".into()));
    }
    Ok((order_spaces, stated_held))
}
