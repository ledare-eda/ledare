// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An open choice, the vias' rooms, before the solve
//! (decisions/routing.md, "The lowering makes room for a second
//! cut at every via that would make a ..."): the vias whose cut a
//! connection has alone (`room_targets`), their groups (`mirror_groups`,
//! `coupled_groups`; "A via's group follows from the IR by a fixed rule,
//! ..."), the choices of their cuts in the kind's ways
//! (`choices_of_cuts`, `one_cut`), and the statements of one and of two cuts
//! (`stated_vias`, `named_vias`, `drew`); `way` and `every_way`, which
//! the drawing reads of a choice, are the crate `results`'. The graph is
//! graph.proto's messages; its mappings keep their order of insertion
//! (`exact::Ordered`), so that what it gives depends on no hash's order
//! (decisions.md, "Results are reproducible, ..."). Each refusal is the
//! first that it meets, in the lowering's own words.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node, Via};
use request::Request;
use results::{CutChoice, Drawn, FirstPass, Way};
use routing_ir::horizontal;
use shapes::{NamedCut, Shape};
use statements::{Axis, Relaxed, Stated, single_nets, single_vias, stated_two_cut_vias};
use straight_runs::landing_layer;
use tech::Tech;

/// Why the vias' choices can't be made: the lowering's refusal
/// (`LayoutError`), or the rules' (`TechError`).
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
fn name_of(node: &Node) -> &str {
    match &node.kind {
        Some(Kind::Pin(pin)) => &pin.name,
        Some(Kind::Junction(junction)) => &junction.name,
        Some(Kind::Via(via)) => &via.name,
        Some(Kind::Boundary(boundary)) => &boundary.name,
        None => panic!("a node of no kind"),
    }
}

/// A node of `nodes` by name as a via, None where it is none or isn't there.
fn via_of<'a>(nodes: &'a Ordered<String, Node>, name: &str) -> Option<&'a Via> {
    match nodes.get(name).and_then(|n| n.kind.as_ref()) {
        Some(Kind::Via(via)) => Some(via),
        _ => None,
    }
}

/// A node's kind as a refusal names it: the field of graph.proto's
/// `Node.kind` that holds it.
fn kind_word(node: &Node) -> &'static str {
    match &node.kind {
        Some(Kind::Pin(_)) => "pin",
        Some(Kind::Junction(_)) => "junction",
        Some(Kind::Via(_)) => "via",
        Some(Kind::Boundary(_)) => "boundary",
        None => panic!("a node of no kind"),
    }
}

/// Where `name` stands: the node itself, or, for a via at a pin or a
/// junction, where that stands. Panics where a via's `at` names no node,
/// which the reading's check refuses before.
fn standing<'a>(nodes: &'a Ordered<String, Node>, name: &'a str) -> &'a str {
    let mut node = nodes.get(name).expect("a node");
    while let Some(Kind::Via(via)) = &node.kind
        && let Some(at) = &via.at
    {
        node = nodes.get(at.as_str()).expect("the node that a via is at");
    }
    name_of(node)
}

/// A via whose one cut's room the block states (`single_cuts`'s `at`), at
/// whose `cuts` a connection has its cut alone (`one_cut`): a choice of one
/// option, one cut, which the decide pass takes every way of. Its group
/// without statements and that group's axis are its caller's to give
/// (`free_axis`).
pub fn one_cut(via: &str, cuts: &BTreeSet<String>) -> CutChoice {
    CutChoice {
        name: via.to_string(),
        members: vec![(via.to_string(), cuts.clone())],
        options: vec![cuts.iter().map(|cut| (cut.clone(), Way::One)).collect()],
        axis: None,
        line: None,
        left_out: BTreeSet::new(),
        free: String::new(),
    }
}

/// The vias of `graph` that the block's statements of two cuts and of
/// sides name, which `drew` notes as found (`named_vias`), so that
/// `Layout.finish` refuses a statement whose via no lowering's graph held.
pub fn named_vias(request: &Request, graph: &Graph) -> BTreeSet<String> {
    let names: HashSet<&str> = graph.nodes.iter().map(name_of).collect();
    let sides = request.stated.iter().filter_map(|s| match s {
        Stated::Sided(side) => Some(side.via.clone()),
        _ => None,
    });
    stated_two_cut_vias(&request.stated)
        .into_iter()
        .map(|(v, _)| v)
        .chain(sides)
        .filter(|v| names.contains(v.as_str()))
        .collect()
}

/// A way of a via's cuts as the statements' axis names it.
fn way_of(axis: Axis) -> Way {
    match axis {
        Axis::X => Way::X,
        Axis::Y => Way::Y,
    }
}

/// An axis as a choice names it (`CutChoice`'s `axis` and `line`), "x" or
/// "y"; one cut has none.
fn axis_word(way: Way) -> Option<String> {
    match way {
        Way::X => Some("x".into()),
        Way::Y => Some("y".into()),
        Way::One => None,
    }
}

