//! The realization from the solved geometry, in Rust
//! (proposals/lowering_in_rust.md, steps 7 and 8): of realization.py, the
//! fills of the small same-net notches that the drawing leaves (`filled`),
//! which the single-cut pass's drawing, and so the decide pass, reads; what
//! the lowering draws (`drawn_graph`) comes with step 8. Each fill is a
//! footprint whose edges are those of the shapes that it joins, so that
//! the separation proof follows them wherever the solve could put them. A
//! width that the rules take past their 64 bits is refused before they take
//! it, in the Python's words.

use std::collections::BTreeSet;

use exact::Ordered;
use geometry::{Rect, covered};
use graph_rows::Track;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use graph_rust_proto::ledare::routing::{Graph, NativeAccess, Node, Segment};
use placing::{Coordinates, Expr, Footprint};
use request::Request;
use routing_ir::horizontal;
use shapes::Shape;
use tech::Tech;

/// Why the fills can't be made: a width past the 64 bits in which the rules
/// take one, or a native access's window that its net's metal no longer
/// covers where the single-cut pass moves the rows, the lowering's refusal
/// in its words (a `LayoutError`); or the rules' error.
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

impl From<placing::Wider> for Error {
    fn from(error: placing::Wider) -> Error {
        match error {
            placing::Wider::Layout(text) => Error::Layout(text),
            placing::Wider::Rules(error) => Error::Rules(error),
        }
    }
}

/// What the separation proof takes as one conductor once the fills are
/// made (`filled`'s `one`): `one_conductor` with the graph's pins' sources
/// and the vias whose pads a rail holds (`proofs::held`), of the
/// footprints with the fills.
pub struct One {
    pub sources: Ordered<String, String>,
    pub held: Ordered<String, (String, String)>,
}

impl One {
    /// Whether the proof takes `a` and `b` as one conductor
    /// (`one_conductor`), the wires that continue a rail by `continued`.
    pub fn is_one(
        &self,
        a: &Footprint,
        b: &Footprint,
        continued: &Ordered<String, String>,
    ) -> bool {
        proofs::one_conductor(a, b, continued, &self.sources, &self.held)
    }
}

/// What the fills read of a lowering (`filled`'s arguments): its request,
/// rules and graph, each node by name and its alias, the pins' terminals,
/// the pads at each node, the straight runs, the landings' tracks, the
/// wires that continue a rail, the shapes drawn before the routing with
/// the joints of each, and the solve's coordinates. Each helper reads what
/// the Python's is given.
pub struct Given<'a> {
    pub request: &'a Request,
    pub tech: &'a Tech,
    pub graph: &'a Graph,
    pub nodes: &'a Ordered<String, Node>,
    pub alias: &'a Ordered<String, String>,
    pub terminals: &'a Ordered<String, Shape>,
    pub caps: &'a Ordered<String, Vec<Shape>>,
    pub runs: &'a [Vec<Segment>],
    pub tracks: &'a Ordered<String, Track>,
    pub continued: &'a Ordered<String, String>,
    pub base_shapes: &'a [Shape],
    pub joints: &'a [BTreeSet<String>],
    pub coordinates: &'a Coordinates,
}

