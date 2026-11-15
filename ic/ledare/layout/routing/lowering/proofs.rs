//! The lowering's proofs, in Rust (proposals/lowering_in_rust.md, steps 6
//! and 7): of proofs.py, the graph's checks against its request
//! (`checked`), which the reading reads, each refusal in the Python's
//! words and the first that it meets; and whether the relations prove two
//! shapes apart (`proven`, `separated`), which the accesses' bounds read;
//! and the joints of each shape drawn before the routing (`native_joints`),
//! which the assembly finds once; what the separation proof lacks, what it
//! takes as one conductor, the gaps that no fill closes and the final check
//! of the connections by one cut come with step 7. The graph is graph.proto's
//! messages; its mappings keep their order of insertion, as the Python's
//! dicts do (`exact::Ordered`). A rail's height, which a segment that
//! continues it takes as its width, is exact past 64 bits, as Python's
//! ints are, until the segment carries it.

use std::collections::{BTreeSet, HashMap, HashSet};

use constraints::Constraints;
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Boundary, Graph, Junction, Node, Segment, Via};
use lowered_rows::Object;
use metric::Solver;
use placing::{Expr, Footprint};
use python_format::repr;
use request::Request;
use routing_ir::horizontal;
use shapes::Shape;
use tech::Tech;

/// Why the graph doesn't hold together against its request: the
/// lowering's refusal, in the Python's words (`LayoutError`), or the
/// rules' (`TechError`, or Python's own where the rules have no grid).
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
/// solve's metric's minimum (`Constraints.bound`). The metric's error where
/// its query raises one.
pub fn proven<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    low: &Expr,
    high: &Expr,
    gap: i64,
    metric: bool,
) -> Result<bool, metric::Error> {
    // Most proofs already follow from the cheaper difference-only closure.
    let need = high.offset - low.offset + i128::from(gap);
    let distance = constraints.distance(&high.variable, &low.variable)?;
    if distance.is_some_and(|d| d >= need) {
        return Ok(true);
    }
    if !metric {
        return Ok(false);
    }
    let distance = constraints.bound(&high.variable, &low.variable)?;
    Ok(distance.is_some_and(|d| d >= need))
}

