// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What holds a pad off its own plate at a capacitor unit's foot, on the
//! graph's messages (proposals/done/frame_fill.md, "Joining it"), so that one
//! rule holds a procedural script's graph and a stick diagram's expansion
//! alike: the procedural layouts' host holds a script to it after its run
//! (procedural/feet.rs), and Stick's expansion its own graph, whose stubs,
//! vias and orders it writes of a wire's feet.
//!
//! A foot is the end of a unit's leg, which the rows place as the unit's
//! terminal b (`<row>.<capacitor>.b.<k>`, docs/layout.md, "Rows of
//! capacitor units"); the caller says which of the graph's pins' sources
//! are feet, of which row, on which metal and on which side its legs leave
//! ([`Foot`]). The lowering takes a pad and the plate that a stub joins it
//! to as one conductor, and its last proof keeps no space between a shape
//! and a netless bound that it overlaps, so an order against the row's
//! bound is what holds the pad the plate's space from the plate as its
//! decks take it (proposals/done/expressivity_gaps.md, "What holds a pad
//! off its own plate"). So each segment that leaves a foot, a stub, ends at
//! a via, or at a point that a via stands at whose stack takes the bottom
//! plates' metal, at an end of it or within it, that one order holds
//! beyond the row's bound, on its legs' side: an order that names the
//! bound and, next to it, the via or a segment that ends at the via or at
//! the point that it stands at, that orders their shapes with their pads
//! (no `own`), from the top down with the via below the bound where the
//! legs leave down, above it where they leave up, on every layer or on the
//! bottom plates' ([`check`]). The lowering holds apart only an order's
//! neighbours, each two by the space of the metal that both stand on
//! (routing/lowering/passes/graph_rows.rs), so a thing between the bound and
//! the via, a shield on other metal, or a chain of orders through a third
//! thing, holds nothing on the plates' metal.

use std::collections::HashMap;

use graph_rust_proto::ledare::routing::spatial_order::Direction;
use graph_rust_proto::ledare::routing::{Graph, Node, Via, node};

/// A foot of a row of capacitor units, as the caller finds it of a pin's
/// source: its row's name, whether the row's legs leave down, and the
/// bottom plates' metal, the foot's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Foot {
    pub row: String,
    pub down: bool,
    pub layer: String,
}

/// A stub that nothing holds off its own plate: the segment's name, which
/// its caller places, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unheld {
    pub stub: String,
    pub message: String,
}

/// The order that a script states to hold a via `via` beyond the bound of
/// the row `row`, whose legs leave down where `down`, as a refusal names it.
pub fn wanted(row: &str, via: &str, down: bool) -> String {
    if down {
        format!("above(bound({row:?}), {via})")
    } else {
        format!("above({via}, bound({row:?}))")
    }
}

/// The name of a node, and its kind's word as the host's errors name a
/// thing: "terminal", "junction", "via" or "boundary".
fn named(node: &Node) -> Option<(&str, &'static str)> {
    match node.kind.as_ref()? {
        node::Kind::Pin(p) => Some((p.name.as_str(), "terminal")),
        node::Kind::Junction(j) => Some((j.name.as_str(), "junction")),
        node::Kind::Via(v) => Some((v.name.as_str(), "via")),
        node::Kind::Boundary(b) => Some((b.name.as_str(), "boundary")),
    }
}

/// Whether the via `via`, of a stack of metals from its bottom to its top,
/// stands on `layer` among `metals`, the PDK's from the bottom up: at its
/// ends or between them, as the lowering takes each metal of a stack.
fn stands_on(metals: &[String], via: &Via, layer: &str) -> bool {
    let rank = |m: &str| metals.iter().position(|n| n == m);
    match (rank(&via.bottom), rank(layer), rank(&via.top)) {
        (Some(bottom), Some(at), Some(top)) => bottom <= at && at <= top,
        _ => via.bottom == layer || via.top == layer,
    }
}

