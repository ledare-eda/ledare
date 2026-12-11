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
//!
//! A stub may instead end at a turn, a junction on the plates' metal, from
//! which a piece along the row on that metal, in one copper group with the
//! stub and a via, reaches the via (a reach, as the construction catalogue's
//! `facing_feet_on_track` writes one): the piece and the group's cover stand
//! at the via's height, within its pad, so the order that holds the via holds
//! the reach. A graph of sites is read whole: the base graph's stubs, and
//! each alternative's own stubs on the base graph with the alternative's
//! items, an order that names a slot that the alternative binds holding the
//! node bound to it, as the lowering's materialization substitutes it.

use std::collections::HashMap;

use graph_rust_proto::ledare::routing::cover_edge::Side as CoverSide;
use graph_rust_proto::ledare::routing::segment::Direction as Way;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use graph_rust_proto::ledare::routing::{
    Alternative, CopperGroup, CoverRect, Graph, Node, Segment, Site, SpatialOrder, Via, node,
};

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

/// What a check reads of the graph: the base graph's items, or those and
/// the items of one alternative of one of its sites (graph.proto's `Site`),
/// whose slots that the alternative binds name its nodes in the orders.
struct View<'g> {
    /// Each node by its name.
    nodes: HashMap<&'g str, &'g Node>,
    /// The vias that stand at each node, by its name.
    standing: HashMap<&'g str, Vec<&'g Via>>,
    segments: Vec<&'g Segment>,
    groups: Vec<&'g CopperGroup>,
    orders: &'g [SpatialOrder],
    /// Of each node that the alternative binds to slots, the slots, which
    /// an order names in its place.
    slots: HashMap<&'g str, Vec<&'g str>>,
    /// Where it is an alternative's, the site's and the alternative's
    /// names, which a refusal says.
    within: Option<(&'g str, &'g str)>,
}

impl<'g> View<'g> {
    fn new(graph: &'g Graph, alternative: Option<(&'g Site, &'g Alternative)>) -> View<'g> {
        let extra = alternative.map(|(_, a)| a);
        let all_nodes =
            || (graph.nodes.iter()).chain(extra.into_iter().flat_map(|a| a.nodes.iter()));
        let nodes = all_nodes()
            .filter_map(|n| named(n).map(|(name, _)| (name, n)))
            .collect();
        let mut standing: HashMap<&str, Vec<&Via>> = HashMap::new();
        for n in all_nodes() {
            if let Some(node::Kind::Via(v)) = n.kind.as_ref()
                && let Some(at) = v.at.as_deref()
            {
                standing.entry(at).or_default().push(v.as_ref());
            }
        }
        let mut slots: HashMap<&str, Vec<&str>> = HashMap::new();
        for b in extra.into_iter().flat_map(|a| &a.bindings) {
            slots
                .entry(b.node.as_str())
                .or_default()
                .push(b.slot.as_str());
        }
        View {
            nodes,
            standing,
            segments: (graph.segments.iter())
                .chain(extra.into_iter().flat_map(|a| a.segments.iter()))
                .collect(),
            groups: (graph.copper_groups.iter())
                .chain(extra.into_iter().flat_map(|a| a.copper_groups.iter()))
                .collect(),
            orders: &graph.orders,
            slots,
            within: alternative.map(|(s, a)| (s.name.as_str(), a.name.as_str())),
        }
    }

    fn node(&self, name: &str) -> Option<&'g Node> {
        self.nodes.get(name).copied()
    }

    /// A refusal's words, said of the alternative where it is one.
    fn said(&self, message: String) -> String {
        match self.within {
            Some((site, alternative)) => {
                format!("where site `{site}` takes its alternative `{alternative}`, {message}")
            }
            None => message,
        }
    }
}

