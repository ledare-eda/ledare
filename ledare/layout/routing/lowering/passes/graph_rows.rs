// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the routing IR states, as rows of the solve: the straight runs
//! (`straight_runs`) and their least lengths (`least_length`), the landings'
//! tracks (`Track`, `tracks`) and the vias whose pads on a layer are one
//! conductor (`joined`), which the reading reads; the accesses' bounds in
//! their lanes (`Lanes`, `access_bounds`), the correspondences, the orders'
//! differences (`OrderSpaces`, `order_differences`, `graph_orders`), the
//! withins' (`within_differences`, `within_point_differences`), the
//! distances' (`distance_differences`), the anchors, the landings that the rules keep from their tracks' cuts
//! (`unstacked`), the cell's edges and the reaching ends' pulls (`reach`),
//! which the assembly states. The graph is graph.proto's messages, its
//! names unique, as the reading's check holds them (the crate `proofs`'
//! `checked`); its mappings keep their
//! order of insertion (`exact::Ordered`), never a hash's, as the order
//! reaches the solve's rows, its tie-breaks and the refusals (decisions.md,
//! "Results are reproducible, ...";
//! decisions/routing.md, "The metric solve breaks its ties in the
//! graph's order"). Each refusal is the first that it meets. Its arithmetic
//! on a request's coordinates is exact, in i128, which holds every sum,
//! difference and midpoint of 64-bit coordinates; a difference is refused
//! past the 64 bits of the Constraints where they take it
//! (`Constraints::add`), an access's bound past those of its message, and a
//! width or a rectangle past those of the rules before they take it, each a
//! restriction of the input (decisions/routing.md, "The lowering's
//! requests and its results, ... are messages ...").

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

pub mod bound_lines;

use buffa::EnumValue;
use conflicts::END_ROOM;
use constraints::{CELL_BOX, Constraints};
use exact::{Ordered, floor_div_wide};
use geometry::{Rect, Side as Reaching, union_area};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::correspondence::{Axis, Transform};
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as OrderDirection;
use graph_rust_proto::ledare::routing::within::End;
use graph_rust_proto::ledare::routing::{
    Boundary, Distance, Graph, Junction, NativeAccess, Node, Segment, SpatialOrder, Via, Within,
};
use lowered_rows::{Frame, Object, Rows};
use metric::{Held, Solver};
use placing::{Expr, Footprint, PieceWidths, Region, Wide, at, moving};
use proofs::{ContinuationAnchor, proven, separated, um};
use request::Request;
use results::{AccessBound, BoundSide, Clusters, CutChoice, LandingBound};
use routing_ir::{horizontal, same_order, transformed_side};
use shapes::Shape;
use spacings::Asked;
use tech::{LeastRows, Tech};

/// Why the graph's relations can't be stated: the lowering's refusal, in
/// its own words (`LayoutError`); an UnspecifiedGeometry, metal that
/// the routing doesn't say how to clear; the relations' own failure, a
/// ConstraintError (a reflection off the grid, the differences' cycle that a
/// proof checks first) or the metric's, which a proof's bound raises; or
/// the rules' (`TechError`).
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Geometry(String),
    Constraint(metric::Error),
    Rules(tech::Error),
}

impl From<metric::Error> for Error {
    fn from(error: metric::Error) -> Error {
        match error {
            // A refusal of the request, a LayoutError.
            metric::Error::Refused(text) => Error::Layout(text),
            error => Error::Constraint(error),
        }
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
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

/// The graph's straight runs in a cycle, which no run starts: the
/// ConstraintError that `straight_runs` raises, of its kind `run_cycle`
/// (failures.py's `Held`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunCycle;

/// `alias`'s point of `name`. Panics where it has none, a bug: every end
/// of a segment is a node, as the reading's check holds them.
fn alias_of<'a>(alias: &'a Ordered<String, String>, name: &str) -> &'a str {
    alias.get(name).expect("a node's alias")
}

/// The graph's explicit, monotone, same-layer chains (`straight_runs`), as
/// the crate `straight_runs` finds them (`chained`): each segment that runs
/// left or down turned to run right or up, its ends swapped, and each run
/// in the graph's order of its first segment. RunCycle where some segments
/// chain only in a cycle. Panics on an end that `alias` doesn't name, a
/// bug: every end of a segment is a node, as the reading's check holds
/// them.
pub fn straight_runs(
    segments: &[Segment],
    alias: &Ordered<String, String>,
) -> Result<Vec<Vec<Segment>>, RunCycle> {
    match ::straight_runs::chained(segments, |name| alias.get(name).map(String::as_str)) {
        Ok(runs) => Ok(runs),
        Err(::straight_runs::Error::Cycle) => Err(RunCycle),
        Err(::straight_runs::Error::Unaliased(name)) => panic!("a node's alias: {name}"),
    }
}

/// The track that a landing (`Via.on`) stands on, as the crate
/// `straight_runs` finds it, which the procedural layouts' host reads too;
/// and the layer of a landing's track, its via's bottom or the one that it
/// names.
pub use ::straight_runs::{Track, landing_layer};

/// The track that each landing of `landings` stands on (`tracks`): the
/// horizontal run on its track's layer (`landing_layer`), its via's bottom
/// or top, through both of its ends, which are ordered along the run, as
/// the graph may name them either way round, or None where its ends are
/// one via; a LayoutError's words where no run joins them
/// (`straight_runs::track`).
pub fn tracks(
    landings: &Ordered<String, Via>,
    runs: &[Vec<Segment>],
    alias: &Ordered<String, String>,
) -> Result<Ordered<String, Track>, String> {
    let mut found = Ordered::new();
    for (name, landing) in landings.iter() {
        let on = landing.on.as_option().expect("a landing's track");
        let track = ::straight_runs::track(
            name,
            landing_layer(landing).expect("a landing's track"),
            (&on.first, &on.second),
            runs,
            |point| alias_of(alias, point),
        )?;
        found.insert(name.clone(), track);
    }
    Ok(found)
}

/// Two vias' names as a pair that is the same either way round, the lesser
/// first.
pub type Pair = (String, String);

/// `a` and `b` as a pair.
pub fn pair(a: &str, b: &str) -> Pair {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

/// Whether `nodes` holds `name` as a via.
fn is_via(nodes: &Ordered<String, Node>, name: &str) -> bool {
    matches!(
        nodes.get(name).and_then(|n| n.kind.as_ref()),
        Some(Kind::Via(_))
    )
}

/// The pairs of vias whose pads on a layer are one conductor, by their
/// names, each with those layers, in the order found (`joined`): the two
/// vias that end one segment, on its layer, not two farther apart along one
/// straight run; and a landing of `tracks`, whose pad on its track's layer
/// (`landing_layer`) is the track's metal wherever along the track it
/// stands, with every via that ends a segment of the track's run, or the
/// track's one via, and every other landing on the track, on that layer.
pub fn joined(
    nodes: &Ordered<String, Node>,
    segments: &[Segment],
    tracks: &Ordered<String, Track>,
) -> Ordered<Pair, BTreeSet<String>> {
    let mut found: Ordered<Pair, BTreeSet<String>> = Ordered::new();
    let mut join = |a: &str, b: &str, layer: &str| {
        if a != b {
            found
                .setdefault(pair(a, b), BTreeSet::new)
                .insert(layer.to_string());
        }
    };
    for s in segments {
        if is_via(nodes, &s.start) && is_via(nodes, &s.end) {
            join(&s.start, &s.end, &s.layer);
        }
    }
    // The landings by their track, a run by its first segment.
    let mut landed: Ordered<(String, String), Vec<String>> = Ordered::new();
    for (name, track) in tracks.iter() {
        let Some(Kind::Via(landing)) = nodes.get(name).and_then(|n| n.kind.as_ref()) else {
            panic!("a landing is a via");
        };
        // The track's layer, its run's.
        let layer = landing_layer(landing).expect("a landing's track");
        let ends: Vec<&str> = match &track.run {
            Some(run) => run
                .iter()
                .flat_map(|s| [s.start.as_str(), s.end.as_str()])
                .collect(),
            None => vec![track.ends.0.as_str()],
        };
        let mut seen = HashSet::new();
        for end in ends {
            if seen.insert(end) && is_via(nodes, end) {
                join(name, end, layer);
            }
        }
        let key = match &track.run {
            Some(run) => run[0].name.clone(),
            None => track.ends.0.clone(),
        };
        landed
            .setdefault((key, layer.to_string()), Vec::new)
            .push(name.clone());
    }
    for ((_, layer), names) in landed.iter() {
        for (i, a) in names.iter().enumerate() {
            for b in &names[i + 1..] {
                join(a, b, layer);
            }
        }
    }
    found
}

/// `joined` of `graph`'s segments and its landings' tracks, read as a
/// lowering reads them, a via at a pin by the pin's name (`joined_of`).
/// RunCycle where its runs chain in a cycle, a LayoutError's words where
/// no run joins a landing's track's ends, as `straight_runs` and `tracks`
/// refuse them.
pub fn joined_of(graph: &Graph) -> Result<Ordered<Pair, BTreeSet<String>>, JoinedError> {
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    let mut alias: Ordered<String, String> = Ordered::new();
    let mut landings: Ordered<String, Via> = Ordered::new();
    for (name, n) in nodes.iter() {
        let point = match &n.kind {
            Some(Kind::Via(v)) => match &v.at {
                Some(at) if !at.is_empty() => at.clone(),
                _ => name.clone(),
            },
            _ => name.clone(),
        };
        alias.insert(name.clone(), point);
        if let Some(Kind::Via(v)) = &n.kind
            && v.on.as_option().is_some()
        {
            landings.insert(name.clone(), (**v).clone());
        }
    }
    let runs = straight_runs(&graph.segments, &alias).map_err(|_| JoinedError::RunCycle)?;
    let found = tracks(&landings, &runs, &alias).map_err(JoinedError::Layout)?;
    Ok(joined(&nodes, &graph.segments, &found))
}

/// Why `joined_of` can't read a graph: its runs in a cycle, or a landing's
/// track that no run joins, in the lowering's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinedError {
    RunCycle,
    Layout(String),
}

/// A node of `nodes` by name as a via, None where it is none or isn't
/// there.
fn via_of<'a>(nodes: &'a Ordered<String, Node>, name: &str) -> Option<&'a Via> {
    match nodes.get(name).and_then(|n| n.kind.as_ref()) {
        Some(Kind::Via(via)) => Some(via),
        _ => None,
    }
}

/// A node as a boundary, None where it is another kind.
fn boundary_of(node: Option<&Node>) -> Option<&Boundary> {
    match node.and_then(|n| n.kind.as_ref()) {
        Some(Kind::Boundary(boundary)) => Some(boundary),
        _ => None,
    }
}

/// A boundary's side by its name, as graph.py's `Side` spells it. Panics
/// on one that graph.proto doesn't know, which the request's decoding
/// refuses.
fn side_name(side: &EnumValue<Side>) -> &'static str {
    match side.as_known() {
        Some(Side::TOP) => "top",
        Some(Side::BOTTOM) => "bottom",
        Some(Side::LEFT) => "left",
        Some(Side::RIGHT) => "right",
        _ => panic!("a boundary of no side"),
    }
}

/// A side as how far a rectangle reaches toward it (`Rect::reach`).
fn reaching(side: &str) -> Reaching {
    match side {
        "top" => Reaching::Top,
        "bottom" => Reaching::Bottom,
        "left" => Reaching::Left,
        _ => Reaching::Right,
    }
}

/// How far `rect` reaches toward `side` (`Rect::reach`), exact.
fn reach_of(rect: &Rect, side: &str) -> i128 {
    i128::from(rect.reach(reaching(side)))
}

/// A correspondence's transform by its name, as the graph's records spell
/// it and the reasons name it, "" for one that graph.proto doesn't know,
/// which the request's decoding refuses.
fn transform_name(transform: &EnumValue<Transform>) -> &'static str {
    match transform.as_known() {
        Some(Transform::MIRROR_X) => "mirror_x",
        Some(Transform::MIRROR_Y) => "mirror_y",
        Some(Transform::HALF_TURN) => "half_turn",
        _ => "",
    }
}

/// The space that `layer`'s metal `width` wide keeps (`Tech::wide_space`),
/// `what` that metal: refused where the width passes the 64 bits in which
/// the rules take it, before they take it.
fn wide_space(tech: &Tech, layer: &str, width: i128, what: &str) -> Result<i64, Error> {
    placing::wide_space(tech, layer, width, what).map_err(|error| match error {
        placing::Wider::Layout(text) => Error::Layout(text),
        placing::Wider::Rules(error) => Error::Rules(error),
    })
}

/// `difference` stated (`Constraints::add`), its row's source `source`, the
/// graph's object that it comes from, or none: refused where the
/// Constraints would hold it past their 64 bits.
fn add<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    difference: &Wide,
    source: &str,
) -> Result<(), Error> {
    constraints.add(
        &difference.before,
        &difference.after,
        difference.distance,
        &difference.reason,
        &difference.names,
        source,
    )?;
    Ok(())
}

/// What `access_bounds` reads of a lowering's (`Lanes`): its rules and
/// graph, each node by name, the pads at each node (`caps`), the accesses
/// whose cuts the solve chooses, the shapes and pins as placed, what is
/// drawn before the routing by layer, the stated spaces, and what moves
/// with each row and frame. What the reading holds it borrows; what the
/// assembly makes for it, it owns.
pub struct Lanes<'a> {
    pub tech: &'a Tech,
    pub graph: &'a Graph,
    pub nodes: &'a Ordered<String, Node>,
    pub caps: Ordered<String, Vec<Shape>>,
    pub access_choice: Ordered<String, Vec<CutChoice>>,
    pub placed_shapes: &'a [Shape],
    pub placed_terminals: Ordered<String, Shape>,
    pub pin_sites: Ordered<String, lowered_rows::SiteInfo>,
    pub pin_orient_alts: Ordered<(String, Rect), Vec<Rect>>,
    pub drawn_by_layer: Ordered<String, Vec<Shape>>,
    pub spaced: &'a Asked,
    pub shape_rows: &'a Ordered<Shape, String>,
    pub shape_tops: &'a Ordered<Shape, String>,
    pub shape_frames: &'a Ordered<Shape, String>,
    pub pin_frames: &'a Ordered<String, String>,
    pub pin_rows: &'a Ordered<String, String>,
    pub rows_at: &'a Ordered<String, i64>,
}

/// What the accesses' bounds read (`Lanes`), owned, for a lowering's
/// constraints that outlive its reading: those that a lowering that builds
/// only gives, which the room reads, its bounds made again with the rows
/// free (`least_gaps::Made`, whose `lanes` they are).
#[derive(Clone, Debug)]
pub struct OwnedLanes {
    graph: Graph,
    nodes: Ordered<String, Node>,
    caps: Ordered<String, Vec<Shape>>,
    access_choice: Ordered<String, Vec<CutChoice>>,
    placed_shapes: Vec<Shape>,
    placed_terminals: Ordered<String, Shape>,
    pin_sites: Ordered<String, lowered_rows::SiteInfo>,
    pin_orient_alts: Ordered<(String, Rect), Vec<Rect>>,
    drawn_by_layer: Ordered<String, Vec<Shape>>,
    spaced: Asked,
    shape_rows: Ordered<Shape, String>,
    shape_tops: Ordered<Shape, String>,
    shape_frames: Ordered<Shape, String>,
    pin_frames: Ordered<String, String>,
    pin_rows: Ordered<String, String>,
    rows_at: Ordered<String, i64>,
}

impl Lanes<'_> {
    /// What these lanes read, owned (`OwnedLanes`).
    pub fn owned(&self) -> OwnedLanes {
        OwnedLanes {
            graph: self.graph.clone(),
            nodes: self.nodes.clone(),
            caps: self.caps.clone(),
            access_choice: self.access_choice.clone(),
            placed_shapes: self.placed_shapes.to_vec(),
            placed_terminals: self.placed_terminals.clone(),
            pin_sites: self.pin_sites.clone(),
            pin_orient_alts: self.pin_orient_alts.clone(),
            drawn_by_layer: self.drawn_by_layer.clone(),
            spaced: self.spaced.clone(),
            shape_rows: self.shape_rows.clone(),
            shape_tops: self.shape_tops.clone(),
            shape_frames: self.shape_frames.clone(),
            pin_frames: self.pin_frames.clone(),
            pin_rows: self.pin_rows.clone(),
            rows_at: self.rows_at.clone(),
        }
    }
}

impl OwnedLanes {
    /// The lanes, by the rules `tech`, the lowering's own.
    pub fn lanes<'a>(&'a self, tech: &'a Tech) -> Lanes<'a> {
        Lanes {
            tech,
            graph: &self.graph,
            nodes: &self.nodes,
            caps: self.caps.clone(),
            access_choice: self.access_choice.clone(),
            placed_shapes: &self.placed_shapes,
            placed_terminals: self.placed_terminals.clone(),
            pin_sites: self.pin_sites.clone(),
            pin_orient_alts: self.pin_orient_alts.clone(),
            drawn_by_layer: self.drawn_by_layer.clone(),
            spaced: &self.spaced,
            shape_rows: &self.shape_rows,
            shape_tops: &self.shape_tops,
            shape_frames: &self.shape_frames,
            pin_frames: &self.pin_frames,
            pin_rows: &self.pin_rows,
            rows_at: &self.rows_at,
        }
    }
}

/// The pads at a node as a caller gives them (`capsf`), by option where
/// the solve chooses the cuts of what stands there.
pub type Caps<'c> = &'c dyn Fn(&str) -> Vec<Shape>;

/// One feasible escape-lane option for a nonrectangular access site: the
/// contact-box containment and obstacle-clearance differences (`edges`) and
/// the obstacle bounds (`bounds`) that hold when this lane is selected.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessLaneOption {
    pub edges: Vec<Wide>,
    pub bounds: Vec<AccessBound>,
}

/// Disjunctive escape-lane choice for a nonrectangular access site with two or
/// more surviving feasible contact boxes.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessLaneChoice {
    pub access: String,
    pub pin: String,
    pub landing: String,
    pub options: Vec<AccessLaneOption>,
    pub big: i128,
}

/// Result of evaluating native access lanes (`access_lanes`): unconditional
/// differences (`edges`), unconditional obstacle bounds (`bounds`), and
/// disjunctive escape-lane choices for nonrectangular sites with multiple
/// surviving feasible contact boxes (`choices`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessLanes {
    pub edges: Vec<Wide>,
    pub bounds: Vec<AccessBound>,
    pub choices: Vec<AccessLaneChoice>,
}