/// Why `order`, of `items` from the top down where `downward` and else
/// left to right, on `layers`, of its items' own shapes where `own`, named
/// `name`, holds no via of `held` beyond `bound` on `layer`, the bottom
/// plates' metal, where the legs leave down where `down`; None where it
/// does, or where it names no `bound` or none of `held`. The lowering holds
/// apart only an order's neighbours, each two by the space of the metal
/// that both stand on (routing/lowering/passes/graph_rows.rs), so one of
/// `held` stands next to `bound`: a shield between them, on other metal,
/// holds nothing on `layer`.
#[allow(clippy::too_many_arguments)]
fn failing(
    name: &str,
    items: &[String],
    downward: bool,
    layers: &[String],
    own: bool,
    bound: &str,
    held: &[&str],
    layer: &str,
    down: bool,
) -> Option<String> {
    let b = items.iter().position(|i| i == bound)?;
    let places: Vec<usize> = (0..items.len())
        .filter(|&k| held.contains(&items[k].as_str()))
        .collect();
    let nearest = places.iter().copied().min_by_key(|&k| k.abs_diff(b))?;
    if own {
        return Some(format!(
            "the order `{name}` is of its things' own shapes (`own = True`), which leaves their \
             pads out, the via's pad among them"
        ));
    }
    if !downward {
        return Some(format!(
            "the order `{name}` orders them left to right, which holds nothing of where the via \
             stands below or above the bound"
        ));
    }
    let v = nearest;
    if v.abs_diff(b) > 1 {
        let between: Vec<String> = items[b.min(v) + 1..b.max(v)]
            .iter()
            .map(|i| format!("`{i}`"))
            .collect();
        return Some(format!(
            "the order `{name}` puts {} between the bound and `{}`, and an order holds apart only \
             the things next to each other in it, each two on the metal that both stand on, \
             which may leave out {layer}",
            between.join(", "),
            items[v]
        ));
    }
    if (v > b) != down {
        let (side, legs) = if down {
            ("above", "down")
        } else {
            ("below", "up")
        };
        return Some(format!(
            "the order `{name}` puts `{}` {side} the bound, where the row's legs leave it {legs}",
            items[v]
        ));
    }
    if !layers.is_empty() && !layers.iter().any(|l| l == layer) {
        return Some(format!(
            "the order `{name}` holds them on {} alone, not on {layer}, the bottom plates' metal, \
             where the via's pad stands",
            layers.join(", ")
        ));
    }
    None
}

