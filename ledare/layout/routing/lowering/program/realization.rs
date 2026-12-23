// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The realization from the solved geometry: the fills of the small
//! same-net notches that the drawing leaves (`filled`), which the
//! single-cut pass's drawing, and so the decide pass, reads
//! (decisions/routing.md, "The lowering fills the gap between two
//! shapes of one net ..." and "The lowering fills the notch between a pad
//! and the native metal ..."); and what the lowering draws (`drawn_graph`),
//! with its checks. Each fill is a footprint whose edges are those of the
//! shapes that it joins, so that the separation proof follows them wherever
//! the solve could put them. A width that the rules take past their 64 bits
//! is refused before they take it, in its own words, as the request's
//! failure (decisions/routing.md, "The lowering's requests and its
//! results, ...").

use std::collections::BTreeSet;

use exact::Ordered;
use geometry::{Rect, covered};
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use graph_rust_proto::ledare::routing::{
    Boundary, Export, Graph, NativeAccess, Node, Segment, SpatialOrder,
};
use keep_off::{Gate, Held};
use ledare_literals::quoted;
use placing::{Coordinates, Expr, Footprint};
use request::Request;
use results::{
    AccessBound, Choices, CutChoice, Discovery, Drawn, Kept, Objective, RoomMode, RoomTaken,
    RoomVia, Way, Work,
};
use routing_ir::horizontal;
use shapes::{Edge, Shape};
use statements::{SameMetal, Spaced};
use tech::Tech;

/// Why the fills can't be made, or what the lowering draws: a width past
/// the 64 bits in which the rules take one, a native access's window that
/// its net's metal no longer covers where the single-cut pass moves the
/// rows, an export that the graph doesn't hold, a shape that the layout
/// couldn't draw, or the keep-off's check, the lowering's refusal in its
/// words (a `LayoutError`); a finished cell, the cell's (a `CellError`); or
/// the rules' error.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Cell(String),
    Rules(tech::Error),
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<placing::Wider> for Error {
    fn from(error: placing::Wider) -> Error {
        match error {
            placing::Wider::Layout(text) => Error::Layout(text),
            placing::Wider::Rules(error) => Error::Rules(error),
        }
    }
}

/// What the separation proof takes as one conductor once the fills are
/// made (`filled`'s `one`): `one_conductor` with the graph's pins' sources,
/// the vias whose pads a rail holds (`proofs::held`), of the footprints
/// with the fills, the pieces of merged metal that the pins are of
/// (`proofs::pin_pieces`), and the perpendicular runs that enter a rail from
/// one side (`proofs::rail_sides`).
pub struct One {
    pub continued: proofs::ContinuedRuns,
    pub sources: Ordered<String, String>,
    pub held: proofs::HeldRails,
    pub pieces: Ordered<String, usize>,
    pub rail_sides: proofs::RailSides,
}

impl One {
    /// Whether the proof takes `a` and `b` as one conductor
    /// (`one_conductor`).
    pub fn is_one(&self, a: &Footprint, b: &Footprint) -> bool {
        proofs::one_conductor(
            a,
            b,
            &self.continued,
            &self.sources,
            &self.held,
            &self.pieces,
            &self.rail_sides,
        )
    }
}

/// What the fills read of a lowering (`filled`'s arguments): its request,
/// rules and graph, each node by name and its alias, the pins' terminals,
/// checked child pin metadata by pin, the pads at each node, the straight
/// runs, the wires that continue a rail, the shapes drawn before the routing
/// with the joints of each, and the solve's coordinates.
pub struct Given<'a> {
    pub request: &'a Request,
    pub tech: &'a Tech,
    pub graph: &'a Graph,
    pub nodes: &'a Ordered<String, Node>,
    pub alias: &'a Ordered<String, String>,
    pub terminals: &'a Ordered<String, Shape>,
    pub checked_pins: &'a Ordered<String, lowered_rows::CheckedPin>,
    pub caps: &'a Ordered<String, Vec<Shape>>,
    pub runs: &'a [Vec<Segment>],
    pub continued: &'a proofs::Continued,
    pub base_shapes: &'a [Shape],
    pub joints: &'a [BTreeSet<String>],
    pub coordinates: &'a Coordinates,
}

impl Given<'_> {
    /// `f` where the solve put it (`at`): refused past 64 bits
    /// (`Footprint::shape`).
    fn at(&self, f: &Footprint) -> Result<Shape, Error> {
        f.shape(self.coordinates).map_err(Error::Layout)
    }

    /// The solve's coordinate of `variable`, which every point of the
    /// graph's has; a missing one is a bug's.
    fn coordinate(&self, variable: &str) -> i128 {
        *self
            .coordinates
            .get(variable)
            .unwrap_or_else(|| panic!("the solved coordinates omit {variable}"))
    }

    /// `name`'s alias; every node of the graph has one.
    fn alias_of(&self, name: &str) -> &str {
        self.alias
            .get(name)
            .unwrap_or_else(|| panic!("node {name} has no alias"))
    }

    /// Whether `name` names a via of the graph's.
    fn is_via(&self, name: &str) -> bool {
        matches!(
            self.nodes.get(name).and_then(|n| n.kind.as_ref()),
            Some(Kind::Via(_))
        )
    }
}

/// `footprints`, as the solve placed them, with the fills of the small
/// same-net notches that the drawing leaves appended (`filled`): between an
/// access's pad and its native bar or other native metal of its net,
/// between a run's pad and the native metal that holds its pin, and between
/// two shapes of one net that the proof takes as one conductor, a routed
/// one and one drawn before the routing among them, two via pads that one
/// run joins too, each joining its joints, as the proof reads them, where
/// the net's metal leaves their gap open. No fill is narrower across its
/// gap than the layer's least width: where one would be, the gap stays
/// open, which the proof lacks. Gives what the proof takes as one
/// conductor, with the fills.
pub fn filled(given: &Given<'_>, footprints: &mut Vec<Footprint>) -> Result<One, Error> {
    // A narrow escape can leave two sub-spacing notches between a wide
    // native bar and its via pad: close only that selected, connected
    // native joint.
    native_joins(given, footprints)?;
    // And between a landing's pad and other native metal of its net, which
    // the proof doesn't keep a spacing from.
    for access in &given.graph.accesses {
        let notches = native_notches(given, access, footprints)?;
        footprints.extend(notches);
    }
    // And between a via pad on a run that leaves a native pin and the native
    // metal of the pin's net that holds the pin, the run's start.
    let ends = native_ends(given, footprints)?;
    footprints.extend(ends);
    // And between any two shapes of one net that the proof takes as one
    // conductor, and so doesn't hold apart, where they face each other
    // across a gap under the space that the net's metal leaves open: two
    // via pads side by side on one straight run among them, which the run
    // joins (graph_footprints/wires.rs's `joins`), where its wire is less tall
    // than they are.
    let sources = proofs::pin_sources(given.graph);
    let held = proofs::held(
        given.request,
        given.graph,
        given.terminals,
        &sources,
        footprints,
        given.continued,
    );
    let pieces = proofs::pin_pieces_with_regions(
        given.terminals,
        Some(given.checked_pins),
        given.base_shapes,
        &[],
    )
    .0;
    let rail_sides = proofs::rail_sides(
        given.request,
        given.graph,
        given.runs,
        given.terminals,
        &sources,
        given.tech,
    );
    let continued = proofs::continued_runs(given.runs, given.continued);
    let one = One {
        continued,
        sources,
        held,
        pieces,
        rail_sides,
    };
    let joined = joined_gaps(given, footprints, &|a, b| one.is_one(a, b))?;
    footprints.extend(joined);
    Ok(one)
}