/// The bounds of the accesses' landings by native metal in their lanes,
/// including disjunctive escape-lane choices for nonrectangular sites with
/// multiple surviving feasible contact boxes (`access_lanes`).
pub fn access_lanes<S: Solver + Clone>(
    lanes: &Lanes,
    proofs: &mut Constraints<S>,
    capsf: Option<Caps>,
    only: Option<&str>,
) -> Result<AccessLanes, Error> {
    let mut result = AccessLanes::default();
    let caps_here = |n: &str| -> Vec<Shape> {
        match capsf {
            Some(f) => f(n),
            // `caps` holds every node; one that it doesn't is a bug.
            None => lanes.caps.get(n).expect("a node's pads").clone(),
        }
    };
    let grid = i128::from(lanes.tech.grid());
    let base_big = placing::big(lanes.placed_shapes);
    for access in &lanes.graph.accesses {
        if only.is_some_and(|only| access.name != only) {
            continue;
        }
        if only.is_none() && lanes.access_choice.contains_key(access.name.as_str()) {
            continue;
        }
        let lane = access_lane(lanes, proofs, access, &caps_here, only.is_some())?;
        match lane.support {
            LaneSupport::Rect { xs } => {
                let win = (
                    i128::from(lane.terminal.rect.x0),
                    i128::from(lane.terminal.rect.y0),
                    i128::from(lane.terminal.rect.x1),
                    i128::from(lane.terminal.rect.y1),
                );
                let metal = lane_metal(
                    lanes,
                    proofs,
                    access,
                    &caps_here,
                    &lane.terminal,
                    None,
                    &lane.pin_frame,
                    win,
                    xs,
                    &lane.landing,
                )?;
                lane_bounds(
                    lanes,
                    access,
                    &lane.terminal,
                    &lane.landing,
                    &metal,
                    &mut result.edges,
                    &mut result.bounds,
                )?;
            }
            LaneSupport::Nonrect {
                region,
                esc_pad,
                fit_boxes,
                surviving_boxes,
                fit_xs,
            } => {
                let frame_at = i128::from(
                    lanes
                        .rows_at
                        .get(lane.pin_frame.as_str())
                        .copied()
                        .unwrap_or(0),
                );
                let row_at = i128::from(
                    lanes
                        .rows_at
                        .get(lane.pin_row.as_str())
                        .copied()
                        .unwrap_or(0),
                );
                let ctx = NonrectLaneCtx {
                    region: &region,
                    fit_xs,
                    fit_boxes: &fit_boxes,
                    esc_pad,
                };
                let mut options: Vec<AccessLaneOption> = Vec::new();
                let mut first_geom_err: Option<String> = None;
                for &cbox in &surviving_boxes {
                    let win = (
                        cbox.lx + i128::from(esc_pad.x0),
                        cbox.ly + i128::from(esc_pad.y0),
                        cbox.hx + i128::from(esc_pad.x1),
                        cbox.hy + i128::from(esc_pad.y1),
                    );
                    let metal = match lane_metal(
                        lanes,
                        proofs,
                        access,
                        &caps_here,
                        &lane.terminal,
                        Some(&ctx),
                        &lane.pin_frame,
                        win,
                        (cbox.lx, cbox.hx),
                        &lane.landing,
                    ) {
                        Ok(m) => m,
                        Err(Error::Geometry(msg)) => {
                            first_geom_err.get_or_insert(msg);
                            continue;
                        }
                        Err(other) => return Err(other),
                    };
                    let mut opt_edges = contact_box_edges(
                        &access.name,
                        &access.pin,
                        &lane.terminal.layer,
                        &lane.pin_frame,
                        frame_at,
                        &lane.pin_row,
                        row_at,
                        cbox,
                    );
                    let mut opt_bounds = Vec::new();
                    lane_bounds(
                        lanes,
                        access,
                        &lane.terminal,
                        &lane.landing,
                        &metal,
                        &mut opt_edges,
                        &mut opt_bounds,
                    )?;
                    options.push(AccessLaneOption {
                        edges: opt_edges,
                        bounds: opt_bounds,
                    });
                }
                if options.is_empty() {
                    return Err(Error::Geometry(
                        first_geom_err.expect("nonempty surviving boxes"),
                    ));
                }
                if options.len() == 1 {
                    let only_opt = options.pop().expect("single option");
                    result.edges.extend(only_opt.edges);
                    result.bounds.extend(only_opt.bounds);
                } else {
                    let span = lane_options_diff_span(&options);
                    let big = base_big.max(span + 2 * grid).max(grid);
                    result.choices.push(AccessLaneChoice {
                        access: access.name.clone(),
                        pin: access.pin.clone(),
                        landing: access.landing.clone(),
                        options,
                        big,
                    });
                }
            }
        }
    }
    Ok(result)
}

/// The bounds of the accesses' landings by native metal in their lanes,
/// but for metal that `proofs` already prove them clear of
/// (`access_bounds`): the Constraints as the rows are placed, or the same
/// relations with the rows free (the room), where a proof holds wherever
/// they move. The pads at each node as `capsf` gives them, else `caps`';
/// those of the access `only` alone where given, else of each access but
/// those whose cuts the solve chooses (`access_choice`), which the caller
/// bounds by option. Each access's refusal in the graph's order.
pub fn access_bounds<S: Solver + Clone>(
    lanes: &Lanes,
    proofs: &mut Constraints<S>,
    capsf: Option<Caps>,
    only: Option<&str>,
) -> Result<(Vec<Wide>, Vec<AccessBound>), Error> {
    let found = access_lanes(lanes, proofs, capsf, only)?;
    Ok((found.edges, found.bounds))
}

/// Whether `segment` runs the way that `side` names, up or down.
fn runs_to(segment: &Segment, side: &EnumValue<AccessSide>) -> bool {
    match side.as_known() {
        Some(AccessSide::UP) => segment.direction.as_known() == Some(Direction::UP),
        Some(AccessSide::DOWN) => segment.direction.as_known() == Some(Direction::DOWN),
        _ => false,
    }
}

/// Closed feasible contact-point box `[lx, hx] × [ly, hy]` for `access.pin`
/// inside a nonrectangular site (zero-width or zero-height boxes permitted
/// when a pad exactly spans an arm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ContactBox {
    lx: i128,
    hx: i128,
    ly: i128,
    hy: i128,
}

/// Whether `b` contains at least one point on `grid` relative to
/// `(frame_at, row_at)` (matching `graph_footprints::rect_bounds_for_footprint`).
fn box_on_grid(b: ContactBox, frame_at: i128, row_at: i128, grid: i128) -> bool {
    let ceil_div = |n: i128| -floor_div_wide(-n, grid);
    ceil_div(b.lx - frame_at) + ceil_div(frame_at - b.hx) <= 0
        && ceil_div(b.ly - row_at) + ceil_div(row_at - b.hy) <= 0
}

/// Whether closed box `outer` completely contains closed box `inner`.
fn contains_box(outer: ContactBox, inner: ContactBox) -> bool {
    outer.lx <= inner.lx && inner.hx <= outer.hx && outer.ly <= inner.ly && inner.hy <= outer.hy
}

/// Inserts `candidate` into `boxes`, discarding it if already dominated by an
/// existing box and dropping any existing boxes it strictly dominates.
fn push_undominated(boxes: &mut Vec<ContactBox>, candidate: ContactBox) {
    if boxes
        .iter()
        .any(|&existing| contains_box(existing, candidate))
    {
        return;
    }
    boxes.retain(|&existing| !contains_box(candidate, existing));
    boxes.push(candidate);
}

/// The 4 differences keeping `pin`'s contact point `(pin.x, pin.y)` inside
/// `cbox`, moving with `frame` in x and `row` in y.
#[allow(clippy::too_many_arguments)]
fn contact_box_edges(
    access: &str,
    pin: &str,
    layer: &str,
    frame: &str,
    frame_at: i128,
    row: &str,
    row_at: i128,
    cbox: ContactBox,
) -> Vec<Wide> {
    vec![
        Wide::new(
            frame,
            &format!("{pin}.x"),
            cbox.lx - frame_at,
            &format!("{access}: nonrectangular {layer} access lane lower x"),
            &[access, pin],
        ),
        Wide::new(
            &format!("{pin}.x"),
            frame,
            frame_at - cbox.hx,
            &format!("{access}: nonrectangular {layer} access lane upper x"),
            &[access, pin],
        ),
        Wide::new(
            row,
            &format!("{pin}.y"),
            cbox.ly - row_at,
            &format!("{access}: nonrectangular {layer} access lane lower y"),
            &[access, pin],
        ),
        Wide::new(
            &format!("{pin}.y"),
            row,
            row_at - cbox.hy,
            &format!("{access}: nonrectangular {layer} access lane upper y"),
            &[access, pin],
        ),
    ]
}

/// Largest distance spread across `options` for any shared `(before, after)`
/// difference pair, used as a lower bound on big-M for disjunctive access lanes.
fn lane_options_diff_span(options: &[AccessLaneOption]) -> i128 {
    let mut bounds: Ordered<(&str, &str), (i128, i128)> = Ordered::new();
    for opt in options {
        for d in &opt.edges {
            let key = (d.before.as_str(), d.after.as_str());
            let (lo, hi) = bounds
                .get(&key)
                .copied()
                .unwrap_or((d.distance, d.distance));
            bounds.insert(key, (lo.min(d.distance), hi.max(d.distance)));
        }
    }
    bounds
        .iter()
        .map(|(_, &(lo, hi))| hi - lo)
        .max()
        .unwrap_or(0)
}

/// Identifies the escape segment's square end cap on `layer` at `access.pin`
/// (pushed identically to both `access.pin` and `access.landing` by segment
/// lowering, falling back cleanly for synthetic unit-test fixtures).
fn escape_cap(pin_pads: &[Rect], landing_caps: &[Shape], layer: &str) -> Rect {
    if let [only] = pin_pads {
        return *only;
    }
    let is_centered_square = |r: &Rect| {
        i128::from(r.x0) == -i128::from(r.x1)
            && i128::from(r.y0) == -i128::from(r.y1)
            && r.x1 == r.y1
    };
    if let Some(&shared) = pin_pads.iter().find(|r| {
        is_centered_square(r)
            && landing_caps
                .iter()
                .any(|s| s.layer == layer && s.rect == **r)
    }) {
        return shared;
    }
    pin_pads
        .iter()
        .copied()
        .filter(is_centered_square)
        .min_by_key(|r| i128::from(r.x1) - i128::from(r.x0))
        .unwrap_or(pin_pads[0])
}

/// Rectangular vs nonrectangular support geometry returned by [`access_lane`].
enum LaneSupport {
    Rect {
        xs: (i128, i128),
    },
    Nonrect {
        region: physical_interface::Region,
        esc_pad: Rect,
        fit_boxes: Vec<ContactBox>,
        surviving_boxes: Vec<ContactBox>,
        fit_xs: (i128, i128),
    },
}

/// Validated access lane geometry returned by [`access_lane`].
struct AccessLane {
    terminal: Shape,
    pin_frame: String,
    pin_row: String,
    landing: Rect,
    support: LaneSupport,
}

/// `access`'s pin's terminal, the pin's frame and row variables (`pin_frames`,
/// `pin_rows`), its feasible contact support (single interval on rectangular
/// pins, per-footprint intersected maximal-rectangle contact boxes on
/// nonrectangular sites), and the landing's envelope about its point; a
/// LayoutError for an access without a native pin, a via, a vertical side,
/// native metal of its net over its window, its straight escape, a window
/// narrower than its pads, or an envelope of vias on its landing's track.
fn access_lane<S: Solver + Clone>(
    lanes: &Lanes,
    proofs: &mut Constraints<S>,
    access: &NativeAccess,
    caps_here: &dyn Fn(&str) -> Vec<Shape>,
    for_choice_pick: bool,
) -> Result<AccessLane, Error> {
    let name = &access.name;
    let refused = |what: &str| Err(Error::Layout(format!("{name}: {what}")));
    let vertical = matches!(
        access.side.as_known(),
        Some(AccessSide::UP | AccessSide::DOWN)
    );
    let Some(terminal) = lanes.placed_terminals.get(access.pin.as_str()) else {
        return refused("access needs a native pin, via and vertical side");
    };
    if !vertical || via_of(lanes.nodes, &access.landing).is_none() {
        return refused("access needs a native pin, via and vertical side");
    }
    let terminal = terminal.clone();
    let checked_site = lanes.pin_sites.get(access.pin.as_str());
    let nonrect_site = checked_site.filter(|s| !s.region.is_rectangle());
    let covered = match checked_site {
        Some(site) => {
            let rects = lanes
                .placed_shapes
                .iter()
                .filter(|s| s.layer == terminal.layer && s.net == terminal.net)
                .map(|s| s.rect);
            physical_interface::Region::from_rects(rects)
                .is_ok_and(|metal| metal.contains_region(&site.region))
        }
        None => lanes.placed_shapes.iter().any(|s| {
            s.layer == terminal.layer && s.net == terminal.net && s.rect.contains(&terminal.rect)
        }),
    };
    if !covered {
        return refused("native access window is not covered by existing same-net metal");
    }
    let pin_frame = lanes
        .pin_frames
        .get(access.pin.as_str())
        .map_or("$zero", String::as_str)
        .to_string();
    let pin_row = lanes
        .pin_rows
        .get(access.pin.as_str())
        .map_or("$zero", String::as_str)
        .to_string();
    if !lanes.graph.segments.iter().any(|s| {
        s.start == access.pin
            && s.end == access.landing
            && s.layer == terminal.layer
            && runs_to(s, &access.side)
    }) {
        return refused("missing selected straight native escape");
    }
    // The pin has at least one pad on its layer: its escape's end, which the
    // check above holds, has one.
    let pin_pads: Vec<Rect> = caps_here(&access.pin)
        .into_iter()
        .filter(|s| s.layer == terminal.layer)
        .map(|s| s.rect)
        .collect();
    assert!(!pin_pads.is_empty(), "the escape's end on the pin's layer");
    let support = match nonrect_site {
        Some(site) => {
            let rects = site.region.maximal_rectangles();
            let grid = i128::from(lanes.tech.grid());
            let frame_at = i128::from(lanes.rows_at.get(pin_frame.as_str()).copied().unwrap_or(0));
            let row_at = i128::from(lanes.rows_at.get(pin_row.as_str()).copied().unwrap_or(0));
            let esc_pad = escape_cap(&pin_pads, &caps_here(&access.landing), &terminal.layer);

            // Validate and constrain each pad footprint at this terminal
            // independently against the site's maximal rectangle cover rather
            // than merging orthogonal shared-terminal pads into one bounding box.
            let mut pad_groups: Vec<Vec<Rect>> = Vec::new();
            for &rect in &pin_pads {
                let group = lanes
                    .pin_orient_alts
                    .get(&(access.pin.clone(), rect))
                    .cloned()
                    .unwrap_or_else(|| vec![rect]);
                if !pad_groups.contains(&group) {
                    pad_groups.push(group);
                }
            }
            let boxes_for_group = |alts: &[Rect]| -> Vec<ContactBox> {
                let mut found = Vec::new();
                for &alt in alts {
                    for r in &rects {
                        let cbox = ContactBox {
                            lx: i128::from(r.x0) - i128::from(alt.x0),
                            hx: i128::from(r.x1) - i128::from(alt.x1),
                            ly: i128::from(r.y0) - i128::from(alt.y0),
                            hy: i128::from(r.y1) - i128::from(alt.y1),
                        };
                        if box_on_grid(cbox, frame_at, row_at, grid) {
                            push_undominated(&mut found, cbox);
                        }
                    }
                }
                found
            };
            let mut fit_boxes = boxes_for_group(&pad_groups[0]);
            for group in &pad_groups[1..] {
                if fit_boxes.is_empty() {
                    break;
                }
                let group_boxes = boxes_for_group(group);
                let mut next = Vec::new();
                for &a in &fit_boxes {
                    for &b in &group_boxes {
                        let inter = ContactBox {
                            lx: a.lx.max(b.lx),
                            hx: a.hx.min(b.hx),
                            ly: a.ly.max(b.ly),
                            hy: a.hy.min(b.hy),
                        };
                        if box_on_grid(inter, frame_at, row_at, grid) {
                            push_undominated(&mut next, inter);
                        }
                    }
                }
                fit_boxes = next;
            }
            if fit_boxes.is_empty() {
                if for_choice_pick {
                    return Err(Error::Geometry(format!(
                        "{name}: native access window is narrower than its escape pad"
                    )));
                }
                return refused("native access window is narrower than its escape pad");
            }
            let fit_lx = fit_boxes.iter().map(|b| b.lx).min().expect("fit box");
            let fit_hx = fit_boxes.iter().map(|b| b.hx).max().expect("fit box");

            // Prune contact boxes already ruled out by proven pin bounds in
            // `proofs` (e.g. a horizontal arm strictly below a proven upper
            // track height) so lane discovery reads only reachable arms.
            let (base_x, base_x_at) = if proofs.pinned.contains_key(pin_frame.as_str()) {
                ("$zero", 0_i128)
            } else {
                (pin_frame.as_str(), frame_at)
            };
            let (base_y, base_y_at) = if proofs.pinned.contains_key(pin_row.as_str()) {
                ("$zero", 0_i128)
            } else {
                (pin_row.as_str(), row_at)
            };
            let pin_x = format!("{}.x", access.pin);
            let pin_y = format!("{}.y", access.pin);
            let min_dx = proofs.distance(base_x, &pin_x)?;
            let max_neg_dx = proofs.distance(&pin_x, base_x)?;
            let min_dy = proofs.distance(base_y, &pin_y)?;
            let max_neg_dy = proofs.distance(&pin_y, base_y)?;
            let px_lo = min_dx.map(|d| base_x_at + d);
            let px_hi = max_neg_dx.map(|d| base_x_at - d);
            let py_lo = min_dy.map(|d| base_y_at + d);
            let py_hi = max_neg_dy.map(|d| base_y_at - d);
            let reachable: Vec<ContactBox> = fit_boxes
                .iter()
                .copied()
                .filter(|b| {
                    let inter = ContactBox {
                        lx: px_lo.map_or(b.lx, |lo| b.lx.max(lo)),
                        hx: px_hi.map_or(b.hx, |hi| b.hx.min(hi)),
                        ly: py_lo.map_or(b.ly, |lo| b.ly.max(lo)),
                        hy: py_hi.map_or(b.hy, |hi| b.hy.min(hi)),
                    };
                    box_on_grid(inter, frame_at, row_at, grid)
                })
                .collect();
            let surviving_boxes = if reachable.is_empty() {
                fit_boxes.clone()
            } else {
                reachable
            };
            LaneSupport::Nonrect {
                region: site.region.clone(),
                esc_pad,
                fit_boxes,
                surviving_boxes,
                fit_xs: (fit_lx, fit_hx),
            }
        }
        None => {
            let pad = Rect::bounding(pin_pads.iter().copied())
                .expect("the escape's end on the pin's layer");
            let lx = i128::from(terminal.rect.x0) - i128::from(pad.x0);
            let hx = i128::from(terminal.rect.x1) - i128::from(pad.x1);
            if lx > hx {
                return refused("native access window is narrower than its escape pad");
            }
            LaneSupport::Rect { xs: (lx, hx) }
        }
    };
    // Reserve the whole landing envelope, just as an explicit order against
    // a placed object does. This is intentionally conservative across layers.
    if access
        .envelope
        .iter()
        .any(|n| via_of(lanes.nodes, n).is_none())
    {
        return refused("access envelope needs via references");
    }
    let landing_y = format!("{}.y", access.landing);
    for n in &access.envelope {
        let y = format!("{n}.y");
        if proofs.distance(&landing_y, &y)? != Some(0)
            || proofs.distance(&y, &landing_y)? != Some(0)
        {
            return refused("access envelope vias must share the collector track");
        }
    }
    // A via's pads, which its landing and its envelope's hold.
    let landing = Rect::bounding(
        std::iter::once(&access.landing)
            .chain(&access.envelope)
            .flat_map(|n| caps_here(n))
            .map(|s| s.rect),
    )
    .expect("a via's pads");
    Ok(AccessLane {
        terminal,
        pin_frame,
        pin_row,
        landing,
        support,
    })
}

