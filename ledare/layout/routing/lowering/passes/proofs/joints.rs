// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pieces of merged metal drawn before the routing (`pin_pieces`), and
//! the joints by which the proof takes a routed footprint as one conductor
//! with a shape of them (`native_joints`) or with an object
//! (`object_joints`).

use std::collections::{BTreeSet, HashMap};

use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::Graph;
use lowered_rows::Object;
use placing::Footprint;
use shapes::Shape;
use tech::Tech;

use super::{Error, name};

/// The joints of each of `base_shapes`, the shapes drawn before the
/// routing, by which the proof takes a routed footprint that shares one as
/// one conductor with it, as it takes two routed footprints that share one
/// (`native_joints`). They are, of a shape of a net on a conductor,
/// connections that the graph states on the shape's layer, but for the
/// last, an access's landing: the pins of the routing (`terminals`) whose
/// terminals, on its layer and of its net, lie on its native piece (the
/// shapes drawn before the routing of its net on its layer that touch it,
/// joined in turn); one hop, the joints of each of `footprints` on its
/// layer that stands at one of those pins, the pin among its joints or an
/// access's landing from it; and the landing of every access from a pin of
/// its net on its layer, but for an access of `narrowed`, a site's
/// alternative's own (`Read.site_accesses`), whose landing a piece that
/// holds a pin of the routing and not the access's own doesn't take, so
/// that a site's escape from one strap isn't joined, by the net alone, to
/// the strap across the channel, from which the decide pass keeps it
/// apart as it does any metal that the proof doesn't join (decisions/
/// routing.md, "A site's access joins its landing to no other pin's native
/// metal ..."). A plain graph's are none. `footprints` are the routing's
/// own, before any fill. A shape on a cut layer, or of no net, has none.
/// Each a set, whose order reaches nothing. Refuses an access from a pin
/// of the routing whose landing names no node, in the words of the
/// accesses' bounds, which come after (the crate `graph_rows`'
/// `access_lane`).
pub fn native_joints(
    tech: &Tech,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    footprints: &[Footprint],
    base_shapes: &[Shape],
    narrowed: &BTreeSet<String>,
) -> Result<Vec<BTreeSet<String>>, Error> {
    native_joints_impl(
        tech,
        graph,
        terminals,
        None,
        footprints,
        base_shapes,
        Some(narrowed),
    )
}

/// Like [`native_joints`], using exact checked-pin regions from `checked_pins`
/// rather than terminal bounding boxes so isolated same-net islands inside a
/// nonrectangular pin's empty cavity are never treated as touching the pin.
pub fn native_joints_with_regions(
    tech: &Tech,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    checked_pins: &Ordered<String, lowered_rows::CheckedPin>,
    footprints: &[Footprint],
    base_shapes: &[Shape],
    narrowed: &BTreeSet<String>,
) -> Result<Vec<BTreeSet<String>>, Error> {
    native_joints_impl(
        tech,
        graph,
        terminals,
        Some(checked_pins),
        footprints,
        base_shapes,
        Some(narrowed),
    )
}

/// The physical piece joints of each shape drawn before the routing
/// (`native_piece_joints`): the pins on its native piece and one-hop routed
/// footprints at those pins (or at an access's landing from them), without
/// net-wide access-landing stamps from disconnected bars of the same net.
/// Used by `realization::native_joins` so a `$native_join` fill inherits its
/// own bar's physical joints (such as a diode strap from the bar's pin) without
/// picking up landing IDs belonging to unrelated disconnected bars.
pub fn native_piece_joints(
    tech: &Tech,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    footprints: &[Footprint],
    base_shapes: &[Shape],
) -> Result<Vec<BTreeSet<String>>, Error> {
    native_joints_impl(tech, graph, terminals, None, footprints, base_shapes, None)
}