/// The rectangle that bounds `node`'s pads on `layer`
/// (`Rect.bounding(s.rect for s in caps[node] if s.layer == layer)`); every
/// landing has a pad on the layer of its access's escape, which the reading
/// holds it to.
fn pad_of(given: &Given<'_>, node: &str, layer: &str) -> Rect {
    let caps = given
        .caps
        .get(node)
        .unwrap_or_else(|| panic!("landing {node} has no pads"));
    Rect::bounding(caps.iter().filter(|s| s.layer == layer).map(|s| s.rect))
        .expect("a landing's pad on its escape's layer")
}

/// The joins of the footprints on `layer` that join `node`'s alias, which a
/// fill at `node`'s pad joins too.
fn joins_at(
    given: &Given<'_>,
    footprints: &[Footprint],
    layer: &str,
    node: &str,
) -> BTreeSet<String> {
    let alias = given.alias_of(node);
    footprints
        .iter()
        .filter(|f| f.layer == layer && f.joins.contains(alias))
        .flat_map(|f| f.joins.iter().cloned())
        .collect()
}

/// The largest of `rects` by area, then x0, y0, x1 and y1, the area exact
/// (proposals/done/lowering_in_rust.md, "Exactness"): a rectangle of 64-bit
/// edges may span more than 64 bits.
fn largest(rects: impl IntoIterator<Item = Rect>) -> Option<Rect> {
    let area = |r: &Rect| {
        let span = |low: i64, high: i64| (i128::from(high) - i128::from(low)).unsigned_abs();
        span(r.x0, r.x1) * span(r.y0, r.y1)
    };
    // The first of equal keys, which are one rectangle.
    rects
        .into_iter()
        .fold(None, |best: Option<Rect>, r| match best {
            Some(b) if (area(&b), b.x0, b.y0, b.x1, b.y1) >= (area(&r), r.x0, r.y0, r.x1, r.y1) => {
                Some(b)
            }
            _ => Some(r),
        })
}

/// The access's pin's terminal; the reading refuses an access whose pin has
/// none.
fn terminal_of<'a>(given: &'a Given<'_>, access: &NativeAccess) -> &'a Shape {
    given
        .terminals
        .get(access.pin.as_str())
        .unwrap_or_else(|| panic!("access pin {} has no terminal", access.pin))
}

/// The exact region of the graph's pin `pin` where it is a checked pin, whether
/// rectangular or nonrectangular, so native metal union coverage does not
/// depend on how child metal is subdivided into rectangles.
fn checked_region<'a>(given: &'a Given<'_>, pin: &str) -> Option<&'a physical_interface::Region> {
    given.checked_pins.get(pin).map(|checked| &checked.region)
}

/// For a checked pin's region `checked` on `(terminal.layer, terminal.net)`, checks exact
/// union coverage by `given.base_shapes` and returns the covering connected
/// component's maximal rectangles together with the union of its
/// `piece_joints`. Returns `None` when existing same-net metal does not cover
/// `checked`. Using the connected component union makes notch and join fills
/// invariant to how same-net backing metal is subdivided into rectangles.
fn checked_pin_covering_bars(
    given: &Given<'_>,
    terminal: &Shape,
    checked: &physical_interface::Region,
    piece_joints: Option<&[BTreeSet<String>]>,
) -> Option<(Vec<Rect>, BTreeSet<String>)> {
    let mut same_net: Vec<(usize, Rect)> = Vec::new();
    for (idx, s) in given.base_shapes.iter().enumerate() {
        if s.layer == terminal.layer && s.net == terminal.net {
            same_net.push((idx, s.rect));
        }
    }
    let metal = physical_interface::Region::from_rects(same_net.iter().map(|(_, r)| *r)).ok()?;
    if !metal.contains_region(checked) {
        return None;
    }
    let mut bars: Vec<Rect> = Vec::new();
    let mut joints: BTreeSet<String> = BTreeSet::new();
    for comp in metal.connected_components() {
        if !comp.overlaps_interior(checked) {
            continue;
        }
        bars.extend(comp.maximal_rectangles());
        if let Some(pj) = piece_joints {
            for &(idx, r) in &same_net {
                if comp.overlaps_interior_rect(&r) {
                    joints.extend(pj[idx].iter().cloned());
                }
            }
        }
    }
    if bars.is_empty() {
        return None;
    }
    Some((bars, joints))
}