/// Nonrectangular site context passed to [`lane_metal`] when evaluating one
/// feasible contact box of a multi-rectangle site.
struct NonrectLaneCtx<'a> {
    region: &'a physical_interface::Region,
    fit_xs: (i128, i128),
    fit_boxes: &'a [ContactBox],
    esc_pad: Rect,
}

/// The native metal on `access`'s pin's layer in its landing's lane that
/// `proofs` don't prove its landing clear of (`lane_metal`): below its
/// window, above it, and beside it, to the lane's left and to its right
/// (each side blocker paired with its landing x-limit).
struct LaneMetal {
    below: Vec<Shape>,
    above: Vec<Shape>,
    left: Vec<(Shape, i128)>,
    right: Vec<(Shape, i128)>,
}

/// The native metal on `access`'s pin's layer in its landing's lane, the
/// pads swept over `xs`, the least and the most x of its point, that
/// `proofs` don't prove its landing clear of (`LaneMetal`), each in the
/// order drawn. Metal beside the window, which the landing passes on no
/// side, is cleared across: it bounds the landing to the part of `xs` on
/// one side of it, a part that each such metal's place against all of `xs`
/// gives, whatever the order drawn. Two opposite bounds from the same frame
/// that leave no x between them are refused, while bounds from different
/// frames are both emitted so the solver can widen the frame gap. Metal
/// below and above the window is pruned against the narrowed lane only when
/// both the side blockers and the vertical obstacle move with `pin_frame`.
/// An UnspecifiedGeometry for metal beside the window in `pin_frame` that
/// leaves no x of `xs` clear, or metal that splits `xs` in two.
#[allow(clippy::too_many_arguments)]
fn lane_metal<S: Solver + Clone>(
    lanes: &Lanes,
    proofs: &mut Constraints<S>,
    access: &NativeAccess,
    caps_here: &dyn Fn(&str) -> Vec<Shape>,
    terminal: &Shape,
    site_ctx: Option<&NonrectLaneCtx<'_>>,
    pin_frame: &str,
    (win_x0, win_y0, win_x1, win_y1): (i128, i128, i128, i128),
    (low_x, high_x): (i128, i128),
    landing: &Rect,
) -> Result<LaneMetal, Error> {
    let tech = lanes.tech;
    let site_region = site_ctx.map(|ctx| ctx.region);
    let mut found = LaneMetal {
        below: Vec::new(),
        above: Vec::new(),
        left: Vec::new(),
        right: Vec::new(),
    };
    let frame_of = |shape: &Shape| -> &str {
        lanes
            .shape_frames
            .get(shape)
            .map_or("$zero", String::as_str)
    };
    // Whether `r` lies strictly vertically below (`Some(true)`) or above
    // (`Some(false)`) this contact box's escape window, or alongside it (`None`).
    let vertical_side = |r: &Rect| -> Option<bool> {
        if i128::from(r.y1) <= win_y0 {
            Some(true)
        } else if i128::from(r.y0) >= win_y1 {
            Some(false)
        } else {
            None
        }
    };
    let feet: Vec<(Footprint, Shape)> = caps_here(&access.landing)
        .into_iter()
        .filter(|s| s.layer == terminal.layer)
        .map(|own| {
            (
                at(&access.landing, &access.landing, &own, BTreeSet::new()),
                own,
            )
        })
        .collect();
    let (pad_x0, pad_x1) = (i128::from(landing.x0), i128::from(landing.x1));
    let swept = |(low, high): (i128, i128)| (low + pad_x0, high + pad_x1);
    let space = i128::from(tech.drawn_space(&terminal.layer, None, LeastRows::default())?);
    let drawn = lanes
        .drawn_by_layer
        .get(terminal.layer.as_str())
        .map_or(&[][..], Vec::as_slice);
    let row_of =
        |shape: &Shape| -> &str { lanes.shape_rows.get(shape).map_or("$zero", String::as_str) };
    // On checked sites, merge same-net metal per rigid `(frame, row)` group
    // into canonical maximal rectangles so access-lane joinability and
    // site-metal ownership are invariant to how child metal is subdivided into
    // rectangles.
    let is_checked_site = lanes.pin_sites.contains_key(access.pin.as_str());
    let mut same_net_groups: HashMap<(&str, &str), Vec<Rect>> = HashMap::new();
    if is_checked_site {
        for shape in drawn {
            if shape.net == terminal.net {
                same_net_groups
                    .entry((frame_of(shape), row_of(shape)))
                    .or_default()
                    .push(shape.rect);
            }
        }
    }
    let same_net_merged: HashMap<(&str, &str), Vec<Rect>> = same_net_groups
        .into_iter()
        .filter_map(|(k, rects)| {
            physical_interface::Region::from_rects(rects)
                .ok()
                .map(|reg| (k, reg.maximal_rectangles()))
        })
        .collect();
    let same_net_is_site_or_joinable =
        |shape: &Shape, vertical_obstacle: bool, xs: (i128, i128)| -> Result<bool, Error> {
            if !is_checked_site {
                return Ok(!unjoinable(
                    tech,
                    &terminal.layer,
                    &shape.rect,
                    &terminal.rect,
                    site_region,
                    vertical_obstacle,
                    xs,
                    landing,
                )?);
            }
            let key = (frame_of(shape), row_of(shape));
            let Some(mrs) = same_net_merged.get(&key) else {
                return Ok(false);
            };
            let mut ok_rects: Vec<Rect> = Vec::new();
            for mr in mrs {
                if !mr.overlaps(&shape.rect) {
                    continue;
                }
                let ok = site_region.is_some_and(|reg| reg.overlaps_interior_rect(mr))
                    || !unjoinable(
                        tech,
                        &terminal.layer,
                        mr,
                        &terminal.rect,
                        site_region,
                        vertical_obstacle,
                        xs,
                        landing,
                    )?;
                if ok {
                    ok_rects.push(*mr);
                }
            }
            Ok(!ok_rects.is_empty()
                && physical_interface::Region::from_rects(ok_rects)
                    .is_ok_and(|u| u.contains_rect(&shape.rect)))
        };
    let outside = |r: &Rect, lane: (i128, i128)| {
        i128::from(r.x1) + space <= lane.0 || lane.1 + space <= i128::from(r.x0)
    };
    let mut across: Vec<(&Shape, bool)> = Vec::new();
    for shape in drawn {
        let r = shape.rect;
        let vside = vertical_side(&r);
        let is_same_net = shape.net == terminal.net;
        // Metal of its net that belongs to the site itself (directly or as
        // part of a continuous same-frame merged piece overlapping the site)
        // is never an obstacle.
        if is_same_net && let Some(reg) = site_region {
            if reg.overlaps_interior_rect(&r) {
                continue;
            }
            if let Some(mrs) = same_net_merged.get(&(frame_of(shape), row_of(shape))) {
                let site_mrs: Vec<Rect> = mrs
                    .iter()
                    .copied()
                    .filter(|mr| mr.overlaps(&r) && reg.overlaps_interior_rect(mr))
                    .collect();
                if !site_mrs.is_empty()
                    && physical_interface::Region::from_rects(site_mrs)
                        .is_ok_and(|u| u.contains_rect(&r))
                {
                    continue;
                }
            }
        }
        let overlaps_lane = !outside(&r, swept((low_x, high_x)));
        // On a multi-box nonrectangular site, an obstacle strictly outside this
        // arm's lane but inside another arm's x-band (either in the same frame
        // or alongside this arm's window across frames) still needs a
        // non-tightening horizontal bound so `held_bounds` in the draw pass
        // proves clearance even if `settle` picks an overlapping elbow rectangle.
        let overlaps_site_elsewhere = !overlaps_lane
            && site_ctx.is_some_and(|ctx| {
                ctx.fit_boxes.len() > 1
                    && (frame_of(shape) == pin_frame || vside.is_none())
                    && !outside(&r, swept(ctx.fit_xs))
            });
        if is_same_net {
            if overlaps_lane {
                if same_net_is_site_or_joinable(shape, vside.is_some(), (low_x, high_x))? {
                    continue;
                }
            } else if overlaps_site_elsewhere {
                let ctx = site_ctx.expect("nonrect ctx");
                let any_vside = ctx.fit_boxes.iter().any(|b| {
                    i128::from(r.y1) <= b.ly + i128::from(ctx.esc_pad.y0)
                        || i128::from(r.y0) >= b.hy + i128::from(ctx.esc_pad.y1)
                });
                if same_net_is_site_or_joinable(shape, any_vside, ctx.fit_xs)? {
                    continue;
                }
            } else if same_net_is_site_or_joinable(shape, vside.is_some(), (low_x, high_x))? {
                continue;
            }
        }
        // Metal outside the landing's lane needn't be proven clear: the
        // bound is for what it lands between. As the proof would first,
        // check the differences, whose cycle is the error.
        if !feet.is_empty() {
            proofs.check_differences()?;
        }
        if !overlaps_lane && !overlaps_site_elsewhere {
            continue;
        }
        let mut needed_gap = space;
        if !feet.is_empty() {
            let mut clear = true;
            for (foot, own) in &feet {
                let theirs = moving(
                    &proofs.pinned,
                    "native",
                    shape,
                    lanes.shape_rows,
                    lanes.shape_tops,
                    lanes.rows_at,
                    lanes.shape_frames,
                );
                let gap = lanes
                    .spaced
                    .between(tech, &shape.layer, &terminal.net, &shape.net)?
                    .max(wide_space(
                        tech,
                        &shape.layer,
                        placing::narrowest(&r),
                        &format!(
                            "{}: native {} ({}) {r}",
                            access.name, shape.layer, shape.net
                        ),
                    )?)
                    .max(wide_space(
                        tech,
                        &own.layer,
                        placing::narrowest(&own.rect),
                        &format!(
                            "{}: its landing's {} pad {}",
                            access.name, own.layer, own.rect
                        ),
                    )?);
                needed_gap = needed_gap.max(i128::from(gap));
                let is_sep = if site_ctx.is_some() {
                    lane_separated(
                        proofs,
                        foot,
                        &theirs,
                        gap.into(),
                        access.side.as_known(),
                        vside,
                    )?
                } else {
                    separated(proofs, foot, &theirs, gap.into(), None)?
                };
                if clear && !is_sep {
                    clear = false;
                }
            }
            if clear {
                // An authored relation already selects a safe side. Do not
                // add a stronger cross-layer envelope margin to that proven
                // clearance.
                continue;
            }
        }
        if !overlaps_lane {
            if i128::from(r.x1) + space <= low_x + pad_x0 {
                let limit = (i128::from(r.x1) + needed_gap - pad_x0).min(low_x);
                found.left.push((shape.clone(), limit));
            } else {
                let limit = (i128::from(r.x0) - needed_gap - pad_x1).max(high_x);
                found.right.push((shape.clone(), limit));
            }
            continue;
        }
        if let Some(is_below) = vside {
            across.push((shape, is_below));
            continue;
        }
        // Beside the window: the most x left of it, and the least right of
        // it, at which the landing's pads keep the space from it. Each is
        // read against all of `xs`, so that no order of the metal drawn
        // splits them or closes them where another order would not.
        let left_most = i128::from(r.x0) - space - pad_x1;
        let right_least = i128::from(r.x1) + space - pad_x0;
        let (left_clear, right_clear) = (left_most >= low_x, right_least <= high_x);
        let same_frame = frame_of(shape) == pin_frame;
        let words = format!(
            "{}: native {} ({}) {r}",
            access.name, shape.layer, shape.net
        );
        match (left_clear, right_clear) {
            (false, false) if !same_frame && i128::from(r.x0) >= win_x1 => {
                found.right.push((shape.clone(), left_most));
            }
            (false, false) if !same_frame && i128::from(r.x1) <= win_x0 => {
                found.left.push((shape.clone(), right_least));
            }
            (false, false) => {
                return Err(Error::Geometry(format!(
                    "{words} obstructs the selected access lane alongside its window; select \
                     another native window"
                )));
            }
            (true, true) => {
                return Err(Error::Geometry(format!(
                    "{words} splits the selected access lane alongside its window in two; \
                     select another native window"
                )));
            }
            (true, false) => found.right.push((shape.clone(), left_most)),
            (false, true) => found.left.push((shape.clone(), right_least)),
        }
    }
    // Two opposite side blockers in the same frame can never separate by frame
    // motion, so if they leave no x between them the lane is impossible.
    // Blockers from different frames stay emitted so the solver can widen
    // the frame gap.
    let mut left_by_frame: Ordered<&str, Vec<(&Shape, i128)>> = Ordered::new();
    for (shape, limit) in &found.left {
        left_by_frame
            .setdefault(frame_of(shape), Vec::new)
            .push((shape, *limit));
    }
    let mut right_by_frame: Ordered<&str, Vec<(&Shape, i128)>> = Ordered::new();
    for (shape, limit) in &found.right {
        right_by_frame
            .setdefault(frame_of(shape), Vec::new)
            .push((shape, *limit));
    }
    for (frame, left_in) in left_by_frame.iter() {
        let Some(right_in) = right_by_frame.get(frame) else {
            continue;
        };
        let (left, low_f) =
            first_max_sided(left_in, |s, lim| (lim, s.net.clone(), s.rect.y0, s.rect.y1));
        let (right, high_f) = first_min_sided(right_in, |s, lim| {
            (lim, s.net.clone(), s.rect.y0, s.rect.y1)
        });
        if low_f > high_f {
            return Err(Error::Geometry(format!(
                "{}: native {} ({}) {} and native {} ({}) {} leave the selected access lane \
                 alongside its window no room between them; select another native window",
                access.name, left.layer, left.net, left.rect, right.layer, right.net, right.rect
            )));
        }
    }
    // Narrow the sweep for vertical obstacles only by side blockers in
    // `pin_frame` (and only for vertical obstacles also in `pin_frame`), so
    // all three move rigidly together under any frame motion.
    let (mut safe_low, mut safe_high) = (low_x, high_x);
    for (shape, limit) in found.left.iter().filter(|(s, _)| frame_of(s) == pin_frame) {
        let _ = shape;
        safe_low = safe_low.max(*limit);
    }
    for (shape, limit) in found.right.iter().filter(|(s, _)| frame_of(s) == pin_frame) {
        let _ = shape;
        safe_high = safe_high.min(*limit);
    }
    let safe_pin = (safe_low, safe_high);
    for (shape, is_below) in across {
        let xs = if frame_of(shape) == pin_frame {
            safe_pin
        } else {
            (low_x, high_x)
        };
        let r = shape.rect;
        if shape.net == terminal.net
            && (site_region.is_some_and(|reg| reg.overlaps_interior_rect(&r))
                || same_net_is_site_or_joinable(shape, true, xs)?)
        {
            continue;
        }
        if outside(&r, swept(xs)) {
            continue;
        }
        if is_below {
            found.below.push(shape.clone());
        } else {
            found.above.push(shape.clone());
        }
    }
    Ok(found)
}

