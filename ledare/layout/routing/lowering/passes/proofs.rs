// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's proofs: the graph's checks against its request
//! (`checked`), which the reading reads, each refusal in its own words and
//! the first that it meets; whether the relations prove two shapes apart
//! (`proven`, `separated`), which the accesses' bounds read; the joints of
//! each shape drawn before the routing (`native_joints`), which the
//! assembly finds once; and what the separation proof lacks (`lacks`),
//! what it takes as one conductor (`one_conductor`), the gaps that no fill
//! closes and the final check of the connections by one cut
//! (`check_single_cuts`), as decisions/routing.md, "The
//! separation proof holds whatever the solve prefers: ...", and "The
//! lowering fills the gap between two shapes of one net ...", hold them.
//! The graph is graph.proto's messages; its mappings keep their order of
//! insertion (`exact::Ordered`), by which a refusal names the first node or
//! object that it meets. How far a rail is across its length, which a
//! segment that continues it takes as its width, is exact past 64 bits
//! until the segment carries it, where one past them is refused, as no
//! message carries such a width.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::convert::Infallible;

use constraints::Constraints;
use exact::{Ordered, floor_div_wide};
use failures::{By, Corner, CornerKind, Lack, Lacking, Unfilled, Unseparated};
use geometry::{Rect, covered};
use graph_order::{Holders, Places, UNHELD};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::within::End as WithinEnd;
use graph_rust_proto::ledare::routing::{
    Boundary, CopperGroup, Graph, Junction, Node, Segment, Via,
};
use ledare_literals::quoted;
use lowered_rows::{EndSide, Object};
use metric::Solver;
use placing::{Expr, Footprint};
use request::Request;
use results::{Clusters, ClustersIndex, Drawn, Way};
use routing_ir::horizontal;
use shapes::Shape;
use spacings::Asked;
use straight_runs::landing_layer;
use tech::{Tech, WideStubs};

/// Why the graph doesn't hold together against its request: the
/// lowering's refusal, in its own words (a `LayoutError`), or the rules'
/// (a `TechError`, or an error of the rules' arithmetic, as a length past
/// 64 bits; the lowering's rules have a grid of more than 0, the crate
/// `passes`' `rules`).
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Rules(tech::Error),
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

/// A node's name (`Node.name`). Panics where its kind is unset, which the
/// request's decoding refuses.
pub fn name(node: &Node) -> &str {
    match &node.kind {
        Some(Kind::Pin(pin)) => &pin.name,
        Some(Kind::Junction(junction)) => &junction.name,
        Some(Kind::Via(via)) => &via.name,
        Some(Kind::Boundary(boundary)) => &boundary.name,
        None => panic!("a node of no kind"),
    }
}

pub use placing::um;

/// Whether `constraints` prove `low` at least `gap` past `high` (`proven`):
/// by the differences' longest path, else, with `metric`, by the last
/// solve's metric's minimum (`Constraints::proves`), which a point that
/// its minima stood at refutes without a solve. The metric's error where
/// its query raises one.
pub fn proven<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    low: &Expr,
    high: &Expr,
    gap: i128,
    metric: bool,
) -> Result<bool, metric::Error> {
    // Most proofs already follow from the cheaper difference-only closure.
    let need = high.offset - low.offset + gap;
    let distance = constraints.distance(&high.variable, &low.variable)?;
    if distance.is_some_and(|d| d >= need) {
        return Ok(true);
    }
    if !metric {
        return Ok(false);
    }
    constraints.proves(&high.variable, &low.variable, need)
}

/// Whether `constraints` prove `a` and `b` `space` apart, on one side of
/// the other (`separated`). A proof holds at every point that meets them,
/// so given their rectangles at one, `at`, as the solve chose it, only the
/// sides on which they are that far apart there are tried. Every cheap
/// proof is tried before any bound is solved for, each side in turn, left,
/// right, below and above, the first that holds ending the search.
pub fn separated<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &Footprint,
    b: &Footprint,
    space: i128,
    at: Option<(&Rect, &Rect)>,
) -> Result<bool, metric::Error> {
    let all = [
        (&b.x0, &a.x1),
        (&a.x0, &b.x1),
        (&b.y0, &a.y1),
        (&a.y0, &b.y1),
    ];
    let mut directions: [(&Expr, &Expr); 4] = all;
    let count = if let Some((r, s)) = at {
        let gap = |high: i64, low: i64| i128::from(high) - i128::from(low);
        let apart = [
            gap(s.x0, r.x1),
            gap(r.x0, s.x1),
            gap(s.y0, r.y1),
            gap(r.y0, s.y1),
        ];
        let mut n = 0;
        for k in 0..4 {
            if apart[k] >= space {
                directions[n] = all[k];
                n += 1;
            }
        }
        n
    } else {
        4
    };
    let kept = &directions[..count];
    for metric in [false, true] {
        for &(low, high) in kept {
            if proven(constraints, low, high, space, metric)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Per-segment contributing continuation sources, preserving every origin where
/// opposing continuation traces meet on a shared straight path.
pub type Continued = Ordered<String, Vec<String>>;

/// Returns the underlying contact source name of `node_name` when `nodes` holds
/// a `Pin` node of that name, or `None` otherwise.
pub fn pin_source<'a>(nodes: &'a Ordered<String, Node>, node_name: &str) -> Option<&'a str> {
    match nodes.get(node_name).and_then(|n| n.kind.as_ref()) {
        Some(Kind::Pin(pin)) => Some(pin.source.as_str()),
        _ => None,
    }
}

/// Resolves an exported terminal name to its underlying contact source identity
/// via `nodes`, returning `pin.source` when `nodes` holds a `Pin` node with a
/// non-empty source or `terminal_name` itself otherwise.
pub fn terminal_source<'a>(nodes: &'a Ordered<String, Node>, terminal_name: &'a str) -> &'a str {
    pin_source(nodes, terminal_name)
        .filter(|source| !source.is_empty())
        .unwrap_or(terminal_name)
}

/// Maps every `Pin` node name in `graph` to its underlying contact source name
/// in graph declaration order.
pub fn pin_sources(graph: &Graph) -> Ordered<String, String> {
    let mut sources = Ordered::new();
    for n in &graph.nodes {
        if let Some(Kind::Pin(pin)) = &n.kind {
            sources.insert(pin.name.clone(), pin.source.clone());
        }
    }
    sources
}

/// Returns whether any continuation source recorded in `continued` for
/// `segment` matches a resolved exported source identity in `exported_sources`.
pub fn continues_exported_source(
    continued: &Continued,
    segment: &str,
    exported_sources: &BTreeSet<&str>,
) -> bool {
    continued.get(segment).is_some_and(|sources| {
        sources
            .iter()
            .any(|source| exported_sources.contains(source.as_str()))
    })
}

/// One resolved continuation anchor at a requesting terminal (`Pin.continues`)
/// or legacy rail-continuing start (`Segment.continues`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContinuationAnchor {
    /// Pin node name in `Graph.nodes` that anchors this end.
    pub pin: String,
    /// Contact source name in `Rows` (e.g. `"cells.X1.vdd"` or `"tap.rail"`).
    pub source: String,
    /// Human-readable offer label for diagnostics.
    pub offer_label: String,
    /// Transformed strip rectangle in placed layout coordinates.
    pub strip: Rect,
    /// True when the strip runs vertically (`"up"`/`"down"`); false when horizontal.
    pub upright: bool,
    /// Layer of the strip and continued segments.
    pub layer: String,
    /// Outward direction leaving `pin` into the continued straight path.
    pub outward: &'static str,
    /// First segment leaving `pin` along `outward`.
    pub first_segment: String,
    /// Width across the strip in integer nm.
    pub width: i64,
    /// Full-width depth along the strip in integer nm.
    pub depth: i128,
    /// True when requested via `Pin.continues`; false for legacy `Segment.continues`.
    pub from_pin: bool,
    /// Ordered segment names along the traced straight path starting from `pin`.
    pub path_segments: Vec<String>,
    /// Opposing anchor pin met by this trace, with the number of segments between them.
    pub meets_pin: Option<(String, usize)>,
}

/// A graph as `checked` checks it against its request: the graph with
/// each segment that continues a rail or checked strip as wide as the strip;
/// the names of its nodes, its segments and the objects; each node by name;
/// the pins' terminals; the metals that each node reaches; each point's alias,
/// a via at a pin or a junction being at it; the landings on tracks; the
/// segments that continue strips/rails, each with all contributing sources;
/// the resolved continuation anchors; the boundaries and the reaching
/// junctions, by name; and each node's net. Its graph's copper groups are those
/// that `copper_groups_checked` holds together as the graph states them.
#[derive(Clone, Debug)]
pub struct Checked {
    pub graph: Graph,
    pub names: Vec<String>,
    pub nodes: Ordered<String, Node>,
    pub terminals: Ordered<String, Shape>,
    pub layers: HashMap<String, BTreeSet<String>>,
    pub alias: Ordered<String, String>,
    pub landings: Ordered<String, Via>,
    pub continued: Continued,
    pub continuation_anchors: Vec<ContinuationAnchor>,
    pub boundaries: Ordered<String, Boundary>,
    pub reaching: Ordered<String, Junction>,
    pub nets: Ordered<String, String>,
}

/// `graph` checked against `request`, `pins` and `objects`, with their
/// layers and spaces of their own (`checked`); refused where it doesn't
/// hold together, by the first of its checks that fails, in this order:
/// the objects' own spaces, the names, the nodes, what the vias reach, the
/// segments that continue a rail, the segments, the copper groups as the
/// graph states them, the cuts that the pins' contacts refuse, the
/// boundaries and the reaching junctions, the withins, the distances, the
/// nets, and the copper groups' nets.
pub fn checked(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: &Ordered<String, Object>,
    tech: &Tech,
) -> Result<Checked, Error> {
    check_objects(tech, objects)?;
    let names: Vec<String> = graph
        .nodes
        .iter()
        .map(|n| name(n).to_string())
        .chain(graph.segments.iter().map(|s| s.name.clone()))
        .chain(objects.iter().map(|(n, _)| n.clone()))
        .collect();
    let unique: HashSet<&str> = names.iter().map(String::as_str).collect();
    if unique.len() != names.len() || names.iter().any(|n| n.is_empty() || n.starts_with('$')) {
        return Err(Error::Layout(
            "graph objects need unique, nonempty names without a $ prefix".into(),
        ));
    }
    let mut nodes = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(name(n).to_string(), n.clone());
    }
    let (mut terminals, layers, mut links, alias) = nodes_checked(tech, graph, pins, &nodes)?;
    // The landings on tracks (Via.on), by name.
    let mut landings = Ordered::new();
    for n in &graph.nodes {
        if let Some(Kind::Via(via)) = &n.kind
            && via.on.as_option().is_some()
        {
            landings.insert(via.name.clone(), (**via).clone());
        }
    }
    check_reaches(tech, graph, &layers)?;
    let (graph, continued, continuation_anchors) =
        continuing(request, graph, &nodes, &mut terminals, &alias, tech)?;
    check_segments(tech, &graph, &nodes, &layers, &mut links)?;
    copper_groups_checked(tech, &graph, &nodes, &layers)?;
    no_cuts_checked(request, &graph, &nodes, &terminals, tech)?;
    let (boundaries, reaching) = ends_checked(&graph)?;
    withins_checked(&graph, &nodes, objects)?;
    distances_checked(&graph, &nodes)?;
    let nets = nets(&graph, &nodes, &links, &terminals, pins)?;
    copper_group_nets_checked(&graph, &nets)?;
    Ok(Checked {
        graph,
        names,
        nodes,
        terminals,
        layers,
        alias,
        landings,
        continued,
        continuation_anchors,
        boundaries,
        reaching,
        nets,
    })
}

/// Whether `layer` is one of the rules' metals.
fn is_metal(tech: &Tech, layer: &str) -> bool {
    tech.pdk().layout.metals.iter().any(|m| m == layer)
}

/// Refuse a space of its own of an object on a layer that the object
/// doesn't stand for, or not in nonnegative nm, positive only on a metal
/// or a cut, the routing's layers, as a row of cells' bound keeps a via's
/// cut the space that a cell's shape on another layer asks of it.
fn check_objects(tech: &Tech, objects: &Ordered<String, Object>) -> Result<(), Error> {
    for (name, o) in objects.iter() {
        for (layer, &nm) in o.spaces.iter().chain(o.net_spaces.iter()) {
            let routed = is_metal(tech, layer) || tech.is_cut(layer);
            if (!routed && (nm != 0 || !tech.has(layer)))
                || o.no_layers
                || (!o.layers.is_empty() && !o.layers.contains(layer))
                || nm < 0
            {
                return Err(Error::Layout(format!(
                    "{name}: a space of its own is on a layer that it stands for, in \
                     nonnegative nm (positive only on metals and cuts), not {nm} on {layer}"
                )));
            }
        }
    }
    Ok(())
}

/// The pins' terminals, the metals that each node reaches, each node's
/// links, and each point's alias.
type NodesChecked = (
    Ordered<String, Shape>,
    HashMap<String, BTreeSet<String>>,
    HashMap<String, BTreeSet<String>>,
    Ordered<String, String>,
);

/// The pins' terminals, the metals that each node reaches, each node's
/// links to the nodes that it stands at or on, and each point's alias, a
/// via at a pin or a junction being at it; refused for a pin of no
/// terminal, a via's layers out of order, a via at what is no pin or
/// junction, a landing at a node or on ends that are no vias, junctions or
/// boundaries, or one via alone that is another, and a landing on a layer
/// that is neither its via's bottom nor its top.
fn nodes_checked(
    tech: &Tech,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    nodes: &Ordered<String, Node>,
) -> Result<NodesChecked, Error> {
    let metals = &tech.pdk().layout.metals;
    let index = |layer: &str| metals.iter().position(|m| m == layer);
    let mut terminals = Ordered::new();
    let mut layers: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut links: HashMap<String, BTreeSet<String>> = nodes
        .iter()
        .map(|(n, _)| (n.clone(), BTreeSet::new()))
        .collect();
    // Coordinate co-location also identifies the intended physical joint.
    let mut alias: Ordered<String, String> = Ordered::new();
    for (n, _) in nodes.iter() {
        alias.insert(n.clone(), n.clone());
    }
    let link = |links: &mut HashMap<String, BTreeSet<String>>, a: &str, b: &str| {
        links.get_mut(a).expect("a node").insert(b.to_string());
        links.get_mut(b).expect("a node").insert(a.to_string());
    };
    for n in &graph.nodes {
        match n.kind.as_ref().expect("a node's kind") {
            Kind::Pin(pin) => {
                let Some(terminal) = pins.get(&pin.source) else {
                    return Err(Error::Layout(format!(
                        "{}: unknown terminal {}",
                        pin.name, pin.source
                    )));
                };
                terminals.insert(pin.name.clone(), terminal.clone());
                layers.insert(pin.name.clone(), [terminal.layer.clone()].into());
            }
            Kind::Junction(junction) => {
                layers.insert(junction.name.clone(), [junction.layer.clone()].into());
            }
            Kind::Boundary(boundary) => {
                layers.insert(boundary.name.clone(), [boundary.layer.clone()].into());
            }
            Kind::Via(via) => {
                let (Some(bottom), Some(top)) = (index(&via.bottom), index(&via.top)) else {
                    return Err(ordered_layers(via));
                };
                if bottom >= top {
                    return Err(ordered_layers(via));
                }
                layers.insert(
                    via.name.clone(),
                    metals[bottom..=top].iter().cloned().collect(),
                );
                if let Some(at) = &via.at {
                    let at_point = matches!(
                        nodes.get(at).and_then(|n| n.kind.as_ref()),
                        Some(Kind::Pin(_) | Kind::Junction(_))
                    );
                    if !at_point {
                        return Err(Error::Layout(format!(
                            "{}: at must name a pin or junction",
                            via.name
                        )));
                    }
                    link(&mut links, &via.name, at);
                    alias.insert(via.name.clone(), at.clone());
                }
                if let Some(on) = via.on.as_option() {
                    // A track's ends are the ends of its run on its layer, a
                    // via's, a junction's or a boundary's; a track of no
                    // run is one via's.
                    let kind = |end: &str| nodes.get(end).and_then(|n| n.kind.as_ref());
                    let on_ends = if on.first == on.second {
                        matches!(kind(&on.first), Some(Kind::Via(_)))
                    } else {
                        [&on.first, &on.second].into_iter().all(|end| {
                            matches!(
                                kind(end),
                                Some(Kind::Via(_) | Kind::Junction(_) | Kind::Boundary(_))
                            )
                        })
                    };
                    if via.at.is_some() || !on_ends {
                        return Err(Error::Layout(format!(
                            "{}: a landing stands on a track between two of its vias, at no \
                             pin or junction",
                            via.name
                        )));
                    }
                    if !on.layer.is_empty() && on.layer != via.bottom && on.layer != via.top {
                        return Err(Error::Layout(format!(
                            "{}: lands on a track of {}, which is neither its bottom, {}, nor \
                             its top, {}",
                            via.name, on.layer, via.bottom, via.top
                        )));
                    }
                    link(&mut links, &via.name, &on.first);
                }
            }
        }
    }
    Ok((terminals, layers, links, alias))
}