/// `footprints` with the fill between each access's pad and its native bar
/// appended, where a narrow escape leaves a notch under the layer's space
/// between them, and they overlap across the lane by the layer's least
/// width. The fill joins what the pad joins and the bar's own joints
/// (`proofs::native_joints`), as it touches both, so that the proof takes
/// what stands at the bar's pins, such as a strap routed from one, as one
/// conductor with it. Refused where the bar, which the accesses' bounds
/// found covering the access's window, no longer covers it where the
/// single-cut pass moves the rows, as no metal of its net is left to fill
/// against.
fn native_joins(given: &Given<'_>, footprints: &mut Vec<Footprint>) -> Result<(), Error> {
    if given.graph.accesses.is_empty() {
        return Ok(());
    }
    let tech = given.tech;
    assert_eq!(
        given.base_shapes.len(),
        given.joints.len(),
        "a joint of each shape"
    );
    // Physical bar piece joints (pins on the bar + one-hop routed footprints
    // standing on those pins), excluding net-wide landing stamps from unrelated
    // disconnected bars of the same net.
    let piece_joints = proofs::native_piece_joints_with_regions(
        tech,
        given.graph,
        given.terminals,
        given.checked_pins,
        footprints,
        given.base_shapes,
    )
    .map_err(|e| match e {
        proofs::Error::Layout(s) => Error::Layout(s),
        proofs::Error::Rules(r) => Error::Rules(r),
    })?;
    let mut added: Vec<Footprint> = Vec::new();
    let mut drawn_shapes: Option<Vec<Shape>> = None;
    for access in &given.graph.accesses {
        let terminal = terminal_of(given, access);
        let pad = pad_of(given, &access.landing, &terminal.layer);
        let x = given.coordinate(&format!("{}.x", access.landing));
        let y = given.coordinate(&format!("{}.y", access.landing));
        let gap = i128::from(tech.space(&terminal.layer, None)?);
        let min_width = i128::from(tech.width(&terminal.layer)?);
        let landing_y = format!("{}.y", access.landing);
        if let Some(checked) = checked_region(given, &access.pin) {
            let Some((bars, bar_joints)) =
                checked_pin_covering_bars(given, terminal, checked, Some(&piece_joints))
            else {
                return Err(Error::Layout(format!(
                    "{}: native access window is not covered by existing same-net metal where \
                     the single-cut pass moves the rows",
                    access.name
                )));
            };
            let drawn = match &mut drawn_shapes {
                Some(d) => d,
                None => {
                    let existing: Vec<Shape> = footprints
                        .iter()
                        .map(|f| given.at(f))
                        .collect::<Result<_, _>>()?;
                    drawn_shapes.insert(existing)
                }
            };
            let mut count = 0usize;
            for native in bars {
                let left = i128::from(native.x0).max(x + i128::from(pad.x0));
                let right = i128::from(native.x1).min(x + i128::from(pad.x1));
                let (low, high) = match access.side.as_known() {
                    Some(AccessSide::DOWN)
                        if (1..gap)
                            .contains(&(i128::from(native.y0) - (y + i128::from(pad.y1)))) =>
                    {
                        (
                            Expr::new(&landing_y, pad.y1.into()),
                            Expr::new("$zero", native.y0.into()),
                        )
                    }
                    Some(AccessSide::UP)
                        if (1..gap).contains(&(y + i128::from(pad.y0) - i128::from(native.y1))) =>
                    {
                        (
                            Expr::new("$zero", native.y1.into()),
                            Expr::new(&landing_y, pad.y0.into()),
                        )
                    }
                    _ => continue,
                };
                if right - left < min_width {
                    continue;
                }
                let mut joins = joins_at(given, footprints, &terminal.layer, &access.landing);
                joins.insert(given.alias_of(&access.landing).to_string());
                joins.extend(bar_joints.iter().cloned());
                let owner = if count == 0 {
                    format!("$native_join:{}", access.name)
                } else {
                    format!("$native_join:{}:{count}", access.name)
                };
                let fill = Footprint {
                    owner,
                    layer: terminal.layer.clone(),
                    net: terminal.net.clone(),
                    x0: Expr::new("$zero", left),
                    y0: low,
                    x1: Expr::new("$zero", right),
                    y1: high,
                    joins,
                    of: vec![access.landing.clone()],
                };
                let fill_shape = given.at(&fill)?;
                if !drawn.iter().chain(given.base_shapes).any(|s| {
                    s.layer == terminal.layer
                        && s.net == terminal.net
                        && s.rect.contains(&fill_shape.rect)
                }) {
                    drawn.push(fill_shape);
                    added.push(fill);
                    count += 1;
                }
            }
            continue;
        }
        // The bar, and its physical piece joints: the largest shape of the
        // terminal's layer and net that holds it, as `largest` picks it, the
        // first of equal ones.
        let Some((native, bar_joints)) = largest(
            given
                .base_shapes
                .iter()
                .filter(|s| {
                    s.layer == terminal.layer
                        && s.net == terminal.net
                        && s.rect.contains(&terminal.rect)
                })
                .map(|s| s.rect),
        )
        .map(|bar| {
            let at = given
                .base_shapes
                .iter()
                .position(|s| s.layer == terminal.layer && s.net == terminal.net && s.rect == bar)
                .expect("the bar among the shapes");
            (bar, &piece_joints[at])
        }) else {
            return Err(Error::Layout(format!(
                "{}: native access window is not covered by existing same-net metal where the \
                 single-cut pass moves the rows",
                access.name
            )));
        };
        let left = i128::from(native.x0).max(x + i128::from(pad.x0));
        let right = i128::from(native.x1).min(x + i128::from(pad.x1));
        let (low, high) = match access.side.as_known() {
            Some(AccessSide::DOWN)
                if (1..gap).contains(&(i128::from(native.y0) - (y + i128::from(pad.y1)))) =>
            {
                (
                    Expr::new(&landing_y, pad.y1.into()),
                    Expr::new("$zero", native.y0.into()),
                )
            }
            Some(AccessSide::UP)
                if (1..gap).contains(&(y + i128::from(pad.y0) - i128::from(native.y1))) =>
            {
                (
                    Expr::new("$zero", native.y1.into()),
                    Expr::new(&landing_y, pad.y0.into()),
                )
            }
            _ => continue,
        };
        if right - left < min_width {
            // A fill as narrow would be a width violation: the notch stays
            // open, which the proof lacks.
            continue;
        }
        let mut joins = joins_at(given, footprints, &terminal.layer, &access.landing);
        joins.insert(given.alias_of(&access.landing).to_string());
        joins.extend(bar_joints.iter().cloned());
        added.push(Footprint {
            owner: format!("$native_join:{}", access.name),
            layer: terminal.layer.clone(),
            net: terminal.net.clone(),
            x0: Expr::new("$zero", left),
            y0: low,
            x1: Expr::new("$zero", right),
            y1: high,
            joins,
            of: vec![access.landing.clone()],
        });
    }
    footprints.extend(added);
    Ok(())
}

/// The fills between the pad of `access`'s landing, on its native layer,
/// and native metal of its net, but for the metal that holds its pin, which
/// the pad faces across its lane under the spacing: the facing gap, within
/// their common extent across the lane, unless a same-net shape covers it
/// or that extent is under the layer's least width, each joining what the
/// pad joins and what the metal does.
fn native_notches(
    given: &Given<'_>,
    access: &NativeAccess,
    footprints: &[Footprint],
) -> Result<Vec<Footprint>, Error> {
    let tech = given.tech;
    let terminal = terminal_of(given, access);
    let layer = &terminal.layer;
    let space = i128::from(tech.space(layer, None)?);
    let pad = pad_of(given, &access.landing, layer);
    let x = given.coordinate(&format!("{}.x", access.landing));
    let y = given.coordinate(&format!("{}.y", access.landing));
    // The pad where the solve put it, exact.
    let [px0, py0, px1, py1] =
        [(pad.x0, x), (pad.y0, y), (pad.x1, x), (pad.y1, y)].map(|(e, at)| i128::from(e) + at);
    let joins = joins_at(given, footprints, layer, &access.landing);
    let landing_y = format!("{}.y", access.landing);
    let checked = checked_region(given, &access.pin);
    // On checked pins, evaluate disconnected same-net components as merged
    // maximal rectangles (skipping components that already merge with `checked`,
    // which `native_joins` handles) so notch fills do not depend on how
    // backing metal is subdivided.
    let candidates: Vec<(Rect, BTreeSet<String>)> = if let Some(region) = checked {
        let same_net: Vec<&Shape> = given
            .base_shapes
            .iter()
            .filter(|s| s.layer == *layer && s.net == terminal.net)
            .collect();
        let mut merged = Vec::new();
        if let Ok(metal) = physical_interface::Region::from_rects(same_net.iter().map(|s| s.rect)) {
            for comp in metal.connected_components() {
                if comp.overlaps_interior(region) {
                    continue;
                }
                for r in comp.maximal_rectangles() {
                    let mut held = BTreeSet::new();
                    for s in &same_net {
                        if r.overlaps(&s.rect) {
                            held.extend(held_pins(given, s));
                        }
                    }
                    merged.push((r, held));
                }
            }
        }
        merged
    } else {
        given
            .base_shapes
            .iter()
            .filter(|s| {
                s.layer == *layer && s.net == terminal.net && !s.rect.contains(&terminal.rect)
            })
            .map(|s| (s.rect, held_pins(given, s)))
            .collect()
    };
    let mut fills: Vec<Footprint> = Vec::new();
    for (r, pin_joints) in &candidates {
        let (left, right) = (i128::from(r.x0).max(px0), i128::from(r.x1).min(px1));
        if right <= left {
            continue;
        }
        let (low, high) = if (1..space).contains(&(py0 - i128::from(r.y1))) {
            (
                Expr::new("$zero", r.y1.into()),
                Expr::new(&landing_y, pad.y0.into()),
            )
        } else if (1..space).contains(&(i128::from(r.y0) - py1)) {
            (
                Expr::new(&landing_y, pad.y1.into()),
                Expr::new("$zero", r.y0.into()),
            )
        } else {
            continue;
        };
        if right - left < i128::from(tech.width(layer)?) {
            // A fill as narrow would trade the notch for a width violation:
            // the notch stays open, which the proof lacks.
            continue;
        }
        let mut joined = joins.clone();
        joined.extend(pin_joints.iter().cloned());
        let fill = Footprint {
            owner: format!("$native_notch:{}:{}", access.name, fills.len()),
            layer: layer.clone(),
            net: terminal.net.clone(),
            x0: Expr::new("$zero", left),
            y0: low,
            x1: Expr::new("$zero", right),
            y1: high,
            joins: joined,
            of: vec![access.landing.clone()],
        };
        let rect = given.at(&fill)?.rect;
        let drawn: Vec<Shape> = footprints
            .iter()
            .map(|f| given.at(f))
            .collect::<Result<_, _>>()?;
        if !drawn
            .iter()
            .chain(given.base_shapes)
            .any(|t| t.layer == *layer && t.net == terminal.net && t.rect.contains(&rect))
        {
            fills.push(fill);
        }
    }
    Ok(fills)
}