/// Like [`native_piece_joints`], using exact checked-pin regions from
/// `checked_pins` instead of terminal bounding boxes.
pub fn native_piece_joints_with_regions(
    tech: &Tech,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    checked_pins: &Ordered<String, lowered_rows::CheckedPin>,
    footprints: &[Footprint],
    base_shapes: &[Shape],
) -> Result<Vec<BTreeSet<String>>, Error> {
    native_joints_impl(
        tech,
        graph,
        terminals,
        Some(checked_pins),
        footprints,
        base_shapes,
        None,
    )
}

fn native_joints_impl(
    tech: &Tech,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    checked_pins: Option<&Ordered<String, lowered_rows::CheckedPin>>,
    footprints: &[Footprint],
    base_shapes: &[Shape],
    narrowed: Option<&BTreeSet<String>>,
) -> Result<Vec<BTreeSet<String>>, Error> {
    let alias: HashMap<&str, &str> = graph
        .nodes
        .iter()
        .map(|n| match &n.kind {
            Some(Kind::Via(via)) if via.at.is_some() => {
                (via.name.as_str(), via.at.as_deref().expect("its pin"))
            }
            _ => (name(n), name(n)),
        })
        .collect();
    // Every pin of the routing is a node, as the reading's checks hold
    // them to the graph's; one that isn't is a bug.
    let alias_of = |n: &str| -> String { (*alias.get(n).expect("a node's alias")).to_string() };
    // Each access's landing, by its joint, with the pins of the accesses
    // that land there; and the landings by the pins' layer and net.
    let mut landing_pins: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut landings: HashMap<(&str, &str), BTreeSet<String>> = HashMap::new();
    // Each narrowed access's landing and pin, by the pin's layer and net.
    let mut own_landings: HashMap<(&str, &str), Vec<(String, String)>> = HashMap::new();
    for access in &graph.accesses {
        let Some(terminal) = terminals.get(access.pin.as_str()) else {
            continue;
        };
        if !alias.contains_key(access.landing.as_str()) {
            return Err(Error::Layout(format!(
                "{}: access needs a native pin, via and vertical side",
                access.name
            )));
        }
        landing_pins
            .entry(alias_of(&access.landing))
            .or_default()
            .insert(access.pin.clone());
        if let Some(narrowed) = narrowed {
            let key = (terminal.layer.as_str(), terminal.net.as_str());
            if narrowed.contains(&access.name) {
                own_landings
                    .entry(key)
                    .or_default()
                    .push((alias_of(&access.landing), alias_of(&access.pin)));
            } else {
                landings
                    .entry(key)
                    .or_default()
                    .insert(alias_of(&access.landing));
            }
        }
    }
    let root = pieces(base_shapes);
    // The shapes of each net on a conductor, by layer and net.
    let conductor = |s: &Shape| !s.net.is_empty() && tech.is_conductor(&s.layer);
    let mut by: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (i, s) in base_shapes.iter().enumerate() {
        if conductor(s) {
            by.entry((s.layer.as_str(), s.net.as_str()))
                .or_default()
                .push(i);
        }
    }
    // The pins on each piece, by its root, and the pieces of each pin.
    let mut joints: HashMap<usize, BTreeSet<String>> = HashMap::new();
    let mut pin_pieces: HashMap<String, BTreeSet<usize>> = HashMap::new();
    for (pin, t) in terminals.iter() {
        for &i in by
            .get(&(t.layer.as_str(), t.net.as_str()))
            .into_iter()
            .flatten()
        {
            let touches_pin = match checked_pins.and_then(|checked| checked.get(pin.as_str())) {
                Some(checked) if !checked.region.is_rectangle() => checked
                    .region
                    .rects()
                    .iter()
                    .any(|r| base_shapes[i].rect.overlaps(r)),
                _ => base_shapes[i].rect.overlaps(&t.rect),
            };
            if touches_pin {
                joints.entry(root[i]).or_default().insert(alias_of(pin));
                pin_pieces.entry(alias_of(pin)).or_default().insert(root[i]);
            }
        }
    }
    // One hop: what stands at a pin of a piece on its layer, or at the
    // landing of an access from it, joins the piece.
    let layer_of = |pin: &str| -> &str {
        // Each of these pins has a terminal, as `pin_pieces` and
        // `landing_pins` hold only pins that have one.
        &terminals.get(pin).expect("a pin's terminal").layer
    };
    for f in footprints {
        let mut at_pins: BTreeSet<&str> = f
            .joins
            .iter()
            .filter(|j| pin_pieces.contains_key(j.as_str()) && layer_of(j) == f.layer)
            .map(String::as_str)
            .collect();
        for j in &f.joins {
            for pin in landing_pins.get(j.as_str()).into_iter().flatten() {
                if layer_of(pin) == f.layer {
                    at_pins.insert(pin);
                }
            }
        }
        for pin in at_pins {
            let pieces: Vec<usize> = pin_pieces
                .get(alias_of(pin).as_str())
                .into_iter()
                .flatten()
                .copied()
                .collect();
            for r in pieces {
                if base_shapes[r].net == f.net {
                    joints
                        .get_mut(&r)
                        .expect("a piece of a pin")
                        .extend(f.joins.iter().cloned());
                }
            }
        }
    }
    Ok(base_shapes
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if !conductor(s) {
                return BTreeSet::new();
            }
            let mut found = joints.get(&root[i]).cloned().unwrap_or_default();
            if narrowed.is_some() {
                let key = (s.layer.as_str(), s.net.as_str());
                if let Some(more) = landings.get(&key) {
                    found.extend(more.iter().cloned());
                }
                // A narrowed landing, on its pin's piece or a piece of no pin.
                if let Some(own) = own_landings.get(&key) {
                    let holds =
                        |pin: &str| pin_pieces.get(pin).is_some_and(|p| p.contains(&root[i]));
                    let pinned = pin_pieces.values().any(|p| p.contains(&root[i]));
                    for (landing, pin) in own {
                        if !pinned || holds(pin) {
                            found.insert(landing.clone());
                        }
                    }
                }
            }
            found
        })
        .collect())
}