impl Given<'_> {
    /// `f` where the solve put it (`at`).
    fn at(&self, f: &Footprint) -> Shape {
        f.shape(self.coordinates)
    }

    /// The solve's coordinate of `variable`; Python's KeyError where it has
    /// none, as every point of the graph's has its.
    fn coordinate(&self, variable: &str) -> i128 {
        *self
            .coordinates
            .get(variable)
            .unwrap_or_else(|| panic!("KeyError: '{variable}'"))
    }

    /// `name`'s alias; every node of the graph has one.
    fn alias_of(&self, name: &str) -> &str {
        self.alias
            .get(name)
            .unwrap_or_else(|| panic!("KeyError: '{name}'"))
    }

    /// Whether `name` is a via of the graph's (`isinstance(nodes.get(name), Via)`).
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
/// between two via pads on one run, between a run's pad and the native
/// metal that holds its pin, and between two shapes of one net that the
/// proof takes as one conductor, a routed one and one drawn before the
/// routing among them, each joining its joints, as the proof reads them. No
/// fill is narrower across its gap than the layer's least width: where one
/// would be, the gap stays open, which the proof lacks. Gives what the
/// proof takes as one conductor, with the fills.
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
    // The same notch between two via pads on one straight run: only their
    // facing gap, within their common extent across.
    pad_joins(given, footprints)?;
    // And between a via pad on a run that leaves a native pin and the native
    // metal of the pin's net that holds the pin, the run's start.
    let ends = native_ends(given, footprints)?;
    footprints.extend(ends);
    // And between any two shapes of one net that the proof takes as one
    // conductor, and so doesn't hold apart, where they face each other
    // across a gap under the space that the net's metal leaves open.
    let mut sources: Ordered<String, String> = Ordered::new();
    for n in &given.graph.nodes {
        if let Some(Kind::Pin(pin)) = &n.kind {
            sources.insert(pin.name.clone(), pin.source.clone());
        }
    }
    let held = proofs::held(
        given.request,
        given.graph,
        given.terminals,
        &sources,
        footprints,
        given.continued,
    );
    let one = One { sources, held };
    let joined = joined_gaps(given, footprints, &|a, b| one.is_one(a, b, given.continued))?;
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
        .unwrap_or_else(|| panic!("KeyError: '{node}'"));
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

/// The largest of `rects` by area, then x0, y0, x1 and y1 (`max(..., key=
/// lambda r: (r.area, r.x0, r.y0, r.x1, r.y1))`), the area exact, as the
/// Python's int is: a rectangle of 64-bit edges may span more.
fn largest(rects: impl IntoIterator<Item = Rect>) -> Option<Rect> {
    let area = |r: &Rect| {
        let span = |low: i64, high: i64| (i128::from(high) - i128::from(low)).unsigned_abs();
        span(r.x0, r.x1) * span(r.y0, r.y1)
    };
    // The first of equal keys, as Python's `max`; equal keys are one
    // rectangle.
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
        .unwrap_or_else(|| panic!("KeyError: '{}'", access.pin))
}