/// Each group of `targets`' vias as a choice of its cuts: two cuts along x
/// or along y or one cut, alike at each of a via's cuts that a connection
/// has alone; or as the block states (`two_cuts`), two along the axis
/// stated; each with the axis of its wires (`wire_axis`) and of its line,
/// that the pads' line ends count by (`line_axis`), alike, which a
/// statement doesn't change. A LayoutError for
/// a statement that names a via of the graph that isn't one of `targets`,
/// or a via but not its images in its group, or them along another axis.
/// Panics where a via of `groups` isn't a node or `targets` lacks it: its
/// callers group `targets`' vias, each a via of the graph.
pub fn choices_of_cuts(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    targets: &Ordered<String, BTreeSet<String>>,
    groups: &Ordered<String, String>,
    pins: &Ordered<String, Shape>,
    tech: &Tech,
) -> Result<Vec<CutChoice>, Error> {
    let name = &request.circuit.name;
    let stated = stated_two_cuts(request, graph, nodes, targets)?;
    let order: HashMap<&str, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (name_of(n), i))
        .collect();
    let at = |v: &str| *order.get(v).expect("a via of the graph");
    let mut members: Ordered<String, Vec<String>> = Ordered::new();
    for (via, group) in groups.iter() {
        members
            .setdefault(group.clone(), Vec::new)
            .push(via.clone());
    }
    let mut sorted: Vec<(String, Vec<String>)> = members
        .iter()
        .map(|(g, vias)| (g.clone(), vias.clone()))
        .collect();
    sorted.sort_by_key(|(_, vias)| vias.iter().map(|v| at(v)).min());
    let target = |v: &str| targets.get(v).expect("a target via");
    let mut choices = Vec::new();
    for (group, mut vias) in sorted {
        vias.sort_by_key(|v| at(v));
        let cuts: BTreeSet<String> = vias
            .iter()
            .flat_map(|v| target(v).iter().cloned())
            .collect();
        let named: Vec<&String> = vias
            .iter()
            .filter(|v| stated.contains_key(v.as_str()))
            .collect();
        let (ways, wire, line) = if let Some(first) = named.first() {
            let axes: BTreeSet<Way> = named
                .iter()
                .map(|v| way_of(stated.get(v.as_str()).expect("a statement").0))
                .collect();
            let unnamed = vias.iter().any(|v| !stated.contains_key(v.as_str()));
            if unnamed || axes.len() > 1 {
                return Err(Error::Layout(format!(
                    "{name}: {}: the vias {} take their cuts alike, as mirror images or a \
                     crossing's: name them all, along one axis",
                    stated.get(first.as_str()).expect("a statement").1,
                    vias.join(", ")
                )));
            }
            let axis = *axes.iter().next().expect("an axis");
            // The axis of the wires and of the line are the IR's, whatever
            // room the statement gives, which the objective's levels at a
            // drawing count it against (`via_rows::levels_at`); the solve
            // has no term of a choice of one option.
            let wire = wire_axis(graph, nodes, &vias);
            let line = line_axis(tech, graph, nodes, pins, &vias, &cuts)?;
            (vec![axis], wire, line)
        } else {
            let wire = wire_axis(graph, nodes, &vias);
            let line = line_axis(tech, graph, nodes, pins, &vias, &cuts)?;
            (Way::ALL.to_vec(), wire, line)
        };
        choices.push(CutChoice {
            name: group,
            members: vias
                .iter()
                .map(|v| (v.clone(), target(v).clone()))
                .collect(),
            options: ways
                .iter()
                .map(|&way| cuts.iter().map(|cut| (cut.clone(), way)).collect())
                .collect(),
            axis: wire.and_then(axis_word),
            line: line.and_then(axis_word),
            left_out: BTreeSet::new(),
            free: String::new(),
        });
    }
    Ok(choices)
}

/// A via that a statement of two cuts names: its axis and the statement's
/// text.
type StatedTwo = (Axis, String);

/// The vias of the graph that the block's statements of two cuts name,
/// each with its axis and the statement: a LayoutError for one that names a
/// wire or an access of the routing, or a via that makes no connection by
/// one cut (none of `targets`).
fn stated_two_cuts(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    targets: &Ordered<String, BTreeSet<String>>,
) -> Result<Ordered<String, StatedTwo>, Error> {
    let name = &request.circuit.name;
    let two: Vec<(String, StatedTwo)> = stated_two_cut_vias(&request.stated)
        .into_iter()
        .map(|(v, (axis, statement))| (v, (axis, statement.to_string())))
        .collect();
    let mut stated: Ordered<String, StatedTwo> = Ordered::new();
    for (v, given) in &two {
        if nodes.contains_key(v.as_str()) {
            stated.insert(v.clone(), given.clone());
        }
    }
    let mut kinds: Ordered<String, &str> = Ordered::new();
    for s in &graph.segments {
        kinds.insert(s.name.clone(), "a wire");
    }
    for a in &graph.accesses {
        kinds.insert(a.name.clone(), "an access");
    }
    let mut named: Vec<(&String, &StatedTwo)> = stated.iter().collect();
    named.sort_by(|a, b| a.0.cmp(b.0));
    for (via, (_, statement)) in named {
        let node = nodes.get(via.as_str()).expect("a node");
        if !matches!(node.kind, Some(Kind::Via(_))) {
            return Err(Error::Layout(format!(
                "{name}: {statement}: {via} is a {} of the routing, not a via",
                kind_word(node)
            )));
        }
        if !targets.contains_key(via.as_str()) {
            return Err(Error::Layout(format!(
                "{name}: {statement}: {via} makes no connection by one cut, so the lowering \
                 chooses nothing there: name the vias whose cuts it chooses, as the lowering \
                 reports their rooms (Layout.lowered_choices)"
            )));
        }
    }
    let mut clashing: Vec<&String> = two
        .iter()
        .map(|(v, _)| v)
        .filter(|v| kinds.contains_key(v.as_str()))
        .collect();
    clashing.sort();
    if let Some(via) = clashing.first() {
        let statement = &two
            .iter()
            .find(|(v, _)| v == *via)
            .expect("a statement")
            .1
            .1;
        return Err(Error::Layout(format!(
            "{name}: {statement}: {via} is {} of the routing, not a via",
            kinds.get(via.as_str()).expect("a kind")
        )));
    }
    Ok(stated)
}