/// Whether `constraints` prove `a` and `b` `space` apart, on one side of
/// the other (`separated`). A proof holds at every point that meets them,
/// so given their rectangles at one, `at`, as the solve chose it, only the
/// sides on which they are that far apart there are tried. Every cheap
/// proof is tried before any bound is solved for, each side in turn, left,
/// right, below and above, as the Python's `any` stops at the first.
pub fn separated<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &Footprint,
    b: &Footprint,
    space: i64,
    at: Option<(&Rect, &Rect)>,
) -> Result<bool, metric::Error> {
    let mut directions = vec![
        (&b.x0, &a.x1),
        (&a.x0, &b.x1),
        (&b.y0, &a.y1),
        (&a.y0, &b.y1),
    ];
    if let Some((r, s)) = at {
        let gap = |high: i64, low: i64| i128::from(high) - i128::from(low);
        let apart = [
            gap(s.x0, r.x1),
            gap(r.x0, s.x1),
            gap(s.y0, r.y1),
            gap(r.y0, s.y1),
        ];
        directions = directions
            .into_iter()
            .zip(apart)
            .filter(|&(_, by)| by >= i128::from(space))
            .map(|(d, _)| d)
            .collect();
    }
    for metric in [false, true] {
        for &(low, high) in &directions {
            if proven(constraints, low, high, space, metric)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// A graph as `checked` checks it against its request (`_Checked`): the
/// graph with each segment that continues a rail as wide as the rail; the
/// names of its nodes, its segments and the objects; each node by name;
/// the pins' terminals; the metals that each node reaches; each point's
/// alias, a via at a pin or a junction being at it; the landings on
/// tracks; the segments that continue a rail, each with the rail's
/// source; the boundaries and the reaching junctions, by name; and each
/// node's net.
#[derive(Clone, Debug)]
pub struct Checked {
    pub graph: Graph,
    pub names: Vec<String>,
    pub nodes: Ordered<String, Node>,
    pub terminals: Ordered<String, Shape>,
    pub layers: HashMap<String, BTreeSet<String>>,
    pub alias: Ordered<String, String>,
    pub landings: Ordered<String, Via>,
    pub continued: Ordered<String, String>,
    pub boundaries: Ordered<String, Boundary>,
    pub reaching: Ordered<String, Junction>,
    pub nets: Ordered<String, String>,
}

/// `graph` checked against `request`, `pins` and `objects`, with their
/// layers and spaces of their own (`checked`); refused where it doesn't
/// hold together, in the Python's order: the objects' own spaces, the
/// names, the nodes, what the vias reach, the segments that continue a
/// rail, the segments, the boundaries and the reaching junctions, and the
/// nets.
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
    let (terminals, layers, mut links, alias) = nodes_checked(tech, graph, pins, &nodes)?;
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
    let (graph, continued) = continuing(request, graph, &nodes, &terminals, tech)?;
    check_segments(tech, &graph, &nodes, &layers, &mut links)?;
    let (boundaries, reaching) = ends_checked(&graph)?;
    let nets = nets(&nodes, &links, &terminals)?;
    Ok(Checked {
        graph,
        names,
        nodes,
        terminals,
        layers,
        alias,
        landings,
        continued,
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
/// (`_check_objects`).
fn check_objects(tech: &Tech, objects: &Ordered<String, Object>) -> Result<(), Error> {
    for (name, o) in objects.iter() {
        for (layer, &nm) in o.spaces.iter() {
            if (!is_metal(tech, layer) && (nm != 0 || !tech.has(layer)))
                || (!o.layers.is_empty() && !o.layers.contains(layer))
                || nm < 0
            {
                return Err(Error::Layout(format!(
                    "{name}: a space of its own is on a layer that it stands for, in \
                     nonnegative nm (positive only on metals), not {nm} on {layer}"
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
/// via at a pin or a junction being at it (`_nodes_checked`); refused for
/// a pin of no terminal, a via's layers out of order, a via at what is no
/// pin or junction, and a landing on no track.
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
                    let on_vias = [&on.first, &on.second].into_iter().all(|end| {
                        matches!(
                            nodes.get(end.as_str()).and_then(|n| n.kind.as_ref()),
                            Some(Kind::Via(_))
                        )
                    });
                    if via.at.is_some() || !on_vias {
                        return Err(Error::Layout(format!(
                            "{}: a landing stands on a track between two of its vias, at no \
                             pin or junction",
                            via.name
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
/// landing on a track of a layer that the track's ends don't reach, and a
/// node off the metals (`_check_reaches`).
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
            if let Some(on) = via.on.as_option() {
                for end in [&on.first, &on.second] {
                    if !layers[end.as_str()].contains(&via.bottom) {
                        return Err(Error::Layout(format!(
                            "{named}: lands on a track of {}, which {end} doesn't reach",
                            via.bottom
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

/// A segment's direction as the Python spells it. Panics on one that
/// graph.proto doesn't know, which the request's decoding refuses.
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
/// reach its layer; and link each segment's ends (`_check_segments`). A
/// direction that the Python's check refuses, graph.proto's decoding
/// refuses first.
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

/// The way a segment runs into a boundary on `side` (`_OUTWARD`). Panics
/// on a side that graph.proto doesn't know, which the request's decoding
/// refuses.
fn outward(side: Side) -> &'static str {
    match side {
        Side::TOP => "up",
        Side::BOTTOM => "down",
        Side::LEFT => "left",
        Side::RIGHT => "right",
        _ => panic!("a boundary of no side"),
    }
}

/// A boundary's side as the Python spells it.
fn side_word(side: Side) -> &'static str {
    match side {
        Side::TOP => "top",
        Side::BOTTOM => "bottom",
        Side::LEFT => "left",
        Side::RIGHT => "right",
        _ => panic!("a boundary of no side"),
    }
}

/// The direction in which `segment` runs to its end `node` (`_towards`).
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
/// at nothing, by name (`_ends_checked`); refused for a boundary that
/// doesn't end one segment running out to its edge, and a reaching
/// junction that ends more than one segment or has no counterpart. A side
/// that the Python's check refuses, graph.proto's decoding refuses first.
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

/// A list of strs as Python's repr writes it.
fn repr_list<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    let reprs: Vec<String> = items.into_iter().map(repr).collect();
    format!("[{}]", reprs.join(", "))
}

/// Each node's net, the one of the terminals that its component of the
/// graph's links reaches, each component's nodes sorted (`_nets`);
/// refused for a component with none, or more than one, or one of no name.
fn nets(
    nodes: &Ordered<String, Node>,
    links: &HashMap<String, BTreeSet<String>>,
    terminals: &Ordered<String, Shape>,
) -> Result<Ordered<String, String>, Error> {
    let mut nets: Ordered<String, String> = Ordered::new();
    let sorted: BTreeSet<&str> = nodes.iter().map(|(n, _)| n.as_str()).collect();
    for name in sorted {
        if nets.contains_key(name) {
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
        let found: BTreeSet<&str> = component
            .iter()
            .filter_map(|n| terminals.get(*n).map(|t| t.net.as_str()))
            .collect();
        let net = match found.iter().next() {
            Some(net) if found.len() == 1 && !net.is_empty() => net.to_string(),
            _ => {
                return Err(Error::Layout(format!(
                    "{}: graph component needs terminals on exactly one named net, got {}",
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
/// which way, how tall the rail is and its layer.
type End = (String, &'static str, i128, String);

/// `graph` with each segment that continues a tap row's rail
/// (`Segment.continues`) as wide as the rail is tall, and those segments,
/// each with the rail's source (`_continuing`): from a pin of the rail, or
/// on from the end of a segment that continues it, the same way, on the
/// rail's layer; refused where a segment continues what is no rail, across
/// it, on another layer, from no pin of one nor the end of a continuing
/// segment, or another way than that segment, where two continue it from
/// one point, where it is wide otherwise than the rail is tall, or the
/// rail an odd number of grid steps tall; and where the rail is taller
/// than a wire's width holds in its 64 bits, which no message carries.
fn continuing(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    terminals: &Ordered<String, Shape>,
    tech: &Tech,
) -> Result<(Graph, Ordered<String, String>), Error> {
    let rails: HashSet<&str> = request
        .placed
        .native_rows
        .iter()
        .flat_map(|native| &native.rows)
        .filter_map(|r| r.rail.as_ref().map(|c| c.name.as_str()))
        .collect();
    let mut found: Ordered<String, String> = Ordered::new();
    let mut widths: HashMap<String, i128> = HashMap::new();
    // Where each continuing segment ends.
    let mut ends: HashMap<String, End> = HashMap::new();
    let marked: Vec<&Segment> = graph.segments.iter().filter(|s| s.continues).collect();
    let height = |shape: &Shape| i128::from(shape.rect.y1) - i128::from(shape.rect.y0);
    for &s in &marked {
        let Some(Kind::Pin(pin)) = nodes.get(&s.start).and_then(|n| n.kind.as_ref()) else {
            continue;
        };
        let Some(rail) = terminals.get(&s.start) else {
            continue;
        };
        if !rails.contains(pin.source.as_str()) {
            return Err(Error::Layout(format!(
                "{}: continues {}, which is no tap row's rail: only a rail is continued, on \
                 to the cell's edge",
                s.name, pin.source
            )));
        }
        if !horizontal(s) {
            return Err(Error::Layout(format!(
                "{}: continues {} {}, across it: a rail is continued along it, left or right",
                s.name,
                pin.source,
                direction(s)
            )));
        }
        if s.layer != rail.layer {
            return Err(Error::Layout(format!(
                "{}: continues {}, a rail on {}, on {}: a rail is continued on its own layer",
                s.name, pin.source, rail.layer, s.layer
            )));
        }
        found.insert(s.name.clone(), pin.source.clone());
        widths.insert(s.name.clone(), height(rail));
        ends.insert(
            s.end.clone(),
            (
                pin.source.clone(),
                direction(s),
                height(rail),
                rail.layer.clone(),
            ),
        );
    }
    let mut pending: Vec<&Segment> = marked
        .iter()
        .copied()
        .filter(|s| !found.contains_key(s.name.as_str()))
        .collect();
    while let Some(&s) = pending.first() {
        let following: Vec<&Segment> = pending
            .iter()
            .copied()
            .filter(|s| ends.contains_key(&s.start))
            .collect();
        if following.is_empty() {
            return Err(Error::Layout(format!(
                "{}: continues a rail, but its start, {}, is no terminal's pin, nor the end of a \
                 segment that continues one",
                s.name, s.start
            )));
        }
        for s in following {
            let (source, way, across, layer) = ends[&s.start].clone();
            if direction(s) != way {
                return Err(Error::Layout(format!(
                    "{}: continues {source} {}, from the end of a segment that continues it \
                     {way}: a rail is continued along it, one way",
                    s.name,
                    direction(s)
                )));
            }
            if s.layer != layer {
                return Err(Error::Layout(format!(
                    "{}: continues {source}, a rail on {layer}, on {}: a rail is continued on \
                     its own layer",
                    s.name, s.layer
                )));
            }
            found.insert(s.name.clone(), source.clone());
            widths.insert(s.name.clone(), across);
            ends.insert(s.end.clone(), (source, way, across, layer));
        }
        pending.retain(|s| !found.contains_key(s.name.as_str()));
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
    let step = 2 * i128::from(tech.grid());
    let mut segments = Vec::new();
    for s in &graph.segments {
        let Some(source) = found.get(s.name.as_str()) else {
            segments.push(s.clone());
            continue;
        };
        let across = widths[&s.name];
        if s.width != 0 && i128::from(s.width) != across {
            return Err(Error::Layout(format!(
                "{}: continues {source}, which is {} um across it, but is {} um wide",
                s.name,
                um(across),
                um(i128::from(s.width))
            )));
        }
        // `wide` of the segment as wide as the rail, which is no 0: the
        // height of a rectangle that isn't empty.
        if -floor_div_wide(-across, step) * step != across {
            return Err(Error::Layout(format!(
                "{}: continues {source}, which is {} um across it, an odd number of grid \
                 steps, which a wire centred on its points can't be",
                s.name,
                um(across)
            )));
        }
        let Ok(width) = i64::try_from(across) else {
            return Err(Error::Layout(format!(
                "{}: continues {source}, which is {} um across it, past the 64 bits of a \
                 wire's width",
                s.name,
                um(across)
            )));
        };
        segments.push(Segment { width, ..s.clone() });
    }
    Ok((
        Graph {
            segments,
            ..graph.clone()
        },
        found,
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
/// its net on its layer. `footprints` are the routing's own, before any
/// fill. A shape on a cut layer, or of no net, has none. Each a set, as the
/// Python's frozensets, whose order reaches nothing. Refuses an access from
/// a pin of the routing whose landing names no node, in the words of the
/// accesses' bounds, which come after (graph_rows' `_access_lane`).
pub fn native_joints(
    tech: &Tech,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    footprints: &[Footprint],
    base_shapes: &[Shape],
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
    // Python's KeyError where a pin of the routing is no node: the
    // reading's checks hold them to the graph's.
    let alias_of = |n: &str| -> String { (*alias.get(n).expect("a node's alias")).to_string() };
    // Each access's landing, by its joint, with the pins of the accesses
    // that land there; and the landings by the pins' layer and net.
    let mut landing_pins: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut landings: HashMap<(&str, &str), BTreeSet<String>> = HashMap::new();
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
        landings
            .entry((terminal.layer.as_str(), terminal.net.as_str()))
            .or_default()
            .insert(alias_of(&access.landing));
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
            if base_shapes[i].rect.overlaps(&t.rect) {
                joints.entry(root[i]).or_default().insert(alias_of(pin));
                pin_pieces.entry(alias_of(pin)).or_default().insert(root[i]);
            }
        }
    }
    // One hop: what stands at a pin of a piece on its layer, or at the
    // landing of an access from it, joins the piece.
    let layer_of = |pin: &str| -> &str {
        // Python's KeyError where a pin has no terminal: each of these has.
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
            if let Some(more) = landings.get(&(s.layer.as_str(), s.net.as_str())) {
                found.extend(more.iter().cloned());
            }
            found
        })
        .collect())
}

/// Each of `shapes`' piece, by the index of its first shape: the shapes of
/// its net on its layer that touch it, joined in turn (`_pieces`, geometry.py's
/// `regions_by`, as `Layout.finish`'s connectivity joins them); a shape of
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

/// What [`held`] reads (`holding`): the vias at a pin of a rail or of a
/// resistor row's terminal, whatever their pads, with the rail's or the
/// terminal's source and layer; and the vias that a wire continuing a rail
/// ends at, with the rail's source, its layer and the half width within
/// which the wire covers a pad centred on its end.
#[allow(clippy::type_complexity)]
pub fn holding(
    request: &Request,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    sources: &Ordered<String, String>,
    continued: &Ordered<String, String>,
) -> (
    Ordered<String, (String, String)>,
    Ordered<String, (String, String, i64)>,
) {
    let native = request.placed.native_rows.as_ref();
    let mut rails: Ordered<String, String> = Ordered::new();
    let mut holding: Ordered<String, String> = Ordered::new();
    if let Some(native) = native {
        for r in &native.rows {
            if let Some(rail) = &r.rail {
                rails.insert(rail.name.clone(), rail.shape.layer.clone());
                holding.insert(rail.name.clone(), rail.shape.layer.clone());
            }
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
    let mut found = Ordered::new();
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
            found.insert(via.name.clone(), (source.clone(), terminal.layer.clone()));
        }
    }
    let mut covered: Ordered<String, (String, String, i64)> = Ordered::new();
    for s in &graph.segments {
        let Some(rail) = continued.get(&s.name) else {
            continue;
        };
        if rails.get(rail) != Some(&s.layer) {
            continue;
        }
        for end in [&s.start, &s.end] {
            if vias.contains(end.as_str()) && !covered.contains_key(end) {
                covered.insert(
                    end.clone(),
                    (rail.clone(), s.layer.clone(), exact::floor_div(s.width, 2)),
                );
            }
        }
    }
    (found, covered)
}

/// The vias whose pad on a tap row's rail's layer is the rail's metal,
/// wherever the via stands along it, each with the rail's source and that
/// layer (`held`): a via at a pin of the rail, and a via that a wire
/// continuing the rail ends at, whose pad that wire covers, centred on its
/// end, within its width across and the half width that it reaches past
/// its end along; so is a via at a pin of a resistor row's terminal.
/// `sources` are the graph's pins' sources.
pub fn held(
    request: &Request,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    sources: &Ordered<String, String>,
    footprints: &[Footprint],
    continued: &Ordered<String, String>,
) -> Ordered<String, (String, String)> {
    let (mut found, covered) = holding(request, graph, terminals, sources, continued);
    for (end, (source, layer, half)) in covered.iter() {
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
            found.setdefault(end.clone(), || (source.clone(), layer.clone()));
        }
    }
    found
}

/// The sources of the pins among `joins` (`{sources[j] for j in joins if
/// j in sources}`).
fn joined_sources<'a>(
    joins: &BTreeSet<String>,
    sources: &'a Ordered<String, String>,
) -> BTreeSet<&'a str> {
    joins
        .iter()
        .filter_map(|j| sources.get(j).map(String::as_str))
        .collect()
}

/// Whether the separation proof takes `a` and `b` as one conductor, and
/// so doesn't hold them apart (`one_conductor`): shapes of one object, or
/// that meet at a point of the graph (their joins); and of one net, what
/// touches a native terminal and a wire that continues it, and a via's
/// pad that a rail holds within it and what else of its net touches the
/// rail on that layer. `sources` are the graph's pins' sources, `held` the
/// vias whose pads a rail holds ([`held`]).
pub fn one_conductor(
    a: &Footprint,
    b: &Footprint,
    continued: &Ordered<String, String>,
    sources: &Ordered<String, String>,
    held: &Ordered<String, (String, String)>,
) -> bool {
    if a.owner == b.owner || a.joins.intersection(&b.joins).next().is_some() {
        return true;
    }
    if a.net != b.net {
        return false;
    }
    // What touches a native terminal is joined, through it, to a wire that
    // continues it.
    for (f, g) in [(a, b), (b, a)] {
        if let Some(rail) = continued.get(&f.owner)
            && joined_sources(&g.joins, sources).contains(rail.as_str())
        {
            return true;
        }
    }
    // A via's pad that a rail holds within it adds no metal to the rail, so
    // it needs no space from what else of its net touches the rail on that
    // layer.
    a.layer == b.layer
        && [(a, b), (b, a)].into_iter().any(|(f, g)| {
            held.get(&f.owner).is_some_and(|(source, layer)| {
                layer == &f.layer && joined_sources(&g.joins, sources).contains(source.as_str())
            })
        })
}

/// The pairs of shapes that the separation proof keeps apart, in the
/// order that it is asked them in, by their places (`facing`): of `first`
/// alone, each with those after it, as `itertools.combinations` pairs them;
/// or, given `second`, each of `first` with each of `second`. Only those on
/// one layer, or on two that the rules keep a space between.
pub fn facing(
    tech: &Tech,
    first: &[Footprint],
    second: Option<&[Footprint]>,
) -> Result<Vec<(usize, usize)>, tech::Error> {
    let others = second.unwrap_or(first);
    let mut layers: BTreeSet<&str> = BTreeSet::new();
    layers.extend(first.iter().map(|f| f.layer.as_str()));
    layers.extend(others.iter().map(|f| f.layer.as_str()));
    let mut facing: HashMap<&str, Vec<usize>> = HashMap::new();
    for layer in layers {
        let mut found = Vec::new();
        for (i, f) in others.iter().enumerate() {
            if f.layer == layer || spacing::layer_space(tech, layer, &f.layer)? != 0 {
                found.push(i);
            }
        }
        facing.insert(layer, found);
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

#[cfg(test)]
#[path = "proofs_tests.rs"]
mod tests;