fn ordered_layers(via: &Via) -> Error {
    Error::Layout(format!(
        "{}: via needs ordered, distinct metal layers",
        via.name
    ))
}

/// Refuse a via that doesn't reach the layer of what it stands at, a
/// landing on a track of a layer that the track's ends don't reach, its
/// bottom's or the one that it names (`landing_layer`), and a node off the
/// metals.
fn check_reaches(
    tech: &Tech,
    graph: &Graph,
    layers: &HashMap<String, BTreeSet<String>>,
) -> Result<(), Error> {
    let metals: BTreeSet<&str> = tech
        .pdk()
        .layout
        .metals
        .iter()
        .map(String::as_str)
        .collect();
    for n in &graph.nodes {
        let named = name(n);
        if let Some(Kind::Via(via)) = &n.kind {
            if let Some(at) = &via.at
                && !layers[at].is_subset(&layers[named])
            {
                return Err(Error::Layout(format!(
                    "{named}: via does not reach the layer of {at}"
                )));
            }
            if let (Some(on), Some(layer)) = (via.on.as_option(), landing_layer(via)) {
                for end in [&on.first, &on.second] {
                    if !layers[end.as_str()].contains(layer) {
                        return Err(Error::Layout(format!(
                            "{named}: lands on a track of {layer}, which {end} doesn't reach"
                        )));
                    }
                }
            }
        }
        if !layers[named].iter().all(|l| metals.contains(l.as_str())) {
            return Err(Error::Layout(format!(
                "{named}: routing endpoints must be on metal"
            )));
        }
    }
    Ok(())
}

/// A segment's direction as a word, as the refusals write it. Panics on
/// one that graph.proto doesn't know, which the request's decoding
/// refuses.
pub fn direction(segment: &Segment) -> &'static str {
    match segment.direction.as_known() {
        Some(Direction::RIGHT) => "right",
        Some(Direction::LEFT) => "left",
        Some(Direction::UP) => "up",
        Some(Direction::DOWN) => "down",
        _ => panic!("a segment of no direction"),
    }
}

/// Refuse a segment under its layer's least width, or whose ends don't
/// reach its layer; and link each segment's ends. A segment of no
/// direction that graph.proto knows, the request's decoding refuses
/// first.
fn check_segments(
    tech: &Tech,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    layers: &HashMap<String, BTreeSet<String>>,
    links: &mut HashMap<String, BTreeSet<String>>,
) -> Result<(), Error> {
    for s in &graph.segments {
        if s.width != 0 && is_metal(tech, &s.layer) {
            let least = tech.width(&s.layer)?;
            if s.width < least {
                return Err(Error::Layout(format!(
                    "{}: {} um wide, under {}'s least width, {} um",
                    s.name,
                    um(i128::from(s.width)),
                    s.layer,
                    um(i128::from(least))
                )));
            }
        }
        for endpoint in [&s.start, &s.end] {
            let reached = nodes.contains_key(endpoint.as_str())
                && layers[endpoint.as_str()].contains(&s.layer);
            if !reached {
                return Err(Error::Layout(format!(
                    "{}: {endpoint} is not an endpoint on {}; declare a Via for a layer change",
                    s.name, s.layer
                )));
            }
        }
        links
            .get_mut(&s.start)
            .expect("a node")
            .insert(s.end.clone());
        links
            .get_mut(&s.end)
            .expect("a node")
            .insert(s.start.clone());
    }
    Ok(())
}

/// Refuse a via that draws a cut that a pin's contact refuses
/// (`Contact::no_cuts`, a cell's pin's, placed.proto's `Contact.no_cuts`)
/// where the via joins the pin's metal on the pin's layer: at the pin, or
/// on the routing's metal of that layer joined to it, through the segments
/// of that layer, the vias at their ends, at the pin and at junctions of
/// that layer, the landings on tracks of that layer, the accesses'
/// landings and the members of the copper groups of that layer, from node
/// to node, so that a via at the end of a wire that
/// runs on along the pin, within it, or of one that takes the pin's metal
/// on beside the cell, as a wire joined to a gf180mcuD MIM capacitor's
/// bottom plate on m4 is the plate to the decks (MIMTM.10), is refused as
/// a via at the pin is: in the words of the via, the cut, the pin and the
/// contact's why, at the route's source. A refused cut that is no cut of
/// the rules is refused first. Every node and segment is checked before
/// (`nodes_checked`, `check_segments`), so each end and each pin's
/// terminal is there.
fn no_cuts_checked(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    terminals: &Ordered<String, Shape>,
    tech: &Tech,
) -> Result<(), Error> {
    let refusing: HashMap<&str, &[(String, String)]> = request
        .placed
        .native_rows
        .iter()
        .flat_map(|native| native.rows.iter())
        .flat_map(|r| r.contacts.iter().chain(r.rail.iter()))
        .filter(|c| !c.no_cuts.is_empty())
        .map(|c| (c.name.as_str(), c.no_cuts.as_slice()))
        .collect();
    if refusing.is_empty() {
        return Ok(());
    }
    for (contact, cuts) in &refusing {
        if let Some((cut, _)) = cuts.iter().find(|(cut, _)| !tech.is_cut(cut)) {
            return Err(Error::Layout(format!(
                "contact {}: refuses {} at its pin, which is no cut of {}'s",
                quoted(contact),
                quoted(cut),
                tech.name()
            )));
        }
    }
    // The layer of a pin's terminal or a junction, what a via at it joins.
    let layer_of = |node: &str| -> Option<&str> {
        if let Some(t) = terminals.get(node) {
            return Some(t.layer.as_str());
        }
        match nodes.get(node).and_then(|n| n.kind.as_ref()) {
            Some(Kind::Junction(j)) => Some(j.layer.as_str()),
            _ => None,
        }
    };
    // What joins two nodes on a layer, both ways.
    let mut pairs: Vec<(&str, &str, &str)> = graph
        .segments
        .iter()
        .map(|s| (s.start.as_str(), s.end.as_str(), s.layer.as_str()))
        .collect();
    for n in &graph.nodes {
        let Some(Kind::Via(via)) = &n.kind else {
            continue;
        };
        if let Some(at) = &via.at
            && let Some(layer) = layer_of(at)
        {
            pairs.push((&via.name, at, layer));
        }
        if let (Some(on), Some(layer)) = (via.on.as_option(), landing_layer(via)) {
            pairs.push((&via.name, &on.first, layer));
            pairs.push((&via.name, &on.second, layer));
        }
    }
    // A copper group's members are one conductor on its layer, which its
    // covers may join where nothing else of the graph does.
    for group in &graph.copper_groups {
        let points = group_points(graph, group);
        for pair in points.windows(2) {
            pairs.push((pair[0], pair[1], &group.layer));
        }
    }
    for access in &graph.accesses {
        if let Some(t) = terminals.get(access.pin.as_str())
            && nodes.contains_key(access.landing.as_str())
        {
            pairs.push((&access.pin, &access.landing, &t.layer));
        }
    }
    let mut joins: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for (a, b, layer) in pairs {
        joins.entry(a).or_default().push((b, layer));
        joins.entry(b).or_default().push((a, layer));
    }
    for (name, n) in nodes.iter() {
        let Some(Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        let (Some(cuts), Some(terminal)) = (refusing.get(pin.source.as_str()), terminals.get(name))
        else {
            continue;
        };
        let layer = terminal.layer.as_str();
        let mut seen: BTreeSet<&str> = [name.as_str()].into();
        let mut next: Vec<&str> = vec![name.as_str()];
        while let Some(at) = next.pop() {
            if let Some(Kind::Via(via)) = nodes.get(at).and_then(|n| n.kind.as_ref()) {
                let drawn = tech.stack(&via.bottom, &via.top)?;
                for index in drawn {
                    let cut = &tech.pdk().layout.cuts[index].name;
                    if let Some((_, why)) = cuts.iter().find(|(c, _)| c == cut) {
                        return Err(Error::Layout(format!(
                            "{}: draws {cut}, joined on {layer} to {name}, a pin of {}, on whose \
                             metal no via draws {cut}: {why}",
                            via.name, pin.source
                        )));
                    }
                }
            }
            for &(other, on) in joins.get(at).map_or(&[][..], Vec::as_slice) {
                if on == layer && seen.insert(other) {
                    next.push(other);
                }
            }
        }
    }
    Ok(())
}

/// Refuse a drawn cut that a contact refuses (`Contact::no_cuts`) where it
/// stands on metal of the contact's layer that the drawing joins to the
/// contact's metal, as drawn (`no_cuts_drawn`): the drawn shapes, `drawn`,
/// with the metal drawn before the routing, `base_shapes`, where the rows
/// stand, the rows' shapes and the cells' among them, every pin's metal,
/// `terminals`, by node, and every contact's metal of the rows, each piece
/// of one net on one layer, the shapes that touch joined in turn
/// ([`pieces`]); and a cut of the drawing that overlaps a shape of a
/// refusing contact's piece, under the pad by which it stands on it. A
/// contact's metal is its pin's terminal where the graph has a pin of it,
/// else its shape where the rows stand. What [`no_cuts_checked`] refuses by
/// the graph's joins, this refuses by the drawing's, where the routing's
/// metal of a net meets the contact's with no join of the graph's: through
/// metal drawn before it, another pin's or a contact's that the graph
/// leaves out, a fill's, or two wires' that touch, as the decks merge it, a
/// cut on a gf180mcuD MIM capacitor's bottom plate metal being on the plate
/// by whatever metal joins it (MIMTM.10). In the words of the cut's owner,
/// the cut, the contact and its why.
pub fn no_cuts_drawn(
    request: &Request,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    drawn: &[(String, Shape)],
    base_shapes: &[Shape],
) -> Result<(), Error> {
    let Some(native) = request.placed.native_rows.as_ref() else {
        return Ok(());
    };
    let contacts: Vec<&lowered_rows::Contact> = native
        .rows
        .iter()
        .flat_map(|r| r.contacts.iter().chain(r.rail.iter()))
        .collect();
    if contacts.iter().all(|c| c.no_cuts.is_empty()) {
        return Ok(());
    }
    // Each pin node's terminal by its source.
    let mut pinned: HashMap<&str, &Shape> = HashMap::new();
    let mut pins: Vec<&Shape> = Vec::new();
    for n in &graph.nodes {
        if let Some(Kind::Pin(pin)) = &n.kind
            && let Some(terminal) = terminals.get(pin.name.as_str())
        {
            pinned.entry(pin.source.as_str()).or_insert(terminal);
            pins.push(terminal);
        }
    }
    let mut shapes: Vec<Shape> = drawn.iter().map(|(_, s)| s.clone()).collect();
    shapes.extend(base_shapes.iter().cloned());
    shapes.extend(pins.iter().map(|t| (*t).clone()));
    // Each contact's metal, its pin's terminal where the graph has one.
    let start = shapes.len();
    for c in &contacts {
        let metal = pinned.get(c.name.as_str()).copied().unwrap_or(&c.shape);
        shapes.push(metal.clone());
    }
    let piece = pieces(&shapes);
    for (k, c) in contacts.iter().enumerate() {
        if c.no_cuts.is_empty() {
            continue;
        }
        let layer = &shapes[start + k].layer;
        let own = piece[start + k];
        let metal: Vec<&Rect> = shapes
            .iter()
            .zip(&piece)
            .filter(|(s, p)| **p == own && &s.layer == layer)
            .map(|(s, _)| &s.rect)
            .collect();
        for (cut, why) in &c.no_cuts {
            let on = drawn
                .iter()
                .find(|(_, s)| s.layer == *cut && metal.iter().any(|m| m.overlaps(&s.rect)));
            if let Some((owner, _)) = on {
                return Err(Error::Layout(format!(
                    "{owner}: draws {cut} on {layer} joined as drawn to the metal of {}, on \
                     which no via draws {cut}: {why}",
                    c.name
                )));
            }
        }
    }
    Ok(())
}

/// The way a segment runs into a boundary on `side`. Panics on a side
/// that graph.proto doesn't know, which the request's decoding refuses.
fn outward(side: Side) -> &'static str {
    match side {
        Side::TOP => "up",
        Side::BOTTOM => "down",
        Side::LEFT => "left",
        Side::RIGHT => "right",
        _ => panic!("a boundary of no side"),
    }
}

/// A boundary's side as a word, as the refusal of a boundary writes it.
fn side_word(side: Side) -> &'static str {
    match side {
        Side::TOP => "top",
        Side::BOTTOM => "bottom",
        Side::LEFT => "left",
        Side::RIGHT => "right",
        _ => panic!("a boundary of no side"),
    }
}

/// The direction in which `segment` runs to its end `node`.
fn towards(segment: &Segment, node: &str) -> &'static str {
    let along = direction(segment);
    if node == segment.end {
        return along;
    }
    match along {
        "up" => "down",
        "down" => "up",
        "left" => "right",
        _ => "left",
    }
}

/// The boundaries and the reaching junctions, by name.
type Ends = (Ordered<String, Boundary>, Ordered<String, Junction>);

/// `graph`'s boundaries and its reaching junctions, the ends of segments
/// at nothing, by name; refused for a boundary that doesn't end one
/// segment running out to its edge, and a reaching junction that ends more
/// than one segment or has no counterpart. A boundary of no side that
/// graph.proto knows, the request's decoding refuses first.
fn ends_checked(graph: &Graph) -> Result<Ends, Error> {
    let mut boundaries = Ordered::new();
    let mut reaching = Ordered::new();
    for n in &graph.nodes {
        match &n.kind {
            Some(Kind::Boundary(b)) => boundaries.insert(b.name.clone(), (**b).clone()),
            Some(Kind::Junction(j)) if j.reaching => reaching.insert(j.name.clone(), (**j).clone()),
            _ => {}
        }
    }
    let incident = |name: &str| -> Vec<&Segment> {
        graph
            .segments
            .iter()
            .filter(|s| s.start == name || s.end == name)
            .collect()
    };
    for (_, b) in boundaries.iter() {
        let side = b.side.as_known().expect("a boundary's side");
        let ending = incident(&b.name);
        if ending.len() != 1 || towards(ending[0], &b.name) != outward(side) {
            return Err(Error::Layout(format!(
                "{}: a boundary ends one segment, which runs {} to it, at the cell's {} edge",
                b.name,
                outward(side),
                side_word(side)
            )));
        }
    }
    // The ends of segments at nothing, which only their counterparts hold.
    for (_, r) in reaching.iter() {
        if incident(&r.name).len() != 1 {
            return Err(Error::Layout(format!(
                "{}: a reaching junction ends one segment",
                r.name
            )));
        }
        let held = graph
            .correspondences
            .iter()
            .flat_map(|c| &c.pairs)
            .any(|p| p.first == r.name || p.second == r.name);
        if !held {
            return Err(Error::Layout(format!(
                "{}: a reaching junction needs a counterpart in a correspondence, which holds it",
                r.name
            )));
        }
    }
    Ok((boundaries, reaching))
}

/// The points at which `group`'s members stand on its layer, in its order
/// (`group_points`): a segment's start, which the segment joins to its
/// end, and a via itself; none of a name that names neither, which
/// `copper_groups_checked` refuses.
fn group_points<'g>(graph: &'g Graph, group: &'g CopperGroup) -> Vec<&'g str> {
    group
        .members
        .iter()
        .filter_map(|m| {
            if let Some(s) = graph.segments.iter().find(|s| s.name == *m) {
                return Some(s.start.as_str());
            }
            graph
                .nodes
                .iter()
                .any(|n| matches!(&n.kind, Some(Kind::Via(v)) if v.name == *m))
                .then_some(m.as_str())
        })
        .collect()
}

/// A node's kind as a refusal names it.
fn kind_word(kind: &Kind) -> &'static str {
    match kind {
        Kind::Pin(_) => "a pin",
        Kind::Junction(_) => "a junction",
        Kind::Via(_) => "a via",
        Kind::Boundary(_) => "a boundary",
    }
}