/// The pins whose terminals native metal `shape` holds, by their joints,
/// which a fill that touches it joins.
fn held_pins(given: &Given<'_>, shape: &Shape) -> BTreeSet<String> {
    given
        .terminals
        .iter()
        .filter(|(pin, t)| {
            t.layer == shape.layer
                && t.net == shape.net
                && match checked_region(given, pin) {
                    Some(region) => region.overlaps_interior_rect(&shape.rect),
                    None => shape.rect.contains(&t.rect),
                }
        })
        .map(|(pin, _)| given.alias_of(pin).to_string())
        .collect()
}

/// The axis along which two shapes face each other across their gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// The fill between `a` and `b`, drawn at `r` and `s`, which face each
/// other along `axis` across a gap, and where it is drawn: the gap, from
/// the facing edge of one to the other's, within their common extent across
/// it, each edge the inner of the two. Its edges are theirs, symbolic.
pub fn between(a: &Footprint, b: &Footprint, r: &Rect, s: &Rect, axis: Axis) -> (Footprint, Rect) {
    let (x0, y0, x1, y1, drawn) = match axis {
        Axis::X => {
            // By their left edges, `a` first where they tie.
            let ((left, lr), (right, rr)) = if s.x0 < r.x0 {
                ((b, s), (a, r))
            } else {
                ((a, r), (b, s))
            };
            let (y0, ry0) = if r.y0 >= s.y0 {
                (&a.y0, r.y0)
            } else {
                (&b.y0, s.y0)
            };
            let (y1, ry1) = if r.y1 <= s.y1 {
                (&a.y1, r.y1)
            } else {
                (&b.y1, s.y1)
            };
            (
                left.x1.clone(),
                y0.clone(),
                right.x0.clone(),
                y1.clone(),
                Rect::new(lr.x1, ry0, rr.x0, ry1),
            )
        }
        Axis::Y => {
            let ((low, lr), (high, hr)) = if s.y0 < r.y0 {
                ((b, s), (a, r))
            } else {
                ((a, r), (b, s))
            };
            let (x0, rx0) = if r.x0 >= s.x0 {
                (&a.x0, r.x0)
            } else {
                (&b.x0, s.x0)
            };
            let (x1, rx1) = if r.x1 <= s.x1 {
                (&a.x1, r.x1)
            } else {
                (&b.x1, s.x1)
            };
            (
                x0.clone(),
                low.y1.clone(),
                x1.clone(),
                high.y0.clone(),
                Rect::new(rx0, lr.y1, rx1, hr.y0),
            )
        }
    };
    let mut of: Vec<String> = Vec::new();
    for owner in objects_of(a).into_iter().chain(objects_of(b)) {
        if !of.contains(&owner) {
            of.push(owner);
        }
    }
    let fill = Footprint {
        owner: format!("$pad_join:{}:{}", a.owner, b.owner),
        layer: a.layer.clone(),
        net: a.net.clone(),
        x0,
        y0,
        x1,
        y1,
        joins: a.joins.union(&b.joins).cloned().collect(),
        of,
    };
    (fill, drawn)
}

/// The routing objects whose shapes `f` joins (`f.of or (f.owner,)`).
fn objects_of(f: &Footprint) -> Vec<String> {
    if f.of.is_empty() {
        vec![f.owner.clone()]
    } else {
        f.of.clone()
    }
}

/// A rectangle's sides, x0, y0, x1 and y1, by which its fill is ordered.
type Sides = (i64, i64, i64, i64);

/// The fills between each via pad on a run that leaves a native pin and the
/// native metal that holds the pin, on the run's layer and of the pin's
/// net, where their facing gap is under the spacing and their common extent
/// across is at least the layer's least width: the facing gap, within that
/// extent, unless a same-net shape covers it, one of these too, taken in
/// the order of their own rectangles.
fn native_ends(given: &Given<'_>, footprints: &[Footprint]) -> Result<Vec<Footprint>, Error> {
    let mut candidates: Vec<(Sides, Footprint, Shape)> = Vec::new();
    for run in given.runs {
        let first = &run[0];
        let joints: BTreeSet<&str> = run
            .iter()
            .flat_map(|s| [s.start.as_str(), s.end.as_str()])
            .map(|n| given.alias_of(n))
            .collect();
        let last = run.last().expect("a run of segments");
        for end in [&run[0].start, &last.end] {
            let Some(terminal) = given.terminals.get(end.as_str()) else {
                continue;
            };
            if terminal.layer != first.layer {
                continue;
            }
            let native_bars: Vec<Rect> = match checked_region(given, end) {
                Some(checked) => match checked_pin_covering_bars(given, terminal, checked, None) {
                    Some((bars, _)) => bars,
                    None => continue,
                },
                None => match largest(
                    given
                        .base_shapes
                        .iter()
                        .filter(|s| {
                            s.layer == terminal.layer
                                && s.net == terminal.net
                                && s.rect.contains(&terminal.rect)
                        })
                        .map(|s| s.rect),
                ) {
                    Some(native) => vec![native],
                    None => continue,
                },
            };
            for native in native_bars {
                // The fill touches the native metal, and so joins what reaches
                // the pins that it holds, as well as the pad.
                let held: BTreeSet<String> = given
                    .terminals
                    .iter()
                    .filter(|(pin, t)| {
                        t.layer == terminal.layer
                            && t.net == terminal.net
                            && match checked_region(given, pin) {
                                Some(region) => region.overlaps_interior_rect(&native),
                                None => native.contains(&t.rect),
                            }
                    })
                    .map(|(name, _)| given.alias_of(name).to_string())
                    .collect();
                for pad in footprints {
                    // A via at the end's own pin is left out. Taking it would
                    // draw the same on every request, as the pin's window holds
                    // the via's pad within the pin, and so within the native
                    // metal, where no gap faces it; a unit case holds that it
                    // is left out.
                    if !(given.is_via(&pad.owner)
                        && pad.layer == terminal.layer
                        && pad.net == terminal.net
                        && joints.contains(given.alias_of(&pad.owner))
                        && given.alias_of(&pad.owner) != given.alias_of(end))
                    {
                        continue;
                    }
                    let Some(fill) = native_end(given, first, &native, pad, &held)? else {
                        continue;
                    };
                    let shape = given.at(&fill)?;
                    let r = shape.rect;
                    candidates.push(((r.x0, r.y0, r.x1, r.y1), fill, shape));
                }
            }
        }
    }
    let mut drawn: Vec<Shape> = footprints
        .iter()
        .map(|f| given.at(f))
        .collect::<Result<_, _>>()?;
    // By their own rectangles, stably: the order decides which of two fills
    // that cover each other is kept.
    candidates.sort_by_key(|(key, _, _)| *key);
    let mut fills = Vec::new();
    for (_, fill, shape) in candidates {
        if !drawn
            .iter()
            .chain(given.base_shapes)
            .any(|s| s.layer == shape.layer && s.net == shape.net && s.rect.contains(&shape.rect))
        {
            fills.push(fill);
            drawn.push(shape);
        }
    }
    Ok(fills)
}