/// Whether any alternative of `site` attaches a via (`Via.at`) or segment to
/// the base node `node`, so that a base foot stub ending at `node` must be
/// checked in each alternative of `site` rather than on the bare base graph.
fn site_completes(site: &Site, node: &str) -> bool {
    site.alternatives.iter().any(|a| {
        a.nodes
            .iter()
            .any(|n| matches!(&n.kind, Some(node::Kind::Via(v)) if v.at.as_deref() == Some(node)))
            || a.segments.iter().any(|s| s.start == node || s.end == node)
    })
}

/// Each stub of `graph` that leaves a foot, a pin whose source `foot` finds
/// one of, whose via no order holds beyond the row's bound, and each that
/// ends at no via, nor at a point that one stands at with a pad on the
/// plates' metal, nor at a turn that a piece on the plates' metal joins to
/// such a via in one copper group (a reach), in the graph's order of its
/// segments, each with why; of `metals`, the PDK's from the bottom up. Of a
/// graph of sites, base stubs not completed by any site are checked on the
/// base graph, and each site's alternatives check both their own stubs and
/// any base stub whose non-pin end that site attaches to, read on the base
/// graph with the alternative's items, an order that names a slot that the
/// alternative binds naming its node.
pub fn check(graph: &Graph, metals: &[String], foot: impl Fn(&str) -> Option<Foot>) -> Vec<Unheld> {
    let mut failures = Vec::new();
    let base = View::new(graph, None);
    let mut base_only: Vec<&Segment> = Vec::new();
    let mut completed_by: Vec<Vec<&Segment>> = vec![Vec::new(); graph.sites.len()];
    for segment in &base.segments {
        let mut sites_for_stub: Vec<usize> = Vec::new();
        for (at, other) in [
            (segment.start.as_str(), segment.end.as_str()),
            (segment.end.as_str(), segment.start.as_str()),
        ] {
            let Some(node::Kind::Pin(pin)) = base.node(at).and_then(|n| n.kind.as_ref()) else {
                continue;
            };
            if foot(&pin.source).is_none() {
                continue;
            }
            for (idx, site) in graph.sites.iter().enumerate() {
                if site_completes(site, other) && !sites_for_stub.contains(&idx) {
                    sites_for_stub.push(idx);
                }
            }
        }
        if sites_for_stub.is_empty() {
            base_only.push(segment);
        } else {
            for idx in sites_for_stub {
                completed_by[idx].push(segment);
            }
        }
    }
    checked(&base, &base_only, metals, &foot, &mut failures);
    for (idx, site) in graph.sites.iter().enumerate() {
        for alternative in &site.alternatives {
            let view = View::new(graph, Some((site, alternative)));
            let mut segs: Vec<&Segment> = completed_by[idx].clone();
            segs.extend(alternative.segments.iter());
            checked(&view, &segs, metals, &foot, &mut failures);
        }
    }
    failures
}

