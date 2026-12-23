// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What one lowering reads of its graph on its request (`Read`): the graph
//! checked against the request (proofs' `checked`) and widened (the crate
//! `widths`), what follows from the graph (graph_rows' runs, tracks and
//! joined vias), the spacings for `finish` and the spaces that they ask
//! (the crate `spacings`), and the pins whose native metal meets their
//! layer's area; and `RowsHeld`, what moves with the request's native rows
//! (row_places'). Each refusal is in the lowering's own words, the first
//! that it meets. Its mappings keep their order of insertion
//! (`exact::Ordered`), so that nothing that iterates them depends on a
//! hash's order (decisions.md, "Results are reproducible, ...").

use std::collections::{BTreeSet, HashMap};

use exact::Ordered;
use graph_order::Places;
use graph_rows::{Pair, RunCycle, Track};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::{Boundary, Graph, Junction, Node, Segment, Via};
use lowered_rows::{CheckedPin, Object, Rows};
use proofs::{Checked, um};
use request::Request;
use shapes::Shape;
use spacings::Asked;
use statements::{Relaxation, Relaxed, Spaced, Stated};
use tech::Tech;

/// Why a lowering can't read its graph on its request: the lowering's
/// refusal, in its own words (`LayoutError`); the graph's straight runs in
/// a cycle, a ConstraintError (`run_cycle`); or the rules' error
/// (`TechError`, or one of the rules' arithmetic, as a length past 64 bits;
/// the lowering's rules have a grid of more than 0, the passes' `rules`).
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    RunCycle,
    Rules(tech::Error),
}