/// A key of `room_targets`' union of conductors: a point and a layer, or a
/// piece of native metal (`"$native"`, its layer, its row and its piece).
type Key = Vec<String>;

/// The vias whose cut, of a cut layer, a connection makes alone by the
/// vias' rooms, by name, each with those cut layers, but on the nets that
/// `request` keeps single whole (`room_targets`): a connection two pieces
/// either side of a cut layer, each one net's conductor on one layer as the
/// IR and the rows give it, the wires that meet at a point, the pads of the
/// vias at their points, an access's escape from its pin to its landing, a
/// via's pad on the track that it lands on (`landing_layer`), the members
/// of a copper group on its layer, which its covers may join where nothing
/// else of the graph does, and a pin's window with the metal of its own
/// row that it touches, where that is one piece; by one
/// cut where one via joins it and that via's room, as the single-cut pass
/// drew it (`first.drawn`), is one cut. Panics where an access's pin is no
/// node, which the lowering's first pass refuses before.
pub fn room_targets(
    tech: &Tech,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    pins: &Ordered<String, Shape>,
    first: &FirstPass,
    request: &Request,
) -> Result<Ordered<String, BTreeSet<String>>, Error> {
    let mut rooms: HashMap<(&str, &str), usize> = HashMap::new();
    for (owner, shape) in &first.drawn {
        if tech.is_cut(&shape.layer) && via_of(nodes, owner).is_some() {
            *rooms.entry((owner, &shape.layer)).or_insert(0) += 1;
        }
    }
    targets_from(
        tech,
        graph,
        nodes,
        pins,
        &|via| first.nets.get(via).map(String::as_str),
        &|via, cut| rooms.get(&(via, cut)).copied().unwrap_or(1) == 1,
        request,
    )
}