/// The stubs among `segments` that `view` holds no foot of, each pushed on
/// `failures` with why.
fn checked(
    view: &View<'_>,
    segments: &[&Segment],
    metals: &[String],
    foot: &impl Fn(&str) -> Option<Foot>,
    failures: &mut Vec<Unheld>,
) {
    for segment in segments {
        let ends = [
            (segment.start.as_str(), segment.end.as_str()),
            (segment.end.as_str(), segment.start.as_str()),
        ];
        for (at, other) in ends {
            let Some(node::Kind::Pin(pin)) = view.node(at).and_then(|n| n.kind.as_ref()) else {
                continue;
            };
            let Some(found) = foot(&pin.source) else {
                continue;
            };
            let Some(other_node) = view.node(other) else {
                continue;
            };
            let Some((_, word)) = named(other_node) else {
                continue;
            };
            let (row, down) = (found.row.as_str(), found.down);
            let mut refuse = |message: String| {
                failures.push(Unheld {
                    stub: segment.name.clone(),
                    message: view.said(message),
                });
            };
            // The via at the stub's end: the end itself, or each via that
            // stands at it with a pad on the plates' metal, at an end of
            // its stack or within it; or, at a turn, each via that a piece
            // reaches it from.
            let mut vias: Vec<(&Via, &str)> = match other_node.kind.as_ref() {
                Some(node::Kind::Via(v)) => vec![(v.as_ref(), other)],
                _ => (view.standing.get(other).into_iter().flatten())
                    .filter(|v| stands_on(metals, v, &found.layer))
                    .map(|v| (*v, other))
                    .collect(),
            };
            if vias.is_empty()
                && let Some(node::Kind::Junction(j)) = other_node.kind.as_ref()
                && j.layer == found.layer
            {
                match reached(view, segment, other, metals, &found.layer, down) {
                    Ok(reaches) => vias = reaches,
                    Err(why) => {
                        refuse(format!(
                            "the segment `{}` leaves `{}`, the foot of a unit of `{row}`, to the \
                             junction `{other}`, which {why}: a stub from a foot ends at a via, \
                             at a point that one stands at, or at a turn that a piece on its \
                             metal reaches one from in one copper group, which an order holds \
                             beyond the row's bound, `{}`",
                            segment.name,
                            pin.name,
                            wanted(row, "via", down)
                        ));
                        continue;
                    }
                }
            }
            if vias.is_empty() {
                refuse(format!(
                    "the segment `{}` leaves `{}`, the foot of a unit of `{row}`, to the {word} \
                     `{other}`, where no via stands with a pad on {}: a stub from a foot ends \
                     at a via, or at a point that one stands at, which an order holds beyond \
                     the row's bound, `{}`",
                    segment.name,
                    pin.name,
                    found.layer,
                    wanted(row, "via", down)
                ));
                continue;
            }
            for (via, end) in vias {
                let word = view.node(end).and_then(named).map_or(word, |(_, w)| w);
                let reach = (end != other).then_some(other);
                if let Some(message) = unheld(
                    view,
                    &segment.name,
                    &pin.name,
                    end,
                    word,
                    via,
                    reach,
                    &found,
                ) {
                    refuse(message);
                }
            }
        }
    }
}

/// Why `cover` in `group` does not guarantee clearance on the row-facing side
/// (`top` when `down`, `bottom` when `!down`) from the order holding `via`
/// (and `piece` at its height); `None` when the row-facing edge is taken from
/// `via` or `piece` on a vertical side (`TOP` or `BOTTOM`).
fn bad_cover(group: &str, cover: &CoverRect, via: &str, piece: &str, down: bool) -> Option<String> {
    let (side_name, edge) = if down {
        ("top", cover.top.as_option())
    } else {
        ("bottom", cover.bottom.as_option())
    };
    match edge {
        Some(e)
            if (e.member == via || e.member == piece)
                && matches!(e.side.as_known(), Some(CoverSide::TOP | CoverSide::BOTTOM)) =>
        {
            None
        }
        Some(e) => Some(format!(
            "the copper group `{group}` has a cover whose {side_name} edge comes from `{}` rather \
             than the via `{via}` or piece `{piece}`, so the cover can extend toward the row",
            e.member
        )),
        None => Some(format!(
            "the copper group `{group}` has a cover with no {side_name} edge from the via `{via}` \
             or piece `{piece}`"
        )),
    }
}