/// Refuse a copper group of `graph`'s (graph.proto's `CopperGroup`), the
/// first in its order, as it states itself, before the lowering joins its
/// members' shapes by a name of its own, which the separation proof would
/// take as one conductor whatever their nets and layers
/// (`one_conductor`): one of an empty name, one with a `$`, or one that
/// another group has; one whose layer is no metal, or that names no net;
/// one of no members; a member named twice, one that is no segment or via
/// of the graph, a segment of another layer, or a via that doesn't reach
/// the layer; a waived run that names none of its member segments, or one
/// twice; and a cover whose owner is no node that reaches the layer, or one
/// of whose edges is unset, names no member, or takes a member's edge
/// across the other axis. Its members' nets and the owners' are checked
/// once the nets are known (`copper_group_nets_checked`), and the shapes'
/// union in the solve (graph_footprints.rs, `copper_groups`).
fn copper_groups_checked(
    tech: &Tech,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    layers: &HashMap<String, BTreeSet<String>>,
) -> Result<(), Error> {
    use graph_rust_proto::ledare::routing::cover_edge::Side as EdgeSide;
    let segments: HashMap<&str, &Segment> = graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s))
        .collect();
    let mut named: HashSet<&str> = HashSet::new();
    for group in &graph.copper_groups {
        let name = group.name.as_str();
        if name.is_empty() || name.starts_with('$') || !named.insert(name) {
            return Err(Error::Layout(format!(
                "copper group {}: copper groups need unique, nonempty names without a $ prefix",
                quoted(name)
            )));
        }
        let layer = group.layer.as_str();
        let refused = |why: String| Err(Error::Layout(format!("copper group {name}: {why}")));
        if !is_metal(tech, layer) {
            return refused(format!("its layer, {}, is no metal", quoted(layer)));
        }
        if group.net.is_empty() {
            return refused("names no net".into());
        }
        if group.members.is_empty() {
            return refused("has no members".into());
        }
        let mut members: HashSet<&str> = HashSet::new();
        for member in &group.members {
            let m = member.as_str();
            if !members.insert(m) {
                return refused(format!("names {m} among its members twice"));
            }
            if let Some(s) = segments.get(m) {
                if s.layer != layer {
                    return refused(format!(
                        "its member {m} is a segment of {}, not of {layer}",
                        s.layer
                    ));
                }
                continue;
            }
            match nodes.get(m).and_then(|n| n.kind.as_ref()) {
                Some(Kind::Via(_)) if layers[m].contains(layer) => {}
                Some(Kind::Via(_)) => {
                    return refused(format!(
                        "its member {m} is a via that doesn't reach {layer}"
                    ));
                }
                Some(kind) => {
                    return refused(format!(
                        "its member {m} is {}, where a member is a segment or a via",
                        kind_word(kind)
                    ));
                }
                None => {
                    return refused(format!(
                        "its member {} is no segment or via of the graph",
                        quoted(m)
                    ));
                }
            }
        }
        let mut waived: HashSet<&str> = HashSet::new();
        for w in &group.area_waived {
            if !segments.contains_key(w.as_str()) || !members.contains(w.as_str()) {
                return refused(format!(
                    "waives the area of {}, which is none of its member segments",
                    quoted(w)
                ));
            }
            if !waived.insert(w.as_str()) {
                return refused(format!("waives the area of {w} twice"));
            }
        }
        for (k, cover) in group.covers.iter().enumerate() {
            let owner = cover.owner.as_str();
            if !nodes.contains_key(owner) {
                return refused(format!(
                    "its cover {k} is owned by {}, which is no node of the graph",
                    quoted(owner)
                ));
            }
            if !layers[owner].contains(layer) {
                return refused(format!(
                    "its cover {k} is owned by {owner}, which doesn't reach {layer}"
                ));
            }
            for (edge, field, across) in [
                ("left", &cover.left, false),
                ("bottom", &cover.bottom, true),
                ("right", &cover.right, false),
                ("top", &cover.top, true),
            ] {
                let Some(edge_of) = field.as_option() else {
                    return refused(format!("its cover {k} has no {edge} edge"));
                };
                if !members.contains(edge_of.member.as_str()) {
                    return refused(format!(
                        "its cover {k}'s {edge} edge is of {}, which is none of its members",
                        quoted(&edge_of.member)
                    ));
                }
                let fits = match edge_of.side.as_known() {
                    Some(EdgeSide::LEFT | EdgeSide::RIGHT) => !across,
                    Some(EdgeSide::BOTTOM | EdgeSide::TOP) => across,
                    _ => false,
                };
                if !fits {
                    return refused(format!(
                        "its cover {k}'s {edge} edge takes {}'s edge across the other axis, \
                         where a left or right edge takes a left or right one and a bottom or \
                         top edge a bottom or top one",
                        edge_of.member
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Refuse a copper group whose member or cover's owner is on another net
/// than the group names (`copper_group_nets_checked`), a segment by its
/// start's net, the first in the groups' order, as a member of another net
/// would short it to the group's by the lowering's join. The groups are
/// checked as stated before (`copper_groups_checked`), so each member is a
/// segment or a node of the graph, each with its net.
fn copper_group_nets_checked(graph: &Graph, nets: &Ordered<String, String>) -> Result<(), Error> {
    let segments: HashMap<&str, &Segment> = graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s))
        .collect();
    for group in &graph.copper_groups {
        let owners = group.covers.iter().map(|c| c.owner.as_str());
        for name in group.members.iter().map(String::as_str).chain(owners) {
            let node = segments.get(name).map_or(name, |s| s.start.as_str());
            let net = nets.get(node).expect("a node's net");
            if *net != group.net {
                return Err(Error::Layout(format!(
                    "copper group {}: {name} is on {net}, not on the group's net, {}",
                    group.name, group.net
                )));
            }
        }
    }
    Ok(())
}

/// Refuse a within of `graph`'s, the first in its order: one whose name,
/// which its rows name as their source, is empty, as a correspondence's
/// empty name is refused (a `$` is no matter, as the name is no variable of
/// the solve's); one that holds its item's points at an end, `LEFT` or
/// `RIGHT`, which no client asks, as a point flush with an edge would put
/// half the item past it, or on layers, as a point has none; one whose
/// item is a junction and that holds its shapes; one whose item is no via
/// or segment of the graph, or by its points no via, junction or segment;
/// and one whose object is none of `objects`; the last five named by its
/// label (`within_labelled`), as graph_messages.py's way there refuses the
/// points' two in the same words. A within holds an item's own shapes, a
/// via's pads and cuts and a segment's wire, or by its points, a via's or
/// a junction's point or a segment's two ends' points. A junction's shapes
/// are those of the vias and the wires' ends that stand at it, so only a
/// within by its points holds it, as Stick's expansion holds a column's
/// join to a strap on the column's own layer (decisions/routing.md, "A column written within a
/// band's ends is held there by the IR's own relation, ..."). A pin's
/// shapes are what lands on it, and a boundary has none, and no client
/// holds either by its point, which stands on its terminal, which the rows
/// place, or at the cell's edge: either is refused both ways. The object
/// is one of the placement's, whose edges the rows place.
fn withins_checked(
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    objects: &Ordered<String, Object>,
) -> Result<(), Error> {
    for w in &graph.withins {
        if w.name.is_empty() {
            return Err(Error::Layout(format!(
                "within {}: withins need nonempty names, which their rows name as their source",
                quoted(&w.name)
            )));
        }
        let label = routing_ir::within_labelled(w);
        if w.points {
            let side = match w.end.as_known() {
                Some(WithinEnd::LEFT) => Some("left"),
                Some(WithinEnd::RIGHT) => Some("right"),
                _ => None,
            };
            if let Some(side) = side {
                return Err(Error::Layout(format!(
                    "{label}: a within by its points takes no end, {side}, as a point flush \
                     with {}'s {side} edge would put half of {} past it",
                    w.object, w.item
                )));
            }
            if !w.layers.is_empty() {
                return Err(Error::Layout(format!(
                    "{label}: a within by its points names no layers, {}, as it holds no \
                     shape whose layer they would choose",
                    w.layers.join(", ")
                )));
            }
        }
        let kind = nodes.get(w.item.as_str()).and_then(|n| n.kind.as_ref());
        let segment = graph.segments.iter().any(|s| s.name == w.item);
        match kind {
            Some(Kind::Via(_)) => {}
            Some(Kind::Junction(_)) if w.points => {}
            Some(Kind::Junction(_)) => {
                return Err(Error::Layout(format!(
                    "{label}: {} is a junction, which only a within by its points holds, as its \
                     shapes are those of the vias and the wires' ends that stand at it",
                    w.item
                )));
            }
            _ if segment => {}
            _ if w.points => {
                return Err(Error::Layout(format!(
                    "{label}: {} is no via, junction or segment of the graph, which a within \
                     by its points holds",
                    w.item
                )));
            }
            _ => {
                return Err(Error::Layout(format!(
                    "{label}: {} is no via or segment of the graph, which a within holds",
                    w.item
                )));
            }
        }
        if objects.get(w.object.as_str()).is_none() {
            return Err(Error::Layout(format!(
                "{label}: {} is no object of the placement",
                w.object
            )));
        }
    }
    Ok(())
}

/// Refuse a distance of `graph`'s, the first in its order: one whose
/// name, its rows' source, is empty; one under 0 nm, which no two points
/// meet; one whose two items are one, which would state nothing; and one
/// of an item that is no via, junction, pin or segment along its axis of
/// the graph, of its first item before its second; the last three named by
/// its label (`distance_labelled`). A distance holds its items by their
/// points: a via's, a junction's or a pin's point, a pin's where the graph's
/// segments meet it, within its terminal's window, which holds its x and its
/// y alike, and a segment's whose two ends share the coordinate that it
/// holds, across x a vertical one's, across y (`across_y`) a horizontal
/// one's. A segment the other way spans that coordinate, so that no one
/// value stands for it, and a boundary's point stands at the cell's edge,
/// which no client holds by its point (decisions/routing.md, "Two items of
/// the graph are held at most a distance apart, across x or across y, by
/// the IR's own relation, ...").
fn distances_checked(graph: &Graph, nodes: &Ordered<String, Node>) -> Result<(), Error> {
    for d in &graph.distances {
        if d.name.is_empty() {
            return Err(Error::Layout(format!(
                "distance {}: distances need nonempty names, which their rows name as their \
                 source",
                quoted(&d.name)
            )));
        }
        let label = routing_ir::distance_labelled(d);
        if d.most < 0 {
            return Err(Error::Layout(format!(
                "{label}: at most {} nm apart, under 0, which no two points meet",
                d.most
            )));
        }
        if d.first == d.second {
            return Err(Error::Layout(format!(
                "{label}: holds {} at a distance from itself, which states nothing",
                d.first
            )));
        }
        // The segment that a distance holds along its axis, and the one
        // that spans it, as its words say them.
        let (along, spanning, axis, across) = if d.across_y {
            ("horizontal", "vertical", "y", " across y")
        } else {
            ("vertical", "horizontal", "x", "")
        };
        for item in [&d.first, &d.second] {
            let kind = nodes.get(item.as_str()).and_then(|n| n.kind.as_ref());
            let segment = graph.segments.iter().find(|s| s.name == *item);
            match (kind, segment) {
                (Some(Kind::Via(_) | Kind::Junction(_) | Kind::Pin(_)), _) => {}
                (_, Some(s)) if horizontal(s) == d.across_y => {}
                (_, Some(_)) => {
                    return Err(Error::Layout(format!(
                        "{label}: {item} is a {spanning} segment, whose two points span \
                         {axis}, where a distance{across} holds a {along} one by its {axis}"
                    )));
                }
                _ => {
                    return Err(Error::Layout(format!(
                        "{label}: {item} is no via, junction, pin or {along} segment of the \
                         graph, which a distance{across} holds by its point"
                    )));
                }
            }
        }
    }
    Ok(())
}

/// A list of strs written as Python's `repr` writes it, as every
/// refusal's words are.
fn repr_list<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    let reprs: Vec<String> = items.into_iter().map(quoted).collect();
    format!("[{}]", reprs.join(", "))
}

/// Each node's net, the one of the terminals that its component of the
/// graph's links reaches, or, where it reaches none, the one of the
/// exports on it, as a column that a cell passes through from edge to
/// edge, its pin, which nothing joins, each component's nodes sorted; refused
/// for a component with neither, or more than one net, or one of no name.
/// An export is on the nodes of its segments, and on a pin that it names;
/// a component with terminals takes their net, which the exports' check
/// then holds each export on it to (`realization::check_exports`). During
/// partial materialization (`sites::materialized(..., false)`), unchosen
/// sites remain in `graph.sites`; a base component whose only terminals
/// arrive through those pending sites (such as a two-join `ON_TRACK` run
/// with free ends alone) takes the single net those sites consistently
/// connect it to.
fn nets(
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    links: &HashMap<String, BTreeSet<String>>,
    terminals: &Ordered<String, Shape>,
    pins: &Ordered<String, Shape>,
) -> Result<Ordered<String, String>, Error> {
    // The nets of the exports on each node.
    let segments: HashMap<&str, &Segment> = graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s))
        .collect();
    let mut exported: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for export in &graph.exports {
        for item in std::iter::once(&export.segment).chain(&export.parts) {
            let on: Vec<&str> = match segments.get(item.as_str()) {
                Some(s) => vec![s.start.as_str(), s.end.as_str()],
                None if nodes.contains_key(item.as_str()) => vec![item.as_str()],
                None => vec![],
            };
            for node in on {
                exported
                    .entry(node)
                    .or_default()
                    .insert(export.net.as_str());
            }
        }
    }
    let mut components: Vec<BTreeSet<&str>> = Vec::new();
    let mut comp_of: HashMap<&str, usize> = HashMap::new();
    let mut comp_nets: Vec<BTreeSet<&str>> = Vec::new();
    let sorted: BTreeSet<&str> = nodes.iter().map(|(n, _)| n.as_str()).collect();
    for name in sorted {
        if comp_of.contains_key(name) {
            continue;
        }
        let mut pending = vec![name];
        let mut component: BTreeSet<&str> = BTreeSet::new();
        while let Some(current) = pending.pop() {
            if component.insert(current) {
                pending.extend(
                    links[current]
                        .iter()
                        .map(String::as_str)
                        .filter(|n| !component.contains(n)),
                );
            }
        }
        let mut found: BTreeSet<&str> = component
            .iter()
            .filter_map(|n| terminals.get(*n).map(|t| t.net.as_str()))
            .collect();
        if found.is_empty() {
            found = component
                .iter()
                .filter_map(|n| exported.get(n))
                .flatten()
                .copied()
                .collect();
        }
        let id = components.len();
        for &n in &component {
            comp_of.insert(n, id);
        }
        components.push(component);
        comp_nets.push(found);
    }
    if !graph.sites.is_empty() && comp_nets.iter().any(BTreeSet::is_empty) {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        enum AltNode<'a> {
            Comp(usize),
            Own(&'a str),
        }
        fn add_edge<'a>(
            adj: &mut BTreeMap<AltNode<'a>, BTreeSet<AltNode<'a>>>,
            comp_of: &HashMap<&str, usize>,
            a: &'a str,
            b: &'a str,
        ) {
            let u = comp_of
                .get(a)
                .map_or(AltNode::Own(a), |&c| AltNode::Comp(c));
            let v = comp_of
                .get(b)
                .map_or(AltNode::Own(b), |&c| AltNode::Comp(c));
            adj.entry(u).or_default().insert(v);
            adj.entry(v).or_default().insert(u);
        }
        loop {
            let mut inferred: Vec<BTreeSet<&str>> = vec![BTreeSet::new(); components.len()];
            for alt in graph.sites.iter().flat_map(|s| &s.alternatives) {
                let mut adj: BTreeMap<AltNode<'_>, BTreeSet<AltNode<'_>>> = BTreeMap::new();
                let mut own_pins: HashMap<&str, &str> = HashMap::new();
                for s in &alt.segments {
                    add_edge(&mut adj, &comp_of, &s.start, &s.end);
                }
                for a in &alt.accesses {
                    add_edge(&mut adj, &comp_of, &a.pin, &a.landing);
                }
                for n in &alt.nodes {
                    match &n.kind {
                        Some(Kind::Via(v)) => {
                            if let Some(at) = &v.at {
                                add_edge(&mut adj, &comp_of, &v.name, at);
                            }
                            if let Some(on) = v.on.as_option() {
                                add_edge(&mut adj, &comp_of, &v.name, &on.first);
                                add_edge(&mut adj, &comp_of, &v.name, &on.second);
                            }
                        }
                        Some(Kind::Pin(p)) => {
                            if let Some(t) = pins.get(p.source.as_str()) {
                                own_pins.insert(&p.name, t.net.as_str());
                            }
                        }
                        _ => {}
                    }
                }
                let mut seen: BTreeSet<AltNode<'_>> = BTreeSet::new();
                let keys: Vec<AltNode<'_>> = adj.keys().copied().collect();
                for start in keys {
                    if !seen.insert(start) {
                        continue;
                    }
                    let mut stack = vec![start];
                    let mut group = vec![start];
                    while let Some(cur) = stack.pop() {
                        for &nxt in adj.get(&cur).into_iter().flatten() {
                            if seen.insert(nxt) {
                                stack.push(nxt);
                                group.push(nxt);
                            }
                        }
                    }
                    let mut netless: Vec<usize> = Vec::new();
                    let mut group_nets: BTreeSet<&str> = BTreeSet::new();
                    for item in group {
                        match item {
                            AltNode::Comp(c) => {
                                if comp_nets[c].is_empty() {
                                    netless.push(c);
                                } else {
                                    group_nets.extend(comp_nets[c].iter().copied());
                                }
                            }
                            AltNode::Own(name) => {
                                if let Some(&net) = own_pins.get(name) {
                                    group_nets.insert(net);
                                }
                            }
                        }
                    }
                    if !netless.is_empty() && group_nets.len() == 1 {
                        for c in netless {
                            inferred[c].extend(group_nets.iter().copied());
                        }
                    }
                }
            }
            let mut changed = false;
            for (c, found) in inferred.iter().enumerate() {
                if comp_nets[c].is_empty() && found.len() == 1 {
                    comp_nets[c] = found.clone();
                    changed = true;
                }
            }
            if !changed {
                for (c, found) in inferred.into_iter().enumerate() {
                    if comp_nets[c].is_empty() && !found.is_empty() {
                        comp_nets[c] = found;
                    }
                }
                break;
            }
        }
    }
    let mut nets: Ordered<String, String> = Ordered::new();
    for (component, found) in components.into_iter().zip(comp_nets) {
        let net = match found.iter().next() {
            Some(net) if found.len() == 1 && !net.is_empty() => net.to_string(),
            _ => {
                return Err(Error::Layout(format!(
                    "{}: graph component needs terminals on exactly one named net, or none \
                     and exports on one, got {}",
                    repr_list(component.iter().copied()),
                    repr_list(found.iter().copied())
                )));
            }
        };
        for n in component {
            nets.insert(n.to_string(), net.clone());
        }
    }
    Ok(nets)
}