/// Like `room_targets`, but determines whether a via's cut layer is naturally
/// one cut via `is_single(via, cut)` instead of inspecting a single-cut pass's
/// `drawn` shapes (`targets_from`). Reuses the exact conductor-pair union-find
/// so parallel vias joining the same pair of conductors are never treated as
/// single-cut connections.
pub fn targets_from<'a>(
    tech: &Tech,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    pins: &Ordered<String, Shape>,
    net_of: &dyn Fn(&str) -> Option<&'a str>,
    is_single: &dyn Fn(&str, &str) -> bool,
    request: &Request,
) -> Result<Ordered<String, BTreeSet<String>>, Error> {
    let mut parent: HashMap<Key, Key> = HashMap::new();
    fn find(parent: &mut HashMap<Key, Key>, key: Key) -> Key {
        let mut key = key;
        loop {
            let up = parent
                .entry(key.clone())
                .or_insert_with(|| key.clone())
                .clone();
            if up == key {
                return key;
            }
            key = up;
        }
    }
    // `a`'s set joins `b`'s: `a`'s root takes `b`'s as its parent.
    fn join(parent: &mut HashMap<Key, Key>, a: Key, b: Key) {
        let rb = find(parent, b);
        let ra = find(parent, a);
        parent.insert(ra, rb);
    }
    let key = |point: &str, layer: &str| vec![point.to_string(), layer.to_string()];
    for s in &graph.segments {
        join(
            &mut parent,
            key(standing(nodes, &s.start), &s.layer),
            key(standing(nodes, &s.end), &s.layer),
        );
    }
    for n in &graph.nodes {
        if let Some(Kind::Via(v)) = &n.kind
            && let (Some(on), Some(layer)) = (v.on.as_option(), landing_layer(v))
        {
            join(
                &mut parent,
                key(standing(nodes, &v.name), layer),
                key(standing(nodes, &on.first), layer),
            );
        }
    }
    // A copper group's members, each by its point on the group's layer: a
    // segment's start, which the segment joins to its end, and a via's own.
    // The reading holds each a segment or a via of the graph.
    for group in &graph.copper_groups {
        let mut points =
            group
                .members
                .iter()
                .map(|m| match graph.segments.iter().find(|s| s.name == *m) {
                    Some(s) => standing(nodes, &s.start),
                    None => standing(nodes, m),
                });
        let Some(first) = points.next() else {
            continue;
        };
        for point in points {
            join(
                &mut parent,
                key(point, &group.layer),
                key(first, &group.layer),
            );
        }
    }
    for a in &graph.accesses {
        let pin = nodes.get(a.pin.as_str()).expect("an access's pin");
        if let Some(Kind::Pin(pin)) = &pin.kind
            && let Some(window) = pins.get(pin.source.as_str())
        {
            let layer = &window.layer;
            join(
                &mut parent,
                key(standing(nodes, &a.pin), layer),
                key(standing(nodes, &a.landing), layer),
            );
        }
    }
    let native = request.placed.native_rows.as_ref();
    let single = single_nets(&request.stated);
    let mut by_row: Ordered<(String, String), Vec<&Shape>> = Ordered::new();
    for shape in &request.placed.shapes {
        let owner = native
            .and_then(|n| n.owners.get(shape))
            .cloned()
            .unwrap_or_default();
        by_row
            .setdefault((shape.layer.clone(), owner), Vec::new)
            .push(shape);
    }
    let mut pieces: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (k, shapes) in by_row.iter() {
        let rects: Vec<geometry::Rect> = shapes.iter().map(|s| s.rect).collect();
        let nets: Vec<&str> = shapes.iter().map(|s| s.net.as_str()).collect();
        pieces.insert(k.clone(), cut_connections::pieces(&rects, &nets));
    }
    for n in &graph.nodes {
        let Some(Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        let Some(window) = pins.get(pin.source.as_str()) else {
            continue;
        };
        let anchor = native
            .and_then(|r| r.anchors.get(pin.source.as_str()))
            .cloned()
            .unwrap_or_default();
        let k = (window.layer.clone(), anchor);
        let site_region = native
            .and_then(|r| {
                r.rows
                    .iter()
                    .flat_map(|row| &row.contacts)
                    .find(|c| c.name == pin.source)
            })
            .and_then(|c| c.checked_site.as_ref())
            .filter(|s| !s.region.is_rectangle())
            .map(|s| &s.region);
        let mut touched: BTreeSet<String> = BTreeSet::new();
        for (i, shape) in by_row.get(&k).into_iter().flatten().enumerate() {
            let overlaps = match site_region {
                Some(region) => region.overlaps_interior_rect(&shape.rect),
                None => shape.rect.overlaps(&window.rect),
            };
            if shape.net == window.net && overlaps {
                touched.insert(pieces[&k][i].to_string());
            }
        }
        if touched.len() == 1 {
            let piece = touched.pop_first().expect("a piece");
            join(
                &mut parent,
                key(&pin.name, &window.layer),
                vec!["$native".into(), k.0.clone(), k.1.clone(), piece],
            );
        }
    }
    let cuts = &tech.pdk().layout.cuts;
    let mut joined: Ordered<(String, Key, Key), Vec<String>> = Ordered::new();
    for n in &graph.nodes {
        let Some(Kind::Via(v)) = &n.kind else {
            continue;
        };
        if net_of(v.name.as_str()).is_some_and(|net| single.contains(net)) {
            continue;
        }
        let mut bottom = v.bottom.clone();
        for index in tech.stack(&v.bottom, &v.top)? {
            let cut = &cuts[index];
            let low = std::mem::replace(&mut bottom, cut.above.clone());
            let at = standing(nodes, &v.name);
            let k = (
                cut.name.clone(),
                find(&mut parent, key(at, &low)),
                find(&mut parent, key(at, &bottom)),
            );
            joined.setdefault(k, Vec::new).push(v.name.clone());
        }
    }
    let mut found: Ordered<String, BTreeSet<String>> = Ordered::new();
    for ((cut, _, _), vias) in joined.iter() {
        if vias.len() == 1 && is_single(&vias[0], cut) {
            found
                .setdefault(vias[0].clone(), BTreeSet::new)
                .insert(cut.clone());
        }
    }
    Ok(found)
}

/// The vias of `graph` that the block states keep one cut
/// (`Layout.single_cuts`'s `at`), which the lowering makes no room at
/// (`stated_vias`). A LayoutError for a name of `graph`'s that isn't a via,
/// a via that isn't on the statement's nets, as the first solve drew it,
/// and one of `targets`, which make a connection by one cut, whose mirror
/// image among them the block doesn't name too.
pub fn stated_vias(
    request: &Request,
    graph: &Graph,
    first: &FirstPass,
    nodes: &Ordered<String, Node>,
    targets: &[String],
) -> Result<BTreeSet<String>, Error> {
    let single = single_vias(&request.stated);
    if single.is_empty() {
        return Ok(BTreeSet::new());
    }
    let mut kinds: Ordered<String, String> = Ordered::new();
    for n in &graph.nodes {
        kinds.insert(name_of(n).to_string(), format!("a {}", kind_word(n)));
    }
    for s in &graph.segments {
        kinds.insert(s.name.clone(), "a wire".into());
    }
    for a in &graph.accesses {
        kinds.insert(a.name.clone(), "an access".into());
    }
    let name = &request.circuit.name;
    let statement_of = |via: &str| {
        single
            .iter()
            .find(|(v, _)| v == via)
            .map(|(_, s)| *s)
            .expect("a statement")
    };
    let found: BTreeSet<String> = single
        .iter()
        .map(|(v, _)| v.clone())
        .filter(|v| kinds.contains_key(v.as_str()))
        .collect();
    for via in &found {
        let statement = statement_of(via);
        if via_of(nodes, via).is_none() {
            return Err(Error::Layout(format!(
                "{name}: {statement}: {via} is {} of the routing, not a via",
                kinds.get(via.as_str()).expect("a kind")
            )));
        }
        let net = first.nets.get(via.as_str()).cloned().unwrap_or_default();
        if !statement.nets.contains(&net) {
            return Err(Error::Layout(format!(
                "{name}: {statement}: {via} is a via of {net}, not of the statement's nets"
            )));
        }
    }
    let mut named: Vec<&String> = targets.iter().filter(|v| found.contains(*v)).collect();
    if !named.is_empty() {
        let groups = mirror_groups(graph, targets);
        named.sort();
        for via in named {
            let group = groups.get(via.as_str()).expect("a target's group");
            let mut images: Vec<&String> = groups
                .iter()
                .filter(|(w, g)| *g == group && !found.contains(*w))
                .map(|(w, _)| w)
                .collect();
            images.sort();
            if !images.is_empty() {
                let one = images.len() == 1;
                let images: Vec<&str> = images.iter().map(|w| w.as_str()).collect();
                return Err(Error::Layout(format!(
                    "{name}: {}: names {via} but not its mirror {} {}, at which the lowering \
                     would make room for a second cut: name {} too, as mirror images take \
                     their cuts alike",
                    statement_of(via),
                    if one { "image" } else { "images" },
                    images.join(" and "),
                    if one { "it" } else { "them" },
                )));
            }
        }
    }
    Ok(found)
}

/// The vias of `graph` that the block's statements of no end pads name
/// (`no_end_pads`'s `at`), whose rooms of end pads the lowering doesn't
/// keep and whose cuts G13 doesn't pad (`end_pad_vias`;
/// decisions/routing.md, "The lowering keeps the room of the end
/// pad ..."). A LayoutError for a name of `graph`'s that isn't a via; for
/// a via whose mirror image, by the correspondences of `graph`, the
/// statements don't name too; and for a mirror group of a named via whose
/// members the statements release on unalike metals, every statement of no
/// end pads read, those without `at` too, by each via's net (`nets`) and
/// the metals of its stack (`released_metals`): G13 pads mirror images
/// alike or not at all, so that a release of one image's room spreads to
/// the others' pads. A name that no node of `graph` has is another
/// graph's, which `Layout.finish` refuses where no lowering found it.
pub fn end_pad_vias(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    nets: &HashMap<String, String>,
    tech: &Tech,
) -> Result<BTreeSet<String>, Error> {
    let mut named: Ordered<String, String> = Ordered::new();
    for statement in &request.stated {
        if let Stated::Relaxation(r) = statement
            && r.kind == Relaxed::NoEndPads
        {
            for via in &r.at {
                named.setdefault(via.clone(), || statement.to_string());
            }
        }
    }
    if named.is_empty() {
        return Ok(BTreeSet::new());
    }
    let name = &request.circuit.name;
    let mut found = BTreeSet::new();
    for (via, statement) in named.iter() {
        let Some(node) = nodes.get(via.as_str()) else {
            continue;
        };
        if via_of(nodes, via).is_none() {
            return Err(Error::Layout(format!(
                "{name}: {statement}: {via} is a {} of the routing, not a via",
                kind_word(node)
            )));
        }
        found.insert(via.clone());
    }
    let vias: Vec<String> = graph
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, Some(Kind::Via(_))))
        .map(|n| name_of(n).to_string())
        .collect();
    let groups = mirror_groups(graph, &vias);
    for via in &found {
        let group = groups.get(via.as_str()).expect("a via's group");
        let images: Vec<&str> = groups
            .iter()
            .filter(|(w, g)| *g == group && !found.contains(*w))
            .map(|(w, _)| w.as_str())
            .collect();
        if !images.is_empty() {
            return Err(Error::Layout(format!(
                "{name}: {}: names {via} but not its mirror {} {}: name {} too, as G13 pads \
                 mirror images alike or not at all",
                named.get(via.as_str()).expect("a statement"),
                if images.len() == 1 { "image" } else { "images" },
                images.join(" and "),
                if images.len() == 1 { "it" } else { "them" },
            )));
        }
    }
    let mut checked: BTreeSet<&str> = BTreeSet::new();
    for via in &found {
        let group = groups.get(via.as_str()).expect("a via's group");
        if !checked.insert(group.as_str()) {
            continue;
        }
        let members: Vec<&str> = groups
            .iter()
            .filter(|(_, g)| *g == group)
            .map(|(w, _)| w.as_str())
            .collect();
        let mut by_member: Vec<(&str, Released)> = Vec::new();
        for member in &members {
            let v = via_of(nodes, member).expect("a mirror group's via");
            let net = nets.get(*member).map_or("", String::as_str);
            by_member.push((member, released_metals(request, tech, v, net)?));
        }
        let metals = |released: &[(String, Vec<String>)]| -> Vec<String> {
            released.iter().map(|(m, _)| m.clone()).collect()
        };
        let first = metals(&by_member[0].1);
        if by_member.iter().all(|(_, r)| metals(r) == first) {
            continue;
        }
        let said: Vec<String> = by_member
            .iter()
            .map(|(member, released)| {
                if released.is_empty() {
                    format!("{member} on none")
                } else {
                    let each: Vec<String> = released
                        .iter()
                        .map(|(metal, by)| format!("{metal} by {}", by.join(" and ")))
                        .collect();
                    format!("{member} on {}", each.join(", "))
                }
            })
            .collect();
        return Err(Error::Layout(format!(
            "{name}: no_end_pads releases the rooms of the end pads of mirror images on unalike \
             metals: {}: state their releases alike, as G13 pads mirror images alike or not at \
             all",
            said.join("; ")
        )));
    }
    Ok(found)
}