/// The fill between `native` and `pad` along `run`'s direction, if they
/// face across a gap under the spacing within a common extent across of the
/// layer's least width, joining the pad and the pins `held` on the native
/// metal.
fn native_end(
    given: &Given<'_>,
    run: &Segment,
    native: &Rect,
    pad: &Footprint,
    held: &BTreeSet<String>,
) -> Result<Option<Footprint>, Error> {
    let tech = given.tech;
    let r = given.at(pad)?.rect;
    let along_x = horizontal(run);
    let wide = |v: i64| i128::from(v);
    // Along the run: the native metal's edge, fixed, and the pad's, which
    // follows the pad's point.
    let (near, far) = if along_x {
        (native.x0, native.x1)
    } else {
        (native.y0, native.y1)
    };
    let (low, high) = if along_x { (r.x0, r.x1) } else { (r.y0, r.y1) };
    let (start, stop) = if along_x {
        (&pad.x0, &pad.x1)
    } else {
        (&pad.y0, &pad.y1)
    };
    let (gap, along) = if low >= far {
        (
            wide(low) - wide(far),
            (Expr::new("$zero", far.into()), start.clone()),
        )
    } else if high <= near {
        (
            wide(near) - wide(high),
            (stop.clone(), Expr::new("$zero", near.into())),
        )
    } else {
        return Ok(None);
    };
    // Across it: the common extent, each edge the inner of the two.
    let (n0, n1) = if along_x {
        (native.y0, native.y1)
    } else {
        (native.x0, native.x1)
    };
    let (p0, p1) = if along_x { (r.y0, r.y1) } else { (r.x0, r.x1) };
    let (e0, e1) = if along_x {
        (&pad.y0, &pad.y1)
    } else {
        (&pad.x0, &pad.x1)
    };
    if wide(n1.min(p1)) - wide(n0.max(p0)) < wide(tech.width(&pad.layer)?) {
        return Ok(None);
    }
    let across = (
        if p0 >= n0 {
            e0.clone()
        } else {
            Expr::new("$zero", n0.into())
        },
        if p1 <= n1 {
            e1.clone()
        } else {
            Expr::new("$zero", n1.into())
        },
    );
    let what_native = format!(
        "the fill of {}'s end: native {} ({}) {native}",
        run.name, pad.layer, pad.net
    );
    let what_pad = format!(
        "the fill of {}'s end: {}'s {} pad {r}",
        run.name, pad.owner, pad.layer
    );
    let space = tech
        .space(&pad.layer, None)?
        .max(placing::wide_space(
            tech,
            &pad.layer,
            placing::narrowest(native),
            &what_native,
        )?)
        .max(placing::wide_space(
            tech,
            &pad.layer,
            placing::narrowest(&r),
            &what_pad,
        )?);
    if !(1..wide(space)).contains(&gap) {
        return Ok(None);
    }
    let (x0, x1) = if along_x {
        along.clone()
    } else {
        across.clone()
    };
    let (y0, y1) = if along_x { across } else { along };
    Ok(Some(Footprint {
        owner: format!("$native_end:{}:{}", run.name, pad.owner),
        layer: pad.layer.clone(),
        net: pad.net.clone(),
        x0,
        y0,
        x1,
        y1,
        joins: pad.joins.union(held).cloned().collect(),
        of: vec![pad.owner.clone()],
    }))
}

/// A layer and a net, by which a net's metal is gathered.
type LayerNet = (String, String);

/// A shape drawn before the routing, with what stands at its pins
/// (`native_joints`).
type Joined<'a> = (&'a Shape, &'a BTreeSet<String>);

/// The fills between two of `footprints` of one net on one conductor, or
/// one of them and a shape drawn before the routing of its net there, each
/// with its joints, that the proof takes as one conductor (`one`), where
/// they face each other along x or y across a gap under the layer's space,
/// or the wide metal's: the gap, within their common extent across it,
/// unless the net's metal covers it already, or that extent is under the
/// layer's least width. The nearest pairs first, then by the fill's own
/// rectangle; a fill isn't paired with other shapes in turn.
fn joined_gaps(
    given: &Given<'_>,
    footprints: &[Footprint],
    one: &dyn Fn(&Footprint, &Footprint) -> bool,
) -> Result<Vec<Footprint>, Error> {
    let tech = given.tech;
    let mut groups: Ordered<(String, String), Vec<&Footprint>> = Ordered::new();
    for f in footprints {
        if tech.is_conductor(&f.layer) {
            groups
                .setdefault((f.layer.clone(), f.net.clone()), Vec::new)
                .push(f);
        }
    }
    let mut native: Ordered<LayerNet, Vec<Joined<'_>>> = Ordered::new();
    assert_eq!(
        given.base_shapes.len(),
        given.joints.len(),
        "a joint of each shape"
    );
    for (s, j) in given.base_shapes.iter().zip(given.joints) {
        native
            .setdefault((s.layer.clone(), s.net.clone()), Vec::new)
            .push((s, j));
    }
    let mut fills: Vec<Footprint> = Vec::new();
    for ((layer, net), members) in groups.iter() {
        let mine = native
            .get(&(layer.clone(), net.clone()))
            .cloned()
            .unwrap_or_default();
        let rects: Vec<Rect> = members
            .iter()
            .map(|f| Ok(given.at(f)?.rect))
            .collect::<Result<_, Error>>()?;
        // The shapes drawn before the routing, after the routed ones, as
        // footprints where they stand, each with its joints.
        let drawn: Vec<Footprint> = mine
            .iter()
            .enumerate()
            .map(|(k, (s, j))| Footprint {
                joins: (*j).clone(),
                ..placing::fixed(&format!("$native:{k}"), s)
            })
            .collect();
        let mut all: Vec<&Footprint> = members.clone();
        all.extend(drawn.iter());
        let mut every: Vec<Rect> = rects.clone();
        every.extend(mine.iter().map(|(s, _)| s.rect));
        let mut pairs = facing_pairs(tech, layer, net, &all, &every, one, members.len())?;
        let least = i128::from(tech.width(layer)?);
        let mut added: Vec<Rect> = Vec::new();
        // The nearest first, and of those as near, by the fill's own
        // rectangle, stably: the order decides which fill closes a gap
        // where another's covers it.
        pairs.sort_by_key(|p| (p.gap, p.key));
        for pair in pairs {
            let across = match pair.axis {
                Axis::X => i128::from(pair.rect.y1) - i128::from(pair.rect.y0),
                Axis::Y => i128::from(pair.rect.x1) - i128::from(pair.rect.x0),
            };
            if across < least {
                // A fill as narrow would trade the notch for a width
                // violation: the gap stays open, which the proof lacks.
                continue;
            }
            let near: Vec<Rect> = rects
                .iter()
                .chain(&added)
                .copied()
                .chain(mine.iter().map(|(s, _)| s.rect))
                .filter(|m| m.overlaps(&pair.rect))
                .collect();
            if covered(
                &pair.rect,
                near.into_iter().map(Ok::<Rect, std::convert::Infallible>),
            )
            .unwrap_or_else(|e| match e {})
            {
                continue;
            }
            let mut fill = pair.fill;
            fill.owner = format!("{}:{}", fill.owner, fills.len());
            fills.push(fill);
            added.push(pair.rect);
        }
    }
    Ok(fills)
}

/// Two shapes of one net that face each other across a gap that a fill
/// would close: the gap, the fill's rectangle as a key, the fill, its
/// rectangle, and the axis.
struct Pair {
    gap: i128,
    key: (i64, i64, i64, i64),
    fill: Footprint,
    rect: Rect,
    axis: Axis,
}