/// Where a segment that continues a rail ends: the rail that it continues,
/// which way, how far across its length the rail is and its layer.
/// Direction enum as a lowercase word, as refusals write it.
fn dir_word(dir: Direction) -> &'static str {
    match dir {
        Direction::RIGHT => "right",
        Direction::LEFT => "left",
        Direction::UP => "up",
        Direction::DOWN => "down",
        Direction::DIRECTION_UNSPECIFIED => panic!("a segment of no direction"),
    }
}

/// Opposite cardinal direction of `dir`.
fn opposite_dir(dir: &'static str) -> &'static str {
    match dir {
        "right" => "left",
        "left" => "right",
        "up" => "down",
        _ => "up",
    }
}

fn dir_to_end_side(dir: &'static str) -> EndSide {
    match dir {
        "left" => EndSide::Left,
        "right" => EndSide::Right,
        "up" => EndSide::Top,
        _ => EndSide::Bottom,
    }
}

/// Records a continuation request on `(source, out_end)` by `pin_name`, refusing
/// duplicate requests on the same offered end across both `Pin.continues` and
/// legacy `Segment.continues` syntax.
fn register_continuation_end(
    seen: &mut HashMap<(String, EndSide), String>,
    source: &str,
    out_end: EndSide,
    pin_name: &str,
    offer_label: &str,
) -> Result<(), Error> {
    if let Some(prev_pin) = seen.get(&(source.to_string(), out_end)) {
        if prev_pin != pin_name {
            let mut pair = [prev_pin.clone(), pin_name.to_string()];
            pair.sort();
            return Err(Error::Layout(format!(
                "{} and {} both request a continuation from the {} end of {offer_label}; each \
                 offered end takes at most one continuation request",
                pair[0],
                pair[1],
                out_end.name(),
            )));
        }
    } else {
        seen.insert((source.to_string(), out_end), pin_name.to_string());
    }
    Ok(())
}

/// Resolved strip offer for a requesting terminal (`Pin.continues == true`).
struct ResolvedOffer {
    strip: Rect,
    upright: bool,
    layer: String,
    offered_ends: BTreeSet<EndSide>,
    offer_label: String,
    checked_site: bool,
}

/// One traced origin applied to a segment on a continued straight path.
#[derive(Clone, Debug)]
struct TracedOrigin {
    pin: String,
    source: String,
    offer_label: String,
    across: i128,
    layer: String,
    from_pin: bool,
    legacy_along: Option<i128>,
}

/// Propagated legacy `Segment.continues` origin along a chain.
#[derive(Clone, Debug)]
struct LegacyOrigin {
    pin: String,
    source: String,
    dir: &'static str,
    across: i128,
    layer: String,
    along: Option<i128>,
    from_explicit_pin: bool,
}

/// `graph` with each segment that continues a checked offered strip
/// (`Pin.continues`) or a legacy rail (`Segment.continues`) sized to the
/// strip's transverse width, every contributing origin recorded per segment,
/// and one [`ContinuationAnchor`] per requesting terminal / rail start.
fn continuing(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    terminals: &mut Ordered<String, Shape>,
    alias: &Ordered<String, String>,
    tech: &Tech,
) -> Result<(Graph, Continued, Vec<ContinuationAnchor>), Error> {
    // Each rail's source, its contact, and whether it stands upright.
    let rails: HashMap<&str, (&lowered_rows::Contact, bool)> = request
        .placed
        .native_rows
        .iter()
        .flat_map(|native| native.rails())
        .map(|(c, upright)| (c.name.as_str(), (c, upright)))
        .collect();
    let contacts_by_name: HashMap<&str, &lowered_rows::Contact> = request
        .placed
        .native_rows
        .iter()
        .flat_map(|native| native.rows.iter())
        .flat_map(|r| r.contacts.iter().chain(r.rail.iter()))
        .map(|c| (c.name.as_str(), c))
        .collect();
    // A pin of a rail lands on the rail's metal, which everything that
    // takes a rail's pin as the rail reads: its terminal is the rail's.
    for (name, n) in nodes.iter() {
        let Some(Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        let (Some((rail, _)), Some(terminal)) =
            (rails.get(pin.source.as_str()), terminals.get(name))
        else {
            continue;
        };
        let (own, theirs) = (&rail.shape, terminal);
        if (&own.layer, &own.net, own.rect) != (&theirs.layer, &theirs.net, theirs.rect) {
            return Err(Error::Layout(format!(
                "{name}: a pin of {}, a rail of {} on {} at {}, but its pin is of {} on {} at {}: \
                 a rail's pin is the rail's metal",
                pin.source, own.net, own.layer, own.rect, theirs.net, theirs.layer, theirs.rect
            )));
        }
    }

    let step = 2 * i128::from(tech.grid());
    let mut seg_origins: HashMap<String, Vec<TracedOrigin>> = HashMap::new();
    let mut anchors: Vec<ContinuationAnchor> = Vec::new();
    let mut anchor_stopped_at: Vec<Option<String>> = Vec::new();
    let mut seen_pin_requests: HashMap<(String, EndSide), String> = HashMap::new();
    let mut explicit_pin_info: HashMap<String, (String, &'static str, i128, String)> =
        HashMap::new();
    let mut checked_strip_updates: Vec<(String, Rect)> = Vec::new();

    // Index vias standing at nodes so a via at a requesting continuation pin is refused.
    let mut via_at_node: HashMap<&str, &str> = HashMap::new();
    for n in &graph.nodes {
        if let Some(Kind::Via(v)) = &n.kind
            && let Some(at) = v.at.as_deref()
        {
            via_at_node.entry(at).or_insert(v.name.as_str());
        }
    }

    // 1. Validate every requesting terminal (`Pin.continues == true`) and trace its straight path
    //    before `straight_runs` width grouping.
    for (pin_name, n) in nodes.iter() {
        let Some(Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        if !pin.continues {
            continue;
        }
        let Some(terminal) = terminals.get(pin_name.as_str()) else {
            continue;
        };
        let offer = if let Some(&contact) = contacts_by_name.get(pin.source.as_str()) {
            if contact.checked_site.is_some() {
                let Some(offer) = contact.continuable.as_ref() else {
                    let label = if contact.name.is_empty() {
                        pin.source.clone()
                    } else {
                        contact.name.clone()
                    };
                    return Err(Error::Layout(format!(
                        "{pin_name}: requests a continuation of {label}, which does not offer \
                         `continuable(...)` on its physical interface"
                    )));
                };
                if contact.shape.layer != terminal.layer || contact.shape.net != terminal.net {
                    return Err(Error::Layout(format!(
                        "{pin_name}: continuation of {} on {} disagrees with terminal on {}",
                        offer.label(&pin.source),
                        contact.shape.layer,
                        terminal.layer
                    )));
                }
                ResolvedOffer {
                    strip: offer.strip,
                    upright: offer.upright,
                    layer: contact.shape.layer.clone(),
                    offered_ends: offer.ends.clone(),
                    offer_label: offer.label(&pin.source),
                    checked_site: true,
                }
            } else if let Some(&(rail, upright)) = rails.get(pin.source.as_str()) {
                let offered_ends = if upright {
                    BTreeSet::from([EndSide::Top, EndSide::Bottom])
                } else {
                    BTreeSet::from([EndSide::Left, EndSide::Right])
                };
                ResolvedOffer {
                    strip: rail.shape.rect,
                    upright,
                    layer: rail.shape.layer.clone(),
                    offered_ends,
                    offer_label: pin.source.clone(),
                    checked_site: false,
                }
            } else {
                return Err(Error::Layout(format!(
                    "{pin_name}: requests a continuation of {}, which offers no continuation \
                     (neither a checked `continuable(...)` site nor a rail)",
                    pin.source
                )));
            }
        } else {
            return Err(Error::Layout(format!(
                "{pin_name}: requests a continuation of {}, which offers no continuation",
                pin.source
            )));
        };

        if let Some(&via_name) = via_at_node.get(pin_name.as_str()) {
            return Err(Error::Layout(format!(
                "{pin_name}: requests a continuation of {}, but via {via_name} stands at it; \
                 a continuation must leave directly on {} along the strip without a via at the \
                 requesting terminal",
                offer.offer_label, offer.layer
            )));
        }

        let incident: Vec<&Segment> = graph
            .segments
            .iter()
            .filter(|s| s.start == *pin_name || s.end == *pin_name)
            .collect();
        if incident.is_empty() {
            return Err(Error::Layout(format!(
                "{pin_name}: requests a continuation of {}, but has no segment leaving it; \
                 a continuation needs a single outward segment on {} along the strip",
                offer.offer_label, offer.layer
            )));
        }
        if incident.len() > 1 {
            let names_list: Vec<&str> = incident.iter().map(|s| s.name.as_str()).collect();
            return Err(Error::Layout(format!(
                "{pin_name}: requests a continuation of {}, but has {} incident segments ({}); \
                 each requesting terminal must have a single outward segment (use two terminals \
                 on the same site to continue in both directions)",
                offer.offer_label,
                incident.len(),
                names_list.join(", ")
            )));
        }
        let first_seg = incident[0];
        if first_seg.start == first_seg.end {
            return Err(Error::Layout(format!(
                "{pin_name}: continuation segment {} starts and ends at {pin_name}",
                first_seg.name
            )));
        }
        if first_seg.layer != offer.layer {
            return Err(Error::Layout(format!(
                "{pin_name}: segment {} requests a continuation of {} on {}, but runs on {}",
                first_seg.name, offer.offer_label, offer.layer, first_seg.layer
            )));
        }
        let (out_dir_enum, _) = straight_runs::depart_from(first_seg, pin_name, |n| {
            alias.get(n).map_or(n, String::as_str)
        })
        .ok_or_else(|| {
            Error::Layout(format!(
                "{pin_name}: continuation segment {} has an ambiguous departure at \
                         {pin_name}",
                first_seg.name
            ))
        })?;
        let out_dir = dir_word(out_dir_enum);
        let seg_upright = matches!(out_dir, "up" | "down");
        if seg_upright != offer.upright {
            return Err(Error::Layout(format!(
                "{pin_name}: segment {} continues {} {out_dir}, across its strip; the strip \
                 runs {}",
                first_seg.name,
                offer.offer_label,
                if offer.upright {
                    "vertically (up or down)"
                } else {
                    "horizontally (left or right)"
                }
            )));
        }
        let out_end = dir_to_end_side(out_dir);
        if !offer.offered_ends.contains(&out_end) {
            let offered_list: Vec<&str> = offer.offered_ends.iter().map(|e| e.name()).collect();
            return Err(Error::Layout(format!(
                "{pin_name}: segment {} leaves {} by its {} end, which is not offered for \
                 continuation (offered: {})",
                first_seg.name,
                offer.offer_label,
                out_end.name(),
                offered_list.join(", ")
            )));
        }
        register_continuation_end(
            &mut seen_pin_requests,
            &pin.source,
            out_end,
            pin_name,
            &offer.offer_label,
        )?;

        let across = lowered_rows::across(&offer.strip, offer.upright);
        let depth = lowered_rows::across(&offer.strip, !offer.upright);
        if -floor_div_wide(-across, step) * step != across {
            return Err(Error::Layout(format!(
                "{pin_name}: continues {}, which is {} um across, an odd number of grid steps, \
                 which a wire centred on grid points cannot match",
                offer.offer_label,
                um(across)
            )));
        }
        let Ok(width_i64) = i64::try_from(across) else {
            return Err(Error::Layout(format!(
                "{pin_name}: continues {}, which is {} um across, past the 64 bits of a wire's \
                 width",
                offer.offer_label,
                um(across)
            )));
        };
        if 2 * depth < across {
            return Err(Error::Layout(format!(
                "{pin_name}: continues {}, which is {} um deep, under half its width ({} um): \
                 continuation anchoring requires full-width depth of at least half the width",
                offer.offer_label,
                um(depth),
                um(across)
            )));
        }

        if offer.checked_site {
            checked_strip_updates.push((pin_name.clone(), offer.strip));
        }

        // Trace the straight path from `pin_name` in `out_dir` on `offer.layer`.
        let trace = straight_runs::trace_collinear_continuation(
            &graph.segments,
            first_seg,
            out_dir_enum,
            pin_name,
            &offer.layer,
            |n| nodes.get(n),
            |n| alias.get(n).map_or(n, String::as_str),
            |n| terminals.get(n).is_some_and(|t| t.layer == offer.layer),
        )
        .map_err(|err| match err {
            straight_runs::TraceError::Competing { at, segments } => Error::Layout(format!(
                "{pin_name}: continuation of {} going {out_dir} meets competing collinear \
                 segments ({}) at {at}",
                offer.offer_label,
                segments.join(", ")
            )),
            straight_runs::TraceError::Cycle { segment } => Error::Layout(format!(
                "{pin_name}: continuation of {} going {out_dir} cycles back onto {segment}",
                offer.offer_label
            )),
        })?;

        let origin = TracedOrigin {
            pin: pin_name.clone(),
            source: pin.source.clone(),
            offer_label: offer.offer_label.clone(),
            across,
            layer: offer.layer.clone(),
            from_pin: true,
            legacy_along: None,
        };
        for seg_name in &trace.segments {
            seg_origins
                .entry(seg_name.clone())
                .or_default()
                .push(origin.clone());
        }
        explicit_pin_info.insert(
            pin_name.clone(),
            (pin.source.clone(), out_dir, across, offer.layer.clone()),
        );
        anchors.push(ContinuationAnchor {
            pin: pin_name.clone(),
            source: pin.source.clone(),
            offer_label: offer.offer_label,
            strip: offer.strip,
            upright: offer.upright,
            layer: offer.layer,
            outward: out_dir,
            first_segment: first_seg.name.clone(),
            width: width_i64,
            depth,
            from_pin: true,
            path_segments: trace.segments,
            meets_pin: None,
        });
        anchor_stopped_at.push(trace.stopped_at_pin);
    }

    for (pin_name, strip) in checked_strip_updates {
        if let Some(t) = terminals.get_mut(pin_name.as_str()) {
            t.rect = strip;
        }
    }

    // 2. Collect legacy `Segment.continues == true` requests without skipping
    //    segments already reached by `Pin.continues == true`, so mixed syntax
    //    feeds the exact same duplicate-end, layer/width conflict, and anchor
    //    checks.
    let mut legacy_found: Ordered<String, LegacyOrigin> = Ordered::new();
    let mut legacy_ends: HashMap<String, Vec<LegacyOrigin>> = HashMap::new();
    let mut legacy_chains: HashMap<String, Vec<String>> = HashMap::new();
    let marked: Vec<&Segment> = graph.segments.iter().filter(|s| s.continues).collect();
    for &s in &marked {
        let Some(Kind::Pin(pin)) = nodes.get(&s.start).and_then(|n| n.kind.as_ref()) else {
            continue;
        };
        if let Some((source, dir, across, layer)) = explicit_pin_info.get(&s.start) {
            let origin = LegacyOrigin {
                pin: s.start.clone(),
                source: source.clone(),
                dir,
                across: *across,
                layer: layer.clone(),
                along: None,
                from_explicit_pin: true,
            };
            legacy_found.insert(s.name.clone(), origin.clone());
            legacy_ends.entry(s.end.clone()).or_default().push(origin);
            continue;
        }
        let Some(rail) = terminals.get(&s.start) else {
            continue;
        };
        let Some(&(_, upright)) = rails.get(pin.source.as_str()) else {
            return Err(Error::Layout(format!(
                "{}: continues {}, which is no rail, a tap row's or a cell's pin that spans the \
                 cell: only a rail is continued, on to the cell's edge",
                s.name, pin.source
            )));
        };
        if horizontal(s) == upright {
            return Err(Error::Layout(format!(
                "{}: continues {} {}, across it: a rail is continued along it, {}",
                s.name,
                pin.source,
                direction(s),
                if upright {
                    "up or down"
                } else {
                    "left or right"
                }
            )));
        }
        if s.layer != rail.layer {
            return Err(Error::Layout(format!(
                "{}: continues {}, a rail on {}, on {}: a rail is continued on its own layer",
                s.name, pin.source, rail.layer, s.layer
            )));
        }
        let across = lowered_rows::across(&rail.rect, upright);
        let along = lowered_rows::across(&rail.rect, !upright);
        let origin = LegacyOrigin {
            pin: s.start.clone(),
            source: pin.source.clone(),
            dir: direction(s),
            across,
            layer: rail.layer.clone(),
            along: Some(along),
            from_explicit_pin: false,
        };
        legacy_chains
            .entry(s.start.clone())
            .or_default()
            .push(s.name.clone());
        legacy_found.insert(s.name.clone(), origin.clone());
        legacy_ends.entry(s.end.clone()).or_default().push(origin);
    }
    let mut incoming_count: HashMap<&str, usize> = HashMap::new();
    for s in &marked {
        *incoming_count.entry(s.end.as_str()).or_default() += 1;
    }
    let mut pending: Vec<&Segment> = marked
        .iter()
        .copied()
        .filter(|s| !legacy_found.contains_key(s.name.as_str()))
        .collect();
    while let Some(&s) = pending.first() {
        let following: Vec<&Segment> = pending
            .iter()
            .copied()
            .filter(|s| {
                legacy_ends.get(&s.start).is_some_and(|inc| {
                    inc.len() == incoming_count.get(s.start.as_str()).copied().unwrap_or(0)
                })
            })
            .collect();
        if following.is_empty() {
            if let Some(orphan) = pending
                .iter()
                .copied()
                .find(|s| !legacy_ends.contains_key(&s.start))
            {
                return Err(Error::Layout(format!(
                    "{}: continues a rail, but its start, {}, is no terminal's pin, nor the end \
                     of a segment that continues one",
                    orphan.name, orphan.start
                )));
            }
            return Err(Error::Layout(format!(
                "{}: continues a rail from {}, where {} rail continuations already meet",
                s.name,
                s.start,
                incoming_count.get(s.start.as_str()).copied().unwrap_or(0)
            )));
        }
        for s in following {
            let incoming = &legacy_ends[&s.start];
            if incoming.len() > 1 {
                return Err(Error::Layout(format!(
                    "{}: continues a rail from {}, where {} rail continuations already meet",
                    s.name,
                    s.start,
                    incoming.len()
                )));
            }
            let prev = incoming[0].clone();
            if direction(s) != prev.dir {
                return Err(Error::Layout(format!(
                    "{}: continues {} {}, from the end of a segment that continues it {}: a rail \
                     is continued along it, one way",
                    s.name,
                    prev.source,
                    direction(s),
                    prev.dir
                )));
            }
            if s.layer != prev.layer {
                return Err(Error::Layout(format!(
                    "{}: continues {}, a rail on {}, on {}: a rail is continued on its own layer",
                    s.name, prev.source, prev.layer, s.layer
                )));
            }
            let propagated = LegacyOrigin {
                along: None,
                ..prev
            };
            if !propagated.from_explicit_pin {
                legacy_chains
                    .entry(propagated.pin.clone())
                    .or_default()
                    .push(s.name.clone());
            }
            legacy_found.insert(s.name.clone(), propagated.clone());
            legacy_ends
                .entry(s.end.clone())
                .or_default()
                .push(propagated);
        }
        pending.retain(|s| !legacy_found.contains_key(s.name.as_str()));
    }
    let mut starts: HashMap<&str, usize> = HashMap::new();
    for s in &marked {
        *starts.entry(s.start.as_str()).or_default() += 1;
    }
    if let Some(twice) = starts
        .iter()
        .filter(|&(_, &n)| n > 1)
        .map(|(&point, _)| point)
        .min()
    {
        return Err(Error::Layout(format!(
            "{twice}: starts two segments that continue a rail; a rail is continued one way \
             from each point"
        )));
    }

    // Check duplicate offered-end requests for legacy starts against all
    // previously registered ends (both `Pin.continues` and legacy), and merge
    // every legacy segment's origin into the unified `seg_origins` map.
    let mut legacy_start_registered: HashSet<String> = HashSet::new();
    for (seg_name, origin) in legacy_found.iter() {
        if origin.from_explicit_pin {
            continue;
        }
        if legacy_start_registered.insert(origin.pin.clone()) {
            register_continuation_end(
                &mut seen_pin_requests,
                &origin.source,
                dir_to_end_side(origin.dir),
                &origin.pin,
                &origin.source,
            )?;
        }
        seg_origins
            .entry(seg_name.clone())
            .or_default()
            .push(TracedOrigin {
                pin: origin.pin.clone(),
                source: origin.source.clone(),
                offer_label: origin.source.clone(),
                across: origin.across,
                layer: origin.layer.clone(),
                from_pin: false,
                legacy_along: origin.along,
            });
    }

    // 3. Validate width/layer agreement across all origins (explicit and legacy)
    //    on every segment, set segment widths, and record legacy anchors.
    let mut found: Continued = Ordered::new();
    let mut segments = Vec::with_capacity(graph.segments.len());
    for s in &graph.segments {
        if let Some(origins) = seg_origins.get(&s.name) {
            // Require equal layer & width across all origins reaching `s`, in order-independent form.
            let first = &origins[0];
            for other in &origins[1..] {
                if other.layer != first.layer || other.across != first.across {
                    let mut pair = [first, other];
                    pair.sort_by(|a, b| (&a.offer_label, &a.pin).cmp(&(&b.offer_label, &b.pin)));
                    return Err(Error::Layout(format!(
                        "{}: shared continuation path cannot reconcile {} (terminal {}, {} on \
                         {} um) with {} (terminal {}, {} on {} um): continued strips meeting on \
                         one straight path must have equal layer and width",
                        s.name,
                        pair[0].offer_label,
                        pair[0].pin,
                        pair[0].layer,
                        um(pair[0].across),
                        pair[1].offer_label,
                        pair[1].pin,
                        pair[1].layer,
                        um(pair[1].across)
                    )));
                }
            }
            let across = first.across;
            if s.width != 0 && i128::from(s.width) != across {
                return Err(Error::Layout(format!(
                    "{}: continues {}, which is {} um across it, but is {} um wide",
                    s.name,
                    first.offer_label,
                    um(across),
                    um(i128::from(s.width))
                )));
            }
            for origin in origins {
                if origin.from_pin {
                    continue;
                }
                if -floor_div_wide(-origin.across, step) * step != origin.across {
                    return Err(Error::Layout(format!(
                        "{}: continues {}, which is {} um across it, an odd number of grid \
                         steps, which a wire centred on its points can't be",
                        s.name,
                        origin.source,
                        um(origin.across)
                    )));
                }
                if i64::try_from(origin.across).is_err() {
                    return Err(Error::Layout(format!(
                        "{}: continues {}, which is {} um across it, past the 64 bits of a \
                         wire's width",
                        s.name,
                        origin.source,
                        um(origin.across)
                    )));
                }
                if let Some(along) = origin.legacy_along
                    && 2 * along < origin.across
                {
                    return Err(Error::Layout(format!(
                        "{}: continues {}, which is {} um long, under half as far as it is \
                         across, {} um: a wire as wide would start past its other end",
                        s.name,
                        origin.source,
                        um(along),
                        um(origin.across)
                    )));
                }
            }
            let width = i64::try_from(across).expect("checked 64-bit continuation width");
            if let Some(leg) = legacy_found.get(s.name.as_str())
                && !leg.from_explicit_pin
                && leg.pin == s.start
                && let Some(terminal) = terminals.get(s.start.as_str())
            {
                let upright = rails.get(leg.source.as_str()).is_some_and(|&(_, u)| u);
                let path_segments = legacy_chains
                    .get(&leg.pin)
                    .cloned()
                    .unwrap_or_else(|| vec![s.name.clone()]);
                let stopped = path_segments
                    .last()
                    .and_then(|last_name| graph.segments.iter().find(|seg| seg.name == *last_name))
                    .map(|last_seg| {
                        alias
                            .get(last_seg.end.as_str())
                            .map_or(last_seg.end.as_str(), String::as_str)
                    })
                    .filter(|end_name| {
                        matches!(
                            nodes.get(*end_name).and_then(|n| n.kind.as_ref()),
                            Some(Kind::Pin(_))
                        )
                    })
                    .map(String::from);
                anchors.push(ContinuationAnchor {
                    pin: s.start.clone(),
                    source: leg.source.clone(),
                    offer_label: leg.source.clone(),
                    strip: terminal.rect,
                    upright,
                    layer: s.layer.clone(),
                    outward: leg.dir,
                    first_segment: s.name.clone(),
                    width,
                    depth: lowered_rows::across(&terminal.rect, !upright),
                    from_pin: false,
                    path_segments,
                    meets_pin: None,
                });
                anchor_stopped_at.push(stopped);
            }
            let mut sources: Vec<String> = Vec::new();
            for o in origins {
                if !sources.contains(&o.source) {
                    sources.push(o.source.clone());
                }
            }
            found.insert(s.name.clone(), sources);
            segments.push(Segment { width, ..s.clone() });
            continue;
        }
        segments.push(s.clone());
    }

    // 4. Link opposing anchors met along traced continuation paths (both
    //    explicit `Pin.continues` and mixed explicit/legacy bridges).
    let anchor_outward: HashMap<String, &'static str> =
        anchors.iter().map(|a| (a.pin.clone(), a.outward)).collect();
    for (anchor, stopped) in anchors.iter_mut().zip(anchor_stopped_at) {
        if let Some(dest_pin) = stopped
            && anchor_outward.get(&dest_pin) == Some(&opposite_dir(anchor.outward))
        {
            anchor.meets_pin = Some((dest_pin, anchor.path_segments.len()));
        }
    }

    Ok((
        Graph {
            segments,
            ..graph.clone()
        },
        found,
        anchors,
    ))
}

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

/// Like [`native_joints`], using exact checked-site regions from `pin_sites`
/// rather than terminal bounding boxes so isolated same-net islands inside a
/// nonrectangular site's empty cavity are never treated as touching the site.
pub fn native_joints_with_sites(
    tech: &Tech,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    pin_sites: &Ordered<String, lowered_rows::SiteInfo>,
    footprints: &[Footprint],
    base_shapes: &[Shape],
    narrowed: &BTreeSet<String>,
) -> Result<Vec<BTreeSet<String>>, Error> {
    native_joints_impl(
        tech,
        graph,
        terminals,
        Some(pin_sites),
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

/// Like [`native_piece_joints`], using exact checked-site regions from
/// `pin_sites` instead of terminal bounding boxes.
pub fn native_piece_joints_with_sites(
    tech: &Tech,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    pin_sites: &Ordered<String, lowered_rows::SiteInfo>,
    footprints: &[Footprint],
    base_shapes: &[Shape],
) -> Result<Vec<BTreeSet<String>>, Error> {
    native_joints_impl(
        tech,
        graph,
        terminals,
        Some(pin_sites),
        footprints,
        base_shapes,
        None,
    )
}

fn native_joints_impl(
    tech: &Tech,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    pin_sites: Option<&Ordered<String, lowered_rows::SiteInfo>>,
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
            let touches_pin = match pin_sites.and_then(|sites| sites.get(pin.as_str())) {
                Some(site) if !site.region.is_rectangle() => site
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
fn pieces(shapes: &[Shape]) -> Vec<usize> {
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
    pin_pieces_with_sites(terminals, None, base_shapes, extra)
}

/// Like [`pin_pieces`], using each nonrectangular checked site's exact
/// rectangles from `pin_sites` rather than its bounding box so isolated
/// same-net islands inside a cavity are never merged with the site.
pub fn pin_pieces_with_sites(
    terminals: &Ordered<String, Shape>,
    pin_sites: Option<&Ordered<String, lowered_rows::SiteInfo>>,
    base_shapes: &[Shape],
    extra: &[Shape],
) -> (Ordered<String, usize>, Vec<usize>) {
    let mut shapes: Vec<Shape> = base_shapes.to_vec();
    shapes.extend(extra.iter().cloned());
    let mut pin_start: Vec<(String, usize)> = Vec::with_capacity(terminals.len());
    for (pin, t) in terminals.iter() {
        let start = shapes.len();
        match pin_sites.and_then(|sites| sites.get(pin.as_str())) {
            Some(site) if !site.region.is_rectangle() => {
                for r in site.region.rects() {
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

/// The rail sources continued by each straight run, keyed by the run's owner
/// (its first segment's name): a straight run of uniform width is collinear and
/// flush with every rail any of its segments continues (including two opposing
/// equal-width aligned rails meeting at a shared station).
pub type ContinuedRuns = Ordered<String, Vec<String>>;

/// Builds [`ContinuedRuns`] from `runs` and the per-segment `continued` map.
pub fn continued_runs(runs: &[Vec<Segment>], continued: &Continued) -> ContinuedRuns {
    let mut found = ContinuedRuns::new();
    if continued.is_empty() {
        return found;
    }
    for run in runs {
        let Some(first) = run.first() else {
            continue;
        };
        let mut origins: Vec<String> = Vec::new();
        for s in run {
            if let Some(sources) = continued.get(&s.name) {
                for source in sources {
                    if !origins.contains(source) {
                        origins.push(source.clone());
                    }
                }
            }
        }
        if !origins.is_empty() {
            found.insert(first.name.clone(), origins);
        }
    }
    found
}

/// The rail or terminal sources and layers holding each via pad or pin
/// (`held`, `holding`). A via where two opposing rail continuations meet may
/// be covered by both rails.
pub type HeldRails = Ordered<String, Vec<(String, String)>>;

/// The rail continuations covering each via, with each continuation's source,
/// layer and half width (`holding`).
pub type CoveredRails = Ordered<String, Vec<(String, String, i64)>>;

/// What [`held`] reads (`holding`): the vias at a pin of a rail, a tap
/// row's or a row of cells' rail pin (`Rows::rails`), or of a passive
/// row's or a cell's terminal, whatever their pads, with the rail's or the
/// terminal's source and layer, and the pins of such a terminal, whose
/// window holds within its metal the end of each wire on its layer that
/// meets it; and the vias that wires continuing rails end at, each with the
/// rails' sources, layers and the half widths within which each wire covers
/// a pad centred on its end.
pub fn holding(
    request: &Request,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    sources: &Ordered<String, String>,
    continued: &Continued,
) -> (HeldRails, CoveredRails) {
    let native = request.placed.native_rows.as_ref();
    let mut rails: Ordered<String, String> = Ordered::new();
    let mut holding: Ordered<String, String> = Ordered::new();
    if let Some(native) = native {
        for (rail, _) in native.rails() {
            rails.insert(rail.name.clone(), rail.shape.layer.clone());
            holding.insert(rail.name.clone(), rail.shape.layer.clone());
        }
        for r in &native.rows {
            for c in &r.contacts {
                if c.kind == lowered_rows::Kind::Terminal {
                    holding.insert(c.name.clone(), c.shape.layer.clone());
                }
            }
        }
    }
    let vias: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(via)) => Some(via.name.as_str()),
            _ => None,
        })
        .collect();
    let mut found: HeldRails = Ordered::new();
    for n in &graph.nodes {
        let Some(Kind::Via(via)) = &n.kind else {
            continue;
        };
        let Some(at) = via.at.as_deref() else {
            continue;
        };
        if let Some(source) = sources.get(at)
            && holding.contains_key(source)
        {
            let terminal = terminals.get(at).expect("the pin's terminal");
            let entry = (source.clone(), terminal.layer.clone());
            let list = found.setdefault(via.name.clone(), Vec::new);
            if !list.contains(&entry) {
                list.push(entry);
            }
        }
    }
    for n in &graph.nodes {
        let Some(Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        if let Some(source) = sources.get(&pin.name)
            && holding.contains_key(source)
            && !rails.contains_key(source)
            && let Some(terminal) = terminals.get(&pin.name)
        {
            let entry = (source.clone(), terminal.layer.clone());
            let list = found.setdefault(pin.name.clone(), Vec::new);
            if !list.contains(&entry) {
                list.push(entry);
            }
        }
    }
    let mut covered: CoveredRails = Ordered::new();
    for s in &graph.segments {
        let Some(origins) = continued.get(&s.name) else {
            continue;
        };
        let half = exact::floor_div(s.width, 2);
        for origin in origins {
            if holding.get(origin) != Some(&s.layer) {
                continue;
            }
            for end in [&s.start, &s.end] {
                if vias.contains(end.as_str()) {
                    let list = covered.setdefault(end.clone(), Vec::new);
                    if let Some(existing) = list
                        .iter_mut()
                        .find(|(r, l, _)| r == origin && l == &s.layer)
                    {
                        existing.2 = existing.2.max(half);
                    } else {
                        list.push((origin.clone(), s.layer.clone(), half));
                    }
                }
            }
        }
    }
    (found, covered)
}

/// The vias whose pad on a rail's layer is the rail's metal, a tap row's
/// rail or a row of cells' rail pin, wherever the via stands along it,
/// each with the rails' sources and layers (`held`): a via at a pin of
/// the rail, and a via that one or more wires continuing rails end at, whose
/// pad such a wire covers, centred on its end, within its width across and
/// the half width that it reaches past its end along; so is a via at a pin
/// of a passive row's or a cell's terminal. `sources` are the graph's pins'
/// sources.
pub fn held(
    request: &Request,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    sources: &Ordered<String, String>,
    footprints: &[Footprint],
    continued: &Continued,
) -> HeldRails {
    let (mut found, covered) = holding(request, graph, terminals, sources, continued);
    for (end, entries) in covered.iter() {
        for (source, layer, half) in entries {
            let pads: Vec<&Footprint> = footprints
                .iter()
                .filter(|f| &f.owner == end && &f.layer == layer)
                .collect();
            let half = i128::from(*half);
            if !pads.is_empty()
                && pads.iter().all(|f| {
                    (-f.x0.offset)
                        .max(f.x1.offset)
                        .max(-f.y0.offset)
                        .max(f.y1.offset)
                        <= half
                })
            {
                let entry = (source.clone(), layer.clone());
                let list = found.setdefault(end.clone(), Vec::new);
                if !list.contains(&entry) {
                    list.push(entry);
                }
            }
        }
    }
    found
}

/// Whether any pin among `joins` has source `target`.
#[inline]
fn has_joined_source(
    joins: &BTreeSet<String>,
    sources: &Ordered<String, String>,
    target: &str,
) -> bool {
    !joins.is_empty()
        && !sources.is_empty()
        && joins
            .iter()
            .any(|j| sources.get(j.as_str()).is_some_and(|s| s == target))
}

/// Whether `a` and `b` share any join without allocating: uses direct lookups
/// only for tiny sets (at most 2 joins) and `BTreeSet::intersection` for all
/// larger sets so stdlib's range-endpoint shortcut and linear merge apply.
#[inline]
fn shares_join(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if small.len() <= 2 {
        small.iter().any(|j| large.contains(j))
    } else {
        small.intersection(large).next().is_some()
    }
}

/// Which side of a rail a perpendicular run enters it from (`RailSide`):
/// `Low` (below a horizontal rail, or left of an upright one, its high end
/// pinned within the rail) or `High` (above a horizontal rail, or right of
/// an upright one, its low end pinned within the rail).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailSide {
    Low,
    High,
}

/// One rail that a perpendicular straight run meets at an end on the rail's
/// layer (`RailEntry`): the rail's source, its layer, and the side from
/// which the run enters it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailEntry {
    pub source: String,
    pub layer: String,
    pub side: RailSide,
}

/// The rail entries of each straight run that meets a rail's pin at an end
/// on the rail's layer, perpendicular to the rail (`RailSides`), by the
/// run's owner (its first segment's name).
pub type RailSides = Ordered<String, Vec<RailEntry>>;

/// For each straight run of `runs` that meets an on-grid rail of `request`
/// (`Rows::rails`) at its low or high end on the rail's layer and
/// perpendicular to the rail, the rail's source, layer and entry side
/// (`rail_sides`), where the rail is thick enough across to keep exterior
/// corners on its two sides at least the layer's largest same-layer space
/// apart (including `wide_space_nm` for wide-metal / attached-edge rules).
///
/// For an on-grid rail pin, the pin window holds each end cap at it within
/// the rail's rectangle (`graph_footprints::window`): a vertical run whose
/// low end is pinned on a horizontal rail stays above the rail's bottom edge
/// (`RailSide::High`), while one whose high end is pinned on it stays below
/// its top edge (`RailSide::Low`), both within the rail's span along `x`;
/// for an upright rail (`upright == true`) and a horizontal run, the same
/// holds with `x` and `y` swapped. Requiring both the rail and the pin
/// window to lie on `tech.grid()` and be at least `max(min_space_nm,
/// wide_space_nm)` thick across guarantees that opposing external shafts
/// stay at least that distance apart even inside a wide-metal attached-edge
/// halo (such as SKY130's `m1.3a` / `m3.3c` or GF180MCU's `MT.2b`) and
/// prevents off-grid window snapping from protruding past a rail edge. A run
/// that passes through a rail pin at an interior point only, or a run
/// parallel to the rail, is not recorded: it may protrude on both sides or
/// form an unshielded corner at the rail's end. A run bridging two rails
/// records both ends, one entry per rail.
pub fn rail_sides(
    request: &Request,
    graph: &Graph,
    runs: &[Vec<Segment>],
    terminals: &Ordered<String, Shape>,
    sources: &Ordered<String, String>,
    tech: &Tech,
) -> RailSides {
    let mut found = Ordered::new();
    let Some(native) = request.placed.native_rows.as_ref() else {
        return found;
    };
    let grid = tech.grid();
    if grid <= 0 {
        return found;
    }
    let on_grid = |r: &Rect| -> bool {
        r.x0 % grid == 0 && r.y0 % grid == 0 && r.x1 % grid == 0 && r.y1 % grid == 0
    };
    let thickness = |r: &Rect, upright: bool| -> i128 {
        if upright {
            i128::from(r.x1) - i128::from(r.x0)
        } else {
            i128::from(r.y1) - i128::from(r.y0)
        }
    };
    let required_space = |layer: &str| -> Option<i128> {
        let rule = tech.layer(layer).ok()?;
        if rule.min_space_nm <= 0 {
            return None;
        }
        let wide = if rule.wide_width_nm > 0 {
            i128::from(rule.wide_space_nm)
        } else {
            0
        };
        Some(i128::from(rule.min_space_nm).max(wide))
    };
    let rails: HashMap<&str, (&str, bool, i128)> = native
        .rails()
        .filter_map(|(rail, upright)| {
            let layer = rail.shape.layer.as_str();
            let space = required_space(layer)?;
            if !on_grid(&rail.shape.rect) || thickness(&rail.shape.rect, upright) < space {
                return None;
            }
            Some((rail.name.as_str(), (layer, upright, space)))
        })
        .collect();
    if rails.is_empty() {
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
    let rail_of = |endpoint: &str, layer: &str| -> Option<(&str, bool)> {
        let pin = *alias.get(endpoint).unwrap_or(&endpoint);
        let source = sources.get(pin)?;
        let &(rail_layer, upright, space) = rails.get(source.as_str())?;
        if rail_layer != layer {
            return None;
        }
        let terminal = terminals.get(pin)?;
        if terminal.layer != layer
            || !on_grid(&terminal.rect)
            || thickness(&terminal.rect, upright) < space
        {
            return None;
        }
        Some((source.as_str(), upright))
    };
    for run in runs {
        let Some(first) = run.first() else {
            continue;
        };
        let last = run.last().expect("non-empty run");
        let layer = first.layer.as_str();
        if !run
            .iter()
            .all(|s| s.layer == layer && s.direction == first.direction)
        {
            continue;
        }
        let (low_end, high_end) = match first.direction.as_known() {
            Some(Direction::RIGHT | Direction::UP) => (&first.start, &last.end),
            Some(Direction::LEFT | Direction::DOWN) => (&last.end, &first.start),
            Some(Direction::DIRECTION_UNSPECIFIED) | None => continue,
        };
        let horiz = horizontal(first);
        let mut entries = Vec::new();
        if let Some((source, upright)) = rail_of(low_end, layer)
            && horiz == upright
        {
            entries.push(RailEntry {
                source: source.to_string(),
                layer: layer.to_string(),
                side: RailSide::High,
            });
        }
        if let Some((source, upright)) = rail_of(high_end, layer)
            && horiz == upright
        {
            entries.push(RailEntry {
                source: source.to_string(),
                layer: layer.to_string(),
                side: RailSide::Low,
            });
        }
        if !entries.is_empty() {
            found.insert(first.name.clone(), entries);
        }
    }
    found
}

/// Whether the separation proof takes `a` and `b` as one conductor, and
/// so doesn't hold them apart (`one_conductor`): shapes of one object, or
/// that meet at a point of the graph (their joins); and of one net, what
/// touches a native terminal and a wire that continues it, a via's pad
/// that a rail holds within it and what else of its net touches the rail
/// on that layer, two shapes on a layer that each meet a pin of a native
/// terminal on it, or a via at one, whose ends the pin's window holds
/// within the terminal's metal, where the two pins are of one piece of
/// merged metal (`pieces`, [`pin_pieces`]), which joins them, as two
/// columns that stand on one cell's pin are, and two perpendicular runs on
/// a rail's layer that end at pins of the same rail from opposite sides
/// (`rail_sides`, [`rail_sides`]), where the rail's metal joins them and
/// keeps their external shafts on opposite sides of the rail. `sources` are
/// the graph's pins' sources, `held` the vias whose pads a rail holds and
/// the terminals' pins ([`held`]).
pub fn one_conductor(
    a: &Footprint,
    b: &Footprint,
    continued: &ContinuedRuns,
    sources: &Ordered<String, String>,
    held: &HeldRails,
    pieces: &Ordered<String, usize>,
    rail_sides: &RailSides,
) -> bool {
    if a.owner == b.owner || shares_join(&a.joins, &b.joins) {
        return true;
    }
    if a.net != b.net {
        return false;
    }
    // What touches a native terminal is joined, through it, to a wire that
    // continues it.
    if !continued.is_empty() {
        for (f, g) in [(a, b), (b, a)] {
            if let Some(rails) = continued.get(&f.owner)
                && rails
                    .iter()
                    .any(|rail| has_joined_source(&g.joins, sources, rail))
            {
                return true;
            }
        }
    }
    if a.layer != b.layer {
        return false;
    }
    // Two shapes that each meet a pin of a native terminal on its layer
    // stand on its metal, the pin's window holding each end within it: where
    // the pins are of one piece of merged metal, that piece joins them.
    if !held.is_empty()
        && !a.joins.is_empty()
        && !b.joins.is_empty()
        && !sources.is_empty()
        && !pieces.is_empty()
    {
        let layer = a.layer.as_str();
        let piece_of = |j: &str| -> Option<usize> {
            if !sources.contains_key(j) {
                return None;
            }
            if !held
                .get(j)
                .is_some_and(|hs| hs.iter().any(|(_, l)| l == layer))
            {
                return None;
            }
            pieces.get(j).copied()
        };
        let (small, large) = if a.joins.len() <= b.joins.len() {
            (&a.joins, &b.joins)
        } else {
            (&b.joins, &a.joins)
        };
        if small.len() <= 8 {
            let mut small_pieces = [0_usize; 8];
            let mut count = 0_usize;
            for j in small {
                if let Some(p) = piece_of(j.as_str())
                    && !small_pieces[..count].contains(&p)
                {
                    small_pieces[count] = p;
                    count += 1;
                }
            }
            if count > 0
                && large.iter().any(|j| {
                    piece_of(j.as_str()).is_some_and(|p| small_pieces[..count].contains(&p))
                })
            {
                return true;
            }
        } else {
            let small_pieces: HashSet<usize> =
                small.iter().filter_map(|j| piece_of(j.as_str())).collect();
            if !small_pieces.is_empty()
                && large
                    .iter()
                    .any(|j| piece_of(j.as_str()).is_some_and(|p| small_pieces.contains(&p)))
            {
                return true;
            }
        }
    }
    // Two perpendicular runs on a rail's layer that end at pins of the same
    // rail from opposite sides stay on opposite sides of the rail outside it,
    // with the rail's metal joining them and covering any gap between them.
    if let (Some(a_entries), Some(b_entries)) = (rail_sides.get(&a.owner), rail_sides.get(&b.owner))
        && a_entries.iter().any(|ae| {
            ae.layer == a.layer
                && b_entries
                    .iter()
                    .any(|be| be.source == ae.source && be.layer == b.layer && be.side != ae.side)
        })
    {
        return true;
    }
    // A via's pad that a rail holds within it adds no metal to the rail, so
    // it needs no space from what else of its net touches the rail on that
    // layer.
    !held.is_empty()
        && [(a, b), (b, a)].into_iter().any(|(f, g)| {
            held.get(&f.owner).is_some_and(|hs| {
                hs.iter().any(|(source, layer)| {
                    layer == &f.layer && has_joined_source(&g.joins, sources, source)
                })
            })
        })
}

/// The pairs of shapes that the separation proof keeps apart, in the
/// order that it is asked them in, by their places (`facing`): of `first`
/// alone, each with those after it, as `itertools.combinations` pairs them;
/// or, given `second`, each of `first` with each of `second`. Only those on
/// one layer, or on two that the rules keep a space between, a MIM top
/// plate's from a cut on its plate cut's GDS layer too
/// (`spacing::shapes_space`), which is asked once of each two layers, in
/// the order of the first shape of the second on its layer, so that a
/// refusal is the one that asking it of each shape met first: the shapes
/// drawn before the routing, of a layout that places blocks, are many, on
/// few layers.
pub fn facing(
    tech: &Tech,
    first: &[Footprint],
    second: Option<&[Footprint]>,
) -> Result<Vec<(usize, usize)>, tech::Error> {
    let others = second.unwrap_or(first);
    let mut layers: BTreeSet<&str> = BTreeSet::new();
    layers.extend(first.iter().map(|f| f.layer.as_str()));
    layers.extend(others.iter().map(|f| f.layer.as_str()));
    let layered = ByLayer::of(others);
    let mut facing: HashMap<&str, Vec<usize>> = HashMap::new();
    for layer in layers {
        let mut kept = Vec::new();
        for (l, &other) in layered.names.iter().enumerate() {
            let faces = other == layer || {
                #[cfg(test)]
                declared_tests::count(|c| c.spaces_between += 1);
                spacing::shapes_space(tech, layer, other)? != 0
            };
            if faces {
                kept.push(l);
            }
        }
        facing.insert(layer, layered.on(&kept).into_owned());
    }
    let mut pairs = Vec::new();
    for (i, a) in first.iter().enumerate() {
        let found = &facing[a.layer.as_str()];
        let start = if second.is_none() {
            found.partition_point(|&j| j <= i)
        } else {
            0
        };
        pairs.extend(found[start..].iter().map(|&j| (i, j)));
    }
    Ok(pairs)
}

/// What the separation proof lacks of two shapes, with what it says of
/// them (`(Lack, Lacking)`).
pub type Lacked = (Lack, Lacking);

/// Why the separation proof couldn't be made: a value of the request's past
/// the 64 bits in which the rules take a width, or the 32 bits in which the
/// decks take a coordinate, the lowering's refusal in its words (a
/// `LayoutError`); the metric's failure, as a bound that its solve couldn't
/// find; or the rules'.
#[derive(Clone, Debug, PartialEq)]
pub enum Failed {
    Layout(String),
    Metric(metric::Error),
    Rules(tech::Error),
}

impl From<metric::Error> for Failed {
    fn from(error: metric::Error) -> Failed {
        Failed::Metric(error)
    }
}

impl From<tech::Error> for Failed {
    fn from(error: tech::Error) -> Failed {
        Failed::Rules(error)
    }
}

impl From<placing::Wider> for Failed {
    fn from(error: placing::Wider) -> Failed {
        match error {
            placing::Wider::Layout(text) => Failed::Layout(text),
            placing::Wider::Rules(error) => Failed::Rules(error),
        }
    }
}

/// A shape as the solve placed it (`at`): the footprint drawn at the solve's
/// coordinates, or the words of its refusal past 64 bits
/// (`Footprint::shape`).
pub type At<'a> = &'a dyn Fn(&Footprint) -> Result<Shape, String>;

/// Whether the separation proof takes two shapes as one conductor
/// (`one_conductor`, with what the fills found it to read).
pub type One<'a> = &'a dyn Fn(&Footprint, &Footprint) -> bool;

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
    object_joints_with_sites(graph, terminals, None, base_shapes, objects)
}

/// Like [`object_joints`], using exact checked-site regions from `pin_sites`
/// rather than terminal bounding boxes.
pub fn object_joints_with_sites(
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    pin_sites: Option<&Ordered<String, lowered_rows::SiteInfo>>,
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
    let (of_pin, of_object) = pin_pieces_with_sites(terminals, pin_sites, base_shapes, &shapes);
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

/// Whether `a` and `b` are layers of one GDS layer, which the decks can't
/// tell apart, as sky130A's via3 and a top plate's cut, `capm_via`; never
/// where the descriptor gives either none.
pub fn same_gds(tech: &Tech, a: &str, b: &str) -> bool {
    let gds = |name: &str| {
        tech.pdk()
            .layout
            .layers
            .iter()
            .find(|l| l.name == name)
            .and_then(|l| l.gds.as_option())
            .map(|g| (g.layer, g.datatype))
    };
    gds(a).is_some() && gds(a) == gds(b)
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

/// Whether two shapes, the first at `r`, the second at `s`, stand `gap`
/// apart, which the proof finds by its differences and the drawing by the
/// rectangles as drawn ([`declared`]).
pub type Apart<'a> =
    dyn FnMut(&Footprint, &Footprint, i64, &Rect, &Rect) -> Result<bool, Failed> + 'a;

/// Footprints by layer (`ByLayer`): each layer that one of them is on, in
/// the order of the first on it (`names`), the place of each footprint's
/// layer there (`of`), and the footprints on each, by their places in turn
/// (`on`). A reading of objects or of the shapes drawn before the routing
/// against the routing's shapes reads only those on the layers that it asks
/// of, in their order, where most ask of few.
pub struct ByLayer<'a> {
    pub names: Vec<&'a str>,
    pub of: Vec<usize>,
    each: Vec<Vec<usize>>,
}

impl<'a> ByLayer<'a> {
    /// `footprints` by layer.
    pub fn of(footprints: &'a [Footprint]) -> ByLayer<'a> {
        let mut places: HashMap<&str, usize> = HashMap::new();
        let mut layered = ByLayer {
            names: Vec::new(),
            of: Vec::with_capacity(footprints.len()),
            each: Vec::new(),
        };
        for (i, f) in footprints.iter().enumerate() {
            let l = *places.entry(f.layer.as_str()).or_insert_with(|| {
                layered.names.push(&f.layer);
                layered.each.push(Vec::new());
                layered.names.len() - 1
            });
            layered.of.push(l);
            layered.each[l].push(i);
        }
        layered
    }

    /// The places of the footprints on the layers at `layers`, each layer
    /// given once, in the footprints' order.
    pub fn on(&self, layers: &[usize]) -> std::borrow::Cow<'_, [usize]> {
        match layers {
            [] => std::borrow::Cow::Borrowed(&[]),
            [l] => std::borrow::Cow::Borrowed(&self.each[*l]),
            _ => {
                let mut on: Vec<usize> = layers
                    .iter()
                    .flat_map(|&l| self.each[l].iter().copied())
                    .collect();
                on.sort_unstable();
                std::borrow::Cow::Owned(on)
            }
        }
    }
}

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
                declared_tests::count(|c| c.spaces += 1);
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
            declared_tests::count(|c| c.objects += 1);
            let Some(space) = spaces[layered.of[i]].from(&a.net) else {
                continue;
            };
            if space <= 0 || a.owner == *name {
                continue;
            }
            let b = held[layered.of[i]].get_or_init(|| {
                #[cfg(test)]
                declared_tests::count(|c| c.held += 1);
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
                declared_tests::count(|c| c.lists += 1);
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
                declared_tests::count(|c| c.crossing += 1);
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
            declared_tests::count(|c| c.aliased += 1);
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

/// What the proof lacks where a net's merged metal on a conductor, its
/// routed shapes, the fills among them, and those drawn before the routing
/// (`base`, each its holder's), meets itself corner to corner nearer than
/// the layer's space outside it or its least width inside it, as the decks
/// find it (the crate `cornered`), at a corner of a routed shape: a lack of
/// the two shapes whose corners meet there, a fill's naming its objects, at
/// the point that the solve chose. Refused, net by net, by layer and then
/// net in sorted order, where the layer's width or space passes the 32
/// bits in which the decks take a distance, or a rectangle grown by the
/// larger of them, and by a nm at least, the 32 bits in which they take a
/// coordinate, where KLayout's checks would raise, give a wrong answer or
/// not return (decisions/routing.md, "The lowering's requests and
/// its results, ... are messages ...").
fn corners(
    tech: &Tech,
    footprints: &[Footprint],
    base: &[Footprint],
    at: At,
) -> Result<Vec<Lacked>, Failed> {
    let routed = footprints.len();
    let all: Vec<&Footprint> = footprints.iter().chain(base).collect();
    let mut by: BTreeMap<(&str, &str), Vec<(usize, Rect)>> = BTreeMap::new();
    for (k, f) in all.iter().enumerate() {
        if !f.net.is_empty() && tech.is_conductor(&f.layer) {
            by.entry((f.layer.as_str(), f.net.as_str()))
                .or_default()
                .push((k, at(f).map_err(Failed::Layout)?.rect));
        }
    }
    let mut lacks = Vec::new();
    for (&(layer, net), shapes) in &by {
        if !shapes.iter().any(|&(k, _)| k < routed) {
            continue;
        }
        let (space, least) = (tech.space(layer, None)?, tech.width(layer)?);
        // KLayout, which the decks run, takes a distance in 32 bits
        // unsigned and coordinates in 32 bits, as GDSII does. Its checks
        // reach past each box, a space check by its space, a width check by
        // up to its width and by a nm at least, where its answers are wrong
        // or never come once they pass 32 bits.
        for (what, figure) in [("width", least), ("space", space)] {
            if u32::try_from(figure).is_err() {
                return Err(Failed::Layout(format!(
                    "{layer} ({net}): its least {what}, {figure} nm, past the 32 bits in which \
                     the decks take a distance"
                )));
            }
        }
        let reach = i128::from(least.max(space).max(1));
        let within = |r: &Rect| {
            let low = i128::from(r.x0.min(r.y0)) - reach;
            let high = i128::from(r.x1.max(r.y1)) + reach;
            low >= i128::from(i32::MIN) && high <= i128::from(i32::MAX)
        };
        if let Some((_, r)) = shapes.iter().find(|(_, r)| !within(r)) {
            return Err(Failed::Layout(format!(
                "{layer} ({net}): {r}, with the rules' {reach} nm around it, past the 32 bits in \
                 which the decks take a coordinate"
            )));
        }
        let rects: Vec<Rect> = shapes.iter().map(|&(_, r)| r).collect();
        for meeting in cornered::cornered(&rects, least, space) {
            let ends = [meeting.first, meeting.second].map(|point| {
                let mut on: Vec<usize> = shapes
                    .iter()
                    .filter(|(_, r)| on_boundary(point, r))
                    .map(|&(k, _)| k)
                    .collect();
                // The routed shapes first, each kind in its order (a
                // stable sort): the lack names the first.
                on.sort_by_key(|&k| k >= routed);
                on
            });
            if ends.iter().any(Vec::is_empty) || !ends.iter().flatten().any(|&k| k < routed) {
                continue;
            }
            let (a, mut b) = (ends[0][0], ends[1][0]);
            if a == b {
                // The metal touches itself at a corner of one shape: the
                // other shape there.
                match ends[1].iter().find(|&&k| k != a) {
                    Some(&other) => b = other,
                    None => continue,
                }
            }
            let corner = Corner {
                first: all[a].owner.clone(),
                second: all[b].owner.clone(),
                layer: layer.into(),
                net: net.into(),
                distance: i64::try_from(placing::rounded_root(squared(
                    meeting.first,
                    meeting.second,
                )))
                .expect("a meeting nearer than the rules' 32-bit distances"),
                kind: match meeting.kind {
                    cornered::Kind::Width => CornerKind::Width,
                    cornered::Kind::Space => CornerKind::Space,
                },
                figure: match meeting.kind {
                    cornered::Kind::Width => least,
                    cornered::Kind::Space => space,
                },
            };
            lacks.extend(lacked(all[a], all[b], Lacking::Corner(corner)));
        }
    }
    Ok(lacks)
}

/// The square of the distance between points `a` and `b`, exact: the
/// corners that a meeting of a net's metal with itself stands between.
fn squared(a: (i64, i64), b: (i64, i64)) -> u128 {
    let dx = (i128::from(a.0) - i128::from(b.0)).unsigned_abs();
    let dy = (i128::from(a.1) - i128::from(b.1)).unsigned_abs();
    dx * dx + dy * dy
}

/// Whether `point` is on `r`'s edge.
fn on_boundary(point: (i64, i64), r: &Rect) -> bool {
    let (x, y) = point;
    let inside = r.x0 <= x && x <= r.x1 && r.y0 <= y && y <= r.y1;
    inside && (x == r.x0 || x == r.x1 || y == r.y0 || y == r.y1)
}

/// Each net's metal on each layer as the solve placed it, the routing's
/// footprints, fills among them, and the shapes drawn before the routing,
/// which `unfilled` reads only where two shapes of one conductor face each
/// other across a gap, and so gathers once, at the first.
struct Metal<'a> {
    footprints: &'a [Footprint],
    base_shapes: &'a [Shape],
    at: At<'a>,
    by: OnceCell<HashMap<(String, String), Vec<Rect>>>,
}

impl<'a> Metal<'a> {
    fn new(footprints: &'a [Footprint], base_shapes: &'a [Shape], at: At<'a>) -> Metal<'a> {
        Metal {
            footprints,
            base_shapes,
            at,
            by: OnceCell::new(),
        }
    }

    /// The net's metal on `layer` that overlaps `strip`; refused where a
    /// footprint, the first time, passes 64 bits (`Footprint::shape`).
    fn near(&self, layer: &str, net: &str, strip: &Rect) -> Result<Vec<Rect>, Failed> {
        if self.by.get().is_none() {
            let mut by: HashMap<(String, String), Vec<Rect>> = HashMap::new();
            let drawn: Vec<Shape> = self
                .footprints
                .iter()
                .map(|f| (self.at)(f))
                .collect::<Result<_, _>>()
                .map_err(Failed::Layout)?;
            for shape in drawn.into_iter().chain(self.base_shapes.iter().cloned()) {
                by.entry((shape.layer.clone(), shape.net.clone()))
                    .or_default()
                    .push(shape.rect);
            }
            let _ = self.by.set(by);
        }
        let by = self.by.get().expect("set above");
        Ok(by
            .get(&(layer.to_string(), net.to_string()))
            .map(|rects| {
                rects
                    .iter()
                    .filter(|r| r.overlaps(strip))
                    .copied()
                    .collect()
            })
            .unwrap_or_default())
    }
}

/// Nothing, if `a` and `b`, which the proof takes as one conductor, leave
/// no gap between them that the fills don't close; else what it lacks,
/// with what it says of them: where the solve put them, on a conductor,
/// they face each other along x or y across a gap under the layer's space,
/// or the wide metal's, which the net's metal, routed, the fills among it,
/// or drawn before the routing (`metal`), doesn't cover. A width past the
/// 64 bits in which the rules take it is refused before they take it;
/// their common extent across the gap is exact past 64 bits too
/// (`placing::facing_gap`), and narrowed only where it is under the
/// layer's least width, which 64 bits hold.
fn unfilled(
    tech: &Tech,
    a: &Footprint,
    b: &Footprint,
    at: At,
    metal: &Metal,
) -> Result<Vec<Lacked>, Failed> {
    let layer = &a.layer;
    if *layer != b.layer || a.net != b.net || !tech.is_conductor(layer) {
        return Ok(Vec::new());
    }
    let (r, s) = (
        at(a).map_err(Failed::Layout)?.rect,
        at(b).map_err(Failed::Layout)?.rect,
    );
    let what = |f: &Footprint, rect: &Rect| {
        #[cfg(test)]
        declared_tests::count(|c| c.labels += 1);
        format!(
            "the proof of {} and {}: {}'s {} {rect}",
            a.owner, b.owner, f.owner, f.layer
        )
    };
    let space = tech
        .space(layer, None)?
        .max(placing::wide_space_of(
            tech,
            layer,
            placing::narrowest(&r),
            || what(a, &r),
        )?)
        .max(placing::wide_space_of(
            tech,
            layer,
            placing::narrowest(&s),
            || what(b, &s),
        )?);
    let Some(found) = placing::facing_gap(&r, &s, space) else {
        return Ok(Vec::new());
    };
    let near = metal.near(layer, &a.net, &found.strip)?;
    if covered(&found.strip, near.into_iter().map(Ok::<Rect, Infallible>))
        .unwrap_or_else(|e| match e {})
    {
        return Ok(Vec::new());
    }
    let least = tech.width(layer)?;
    let unfilled = Unfilled {
        first: a.object().to_string(),
        first_net: a.net.clone(),
        second: b.object().to_string(),
        second_net: b.net.clone(),
        layer: layer.clone(),
        gap: found.gap,
        space,
        fill: (!a.of.is_empty() && !a.is_cover()) || (!b.of.is_empty() && !b.is_cover()),
        across: (found.across < i128::from(least))
            .then(|| i64::try_from(found.across).expect("an extent under a 64-bit width")),
        least,
    };
    Ok(lacked(a, b, Lacking::Unfilled(unfilled)))
}

/// What the proof lacks of `a` and `b`, with `lacking`, what it says of
/// them: a fill's lack is its objects', whose shapes it joins
/// (`Footprint.of`), as it stands within what they span.
fn lacked(a: &Footprint, b: &Footprint, lacking: Lacking) -> Vec<Lacked> {
    let of = |f: &Footprint| {
        if f.of.is_empty() {
            vec![f.owner.clone()]
        } else {
            f.of.clone()
        }
    };
    let fill = |f: &Footprint| {
        if f.of.is_empty() || f.is_cover() {
            String::new()
        } else {
            f.owner.clone()
        }
    };
    let mut found = Vec::new();
    for first in of(a) {
        for second in of(b) {
            let lack = Lack {
                first: first.clone(),
                first_layer: a.layer.clone(),
                second,
                second_layer: b.layer.clone(),
                first_fill: fill(a),
                second_fill: fill(b),
                // Whether their objects are a pair ruled out is the
                // assembly's to say, which knows the pairs.
                ruled_out: false,
                unseparated: matches!(lacking, Lacking::Unseparated(_)),
            };
            found.push((lack, lacking.clone()));
        }
    }
    found
}

/// What `check_separation` reads beyond its two shapes: the spacings that
/// the statements ask (`spaced`), none for none; the space that a MIM
/// capacitor's bottom plate keeps from the first, of another net, or of
/// its own where the decks measure the plate as drawn (`plate`); whether the
/// second is a top plate's projection, which the first may only enclose
/// (`edge`); the arrays' rule (`clustered`); and whether the second is
/// drawn before the routing (`drawn_before`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Separation<'a> {
    pub spaced: Option<&'a Asked>,
    pub plate: i64,
    pub edge: bool,
    pub clustered: Option<&'a Clusters>,
    pub drawn_before: bool,
}

/// Lazy per-layer cache for `spacing::shapes_space` and `tech.is_conductor`
/// inside [`lacks`], preserving first-error order by querying `tech` on demand.
struct LayerSpaceCache<'a> {
    tech: &'a Tech,
    ids: HashMap<String, usize>,
    names: Vec<String>,
    conductor: Vec<bool>,
    spaces: HashMap<(usize, usize), i64>,
}

impl<'a> LayerSpaceCache<'a> {
    fn new(tech: &'a Tech) -> Self {
        LayerSpaceCache {
            tech,
            ids: HashMap::new(),
            names: Vec::new(),
            conductor: Vec::new(),
            spaces: HashMap::new(),
        }
    }

    fn id(&mut self, layer: &str) -> usize {
        if let Some(&id) = self.ids.get(layer) {
            return id;
        }
        let id = self.names.len();
        self.names.push(layer.to_string());
        self.conductor.push(self.tech.is_conductor(layer));
        self.ids.insert(layer.to_string(), id);
        id
    }

    #[inline]
    fn is_conductor(&self, id: usize) -> bool {
        self.conductor[id]
    }

    #[inline]
    fn shapes_space(&mut self, a: usize, b: usize) -> Result<i64, tech::Error> {
        let key = if a <= b { (a, b) } else { (b, a) };
        if let Some(&space) = self.spaces.get(&key) {
            return Ok(space);
        }
        let space = spacing::shapes_space(self.tech, &self.names[a], &self.names[b])?;
        self.spaces.insert(key, space);
        Ok(space)
    }
}

/// Evaluates `at(f)` once into `cell`, returning its rectangle.
#[inline]
fn rect_once(cell: &OnceCell<Rect>, f: &Footprint, at: At) -> Result<Rect, Failed> {
    if let Some(&rect) = cell.get() {
        return Ok(rect);
    }
    let rect = at(f).map_err(Failed::Layout)?.rect;
    Ok(*cell.get_or_init(|| rect))
}

/// Evaluates `tech.wide_space` once into `cell` when `narrowest(rect)` fits in
/// 64 bits; falls back to `placing::wide_space_of` with the pair's refusal
/// message when it exceeds 64 bits.
#[inline]
fn wide_space_once(
    cell: &OnceCell<Option<i64>>,
    tech: &Tech,
    f: &Footprint,
    rect: &Rect,
    what: impl FnOnce() -> String,
) -> Result<i64, Failed> {
    if let Some(cached) = cell.get() {
        return match *cached {
            Some(space) => Ok(space),
            None => Ok(placing::wide_space_of(
                tech,
                &f.layer,
                placing::narrowest(rect),
                what,
            )?),
        };
    }
    let width = placing::narrowest(rect);
    let Ok(taken) = i64::try_from(width) else {
        let _ = cell.set(None);
        return Ok(placing::wide_space_of(tech, &f.layer, width, what)?);
    };
    let space = tech.wide_space(&f.layer, taken)?;
    let _ = cell.set(Some(space));
    Ok(space)
}

#[allow(clippy::too_many_arguments)]
fn check_separation_cached<S: Solver + Clone>(
    tech: &Tech,
    constraints: &mut Constraints<S>,
    a: &Footprint,
    b: &Footprint,
    la: usize,
    lb: usize,
    cell_a: &OnceCell<Rect>,
    cell_b: &OnceCell<Rect>,
    wide_a: &OnceCell<Option<i64>>,
    wide_b: &OnceCell<Option<i64>>,
    layer_spaces: &mut LayerSpaceCache<'_>,
    clustered_idx: Option<&ClustersIndex<'_>>,
    at: At,
    given: &Separation,
) -> Result<Vec<Lacked>, Failed> {
    let mut gap = layer_spaces.shapes_space(la, lb)?;
    if la != lb && gap == 0 {
        return Ok(Vec::new());
    }
    let (r, s) = (rect_once(cell_a, a, at)?, rect_once(cell_b, b, at)?);
    let edge = given.edge;
    if edge && r.contains(&s) {
        let mut enclosed = true;
        for (low, high) in [
            (&b.x0, &a.x0),
            (&a.x1, &b.x1),
            (&b.y0, &a.y0),
            (&a.y1, &b.y1),
        ] {
            if !proven(constraints, low, high, 0, true)? {
                enclosed = false;
                break;
            }
        }
        if enclosed {
            return Ok(Vec::new());
        }
    }
    if edge {
        gap = 0;
    } else if la == lb && layer_spaces.is_conductor(la) {
        let what = |f: &Footprint, rect: &Rect| {
            #[cfg(test)]
            declared_tests::count(|c| c.labels += 1);
            format!(
                "the proof of {} and {}: {}'s {} {rect}",
                a.owner, b.owner, f.owner, f.layer
            )
        };
        gap = gap
            .max(wide_space_once(wide_a, tech, a, &r, || what(a, &r))?)
            .max(wide_space_once(wide_b, tech, b, &s, || what(b, &s))?);
    }
    let mut by = By::None;
    let mut shown = 0;
    if edge {
        by = By::TopPlate;
    }
    if given.plate > gap {
        gap = given.plate;
        (by, shown) = (By::BottomPlate, given.plate);
    }
    if !edge && let Some(spaced) = given.spaced {
        let dist = spacings::least_distance(spaced, a, b);
        if dist > gap {
            gap = dist;
            (by, shown) = (By::Spacing, dist);
        }
    }
    let array = match clustered_idx {
        Some(idx) if !edge => {
            if given.drawn_before {
                idx.before_gap(a, b, None)
            } else {
                idx.gap(a, b, None)
            }
        }
        _ => 0,
    };
    let array = i64::try_from(array).expect("an arrays' gap held in 64 bits");
    if array > gap {
        gap = array;
        (by, shown) = (By::Array, array);
    }
    if separated(constraints, a, b, gap.into(), Some((&r, &s)))? {
        return Ok(Vec::new());
    }
    let statement = match by {
        By::BottomPlate if a.net == b.net => "whatever the net".to_string(),
        By::Spacing => given
            .spaced
            .and_then(|spaced| spacings::least(spaced, a, b))
            .map_or_else(String::new, |l| l.by),
        _ => String::new(),
    };
    let unseparated = Unseparated {
        first: a.object().to_string(),
        first_layer: a.layer.clone(),
        first_net: a.net.clone(),
        second: b.object().to_string(),
        second_layer: b.layer.clone(),
        second_net: b.net.clone(),
        by,
        gap: shown,
        statement,
        one_net: a.net == b.net && !edge,
    };
    Ok(lacked(a, b, Lacking::Unseparated(unseparated)))
}

/// Nothing, if the proof keeps `a` and `b` apart, by the rules or, for two
/// nets that a spacing keeps apart on their layer, by its distance, or,
/// for two vias' cuts that the arrays' rule holds apart, by its gap, or a
/// via's cut and a cut drawn before the routing the gap that it gives
/// them, or, where `b` is a MIM capacitor's bottom plate, by the plate's
/// space (`Separation.plate`); or by enclosure of a top plate where `b` is its
/// projection; else what it lacks, with what it says of them. The proof is
/// sought only on the sides on which the two are that far apart where the
/// solve put them (`at`, `separated`), as decisions/routing.md,
/// "A clearance proof is sought only where ...", says. A width past the 64
/// bits in which the rules take it is refused before they take it.
pub fn check_separation<S: Solver + Clone>(
    tech: &Tech,
    constraints: &mut Constraints<S>,
    a: &Footprint,
    b: &Footprint,
    at: At,
    given: &Separation,
) -> Result<Vec<Lacked>, Failed> {
    let mut gap = spacing::shapes_space(tech, &a.layer, &b.layer)?;
    if a.layer != b.layer && gap == 0 {
        return Ok(Vec::new());
    }
    let (r, s) = (
        at(a).map_err(Failed::Layout)?.rect,
        at(b).map_err(Failed::Layout)?.rect,
    );
    let edge = given.edge;
    if edge && r.contains(&s) {
        let mut enclosed = true;
        for (low, high) in [
            (&b.x0, &a.x0),
            (&a.x1, &b.x1),
            (&b.y0, &a.y0),
            (&a.y1, &b.y1),
        ] {
            if !proven(constraints, low, high, 0, true)? {
                enclosed = false;
                break;
            }
        }
        if enclosed {
            return Ok(Vec::new());
        }
    }
    if edge {
        gap = 0;
    } else if a.layer == b.layer && tech.is_conductor(&a.layer) {
        let what = |f: &Footprint, rect: &Rect| {
            #[cfg(test)]
            declared_tests::count(|c| c.labels += 1);
            format!(
                "the proof of {} and {}: {}'s {} {rect}",
                a.owner, b.owner, f.owner, f.layer
            )
        };
        gap = gap
            .max(placing::wide_space_of(
                tech,
                &a.layer,
                placing::narrowest(&r),
                || what(a, &r),
            )?)
            .max(placing::wide_space_of(
                tech,
                &b.layer,
                placing::narrowest(&s),
                || what(b, &s),
            )?);
    }
    // What the gap that the proof needs is of, which its lack says.
    let mut by = By::None;
    let mut shown = 0;
    if edge {
        by = By::TopPlate;
    }
    if given.plate > gap {
        gap = given.plate;
        (by, shown) = (By::BottomPlate, given.plate);
    }
    if !edge && let Some(spaced) = given.spaced {
        let dist = spacings::least_distance(spaced, a, b);
        if dist > gap {
            gap = dist;
            (by, shown) = (By::Spacing, dist);
        }
    }
    let none = BTreeSet::new();
    let array = match given.clustered {
        Some(clustered) if !edge => {
            if given.drawn_before {
                clustered.before_gap(a, b, &none)
            } else {
                clustered.gap(a, b, &none)
            }
        }
        _ => 0,
    };
    // A pass refuses its selection's gap past 64 bits before it draws and
    // proves (`array_rule::gaps_held`), and a drawing's decision holds it
    // in 64.
    let array = i64::try_from(array).expect("an arrays' gap held in 64 bits");
    if array > gap {
        gap = array;
        (by, shown) = (By::Array, array);
    }
    if separated(constraints, a, b, gap.into(), Some((&r, &s)))? {
        return Ok(Vec::new());
    }
    let statement = match by {
        // Of the plate's own net, the plate as the decks measure it drawn,
        // which they hold from every net's metal that doesn't touch it.
        By::BottomPlate if a.net == b.net => "whatever the net".to_string(),
        By::Spacing => given
            .spaced
            .and_then(|spaced| spacings::least(spaced, a, b))
            .map_or_else(String::new, |l| l.by),
        _ => String::new(),
    };
    let unseparated = Unseparated {
        first: a.object().to_string(),
        first_layer: a.layer.clone(),
        first_net: a.net.clone(),
        second: b.object().to_string(),
        second_layer: b.layer.clone(),
        second_net: b.net.clone(),
        by,
        gap: shown,
        statement,
        one_net: a.net == b.net && !edge,
    };
    Ok(lacked(a, b, Lacking::Unseparated(unseparated)))
}

/// A Fault's text, the lowering's own, where the connections by one cut
/// that `drawn` makes aren't those that its solve counted, but at the vias
/// that a statement of single cuts names (`stated`) or on its nets
/// (`check_single_cuts`): one of a via's that is none of `targets`, whose
/// cuts the solve chose, and so went unchosen; one at a via whose room the
/// solve chose two cuts for; or none at a cut of a via's of `targets` whose
/// room it chose one cut for, which it counted; each via's room as the
/// drawing reports it (`Choices::ways`). `request` is the one that `drawn`
/// drew on, whose shapes stand where it drew.
pub fn check_single_cuts(
    request: &Request,
    tech: &Tech,
    drawn: &Drawn,
    nodes: &Ordered<String, Node>,
    targets: &Ordered<String, BTreeSet<String>>,
    stated: &BTreeSet<String>,
) -> Result<(), String> {
    let found = targets_drawn(
        tech,
        &request.placed.shapes,
        &drawn.shapes,
        nodes,
        &statements::single_nets(&request.stated),
    );
    let chosen = drawn.choices.ways();
    let joined = |cuts: &BTreeSet<String>| {
        let names: Vec<&str> = cuts.iter().map(String::as_str).collect();
        names.join(", ")
    };
    let mut wrong: Vec<String> = found
        .iter()
        .filter(|(v, _)| !targets.contains_key(v.as_str()) && !stated.contains(v.as_str()))
        .map(|(v, cuts)| {
            format!(
                "{v} ({}), which the single-cut pass didn't give",
                joined(cuts)
            )
        })
        .collect();
    wrong.sort();
    let mut sorted: Vec<(&String, &BTreeSet<String>)> = targets.iter().collect();
    sorted.sort();
    let none = BTreeSet::new();
    for (v, cuts) in sorted {
        let one = chosen.get(v.as_str()).is_none_or(|way| *way == Way::One);
        let counted = if one { cuts } else { &none };
        let drew = found.get(v.as_str()).unwrap_or(&none);
        if drew.difference(counted).next().is_some() {
            let or_none = |cuts: &BTreeSet<String>| {
                if cuts.is_empty() {
                    "none".to_string()
                } else {
                    joined(cuts)
                }
            };
            wrong.push(format!(
                "{v}: the solve counted {} by one cut, the drawing makes {}",
                or_none(counted),
                or_none(drew)
            ));
        }
    }
    if wrong.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{}: the connections by one cut that the lowering drew aren't those that its solve \
         counted, a fault of the lowering: {}",
        request.circuit.name,
        wrong.join("; ")
    ))
}

/// The vias whose cut, of a cut layer, a connection has alone in a
/// lowering's drawing (`routed`, each shape with its owner), with what was
/// drawn before it (`base`), by name, each with those cut layers, but on
/// the nets of `single`. A connection is read as the redundant cuts' check
/// reads one (`cut_connections::connections`).
fn targets_drawn(
    tech: &Tech,
    base: &[Shape],
    routed: &[(String, Shape)],
    nodes: &Ordered<String, Node>,
    single: &BTreeSet<String>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut by_layer: Ordered<String, Vec<&Shape>> = Ordered::new();
    for shape in base.iter().chain(routed.iter().map(|(_, s)| s)) {
        by_layer
            .setdefault(shape.layer.clone(), Vec::new)
            .push(shape);
    }
    // Of two vias' cuts at one place, the later's owner.
    let mut owners: HashMap<(&str, Rect), &str> = HashMap::new();
    for (owner, shape) in routed {
        if matches!(
            nodes.get(owner.as_str()).and_then(|n| n.kind.as_ref()),
            Some(Kind::Via(_))
        ) {
            owners.insert((shape.layer.as_str(), shape.rect), owner);
        }
    }
    let of = |layer: &str| -> Vec<&Shape> { by_layer.get(layer).cloned().unwrap_or_default() };
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for cut in &tech.pdk().layout.cuts {
        let drawn = of(&cut.name);
        if !drawn
            .iter()
            .any(|s| owners.contains_key(&(s.layer.as_str(), s.rect)))
        {
            continue;
        }
        // Each layer below once, at its first place in the cut's list.
        let mut below: Vec<&str> = Vec::new();
        for layer in &cut.below {
            if !below.contains(&layer.as_str()) {
                below.push(layer);
            }
        }
        let lows: Vec<(&str, Vec<(Rect, &str)>)> = below
            .iter()
            .map(|&layer| {
                let shapes = of(layer).iter().map(|s| (s.rect, s.net.as_str())).collect();
                (layer, shapes)
            })
            .collect();
        let lows: Vec<(&str, &[(Rect, &str)])> = lows
            .iter()
            .map(|(layer, shapes)| (*layer, shapes.as_slice()))
            .collect();
        let highs: Vec<(Rect, &str)> = of(&cut.above)
            .iter()
            .map(|s| (s.rect, s.net.as_str()))
            .collect();
        let rects: Vec<Rect> = drawn.iter().map(|s| s.rect).collect();
        for (_, members) in cut_connections::connections(&rects, &lows, &highs) {
            let [member] = members[..] else {
                continue;
            };
            let shape = drawn[member];
            let Some(via) = owners.get(&(shape.layer.as_str(), shape.rect)) else {
                continue;
            };
            if single.contains(&shape.net) {
                continue;
            }
            found
                .entry(via.to_string())
                .or_default()
                .insert(cut.name.clone());
        }
    }
    found
}

#[cfg(test)]
#[path = "proofs_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "proofs_declared_tests.rs"]
mod declared_tests;