/// The metals on which statements release a via's rooms, each with the
/// statements that release it there (`released_metals`).
type Released = Vec<(String, Vec<String>)>;

/// The metals of `via`'s stack, of net `net`, on which the block's
/// statements of no end pads release its rooms of end pads, bottom up, each
/// with the statements that release it there, as the lowering reads them
/// (`Read::releases_end_pads`): by the net, the metal and the via's name.
fn released_metals(
    request: &Request,
    tech: &Tech,
    via: &Via,
    net: &str,
) -> Result<Released, Error> {
    let cuts = &tech.pdk().layout.cuts;
    let mut metals: Vec<String> = Vec::new();
    for index in tech.stack(&via.bottom, &via.top).map_err(Error::Rules)? {
        let cut = &cuts[index];
        for layer in cut.below.iter().chain([&cut.above]) {
            if tech.is_metal(layer) && !metals.contains(layer) {
                metals.push(layer.clone());
            }
        }
    }
    let mut found = Vec::new();
    for metal in metals {
        let by: Vec<String> = request
            .stated
            .iter()
            .filter_map(|statement| match statement {
                Stated::Relaxation(r)
                    if r.kind == Relaxed::NoEndPads
                        && (r.nets.is_empty() || r.nets.iter().any(|n| n == net))
                        && (r.layers.is_empty() || r.layers.contains(&metal))
                        && (r.at.is_empty() || r.at.contains(&via.name)) =>
                {
                    Some(statement.to_string())
                }
                _ => None,
            })
            .collect();
        if !by.is_empty() {
            found.push((metal, by));
        }
    }
    Ok(found)
}