/// The pairs of `members`, one net's footprints on `layer` drawn at
/// `rects`, the first `routed` of them the routing's and the others drawn
/// before it, that face each other along x or y across a gap under the
/// layer's space, or the wide metal's, and that the proof takes as one
/// conductor (`one`), of which one at least is the routing's. A fill beside
/// a shape drawn before the routing names the routing's object alone. A
/// width past the 64 bits in which the rules take one is refused before
/// they take it, the first in the members' order.
#[allow(clippy::too_many_arguments)]
fn facing_pairs(
    tech: &Tech,
    layer: &str,
    net: &str,
    members: &[&Footprint],
    rects: &[Rect],
    one: &dyn Fn(&Footprint, &Footprint) -> bool,
    routed: usize,
) -> Result<Vec<Pair>, Error> {
    let what = |i: usize| {
        if i < routed {
            format!(
                "the fills of {layer} ({net}): {}'s shape {}",
                members[i].owner, rects[i]
            )
        } else {
            format!(
                "the fills of {layer} ({net}): a shape drawn before the routing {}",
                rects[i]
            )
        }
    };
    let mut widest = 0;
    for (i, r) in rects.iter().enumerate() {
        widest = widest.max(placing::wide_space(
            tech,
            layer,
            placing::narrowest(r),
            &what(i),
        )?);
    }
    let reach = i128::from(tech.space(layer, None)?.max(widest));
    // By their left edges, to pair only those that stand near enough.
    let mut order: Vec<usize> = (0..members.len()).collect();
    order.sort_by_key(|&i| (rects[i].x0, i));
    let wide = |v: i64| i128::from(v);
    let mut pairs = Vec::new();
    for (k, &i) in order.iter().enumerate() {
        let r = &rects[i];
        for &j in &order[k + 1..] {
            let s = &rects[j];
            if wide(s.x0) >= wide(r.x1) + reach {
                break;
            }
            if i >= routed && j >= routed {
                continue;
            }
            let space = wide(
                tech.space(layer, None)?
                    .max(placing::wide_space(
                        tech,
                        layer,
                        placing::narrowest(r),
                        &what(i),
                    )?)
                    .max(placing::wide_space(
                        tech,
                        layer,
                        placing::narrowest(s),
                        &what(j),
                    )?),
            );
            let across_y = wide(r.y1.min(s.y1)) - wide(r.y0.max(s.y0));
            let across_x = wide(r.x1.min(s.x1)) - wide(r.x0.max(s.x0));
            let gap_x = (wide(s.x0) - wide(r.x1)).max(wide(r.x0) - wide(s.x1));
            let gap_y = (wide(s.y0) - wide(r.y1)).max(wide(r.y0) - wide(s.y1));
            let axis = if across_y > 0 && (1..space).contains(&gap_x) {
                Axis::X
            } else if across_x > 0 && (1..space).contains(&gap_y) {
                Axis::Y
            } else {
                continue;
            };
            let (low, high) = (i.min(j), i.max(j));
            if !one(members[low], members[high]) {
                continue;
            }
            let (mut fill, rect) =
                between(members[low], members[high], &rects[low], &rects[high], axis);
            if high >= routed {
                // Beside a shape drawn before the routing.
                fill.of = objects_of(members[low]);
                fill.owner = format!("$native_fill:{}", members[low].owner);
            }
            pairs.push(Pair {
                gap: if axis == Axis::X { gap_x } else { gap_y },
                key: (rect.x0, rect.y0, rect.x1, rect.y1),
                fill,
                rect,
                axis,
            });
        }
    }
    Ok(pairs)
}

/// What a lowering draws reads of it (`drawn_graph`'s arguments): its
/// request, rules and graph, each node by name, the pins' terminals as the
/// pass moved them, the straight runs, each segment's footprint, the
/// boundaries by node, the wires that continue a rail, the shapes drawn
/// before the routing, the footprints with their cuts, the solve's
/// coordinates, each row's and frame's offset where it stands, the
/// keep-off's gates, how many constraints the solve held, the accesses'
/// bounds, the orders that the solve stated of those that a picture leaves
/// open, the spacings that the solve kept, the choices of the vias' cuts
/// with the option that the solve took of each and each via's choice, and
/// each node's net.
pub struct Drawing<'a> {
    pub request: &'a Request,
    pub tech: &'a Tech,
    pub graph: &'a Graph,
    pub nodes: &'a Ordered<String, Node>,
    pub terminals: &'a Ordered<String, Shape>,
    pub runs: &'a [Vec<Segment>],
    pub local_segments: &'a Ordered<String, Footprint>,
    pub boundaries: &'a Ordered<String, Boundary>,
    pub continued: &'a proofs::Continued,
    pub base_shapes: &'a [Shape],
    pub footprints: &'a [Footprint],
    pub coordinates: &'a Coordinates,
    pub rows_at: &'a Ordered<String, i64>,
    pub gates: &'a [Gate],
    pub held: &'a [Held],
    pub constraints: usize,
    pub access_bounds: &'a [AccessBound],
    pub opened: &'a [SpatialOrder],
    pub kept: &'a [Spaced],
    pub choices: &'a [CutChoice],
    pub chosen: &'a Ordered<String, usize>,
    pub chosen_of: &'a Ordered<String, (CutChoice, BTreeSet<String>)>,
    pub nets: &'a Ordered<String, String>,
    pub end_rooms: &'a [Footprint],
}