impl From<proofs::Error> for Error {
    fn from(error: proofs::Error) -> Error {
        match error {
            proofs::Error::Layout(text) => Error::Layout(text),
            proofs::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<widths::Error> for Error {
    fn from(error: widths::Error) -> Error {
        match error {
            widths::Error::Layout(text) => Error::Layout(text),
            widths::Error::Rules(error) => Error::Rules(error),
            // A via's drawing, which the widths draw only for its arrays,
            // which the reading doesn't ask for.
            widths::Error::Draw(error) => panic!("a via drawn as the widths are read: {error}"),
        }
    }
}

impl From<spacings::Error> for Error {
    fn from(error: spacings::Error) -> Error {
        match error {
            spacings::Error::Layout(text) => Error::Layout(text),
            spacings::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<RunCycle> for Error {
    fn from(_: RunCycle) -> Error {
        Error::RunCycle
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

/// What one lowering reads of its graph (`Read`): its request and rules;
/// the graph checked against it and widened; the names of its nodes,
/// segments and objects; each node by name; the pins' terminals; the
/// metals that each node reaches; each point's alias; the landings on
/// tracks; the segments that continue a rail; the boundaries and the
/// reaching junctions; each node's net; the graph's order (`Places`); the
/// objects; what is drawn before the routing; the segments that widths
/// size and why each shape is as wide as it is; the straight runs and the
/// landings' tracks; the vias whose pads a segment or a track joins; the
/// rails' pins, a tap row's rail's and a row of cells' rail pins', and of
/// those the pins of the rails that stand upright (`Rows::rails`); the pins of
/// unmatched terminals of a passive row or a row of cells
/// (`Rows::unmatched_terminals`, excluding `matched_terminals`), whose metal
/// holds a via's array within its rectangle where at least two cuts fit; the
/// segments that meet each point, by its alias; the pins
/// whose native metal meets its layer's area, each with its layer; the
/// spacings for `finish`; the spaces that they ask; the block's
/// `no_end_pads` statements, which release the room of the end pads; and
/// the accesses that a site's alternative owns (`site_accesses`), none of
/// a plain graph's, which the reading leaves to the site's assembly to
/// name (`proofs::native_joints`).
pub struct Read<'a> {
    pub request: &'a Request,
    pub tech: &'a Tech,
    pub graph: Graph,
    pub names: Vec<String>,
    pub nodes: Ordered<String, Node>,
    pub terminals: Ordered<String, Shape>,
    pub layers: HashMap<String, BTreeSet<String>>,
    pub alias: Ordered<String, String>,
    pub landings: Ordered<String, Via>,
    pub continued: proofs::Continued,
    pub continuation_anchors: Vec<proofs::ContinuationAnchor>,
    pub continued_runs: proofs::ContinuedRuns,
    pub boundaries: Ordered<String, Boundary>,
    pub reaching: Ordered<String, Junction>,
    pub nets: Ordered<String, String>,
    pub places: Places,
    pub objects: Ordered<String, Object>,
    pub base_shapes: Vec<Shape>,
    pub stated: BTreeSet<String>,
    pub widened_by: Ordered<String, String>,
    pub runs: Vec<Vec<Segment>>,
    pub tracks: Ordered<String, Track>,
    pub joined: Ordered<Pair, BTreeSet<String>>,
    pub rails: BTreeSet<String>,
    pub upright: BTreeSet<String>,
    pub terminal_pins: BTreeSet<String>,
    pub incident: Ordered<String, Vec<Segment>>,
    pub native_area: BTreeSet<(String, String)>,
    pub kept: Vec<Spaced>,
    pub spaced: Asked,
    pub no_end_pads: Vec<Relaxation>,
    pub site_accesses: BTreeSet<String>,
    /// The checked child pins, with their exact canonical regions, by the name
    /// of the graph's pin that each is.
    pub checked_pins: Ordered<String, CheckedPin>,
}

impl Read<'_> {
    /// The checked pin that the graph's pin `pin` is, iff its exact region is
    /// nonrectangular (rectangular pins take the fast single-window path).
    pub fn nonrectangular_pin(&self, pin: &str) -> Option<&CheckedPin> {
        self.checked_pins
            .get(pin)
            .filter(|checked| !checked.region.is_rectangle())
    }
    /// Whether the block's `no_end_pads` statements release the room of
    /// the end pads of via `via`, of net `net`, on `layer`, which the
    /// lowering keeps otherwise (decisions/routing.md, "The
    /// lowering keeps the room of the end pad ..."): one that names the
    /// net, or no nets, on the layer, or on every layer, and the via, or no
    /// vias.
    pub fn releases_end_pads(&self, via: &str, net: &str, layer: &str) -> bool {
        self.no_end_pads.iter().any(|s| {
            (s.nets.is_empty() || s.nets.iter().any(|n| n == net))
                && (s.layers.is_empty() || s.layers.iter().any(|l| l == layer))
                && (s.at.is_empty() || s.at.iter().any(|v| v == via))
        })
    }
}

/// What moves with a lowering's native rows (`RowsHeld`): the rows as
/// placed; each row's and frame's offset, by its variable; the variable of
/// the row and of the frame of each pin, each object and each shape drawn
/// before the routing, and of the row that a shape's top stands by where
/// `Rows.edges` gives another than the row that owns it (`shape_tops`); and
/// the rows' offsets' variables, top to bottom, with those that the solve
/// decides (`row_places::free_rows`).
#[derive(Clone, Debug)]
pub struct RowsHeld<'a> {
    pub placed: Option<&'a Rows>,
    pub rows_at: Ordered<String, i64>,
    pub pin_rows: Ordered<String, String>,
    pub object_rows: Ordered<String, String>,
    pub pin_frames: Ordered<String, String>,
    pub object_frames: Ordered<String, String>,
    pub shape_rows: Ordered<Shape, String>,
    pub shape_tops: Ordered<Shape, String>,
    pub shape_frames: Ordered<Shape, String>,
    pub row_names: Vec<String>,
    pub free_rows: Vec<String>,
}

/// Each node's net as the techniques' crates take it.
fn by_node(nets: &Ordered<String, String>) -> HashMap<String, String> {
    nets.iter()
        .map(|(n, net)| (n.clone(), net.clone()))
        .collect()
}

/// What one lowering reads of `graph` on `request` (`read`), `objects`
/// none where the request gives none; refused where it doesn't hold
/// together, or a pin's native area isn't met where it asks for it.
pub fn read<'a>(
    request: &'a Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    tech: &'a Tech,
) -> Result<Read<'a>, Error> {
    let objects = objects.cloned().unwrap_or_default();
    let places = graph_order::places(request, graph, tech);
    let Checked {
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
    } = proofs::checked(request, graph, pins, &objects, tech)?;
    let base_shapes = request.placed.shapes.clone();
    let asking = widths::Asking {
        module: &request.circuit.module,
        name: &request.circuit.name,
        frozen: request.placed.frozen,
        stated: &request.stated,
    };
    let (graph, stated, mut widened_by) = widths::widths(
        asking,
        &graph,
        &by_node(&nets),
        pins,
        &base_shapes,
        &continued,
        tech,
    )?;
    let runs = graph_rows::straight_runs(&graph.segments, &alias)?;
    let continued_runs = proofs::continued_runs(&runs, &continued);
    let tracks = graph_rows::tracks(&landings, &runs, &alias).map_err(Error::Layout)?;
    let joined = graph_rows::joined(&nodes, &graph.segments, &tracks);
    let native = request.placed.native_rows.as_ref();
    // A tap row's rail and a row of cells' rail pin alike, each source with
    // whether it stands upright.
    let rail_names: HashMap<&str, bool> = native
        .iter()
        .flat_map(|n| n.rails())
        .map(|(c, upright)| (c.name.as_str(), upright))
        .collect();
    let continuable_contacts: BTreeSet<&str> = native
        .iter()
        .flat_map(|n| n.rows.iter())
        .flat_map(|r| r.contacts.iter().chain(r.rail.iter()))
        .filter(|c| c.continuable.is_some())
        .map(|c| c.name.as_str())
        .collect();
    check_parts(
        &graph,
        &nodes,
        &alias,
        &continued,
        &rail_names,
        &continuable_contacts,
        &nets,
        &runs,
    )?;
    overhangs_checked(&graph, &nodes, &alias, &runs, &continued)?;
    let matched_drawn: BTreeSet<&str> = pins
        .iter()
        .filter(|(_, shape)| request.placed.matched_terminals.contains(*shape))
        .map(|(name, _)| name.as_str())
        .collect();
    let terminal_names: BTreeSet<String> = native
        .map(|n| n.unmatched_terminals())
        .unwrap_or_default()
        .into_iter()
        .filter(|name| !matched_drawn.contains(name.as_str()))
        .collect();
    let mut rails = BTreeSet::new();
    let mut upright = BTreeSet::new();
    let mut terminal_pins = BTreeSet::new();
    let contact_pins: HashMap<&str, &CheckedPin> = native
        .iter()
        .flat_map(|n| &n.rows)
        .flat_map(|r| r.contacts.iter().chain(r.rail.iter()))
        .filter_map(|c| {
            c.checked_pin
                .as_ref()
                .map(|checked| (c.name.as_str(), checked))
        })
        .collect();
    let mut checked_pins: Ordered<String, CheckedPin> = Ordered::new();
    for (name, n) in nodes.iter() {
        if let Some(Kind::Pin(pin)) = &n.kind {
            if let Some(&up) = rail_names.get(pin.source.as_str()) {
                rails.insert(name.clone());
                if up {
                    upright.insert(name.clone());
                }
            } else if terminal_names.contains(pin.source.as_str()) {
                terminal_pins.insert(name.clone());
            }
            if let Some(&checked) = contact_pins.get(pin.source.as_str()) {
                checked_pins.insert(name.clone(), checked.clone());
            }
        }
    }
    // The segments that meet each point, by its alias, in the graph's
    // order.
    let mut incident: Ordered<String, Vec<Segment>> = Ordered::new();
    for segment in &graph.segments {
        let (start, end) = (
            alias.get(&segment.start).expect("a node's alias"),
            alias.get(&segment.end).expect("a node's alias"),
        );
        incident
            .setdefault(start.clone(), Vec::new)
            .push(segment.clone());
        if end != start {
            incident
                .setdefault(end.clone(), Vec::new)
                .push(segment.clone());
        }
    }
    if !graph.widths.is_empty()
        && let Some(native) = native
    {
        // How far across its length each rail is, how tall where it lies
        // across, how wide where it stands upright, which a conflict between
        // wide wires and a rail says, as the rail's size is native
        // placement's, or the child cell's.
        for (rail, up) in native.rails() {
            let rect = &rail.shape.rect;
            let word = if up { "wide" } else { "tall" };
            let across = lowered_rows::across(rect, up);
            widened_by.insert(rail.obstacle(), format!("{} um {word}", um(across)));
        }
    }
    let kept = spacings::check_spacings(
        &request.circuit.name,
        request.placed.frozen,
        &request.stated,
        &graph,
        &by_node(&nets),
        pins,
        &base_shapes,
        tech,
    )?;
    let allow_min_space: Vec<Relaxation> = request
        .stated
        .iter()
        .filter_map(|s| match s {
            Stated::Relaxation(r) if r.kind == Relaxed::AllowMinSpace => Some(r.clone()),
            _ => None,
        })
        .collect();
    let mut spaced = spacings::spaces_asked(tech, &graph.spacings, &allow_min_space)?;
    spaced.shields = request
        .stated
        .iter()
        .filter_map(|s| match s {
            Stated::Shielded(shield) => Some((shield.net.clone(), shield.by.clone())),
            _ => None,
        })
        .collect();
    let no_end_pads: Vec<Relaxation> = request
        .stated
        .iter()
        .filter_map(|s| match s {
            Stated::Relaxation(r) if r.kind == Relaxed::NoEndPads => Some(r.clone()),
            _ => None,
        })
        .collect();
    let native_area = native_area(tech, &graph, &terminals, &checked_pins, &base_shapes)?;
    Ok(Read {
        request,
        tech,
        graph,
        names,
        nodes,
        terminals,
        layers,
        alias,
        landings,
        continued,
        continuation_anchors,
        continued_runs,
        boundaries,
        reaching,
        nets,
        places,
        objects,
        base_shapes,
        stated,
        widened_by,
        runs,
        tracks,
        joined,
        rails,
        upright,
        terminal_pins,
        incident,
        native_area,
        kept,
        spaced,
        no_end_pads,
        site_accesses: BTreeSet::new(),
        checked_pins,
    })
}

/// Refuse, before any solve and in every pass, an export with `parts` whose
/// members the routing's relations don't hold to one rectangle
/// (decisions/routing.md, "An export's `parts` are pins of one rail and
/// segments that continue it, ..."). Its members, its segment and its parts,
/// are segments of one straight run (`runs`) in turn, none between, each on
/// the export's net and none twice, which are one width on one line; or each
/// a pin of one rail, a tap row's or a row of cells' (`Rows::rails`),
/// or a segment that continues that rail (`continued`) from a pin of it or from
/// the end of another member; a pin of the rail among them; each on the
/// export's net and none twice; and no `run`, whose straight run would take in
/// segments that the parts don't name. A pin of a rail is all of the rail's
/// metal, and a segment that continues it runs on its own layer along its
/// middle line, as wide as it is across, from its end or from the end of the
/// one before (proofs' `continuing`, `graph_rows::anchors`), so such members
/// cover one rectangle wherever the solve puts the rail, which the realization
/// checks again on what it draws (`one_rectangle`).
#[allow(clippy::too_many_arguments)]
fn check_parts(
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    alias: &Ordered<String, String>,
    continued: &proofs::Continued,
    rails: &HashMap<&str, bool>,
    continuable_contacts: &BTreeSet<&str>,
    nets: &Ordered<String, String>,
    runs: &[Vec<Segment>],
) -> Result<(), Error> {
    let segments: HashMap<&str, &Segment> = graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s))
        .collect();
    let pin_of = |name: &str| proofs::pin_source(nodes, name).map(str::to_string);
    for export in graph.exports.iter().filter(|e| !e.parts.is_empty()) {
        let members: Vec<&str> = std::iter::once(export.segment.as_str())
            .chain(export.parts.iter().map(String::as_str))
            .collect();
        let refused = |why: String| {
            Err(Error::Layout(format!(
                "the export of {} at {} with {}: {why}; an export's parts are pins of one rail \
                 and segments that continue it, each from a pin of the rail or from the end \
                 of another member, or segments of one straight run in turn, which make one \
                 rectangle",
                export.net,
                export.segment,
                export.parts.join(", ")
            )))
        };
        // A run's export takes the segment's whole straight run, whose
        // other segments its parts don't list and the reading doesn't hold.
        if export.run {
            return refused(format!(
                "it takes {}'s whole straight run too, which its parts don't name",
                export.segment
            ));
        }
        // Segments of one straight run in turn, none a rail's: one width
        // and one line, each from the end of the one before, so they cover
        // one rectangle wherever the solve puts the run.
        if members
            .iter()
            .all(|m| segments.contains_key(m) && !continued.contains_key(*m))
        {
            let Some(run) = runs.iter().find(|r| r.iter().any(|s| s.name == members[0])) else {
                return refused(format!("{} is in no straight run", members[0]));
            };
            let mut at: Vec<usize> = Vec::new();
            for &member in &members {
                let Some(i) = run.iter().position(|s| s.name == member) else {
                    return refused(format!("{member} isn't of {}'s straight run", members[0]));
                };
                if at.contains(&i) {
                    return refused(format!("{member} comes twice"));
                }
                if let Some(net) = nets.get(&run[i].start)
                    && *net != export.net
                {
                    return refused(format!("{member} is on {net}"));
                }
                at.push(i);
            }
            at.sort_unstable();
            if at.windows(2).any(|w| w[1] != w[0] + 1) {
                return refused(
                    "they aren't segments of their straight run in turn, with none between"
                        .to_string(),
                );
            }
            continue;
        }
        let mut common_rails: Option<Vec<String>> = None;
        let mut pinned = false;
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for &member in &members {
            if !seen.insert(member) {
                return refused(format!("{member} comes twice"));
            }
            let (candidates, net) = if let Some(source) = pin_of(member) {
                if !rails.contains_key(source.as_str())
                    && !continuable_contacts.contains(source.as_str())
                {
                    return refused(format!("{member} is a pin of {source}, which is no rail"));
                }
                pinned = true;
                (vec![source], nets.get(member))
            } else if let Some(segment) = segments.get(member) {
                let Some(origins) = continued.get(member) else {
                    return refused(format!("{member} continues no rail"));
                };
                (origins.clone(), nets.get(&segment.start))
            } else {
                return refused(format!("{member} is no pin or segment of the graph"));
            };
            if let Some(net) = net
                && *net != export.net
            {
                return refused(format!("{member} is on {net}"));
            }
            match &mut common_rails {
                Some(common) => {
                    let prev_first = common.first().cloned().unwrap_or_default();
                    common.retain(|r| candidates.contains(r));
                    if common.is_empty() {
                        let of = candidates.first().map_or("", String::as_str);
                        return refused(format!(
                            "{member} is of {of}, but {} of {prev_first}",
                            members[0]
                        ));
                    }
                }
                None => common_rails = Some(candidates),
            }
        }
        if !pinned {
            return refused("no pin of its rail is among them".to_string());
        }
        let rail = common_rails
            .and_then(|mut v| (!v.is_empty()).then(|| v.remove(0)))
            .expect("a member's rail");
        let resolve =
            |name: &str| -> String { alias.get(name).cloned().unwrap_or_else(|| name.to_string()) };
        let mut reached_points: BTreeSet<String> = BTreeSet::new();
        let mut reached_segments: BTreeSet<&str> = BTreeSet::new();
        let mut changed = true;
        while changed {
            changed = false;
            for &member in &members {
                let Some(segment) = segments.get(member) else {
                    continue;
                };
                if reached_segments.contains(member) {
                    continue;
                }
                let start_pt = resolve(&segment.start);
                let end_pt = resolve(&segment.end);
                let connected = pin_of(&start_pt).is_some_and(|source| source == rail)
                    || pin_of(&end_pt).is_some_and(|source| source == rail)
                    || reached_points.contains(&start_pt)
                    || reached_points.contains(&end_pt);
                if connected {
                    reached_segments.insert(member);
                    reached_points.insert(start_pt);
                    reached_points.insert(end_pt);
                    changed = true;
                }
            }
        }
        for &member in &members {
            let Some(segment) = segments.get(member) else {
                continue;
            };
            if !reached_segments.contains(member) {
                return refused(format!(
                    "{member} runs on from {}, the end of no other member",
                    segment.start
                ));
            }
        }
    }
    Ok(())
}

/// Refuse a wire allowed past an end of its segment (graph.proto's
/// `Segment.start_overhang`, `end_overhang`) anywhere but at a free end of
/// its straight run (`overhangs_checked`), the first in the runs' order,
/// each segment turned to run right or up as its run holds it: at its run's
/// first segment's start or its last's end, of a segment that continues no
/// rail, where a via or a junction ends the run that ends no other segment
/// of its layer, at no pin, and that no boundary is, no reaching junction,
/// which its counterparts hold, and no access's landing or envelope, which its lane holds. So the wire's
/// far end past it moves only with the run's own length, which the solve
/// chooses (graph_footprints/wires.rs, `overhang_end`).
fn overhangs_checked(
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    alias: &Ordered<String, String>,
    runs: &[Vec<Segment>],
    continued: &proofs::Continued,
) -> Result<(), Error> {
    let point = |name: &str| alias.get(name).map(String::as_str);
    for run in runs {
        let last = run.len() - 1;
        for (i, s) in run.iter().enumerate() {
            for (flagged, node, end) in [
                (s.start_overhang, &s.start, i == 0),
                (s.end_overhang, &s.end, i == last),
            ] {
                if !flagged {
                    continue;
                }
                let refused = |why: String| {
                    Err(Error::Layout(format!(
                        "{}: a wire stands past its end only at a free end of its straight run, \
                         a via or a junction that ends no other segment of {} and that nothing \
                         else holds; {why}",
                        s.name, s.layer
                    )))
                };
                if !end {
                    return refused(format!("its run goes on past {node}"));
                }
                if s.continues || continued.contains_key(s.name.as_str()) {
                    return refused(format!("{} continues a rail", s.name));
                }
                let at = point(node).expect("a segment endpoint's alias");
                let standing = if at == node.as_str() {
                    String::new()
                } else {
                    format!(", where {node} stands")
                };
                match nodes.get(at).and_then(|n| n.kind.as_ref()) {
                    Some(Kind::Pin(_)) => return refused(format!("{at} is a pin{standing}")),
                    Some(Kind::Boundary(_)) => {
                        return refused(format!("{at} is a boundary, at the cell's edge"));
                    }
                    Some(Kind::Junction(j)) if j.reaching => {
                        return refused(format!(
                            "{at} is a reaching junction, which its counterparts hold"
                        ));
                    }
                    _ => {}
                }
                let meeting = graph
                    .segments
                    .iter()
                    .filter(|t| {
                        t.layer == s.layer
                            && (point(&t.start) == Some(at) || point(&t.end) == Some(at))
                    })
                    .count();
                if meeting != 1 {
                    return refused(format!(
                        "{meeting} segments of {} meet at {at}{standing}",
                        s.layer
                    ));
                }
                let lane = graph.accesses.iter().find(|a| {
                    std::iter::once(&a.landing)
                        .chain(&a.envelope)
                        .any(|n| point(n) == Some(at))
                });
                if let Some(access) = lane {
                    return refused(format!(
                        "{at} stands in the lane of the access {}, which holds it",
                        access.name
                    ));
                }
            }
        }
    }
    Ok(())
}

/// A rectangle's area, exact for every rectangle of 64-bit edges, whose
/// spans' product may pass 64 bits.
fn area(rect: &geometry::Rect) -> u128 {
    let span = |low: i64, high: i64| (i128::from(high) - i128::from(low)).unsigned_abs();
    span(rect.x0, rect.x1) * span(rect.y0, rect.y1)
}

/// The pins of `graph` whose native metal meets their layer's area, each
/// with its layer, of those that ask for it: a rectangle drawn before the
/// routing on the pin's net and layer that contains its terminal and meets
/// the area, or for a nonrectangular checked pin an exact covering region
/// whose connected native metal meets the area; refused where a pin needs it
/// and none does.
fn native_area(
    tech: &Tech,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    checked_pins: &Ordered<String, CheckedPin>,
    base_shapes: &[Shape],
) -> Result<BTreeSet<(String, String)>, Error> {
    let mut found = BTreeSet::new();
    // What is drawn before the routing, by net and layer.
    let mut drawn_on: HashMap<(&str, &str), Vec<&Shape>> = HashMap::new();
    for shape in base_shapes {
        drawn_on
            .entry((shape.net.as_str(), shape.layer.as_str()))
            .or_default()
            .push(shape);
    }
    let region_area = |region: &physical_interface::Region| -> u128 {
        region
            .rects()
            .into_iter()
            .fold(0u128, |acc, r| acc.saturating_add(area(&r)))
    };
    for n in &graph.nodes {
        let Some(Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        let asked = pin.native_area.as_known();
        if !matches!(asked, Some(NativeArea::REQUIRED | NativeArea::AUTO)) {
            continue;
        }
        let terminal = terminals.get(&pin.name).expect("a pin's terminal");
        let mut qualified = false;
        let same_net = drawn_on
            .get(&(terminal.net.as_str(), terminal.layer.as_str()))
            .map_or(&[][..], Vec::as_slice);
        if let Some(checked) = checked_pins.get(pin.name.as_str()) {
            if let Ok(metal) =
                physical_interface::Region::from_rects(same_net.iter().map(|s| s.rect))
                && metal.contains_region(&checked.region)
            {
                let least = tech.area(&terminal.layer)?;
                let covered_area: u128 = metal
                    .connected_components()
                    .into_iter()
                    .filter(|comp| comp.overlaps_interior(&checked.region))
                    .fold(0u128, |acc, comp| acc.saturating_add(region_area(&comp)));
                if i128::try_from(covered_area).map_or(true, |a| a >= i128::from(least)) {
                    qualified = true;
                }
            }
        } else {
            for s in same_net {
                // As `any` asks: the area's rule only of one that contains it.
                if s.rect.contains(&terminal.rect) {
                    let least = tech.area(&s.layer)?;
                    if i128::try_from(area(&s.rect)).map_or(true, |a| a >= i128::from(least)) {
                        qualified = true;
                        break;
                    }
                }
            }
        }
        if !qualified && asked == Some(NativeArea::REQUIRED) {
            return Err(Error::Layout(format!(
                "{}: native area needs a containing same-net metal rectangle meeting minimum area",
                pin.name
            )));
        }
        if qualified {
            found.insert((pin.name.clone(), terminal.layer.clone()));
        }
    }
    Ok(found)
}

/// What moves with `request`'s native rows, and the rows whose offsets the
/// solve decides (`rows_held`); refused where the solve would decide them
/// and two rows or two frames are of one name, or it would decide the
/// frames' and the first frame holds no row or a frame's rows don't stand
/// together (`row_places.free_rows`).
pub fn rows_held<'a>(
    request: &'a Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: &Ordered<String, Object>,
    free_gaps: bool,
) -> Result<RowsHeld<'a>, Error> {
    // What moves with each native row, from the variable of its offset
    // ($row.<name>), pinned where the row is placed: so that a lowering
    // that can't hold can ask how far apart the rows would have to be; and
    // across, where frames stand side by side, with its frame's
    // ($frame.<name>), likewise.
    let placed = request.placed.native_rows.as_ref();
    let anchored = row_places::anchored(placed, graph, pins, objects);
    let mut shape_rows = Ordered::new();
    for (s, r) in placed.iter().flat_map(|p| p.owners.iter()) {
        shape_rows.insert(s.clone(), format!("$row.{r}"));
    }
    // A shape that a row owns whose top another row's offset stands by, a
    // guard ring's conductor piece, which reaches the next row's bottom as
    // the placement draws it again (rows/native/tap_rows.rs's `placed_rings`).
    let mut shape_tops = Ordered::new();
    for p in placed.iter() {
        for (s, (_, (top, _))) in p.edges.iter() {
            if p.owners.get(s).is_some_and(|own| own != top) {
                shape_tops.insert(s.clone(), format!("$row.{top}"));
            }
        }
    }
    let shape_frames = row_places::shape_frames(placed);
    // The rows whose offsets the solve decides, in the single-cut and the
    // decide passes, whatever the layout pins: each but the bottom row, as
    // the room frees them.
    let (row_names, free_rows) = row_places::free_rows(placed, free_gaps).map_err(Error::Layout)?;
    Ok(RowsHeld {
        placed,
        rows_at: anchored.rows_at,
        pin_rows: anchored.pin_rows,
        object_rows: anchored.object_rows,
        pin_frames: anchored.pin_frames,
        object_frames: anchored.object_frames,
        shape_rows,
        shape_tops,
        shape_frames,
        row_names,
        free_rows,
    })
}

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;