/// Each stub of `graph` that leaves a foot, a pin whose source `foot` finds
/// one of, whose via no order holds beyond the row's bound, and each that
/// ends at no via, nor at a point that one stands at with a pad on the
/// plates' metal, in the graph's order of its segments, each with why; of
/// `metals`, the PDK's from the bottom up. The graph's nodes are read by
/// their names once, and the vias by the nodes that they stand at.
pub fn check(graph: &Graph, metals: &[String], foot: impl Fn(&str) -> Option<Foot>) -> Vec<Unheld> {
    let nodes: HashMap<&str, &Node> = (graph.nodes.iter())
        .filter_map(|n| named(n).map(|(name, _)| (name, n)))
        .collect();
    let node = |name: &str| -> Option<&Node> { nodes.get(name).copied() };
    let mut standing: HashMap<&str, Vec<&Via>> = HashMap::new();
    for n in &graph.nodes {
        if let Some(node::Kind::Via(v)) = n.kind.as_ref()
            && let Some(at) = v.at.as_deref()
        {
            standing.entry(at).or_default().push(v.as_ref());
        }
    }
    let mut failures = Vec::new();
    for segment in &graph.segments {
        let ends = [
            (segment.start.as_str(), segment.end.as_str()),
            (segment.end.as_str(), segment.start.as_str()),
        ];
        for (at, other) in ends {
            let Some(node::Kind::Pin(pin)) = node(at).and_then(|n| n.kind.as_ref()) else {
                continue;
            };
            let Some(found) = foot(&pin.source) else {
                continue;
            };
            let Some(other_node) = node(other) else {
                continue;
            };
            let Some((_, word)) = named(other_node) else {
                continue;
            };
            let (row, down) = (found.row.as_str(), found.down);
            // The via at the stub's end: the end itself, or each via that
            // stands at it with a pad on the plates' metal, at an end of
            // its stack or within it.
            let vias: Vec<&Via> = match other_node.kind.as_ref() {
                Some(node::Kind::Via(v)) => vec![v.as_ref()],
                _ => (standing.get(other).into_iter().flatten())
                    .filter(|v| stands_on(metals, v, &found.layer))
                    .copied()
                    .collect(),
            };
            if vias.is_empty() {
                failures.push(Unheld {
                    stub: segment.name.clone(),
                    message: format!(
                        "the segment `{}` leaves `{}`, the foot of a unit of `{row}`, to the {word} \
                         `{other}`, where no via stands with a pad on {}: a stub from a foot ends \
                         at a via, or at a point that one stands at, which an order holds beyond \
                         the row's bound, `{}`",
                        segment.name,
                        pin.name,
                        found.layer,
                        wanted(row, "via", down)
                    ),
                });
                continue;
            }
            for via in vias {
                if let Some(message) =
                    unheld(graph, &segment.name, &pin.name, other, word, via, &found)
                {
                    failures.push(Unheld {
                        stub: segment.name.clone(),
                        message,
                    });
                }
            }
        }
    }
    failures
}

/// Why no order of `graph`'s holds `via`, at the end `other`, a `word`, of
/// the stub `stub` from the foot `at`, beyond its row's bound on the bottom
/// plates' metal, as `found` says of the foot: an order of the via, or of a
/// segment that ends at it or at `other`; None where one does.
fn unheld(
    graph: &Graph,
    stub: &str,
    at: &str,
    other: &str,
    word: &str,
    via: &Via,
    found: &Foot,
) -> Option<String> {
    let (row, down, layer) = (found.row.as_str(), found.down, found.layer.as_str());
    // The via, and every segment but the stub that ends at it or at the
    // point that it stands at, whose footprint there holds the via's pad
    // in the lowering, so that an order holds the pad with the segment.
    let ends = [via.name.as_str(), other];
    let mut held: Vec<&str> = vec![via.name.as_str()];
    for s in &graph.segments {
        if s.name != stub && (ends.contains(&s.start.as_str()) || ends.contains(&s.end.as_str())) {
            held.push(s.name.as_str());
        }
    }
    let bound = format!("row.{row}");
    let mut reasons: Vec<String> = Vec::new();
    for order in &graph.orders {
        let downward = order.direction.as_known() == Some(Direction::TOP_TO_BOTTOM);
        match failing(
            &order.name,
            &order.items,
            downward,
            &order.layers,
            order.own,
            &bound,
            &held,
            layer,
            down,
        ) {
            None if order.items.contains(&bound)
                && order.items.iter().any(|i| held.contains(&i.as_str())) =>
            {
                return None;
            }
            None => {}
            Some(reason) => reasons.push(reason),
        }
    }
    let why = match reasons.first() {
        Some(reason) => format!("{reason}; "),
        None => format!(
            "no order names the row's bound, `{bound}`, and the via or a segment that it stands \
             on; "
        ),
    };
    let standing = if via.name == other {
        String::new()
    } else {
        format!(", at the {word} `{other}`")
    };
    Some(format!(
        "the stub `{stub}` leaves `{at}`, the foot of a unit of `{row}`, to the via `{}`{standing}, \
         which nothing holds off its own plate: {why}state `{}`, so that its pad stands the \
         plate's space beyond the bound, on the legs' side, on every layer or the bottom \
         plates', {layer}",
        via.name,
        wanted(row, &via.name, down),
    ))
}

#[cfg(test)]
#[path = "unit_feet_tests.rs"]
mod tests;