/// What the lowering draws (`drawn_graph`), its footprints at the solved
/// coordinates, its exports checked, as plain values (`Drawn`): each node's
/// point, the shapes, the runs, the accesses' bounds, the orders that the
/// solve took, and what its caller applies, with the exports' pins, the
/// wires at the cell's edges, the spacings and widths that `finish` checks,
/// the cuts chosen, and the rooms that the solve took (`rooms_taken`), its
/// caller's to report with the other choices' values. Refused, a
/// LayoutError, for an export that the graph doesn't hold, for a shape that
/// the layout couldn't draw on what the request places, and where other
/// nets' metal stands on a matched group's gates beyond the keep-off
/// (`check_kept_off`); a CellError where the cell is finished
/// (`Error::Cell`).
pub fn drawn_graph(given: &Drawing<'_>) -> Result<Drawn, Error> {
    check_exports(given)?;
    // The rooms of the end pads where the solve put them, which it reports
    // and draws none of.
    let end_rooms = given
        .end_rooms
        .iter()
        .map(|f| {
            Ok((
                f.owner.clone(),
                f.shape(given.coordinates).map_err(Error::Layout)?,
            ))
        })
        .collect::<Result<Vec<(String, Shape)>, Error>>()?;
    let mut sorted: Vec<&Footprint> = given.footprints.iter().collect();
    sorted.sort_by(|a, b| (a.object(), &a.owner, &a.layer).cmp(&(b.object(), &b.owner, &b.layer)));
    let drawn: Vec<(String, Shape)> = sorted
        .iter()
        .map(|f| {
            Ok((
                f.object().to_string(),
                f.shape(given.coordinates).map_err(Error::Layout)?,
            ))
        })
        .collect::<Result<_, Error>>()?;
    // The gates where their rows stand as the solve placed them.
    let mut at_rows: Coordinates = given
        .rows_at
        .iter()
        .map(|(name, &offset)| (name.clone(), i128::from(offset)))
        .collect();
    at_rows.extend(given.coordinates.iter().map(|(k, &v)| (k.clone(), v)));
    let gates: Vec<Gate> = given
        .gates
        .iter()
        .map(|g| {
            Ok(Gate {
                channel: g.at.shape(&at_rows).map_err(Error::Layout)?.rect,
                ..g.clone()
            })
        })
        .collect::<Result<_, Error>>()?;
    keep_off::check_kept_off(&gates, &drawn, given.base_shapes).map_err(|error| match error {
        metric::Error::Refused(text) => Error::Layout(text),
        other => panic!("the keep-off's check raised {other:?}"),
    })?;
    // The members held for no unrelated conductors, their gates where the
    // rows stand, against every shape drawn (`check_held`).
    let held: Vec<Held> = given
        .held
        .iter()
        .map(|h| {
            let gates = h
                .gates
                .iter()
                .map(|g| {
                    Ok(Gate {
                        channel: g.at.shape(&at_rows).map_err(Error::Layout)?.rect,
                        ..g.clone()
                    })
                })
                .collect::<Result<Vec<Gate>, Error>>()?;
            Ok(Held { gates, ..h.clone() })
        })
        .collect::<Result<_, Error>>()?;
    keep_off::check_held(&held, &drawn, given.base_shapes).map_err(|error| match error {
        metric::Error::Refused(text) => Error::Layout(text),
        other => panic!("the keep-off's check raised {other:?}"),
    })?;
    for (_, shape) in &drawn {
        check_drawable(given.request, given.tech, shape)?;
    }
    let (pins, to_edges, meeting) = at_edges(given)?;
    // The reading registers both coordinates of every node, and the solve
    // returns every registered variable before realization begins.
    let coordinate = |name: String| -> i64 {
        let value = *given
            .coordinates
            .get(&name)
            .unwrap_or_else(|| panic!("the solved coordinates omit {}", quoted(&name)));
        // A point of the solve's, whose footprints' shapes held it in 64
        // bits.
        i64::try_from(value).expect("a point of 64 bits")
    };
    let mut names: Vec<&String> = given.nodes.iter().map(|(n, _)| n).collect();
    names.sort();
    let points = names
        .into_iter()
        .map(|n| {
            (
                n.clone(),
                coordinate(format!("{n}.x")),
                coordinate(format!("{n}.y")),
            )
        })
        .collect();
    let single: BTreeSet<String> = statements::single_vias(&given.request.stated)
        .into_iter()
        .map(|(via, _)| via)
        .collect();
    // The solve selects one option of every choice passed to it.
    let option = |c: &CutChoice| -> Way {
        let k = *given
            .chosen
            .get(c.name.as_str())
            .unwrap_or_else(|| panic!("choice {} has no chosen option", quoted(&c.name)));
        results::way(&c.options[k])
    };
    let mut kept: Vec<Kept> = given.kept.iter().cloned().map(Kept::Spaced).collect();
    kept.extend(
        given
            .graph
            .widths
            .iter()
            .map(|w| Kept::Widened(statements::widened(&w.nets, w.nm, &w.layers))),
    );
    kept.extend(given.graph.same_metals.iter().map(|m| {
        Kept::SameMetal(SameMetal {
            members: m.members.clone(),
            coverage: match m.coverage.as_known() {
                Some(graph::same_metal::Coverage::EQUAL) => statements::Coverage::Equal,
                Some(graph::same_metal::Coverage::NONE) => statements::Coverage::Nothing,
                // The graph's decoding refuses a statement of no coverage.
                _ => panic!("a statement of the same metal of no coverage"),
            },
        })
    }));
    Ok(Drawn {
        points,
        shapes: drawn,
        constraints: i64::try_from(given.constraints).expect("a count of constraints"),
        runs: given
            .runs
            .iter()
            .map(|run| {
                (
                    run[0].name.clone(),
                    run.iter().map(|s| s.name.clone()).collect(),
                )
            })
            .collect(),
        access_bounds: given.access_bounds.to_vec(),
        orders: given.opened.to_vec(),
        pins,
        to_edges,
        meeting,
        kept,
        // The choices that the solve kept at one cut, but those that the
        // block states.
        cuts_kept: given
            .choices
            .iter()
            .filter(|c| option(c) == Way::One && !single.contains(&c.name))
            .map(|c| {
                (
                    c.name.clone(),
                    "the solve finds no room for a second cut".to_string(),
                )
            })
            .collect(),
        vias_found: BTreeSet::new(),
        named_cuts: Vec::new(),
        single_vias: Vec::new(),
        orders_found: Vec::new(),
        end_rooms,
        discovery: Discovery::default(),
        // Its pass's caller's: the objective's levels at the solve's point
        // (assembly's `objective_at`), the pads' sides that the solve took
        // (assembly's `realized`), the passes' work and the other choices'
        // values, the orders' and the gaps' (the crate `passes`).
        objective: Objective::default(),
        decided: None,
        decided_points: Vec::new(),
        work: Work::default(),
        choices: Choices {
            rooms: rooms_taken(given, option),
            ..Choices::default()
        },
    })
}

/// The room that the solve took of each of `given`'s choices of the vias'
/// cuts that draws a via, in their order (`RoomTaken`), each via as the
/// drawing draws it (`chosen_of`): a via that two choices name by the later,
/// as the footprints read it, so that a drawing request's decision whose
/// choices share a via reports the room that the via drew, and a choice
/// that draws none of its vias, each drawn by a later one, takes no room;
/// each room's name and the vias that it draws, each once, in the choice's
/// order of its members, with its net and the cuts that a connection has
/// alone at it; the way of the option that the solve took (`option`); what
/// narrowed its ways before the solve (`RoomMode::of`); the group that its
/// vias form without statements; and whether the request's statements, a
/// drawing request's its first request's, give the room, naming each via
/// that it drew to stand two cuts (`two_cuts`) or one (`single_cuts`'s
/// `at`), as the single-cut pass narrows a choice to the way that its
/// statement gives (the crate `via_choices`). That is the statements' to
/// say, not the options' count: a drawing request's decision may offer a
/// choice one option with no statement, which no statement of the layout's
/// then pins. A room that a statement names but in part is not given.
fn rooms_taken(given: &Drawing<'_>, option: impl Fn(&CutChoice) -> Way) -> Vec<RoomTaken> {
    let stated = &given.request.stated;
    let named: BTreeSet<String> = statements::single_vias(stated)
        .into_iter()
        .map(|(via, _)| via)
        .chain(
            statements::stated_two_cut_vias(stated)
                .into_iter()
                .map(|(via, _)| via),
        )
        .collect();
    given
        .choices
        .iter()
        .filter_map(|c| {
            let mut drawn: BTreeSet<&str> = BTreeSet::new();
            let vias: Vec<RoomVia> = c
                .members
                .iter()
                .filter_map(|(via, _)| {
                    let (by, cuts) = given.chosen_of.get(via.as_str())?;
                    (by.name == c.name && drawn.insert(via.as_str())).then(|| RoomVia {
                        via: via.clone(),
                        // Every node has its net (`proofs::checked` refuses
                        // a component of the graph without one), and a
                        // choice's members are the graph's vias: a first
                        // request's choices are made of them, and a drawing
                        // request's decision is refused a member that names
                        // none (`passes::members_checked`).
                        net: given
                            .nets
                            .get(via.as_str())
                            .unwrap_or_else(|| panic!("via {via} of no net"))
                            .clone(),
                        cuts: cuts.clone(),
                    })
                })
                .collect();
            let stated = vias.iter().all(|v| named.contains(&v.via));
            (!vias.is_empty()).then(|| RoomTaken {
                choice: c.name.clone(),
                vias,
                way: option(c),
                mode: RoomMode::of(c),
                free: c.free.clone(),
                stated,
            })
        })
        .collect()
}

/// Refuse an export that the graph doesn't hold: of a port that the module
/// lacks, of a segment or pin that the graph lacks, of another net, or a
/// run's that names no segment of it.
fn check_exports(given: &Drawing<'_>) -> Result<(), Error> {
    let segments: BTreeSet<&str> = given
        .graph
        .segments
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    let ports: BTreeSet<&str> = given
        .request
        .circuit
        .module
        .ports
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    for export in &given.graph.exports {
        let shown = export_text(export);
        if !ports.contains(export.net.as_str()) {
            return Err(Error::Layout(format!(
                "export {shown}: needs a selected segment or pin and module port"
            )));
        }
        for segment in std::iter::once(&export.segment).chain(&export.parts) {
            let segment = segment.as_str();
            if !segments.contains(segment) && !given.terminals.contains_key(segment) {
                return Err(Error::Layout(format!(
                    "export {shown}: needs a selected segment or pin and module port"
                )));
            }
            // The membership check above admits only a terminal or a
            // segment; graph_footprints constructs a local footprint for
            // every segment.
            let net = match given.terminals.get(segment) {
                Some(terminal) => &terminal.net,
                None => {
                    &given
                        .local_segments
                        .get(segment)
                        .unwrap_or_else(|| {
                            panic!("segment {} has no local footprint", quoted(segment))
                        })
                        .net
                }
            };
            if *net != export.net {
                return Err(Error::Layout(format!(
                    "export {shown}: {segment} is on {net}"
                )));
            }
        }
        let segment = export.segment.as_str();
        if export.run && !segments.contains(segment) {
            return Err(Error::Layout(format!(
                "export {shown}: a run's export names one of its segments"
            )));
        }
    }
    Ok(())
}