/// The vias that a reach at the turn `turn`, a junction on `layer`, the
/// plates' metal, that the stub `stub` ends at, joins it to: each via at
/// the other end of a piece on `layer`, along the row (right or left), that
/// ends at the turn, of a copper group of `layer` with the stub, the piece
/// and the via whose covers keep their row-facing edge on the via or piece,
/// so that the piece and its cover stand at the via's height, within its pad;
/// or why a piece that reaches a via there fails, where none qualifies (none
/// where no piece reaches a via at all).
fn reached<'g>(
    view: &View<'g>,
    stub: &Segment,
    turn: &str,
    metals: &[String],
    layer: &str,
    down: bool,
) -> Result<Vec<(&'g Via, &'g str)>, String> {
    let mut found = Vec::new();
    let mut why: Vec<String> = Vec::new();
    for piece in &view.segments {
        if piece.name == stub.name || (piece.start != turn && piece.end != turn) {
            continue;
        }
        let far = if piece.start == turn {
            piece.end.as_str()
        } else {
            piece.start.as_str()
        };
        let Some(node::Kind::Via(via)) = view.node(far).and_then(|n| n.kind.as_ref()) else {
            continue;
        };
        if piece.layer != layer || !stands_on(metals, via, layer) {
            continue;
        }
        let along = matches!(piece.direction.as_known(), Some(Way::RIGHT | Way::LEFT));
        if !along {
            why.push(format!(
                "the piece `{}` joins to the via `{far}` across the row, not along it, so the \
                 turn stands off the via's height",
                piece.name
            ));
            continue;
        }
        let matching_groups: Vec<&CopperGroup> = view
            .groups
            .iter()
            .copied()
            .filter(|g| {
                g.layer == layer
                    && [stub.name.as_str(), piece.name.as_str(), far]
                        .iter()
                        .all(|m| g.members.iter().any(|x| x == m))
            })
            .collect();
        if matching_groups.is_empty() {
            why.push(format!(
                "the piece `{}` joins to the via `{far}` in no copper group of {layer} with the \
                 stub and the via, which holds their metal one",
                piece.name
            ));
            continue;
        }
        let mut cover_ok = false;
        let mut cover_reason: Option<String> = None;
        for g in matching_groups {
            match g
                .covers
                .iter()
                .find_map(|c| bad_cover(&g.name, c, far, &piece.name, down))
            {
                None => {
                    cover_ok = true;
                    break;
                }
                Some(reason) => {
                    if cover_reason.is_none() {
                        cover_reason = Some(reason);
                    }
                }
            }
        }
        if !cover_ok {
            if let Some(reason) = cover_reason {
                why.push(reason);
            }
            continue;
        }
        found.push((via.as_ref(), via.name.as_str()));
    }
    match why.into_iter().next() {
        Some(reason) if found.is_empty() => Err(reason),
        _ => Ok(found),
    }
}

/// Why no order of `view`'s holds `via`, at the end `other`, a `word`, of
/// the stub `stub` from the foot `at`, or of the piece that reaches it from
/// the stub's turn `reach`, beyond its row's bound on the bottom plates'
/// metal, as `found` says of the foot: an order of the via, a slot that
/// the view's alternative binds it to, or a segment that ends at it or at
/// `other`; None where one does.
#[allow(clippy::too_many_arguments)]
fn unheld(
    view: &View<'_>,
    stub: &str,
    at: &str,
    other: &str,
    word: &str,
    via: &Via,
    reach: Option<&str>,
    found: &Foot,
) -> Option<String> {
    let (row, down, layer) = (found.row.as_str(), found.down, found.layer.as_str());
    // The via, its slots, and every segment but the stub that ends at it or
    // at the point that it stands at, whose footprint there holds the via's
    // pad in the lowering, so that an order holds the pad with the segment.
    let ends = [via.name.as_str(), other];
    let mut held: Vec<&str> = vec![via.name.as_str()];
    held.extend(view.slots.get(via.name.as_str()).into_iter().flatten());
    for s in &view.segments {
        if s.name != stub && (ends.contains(&s.start.as_str()) || ends.contains(&s.end.as_str())) {
            held.push(s.name.as_str());
        }
    }
    let bound = format!("row.{row}");
    let mut reasons: Vec<String> = Vec::new();
    for order in view.orders {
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
    let standing = match reach {
        Some(turn) => format!(", which a piece reaches from its turn `{turn}`"),
        None if via.name == other => String::new(),
        None => format!(", at the {word} `{other}`"),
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