/// `drawn`, a lowering that drew, with the vias of `stated` found, and the
/// cuts that they drew, which `finish` records in the cell for the
/// redundant cuts' check, those that statements of two cuts and of sides
/// name (`two`, `named_vias`) found, and those that statements of no end
/// pads name (`pads`, `end_pad_vias`) found with their cuts, which G13
/// reads (`drew`); and every cut that a via of `vias` drew alone on its cut
/// layer, with the via, sorted by via and layer (`single_vias`), which
/// `finish` records too, so that the check names the via of a single cut
/// that no statement covers.
pub fn drew(
    tech: &Tech,
    drawn: &Drawn,
    vias: &HashSet<&str>,
    stated: &BTreeSet<String>,
    two: &BTreeSet<String>,
    pads: &BTreeSet<String>,
) -> Drawn {
    let cuts: HashSet<&str> = tech
        .pdk()
        .layout
        .cuts
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    // Each via's cuts by layer, in their order.
    let mut by: BTreeMap<(&str, &str), Vec<&Shape>> = BTreeMap::new();
    for (owner, shape) in &drawn.shapes {
        if vias.contains(owner.as_str()) && cuts.contains(shape.layer.as_str()) {
            by.entry((owner.as_str(), shape.layer.as_str()))
                .or_default()
                .push(shape);
        }
    }
    let single_vias: Vec<NamedCut> = by
        .into_iter()
        .filter(|(_, shapes)| shapes.len() == 1)
        .map(|((via, _), shapes)| NamedCut {
            via: via.to_string(),
            cut: shapes[0].clone(),
        })
        .collect();
    if stated.is_empty() && two.is_empty() && pads.is_empty() {
        return Drawn {
            single_vias,
            ..drawn.clone()
        };
    }
    Drawn {
        single_vias,
        vias_found: stated.union(two).chain(pads).cloned().collect(),
        named_cuts: drawn
            .shapes
            .iter()
            .filter(|(owner, shape)| {
                (stated.contains(owner) || pads.contains(owner))
                    && cuts.contains(shape.layer.as_str())
            })
            .map(|(owner, shape)| NamedCut {
                via: owner.clone(),
                cut: shape.clone(),
            })
            .collect(),
        ..drawn.clone()
    }
}

/// The root of `v` among `parent`, halving its path as it goes.
fn root(parent: &mut HashMap<String, String>, v: &str) -> String {
    let mut v = v.to_string();
    loop {
        let up = parent[&v].clone();
        if up == v {
            return v;
        }
        let above = parent[&up].clone();
        parent.insert(v.clone(), above.clone());
        v = above;
    }
}

/// Each of `targets`, vias, with the name of its group (`mirror_groups`):
/// the vias that a correspondence of the graph pairs, which take their cuts
/// alike, as the IR states them alone, never a drawing; a group named by
/// its least via.
pub fn mirror_groups(graph: &Graph, targets: &[String]) -> Ordered<String, String> {
    let mut parent: HashMap<String, String> =
        targets.iter().map(|v| (v.clone(), v.clone())).collect();
    for c in &graph.correspondences {
        for pair in &c.pairs {
            let (a, b) = (&pair.first, &pair.second);
            if parent.contains_key(a) && parent.contains_key(b) {
                let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                if ra != rb {
                    let (low, high) = if ra < rb { (ra, rb) } else { (rb, ra) };
                    parent.insert(high, low);
                }
            }
        }
    }
    let mut groups = Ordered::new();
    for v in targets {
        let g = root(&mut parent, v);
        groups.insert(v.clone(), g);
    }
    groups
}