/// Each of `shapes`' piece, by the index of its first shape: the shapes of
/// its net on its layer that touch it, joined in turn (as geometry.py's
/// `regions_by` and `Layout.finish`'s connectivity join them); a shape of
/// no net a piece of its own.
pub(super) fn pieces(shapes: &[Shape]) -> Vec<usize> {
    let mut by: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (i, s) in shapes.iter().enumerate() {
        if !s.net.is_empty() {
            by.entry((s.layer.as_str(), s.net.as_str()))
                .or_default()
                .push(i);
        }
    }
    let mut first: Vec<usize> = (0..shapes.len()).collect();
    for members in by.values() {
        let rects: Vec<Rect> = members.iter().map(|&i| shapes[i].rect).collect();
        for group in geometry::regions(&rects) {
            for &k in &group {
                first[members[k]] = members[group[0]];
            }
        }
    }
    first
}

/// The piece of merged metal that each pin's terminal is of (`pin_pieces`),
/// by the pin's name, and that a shape at each of `extra` is of, by its
/// place among them: the terminal's metal, `terminals`, with the shapes
/// drawn before the routing, `base_shapes`, of its net on its layer that
/// touch it in turn ([`pieces`]). One piece is one conductor, the one
/// notion of it that the separation proof reads of the metal drawn before
/// the routing: [`one_conductor`] takes two shapes as one where they meet
/// pins of one piece on its layer, as two columns on one cell's pin do, and
/// [`object_joints`] an object with each pin of its piece, as a via that
/// lands on a bottom plate's pin is with the plate's metal.
pub fn pin_pieces(
    terminals: &Ordered<String, Shape>,
    base_shapes: &[Shape],
    extra: &[Shape],
) -> (Ordered<String, usize>, Vec<usize>) {
    pin_pieces_with_regions(terminals, None, base_shapes, extra)
}