/// `footprints` with the fill between each access's pad and its native bar
/// appended, where a narrow escape leaves a notch under the layer's space
/// between them, and they overlap across the lane by the layer's least
/// width (`_native_joins`). Refused where the bar, which the accesses'
/// bounds found covering the access's window, no longer covers it where the
/// single-cut pass moves the rows, which the Python's `max` of nothing
/// raised on.
fn native_joins(given: &Given<'_>, footprints: &mut Vec<Footprint>) -> Result<(), Error> {
    let tech = given.tech;
    for access in &given.graph.accesses {
        let terminal = terminal_of(given, access);
        let Some(native) = largest(
            given
                .base_shapes
                .iter()
                .filter(|s| {
                    s.layer == terminal.layer
                        && s.net == terminal.net
                        && s.rect.contains(&terminal.rect)
                })
                .map(|s| s.rect),
        ) else {
            return Err(Error::Layout(format!(
                "{}: native access window is not covered by existing same-net metal where the \
                 single-cut pass moves the rows",
                access.name
            )));
        };
        let pad = pad_of(given, &access.landing, &terminal.layer);
        let x = given.coordinate(&format!("{}.x", access.landing));
        let y = given.coordinate(&format!("{}.y", access.landing));
        let left = i128::from(native.x0).max(x + i128::from(pad.x0));
        let right = i128::from(native.x1).min(x + i128::from(pad.x1));
        let gap = i128::from(tech.space(&terminal.layer, None)?);
        let landing_y = format!("{}.y", access.landing);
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
        if right - left < i128::from(tech.width(&terminal.layer)?) {
            // A fill as narrow would be a width violation: the notch stays
            // open, which the proof lacks.
            continue;
        }
        let joins = joins_at(given, footprints, &terminal.layer, &access.landing);
        footprints.push(Footprint {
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
    Ok(())
}

/// The fills between the pad of `access`'s landing, on its native layer,
/// and native metal of its net, but for the metal that holds its pin, which
/// the pad faces across its lane under the spacing (`_native_notches`): the
/// facing gap, within their common extent across the lane, unless a
/// same-net shape covers it or that extent is under the layer's least
/// width, each joining what the pad joins and what the metal does.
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
    let mut fills: Vec<Footprint> = Vec::new();
    for s in given.base_shapes {
        let r = &s.rect;
        if s.layer != *layer || s.net != terminal.net || r.contains(&terminal.rect) {
            continue;
        }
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
        joined.extend(held_pins(given, s));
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
        let rect = given.at(&fill).rect;
        let drawn: Vec<Shape> = footprints.iter().map(|f| given.at(f)).collect();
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
/// which a fill that touches it joins (`_held_pins`).
fn held_pins(given: &Given<'_>, shape: &Shape) -> BTreeSet<String> {
    given
        .terminals
        .iter()
        .filter(|(_, t)| {
            t.layer == shape.layer && t.net == shape.net && shape.rect.contains(&t.rect)
        })
        .map(|(pin, _)| given.alias_of(pin).to_string())
        .collect()
}

/// `footprints` with the fill between two via pads side by side on one
/// straight run appended, where they face each other across a gap under the
/// space within a common extent across the run of the layer's least width
/// (`_pad_joins`).
fn pad_joins(given: &Given<'_>, footprints: &mut Vec<Footprint>) -> Result<(), Error> {
    let tech = given.tech;
    for run in given.runs {
        let first = &run[0];
        let mut joints: BTreeSet<&str> = run
            .iter()
            .flat_map(|s| [s.start.as_str(), s.end.as_str()])
            .map(|n| given.alias_of(n))
            .collect();
        for (n, track) in given.tracks.iter() {
            if track.run.as_deref() == Some(run.as_slice()) {
                joints.insert(given.alias_of(n));
            }
        }
        let mut pads: Vec<(usize, Rect)> = footprints
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                given.is_via(&f.owner)
                    && f.layer == first.layer
                    && joints.contains(given.alias_of(&f.owner))
            })
            .map(|(i, f)| (i, given.at(f).rect))
            .collect();
        let along_x = horizontal(first);
        // Along the run, two at one centre by their own rectangles, never
        // their owners' names.
        pads.sort_by_key(|(_, r)| {
            (
                if along_x { r.cx() } else { r.cy() },
                r.x0,
                r.y0,
                r.x1,
                r.y1,
            )
        });
        let mut found: Vec<Footprint> = Vec::new();
        for (i, pair) in pads.windows(2).enumerate() {
            let [(a, ar), (b, br)] = [pair[0], pair[1]];
            let gap = if along_x {
                i128::from(br.x0) - i128::from(ar.x1)
            } else {
                i128::from(br.y0) - i128::from(ar.y1)
            };
            let what = |f: &Footprint, r: &Rect| {
                format!(
                    "the fills of run {}: {}'s {} pad {r}",
                    first.name, f.owner, f.layer
                )
            };
            let space = tech
                .space(&first.layer, None)?
                .max(placing::wide_space(
                    tech,
                    &first.layer,
                    placing::narrowest(&ar),
                    &what(&footprints[a], &ar),
                )?)
                .max(placing::wide_space(
                    tech,
                    &first.layer,
                    placing::narrowest(&br),
                    &what(&footprints[b], &br),
                )?);
            if !(1..i128::from(space)).contains(&gap) {
                continue;
            }
            let (lo, hi) = if along_x {
                (ar.y0.max(br.y0), ar.y1.min(br.y1))
            } else {
                (ar.x0.max(br.x0), ar.x1.min(br.x1))
            };
            if i128::from(hi) - i128::from(lo) < i128::from(tech.width(&first.layer)?) {
                // A fill as narrow would be a width violation: the notch
                // stays open, which the proof lacks.
                continue;
            }
            let (mut fill, _) = between(
                &footprints[a],
                &footprints[b],
                &ar,
                &br,
                if along_x { Axis::X } else { Axis::Y },
            );
            fill.owner = format!("$pad_join:{}:{i}", first.name);
            found.push(fill);
        }
        // Appended as the Python's loop appends each, which no later pair of
        // this run reads, as the fills are no via's.
        footprints.extend(found);
    }
    Ok(())
}

/// The axis along which two shapes face each other across their gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// The fill between `a` and `b`, drawn at `r` and `s`, which face each
/// other along `axis` across a gap, and where it is drawn (`_between`): the
/// gap, from the facing edge of one to the other's, within their common
/// extent across it, each edge the inner of the two. Its edges are theirs,
/// symbolic.
pub fn between(a: &Footprint, b: &Footprint, r: &Rect, s: &Rect, axis: Axis) -> (Footprint, Rect) {
    let (x0, y0, x1, y1, drawn) = match axis {
        Axis::X => {
            // By their left edges, `a` first where they tie, as the
            // Python's stable sort.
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
/// native metal that holds the pin, on the run's layer and of the pin's net,
/// where their facing gap is under the spacing and their common extent
/// across is at least the layer's least width (`_native_ends`): the facing
/// gap, within that extent, unless a same-net shape covers it, one of these
/// too, taken in the order of their own rectangles.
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
            let Some(native) = largest(
                given
                    .base_shapes
                    .iter()
                    .filter(|s| {
                        s.layer == terminal.layer
                            && s.net == terminal.net
                            && s.rect.contains(&terminal.rect)
                    })
                    .map(|s| s.rect),
            ) else {
                continue;
            };
            // The fill touches the native metal, and so joins what reaches
            // the pins that it holds, as well as the pad.
            let held: BTreeSet<String> = given
                .terminals
                .iter()
                .filter(|(_, t)| {
                    t.layer == terminal.layer && t.net == terminal.net && native.contains(&t.rect)
                })
                .map(|(name, _)| given.alias_of(name).to_string())
                .collect();
            for pad in footprints {
                // A via at the end's own pin is left out, as the Python
                // leaves it out. No request tells the two apart, as the
                // pin's window holds the via's pad within the pin, and so
                // within the native metal, where no gap faces it; a unit
                // case holds it.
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
                let shape = given.at(&fill);
                let r = shape.rect;
                candidates.push(((r.x0, r.y0, r.x1, r.y1), fill, shape));
            }
        }
    }
    let mut drawn: Vec<Shape> = footprints.iter().map(|f| given.at(f)).collect();
    // By their own rectangles, as the Python's stable sort.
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
/// metal (`_native_end`).
fn native_end(
    given: &Given<'_>,
    run: &Segment,
    native: &Rect,
    pad: &Footprint,
    held: &BTreeSet<String>,
) -> Result<Option<Footprint>, Error> {
    let tech = given.tech;
    let r = given.at(pad).rect;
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
/// or the wide metal's (`_joined_gaps`): the gap, within their common
/// extent across it, unless the net's metal covers it already, or that
/// extent is under the layer's least width. The nearest pairs first, then
/// by the fill's own rectangle; a fill isn't paired with other shapes in
/// turn.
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
        let rects: Vec<Rect> = members.iter().map(|f| given.at(f).rect).collect();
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
        // rectangle, as the Python's stable sort.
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
/// would close (`_facing_pairs`' tuples): the gap, the fill's rectangle as
/// a key, the fill, its rectangle, and the axis.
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
/// conductor (`one`), of which one at least is the routing's
/// (`_facing_pairs`). A fill beside a shape drawn before the routing names
/// the routing's object alone. A width past the 64 bits in which the rules
/// take one is refused before they take it, the first in the members'
/// order.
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

#[cfg(test)]
#[path = "realization_tests.rs"]
mod tests;