/// Mirror groups with a crossing's cut choices held together too, and the
/// vias of an access's envelope, its landing and those on its collector's
/// track (`coupled_groups`).
pub fn coupled_groups(
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    groups: &Ordered<String, String>,
) -> Ordered<String, String> {
    let mut parent: HashMap<String, String> =
        groups.iter().map(|(_, g)| (g.clone(), g.clone())).collect();
    let envelopes: Vec<Vec<String>> = graph
        .accesses
        .iter()
        .map(|a| {
            std::iter::once(&a.landing)
                .chain(&a.envelope)
                .cloned()
                .collect()
        })
        .collect();
    for together in crossing_groups(graph, nodes).iter().chain(&envelopes) {
        let members: Vec<&String> = together
            .iter()
            .filter_map(|v| groups.get(v.as_str()))
            .collect();
        for w in members.windows(2) {
            let (ra, rb) = (root(&mut parent, w[0]), root(&mut parent, w[1]));
            let (low, high) = if ra < rb { (ra, rb) } else { (rb, ra) };
            parent.insert(high, low);
        }
    }
    let mut coupled = Ordered::new();
    for (v, g) in groups.iter() {
        let root = root(&mut parent, g);
        coupled.insert(v.clone(), root);
    }
    coupled
}

/// A via's bottom and top layers, a kind of its pads.
type Kind2 = (String, String);

/// Vias whose cut choices a crossing takes together: its two vias at
/// opposite ends of mirrored segments, and the lifts on their shared metal
/// at all four ends, grouped by their bottom and top layers.
fn crossing_groups(graph: &Graph, nodes: &Ordered<String, Node>) -> Vec<Vec<String>> {
    let mut at: HashMap<String, Ordered<Kind2, Vec<String>>> = HashMap::new();
    for node in &graph.nodes {
        let Some(Kind::Via(v)) = &node.kind else {
            continue;
        };
        at.entry(standing(nodes, &v.name).to_string())
            .or_default()
            .setdefault((v.bottom.clone(), v.top.clone()), Vec::new)
            .push(v.name.clone());
    }
    let ends_of = |a: &str, b: &str| -> BTreeSet<String> { [a.to_string(), b.to_string()].into() };
    let mut segments: HashMap<(String, BTreeSet<String>), &str> = HashMap::new();
    for s in &graph.segments {
        segments.insert(
            (
                s.layer.clone(),
                ends_of(standing(nodes, &s.start), standing(nodes, &s.end)),
            ),
            &s.name,
        );
    }
    let mut together: Vec<Vec<String>> = Vec::new();
    let mut seen: HashSet<BTreeSet<String>> = HashSet::new();
    let none: Ordered<Kind2, Vec<String>> = Ordered::new();
    for c in &graph.correspondences {
        let pairs: Vec<(&str, &str)> = c
            .pairs
            .iter()
            .map(|p| (standing(nodes, &p.first), standing(nodes, &p.second)))
            .collect();
        // Each point's image, by the pairs and then by each pair reversed,
        // a later one replacing an earlier image of its point.
        let mut images: HashMap<&str, &str> = HashMap::new();
        for &(a, b) in &pairs {
            images.insert(a, b);
        }
        for &(a, b) in &pairs {
            images.insert(b, a);
        }
        for s in &graph.segments {
            let (start, end) = (standing(nodes, &s.start), standing(nodes, &s.end));
            let (Some(&image_start), Some(&image_end)) = (images.get(start), images.get(end))
            else {
                continue;
            };
            let ends = [start, end, image_start, image_end];
            if ends.iter().collect::<HashSet<_>>().len() != 4 {
                continue;
            }
            let Some(&mate) = segments.get(&(s.layer.clone(), ends_of(image_start, image_end)))
            else {
                continue;
            };
            let pair = ends_of(&s.name, mate);
            if seen.contains(&pair) {
                continue;
            }
            seen.insert(pair);
            let pads: Vec<&Ordered<Kind2, Vec<String>>> =
                ends.iter().map(|e| at.get(*e).unwrap_or(&none)).collect();
            let kinds: BTreeSet<&Kind2> = pads
                .iter()
                .flat_map(|p| p.iter().map(|(k, _)| k))
                .filter(|(bottom, top)| *bottom == s.layer || *top == s.layer)
                .collect();
            let present = |kind: &Kind2| -> Vec<bool> {
                pads.iter()
                    .map(|p| p.get(kind).is_some_and(|v| !v.is_empty()))
                    .collect()
            };
            let of_kind = |kind: &Kind2| -> Vec<String> {
                pads.iter()
                    .flat_map(|p| p.get(kind).into_iter().flatten().cloned())
                    .collect()
            };
            let mut crossing = false;
            for kind in &kinds {
                let found = present(kind);
                if found == [true, false, false, true] || found == [false, true, true, false] {
                    together.push(of_kind(kind));
                    crossing = true;
                }
            }
            if crossing {
                for kind in &kinds {
                    if present(kind).iter().all(|&p| p) {
                        together.push(of_kind(kind));
                    }
                }
            }
        }
    }
    together
}

/// The axis that the wires of the group that `via` forms without
/// statements all run along (`free_axis`), by the group of each of the
/// target vias, `free`: that of a via whose one cut's room the block
/// states (`one_cut`), which is a choice of its own, so that the objective
/// counts its room against its group's axis, as it counts the group's room
/// unstated (`via_rows::levels_at`). None where `free` holds no group of
/// it.
pub fn free_axis(
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    free: &Ordered<String, String>,
    via: &str,
) -> Option<String> {
    let group = free.get(via)?;
    let vias: Vec<String> = free
        .iter()
        .filter(|(_, g)| *g == group)
        .map(|(v, _)| v.clone())
        .collect();
    wire_axis(graph, nodes, &vias).and_then(axis_word)
}