/// Whether `proofs` already proves `foot` and its vertical escape segment clear
/// of `theirs` by `gap`: horizontal separation always clears both; vertical
/// separation below `theirs` clears a downward escape only when `theirs` lies
/// above the pin window (`vside == Some(false)`), and vertical separation above
/// `theirs` clears an upward escape only when `theirs` lies below the pin
/// window (`vside == Some(true)`).
fn lane_separated<S: Solver + Clone>(
    proofs: &mut Constraints<S>,
    foot: &Footprint,
    theirs: &Footprint,
    gap: i128,
    side: Option<AccessSide>,
    vside: Option<bool>,
) -> Result<bool, metric::Error> {
    let allow_below = side != Some(AccessSide::DOWN) || vside == Some(false);
    let allow_above = side != Some(AccessSide::UP) || vside == Some(true);
    let mut dirs: [(&Expr, &Expr); 4] = [
        (&theirs.x0, &foot.x1),
        (&foot.x0, &theirs.x1),
        (&theirs.y0, &foot.y1),
        (&foot.y0, &theirs.y1),
    ];
    let mut count = 2;
    if allow_below {
        dirs[count] = (&theirs.y0, &foot.y1);
        count += 1;
    }
    if allow_above {
        dirs[count] = (&foot.y0, &theirs.y1);
        count += 1;
    }
    for metric in [false, true] {
        for &(low, high) in &dirs[..count] {
            if proven(proofs, low, high, gap, metric)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// First `(shape, limit)` in `entries` whose key is greatest.
fn first_max_sided<'a, K: Ord>(
    entries: &[(&'a Shape, i128)],
    key: impl Fn(&Shape, i128) -> K,
) -> (&'a Shape, i128) {
    let mut best = entries[0];
    for &entry in &entries[1..] {
        if key(entry.0, entry.1) > key(best.0, best.1) {
            best = entry;
        }
    }
    best
}

/// First `(shape, limit)` in `entries` whose key is least.
fn first_min_sided<'a, K: Ord>(
    entries: &[(&'a Shape, i128)],
    key: impl Fn(&Shape, i128) -> K,
) -> (&'a Shape, i128) {
    let mut best = entries[0];
    for &entry in &entries[1..] {
        if key(entry.0, entry.1) < key(best.0, best.1) {
            best = entry;
        }
    }
    best
}

/// The first of `shapes` whose key is the greatest, not the last, as
/// `Iterator::max_by_key` would give: of shapes whose keys tie, which may
/// differ in layer or y0, the bound's record and its reason name the first
/// in `shapes`' order (proposals/done/lowering_in_rust.md, "Exactness").
fn first_max<K: Ord>(shapes: &[Shape], key: impl Fn(&Shape) -> K) -> &Shape {
    let mut best = &shapes[0];
    for s in &shapes[1..] {
        if key(s) > key(best) {
            best = s;
        }
    }
    best
}

/// The first of `shapes` whose key is the least, as `first_max` takes the
/// first of the greatest.
fn first_min<K: Ord>(shapes: &[Shape], key: impl Fn(&Shape) -> K) -> &Shape {
    let mut best = &shapes[0];
    for s in &shapes[1..] {
        if key(s) < key(best) {
            best = s;
        }
    }
    best
}

/// `edges` and `bounds` with `access`'s landing kept above the highest of
/// the metal below its window and below the lowest of that above it, each
/// from the offset of the row that the metal is of, and right of the
/// rightmost of the metal beside the window to the lane's left and left of
/// the leftmost of that to its right, each from the offset of the frame that
/// the metal is of (`LaneMetal`). A bound's limit is refused past the 64
/// bits in which its record holds it, as its message does, before the
/// record holds it (`limit_of`).
fn lane_bounds(
    lanes: &Lanes,
    access: &NativeAccess,
    terminal: &Shape,
    landing: &Rect,
    metal: &LaneMetal,
    edges: &mut Vec<Wide>,
    bounds: &mut Vec<AccessBound>,
) -> Result<(), Error> {
    let space = i128::from(
        lanes
            .tech
            .drawn_space(&terminal.layer, None, LeastRows::default())?,
    );
    let mut bounded = |obstacle: &Shape, side: BoundSide, limit: i128| -> Result<(), Error> {
        let bound = AccessBound {
            access: access.name.clone(),
            obstacle: obstacle.clone(),
            side,
            limit: limit_of(access, obstacle, side_word(side), limit)?,
        };
        // A bound across, in x, moves with the obstacle's frame, one in y
        // with its row.
        let of = if crosswise(side) {
            lanes.shape_frames
        } else {
            lanes.shape_rows
        };
        let (moving, at) = moves_with(of, lanes.rows_at, obstacle);
        edges.push(bound_edge(&bound, &access.landing, &moving, i128::from(at)));
        bounds.push(bound);
        Ok(())
    };
    let LaneMetal {
        below,
        above,
        left,
        right,
    } = metal;
    if !below.is_empty() {
        let obstacle = first_max(below, |s| (s.rect.y1, s.net.clone(), s.rect.x0, s.rect.x1));
        let limit = i128::from(obstacle.rect.y1) + space - i128::from(landing.y0);
        bounded(obstacle, BoundSide::Above, limit)?;
    }
    if !above.is_empty() {
        let obstacle = first_min(above, |s| (s.rect.y0, s.net.clone(), s.rect.x0, s.rect.x1));
        let limit = i128::from(obstacle.rect.y0) - space - i128::from(landing.y1);
        bounded(obstacle, BoundSide::Below, limit)?;
    }
    let mut left_by_frame: Ordered<&str, Vec<(&Shape, i128)>> = Ordered::new();
    for (s, limit) in left {
        let frame = lanes.shape_frames.get(s).map_or("$zero", String::as_str);
        left_by_frame.setdefault(frame, Vec::new).push((s, *limit));
    }
    for (_, shapes) in left_by_frame.iter() {
        let (obstacle, limit) =
            first_max_sided(shapes, |s, lim| (lim, s.net.clone(), s.rect.y0, s.rect.y1));
        bounded(obstacle, BoundSide::Right, limit)?;
    }
    let mut right_by_frame: Ordered<&str, Vec<(&Shape, i128)>> = Ordered::new();
    for (s, limit) in right {
        let frame = lanes.shape_frames.get(s).map_or("$zero", String::as_str);
        right_by_frame.setdefault(frame, Vec::new).push((s, *limit));
    }
    for (_, shapes) in right_by_frame.iter() {
        let (obstacle, limit) =
            first_min_sided(shapes, |s, lim| (lim, s.net.clone(), s.rect.y0, s.rect.y1));
        bounded(obstacle, BoundSide::Left, limit)?;
    }
    Ok(())
}

/// How a bound's reason and its refusal name its `side`.
fn side_word(side: BoundSide) -> &'static str {
    match side {
        BoundSide::Above => "above",
        BoundSide::Below => "below",
        BoundSide::Left => "left of",
        BoundSide::Right => "right of",
    }
}

/// Whether a bound on `side` holds its landing in x, beside the window,
/// rather than in y.
fn crosswise(side: BoundSide) -> bool {
    matches!(side, BoundSide::Left | BoundSide::Right)
}

/// The variable that `shape` moves with by `of`, a row's or a frame's
/// offset, `$zero` where none, and its value among `offsets`, 0 of
/// `$zero` (`moves_with`). A guard ring's piece whose top stands by the row
/// above (`Lanes::shape_tops`) is read by its own row alone, and no bound
/// misses that top: the ring's column, from tap to tap, stands alongside
/// the window of an access in a row that the ring surrounds, which is
/// proven clear of it by `placing::moving`, which reads the top, or refused
/// (`lane_metal`); and of an access of a row outside the ring whose lane
/// meets the column, the bound is by the column's end piece, its top tap's
/// below the access, whose top moves with its own row, or its bottom tap's
/// above it, whose bottom does (lowering_objective.md's step 5).
fn moves_with(
    of: &Ordered<Shape, String>,
    offsets: &Ordered<String, i64>,
    shape: &Shape,
) -> (String, i64) {
    let variable = of.get(shape).map_or("$zero", String::as_str).to_string();
    let at = offsets.get(variable.as_str()).copied().unwrap_or(0);
    (variable, at)
}

/// The difference that holds the landing of `bound`'s access, the node
/// `landing`, its point's y, or its x where the bound is across, on its
/// side of its obstacle, from the variable `moving` that the obstacle
/// moves with, a row's offset or a frame's, `at` where the bound stands
/// (`bound_edge`), with the reason that names the bound.
fn bound_edge(bound: &AccessBound, landing: &str, moving: &str, at: i128) -> Wide {
    let limit = i128::from(bound.limit);
    let o = &bound.obstacle;
    let point = format!(
        "{landing}.{}",
        if crosswise(bound.side) { "x" } else { "y" }
    );
    let (before, after, distance) = match bound.side {
        BoundSide::Above | BoundSide::Right => (moving, point.as_str(), limit - at),
        BoundSide::Below | BoundSide::Left => (point.as_str(), moving, at - limit),
    };
    Wide::new(
        before,
        after,
        distance,
        &format!(
            "{}: access {} native {} ({}) {}",
            bound.access,
            side_word(bound.side),
            o.layer,
            o.net,
            o.rect
        ),
        &[&bound.access],
    )
}

/// `bounds`, of `lanes`' accesses as `access_bounds` read them, each with
/// the variables that its obstacle moves with and their values there
/// (`landing_bounds`), which a decision carries for the draw pass to hold
/// (`held_bounds`).
pub fn landing_bounds(lanes: &Lanes, bounds: &[AccessBound]) -> Vec<LandingBound> {
    bounds
        .iter()
        .map(|bound| {
            let (row, row_offset) = moves_with(lanes.shape_rows, lanes.rows_at, &bound.obstacle);
            let (frame, frame_offset) =
                moves_with(lanes.shape_frames, lanes.rows_at, &bound.obstacle);
            LandingBound {
                bound: bound.clone(),
                row,
                row_offset,
                frame,
                frame_offset,
            }
        })
        .collect()
}

/// The bounds `held` that a decide pass read (`landing_bounds`), where
/// `lanes`' rows and frames stand (`held_bounds`): each moved by as much as
/// the offsets that its obstacle moves with moved since it was read, with
/// the difference that holds its access's landing there, from the row's
/// offset, which is the one that the decide pass held; the bounds in their
/// order. A LayoutError where a bound names an access that `lanes`' graph
/// lacks, or a variable that its rows and frames lack, and where a moved
/// bound passes the 64 bits in which its message holds it.
pub fn held_bounds(
    lanes: &Lanes,
    held: &[LandingBound],
) -> Result<(Vec<Wide>, Vec<AccessBound>), Error> {
    let (mut edges, mut bounds) = (Vec::new(), Vec::new());
    for h in held {
        let name = &h.bound.access;
        let Some(access) = lanes.graph.accesses.iter().find(|a| a.name == *name) else {
            return Err(Error::Layout(format!(
                "decided bound of access {}: the graph has no such access",
                ledare_literals::quoted(name)
            )));
        };
        let offset = |variable: &str| -> Result<i128, Error> {
            if variable == "$zero" {
                return Ok(0);
            }
            match lanes.rows_at.get(variable) {
                Some(&at) => Ok(i128::from(at)),
                None => Err(Error::Layout(format!(
                    "decided bound of access {}: {} names no row's or frame's offset",
                    ledare_literals::quoted(name),
                    ledare_literals::quoted(variable)
                ))),
            }
        };
        let (row_at, frame_at) = (offset(&h.row)?, offset(&h.frame)?);
        let (dx, dy) = (
            frame_at - i128::from(h.frame_offset),
            row_at - i128::from(h.row_offset),
        );
        let r = h.bound.obstacle.rect;
        let moved = [(r.x0, dx), (r.y0, dy), (r.x1, dx), (r.y1, dy)]
            .map(|(edge, by)| i64::try_from(i128::from(edge) + by).ok());
        // A bound across moves with its obstacle's frame, in x; one in y
        // with its row.
        let across = crosswise(h.bound.side);
        let limit = i64::try_from(i128::from(h.bound.limit) + if across { dx } else { dy }).ok();
        let (Some(limit), [Some(x0), Some(y0), Some(x1), Some(y1)]) = (limit, moved) else {
            return Err(Error::Layout(format!(
                "decided bound of access {}: moved with its obstacle's row by {dy} nm and its \
                 frame by {dx} nm, past the 64 bits in which its message holds it",
                ledare_literals::quoted(name)
            )));
        };
        let bound = AccessBound {
            obstacle: Shape {
                rect: Rect::new(x0, y0, x1, y1),
                ..h.bound.obstacle.clone()
            },
            limit,
            ..h.bound.clone()
        };
        let (moving, at) = if across {
            (&h.frame, frame_at)
        } else {
            (&h.row, row_at)
        };
        edges.push(bound_edge(&bound, &access.landing, moving, at));
        bounds.push(bound);
    }
    Ok((edges, bounds))
}

/// `access`'s landing's bound `side` the native `obstacle`, `limit`,
/// refused where it passes the 64 bits in which its record and its message
/// hold it.
fn limit_of(
    access: &NativeAccess,
    obstacle: &Shape,
    side: &str,
    limit: i128,
) -> Result<i64, Error> {
    i64::try_from(limit).map_err(|_| {
        Error::Layout(format!(
            "{}: a bound of {limit} nm {side} native {} ({}) {}, past the 64 bits in which its \
             message holds it",
            access.name, obstacle.layer, obstacle.net, obstacle.rect
        ))
    })
}

/// Whether `node` is a boundary on a side that `axis` crosses.
pub fn across(node: Option<&Node>, axis: &str) -> bool {
    match boundary_of(node) {
        None => false,
        Some(b) => {
            axis == if matches!(side_name(&b.side), "top" | "bottom") {
                "y"
            } else {
                "x"
            }
        }
    }
}

/// A free end of a straight run that its wire may stand past
/// (`OverhangEnd`; graph.proto's `Segment.start_overhang`, `end_overhang`):
/// the solve's variable of the wire's far end's point along the run, on
/// `axis`, "x" or "y", past `node`, the run's end there, the run's `high`
/// end where set, its low else; the run's end segment, its layer, net and
/// width.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverhangEnd {
    pub variable: String,
    pub segment: String,
    pub node: String,
    pub layer: String,
    pub net: String,
    pub axis: &'static str,
    pub high: bool,
    pub wide: i128,
}

/// How a correspondence relates a pair's two coordinates on an axis
/// (`Relating`): reflected about a free centre, by its variable; reflected
/// to a total, the sum of the two, with the rows that it moves with; or
/// alike.
enum Relating {
    About(String),
    Total(i128, Vec<String>),
    Alike,
}

/// The relations of `graph`'s correspondences (`correspondences`): each
/// pair's points reflected about the centre of its two native pins, which
/// moves with their rows (`pin_rows`, across the frames `pin_frames`), or
/// about a free centre, or alike where the transform keeps the axis, each
/// of their rows carrying the correspondence's name; and so each wire's far
/// end past a pair's node (`overhangs`) with its image's past the other's,
/// the way that the transform turns it, as an image's wire stands past it
/// as far. A LayoutError for a correspondence that the lowering refuses, or
/// where a wire stands past one of a pair's nodes and no image's past the
/// other the way that the transform turns it, and a ConstraintError of a
/// reflection off the grid; a total narrows to the 64 bits of the
/// Constraints.
/// Whether the exact canonical site regions of two terminals match under
/// `transform` (`"mirror_x"`, `"mirror_y"`, or `"half_turn"`). Returns `true`
/// immediately when neither terminal carries a checked site in `pin_sites`.
fn site_regions_mirror(
    ta: &Shape,
    sa: Option<&lowered_rows::SiteInfo>,
    tb: &Shape,
    sb: Option<&lowered_rows::SiteInfo>,
    transform: &str,
    same_frame: bool,
    same_row: bool,
) -> bool {
    if sa.is_none() && sb.is_none() {
        return true;
    }
    if ta.layer != tb.layer {
        return false;
    }
    let wa = i128::from(ta.rect.x1) - i128::from(ta.rect.x0);
    let wb = i128::from(tb.rect.x1) - i128::from(tb.rect.x0);
    let ha = i128::from(ta.rect.y1) - i128::from(ta.rect.y0);
    let hb = i128::from(tb.rect.y1) - i128::from(tb.rect.y0);
    if wa != wb || ha != hb {
        return false;
    }
    let reflects_x = matches!(transform, "mirror_x" | "half_turn");
    let reflects_y = matches!(transform, "mirror_y" | "half_turn");
    if !reflects_x && same_frame && (ta.rect.x0 != tb.rect.x0 || ta.rect.x1 != tb.rect.x1) {
        return false;
    }
    if !reflects_y && same_row && (ta.rect.y0 != tb.rect.y0 || ta.rect.y1 != tb.rect.y1) {
        return false;
    }
    let reg_a = match sa {
        Some(s) => s.region.clone(),
        None => match physical_interface::Region::from_bounds(
            ta.rect.x0, ta.rect.y0, ta.rect.x1, ta.rect.y1,
        ) {
            Ok(r) => r,
            Err(_) => return false,
        },
    };
    let reg_b = match sb {
        Some(s) => s.region.clone(),
        None => match physical_interface::Region::from_bounds(
            tb.rect.x0, tb.rect.y0, tb.rect.x1, tb.rect.y1,
        ) {
            Ok(r) => r,
            Err(_) => return false,
        },
    };
    let sum_x = reflects_x.then(|| i128::from(ta.rect.x0) + i128::from(tb.rect.x1));
    let sum_y = reflects_y.then(|| i128::from(ta.rect.y0) + i128::from(tb.rect.y1));
    let dx = if reflects_x {
        0
    } else {
        i128::from(tb.rect.x0) - i128::from(ta.rect.x0)
    };
    let dy = if reflects_y {
        0
    } else {
        i128::from(tb.rect.y0) - i128::from(ta.rect.y0)
    };
    reg_a
        .reflect(sum_x, sum_y)
        .and_then(|r| r.translate(dx, dy))
        .ok()
        .as_ref()
        == Some(&reg_b)
}

#[allow(clippy::too_many_arguments)]
pub fn correspondences<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    terminals: &Ordered<String, Shape>,
    pin_sites: &Ordered<String, lowered_rows::SiteInfo>,
    pin_rows: &Ordered<String, String>,
    pin_frames: &Ordered<String, String>,
    rows_at: &Ordered<String, i64>,
    overhangs: &[OverhangEnd],
) -> Result<(), Error> {
    // A node's point, following `Via.at` chains to any underlying pin or junction.
    let point = |name: &str| -> String {
        let mut cur = name;
        while let Some(Kind::Via(v)) = nodes.get(cur).and_then(|n| n.kind.as_ref()) {
            match v.at.as_deref() {
                Some(next) if next != cur => cur = next,
                _ => break,
            }
        }
        cur.to_string()
    };
    let names: HashSet<&str> = graph
        .correspondences
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    if names.len() != graph.correspondences.len() {
        return Err(Error::Layout("correspondences need unique names".into()));
    }
    for c in &graph.correspondences {
        let transform = transform_name(&c.transform);
        if c.name.is_empty() || c.pairs.is_empty() || transform.is_empty() {
            return Err(Error::Layout(format!(
                "{}: correspondence needs pairs and a supported transform",
                c.name
            )));
        }
        // An unset `about`, which the decoding refuses, reads as two empty
        // names, which no terminal has.
        let about = c.about.as_option().cloned().unwrap_or_default();
        let (p, q) = (about.first.as_str(), about.second.as_str());
        let (Some(first_shape), Some(second_shape)) = (terminals.get(p), terminals.get(q)) else {
            return Err(Error::Layout(format!(
                "{}: about must name two native pins",
                c.name
            )));
        };
        if !site_regions_mirror(
            first_shape,
            pin_sites.get(p),
            second_shape,
            pin_sites.get(q),
            transform,
            pin_frames.get(p) == pin_frames.get(q),
            pin_rows.get(p) == pin_rows.get(q),
        ) {
            return Err(Error::Layout(format!(
                "{}: about pins {p} and {q} have exact site regions that are not {transform} \
                 images of each other",
                c.name
            )));
        }
        let (first, second) = (first_shape.rect, second_shape.rect);
        // The rows that the centre moves with across them: those of its
        // pins; and across the frames, their frames.
        let about_rows: Vec<String> = [p, q]
            .iter()
            .filter_map(|n| pin_rows.get(*n).cloned())
            .collect();
        let about_frames: Vec<String> = [p, q]
            .iter()
            .filter_map(|n| pin_frames.get(*n).cloned())
            .collect();
        let free: Vec<&str> = c
            .free
            .iter()
            .filter_map(|a| match a.as_known() {
                Some(Axis::X) => Some("x"),
                Some(Axis::Y) => Some("y"),
                _ => None,
            })
            .collect();
        for pair in &c.pairs {
            let (a, b) = (pair.first.as_str(), pair.second.as_str());
            let (Some(one), Some(other)) = (nodes.get(a), nodes.get(b)) else {
                return Err(Error::Layout(format!(
                    "{}: unknown counterpart {a}, {b}",
                    c.name
                )));
            };
            let (one, other) = (boundary_of(Some(one)), boundary_of(Some(other)));
            if (one.is_some() || other.is_some())
                && !match (one, other) {
                    (Some(one), Some(other)) => {
                        match (one.side.as_known(), c.transform.as_known()) {
                            (Some(side), Some(t)) => {
                                transformed_side(side, t) == other.side.as_known()
                            }
                            _ => false,
                        }
                    }
                    _ => false,
                }
            {
                return Err(Error::Layout(format!(
                    "{}: {a} and {b}: a boundary's counterpart under {transform} is a \
                     boundary on the side it mirrors to",
                    c.name
                )));
            }
            let site_pins = |name: &str| -> Vec<(String, bool)> {
                let pt = point(name);
                let mut found: Vec<(String, bool)> = Vec::new();
                if terminals.contains_key(&pt) {
                    found.push((pt.clone(), false));
                }
                for acc in &graph.accesses {
                    if point(&acc.landing) == pt
                        && terminals.contains_key(acc.pin.as_str())
                        && !found.iter().any(|(p, is_acc)| p == &acc.pin && *is_acc)
                    {
                        found.push((acc.pin.clone(), true));
                    }
                }
                found
            };
            let (pins_a, pins_b) = (site_pins(a), site_pins(b));
            let mut site_pairs: Vec<(String, String)> = Vec::new();
            for (pa, acc_a) in &pins_a {
                let ta = terminals.get(pa.as_str()).expect("site pin terminal");
                let matched: Vec<&String> = pins_b
                    .iter()
                    .filter(|(pb, acc_b)| {
                        *acc_b == *acc_a
                            && terminals
                                .get(pb.as_str())
                                .is_some_and(|tb| tb.layer == ta.layer)
                    })
                    .map(|(pb, _)| pb)
                    .collect();
                if matched.is_empty() && pin_sites.contains_key(pa.as_str()) {
                    return Err(Error::Layout(format!(
                        "{}: {a} and {b} have exact site regions that are not {transform} images \
                         of each other",
                        c.name
                    )));
                }
                for pb in matched {
                    site_pairs.push((pa.clone(), pb.clone()));
                }
            }
            for (pb, acc_b) in &pins_b {
                if !pin_sites.contains_key(pb.as_str()) {
                    continue;
                }
                let tb = terminals.get(pb.as_str()).expect("site pin terminal");
                if !pins_a.iter().any(|(pa, acc_a)| {
                    *acc_a == *acc_b
                        && terminals
                            .get(pa.as_str())
                            .is_some_and(|ta| ta.layer == tb.layer)
                }) {
                    return Err(Error::Layout(format!(
                        "{}: {a} and {b} have exact site regions that are not {transform} images \
                         of each other",
                        c.name
                    )));
                }
            }
            for (pa, pb) in &site_pairs {
                if let (Some(ta), Some(tb)) =
                    (terminals.get(pa.as_str()), terminals.get(pb.as_str()))
                    && !site_regions_mirror(
                        ta,
                        pin_sites.get(pa.as_str()),
                        tb,
                        pin_sites.get(pb.as_str()),
                        transform,
                        pin_frames.get(pa.as_str()) == pin_frames.get(pb.as_str()),
                        pin_rows.get(pa.as_str()) == pin_rows.get(pb.as_str()),
                    )
                {
                    return Err(Error::Layout(format!(
                        "{}: {a} and {b} have exact site regions that are not {transform} images \
                         of each other",
                        c.name
                    )));
                }
            }
            let wide = |v: i64| i128::from(v);
            for (axis, twice_total) in [
                (
                    "x",
                    wide(first.x0) + wide(first.x1) + wide(second.x0) + wide(second.x1),
                ),
                (
                    "y",
                    wide(first.y0) + wide(first.y1) + wide(second.y0) + wide(second.y1),
                ),
            ] {
                if [a, b].iter().any(|n| across(nodes.get(*n), axis)) {
                    // A boundary is at the cell's edge across its side, where
                    // everything else puts it: no image moves it.
                    continue;
                }
                // A pair of a node with itself holds it on the centre.
                let (mate, whose) = if a != b {
                    (b, "their")
                } else {
                    ("its own image,", "its")
                };
                let named = format!("{}: {transform} {a}, {mate}", c.name);
                let reflects = transform == "half_turn" || transform == format!("mirror_{axis}");
                let relating = if reflects && free.contains(&axis) {
                    Relating::About(format!("$centre.{}.{axis}", c.name))
                } else if reflects {
                    if twice_total % 2 != 0 {
                        return Err(Error::Constraint(metric::Error::held(
                            Held::ReflectionGrid,
                            &format!("{named} about {p}, {q} ({axis})"),
                        )));
                    }
                    let rows = if axis == "y" {
                        &about_rows
                    } else {
                        &about_frames
                    };
                    // `rows_at` holds every row's and frame's offset; a pin's
                    // row without one is a bug.
                    let moved: i128 = rows
                        .iter()
                        .map(|r| i128::from(*rows_at.get(r.as_str()).expect("an offset")))
                        .sum();
                    Relating::Total(floor_div_wide(twice_total, 2) - moved, rows.clone())
                } else {
                    Relating::Alike
                };
                for (pa, pb) in &site_pairs {
                    // Only nonrectangular checked sites tie the correspondence's
                    // axis/centre to their exact site regions; rectangular sites
                    // have no arms or cavities that fix a free symmetry axis, so
                    // routed attachment points stay free to choose an on-grid
                    // centre even when the rectangular pin midpoint is half-grid.
                    let has_nonrect = pin_sites
                        .get(pa.as_str())
                        .is_some_and(|s| s.region.single_rect().is_none())
                        || pin_sites
                            .get(pb.as_str())
                            .is_some_and(|s| s.region.single_rect().is_none());
                    if !has_nonrect {
                        continue;
                    }
                    let (Some(ta), Some(tb)) =
                        (terminals.get(pa.as_str()), terminals.get(pb.as_str()))
                    else {
                        continue;
                    };
                    let (a0, b0, b1, movers) = if axis == "x" {
                        (ta.rect.x0, tb.rect.x0, tb.rect.x1, pin_frames)
                    } else {
                        (ta.rect.y0, tb.rect.y0, tb.rect.y1, pin_rows)
                    };
                    let m_a = movers.get(pa.as_str());
                    let m_b = movers.get(pb.as_str());
                    let moved_at = |v: Option<&String>| {
                        v.map_or(0_i128, |n| {
                            i128::from(*rows_at.get(n.as_str()).expect("an offset"))
                        })
                    };
                    let (m_a_at, m_b_at) = (moved_at(m_a), moved_at(m_b));
                    match &relating {
                        Relating::About(centre) => {
                            // Constrain the paired checked site regions
                            // themselves to reflect about the correspondence's
                            // solved free centre:
                            //   2 * centre - M_a - M_b == (a0 + b1) - m_a_at - m_b_at.
                            let mut terms: Vec<(String, i64)> = vec![(centre.clone(), 2)];
                            if let Some(ma) = m_a {
                                terms.push((ma.clone(), -1));
                            }
                            if let Some(mb) = m_b {
                                terms.push((mb.clone(), -1));
                            }
                            let total = wide(a0) + wide(b1) - m_a_at - m_b_at;
                            constraints.summed_sourced(
                                &terms,
                                total,
                                &format!(
                                    "{named}: exact site regions reflected about {whose} free \
                                     centre ({axis})"
                                ),
                                &[a.to_string(), b.to_string()],
                                &c.name,
                            )?;
                        }
                        Relating::Total(corr_total, about_movers) => {
                            // Constrain the paired checked site regions'
                            // reflection sum to match the correspondence's
                            // reflection sum about `(p, q)`:
                            //   sum(about_movers) - M_a - M_b == (a0 + b1 - m_a_at - m_b_at) - corr_total.
                            let mut coeffs: Ordered<String, i64> = Ordered::new();
                            for r in about_movers {
                                let v = coeffs.get(r.as_str()).copied().unwrap_or(0) + 1;
                                coeffs.insert(r.clone(), v);
                            }
                            for m in [m_a, m_b].into_iter().flatten() {
                                let v = coeffs.get(m.as_str()).copied().unwrap_or(0) - 1;
                                coeffs.insert(m.clone(), v);
                            }
                            let terms: Vec<(String, i64)> = coeffs
                                .iter()
                                .filter(|(_, coeff)| **coeff != 0)
                                .map(|(n, &coeff)| (n.clone(), coeff))
                                .collect();
                            let rhs = (wide(a0) + wide(b1) - m_a_at - m_b_at) - *corr_total;
                            if terms.is_empty() && rhs != 0 {
                                return Err(Error::Layout(format!(
                                    "{}: {a} and {b} have exact site regions that are not \
                                     {transform} images of each other about {p} and {q}",
                                    c.name
                                )));
                            }
                            if !terms.is_empty() {
                                constraints.summed_sourced(
                                    &terms,
                                    rhs,
                                    &format!(
                                        "{named}: exact site regions reflected about {p}, {q} \
                                         ({axis})"
                                    ),
                                    &[a, b, p, q].map(String::from),
                                    &c.name,
                                )?;
                            }
                        }
                        Relating::Alike => {
                            if m_a != m_b {
                                let mut terms: Vec<(String, i64)> = Vec::new();
                                if let Some(ma) = m_a {
                                    terms.push((ma.clone(), 1));
                                }
                                if let Some(mb) = m_b {
                                    terms.push((mb.clone(), -1));
                                }
                                let rhs = (wide(b0) - m_b_at) - (wide(a0) - m_a_at);
                                constraints.summed_sourced(
                                    &terms,
                                    rhs,
                                    &format!("{named}: exact site regions alike in {axis}"),
                                    &[a.to_string(), b.to_string()],
                                    &c.name,
                                )?;
                            }
                        }
                    }
                }
                let mut relate = |one: &str, two: &str, what: &str| -> Result<(), Error> {
                    let named = format!("{named}{what}");
                    match &relating {
                        Relating::About(centre) => constraints.reflected_about(
                            one,
                            two,
                            centre,
                            &format!("{named} about {whose} free centre ({axis})"),
                            &[a.to_string(), b.to_string()],
                            &c.name,
                        ),
                        Relating::Total(total, rows) => constraints.reflected(
                            one,
                            two,
                            *total,
                            &format!("{named} about {p}, {q} ({axis})"),
                            &[a, b, p, q].map(String::from),
                            rows,
                            &c.name,
                        )?,
                        Relating::Alike => constraints.equal(
                            one,
                            two,
                            &format!("{named} alike in {axis}"),
                            &[a.to_string(), b.to_string()],
                            &c.name,
                        )?,
                    }
                    Ok(())
                };
                relate(&format!("{a}.{axis}"), &format!("{b}.{axis}"), "")?;
                // Each wire's far end past one of the pair along the axis,
                // with its image's past the other, the way that the
                // transform turns it: its high end's image a low one where
                // the transform reflects the axis.
                let past = |node: &str| -> Vec<&OverhangEnd> {
                    overhangs
                        .iter()
                        .filter(|e| e.axis == axis && point(&e.node) == point(node))
                        .collect()
                };
                for (from, to) in [(a, b), (b, a)] {
                    for end in past(from) {
                        let high = if reflects { !end.high } else { end.high };
                        let image = past(to)
                            .into_iter()
                            .find(|e| e.layer == end.layer && e.high == high);
                        let Some(image) = image else {
                            return Err(Error::Layout(format!(
                                "{}: {transform} {from}, {to}: {}'s wire stands past {from} \
                                 along {axis}, but no wire of {} stands past {to} the way that \
                                 {transform} turns it",
                                c.name, end.segment, end.layer
                            )));
                        };
                        if from == a && end.variable != image.variable {
                            relate(
                                &end.variable,
                                &image.variable,
                                ", the far ends of their wires",
                            )?;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// The layers that an order keeps a footprint's shapes apart on, the order's
/// layers and those of the two that a gap is cached by.
type GapKey = (Vec<String>, Option<Vec<String>>, Option<Vec<String>>);

/// What `order_differences` reads of a lowering's (`OrderSpaces`): its
/// rules, each object's footprints (`extents`), each segment's own (`own`,
/// of an order of its items' own shapes), the rooms of each object's end
/// pads, which it keeps from other nets' shapes (`rooms`), what widens some, the objects'
/// layers and spaces of their own, the space that a layerless object keeps,
/// the stated spaces and the clusters' gaps; and its caches, of the space
/// between two layers' shapes and of the wide metal's space at a width.
pub struct OrderSpaces<'a> {
    pub tech: &'a Tech,
    pub extents: Ordered<String, Vec<Footprint>>,
    pub own: Ordered<String, Vec<Footprint>>,
    pub rooms: Ordered<String, Vec<Footprint>>,
    pub widened_by: &'a Ordered<String, String>,
    pub objects: &'a Ordered<String, Object>,
    pub default_space: i64,
    pub spaced: &'a Asked,
    pub clustered: Clusters,
    pub gaps: RefCell<HashMap<GapKey, Option<i64>>>,
    pub wide: RefCell<HashMap<(String, i128), i64>>,
    /// The width at which an order reads each routed shape for its wide
    /// metal's space, its piece's where its layer reads pieces
    /// (`placing::PieceWidths`).
    pub widths: PieceWidths,
}

/// A shape's layer; an object's own, none of an object that stands for no
/// layer (`Object::no_layers`), else None: every layer.
fn layers_of(objects: &Ordered<String, Object>, f: &Footprint) -> Option<Vec<String>> {
    if !f.layer.is_empty() {
        return Some(vec![f.layer.clone()]);
    }
    match objects.get(f.owner.as_str()) {
        Some(o) if o.no_layers => Some(Vec::new()),
        Some(o) if !o.layers.is_empty() => Some(o.layers.clone()),
        _ => None,
    }
}

/// The combined layers of one side's selected footprints in an unscoped order:
/// `None` where any footprint belongs to a layerless placed object (stands for
/// every layer), `Some(vec![])` where every footprint stands for no layer, else
/// the sorted unique layers across those footprints.
fn item_layers<'a>(
    objects: &Ordered<String, Object>,
    footprints: impl IntoIterator<Item = &'a Footprint>,
) -> Option<Vec<String>> {
    let mut layers = BTreeSet::new();
    for f in footprints {
        let ls = layers_of(objects, f)?;
        layers.extend(ls);
    }
    Some(layers.into_iter().collect())
}

/// The words of an order's direction.
fn order_word(order: &SpatialOrder) -> Option<&'static str> {
    match order.direction.as_known() {
        Some(OrderDirection::LEFT_TO_RIGHT) => Some("left of"),
        Some(OrderDirection::BOTTOM_TO_TOP) => Some("below"),
        Some(OrderDirection::TOP_TO_BOTTOM) => Some("above"),
        _ => None,
    }
}

/// Non-room difference metadata retained for an open-order choice option
/// (`order_differences_with`), so `sides::without_dominated` can drop near
/// pairs whose separation is algebraically implied by every option of an
/// open-order choice in both the decide and draw passes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderBound {
    pub before: String,
    pub after: String,
    pub distance: i128,
    /// The spacing `kept` added to `high.offset - low.offset` to produce
    /// `distance`, so `distance - kept` recovers the exact edge-offset term.
    pub kept: i128,
    /// The Draw-stable spacing floor: `kept` computed without `first_faces` /
    /// `second_faces` `wide_space` contributions (which can shrink in Draw when
    /// a choice pad with one fixed wide span and one variable narrow span
    /// resolves to a narrow rectangle).
    pub base_kept: i128,
    /// Whether an explicit object spacing of zero (`own_space == 0`) overrode
    /// the layer and `wide_space` gap in `order_differences`.
    pub zero_override: bool,
    pub across: bool,
    pub first_owner: String,
    pub first_layer: String,
    pub first_net: String,
    pub first_edges: [Expr; 4],
    pub first_faces: bool,
    pub second_owner: String,
    pub second_layer: String,
    pub second_net: String,
    pub second_edges: [Expr; 4],
    pub second_faces: bool,
}

/// The differences that `order` states, as `Constraints::add` takes them
/// (`order_differences`): every pair of its items' shapes, of a segment its
/// own alone where the order is of its items' own (`order.own`), kept the
/// space that the order's layers and theirs ask (`order_gap`), each
/// shape's wide metal's where it faces the other on its layer, a shape of
/// that layer or an object that stands for it, an object's own, a stated
/// space and a cluster's gap, the largest. Panics on an item that `extents` doesn't hold, or a
/// direction of no order, a bug: its callers check both first
/// (`graph_orders`).
pub fn order_differences(
    spaces: &OrderSpaces,
    order: &SpatialOrder,
    label: &str,
) -> Result<Vec<Wide>, Error> {
    order_differences_into(spaces, order, label, None)
}

/// [`order_differences`] alongside the non-room [`OrderBound`]s that each
/// pair of footprints states (`order_differences_with`), used by
/// `open_orders` when building choices so `sides::without_dominated` can
/// identify pairs already separated across every option of a choice.
pub fn order_differences_with(
    spaces: &OrderSpaces,
    order: &SpatialOrder,
    label: &str,
) -> Result<(Vec<Wide>, Vec<OrderBound>), Error> {
    let mut bounds = Vec::new();
    let diffs = order_differences_into(spaces, order, label, Some(&mut bounds))?;
    Ok((diffs, bounds))
}

fn order_differences_into(
    spaces: &OrderSpaces,
    order: &SpatialOrder,
    label: &str,
    mut bounds: Option<&mut Vec<OrderBound>>,
) -> Result<Vec<Wide>, Error> {
    let tech = spaces.tech;
    let wide_space = |f: &Footprint| -> Result<i64, Error> {
        if !tech.is_conductor(&f.layer) {
            return Ok(0);
        }
        // The rules take the width in 64 bits: refused past them, before
        // they take it (`wide_space`). A stub of a wide plate, where the
        // decks hold the plate's merged metal wide whole, at the plate's.
        let width = spaces.widths.width(f);
        let key = (f.layer.clone(), width);
        if let Some(&found) = spaces.wide.borrow().get(&key) {
            return Ok(found);
        }
        let found = wide_space(
            tech,
            &f.layer,
            width,
            &format!("{label}: {}'s {}", f.owner, f.layer),
        )?;
        spaces.wide.borrow_mut().insert(key, found);
        Ok(found)
    };
    let word = order_word(order).expect("an order of a supported direction");
    let on = if order.layers.is_empty() {
        String::new()
    } else {
        format!(" on {}", order.layers.join(", "))
    };
    let shapes = |item: &str| -> &Vec<Footprint> {
        let found = if order.own {
            spaces.own.get(item)
        } else {
            None
        };
        found.unwrap_or_else(|| spaces.extents.get(item).expect("an item's footprints"))
    };
    // The rooms of an item's end pads, but of a segment's own shapes.
    let rooms = |item: &str| -> &[Footprint] {
        if order.own && spaces.own.contains_key(item) {
            return &[];
        }
        spaces.rooms.get(item).map_or(&[], Vec::as_slice)
    };
    let x = routing_ir::axis(order) == "x";
    let top_down = order.direction.as_known() == Some(OrderDirection::TOP_TO_BOTTOM);
    let no_tight = BTreeSet::new();
    let mut out = Vec::new();
    for (a, b) in routing_ir::edges(order) {
        let sizes: String = [&a, &b]
            .iter()
            .filter_map(|item| {
                spaces
                    .widened_by
                    .get(item.as_str())
                    .map(|by| format!(", {item} {by}"))
            })
            .collect();
        // `edges` give each pair the lower or the left first, whichever way
        // the order runs: a top-to-bottom order's pair is said as the order
        // says it, the upper above the lower.
        let pair = if top_down {
            format!("{b} {word} {a}")
        } else {
            format!("{a} {word} {b}")
        };
        let reason = format!("{label}: {pair}{on}{sizes}");
        // Every pair of the items' shapes, then each room of an end pad
        // with the other item's shapes and rooms of other nets, which it
        // keeps apart as a pad, though the lowering draws no room
        // (decisions/routing.md, "The lowering keeps the room of
        // the end pad ...").
        let mut pairs: Vec<(&Footprint, &Footprint, Option<&Footprint>)> = Vec::new();
        for first in shapes(&a) {
            for second in shapes(&b) {
                pairs.push((first, second, None));
            }
        }
        let kept = |room: &Footprint, other: &Footprint| {
            room.net != other.net && spaces.spaced.room_kept(&room.net, &other.net)
        };
        for room in rooms(&a) {
            for second in shapes(&b).iter().chain(rooms(&b)) {
                if kept(room, second) {
                    pairs.push((room, second, Some(room)));
                }
            }
        }
        for first in shapes(&a) {
            for room in rooms(&b) {
                if kept(room, first) {
                    pairs.push((first, room, Some(room)));
                }
            }
        }
        let (a_layers, b_layers) = if order.layers.is_empty() {
            (
                item_layers(spaces.objects, pairs.iter().map(|&(first, _, _)| first)),
                item_layers(spaces.objects, pairs.iter().map(|&(_, second, _)| second)),
            )
        } else {
            (None, None)
        };
        for (first, second, room) in pairs {
            let reason = match room {
                None => reason.clone(),
                Some(room) => end_room_words(&reason, room),
            };
            let first_layers = layers_of(spaces.objects, first);
            let second_layers = layers_of(spaces.objects, second);
            let (gap_first, gap_second) = if order.layers.is_empty() {
                match (&first_layers, &second_layers) {
                    (None, Some(ls)) if !ls.is_empty() => (None, b_layers.clone()),
                    (Some(ls), None) if !ls.is_empty() => (a_layers.clone(), None),
                    _ => (first_layers, second_layers),
                }
            } else {
                (first_layers, second_layers)
            };
            let key: GapKey = (order.layers.clone(), gap_first, gap_second);
            // Whether a shape of a layer of its own faces the other on that
            // layer, where the order separates them: a shape of the layer,
            // or an object that stands for it, alone, as a child's metal on
            // a routing metal does, or among others, as a row's
            // bound does.
            let faces = |f: &Footprint, other: &Option<Vec<String>>| {
                !f.layer.is_empty()
                    && other
                        .as_ref()
                        .is_some_and(|layers| layers.contains(&f.layer))
                    && (order.layers.is_empty() || order.layers.contains(&f.layer))
            };
            let (first_faces, second_faces) = (faces(first, &key.2), faces(second, &key.1));
            let cached = spaces.gaps.borrow().get(&key).copied();
            let gap = match cached {
                Some(gap) => gap,
                None => {
                    let gap = order_gap(
                        tech,
                        &order.layers,
                        key.1.as_deref(),
                        key.2.as_deref(),
                        spaces.default_space,
                    )?;
                    spaces.gaps.borrow_mut().insert(key, gap);
                    gap
                }
            };
            let Some(mut gap) = gap else {
                continue;
            };
            let mut base_gap = gap;
            // A shape of its own layer keeps its wide metal's space from
            // what it faces there, an object that stands for the layer too;
            // an object keeps its own (`own_space`), which of a child's wide
            // metal, and of a row of cells' bound by the cells' metal at its
            // edge, is the wide metal's.
            if first_faces {
                gap = gap.max(wide_space(first)?);
            }
            if second_faces {
                gap = gap.max(wide_space(second)?);
            }
            let mut why = reason.clone();
            let (own, of) = own_space(spaces.objects, &order.layers, first, second);
            let touching = !of.is_empty() && own == 0;
            if own > gap || touching {
                gap = own;
                why = format!("{reason}, {} um apart on {of}", um(own.into()));
            }
            if own > base_gap || touching {
                base_gap = own;
            }
            let (spacing_layer, least) = if !first.layer.is_empty() && !second.layer.is_empty() {
                (
                    first.layer.as_str(),
                    spacings::least(spaces.spaced, first, second),
                )
            } else if !touching {
                let (shape, other) = if !first.layer.is_empty() {
                    (first, second)
                } else {
                    (second, first)
                };
                let found = (!shape.layer.is_empty())
                    .then(|| spaces.objects.get(other.owner.as_str()))
                    .flatten()
                    .filter(|o| o.layers.is_empty() && !o.no_layers)
                    .and_then(|o| {
                        if !o.net.is_empty() {
                            spacings::between_nets(spaces.spaced, &shape.layer, &shape.net, &o.net)
                        } else {
                            spacings::from_unknown_net(spaces.spaced, &shape.layer, &shape.net)
                        }
                    });
                (shape.layer.as_str(), found)
            } else {
                ("", None)
            };
            if let Some(least) = least {
                if least.distance > gap {
                    gap = least.distance;
                    why = format!(
                        "{reason}, {} um apart on {} by {}",
                        um(gap.into()),
                        spacing_layer,
                        least.by
                    );
                }
                if least.distance > base_gap {
                    base_gap = least.distance;
                }
            }
            // Exact from here, as the arrays' gap may pass 64 bits,
            // which the Constraints refuse where they hold the
            // difference.
            let mut gap = i128::from(gap);
            let mut base_gap = i128::from(base_gap);
            let array = spaces
                .clustered
                .gap(first, second, &no_tight)
                .max(spaces.clustered.before_gap(first, second, &no_tight))
                .max(spaces.clustered.before_gap(second, first, &no_tight));
            if array > gap {
                gap = array;
                let on_layer = if first.layer.is_empty() {
                    &second.layer
                } else {
                    &first.layer
                };
                why = format!(
                    "{reason}, {} um apart on {on_layer} as cuts of an array",
                    um(gap)
                );
            }
            if array > base_gap {
                base_gap = array;
            }
            let (high, low) = if x {
                (&first.x1, &second.x0)
            } else {
                (&first.y1, &second.y0)
            };
            let kept = if touching {
                gap
            } else {
                gap.max(tech.grid().into())
            };
            let base_kept = if touching {
                base_gap
            } else {
                base_gap.max(tech.grid().into())
            };
            let distance = high.offset - low.offset + kept;
            if let Some(collected) = bounds.as_deref_mut()
                && room.is_none()
            {
                collected.push(OrderBound {
                    before: high.variable.clone(),
                    after: low.variable.clone(),
                    distance,
                    kept,
                    base_kept,
                    zero_override: touching,
                    across: x,
                    first_owner: first.owner.clone(),
                    first_layer: first.layer.clone(),
                    first_net: first.net.clone(),
                    first_edges: [
                        first.x0.clone(),
                        first.y0.clone(),
                        first.x1.clone(),
                        first.y1.clone(),
                    ],
                    first_faces,
                    second_owner: second.owner.clone(),
                    second_layer: second.layer.clone(),
                    second_net: second.net.clone(),
                    second_edges: [
                        second.x0.clone(),
                        second.y0.clone(),
                        second.x1.clone(),
                        second.y1.clone(),
                    ],
                    second_faces,
                });
            }
            out.push(Wide {
                before: high.variable.clone(),
                after: low.variable.clone(),
                distance,
                reason: why,
                names: vec![a.clone(), b.clone()],
            });
        }
    }
    Ok(out)
}

/// `reason`, a relation's, with the room of the end pad that it keeps
/// apart (`end_room_words`), and the statement that releases it, as the
/// relaxed space's words name `least_spaces` (`spacings::DRAWN`).
pub fn end_room_words(reason: &str, room: &Footprint) -> String {
    format!(
        "{reason}{END_ROOM}{}'s end pad on {}, which {} would release",
        room.owner,
        room.layer,
        releasing(&room.net, &room.layer, &[&room.owner])
    )
}

/// The statement that releases the rooms of the end pads of `vias`, of
/// net `net`, on `layer` (`releasing`), as Python writes it: `at` a name,
/// or a tuple of several.
pub fn releasing(net: &str, layer: &str, vias: &[&str]) -> String {
    let at = match vias {
        [via] => ledare_literals::quoted(via),
        _ => format!(
            "({})",
            vias.iter()
                .map(|v| ledare_literals::quoted(v))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    format!(
        "no_end_pads({}, layers={}, at={at}, why=...)",
        ledare_literals::quoted(net),
        ledare_literals::quoted(layer)
    )
}

/// The differences of the graph's orders but `held`'s (`graph_orders`),
/// each checked: a supported direction, items that it names once, each an
/// object with shapes, on the order's layers where it names them. Each
/// row's source is its order's name, so that a client finds the order by
/// it, as a procedural layout's drawing finds an unlabelled order's place
/// in the script.
pub fn graph_orders<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    graph: &Graph,
    spaces: &OrderSpaces,
    held: &[SpatialOrder],
) -> Result<(), Error> {
    for (i, order) in graph.orders.iter().enumerate() {
        let label = routing_ir::labelled(order, i);
        if order_word(order).is_none() {
            return Err(Error::Layout(format!("{label}: unsupported direction")));
        }
        let distinct: HashSet<&String> = order.items.iter().collect();
        if order.items.is_empty() || distinct.len() != order.items.len() {
            return Err(Error::Layout(format!(
                "{label}: list must be nonempty without repeated objects"
            )));
        }
        for name in &order.items {
            if spaces
                .extents
                .get(name.as_str())
                .is_none_or(|e| e.is_empty())
            {
                return Err(Error::Layout(format!(
                    "{label}: unknown or empty object {name}"
                )));
            }
        }
        if !order.layers.is_empty() {
            for name in &order.items {
                let on_layers = spaces
                    .extents
                    .get(name.as_str())
                    .expect("an item's footprints")
                    .iter()
                    .any(|f| match layers_of(spaces.objects, f) {
                        None => true,
                        Some(on) => on.iter().any(|l| order.layers.contains(l)),
                    });
                if !on_layers {
                    return Err(Error::Layout(format!(
                        "{label}: {name} has no shape on {}",
                        order.layers.join(", ")
                    )));
                }
            }
        }
        if held.iter().any(|h| same_order(h, order)) {
            continue;
        }
        for d in order_differences(spaces, order, &label)? {
            add(constraints, &d, &order.name)?;
        }
    }
    Ok(())
}

/// The differences that `within` states of `held`, its item's own shapes
/// as a pass draws them, in `object`, the object's footprint
/// (`within_differences`), as `Constraints::add` takes them, each naming
/// the item and the object: the held shapes, those on the within's layers
/// where it names them, across x between the object's left and right
/// edges, and at an end flush with that edge. Of each variable at which the
/// held shapes' edges on a side stand, the outermost, which the others at
/// it follow: at or right of the object's left edge, and at or left of its
/// right edge, each distance exact, which `Constraints::add` rounds up to
/// the grid as the edge's bound needs. At an end, the held shapes' edges
/// there stand at one variable, which is held at the object's edge less
/// their outermost offset, rounded inward to `grid`, by two differences
/// with one reason in place of that edge's bound: their edge stands at the
/// object's, or less than a grid step inside it where their offset leaves
/// the object's edge off the grid, where an equality to the edge itself,
/// which `Constraints::add` rounds both ways, would leave no point. A
/// LayoutError where no held shape is on the within's layers, so that it
/// would hold nothing. The reasons name the item's sizes where
/// `widened_by` says why they are wider, as an order's do. Panics where, at
/// an end, the held shapes' edges there stand at several variables, a bug:
/// the assembly gives a via's shapes about its point and a segment's wire
/// between its ends' points (`graph_footprints::withins`).
pub fn within_differences(
    within: &Within,
    held: &[Footprint],
    object: &Footprint,
    label: &str,
    widened_by: &Ordered<String, String>,
    grid: i64,
) -> Result<Vec<Wide>, Error> {
    let (item, name) = (&within.item, &within.object);
    let on = if within.layers.is_empty() {
        String::new()
    } else {
        format!(" on {}", within.layers.join(", "))
    };
    let held: Vec<&Footprint> = held
        .iter()
        .filter(|f| within.layers.is_empty() || within.layers.contains(&f.layer))
        .collect();
    if held.is_empty() {
        return Err(Error::Layout(format!("{label}: {item} has no shape{on}")));
    }
    let sizes = widened_by
        .get(item.as_str())
        .map_or(String::new(), |by| format!(", {item} {by}"));
    let names = vec![item.clone(), name.clone()];
    let wide = |before: &str, after: &str, distance: i128, reason: &str| Wide {
        before: before.into(),
        after: after.into(),
        distance,
        reason: reason.into(),
        names: names.clone(),
    };
    // Of each variable, the outermost offset of the held shapes' edges on
    // a side, in the order in which the variables come: the least on the
    // left, the greatest on the right.
    let outermost = |edge: fn(&Footprint) -> &Expr, least: bool| {
        let mut found: Ordered<String, i128> = Ordered::new();
        for f in &held {
            let e = edge(f);
            let kept = found.get(e.variable.as_str()).copied();
            let outer = match kept {
                Some(o) if least => o.min(e.offset),
                Some(o) => o.max(e.offset),
                None => e.offset,
            };
            found.insert(e.variable.clone(), outer);
        }
        found
    };
    let lefts = outermost(|f| &f.x0, true);
    let rights = outermost(|f| &f.x1, false);
    let (left, right) = (&object.x0, &object.x1);
    let grid = i128::from(grid);
    let end = within.end.as_known();
    // At an end, its one variable and the shapes' outermost offset there.
    let one = |edges: &Ordered<String, i128>| -> (String, i128) {
        let mut each = edges.iter();
        match (each.next(), each.next()) {
            (Some((variable, &offset)), None) => (variable.clone(), offset),
            _ => panic!("{label}: {item}'s held edges at an end stand at one variable"),
        }
    };
    let mut out = Vec::new();
    if end == Some(End::LEFT) {
        let (variable, offset) = one(&lefts);
        // The least multiple of the grid at which the shapes' edge stands
        // at or right of the object's.
        let at = -floor_div_wide(offset - left.offset, grid) * grid;
        let why = format!("{label}: {item} at {name}'s left end{on}{sizes}");
        out.push(wide(&left.variable, &variable, at, &why));
        out.push(wide(&variable, &left.variable, -at, &why));
    } else {
        let why = format!("{label}: {item} within {name}, at or right of its left end{on}{sizes}");
        for (variable, &offset) in lefts.iter() {
            out.push(wide(&left.variable, variable, left.offset - offset, &why));
        }
    }
    if end == Some(End::RIGHT) {
        let (variable, offset) = one(&rights);
        // The greatest multiple of the grid at which the shapes' edge
        // stands at or left of the object's.
        let at = floor_div_wide(right.offset - offset, grid) * grid;
        let why = format!("{label}: {item} at {name}'s right end{on}{sizes}");
        out.push(wide(&right.variable, &variable, at, &why));
        out.push(wide(&variable, &right.variable, -at, &why));
    } else {
        let why = format!("{label}: {item} within {name}, at or left of its right end{on}{sizes}");
        for (variable, &offset) in rights.iter() {
            out.push(wide(variable, &right.variable, offset - right.offset, &why));
        }
    }
    Ok(out)
}

/// The differences that `within` states of its item's points, `points`,
/// the variables at which they stand, each between the left and the right
/// edge of `object`, whatever its end and its layers
/// (`within_point_differences`), each naming the item and the object: of
/// every point, at or right of the left edge, then of every point, at or
/// left of the right edge. Each distance is the edge's offset, exact,
/// which `Constraints::add` rounds up to the grid, as it rounds an edge's
/// bound in `within_differences`, so that the point, which stands on the
/// grid, stands inside an edge off it. Two forms state them:
///
/// - a within by its points (`Within.points`): a via's or a junction's
///   point, or a segment's two ends' points, the points that it joins, in
///   every pass, as a point depends on no room for a via's cuts;
/// - a within of a via's shapes in a pass that draws its pads before the
///   lowering knows its room for its cuts, the single-cut pass's,
///   `whatever_its_cuts`: at any room, the via's pads and cuts stand about
///   its point, their outermost edges either side of it, so the point
///   stands within the object wherever its held shapes do; the pass's own
///   pads, one cut's, are no bound of the final ones, which may be
///   narrower along x (gf180mcuD's unlanded m2 pad is 520 nm wide at one
///   cut and 380 at two along y), and an end's flush edge depends on the
///   room taken.
///
/// The reasons say "its point" of one variable and "its points" of more,
/// and "whatever its cuts" where `whatever_its_cuts` says so.
pub fn within_point_differences(
    within: &Within,
    points: &[String],
    object: &Footprint,
    label: &str,
    whatever_its_cuts: bool,
) -> Vec<Wide> {
    let (item, name) = (&within.item, &within.object);
    let names = vec![item.clone(), name.clone()];
    let its = if points.len() > 1 {
        "its points"
    } else {
        "its point"
    };
    let cuts = if whatever_its_cuts {
        ", whatever its cuts"
    } else {
        ""
    };
    let left = format!("{label}: {item} within {name}, {its} at or right of its left end{cuts}");
    let right = format!("{label}: {item} within {name}, {its} at or left of its right end{cuts}");
    let mut out = Vec::new();
    for x in points {
        out.push(Wide {
            before: object.x0.variable.clone(),
            after: x.clone(),
            distance: object.x0.offset,
            reason: left.clone(),
            names: names.clone(),
        });
    }
    for x in points {
        out.push(Wide {
            before: x.clone(),
            after: object.x1.variable.clone(),
            distance: -object.x1.offset,
            reason: right.clone(),
            names: names.clone(),
        });
    }
    out
}

/// The two differences that `distance` states of its items' points, at the
/// variables `first` and `second`, its first item's x and its second's, or
/// their y where it holds them across y (`Distance.across_y`)
/// (`distance_differences`): each at most `most` past the other, `most`
/// rounded down to `grid`, on which the points stand, so that a bound off
/// the grid holds the points within it rather than past it; the first's
/// row, then the second's, each naming both items, as `Constraints::add`
/// takes them, its reason saying "left of" across x and "below" across y.
/// Neither keeps anything apart: each is an upper bound of the points'
/// distance, of either sign, which no separation reads but as the
/// difference that it is (decisions/routing.md, "Two items of the graph are
/// held at most a distance apart, across x or across y, by the IR's own
/// relation, ...").
pub fn distance_differences(
    distance: &Distance,
    first: &str,
    second: &str,
    label: &str,
    grid: i64,
) -> Vec<Wide> {
    let grid = i128::from(grid);
    let most = floor_div_wide(i128::from(distance.most), grid) * grid;
    let (a, b) = (&distance.first, &distance.second);
    let names = vec![a.clone(), b.clone()];
    let side = if distance.across_y {
        "below"
    } else {
        "left of"
    };
    let reason = |left: &str, right: &str| {
        format!(
            "{label}: {left} at most {} nm {side} {right}, by their points",
            distance.most
        )
    };
    vec![
        // first.x >= second.x - most: the first at most `most` left of
        // the second, or across y, first.y >= second.y - most, below it.
        Wide {
            before: second.into(),
            after: first.into(),
            distance: -most,
            reason: reason(a, b),
            names: names.clone(),
        },
        Wide {
            before: first.into(),
            after: second.into(),
            distance: -most,
            reason: reason(b, a),
            names,
        },
    ]
}

/// A coordinate that the graph's typed objects fix, rather than the solve:
/// a node, its axis, its value in nm and why.
pub type Anchor = (String, &'static str, i128, String);

/// Computes the anchor point `(x, y, end_word)` for one [`ContinuationAnchor`],
/// inset along the strip by `min(w/2, d - w/2)` from the outward edge and
/// centred across the strip.
pub fn anchor_point(anchor: &ContinuationAnchor) -> (i128, i128, &'static str) {
    let t = anchor.strip;
    let half = floor_div_wide(i128::from(anchor.width), 2);
    let middle_x = floor_div_wide(i128::from(t.x0) + i128::from(t.x1), 2);
    let middle_y = floor_div_wide(i128::from(t.y0) + i128::from(t.y1), 2);
    let (x0, y0, x1, y1) = (
        i128::from(t.x0),
        i128::from(t.y0),
        i128::from(t.x1),
        i128::from(t.y1),
    );
    let inset = half.min(anchor.depth - half);
    match anchor.outward {
        "left" => (x0 + inset, middle_y, "left"),
        "right" => (x1 - inset, middle_y, "right"),
        "down" => (middle_x, y0 + inset, "bottom"),
        _ => (middle_x, y1 - inset, "top"),
    }
}

/// The coordinates that the graph's typed objects fix, rather than the
/// solve (`anchors`): every continuation anchor starts at its strip's outward
/// end, at its middle across, inset by `min(w/2, d - w/2)` along the strip;
/// and a boundary that ends an exported wire at the edge where the schematic
/// joins the port stands where the parameters state the port's pin along that
/// edge, as does the boundary of the run that a run's export makes the pin,
/// or of a segment among an export's parts, whether its first member is a
/// segment or a pin.
pub fn anchors(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    runs: &[Vec<Segment>],
    continuation_anchors: &[ContinuationAnchor],
) -> Vec<Anchor> {
    let mut found: Vec<Anchor> = Vec::new();
    for anchor in continuation_anchors {
        let (x, y, end) = anchor_point(anchor);
        let target = if anchor.from_pin {
            anchor.offer_label.as_str()
        } else {
            anchor.source.as_str()
        };
        let reason = format!(
            "{}: at the {end} end of {target}, which {} continues",
            anchor.pin, anchor.first_segment
        );
        found.push((anchor.pin.clone(), "x", x, reason.clone()));
        found.push((anchor.pin.clone(), "y", y, reason));
    }
    let positions = &request.placed.pin_positions;
    let edges = &request.circuit.edges;
    let named: HashMap<&str, &Segment> = graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s))
        .collect();
    for export in &graph.exports {
        let (Some(&position), Some(edge)) = (
            positions.get(export.net.as_str()),
            edges.get(export.net.as_str()),
        ) else {
            continue;
        };
        // The export's segments, its first member's (its run's, with
        // `run`) where it is one, a pin's being none.
        let mut exported: Vec<&Segment> = match named.get(export.segment.as_str()) {
            // The runs hold every segment; one that none holds is a bug.
            Some(_) if export.run => runs
                .iter()
                .find(|r| r.iter().any(|s| s.name == export.segment))
                .expect("a run of every segment")
                .iter()
                .collect(),
            Some(&segment) => vec![segment],
            None => Vec::new(),
        };
        // The pin's other members that are segments, a rail's pieces to
        // the edges among them, whatever its first member is: each
        // continues the pin's rail on its middle line (`Export.parts`, as
        // the reading holds them), so its boundary at the edge stands at the
        // pin's centre along it.
        exported.extend(
            export
                .parts
                .iter()
                .filter_map(|p| named.get(p.as_str()).copied()),
        );
        let edge = edge.name();
        for s in exported {
            for end in [&s.start, &s.end] {
                if let Some(b) = boundary_of(nodes.get(end.as_str()))
                    && side_name(&b.side) == edge
                {
                    let axis = if matches!(edge, "top" | "bottom") {
                        "x"
                    } else {
                        "y"
                    };
                    let reason = format!(
                        "{end}: {}'s pin at the cell's {edge} edge, where the parameters \
                         state it, {axis} = {} um",
                        export.net,
                        um(position.into())
                    );
                    found.push((end.clone(), axis, position.into(), reason));
                }
            }
        }
    }
    found
}

/// Refuse a landing whose cuts the rules keep a space from the cuts of the
/// vias on its track — segment endpoints and sibling landings sharing its
/// straight run (or single via) — of another layer (`unstacked`): where a
/// process doesn't stack vias, the landing stands in one gap between contacts,
/// which nothing says, and the lowering doesn't choose.
pub fn unstacked(
    tech: &Tech,
    landings: &Ordered<String, Via>,
    tracks: &Ordered<String, Track>,
    footprints: &[Footprint],
    alias: &Ordered<String, String>,
) -> Result<(), Error> {
    let mut cuts: Ordered<String, BTreeSet<String>> = Ordered::new();
    for f in footprints {
        if tech.is_cut(&f.layer) {
            cuts.setdefault(f.owner.clone(), BTreeSet::new)
                .insert(f.layer.clone());
        }
    }
    fn track_key<'a>(track: &'a Track, alias: &'a Ordered<String, String>) -> (bool, &'a str) {
        match &track.run {
            Some(run) => (true, run[0].name.as_str()),
            None => (false, alias_of(alias, &track.ends.0)),
        }
    }
    for (name, _) in landings.iter() {
        // `tracks` holds every landing; one that it doesn't is a bug.
        let track = tracks.get(name.as_str()).expect("a landing's track");
        let mut on: HashSet<&str> = match &track.run {
            Some(run) => run
                .iter()
                .flat_map(|s| [alias_of(alias, &s.start), alias_of(alias, &s.end)])
                .collect(),
            None => [
                alias_of(alias, &track.ends.0),
                alias_of(alias, &track.ends.1),
            ]
            .into(),
        };
        let key = track_key(track, alias);
        let own = alias_of(alias, name);
        for (other, other_track) in tracks.iter() {
            let other_pt = alias_of(alias, other);
            if other_pt != own && track_key(other_track, alias) == key {
                on.insert(other_pt);
            }
        }
        let mut others: Vec<(&String, &String)> = cuts
            .iter()
            .filter(|(owner, _)| on.contains(alias.get(owner.as_str()).unwrap_or(owner).as_str()))
            .flat_map(|(owner, layers)| layers.iter().map(move |layer| (layer, owner)))
            .collect();
        others.sort();
        for cut in cuts.get(name.as_str()).into_iter().flatten() {
            for &(layer, owner) in &others {
                let space = if layer != cut {
                    spacing::layer_space(tech, cut, layer)?
                } else {
                    0
                };
                if space != 0 {
                    return Err(Error::Layout(format!(
                        "{name}: {}'s rules keep {cut} {} um from {layer}, so this landing's \
                         {cut} can't stand on {owner}'s {layer}, as it may anywhere along its \
                         track: a landing stands where its column does, in whichever gap \
                         between contacts, which the routing doesn't say and the lowering \
                         doesn't choose. Land the column on a contact's via instead",
                        tech.name(),
                        um(space.into())
                    )));
                }
            }
        }
    }
    Ok(())
}

/// A cell's edge's difference, which a choice's option states as its own
/// where its node holds its pads by option (`option`): the node, the
/// option's index and the difference.
pub type EdgeOption<'o> = &'o mut dyn FnMut(&str, usize, Wide);

/// The margins that `shapes` keep from an edge where the cell abuts there
/// (the crate `margins`), at the lowering's rules, which keep no layout's
/// least rows.
fn margins_of(tech: &Tech, shapes: &[Shape]) -> Result<Vec<i64>, Error> {
    let shapes: Vec<spacing::Shape> = shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    Ok(margins::margins(tech, &shapes, LeastRows::default())?)
}

/// `sign` times the most that `sign` times each of `shapes`' reach toward
/// `side` with its margin comes to (`sign * max(sign * reach + margin)`);
/// None where none is given.
fn reach_with(side: &str, sign: i128, shapes: &[(&Rect, i64)]) -> Option<i128> {
    shapes
        .iter()
        .map(|&(r, margin)| sign * reach_of(r, side) + i128::from(margin))
        .max()
        .map(|most| sign * most)
}

/// The cell's edges that `boundaries` reach, a variable for each side
/// ($top, $bottom, $left, $right), and the cell's box, a variable for each
/// of its four edges (`CELL_BOX`) (`edges`). An edge that a boundary
/// reaches is at or beyond every node's pads and every shape drawn so far,
/// of any layer, wells included, and exactly where each boundary on that
/// side ends its wire; the wire length and the bounded edges' level pull
/// it in. Where the cell abuts its neighbours, everything but the
/// boundaries' own wires keeps its margin from the edge. The box's edges
/// are at or beyond every node's pads, by option, and every shape drawn so
/// far, the rows' moving with their rows, and beyond each edge that a
/// boundary reaches, with no margin, where nothing else is drawn the rows'
/// envelopes, which then stand for the shapes drawn; the lengths' level
/// pulls them in (`Constraints::lengths`), and the drawing request checks
/// the decided point's box against these rows. Only where `boxed`, every
/// pass but the single-cut pass, which doesn't read it, and no box where
/// nothing bounds it, no pad, nothing drawn and no row. A node of `options` holds each of its pads by option, as a choice
/// of its vias' cuts gives them, which `option` states as that option's.
#[allow(clippy::too_many_arguments)]
pub fn edges<S: Solver + Clone>(
    request: &Request,
    constraints: &mut Constraints<S>,
    caps: &Ordered<String, Vec<Shape>>,
    boundaries: &[&Boundary],
    rows: Option<&Rows>,
    rows_at: Option<&Ordered<String, i64>>,
    options: Option<&Ordered<String, Vec<Vec<Shape>>>>,
    mut option: Option<EdgeOption>,
    boxed: bool,
    tech: &Tech,
) -> Result<(), Error> {
    let mut placed: Ordered<&str, &'static str> = Ordered::new();
    for b in boundaries {
        placed.insert(&b.name, side_name(&b.side));
    }
    // None where nothing is drawn yet: only the routing bounds the edges.
    let drawn = request.placed.extent;
    // The rows' envelopes, which the box reads where nothing is drawn.
    let enveloped = rows.and_then(|r| Rect::bounding(r.rows.iter().map(|row| row.envelope)));
    let boxed = boxed
        && (drawn.is_some()
            || enveloped.is_some()
            || caps.iter().any(|(_, pads)| !pads.is_empty()));
    if placed.is_empty() && !boxed {
        return Ok(());
    }
    let sides: BTreeSet<&'static str> = placed.iter().map(|(_, &side)| side).collect();
    let abutting: BTreeSet<&str> = request.placed.abutting.iter().map(|e| e.name()).collect();
    let abuts = abutting.iter().any(|side| sides.contains(side));
    let shapes: &[Shape] = if drawn.is_some() && abuts {
        &request.placed.shapes
    } else {
        &[]
    };
    let margins = margins_of(tech, shapes)?;
    let mut names: Vec<&String> = caps.iter().map(|(n, _)| n).collect();
    names.sort();
    let rows_at = rows_at.filter(|r| !r.is_empty());
    // The edges that the boundaries reach, then the box's.
    let mut runs: Vec<(&'static str, String, bool)> = sides
        .iter()
        .map(|&side| (side, format!("${side}"), false))
        .collect();
    if boxed {
        runs.extend(
            CELL_BOX
                .iter()
                .map(|&(side, edge)| (side, edge.to_string(), true)),
        );
    }
    for (side, edge, is_box) in runs {
        let outward = matches!(side, "top" | "right");
        let axis = if matches!(side, "top" | "bottom") {
            "y"
        } else {
            "x"
        };
        let sign: i128 = if outward { 1 } else { -1 };
        let keep = !is_box && abutting.contains(side);
        let whose = if is_box { "cell's box's" } else { "cell's" };
        if is_box {
            constraints.cell_box.insert(edge.clone(), sign as i64);
            if sides.contains(side) {
                let reached = format!("${side}");
                let reason = format!("the {whose} {side} edge beyond the cell's");
                if outward {
                    constraints.add(&reached, &edge, 0, &reason, &[], "")?;
                } else {
                    constraints.add(&edge, &reached, 0, &reason, &[], "")?;
                }
            }
        } else {
            constraints.objective.insert(edge.clone(), sign as i64);
            constraints.extent.insert(edge.clone(), sign as i64);
        }
        for name in &names {
            let pads = caps.get(name.as_str()).expect("a node's pads");
            let point = format!("{name}.{axis}");
            let reason = format!("{name} within the {whose} {side} edge");
            let ends = !is_box && placed.get(name.as_str()) == Some(&side);
            let given = options.and_then(|o| o.get(name.as_str()));
            let ways: Vec<&Vec<Shape>> = match given {
                Some(ways) => ways.iter().collect(),
                None => vec![pads],
            };
            let mut held: Vec<Vec<Wide>> = Vec::new();
            for way in ways {
                held.push(Vec::new());
                if way.is_empty() {
                    continue;
                }
                // How far the pads reach out, past the point; with the cell
                // abutting there, with their margins, but for the wire's own
                // end at the edge.
                let kept = if keep && !ends {
                    margins_of(tech, way)?
                } else {
                    vec![0; way.len()]
                };
                let paired: Vec<(&Rect, i64)> = way.iter().map(|p| &p.rect).zip(kept).collect();
                let reach = reach_with(side, sign, &paired).expect("a way's pads");
                let last = held.last_mut().expect("this way's differences");
                if outward || ends {
                    last.push(Wide::new(&point, &edge, reach, &reason, &[name]));
                }
                if !outward || ends {
                    last.push(Wide::new(&edge, &point, -reach, &reason, &[name]));
                }
            }
            if given.is_some()
                && let Some(option) = option.as_mut()
            {
                for (k, differences) in held.into_iter().enumerate() {
                    for difference in differences {
                        option(name, k, difference);
                    }
                }
                continue;
            }
            for differences in &held {
                for difference in differences {
                    add(constraints, difference, "")?;
                }
            }
        }
        let drawn = if is_box { drawn.or(enveloped) } else { drawn };
        let Some(drawn) = drawn else {
            continue;
        };
        if let (Some(rows), Some(rows_at)) = (rows, rows_at)
            && !rows.frames.is_empty()
        {
            frames_edge(
                request,
                constraints,
                rows,
                rows_at,
                side,
                &edge,
                keep,
                shapes,
                &margins,
            )?;
            continue;
        }
        let mut reason = format!("shapes drawn before within the {whose} {side} edge");
        let mut native = reach_of(&drawn, side);
        if keep {
            let paired: Vec<(&Rect, i64)> = shapes
                .iter()
                .map(|s| &s.rect)
                .zip(margins.iter().copied())
                .collect();
            // A request's extent stands apart from its shapes, which may be
            // none.
            let Some(most) = reach_with(side, sign, &paired) else {
                return Err(Error::Layout(extent_undrawn(side)));
            };
            native = most;
            reason += ", by their margins, as the cell abuts there";
        }
        // The top and the bottom move with the native rows there, the top
        // row and the bottom one, whose shapes, implants and wells reach
        // furthest; the sides stay where they are.
        let mut base = "$zero".to_string();
        if let (Some(rows), Some(rows_at)) = (rows, rows_at)
            && matches!(side, "top" | "bottom")
        {
            // Rows of no row where rows_at holds some can't be: rows_at holds
            // the rows' offsets, and the frames', which the branch above
            // takes.
            let row = if side == "top" {
                rows.rows.first()
            } else {
                rows.rows.last()
            }
            .expect("a row");
            base = format!("$row.{}", row.name);
            native -= i128::from(*rows_at.get(base.as_str()).expect("a row's offset"));
        }
        if outward {
            constraints.add(&base, &edge, native, &reason, &[], "")?;
        } else {
            constraints.add(&edge, &base, -native, &reason, &[], "")?;
        }
    }
    Ok(())
}

/// The cell's `side` edge, or its box's, the variable `edge`, beyond what
/// is drawn before the routing, where frames stand side by side: each frame's shapes, its implants and wells
/// among them, moving with its top row or its bottom one (top and bottom)
/// or across with it (left and right), and what else is drawn where it is;
/// with their margins where the cell abuts there (`keep`, `shapes` and
/// their `margins`). Its top and bottom rows are its list's first and last,
/// read for those edges alone: refused where the list is empty, and where
/// they aren't the frame's own and the solve can move them apart from them
/// (`listed_end`).
#[allow(clippy::too_many_arguments)]
fn frames_edge<S: Solver + Clone>(
    request: &Request,
    constraints: &mut Constraints<S>,
    rows: &Rows,
    rows_at: &Ordered<String, i64>,
    side: &str,
    edge: &str,
    keep: bool,
    shapes: &[Shape],
    margins: &[i64],
) -> Result<(), Error> {
    let whose = if edge.starts_with("$box.") {
        "cell's box's"
    } else {
        "cell's"
    };
    let outward = matches!(side, "top" | "right");
    let sign: i128 = if outward { 1 } else { -1 };
    let abuts = if keep {
        ", by their margins, as the cell abuts there"
    } else {
        ""
    };
    let native: HashSet<(&str, Rect)> = rows
        .shapes
        .iter()
        .map(|s| (s.layer.as_str(), s.rect))
        .collect();
    let others: Vec<&Shape> = request
        .placed
        .shapes
        .iter()
        .filter(|s| !native.contains(&(s.layer.as_str(), s.rect)))
        .collect();
    for f in &rows.frames {
        // A side edge moves with the frame across, which needs no row of
        // its list; a top or bottom edge with its list's first or last row.
        let base = match side {
            "top" | "bottom" => {
                let top = side == "top";
                let listed = if top { f.rows.first() } else { f.rows.last() };
                let Some(listed) = listed else {
                    return Err(Error::Layout(frame_of_no_row(&f.name)));
                };
                format!("$row.{}", listed_end(constraints, rows, f, listed, top)?)
            }
            _ => format!("$frame.{}", f.name),
        };
        let mut reach = reach_of(&f.extent, side);
        if keep {
            let own: HashSet<(&str, Rect)> = f
                .shapes
                .iter()
                .map(|s| (s.layer.as_str(), s.rect))
                .collect();
            let paired: Vec<(&Rect, i64)> = shapes
                .iter()
                .zip(margins.iter().copied())
                .filter(|(s, _)| own.contains(&(s.layer.as_str(), s.rect)))
                .map(|(s, margin)| (&s.rect, margin))
                .collect();
            let Some(most) = reach_with(side, sign, &paired) else {
                return Err(Error::Layout(frame_undrawn(&f.name, side)));
            };
            reach = most;
        }
        let reason = format!(
            "frame {}'s shapes drawn before within the {whose} {side} edge{abuts}",
            f.name
        );
        // `rows_at` holds the frame's top and bottom rows and the frame: it
        // holds every row's and frame's offset, and the decoding refuses a
        // frame's top or bottom row that names no row.
        let value = reach - i128::from(*rows_at.get(base.as_str()).expect("an offset"));
        if outward {
            constraints.add(&base, edge, value, &reason, &[], "")?;
        } else {
            constraints.add(edge, &base, -value, &reason, &[], "")?;
        }
    }
    if !others.is_empty() {
        let mut reach = reach_of(
            &Rect::bounding(others.iter().map(|s| s.rect)).expect("other shapes"),
            side,
        );
        if keep {
            let paired: Vec<(&Rect, i64)> = shapes
                .iter()
                .zip(margins.iter().copied())
                .filter(|(s, _)| !native.contains(&(s.layer.as_str(), s.rect)))
                .map(|(s, margin)| (&s.rect, margin))
                .collect();
            // `shapes` are the request's shapes where the cell abuts, of
            // which `others` are some.
            reach = reach_with(side, sign, &paired).expect("the other shapes");
        }
        let reason = format!("shapes drawn before within the {whose} {side} edge{abuts}");
        if outward {
            constraints.add("$zero", edge, reach, &reason, &[], "")?;
        } else {
            constraints.add(edge, "$zero", -reach, &reason, &[], "")?;
        }
    }
    Ok(())
}

/// `listed`, frame `f`'s first row by its list (`Frame.rows`) where `top`,
/// else its last, which the cell's top or bottom edge moves with
/// (`frames_edge`): refused where it isn't the frame's top or bottom row by
/// the rows' frames (`Row.frame`), which every other reading of a frame's
/// rows reads, and the solve can move the two apart (`apart_in_solve`).
/// The list names the frame's rows from the top down, so a first or last
/// of another frame's, or below the frame's top row or above its bottom
/// one, gives the edge a row that need not move with the frame's shapes:
/// where the frame's own row rises past it, the edge stays below them. A
/// listed row that the solve holds to its own displacement holds the edge
/// where the frame's own would, and is taken, as in a pass that moves no
/// row, a drawing's; the rest of the list is read nowhere. A frame of no
/// row by the rows' frames is the alignment's refusal, after
/// (`Rows::aligned`).
fn listed_end<'r, S: Solver + Clone>(
    constraints: &Constraints<S>,
    rows: &Rows,
    f: &Frame,
    listed: &'r str,
    top: bool,
) -> Result<&'r str, Error> {
    let mut own = rows.rows.iter().filter(|r| r.frame == f.name);
    let found = if top { own.next() } else { own.next_back() };
    let Some(row) = found else {
        return Ok(listed);
    };
    if !apart_in_solve(constraints, rows, listed, &row.name) {
        return Ok(listed);
    }
    let (ends, end, side) = if top {
        ("begin", "first", "top")
    } else {
        ("end", "last", "bottom")
    };
    Err(Error::Layout(format!(
        "frame {}'s rows {ends} with {listed}, where the {end} row in frame {} is {}: the \
         cell's {side} edge moves with each frame's {side} row as the solve moves the rows",
        f.name, f.name, row.name
    )))
}

/// Whether the solve can move rows `a` and `b` apart (`apart_in_solve`):
/// unless they are one row, or wherever the solve moves them it holds them
/// to one displacement. It holds two rows that the Constraints pin where
/// they stand, as a pass that moves no row pins them all (a pass that
/// moves them pins the first frame's bottom row alone); and it holds the
/// frames' aligned rows level with the first frame's wherever it moves the
/// rows (`Rows::aligned`, row_places.rs's `frame_rows`; a room keeps them
/// where they stand). A gap pinned between two rows holds them together
/// only after the discovery, which the single-cut pass and a room free, so
/// it ties nothing here. Where the alignment can't be read, which refuses
/// the request after wherever the rows move, none is apart.
fn apart_in_solve<S: Solver + Clone>(
    constraints: &Constraints<S>,
    rows: &Rows,
    a: &str,
    b: &str,
) -> bool {
    if a == b {
        return false;
    }
    let Ok(links) = rows.align_links() else {
        return false;
    };
    let pinned = |name: &str| constraints.pinned.contains_key(&format!("$row.{name}"));
    if pinned(a) && pinned(b) {
        return false;
    }
    let Some(start) = rows.rows.iter().position(|r| r.name == a) else {
        return true;
    };
    let Some(target) = rows.rows.iter().position(|r| r.name == b) else {
        return true;
    };
    let mut stack = vec![start];
    let mut seen = vec![false; rows.rows.len()];
    seen[start] = true;
    while let Some(cur) = stack.pop() {
        if cur == target {
            return false;
        }
        for &(_, _, row, ref_row) in &links {
            let next = if row == cur {
                Some(ref_row)
            } else if ref_row == cur {
                Some(row)
            } else {
                None
            };
            if let Some(n) = next
                && !seen[n]
            {
                seen[n] = true;
                stack.push(n);
            }
        }
    }
    true
}

/// The refusal of a frame of no row where the cell's edges move with its
/// rows (`frames_edge`).
pub fn frame_of_no_row(frame: &str) -> String {
    format!(
        "frame {frame} holds no row, where the cell's edges move with each frame's top and \
         bottom rows"
    )
}

/// The refusal of a frame none of whose shapes is drawn before the routing,
/// where the cell abuts at `side` (`frames_edge`).
pub fn frame_undrawn(frame: &str, side: &str) -> String {
    format!(
        "frame {frame}: none of its shapes is among those drawn before the routing, whose \
         margins the cell's {side} edge keeps, as the cell abuts there"
    )
}

/// The refusal of a request that gives an extent of the shapes drawn before
/// the routing but no shape, where the cell abuts at `side` (`edges`).
pub fn extent_undrawn(side: &str) -> String {
    format!(
        "the request gives an extent of the shapes drawn before the routing but no shape, \
         whose margins the cell's {side} edge keeps, as the cell abuts there"
    )
}

/// The drawn space of one layer `layer` against itself: Ledare's drawn space
/// for a metal (`Tech::drawn_space`), and `spacing::layer_space` for a cut or
/// non-metal layer.
fn drawn_layer_space(tech: &Tech, layer: &str) -> Result<i64, Error> {
    if tech.is_metal(layer) {
        return Ok(tech.drawn_space(layer, None, LeastRows::default())?);
    }
    Ok(spacing::layer_space(tech, layer, layer)?)
}

/// The space that an order keeps between two of its items' shapes, on the
/// layers `first` and `second` stand for (None: a layerless object, every
/// layer), or None where they don't face:
/// - an object that stands for no layer (`Some(&[])`) faces nothing;
/// - between two layered items, the largest `layer_space` between their
///   layers (restricted to the same layer in `order` where `order` names
///   layers);
/// - between a layerless object (`None`) and a layered item, only layers in
///   `order` at `layer_space(l, l)` where `order` names layers (which
///   `spacings` raises to `drawn_space(l)` for different or unknown nets), or
///   the largest `drawn_layer_space(l)` over the layered side's layers where
///   `order` names none;
/// - between two layerless objects (`(None, None)`), the largest
///   `drawn_layer_space(l)` over `order` where `order` names layers, else
///   `default_space`.
fn order_gap(
    tech: &Tech,
    order: &[String],
    first: Option<&[String]>,
    second: Option<&[String]>,
    default_space: i64,
) -> Result<Option<i64>, Error> {
    if first.is_some_and(<[String]>::is_empty) || second.is_some_and(<[String]>::is_empty) {
        return Ok(None);
    }
    let (first, second) = match (first, second) {
        (Some(first), Some(second)) => (first, second),
        (None, Some(layers)) | (Some(layers), None) => {
            let mut most: Option<i64> = None;
            for l in layers {
                if !order.is_empty() && !order.contains(l) {
                    continue;
                }
                let space = if order.is_empty() {
                    drawn_layer_space(tech, l)?
                } else {
                    spacing::layer_space(tech, l, l)?
                };
                most = Some(most.map_or(space, |m| m.max(space)));
            }
            return Ok(most);
        }
        (None, None) => {
            if order.is_empty() {
                return Ok(Some(default_space));
            }
            let mut most: Option<i64> = None;
            for l in order {
                let space = drawn_layer_space(tech, l)?;
                most = Some(most.map_or(space, |m| m.max(space)));
            }
            return Ok(most);
        }
    };
    let mut pairs: Vec<(&String, &String)> = first
        .iter()
        .flat_map(|x| second.iter().map(move |y| (x, y)))
        .collect();
    if !order.is_empty() {
        pairs.retain(|(x, y)| x == y && order.contains(x));
        if pairs.is_empty() {
            return Ok(None);
        }
    }
    let mut most: Option<i64> = None;
    for (x, y) in pairs {
        let space = spacing::layer_space(tech, x, y)?;
        most = Some(most.map_or(space, |m| m.max(space)));
    }
    // A layer of each, which `layers_of` gives, so a pair at least.
    Ok(Some(most.expect("a pair of layers")))
}

/// The space of its own (`Object::space_from`, by layer, the less that its
/// own net keeps where it gives one) that an object among `first` and
/// `second` keeps from the other, a shape, on the shape's layer, where an
/// order of `order`'s layers keeps them apart there; and what keeps it, for
/// a reason: 0 where neither does.
fn own_space(
    objects: &Ordered<String, Object>,
    order: &[String],
    first: &Footprint,
    second: &Footprint,
) -> (i64, String) {
    for (shape, other) in [(first, second), (second, first)] {
        if shape.layer.is_empty()
            || !other.layer.is_empty()
            || (!order.is_empty() && !order.contains(&shape.layer))
        {
            continue;
        }
        if let Some(own) = objects
            .get(other.owner.as_str())
            .and_then(|o| o.space_from(&shape.layer, &shape.net))
        {
            return (
                own,
                format!("{} by {}'s own space", shape.layer, other.owner),
            );
        }
    }
    (0, String::new())
}

/// Whether native `metal` of an access's net, above or below its `window`,
/// overlaps the landing's `pads` across by less than its layer's least
/// width, but by something, at some x of the landing's point between the
/// least and the most of `xs`: a landing that comes within the space of it
/// could join it by no fill, so it keeps the space from it, as from another
/// net's. The overlap across at x, `min(metal.x1, x + pads.x1) -
/// max(metal.x0, x + pads.x0)`, is concave in x, so between the ends of
/// `xs` it takes every value from the lesser of its values at them up to
/// its most, which is more than nothing where the pads swept over `xs`
/// overlap the metal across; and on a fixed lane, the two ends one, the
/// overlap there.
#[allow(clippy::too_many_arguments)]
fn unjoinable(
    tech: &Tech,
    layer: &str,
    metal: &Rect,
    window: &Rect,
    site_region: Option<&physical_interface::Region>,
    vertical_obstacle: bool,
    (low, high): (i128, i128),
    pads: &Rect,
) -> Result<bool, Error> {
    let overlaps_window = match site_region {
        Some(reg) => reg.overlaps_interior_rect(metal),
        None => window.overlaps(metal),
    };
    if overlaps_window || !vertical_obstacle {
        return Ok(false);
    }
    let (m0, m1) = (i128::from(metal.x0), i128::from(metal.x1));
    let (p0, p1) = (i128::from(pads.x0), i128::from(pads.x1));
    let overlap = |x: i128| m1.min(x + p1) - m0.max(x + p0);
    let swept = m1.min(high + p1) - m0.max(low + p0);
    Ok(0 < swept && overlap(low).min(overlap(high)) < i128::from(tech.width(layer)?))
}

/// The least distance between the ends of the straight run that starts
/// with `run` at which its metal meets its layer's minimum area
/// (`least_length`): its wire, `wide` wide, with what its ends hold on its
/// layer, `before` and `after` about their points, the vias' pads above
/// all, which are one conductor with it; on the grid, and checked at every
/// length from there to the wire's own, at which the wire alone suffices.
/// Each rectangle exact, in i128 (`Region`), and refused where one passes
/// the 64 bits in which the rules take it, before they take them.
pub fn least_length(
    tech: &Tech,
    run: &Segment,
    before: &[Shape],
    after: &[Shape],
    wide: i128,
) -> Result<i128, Error> {
    let grid = i128::from(tech.grid());
    let layer = &run.layer;
    let need = i128::from(tech.area(layer)?);
    let alone = grid.max(-floor_div_wide(-need, wide) - wide);
    let half = floor_div_wide(wide, 2);
    let start: Vec<Rect> = before
        .iter()
        .filter(|s| &s.layer == layer)
        .map(|s| s.rect)
        .collect();
    let end: Vec<Rect> = after
        .iter()
        .filter(|s| &s.layer == layer)
        .map(|s| s.rect)
        .collect();
    let along = horizontal(run);
    let area = |length: i128| -> Result<i128, Error> {
        let (dx, dy) = if along { (length, 0) } else { (0, length) };
        let mut rects = vec![Region {
            x0: -half,
            y0: -half,
            x1: dx + half,
            y1: dy + half,
        }];
        rects.extend(start.iter().map(Region::of));
        rects.extend(end.iter().map(|r| Region {
            x0: i128::from(r.x0) + dx,
            y0: i128::from(r.y0) + dy,
            x1: i128::from(r.x1) + dx,
            y1: i128::from(r.y1) + dy,
        }));
        let Some(rects) = rects
            .iter()
            .map(Region::rect)
            .collect::<Option<Vec<Rect>>>()
        else {
            return Err(Error::Layout(format!(
                "run of {}: its {layer} {length} nm long with its ends' pads, past the 64 bits \
                 in which the rules take a rectangle",
                run.name
            )));
        };
        Ok(union_area(&rects).expect("an area of 128 bits"))
    };
    let mut length = -floor_div_wide(-alone, grid) * grid;
    while length > grid && area(length - grid)? >= need {
        length -= grid;
    }
    Ok(alone.min(length))
}

/// The least distance between the far ends of the straight run that starts
/// with `run`, whose wire may stand past the points of its ends
/// (`Segment.start_overhang`, `end_overhang`), at which its metal meets
/// its layer's minimum area wherever along the wire those points stand
/// (`least_overhung_length`): its wire, `wide` wide; at an end that it
/// stands past (`overhung`, its low end's and its high end's), nothing
/// more along it, as its far end there reaches at least as far as the end's
/// pads do (graph_footprints.rs, `overhang_end`); at an end that it doesn't,
/// what its pads there, `before` or `after` about its point, stand past the
/// wire's end within its strip; and what stands of the two ends' pads
/// outside the wire's strip across it, of the end that holds more of it
/// alone, as the two ends' may overlap one another where the points stand
/// near. Each of those parts overlaps no other, wherever along the wire
/// the points stand. On the grid and at least a grid step, as
/// `least_length` finds its length, at most what the wire alone needs. Each
/// rectangle exact, in i128.
pub fn least_overhung_length(
    tech: &Tech,
    run: &Segment,
    before: &[Shape],
    after: &[Shape],
    wide: i128,
    overhung: (bool, bool),
) -> Result<i128, Error> {
    let grid = i128::from(tech.grid());
    let layer = &run.layer;
    let need = i128::from(tech.area(layer)?);
    let alone = grid.max(-floor_div_wide(-need, wide) - wide);
    let half = floor_div_wide(wide, 2);
    let along = horizontal(run);
    // A rectangle `r`'s span along the wire and across it, exact.
    let spans = |r: &Rect| -> ((i128, i128), (i128, i128)) {
        let (x, y) = (
            (i128::from(r.x0), i128::from(r.x1)),
            (i128::from(r.y0), i128::from(r.y1)),
        );
        if along { (x, y) } else { (y, x) }
    };
    // A rectangle of the spans along and across, as the pads' own edges,
    // which are 64 bits, bound them.
    let rect = |(a0, a1): (i128, i128), (c0, c1): (i128, i128)| -> Rect {
        let edge = |v: i128| i64::try_from(v).expect("a pad's edge");
        if along {
            Rect::new(edge(a0), edge(c0), edge(a1), edge(c1))
        } else {
            Rect::new(edge(c0), edge(a0), edge(c1), edge(a1))
        }
    };
    let on = |pads: &[Shape]| -> Vec<Rect> {
        pads.iter()
            .filter(|s| &s.layer == layer)
            .map(|s| s.rect)
            .collect()
    };
    // The parts of an end's pads outside the wire's strip across it, each
    // side of it, and their area.
    let outside = |pads: &[Shape]| -> i128 {
        let mut parts: Vec<Rect> = Vec::new();
        for r in on(pads) {
            let (a, (c0, c1)) = spans(&r);
            for c in [(c0.max(half), c1), (c0, c1.min(-half))] {
                if c.0 < c.1 {
                    parts.push(rect(a, c));
                }
            }
        }
        union_area(&parts).expect("an area of 128 bits")
    };
    // The parts of an end's pads past the wire's end along it, within its
    // strip, the low end's below -half and the high end's above half.
    let past = |pads: &[Shape], high: bool| -> i128 {
        let mut parts: Vec<Rect> = Vec::new();
        for r in on(pads) {
            let ((a0, a1), (c0, c1)) = spans(&r);
            let a = if high {
                (a0.max(half), a1)
            } else {
                (a0, a1.min(-half))
            };
            let c = (c0.max(-half), c1.min(half));
            if a.0 < a.1 && c.0 < c.1 {
                parts.push(rect(a, c));
            }
        }
        union_area(&parts).expect("an area of 128 bits")
    };
    let mut extra = outside(before).max(outside(after));
    if !overhung.0 {
        extra += past(before, false);
    }
    if !overhung.1 {
        extra += past(after, true);
    }
    let area = |length: i128| (length + 2 * half) * (2 * half) + extra;
    let mut length = -floor_div_wide(-alone, grid) * grid;
    while length > grid && area(length - grid) >= need {
        length -= grid;
    }
    Ok(alone.min(length))
}

/// How far `pads`, about an end's point, reach past the end of a wire
/// `wide` wide on `layer` along it (`pad_reach`), at its `high` end where
/// set, its low else: the most that a pad on the layer stands past the
/// wire's half width there, `along_x` where the wire runs along x; 0 where
/// none does.
pub fn pad_reach(pads: &[Shape], layer: &str, along_x: bool, high: bool, wide: i128) -> i128 {
    let half = floor_div_wide(wide, 2);
    pads.iter()
        .filter(|s| s.layer == layer)
        .map(|s| {
            let r = &s.rect;
            let (low, up) = if along_x { (r.x0, r.x1) } else { (r.y0, r.y1) };
            if high {
                i128::from(up) - half
            } else {
                -i128::from(low) - half
            }
        })
        .fold(0, i128::max)
}

/// The most that a wire `wide` wide on `layer` stands past a free end of
/// its straight run (`most_overhang`): the length at which its wire alone
/// meets the layer's minimum area, on the grid and at least a grid step,
/// which no run of it needs more of past either end.
pub fn most_overhang(tech: &Tech, layer: &str, wide: i128) -> Result<i128, Error> {
    let grid = i128::from(tech.grid());
    let need = i128::from(tech.area(layer)?);
    let alone = grid.max(-floor_div_wide(-need, wide) - wide);
    Ok(-floor_div_wide(-alone, grid) * grid)
}

/// The margin that a wire's end on `layer` of `net`, `wide` wide, keeps
/// from the cell's edge where the cell abuts there (`end_margin`), as the
/// edges keep a node's pads' (`edges`), its end a square about its point.
pub fn end_margin(tech: &Tech, layer: &str, net: &str, wide: i128) -> Result<i128, Error> {
    let half = floor_div_wide(wide, 2);
    let edge = |v: i128| i64::try_from(v).expect("a wire's half of 64 bits");
    let square = Shape::new(
        layer,
        Rect::new(edge(-half), edge(-half), edge(half), edge(half)),
        net,
    );
    Ok(margins_of(tech, &[square])?
        .first()
        .copied()
        .map_or(0, i128::from))
}

/// The objective draws each reaching end as near each counterpart as the
/// other relations allow, along its segment (`reach`): for a mirror image
/// across an axis, as near the axis. The distance is a variable at least
/// the difference either way. Returns those variables, in the order of the
/// graph's correspondences.
pub fn reach<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    graph: &Graph,
    reaching: &Ordered<String, Junction>,
) -> Vec<String> {
    let mut pulls = Vec::new();
    let mut along: HashMap<&str, &'static str> = HashMap::new();
    for s in &graph.segments {
        for end in [&s.start, &s.end] {
            if reaching.contains_key(end.as_str()) {
                along.insert(end, if horizontal(s) { "x" } else { "y" });
            }
        }
    }
    for c in &graph.correspondences {
        for pair in &c.pairs {
            let (a, b) = (pair.first.as_str(), pair.second.as_str());
            for (end, other) in [(a, b), (b, a)] {
                if !reaching.contains_key(end)
                    || end == other
                    || (end == b && reaching.contains_key(a))
                {
                    continue;
                }
                // A segment ends at every reaching end, as the reading's
                // check holds.
                let axis = along.get(end).expect("a reaching end's segment");
                let gap = format!("$reach.{}.{end}.{other}", c.name);
                let reason = format!("{}: {end} reaches toward {other} ({axis})", c.name);
                constraints.at_least_apart(
                    &gap,
                    &format!("{end}.{axis}"),
                    &format!("{other}.{axis}"),
                    &reason,
                    &[end.to_string(), other.to_string()],
                    &c.name,
                );
                let was = constraints
                    .objective
                    .get(gap.as_str())
                    .copied()
                    .unwrap_or(0);
                constraints.objective.insert(gap.clone(), was + 1);
                pulls.push(gap);
            }
        }
    }
    pulls
}

#[cfg(test)]
#[path = "graph_rows_tests.rs"]
mod tests;