/// An export as Python's `repr` writes graph.py's `Export`, as the
/// refusals' words name it.
fn export_text(export: &Export) -> String {
    let run = if export.run { "True" } else { "False" };
    if export.parts.is_empty() {
        return format!(
            "Export(net={}, segment={}, run={run})",
            quoted(&export.net),
            quoted(&export.segment),
        );
    }
    let parts: Vec<String> = export.parts.iter().map(|p| quoted(p)).collect();
    let comma = if parts.len() == 1 { "," } else { "" };
    format!(
        "Export(net={}, segment={}, run={run}, parts=({}{comma}))",
        quoted(&export.net),
        quoted(&export.segment),
        parts.join(", ")
    )
}

/// What a lowering draws at the cell's edges: the exports' pins, each with
/// its net; the wires to the cell's edges, each with its side; and those of
/// them that may meet a neighbour's there, the exported ones and those
/// marked to continue a native terminal. A CellError where the cell is
/// finished and it exports a pin.
#[allow(clippy::type_complexity)]
fn at_edges(
    given: &Drawing<'_>,
) -> Result<
    (
        Vec<(String, Shape)>,
        Vec<(String, Edge, Shape)>,
        Vec<(Edge, Shape, bool)>,
    ),
    Error,
> {
    // `exports_checked` admits only existing segments or terminals. This
    // closure reads segments alone; terminals are handled separately below.
    let at = |segment: &str| -> Result<Shape, Error> {
        given
            .local_segments
            .get(segment)
            .unwrap_or_else(|| panic!("segment {} has no local footprint", quoted(segment)))
            .shape(given.coordinates)
            .map_err(Error::Layout)
    };
    let mut exported = Vec::new();
    let mut to_edges = Vec::new();
    let mut meets = Vec::new();
    let mut meeting: BTreeSet<&str> = given.continued.iter().map(|(n, _)| n.as_str()).collect();
    let mut exported_segments: BTreeSet<&str> = BTreeSet::new();
    let mut exported_sources: BTreeSet<&str> = BTreeSet::new();
    for export in &given.graph.exports {
        let segment = export.segment.as_str();
        let shape = if let Some(terminal) = given.terminals.get(segment) {
            exported_sources.insert(proofs::terminal_source(given.nodes, segment));
            terminal.clone()
        } else if export.run {
            // The whole straight run, as drawn: its segments are one width,
            // so the union of their shapes is a rectangle. The exports'
            // check holds the segment to one of the graph's, each in a run.
            let run = given
                .runs
                .iter()
                .find(|r| r.iter().any(|s| s.name == segment))
                .expect("a run of the segment");
            let parts: Vec<Shape> = run.iter().map(|s| at(&s.name)).collect::<Result<_, _>>()?;
            let rect = Rect::bounding(parts.iter().map(|p| p.rect)).expect("a run's parts");
            meeting.extend(run.iter().map(|s| s.name.as_str()));
            exported_segments.extend(run.iter().map(|s| s.name.as_str()));
            Shape::new(&parts[0].layer, rect, &parts[0].net)
        } else {
            meeting.insert(segment);
            exported_segments.insert(segment);
            at(segment)?
        };
        let shape = if export.parts.is_empty() {
            shape
        } else {
            // The pin's other parts, which with the segment's make one
            // rectangle on its layer: a tap row's rail exported to both
            // edges, from edge to edge.
            let mut parts = vec![shape];
            for part in &export.parts {
                parts.push(match given.terminals.get(part.as_str()) {
                    Some(terminal) => {
                        exported_sources
                            .insert(proofs::terminal_source(given.nodes, part.as_str()));
                        terminal.clone()
                    }
                    None => {
                        meeting.insert(part.as_str());
                        exported_segments.insert(part.as_str());
                        at(part)?
                    }
                });
            }
            one_rectangle(export, &parts)?
        };
        check_open(given.request)?;
        exported.push((export.net.clone(), shape));
    }
    // The edges are those of what is drawn now: `finish` checks that
    // nothing drawn later moves them past these wires.
    for s in &given.graph.segments {
        for end in [&s.start, &s.end] {
            if let Some(boundary) = given.boundaries.get(end.as_str()) {
                let shape = at(&s.name)?;
                let side = edge_of(boundary);
                to_edges.push((s.name.clone(), side, shape.clone()));
                if meeting.contains(s.name.as_str()) {
                    let is_exported = exported_segments.contains(s.name.as_str())
                        || proofs::continues_exported_source(
                            given.continued,
                            &s.name,
                            &exported_sources,
                        );
                    meets.push((side, shape, is_exported));
                }
            }
        }
    }
    Ok((exported, to_edges, meets))
}

/// The pin that an export's `parts`, `parts` its shapes, make: the box of
/// them, which they cover on one layer. A refusal where they don't, as a
/// pin is one rectangle.
fn one_rectangle(export: &Export, parts: &[Shape]) -> Result<Shape, Error> {
    let first = &parts[0];
    let rect = Rect::bounding(parts.iter().map(|p| p.rect)).expect("a pin's parts");
    let held = covered(
        &rect,
        parts
            .iter()
            .map(|p| Ok::<Rect, std::convert::Infallible>(p.rect)),
    )
    .unwrap_or_else(|never| match never {});
    if parts.iter().any(|p| p.layer != first.layer) || !held {
        return Err(Error::Layout(format!(
            "export {}: its parts make no one rectangle on one layer, which a pin is",
            export_text(export)
        )));
    }
    Ok(Shape::new(&first.layer, rect, &first.net))
}

/// A boundary's side as the cell's edge. Panics on one that graph.proto
/// doesn't know, which the request's decoding refuses.
fn edge_of(boundary: &Boundary) -> Edge {
    match boundary.side.as_known() {
        Some(Side::TOP) => Edge::Top,
        Some(Side::BOTTOM) => Edge::Bottom,
        Some(Side::LEFT) => Edge::Left,
        Some(Side::RIGHT) => Edge::Right,
        _ => panic!("a boundary of no side"),
    }
}

/// A CellError where the cell that `request` draws is finished, as
/// `Layout.apply` couldn't draw in it, in the words of cell.py's
/// `_check_open`.
fn check_open(request: &Request) -> Result<(), Error> {
    if request.placed.frozen {
        return Err(Error::Cell(format!(
            "{} is finished and can't change",
            request.circuit.name
        )));
    }
    Ok(())
}

/// Refuse where `Layout.apply` couldn't draw `shape` as routing on what
/// `request` places, as `Layout._add_generated` would: in a finished cell
/// (a CellError), on a layer that the PDK hasn't, by `tech`, or on a net
/// that the schematic hasn't.
fn check_drawable(request: &Request, tech: &Tech, shape: &Shape) -> Result<(), Error> {
    check_open(request)?;
    let view = spacing::Shape {
        layer: &shape.layer,
        rect: shape.rect,
        net: &shape.net,
    };
    match statements::generated_problem(tech, &request.circuit.module, &request.circuit.name, &view)
    {
        Some(wrong) => Err(Error::Layout(wrong)),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "realization_tests.rs"]
mod tests;