/// The wire and line axes of a surviving cut choice's `vias` and `cuts` on
/// `graph` (`choice_axes`), matching [`choices_of_cuts`].
pub fn choice_axes(
    tech: &Tech,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    pins: &Ordered<String, Shape>,
    vias: &[String],
    cuts: &BTreeSet<String>,
) -> Result<(Option<String>, Option<String>), Error> {
    let wire = wire_axis(graph, nodes, vias).and_then(axis_word);
    let line = line_axis(tech, graph, nodes, pins, vias, cuts)?.and_then(axis_word);
    Ok((wire, line))
}

/// The axis that the wires of `vias`, a group's, all run along, as the
/// graph states them, those that end at each via or at the point where it
/// stands: x or y, or None where they run along both or none.
fn wire_axis(graph: &Graph, nodes: &Ordered<String, Node>, vias: &[String]) -> Option<Way> {
    let at: HashSet<&str> = vias
        .iter()
        .map(|v| standing(nodes, v))
        .chain(vias.iter().map(String::as_str))
        .collect();
    let axes: BTreeSet<Way> = graph
        .segments
        .iter()
        .filter(|s| {
            at.contains(s.start.as_str())
                || at.contains(s.end.as_str())
                || at.contains(standing(nodes, &s.start))
                || at.contains(standing(nodes, &s.end))
        })
        .map(|s| if horizontal(s) { Way::X } else { Way::Y })
        .collect();
    if axes.len() == 1 {
        axes.into_iter().next()
    } else {
        None
    }
}

/// The axis of the line that a group's cuts stand on, which two cuts along
/// continue, and two across make a short line that ends at each cut, each
/// end a pad that the PDK's end-pad guideline asks for; None where it asks
/// for none at `cuts`. By the group's first via and its lowest cut, from
/// the IR alone: an access's landing along its escape, up or down; a via at
/// a pin on the cut's layers along the pin's longer side; one on a track
/// along it; else along the wires that meet it on the cut's lower layer, or
/// its upper, where they run one way; else the lower layer's usual way.
fn line_axis(
    tech: &Tech,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    pins: &Ordered<String, Shape>,
    vias: &[String],
    cuts: &BTreeSet<String>,
) -> Result<Option<Way>, Error> {
    let mut asks = false;
    for cut in cuts {
        if !tech.end_pad_layers(cut)?.is_empty() {
            asks = true;
            break;
        }
    }
    if !asks {
        return Ok(None);
    }
    let via = via_of(nodes, &vias[0]).expect("a group's via");
    // A via's stack has a cut: the reading refuses a via whose layers
    // aren't ordered.
    let index = *tech.stack(&via.bottom, &via.top)?.first().expect("a cut");
    let cut = &tech.pdk().layout.cuts[index];
    let conductors = tech.conductors();
    // A conductor stands below the cut: a via's bottom, a metal, which the
    // reading holds it to, is one.
    let low = cut
        .below
        .iter()
        .find(|l| conductors.contains(&l.as_str()))
        .expect("a conductor below the cut");
    if *low == via.bottom && graph.accesses.iter().any(|a| a.landing == via.name) {
        return Ok(Some(Way::Y));
    }
    let at = via.at.as_ref().and_then(|at| nodes.get(at.as_str()));
    let pin = match at.and_then(|n| n.kind.as_ref()) {
        Some(Kind::Pin(p)) => pins.get(p.source.as_str()),
        _ => None,
    };
    if let Some(pin) = pin
        && (pin.layer == *low || pin.layer == cut.above)
    {
        let r = pin.rect;
        let width = i128::from(r.x1) - i128::from(r.x0);
        let height = i128::from(r.y1) - i128::from(r.y0);
        return Ok(Some(if width >= height { Way::X } else { Way::Y }));
    }
    if landing_layer(via).is_some_and(|layer| layer == low || layer == cut.above) {
        return Ok(Some(Way::X));
    }
    let mut points: HashSet<&str> = HashSet::from([via.name.as_str()]);
    if let Some(at) = &via.at {
        points.insert(at);
    }
    for layer in [low, &cut.above] {
        let axes: BTreeSet<Way> = graph
            .segments
            .iter()
            .filter(|s| {
                &s.layer == layer
                    && (points.contains(s.start.as_str()) || points.contains(s.end.as_str()))
            })
            .map(|s| if horizontal(s) { Way::X } else { Way::Y })
            .collect();
        if axes.len() == 1 {
            return Ok(axes.into_iter().next());
        }
    }
    Ok(Some(
        if devices::primitives::default_horizontal(tech, low) {
            Way::X
        } else {
            Way::Y
        },
    ))
}

/// The axes of `option`'s two cuts at those of `cuts`, by cut (`axes_of`):
/// the cuts that it keeps at one stand out.
pub fn axes_of(option: &[(String, Way)], cuts: &BTreeSet<String>) -> Ordered<String, Way> {
    let mut axes = Ordered::new();
    for (cut, way) in option {
        if cuts.contains(cut) && *way != Way::One {
            axes.insert(cut.clone(), *way);
        }
    }
    axes
}

#[cfg(test)]
#[path = "via_choices_tests.rs"]
mod tests;