/// Like [`pin_pieces`], using each nonrectangular checked pin's exact
/// rectangles from `checked_pins` rather than its bounding box so isolated
/// same-net islands inside a cavity are never merged with the pin.
pub fn pin_pieces_with_regions(
    terminals: &Ordered<String, Shape>,
    checked_pins: Option<&Ordered<String, lowered_rows::CheckedPin>>,
    base_shapes: &[Shape],
    extra: &[Shape],
) -> (Ordered<String, usize>, Vec<usize>) {
    let mut shapes: Vec<Shape> = base_shapes.to_vec();
    shapes.extend(extra.iter().cloned());
    let mut pin_start: Vec<(String, usize)> = Vec::with_capacity(terminals.len());
    for (pin, t) in terminals.iter() {
        let start = shapes.len();
        match checked_pins.and_then(|checked| checked.get(pin.as_str())) {
            Some(checked) if !checked.region.is_rectangle() => {
                for r in checked.region.rects() {
                    shapes.push(Shape::new(&t.layer, r, &t.net));
                }
            }
            _ => shapes.push(t.clone()),
        }
        pin_start.push((pin.clone(), start));
    }
    let piece = pieces(&shapes);
    let mut of_pin = Ordered::new();
    for (pin, start) in pin_start {
        of_pin.insert(pin, piece[start]);
    }
    let of_extra = (0..extra.len())
        .map(|k| piece[base_shapes.len() + k])
        .collect();
    (of_pin, of_extra)
}

/// The joints of each object of a net that keeps a space of its own
/// (`Object::spaces`), by its name (`object_joints`): of the one piece of
/// merged metal that a shape at its rectangle on its own layer, its first,
/// is of ([`pin_pieces`]), each pin of that piece, by its point's alias,
/// and the landing of each access from such a pin. So an object joined to a pin
/// through metal drawn before, a bar of the pin's net that touches both,
/// has the pin's joints, and one of the pin's net on another piece none of
/// them, which [`native_joints`] would give it for an access's landing of
/// its net on its layer: the proof takes a route as one conductor with the
/// object only where it joins that piece.
pub fn object_joints(
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    base_shapes: &[Shape],
    objects: &Ordered<String, Object>,
) -> Ordered<String, BTreeSet<String>> {
    object_joints_with_regions(graph, terminals, None, base_shapes, objects)
}

/// Like [`object_joints`], using exact checked-pin regions from `checked_pins`
/// rather than terminal bounding boxes.
pub fn object_joints_with_regions(
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    checked_pins: Option<&Ordered<String, lowered_rows::CheckedPin>>,
    base_shapes: &[Shape],
    objects: &Ordered<String, Object>,
) -> Ordered<String, BTreeSet<String>> {
    let netted: Vec<(&String, Shape)> = objects
        .iter()
        .filter(|(_, o)| {
            !o.net.is_empty() && !o.layers.is_empty() && o.spaces.iter().any(|(_, &nm)| nm > 0)
        })
        .map(|(name, o)| (name, Shape::new(&o.layers[0], o.rect, &o.net)))
        .collect();
    let mut found = Ordered::new();
    if netted.is_empty() {
        return found;
    }
    let alias: HashMap<&str, &str> = graph
        .nodes
        .iter()
        .map(|n| match &n.kind {
            Some(Kind::Via(via)) if via.at.is_some() => {
                (via.name.as_str(), via.at.as_deref().expect("its pin"))
            }
            _ => (name(n), name(n)),
        })
        .collect();
    let alias_of = |n: &str| -> String { (*alias.get(n).unwrap_or(&n)).to_string() };
    let shapes: Vec<Shape> = netted.iter().map(|(_, s)| s.clone()).collect();
    let (of_pin, of_object) =
        pin_pieces_with_regions(terminals, checked_pins, base_shapes, &shapes);
    for (k, (object, _)) in netted.iter().enumerate() {
        let mut joints = BTreeSet::new();
        let mut pins: BTreeSet<&str> = BTreeSet::new();
        for (pin, piece) in of_pin.iter() {
            if *piece == of_object[k] {
                joints.insert(alias_of(pin));
                pins.insert(pin.as_str());
            }
        }
        for access in &graph.accesses {
            if pins.contains(access.pin.as_str()) {
                joints.insert(alias_of(&access.landing));
            }
        }
        found.insert((*object).clone(), joints);
    }
    found
}

#[cfg(test)]
#[path = "joints_tests.rs"]
mod tests;
