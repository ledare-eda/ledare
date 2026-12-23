// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's requests and its results from their messages, as the
//! program reads them (decisions/routing.md, "The lowering's
//! requests and its results, ... are messages ..."): `request_of_message`,
//! `drawing_of_message`, `decision_of_message`, `room_request_of_message`,
//! `conflict_of_message`, `room_of_message`, `drawn_of_message` and
//! `error_of_message`, as messages.py's functions of those names decode
//! them, or did, with the parts that the conversions share (message_parts.py), the
//! native rows', a shape's and an object's decoding (the module
//! `rows_messages`, rows_messages.py's) and the graph's refusals (the
//! module `graph_messages`, graph_messages.py's). Each refusal is the words
//! of messages.py's ValueError, naming the field, and the first that the
//! decoding meets as it reads the message in its order: a message that a
//! record requires left unset; an enum UNSPECIFIED or of a value that its
//! file doesn't know; a key of a mapping, or a member of a set, that comes
//! twice; a rectangle unset or empty; a shape's source that cell.proto
//! doesn't know; after the field that holds it, what the statements', the
//! graph's and the rows' own conversions refuse; native rows whose names of
//! rows and frames, or whose gaps' lists, don't hold together (`rows_of`);
//! a choice of cuts with no option, or an option with no cut or with other
//! cuts than the first's; a chosen option that is none of its choice's
//! every way, or a way that its options leave out, or a choice with none
//! chosen; a layer that the arrays' rule reads without its gaps; and a
//! drawing request whose first request places no native rows, or whose rows
//! and frames aren't its first request's, in their order, or whose decision
//! gives an offset of a row or a frame that they don't hold; a work limit
//! whose limit is unset, or whose `out_of_budget` gainsays it, or whose open
//! choices name a kind of item that is none, or a group of kinds twice; a
//! conflict's
//! factors that aren't one for each row, or a factor that isn't an integer
//! in decimal, as `str` writes it; a row whose axes or edges aren't what
//! its terms give; a drawing's kept statement that is no spacing, width or
//! statement of the same metal, or an order found that is no order; and a
//! relation of a pair ruled out whose order or conflict is unset, or, of an
//! unproven's, whose conflict's text can't be written.
//! The PDK's descriptor, the module, the graph and the orders are
//! copies of their messages. The results' way to their messages, as
//! messages.py's `message_of` and `failure_of` write them, is the module
//! `encoding`.

pub mod encoding;
pub mod graph_messages;
pub mod rows_messages;

pub use encoding::{
    conflict_message, decision_message, drawn_message, failure_message, limits_message,
    room_message,
};

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use buffa::{EnumValue, Enumeration};
use cell_rust_proto::ledare::{Rect as RectMessage, Shape as ShapeMessage};
use circuit_rust_proto::ledare::port;
use conflicts::{
    AlternativeConflict, Conflict, DIGITS, Held, KeptParts, Part, Parts, Row, SiteConflict,
    past_float,
};
use exact::Ordered;
use failures::{
    By, ConstraintFailure, Corner, CornerKind, Failure, InvalidKind, ItemKind, Lack, Lacking, Lead,
    OpenChoices, OpenPair, OrderKinds, RefusedKind, Unfilled, Unproven, Unseparated,
};
use geometry::Rect;
use graph_rust_proto::ledare::routing::SpatialOrder;
use ledare_literals::quoted;
use lowered_rows::{Object, Rows};
use lowering_rust_proto::ledare::lowering;
use num_bigint::BigInt;
use placed::Align;
use placed_rust_proto::ledare::rows as view;
use request::{
    BoundLine, Circuit, Drawing, Edge, GridAxis, LineAxis, LineSource, LineTerm, MirrorSource,
    Placed, PlacedLine, Request, RoomRequest, RowsMidway, Rule,
};
use results::{
    Band, Before, Candidates, Choices, Clusters, Crossing, CutChoice, DecidedBounds, DecidedLevels,
    Decision, Discovery, Drawn, Found, FrameGap, FrameGapTaken, GapTaken, Kept, LandingBound,
    Objective, OrderTaken, PassWork, Room, RoomMode, RoomTaken, RoomVia, RowGap, Ruled, RuledOut,
    RuledOutPair, SideDecided, SideTaken, Undetermined, Way, Work, way,
};
use shapes::{NamedCut, Shape};
use statements::Stated;
use work::{Call, Limit, Limited, Pass, Spent};

/// The first request that `message` holds, or the words of the ValueError
/// that messages.py's `request_of_message` refused it with.
pub fn request_of_message(message: &lowering::Request) -> Result<Request, String> {
    request_of(message, "request")
}

/// The drawing request that `message` holds, or the words of the
/// ValueError that messages.py's `drawing_of_message` refused it with.
pub fn drawing_of_message(message: &lowering::Drawing) -> Result<Drawing, String> {
    drawing_of(message, "drawing")
}

/// The decision that `message` holds, or the words of the ValueError that
/// messages.py's `decision_of_message` refused it with.
pub fn decision_of_message(message: &lowering::Decision) -> Result<Decision, String> {
    decision_of(message, "decision")
}

/// The room's request that `message` holds, or the words of the ValueError
/// that messages.py's `room_request_of_message` refused it with.
pub fn room_request_of_message(message: &lowering::RoomRequest) -> Result<RoomRequest, String> {
    room_request_of(message, "room")
}

/// The conflict that `message` holds, or the words of the ValueError that
/// messages.py's `conflict_of_message` refuses it with.
pub fn conflict_of_message(message: &lowering::Conflict) -> Result<Conflict, String> {
    conflict_of(message, "conflict")
}

/// The room that `message` holds, or the words of the ValueError that
/// messages.py's `room_of_message` refuses it with.
pub fn room_of_message(message: &lowering::Room) -> Result<Room, String> {
    room_of(message, "room")
}

/// What a drawing drew that `message` holds, or the words of the
/// ValueError that messages.py's `drawn_of_message` refuses it with.
pub fn drawn_of_message(message: &lowering::Drawn) -> Result<Drawn, String> {
    drawn_of(message, "drawn")
}

/// The failure that `message` holds, or the words of the ValueError that
/// messages.py's `error_of_message` refuses it with.
pub fn error_of_message(message: &lowering::Failure) -> Result<Failure, String> {
    error_of(message, "failure")
}

fn request_of(message: &lowering::Request, field: &str) -> Result<Request, String> {
    let rules = required(message.rules.as_option(), "rules", field)?;
    let circuit = required(message.circuit.as_option(), "circuit", field)?;
    let placed = required(message.placed.as_option(), "placed", field)?;
    let graph = required(message.graph.as_option(), "graph", field)?;
    let objects = match message.objects.as_option() {
        Some(objects) => Some(unique(
            &format!("{field}.objects"),
            objects.objects.iter().enumerate().map(|(i, o)| {
                Ok((
                    o.name.clone(),
                    object_of(o, &format!("{field}.objects.objects[{i}]"))?,
                ))
            }),
            |k| quoted(k),
        )?),
        None => None,
    };
    let circuit = circuit_of(circuit, &format!("{field}.circuit"))?;
    let stated = message
        .stated
        .iter()
        .enumerate()
        .map(|(i, s)| statements::from_message(s).map_err(|e| format!("{field}.stated[{i}]: {e}")))
        .collect::<Result<Vec<_>, String>>()?;
    let placed = placed_of(placed, &format!("{field}.placed"))?;
    graph_messages::check_graph(graph).map_err(|e| format!("{field}.graph: {e}"))?;
    let pins = unique(
        &format!("{field}.pins"),
        message
            .pins
            .iter()
            .enumerate()
            .map(|(i, p)| Ok((p.name.clone(), pin_shape(p, &format!("{field}.pins[{i}]"))?))),
        |k| quoted(k),
    )?;
    let completion = match word(&message.completion, &format!("{field}.completion"))? {
        lowering::request::Completion::RULE => Rule::Rule,
        _ => Rule::Reversed,
    };
    Ok(Request {
        rules: rules.clone(),
        circuit,
        stated,
        placed,
        graph: graph.clone(),
        pins,
        objects,
        widen: message.widen,
        completion,
        parts: message.parts.as_option().map(parts_of).unwrap_or_default(),
    })
}

/// The parts of a request's drawing (`Parts`), as given: their names and
/// members, a level of no parts among them, which narrows nothing.
fn parts_of(message: &lowering::Parts) -> Parts {
    Parts {
        levels: message
            .levels
            .iter()
            .map(|level| {
                level
                    .parts
                    .iter()
                    .map(|part| Part {
                        name: part.name.clone(),
                        members: part.members.clone(),
                    })
                    .collect()
            })
            .collect(),
    }
}

fn circuit_of(message: &lowering::Circuit, field: &str) -> Result<Circuit, String> {
    let module = required(message.module.as_option(), "module", field)?;
    Ok(Circuit {
        name: message.name.clone(),
        module: module.clone(),
        cut: message.cut,
    })
}

fn placed_of(message: &lowering::Placed, field: &str) -> Result<Placed, String> {
    let native_rows = match message.native_rows.as_option() {
        Some(rows) => Some(rows_of(rows, &format!("{field}.native_rows"))?),
        None => None,
    };
    let shapes = shapes_of(&message.shapes, &format!("{field}.shapes"))?;
    let extent = extent_of(message.extent.as_option(), field)?;
    let abutting = members(
        &format!("{field}.abutting"),
        message
            .abutting
            .iter()
            .enumerate()
            .map(|(i, e)| edge_of(e, &format!("{field}.abutting[{i}]"))),
        |e| quoted(e.name()),
    )?;
    // Every shape read, and refused where it is, before a member that comes
    // twice, as messages.py reads them.
    let terminals = shapes_of(
        &message.matched_terminals,
        &format!("{field}.matched_terminals"),
    )?;
    let matched_terminals = members(
        &format!("{field}.matched_terminals"),
        terminals.into_iter().map(Ok),
        shape_repr,
    )?;
    let bound_lines = message
        .bound_lines
        .iter()
        .enumerate()
        .map(|(i, line)| bound_line_of(line, &format!("{field}.bound_lines[{i}]")))
        .collect::<Result<Vec<_>, String>>()?;
    check_unique_bound_lines(
        &bound_lines,
        native_rows.as_ref(),
        &format!("{field}.bound_lines"),
    )?;
    let grid_axis = message
        .grid_axis
        .as_option()
        .map(|axis| grid_axis_of(axis, native_rows.as_ref(), &format!("{field}.grid_axis")))
        .transpose()?;
    Ok(Placed {
        shapes,
        extent,
        abutting: abutting.into_iter().collect(),
        matched_terminals: matched_terminals.into_iter().collect(),
        frozen: message.frozen,
        native_rows,
        bound_lines,
        grid_axis,
    })
}

/// The axis of `message`, refused where it states no name, is midway between
/// no rows, or names a row that `rows` hold none of, or one row as both, whose
/// middle no gap moves.
fn grid_axis_of(
    message: &lowering::GridAxis,
    rows: Option<&Rows>,
    field: &str,
) -> Result<GridAxis, String> {
    if message.name.is_empty() {
        return Err(format!("{field}.name: empty"));
    }
    if message.midway.is_empty() {
        return Err(format!("{field}.midway: empty"));
    }
    let midway = (message.midway.iter().enumerate())
        .map(|(i, pair)| {
            let field = format!("{field}.midway[{i}]");
            for (row, which) in [(&pair.upper, "upper"), (&pair.lower, "lower")] {
                if !rows.is_some_and(|rows| rows.rows.iter().any(|r| r.name == *row)) {
                    return Err(format!("{field}.{which}: no native row {}", quoted(row)));
                }
            }
            if pair.upper == pair.lower {
                return Err(format!(
                    "{field}: {} both the upper row and the lower",
                    quoted(&pair.upper)
                ));
            }
            Ok(RowsMidway {
                upper: pair.upper.clone(),
                lower: pair.lower.clone(),
                twice_nm: pair.twice_nm,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(GridAxis {
        name: message.name.clone(),
        midway,
    })
}

fn bound_line_of(message: &lowering::BoundLine, field: &str) -> Result<BoundLine, String> {
    use lowering::__buffa::oneof::bound_line::Source as S;
    if message.label.is_empty() {
        return Err(format!("{field}.label: empty"));
    }
    let axis = match word(&message.axis, &format!("{field}.axis"))? {
        lowering::LineAxis::X => LineAxis::X,
        _ => LineAxis::Y,
    };
    let source = match message.source.as_ref() {
        None => return Err(format!("{field}.source: unset")),
        Some(S::Single(term)) => {
            LineSource::Single(line_term_of(term, &format!("{field}.single"))?)
        }
        Some(S::Midpoint(mid)) => {
            let first = required(mid.first.as_option(), "first", &format!("{field}.midpoint"))?;
            let second = required(
                mid.second.as_option(),
                "second",
                &format!("{field}.midpoint"),
            )?;
            LineSource::Midpoint {
                first: line_term_of(first, &format!("{field}.midpoint.first"))?,
                second: line_term_of(second, &format!("{field}.midpoint.second"))?,
            }
        }
        Some(S::Mirror(mirror)) => {
            if mirror.sources.is_empty() {
                return Err(format!("{field}.mirror.sources: empty"));
            }
            let sources = mirror
                .sources
                .iter()
                .enumerate()
                .map(|(i, s)| mirror_source_of(s, &format!("{field}.mirror.sources[{i}]")))
                .collect::<Result<Vec<_>, String>>()?;
            LineSource::Mirror {
                name: mirror.name.clone(),
                sources,
            }
        }
    };
    Ok(BoundLine {
        label: message.label.clone(),
        axis,
        at_nm: message.at_nm,
        source,
    })
}

fn line_term_of(message: &lowering::LineTerm, field: &str) -> Result<LineTerm, String> {
    use lowering::__buffa::oneof::line_term::Kind as K;
    match message.kind.as_ref() {
        None => Err(format!("{field}.kind: unset")),
        Some(K::Segment(name)) => {
            if name.is_empty() {
                return Err(format!("{field}.segment: empty"));
            }
            Ok(LineTerm::Segment(name.clone()))
        }
        Some(K::Node(name)) => {
            if name.is_empty() {
                return Err(format!("{field}.node: empty"));
            }
            Ok(LineTerm::Node(name.clone()))
        }
        Some(K::RailRow(name)) => {
            if name.is_empty() {
                return Err(format!("{field}.rail_row: empty"));
            }
            Ok(LineTerm::RailRow(name.clone()))
        }
        Some(K::Placed(placed)) => Ok(LineTerm::Placed(PlacedLine {
            row: placed.row.clone(),
            frame: placed.frame.clone(),
            local_quarter_nm: placed.local_quarter_nm,
            source_id: placed.source_id.clone(),
        })),
    }
}

fn mirror_source_of(message: &lowering::MirrorSource, field: &str) -> Result<MirrorSource, String> {
    use lowering::__buffa::oneof::mirror_source::Kind as K;
    match message.kind.as_ref() {
        None => Err(format!("{field}.kind: unset")),
        // Empty `frame_origin` is allowed for unframed single-frame `mirror_x` at x = 0.
        Some(K::FrameOrigin(name)) => Ok(MirrorSource::FrameOrigin(name.clone())),
        Some(K::RailRow(name)) => {
            if name.is_empty() {
                return Err(format!("{field}.rail_row: empty"));
            }
            Ok(MirrorSource::RailRow(name.clone()))
        }
        Some(K::PassiveRows(pair)) => {
            if pair.upper.is_empty() {
                return Err(format!("{field}.passive_rows.upper: empty"));
            }
            if pair.lower.is_empty() {
                return Err(format!("{field}.passive_rows.lower: empty"));
            }
            Ok(MirrorSource::PassiveRows {
                upper: pair.upper.clone(),
                lower: pair.lower.clone(),
            })
        }
        Some(K::Placed(placed)) => Ok(MirrorSource::Placed(PlacedLine {
            row: placed.row.clone(),
            frame: placed.frame.clone(),
            local_quarter_nm: placed.local_quarter_nm,
            source_id: placed.source_id.clone(),
        })),
        Some(K::Correspondence(name)) => {
            if name.is_empty() {
                return Err(format!("{field}.correspondence: empty"));
            }
            Ok(MirrorSource::Correspondence(name.clone()))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum CanonicalPlaced {
    /// Explicit occurrence/landmark identity (`PlacedLine.source_id`), kept
    /// separate from the affine anchor so distinct coincident landmarks stay
    /// distinct even on the same row/frame while duplicate bindings to one
    /// landmark collide regardless of anchor spelling.
    Identified(String),
    /// Anonymous placed line (`source_id` empty): preserves `row` so distinct
    /// rows (or a row-anchored line vs a frame/fixed line) stay distinct even
    /// when they share a horizontal anchor and coordinate, while normalizing a
    /// redundant `frame` from `row.frame` on framed layouts (`!Rows.frames.is_empty()`).
    Anonymous {
        row: String,
        frame: String,
        local_quarter_nm: i64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum CanonicalTerm {
    Segment(String),
    Node(String),
    RailRow(String),
    Placed(CanonicalPlaced),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum CanonicalMirrorSource {
    FrameOrigin(String),
    RailRow(String),
    PassiveRows { upper: String, lower: String },
    Placed(CanonicalPlaced),
    Correspondence(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum CanonicalLineSource {
    Single(CanonicalTerm),
    Midpoint(CanonicalTerm, CanonicalTerm),
    Mirror(Vec<CanonicalMirrorSource>),
}

fn canonical_placed(placed: &PlacedLine, rows: Option<&Rows>) -> CanonicalPlaced {
    if !placed.source_id.is_empty() {
        return CanonicalPlaced::Identified(placed.source_id.clone());
    }
    let frame = if !placed.frame.is_empty() || placed.row.is_empty() {
        placed.frame.clone()
    } else {
        rows.filter(|r| !r.frames.is_empty())
            .and_then(|r| r.rows.iter().find(|row| row.name == placed.row))
            .map(|row| row.frame.clone())
            .unwrap_or_default()
    };
    CanonicalPlaced::Anonymous {
        row: placed.row.clone(),
        frame,
        local_quarter_nm: placed.local_quarter_nm,
    }
}

fn canonical_term(term: &LineTerm, rows: Option<&Rows>) -> CanonicalTerm {
    match term {
        LineTerm::Segment(s) => CanonicalTerm::Segment(s.clone()),
        LineTerm::Node(n) => CanonicalTerm::Node(n.clone()),
        LineTerm::RailRow(r) => CanonicalTerm::RailRow(r.clone()),
        LineTerm::Placed(p) => CanonicalTerm::Placed(canonical_placed(p, rows)),
    }
}

fn canonical_mirror_source(source: &MirrorSource, rows: Option<&Rows>) -> CanonicalMirrorSource {
    match source {
        MirrorSource::FrameOrigin(f) => CanonicalMirrorSource::FrameOrigin(f.clone()),
        MirrorSource::RailRow(r) => CanonicalMirrorSource::RailRow(r.clone()),
        MirrorSource::PassiveRows { upper, lower } => CanonicalMirrorSource::PassiveRows {
            upper: upper.clone(),
            lower: lower.clone(),
        },
        MirrorSource::Placed(p) => CanonicalMirrorSource::Placed(canonical_placed(p, rows)),
        MirrorSource::Correspondence(c) => CanonicalMirrorSource::Correspondence(c.clone()),
    }
}

fn canonical_line_source(source: &LineSource, rows: Option<&Rows>) -> CanonicalLineSource {
    match source {
        LineSource::Single(term) => CanonicalLineSource::Single(canonical_term(term, rows)),
        LineSource::Midpoint { first, second } => {
            let a = canonical_term(first, rows);
            let b = canonical_term(second, rows);
            if a == b {
                CanonicalLineSource::Single(a)
            } else if a < b {
                CanonicalLineSource::Midpoint(a, b)
            } else {
                CanonicalLineSource::Midpoint(b, a)
            }
        }
        LineSource::Mirror { sources, .. } => {
            let set: BTreeSet<CanonicalMirrorSource> = sources
                .iter()
                .map(|s| canonical_mirror_source(s, rows))
                .collect();
            CanonicalLineSource::Mirror(set.into_iter().collect())
        }
    }
}

fn describe_canonical_placed(placed: &CanonicalPlaced) -> String {
    match placed {
        CanonicalPlaced::Identified(id) => format!("placed({})", quoted(id)),
        CanonicalPlaced::Anonymous {
            row,
            frame,
            local_quarter_nm,
        } => format!(
            "placed(row={}, frame={}, q={})",
            quoted(row),
            quoted(frame),
            local_quarter_nm
        ),
    }
}

fn describe_term(term: &CanonicalTerm) -> String {
    match term {
        CanonicalTerm::Segment(s) => format!("segment {}", quoted(s)),
        CanonicalTerm::Node(n) => format!("node {}", quoted(n)),
        CanonicalTerm::RailRow(r) => format!("rail {}", quoted(r)),
        CanonicalTerm::Placed(p) => describe_canonical_placed(p),
    }
}

fn describe_mirror_source(source: &CanonicalMirrorSource) -> String {
    match source {
        CanonicalMirrorSource::FrameOrigin(f) => format!("frame_origin({})", quoted(f)),
        CanonicalMirrorSource::RailRow(r) => format!("rail {}", quoted(r)),
        CanonicalMirrorSource::PassiveRows { upper, lower } => {
            format!("passive_rows({}, {})", quoted(upper), quoted(lower))
        }
        CanonicalMirrorSource::Placed(p) => describe_canonical_placed(p),
        CanonicalMirrorSource::Correspondence(c) => format!("correspondence {}", quoted(c)),
    }
}

fn describe_canonical_source(source: &CanonicalLineSource) -> String {
    match source {
        CanonicalLineSource::Single(term) => describe_term(term),
        CanonicalLineSource::Midpoint(a, b) => {
            format!("midpoint({}, {})", describe_term(a), describe_term(b))
        }
        CanonicalLineSource::Mirror(sources) => {
            let parts: Vec<String> = sources.iter().map(describe_mirror_source).collect();
            format!("mirror([{}])", parts.join(", "))
        }
    }
}

fn check_unique_bound_lines(
    bound_lines: &[BoundLine],
    rows: Option<&Rows>,
    field: &str,
) -> Result<(), String> {
    let mut seen: HashMap<(LineAxis, CanonicalLineSource), &str> = HashMap::new();
    for line in bound_lines {
        let canonical = canonical_line_source(&line.source, rows);
        let key = (line.axis, canonical.clone());
        if let Some(prev) = seen.insert(key, line.label.as_str()) {
            return Err(format!(
                "{field}: duplicate {} position for {} ({} and {})",
                line.axis.name(),
                describe_canonical_source(&canonical),
                quoted(prev),
                quoted(&line.label)
            ));
        }
    }
    Ok(())
}

fn drawing_of(message: &lowering::Drawing, field: &str) -> Result<Drawing, String> {
    let first = required(message.first.as_option(), "first", field)?;
    let decision = required(message.decision.as_option(), "decision", field)?;
    let rows = required(message.native_rows.as_option(), "native_rows", field)?;
    let first = request_of(first, &format!("{field}.first"))?;
    // The drawing entry (`passes::drawing`) expects the first request's
    // native rows.
    let given = first.placed.native_rows.as_ref().ok_or_else(|| {
        format!(
            "{field}.first.placed.native_rows: unset, where a drawing request's first \
             request places native rows"
        )
    })?;
    let native_rows = rows_of(rows, &format!("{field}.native_rows"))?;
    // `row_places::moved` pairs the drawing's frames and rows with the
    // first request's by their order, and moves what stands on each by the
    // other's offset.
    let rows_of_names =
        |rows: &Rows| -> Vec<String> { rows.rows.iter().map(|r| r.name.clone()).collect() };
    let frames_of =
        |rows: &Rows| -> Vec<String> { rows.frames.iter().map(|f| f.name.clone()).collect() };
    for (what, again, before) in [
        ("rows", rows_of_names(&native_rows), rows_of_names(given)),
        ("frames", frames_of(&native_rows), frames_of(given)),
    ] {
        if again != before {
            return Err(format!(
                "{field}.native_rows.{what}: {}, where the first request's are {}, in their order",
                list(&again),
                list(&before)
            ));
        }
    }
    let decision = decision_of(decision, &format!("{field}.decision"))?;
    offsets_named(&decision, given, &format!("{field}.decision"))?;
    let shapes = shapes_of(&message.shapes, &format!("{field}.shapes"))?;
    let extent = extent_of(message.extent.as_option(), field)?;
    Ok(Drawing {
        first,
        decision,
        native_rows,
        shapes,
        extent,
    })
}

/// Refuse an offset of `decision`'s of a row or a frame that `rows`, the
/// first request's, don't hold (`_check_offsets`): the decision names the
/// client's rows and frames, and the drawing reads each of its own rows'
/// and frames' offsets by its name, so that it would pass over such an
/// offset without a word.
fn offsets_named(decision: &Decision, rows: &Rows, field: &str) -> Result<(), String> {
    for (what, offsets, word, names) in [
        (
            "row_offsets",
            &decision.row_offsets,
            "row",
            rows.rows.iter().map(|r| &r.name).collect::<HashSet<_>>(),
        ),
        (
            "frame_offsets",
            &decision.frame_offsets,
            "frame",
            rows.frames.iter().map(|f| &f.name).collect::<HashSet<_>>(),
        ),
    ] {
        for (i, (name, _)) in offsets.iter().enumerate() {
            if !names.contains(name) {
                return Err(format!(
                    "{field}.{what}[{i}].{word}: {} names no {word}",
                    quoted(name)
                ));
            }
        }
    }
    Ok(())
}

fn decision_of(message: &lowering::Decision, field: &str) -> Result<Decision, String> {
    let clusters = required(message.clusters.as_option(), "clusters", field)?;
    let discovery = required(message.discovery.as_option(), "discovery", field)?;
    let work = required(message.work.as_option(), "work", field)?;
    let levels = required(message.levels.as_option(), "levels", field)?;
    let bounds = required(message.bounds.as_option(), "bounds", field)?;
    let choices = message
        .choices
        .iter()
        .enumerate()
        .map(|(i, c)| choice_of(c, &format!("{field}.choices[{i}]")))
        .collect::<Result<Vec<CutChoice>, String>>()?;
    let chosen = unique(
        &format!("{field}.chosen"),
        message
            .chosen
            .iter()
            .map(|c| Ok((c.choice.clone(), c.option))),
        |k| quoted(k),
    )?;
    check_chosen(&choices, &chosen, field)?;
    let row_offsets = unique(
        &format!("{field}.row_offsets"),
        message
            .row_offsets
            .iter()
            .map(|o| Ok((o.row.clone(), o.offset))),
        |k| quoted(k),
    )?;
    let frame_offsets = unique(
        &format!("{field}.frame_offsets"),
        message
            .frame_offsets
            .iter()
            .map(|o| Ok((o.frame.clone(), o.offset))),
        |k| quoted(k),
    )?;
    let orders = orders_of(&message.orders, &format!("{field}.orders"))?;
    let clusters = clusters_of(clusters, &format!("{field}.clusters"))?;
    let crossings = crossings_of(&message.crossings, &format!("{field}.crossings"))?;
    let targets = unique(
        &format!("{field}.targets"),
        message.targets.iter().enumerate().map(|(i, t)| {
            let cuts = members(
                &format!("{field}.targets[{i}].cuts"),
                t.cuts.iter().cloned().map(Ok),
                |k| quoted(k),
            )?;
            Ok((t.via.clone(), cuts.into_iter().collect()))
        }),
        |k| quoted(k),
    )?;
    let stated = members(
        &format!("{field}.stated"),
        message.stated.iter().cloned().map(Ok),
        |k| quoted(k),
    )?;
    let discovery = discovery_of(discovery, &format!("{field}.discovery"))?;
    let work = work_of(work, &format!("{field}.work"))?;
    let bounds = bounds_of(bounds, &format!("{field}.bounds"))?;
    let sides = sides_decided_of(&message.sides, &format!("{field}.sides"))?;
    let point = unique(
        &format!("{field}.point"),
        message
            .point
            .iter()
            .map(|c| Ok((c.variable.clone(), c.value))),
        |k| quoted(k),
    )?;
    let site_choices = site_choices_of(&message.site_choices, &format!("{field}.site_choices"))?;
    Ok(Decision {
        chosen,
        row_offsets,
        frame_offsets,
        gaps: message.gaps.clone(),
        orders,
        apart: message.apart.clone(),
        clusters,
        crossings,
        choices,
        targets,
        stated: stated.into_iter().collect(),
        discovery,
        work,
        levels: levels_of(levels),
        bounds,
        sides,
        point,
        site_choices,
    })
}

/// Each site's chosen alternative, by the site's name, in their order
/// (`site_choices_of`): refused where a site comes twice, or a site's or an
/// alternative's name is empty, which names no site of any graph.
fn site_choices_of(
    message: &[lowering::SiteChoice],
    field: &str,
) -> Result<Ordered<String, String>, String> {
    unique(
        field,
        message.iter().enumerate().map(|(i, c)| {
            if c.site.is_empty() || c.alternative.is_empty() {
                return Err(format!(
                    "{field}[{i}]: a site's choice needs the site's and the alternative's names"
                ));
            }
            Ok((c.site.clone(), c.alternative.clone()))
        }),
        |k| quoted(k),
    )
}

/// A reported side's key: its via, its pads' layer, its item and the
/// item's shape, None where the item holds one there.
type SideKey = (String, String, String, Option<i64>);

/// A side as a drawing reports it and a decision carries it, keyed
/// (`_side_of`): refused where its relation is UNSPECIFIED or unknown.
fn side_taken_of(s: &lowering::SideTaken, at: &str) -> Result<(SideKey, SideTaken), String> {
    use statements_rust_proto::ledare::ordered::Relation as R;
    let relation = match word(&s.relation, &format!("{at}.relation"))? {
        R::LEFT_OF => statements::Relation::LeftOf,
        R::RIGHT_OF => statements::Relation::RightOf,
        R::BELOW => statements::Relation::Below,
        _ => statements::Relation::Above,
    };
    Ok((
        (s.via.clone(), s.layer.clone(), s.other.clone(), s.shape),
        SideTaken {
            via: s.via.clone(),
            layer: s.layer.clone(),
            other: s.other.clone(),
            relation,
            shape: s.shape,
        },
    ))
}

/// A side's key as Python's repr writes the tuple (`_SideKey`).
fn side_key_repr((via, layer, other, shape): &SideKey) -> String {
    let shape = shape.map_or("None".to_string(), |k| k.to_string());
    format!(
        "({}, {}, {}, {shape})",
        quoted(via),
        quoted(layer),
        quoted(other)
    )
}

/// The sides that a decision's decide pass took (`_sides_decided_of`), each
/// read in its fields' order: refused where its side is unset, as a
/// drawing's side is read, or its key comes twice.
fn sides_decided_of(
    message: &[lowering::SideDecided],
    field: &str,
) -> Result<Vec<SideDecided>, String> {
    let found = unique(
        field,
        message.iter().enumerate().map(|(i, d)| {
            let at = format!("{field}[{i}]");
            let side = required(d.side.as_option(), "side", &at)?;
            let (key, side) = side_taken_of(side, &format!("{at}.side"))?;
            Ok((key, SideDecided { side, open: d.open }))
        }),
        side_key_repr,
    )?;
    Ok(found.iter().map(|(_, d)| d.clone()).collect())
}

/// The bounds that a decide pass read, which its decision carries
/// (`_bounds_of`): each landing's bound as a drawing's is read
/// (`graph_messages::access_bound_of_message`), its variables as they are,
/// which the drawing request checks against what it draws
/// (`passes::bounds_checked`), and each room's shape.
fn bounds_of(message: &lowering::DecidedBounds, field: &str) -> Result<DecidedBounds, String> {
    let landings = message
        .landings
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let at = format!("{field}.landings[{i}]");
            let bound = required(b.bound.as_option(), "bound", &at)?;
            Ok(LandingBound {
                bound: graph_messages::access_bound_of_message(bound)
                    .map_err(|e| format!("{at}.bound: {e}"))?,
                row: b.row.clone(),
                row_offset: b.row_offset,
                frame: b.frame.clone(),
                frame_offset: b.frame_offset,
            })
        })
        .collect::<Result<Vec<LandingBound>, String>>()?;
    let rooms = message
        .rooms
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let at = format!("{field}.rooms[{i}]");
            let shape = required(o.shape.as_option(), "shape", &at)?;
            Ok((o.owner.clone(), shape_of(shape, &format!("{at}.shape"))?))
        })
        .collect::<Result<Vec<(String, Shape)>, String>>()?;
    Ok(DecidedBounds { landings, rooms })
}

/// A pass (`_PASSES`): refused where it is UNSPECIFIED or unknown.
fn pass_of(value: &EnumValue<lowering::Pass>, field: &str) -> Result<Pass, String> {
    Ok(match word(value, field)? {
        lowering::Pass::SINGLE_CUT => Pass::SingleCut,
        lowering::Pass::DECIDE => Pass::Decide,
        lowering::Pass::DRAW => Pass::Draw,
        _ => Pass::Room,
    })
}

/// A request's work (`_work_of`): each pass read in the order pass,
/// spent; refused where its pass or a call's kind is UNSPECIFIED or
/// unknown, and where a kind of call comes twice; its units as they are.
fn work_of(message: &lowering::Work, field: &str) -> Result<Work, String> {
    let passes = message
        .passes
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let at = format!("{field}.passes[{i}]");
            Ok(PassWork {
                pass: pass_of(&p.r#pass, &format!("{at}.pass"))?,
                spent: spent_of(&p.spent, &format!("{at}.spent"))?,
                units: p.units,
            })
        })
        .collect::<Result<Vec<PassWork>, String>>()?;
    Ok(Work {
        passes,
        units: message.units,
    })
}

/// What each kind of call spent (`_spent_of`), a mapping by its kind:
/// refused where a kind is UNSPECIFIED or unknown, or comes twice.
fn spent_of(message: &[lowering::Spent], field: &str) -> Result<Vec<Spent>, String> {
    use lowering::spent;
    let spent = unique(
        field,
        message.iter().enumerate().map(|(i, s)| {
            let call = match word(&s.call, &format!("{field}[{i}].call"))? {
                spent::Call::SOLVE => Call::Solve,
                spent::Call::MINIMUM => Call::Minimum,
                spent::Call::ANCHORED => Call::Anchored,
                _ => Call::Narrow,
            };
            Ok((
                call,
                Spent {
                    call,
                    calls: s.calls,
                    units: s.units,
                },
            ))
        }),
        |call| quoted(call.name()),
    )?;
    Ok(spent.iter().map(|(_, s)| *s).collect())
}

/// The objective's levels (`_objective_of`), a span left unset None.
fn objective_of(message: &lowering::Objective) -> Objective {
    Objective {
        connections_by_one_cut: message.connections_by_one_cut,
        line_ends: message.line_ends,
        box_height: message.box_height,
        box_width: message.box_width,
        wire_length: message.wire_length,
        bounded_edges: message.bounded_edges,
        choices_not_preferred: message.choices_not_preferred,
        rows_between: message.rows_between.clone(),
    }
}

/// A decide pass's levels of the objective (`_levels_of`).
fn levels_of(message: &lowering::DecidedLevels) -> DecidedLevels {
    DecidedLevels {
        wire_length: message.wire_length,
        bounded_edges: message.bounded_edges,
    }
}

/// Refuse `chosen` unless it takes, for each of `choices` and no other, an
/// option of its every way, as the draw pass reads it, that the choice
/// doesn't leave out, as the decide pass takes none (`_check_chosen`).
fn check_chosen(
    choices: &[CutChoice],
    chosen: &Ordered<String, i64>,
    field: &str,
) -> Result<(), String> {
    let mut by_name: HashMap<&str, &CutChoice> = HashMap::new();
    for (i, c) in choices.iter().enumerate() {
        // The crate `via_rows` keys a choice's options and their binaries,
        // "$binary.cuts.<name>.<k>", by the choice's name.
        if by_name.insert(&c.name, c).is_some() {
            return Err(format!(
                "{field}.choices[{i}].name: {} comes twice",
                quoted(&c.name)
            ));
        }
    }
    for (name, &option) in chosen.iter() {
        let Some(choice) = by_name.get(name.as_str()) else {
            continue; // read by no choice
        };
        let every = choice.every_way();
        // The draw pass (`passes::draw_pass`) takes the chosen option of
        // the choice's every way by its place, and expects that place among
        // them.
        let index = usize::try_from(option)
            .ok()
            .filter(|&k| k < every.options.len());
        let Some(index) = index else {
            return Err(format!(
                "{field}.chosen: {}'s option {option}, where its every way has {}",
                quoted(name),
                every.options.len()
            ));
        };
        let taken = way(&every.options[index]);
        // The crate `via_rows` keeps no option whose way its choice leaves
        // out (`keep`), so the draw pass's choice of that one alone keeps
        // none.
        if every.left_out.contains(&taken) {
            let words = match taken {
                Way::X => "x",
                Way::Y => "y",
                Way::One => "one cut",
            };
            return Err(format!(
                "{field}.chosen: {}'s option {option}, {words}, a way that its options leave out",
                quoted(name)
            ));
        }
    }
    for c in choices {
        // The draw pass expects an option chosen for each choice.
        if chosen.get(&c.name).is_none() {
            return Err(format!(
                "{field}.chosen: none for choice {}",
                quoted(&c.name)
            ));
        }
    }
    Ok(())
}

/// The choice that `message` holds (`_choice_of`): refused also where it has
/// no option, or an option has no cut or other cuts than the first's, which
/// the decide pass reads as every option's, each option's way its first
/// cut's (`every_way`, `way`). Its options' cuts in another order, or ways
/// that differ at an option's cuts, are taken: `every_way` reads them so.
fn choice_of(message: &lowering::CutChoice, field: &str) -> Result<CutChoice, String> {
    // `CutChoice::every_way` reads the first option's cuts.
    let Some(first) = message.options.first() else {
        return Err(format!(
            "{field}.options: none, where a choice has one or more"
        ));
    };
    let cuts: Vec<String> = first.ways.iter().map(|w| w.cut.clone()).collect();
    // `way` reads each option's first cut's way, every option holding the
    // first's cuts.
    if cuts.is_empty() {
        return Err(format!(
            "{field}.options[0].ways: none, where an option has one"
        ));
    }
    let mut sorted_cuts = cuts.clone();
    sorted_cuts.sort();
    for (i, o) in message.options.iter().enumerate() {
        let theirs: Vec<String> = o.ways.iter().map(|w| w.cut.clone()).collect();
        let mut sorted_theirs = theirs.clone();
        sorted_theirs.sort();
        if sorted_theirs != sorted_cuts {
            return Err(format!(
                "{field}.options[{i}]: its cuts {}, where the first option's are {}",
                list(&theirs),
                list(&cuts)
            ));
        }
    }
    let members_of = message
        .members
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let cuts = members(
                &format!("{field}.members[{i}].cuts"),
                m.cuts.iter().cloned().map(Ok),
                |k| quoted(k),
            )?;
            Ok((m.via.clone(), cuts.into_iter().collect()))
        })
        .collect::<Result<Vec<(String, BTreeSet<String>)>, String>>()?;
    let options = message
        .options
        .iter()
        .enumerate()
        .map(|(i, o)| {
            o.ways
                .iter()
                .enumerate()
                .map(|(j, w)| {
                    Ok((
                        w.cut.clone(),
                        way_of(&w.way, &format!("{field}.options[{i}].ways[{j}].way"))?,
                    ))
                })
                .collect::<Result<Vec<(String, Way)>, String>>()
        })
        .collect::<Result<Vec<Vec<(String, Way)>>, String>>()?;
    let left_out = members(
        &format!("{field}.left_out"),
        message
            .left_out
            .iter()
            .enumerate()
            .map(|(i, w)| way_of(w, &format!("{field}.left_out[{i}]"))),
        |w| w.repr().to_string(),
    )?;
    Ok(CutChoice {
        name: message.name.clone(),
        members: members_of,
        options,
        axis: message.axis.clone(),
        line: message.line.clone(),
        left_out: left_out.into_iter().collect(),
        free: message.free.clone(),
    })
}

/// A way of a via's cuts (`_WAYS`): refused where it is UNSPECIFIED or
/// unknown.
fn way_of(value: &EnumValue<lowering::cut_choice::Way>, field: &str) -> Result<Way, String> {
    use lowering::cut_choice::Way as W;
    Ok(match word(value, field)? {
        W::X => Way::X,
        W::Y => Way::Y,
        _ => Way::One,
    })
}

/// The arrays' rule that `message` holds (`_clusters_of`): refused also
/// where a layer of a pair of two vias, or of a via held apart from some
/// holders' cuts drawn before, has no gaps, which the rule reads there
/// (`Clusters::gap`, `Clusters::before_gap`). A pair of other than two vias
/// holds no two cuts apart, nor a via of no holders, and each is taken.
fn clusters_of(message: &lowering::Clusters, field: &str) -> Result<Clusters, String> {
    let layers: HashSet<&str> = message.gaps.iter().map(|g| g.layer.as_str()).collect();
    let mut read: Vec<(String, &str)> = Vec::new();
    for (i, p) in message.pairs.iter().enumerate() {
        // `Clusters::gap` reads the layer's gaps for a pair of two vias
        // alone.
        if p.vias.iter().collect::<HashSet<_>>().len() == 2 {
            read.push((format!("pairs[{i}]"), &p.layer));
        }
    }
    for (i, b) in message.before.iter().enumerate() {
        // `Clusters::before_gap` reads them where the via is held apart
        // from some holder's cuts; from none it reads no gap.
        if !b.holders.is_empty() {
            read.push((format!("before[{i}]"), &b.layer));
        }
    }
    for (at, layer) in read {
        if !layers.contains(layer) {
            return Err(format!(
                "{field}.{at}.layer: {}, of which gaps holds none",
                quoted(layer)
            ));
        }
    }
    let pairs = members(
        &format!("{field}.pairs"),
        message.pairs.iter().enumerate().map(|(i, p)| {
            let vias = members(
                &format!("{field}.pairs[{i}].vias"),
                p.vias.iter().cloned().map(Ok),
                |k| quoted(k),
            )?;
            Ok((
                p.layer.clone(),
                vias.into_iter().collect::<BTreeSet<String>>(),
            ))
        }),
        |(layer, vias)| {
            let vias: Vec<String> = vias.iter().cloned().collect();
            format!("({}, {})", quoted(layer), list(&vias))
        },
    )?;
    let gaps = unique(
        &format!("{field}.gaps"),
        message
            .gaps
            .iter()
            .map(|g| Ok((g.layer.clone(), (g.space, i128::from(g.past))))),
        |k| quoted(k),
    )?;
    let tight = members(
        &format!("{field}.tight"),
        message
            .tight
            .iter()
            .map(|t| Ok((t.via.clone(), t.layer.clone()))),
        |(via, layer)| format!("({}, {})", quoted(via), quoted(layer)),
    )?;
    let before = unique(
        &format!("{field}.before"),
        message.before.iter().enumerate().map(|(i, b)| {
            let holders = members(
                &format!("{field}.before[{i}].holders"),
                b.holders.iter().cloned().map(Ok),
                |k| quoted(k),
            )?;
            Ok((
                (b.via.clone(), b.layer.clone()),
                Before {
                    holders: holders.into_iter().collect(),
                    crowded: b.crowded,
                },
            ))
        }),
        |(via, layer)| format!("({}, {})", quoted(via), quoted(layer)),
    )?;
    Ok(Clusters {
        pairs: pairs.into_iter().collect(),
        gaps,
        tight: tight.into_iter().collect(),
        before,
    })
}

fn crossing_of(message: &lowering::Crossing, field: &str) -> Result<Crossing, String> {
    let band = required(message.band.as_option(), "band", field)?;
    Ok(Crossing {
        owner: message.owner.clone(),
        layer: message.layer.clone(),
        band: Band {
            statement: band.statement.clone(),
            row: band.row.clone(),
            y0: band.y0.into(),
            y1: band.y1.into(),
            frame: band.frame.clone(),
        },
    })
}

fn discovery_of(message: &lowering::Discovery, field: &str) -> Result<Discovery, String> {
    Ok(Discovery {
        groups: message.groups.iter().map(|g| g.vias.clone()).collect(),
        passes: message
            .passes
            .iter()
            .enumerate()
            .map(|(i, f)| found_of(f, &format!("{field}.passes[{i}]")))
            .collect::<Result<Vec<Found>, String>>()?,
    })
}

fn found_of(message: &lowering::Found, field: &str) -> Result<Found, String> {
    let clusters = match message.clusters.as_option() {
        Some(clusters) => Some(clusters_of(clusters, &format!("{field}.clusters"))?),
        None => None,
    };
    let candidates: Option<Candidates> = match message.candidates.as_option() {
        Some(given) => Some(Candidates {
            forced: orders_of(&given.forced, &format!("{field}.candidates.forced"))?,
            pairs: given
                .pairs
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    orders_of(
                        &p.relations,
                        &format!("{field}.candidates.pairs[{i}].relations"),
                    )
                })
                .collect::<Result<Vec<Vec<SpatialOrder>>, String>>()?,
            ruled_out: given
                .ruled_out
                .iter()
                .enumerate()
                .map(|(i, r)| ruled_out_pair_of(r, &format!("{field}.candidates.ruled_out[{i}]")))
                .collect::<Result<Vec<RuledOutPair>, String>>()?,
        }),
        None => None,
    };
    Ok(Found {
        clusters,
        candidates,
        pass: pass_of(&message.r#pass, &format!("{field}.pass"))?,
    })
}

/// A pair whose every relation the differences ruled out, as the
/// candidates report it (`_ruled_out_pair_of`): refused where a relation's
/// order's decoding refuses it (`check_order`).
fn ruled_out_pair_of(
    message: &lowering::RuledOutPair,
    field: &str,
) -> Result<RuledOutPair, String> {
    Ok(RuledOutPair {
        items: message.items.clone(),
        relations: orders_of(&message.relations, &format!("{field}.relations"))?,
    })
}

/// A pair whose every relation the differences ruled out, with the rows
/// that rule out each, as an Unproven carries it (`_ruled_out_of`):
/// refused where a relation's order or its conflict is unset, or where the
/// order's or the conflict's own decoding refuses it (`check_order`,
/// `conflict_of`), or its conflict's text, which the error says, can't be
/// written (`check_text`).
fn ruled_out_of(message: &lowering::RuledOut, field: &str) -> Result<RuledOut, String> {
    let mut relations = Vec::new();
    for (i, r) in message.relations.iter().enumerate() {
        let at = format!("{field}.relations[{i}]");
        let order = required(r.order.as_option(), "order", &at)?;
        graph_messages::check_order(order, &format!("{at}.order"))?;
        let conflict = required(r.conflict.as_option(), "conflict", &at)?;
        let conflict = conflict_of(conflict, &format!("{at}.conflict"))?;
        check_text(&conflict, &format!("{at}.conflict"))?;
        relations.push(Ruled {
            order: order.clone(),
            conflict,
        });
    }
    Ok(RuledOut {
        items: message.items.clone(),
        relations,
    })
}

/// Orders (`_orders_of`): each refused where graph_messages.py's
/// `order_of_message` refuses it.
fn orders_of(orders: &[SpatialOrder], field: &str) -> Result<Vec<SpatialOrder>, String> {
    for (i, o) in orders.iter().enumerate() {
        graph_messages::check_order(o, &format!("{field}[{i}]"))?;
    }
    Ok(orders.to_vec())
}

fn room_request_of(message: &lowering::RoomRequest, field: &str) -> Result<RoomRequest, String> {
    let request = required(message.request.as_option(), "request", field)?;
    let conflict = required(message.conflict.as_option(), "conflict", field)?;
    Ok(RoomRequest {
        request: request_of(request, &format!("{field}.request"))?,
        conflict: conflict_of(conflict, &format!("{field}.conflict"))?,
        orders: orders_of(&message.orders, &format!("{field}.orders"))?,
        crossings: crossings_of(&message.crossings, &format!("{field}.crossings"))?,
    })
}

/// A conflict (`_conflict_of`): refused where a row is, or where its factors
/// are set but aren't one for each row, or a factor isn't an integer in
/// decimal.
fn conflict_of(message: &lowering::Conflict, field: &str) -> Result<Conflict, String> {
    let rows = message
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| row_of(r, &format!("{field}.rows[{i}]")))
        .collect::<Result<Vec<Row>, String>>()?;
    let factors = match message.factors.as_option() {
        None => None,
        Some(given) => {
            let factors = given
                .factors
                .iter()
                .enumerate()
                .map(|(i, f)| integer(f, &format!("{field}.factors.factors[{i}]")))
                .collect::<Result<Vec<BigInt>, String>>()?;
            if factors.len() != rows.len() {
                return Err(format!(
                    "{field}.factors: {} for {} rows, one each",
                    factors.len(),
                    rows.len()
                ));
            }
            Some(factors)
        }
    };
    Ok(Conflict {
        rows,
        grid: message.grid,
        factors,
        of: message.of,
        stopped: message.stopped.clone(),
        off_grid: message.off_grid,
        chooses: message.chooses,
        parts: message
            .parts
            .iter()
            .map(|kept| KeptParts {
                kept: kept.kept.clone(),
                needed: kept.needed,
            })
            .collect(),
        sites: match message.sites.as_option() {
            Some(sites) => Some(Box::new(site_conflict_of(
                sites,
                &format!("{field}.sites"),
            )?)),
            None => None,
        },
    })
}

/// The sites that a conflict implicates (`_site_conflict_of`): refused
/// where an alternative is neither ruled out nor of a conflict, or is both,
/// or its conflict is.
fn site_conflict_of(message: &lowering::SiteConflict, field: &str) -> Result<SiteConflict, String> {
    let alternatives = message
        .alternatives
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let at = format!("{field}.alternatives[{i}]");
            let conflict = a
                .conflict
                .as_option()
                .map(|c| conflict_of(c, &format!("{at}.conflict")))
                .transpose()?;
            if a.excluded.is_empty() == conflict.is_none() {
                return Err(format!(
                    "{at}: {}, either ruled out with why or of a conflict, one of the two",
                    quoted(&a.alternative)
                ));
            }
            Ok(AlternativeConflict {
                alternative: a.alternative.clone(),
                excluded: a.excluded.clone(),
                conflict,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(SiteConflict {
        site: message.site.clone(),
        sites: message.sites.clone(),
        alternatives,
    })
}

/// The integer that `text` writes in decimal, as Python's `str` writes it,
/// a sign only before a nonzero number and no leading zero (`_integer`):
/// refused where it writes none, or another way, or more digits than
/// `DIGITS` (`conflicts::DIGITS`).
fn integer(text: &str, field: &str) -> Result<BigInt, String> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let decimal = text == "0"
        || (digits.starts_with(|c: char| ('1'..='9').contains(&c))
            && digits.chars().all(|c| c.is_ascii_digit()));
    if !decimal {
        return Err(format!(
            "{field}: {}, not an integer in decimal",
            quoted(text)
        ));
    }
    if digits.len() > DIGITS {
        return Err(format!(
            "{field}: an integer of {} digits, past the {DIGITS} that a factor may have",
            digits.len()
        ));
    }
    Ok(text.parse::<BigInt>().expect("decimal digits"))
}

/// A conflict's row (`_row_of`): refused where an axis or an edge is
/// UNSPECIFIED or unknown, or they aren't what its terms give
/// (`Row::axes`, `Row::edges`), which the message holds for its readers.
fn row_of(message: &lowering::ConflictRow, field: &str) -> Result<Row, String> {
    use lowering::conflict_row::{Axis as A, Edge as E};
    let row = Row {
        terms: message
            .terms
            .iter()
            .map(|t| (t.variable.clone(), t.coefficient))
            .collect(),
        lower: message.lower,
        upper: message.upper,
        reason: message.reason.clone(),
        names: message.names.clone(),
        unit: message.unit.clone(),
        source: message.source.clone(),
        // A conflict's row as lowering.proto gives it holds no enforcement
        // literal.
        enforcement: None,
    };
    let axes = message
        .axes
        .iter()
        .enumerate()
        .map(|(i, a)| {
            Ok(match word(a, &format!("{field}.axes[{i}]"))? {
                A::X => "x",
                A::Y => "y",
                _ => "",
            })
        })
        .collect::<Result<Vec<&str>, String>>()?;
    let edges = message
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            Ok(match word(e, &format!("{field}.edges[{i}]"))? {
                E::TOP => "top",
                E::BOTTOM => "bottom",
                E::LEFT => "left",
                E::RIGHT => "right",
                _ => "",
            })
        })
        .collect::<Result<Vec<&str>, String>>()?;
    let strs = |items: &[&str]| -> String {
        let reprs: Vec<String> = items.iter().map(|s| quoted(s)).collect();
        format!("[{}]", reprs.join(", "))
    };
    if axes != row.axes() {
        return Err(format!(
            "{field}.axes: {}, but its terms give {}",
            strs(&axes),
            strs(&row.axes())
        ));
    }
    if edges != row.edges() {
        return Err(format!(
            "{field}.edges: {}, but its terms give {}",
            strs(&edges),
            strs(&row.edges())
        ));
    }
    Ok(row)
}

/// A room (`_room_of`): refused where its conflict is.
fn room_of(message: &lowering::Room, field: &str) -> Result<Room, String> {
    let gaps = message.gaps.as_option().map(|g| {
        g.gaps
            .iter()
            .map(|g| RowGap {
                upper: g.upper.clone(),
                lower: g.lower.clone(),
                placed: g.placed,
                least: g.least,
                free: g.free,
                frame: g.frame.clone(),
            })
            .collect()
    });
    let undetermined = message.undetermined.as_option().map(|u| Undetermined {
        names: u.unanchored.as_option().map(|n| n.names.clone()),
    });
    let conflict = match message.conflict.as_option() {
        Some(conflict) => Some(conflict_of(conflict, &format!("{field}.conflict"))?),
        None => None,
    };
    let room = Room {
        gaps,
        of: message.of.clone(),
        conflict,
        frames: message
            .frames
            .iter()
            .map(|g| FrameGap {
                left: g.left.clone(),
                right: g.right.clone(),
                placed: g.placed,
                least: g.least,
                free: g.free,
            })
            .collect(),
        framed: message.framed,
        undetermined,
    };
    if let Some(conflict) = &room.conflict
        && described(&room)
    {
        check_text(conflict, &format!("{field}.conflict"))?;
    }
    Ok(room)
}

/// The Python class of a statement, which a refusal names
/// (`type(s).__name__`).
fn class_of(s: &Stated) -> &'static str {
    use statements::Relaxed;
    match s {
        Stated::Shielded(_) => "Shielded",
        Stated::Cleared(_) => "Cleared",
        Stated::Alike(_) => "Alike",
        Stated::Spaced(_) => "Spaced",
        Stated::Widened(_) => "Widened",
        Stated::SameMetal(_) => "SameMetal",
        Stated::SingleCuts(_) => "SingleCuts",
        Stated::Relaxation(r) => match r.kind {
            Relaxed::NoWidening => "NoWidening",
            Relaxed::NoEndPads => "NoEndPads",
            Relaxed::NoNotchFill => "NoNotchFill",
            Relaxed::LeastEndCaps => "LeastEndCaps",
            Relaxed::LeastEnclosures => "LeastEnclosures",
            Relaxed::AllowMinSpace => "AllowMinSpace",
        },
        Stated::NoMatchedEnclosures(_) => "NoMatchedEnclosures",
        Stated::AllowUnrelatedConductors(_) => "AllowUnrelatedConductors",
        Stated::Ordered(_) => "Ordered",
        Stated::TwoCuts(_) => "TwoCuts",
        Stated::Sided(_) => "Sided",
    }
}

/// What a drawing drew (`_drawn_of`): refused where its discovery is unset,
/// a statement or an access's bound is refused after the field that holds
/// it, a kept statement is no spacing, width or statement of the same
/// metal, an order found is no order, a shape is unset or refused, or a
/// side or a way is UNSPECIFIED or unknown; in the order in which it reads
/// them, the kept statements first.
fn drawn_of(message: &lowering::Drawn, field: &str) -> Result<Drawn, String> {
    let discovery = required(message.discovery.as_option(), "discovery", field)?;
    let objective = required(message.objective.as_option(), "objective", field)?;
    let work = required(message.work.as_option(), "work", field)?;
    let choices = required(message.choices.as_option(), "choices", field)?;
    let statements = |name: &str, given: &[statements_rust_proto::ledare::Statement]| {
        given
            .iter()
            .enumerate()
            .map(|(i, s)| {
                statements::from_message(s).map_err(|e| format!("{field}.{name}[{i}]: {e}"))
            })
            .collect::<Result<Vec<Stated>, String>>()
    };
    let ordered = |name: &str, given| -> Result<Vec<statements::Ordered>, String> {
        statements(name, given)?
            .into_iter()
            .enumerate()
            .map(|(i, s)| match s {
                Stated::Ordered(o) => Ok(o),
                other => Err(format!(
                    "{field}.{name}[{i}]: {}, not an order",
                    class_of(&other)
                )),
            })
            .collect()
    };
    let kept = statements("kept", &message.kept)?
        .into_iter()
        .enumerate()
        .map(|(i, s)| match s {
            Stated::Spaced(s) => Ok(Kept::Spaced(s)),
            Stated::Widened(w) => Ok(Kept::Widened(w)),
            Stated::SameMetal(m) => Ok(Kept::SameMetal(m)),
            other => Err(format!(
                "{field}.kept[{i}]: {}, not a spacing, a width or a statement of the same metal",
                class_of(&other)
            )),
        })
        .collect::<Result<Vec<Kept>, String>>()?;
    let held = |shape: Option<&ShapeMessage>, at: &str| -> Result<Shape, String> {
        shape_of(required(shape, "shape", at)?, &format!("{at}.shape"))
    };
    let shapes = message
        .shapes
        .iter()
        .enumerate()
        .map(|(i, o)| {
            Ok((
                o.owner.clone(),
                held(o.shape.as_option(), &format!("{field}.shapes[{i}]"))?,
            ))
        })
        .collect::<Result<Vec<(String, Shape)>, String>>()?;
    let end_rooms = message
        .end_rooms
        .iter()
        .enumerate()
        .map(|(i, o)| {
            Ok((
                o.owner.clone(),
                held(o.shape.as_option(), &format!("{field}.end_rooms[{i}]"))?,
            ))
        })
        .collect::<Result<Vec<(String, Shape)>, String>>()?;
    let access_bounds = message
        .access_bounds
        .iter()
        .enumerate()
        .map(|(i, b)| {
            graph_messages::access_bound_of_message(b)
                .map_err(|e| format!("{field}.access_bounds[{i}]: {e}"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let orders = orders_of(&message.orders, &format!("{field}.orders"))?;
    let pins = message
        .pins
        .iter()
        .enumerate()
        .map(|(i, p)| {
            Ok((
                p.net.clone(),
                held(p.shape.as_option(), &format!("{field}.pins[{i}]"))?,
            ))
        })
        .collect::<Result<Vec<(String, Shape)>, String>>()?;
    let to_edges = message
        .to_edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let at = format!("{field}.to_edges[{i}]");
            let side = edge_of(&e.side, &format!("{at}.side"))?;
            Ok((e.segment.clone(), side, held(e.shape.as_option(), &at)?))
        })
        .collect::<Result<Vec<(String, Edge, Shape)>, String>>()?;
    let meeting = message
        .meeting
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let at = format!("{field}.meeting[{i}]");
            let side = edge_of(&m.side, &format!("{at}.side"))?;
            Ok((side, held(m.shape.as_option(), &at)?, !m.unexported))
        })
        .collect::<Result<Vec<(Edge, Shape, bool)>, String>>()?;
    let vias_found = members(
        &format!("{field}.vias_found"),
        message.vias_found.iter().cloned().map(Ok),
        |k| quoted(k),
    )?;
    let named = |name: &str, cuts: &[cell_rust_proto::ledare::NamedCut]| {
        cuts.iter()
            .enumerate()
            .map(|(i, c)| {
                let at = format!("{field}.{name}[{i}]");
                let cut = required(c.cut.as_option(), "cut", &at)?;
                Ok(NamedCut {
                    via: c.via.clone(),
                    cut: shape_of(cut, &format!("{at}.cut"))?,
                })
            })
            .collect::<Result<Vec<NamedCut>, String>>()
    };
    let named_cuts = named("named_cuts", &message.named_cuts)?;
    let single_vias = named("single_vias", &message.single_vias)?;
    let orders_found = ordered("orders_found", &message.orders_found)?;
    let discovery = discovery_of(discovery, &format!("{field}.discovery"))?;
    let work = work_of(work, &format!("{field}.work"))?;
    let choices = choices_of(choices, &format!("{field}.choices"))?;
    Ok(Drawn {
        points: message
            .points
            .iter()
            .map(|p| (p.name.clone(), p.x, p.y))
            .collect(),
        shapes,
        constraints: message.constraints,
        runs: message
            .runs
            .iter()
            .map(|r| (r.name.clone(), r.segments.clone()))
            .collect(),
        access_bounds,
        orders,
        pins,
        to_edges,
        meeting,
        kept,
        cuts_kept: message
            .cuts_kept
            .iter()
            .map(|c| (c.choice.clone(), c.why.clone()))
            .collect(),
        vias_found: vias_found.into_iter().collect(),
        named_cuts,
        single_vias,
        orders_found,
        end_rooms,
        discovery,
        objective: objective_of(objective),
        decided: message.decided.as_option().map(levels_of),
        decided_points: message
            .decided_points
            .iter()
            .map(|p| (p.name.clone(), p.x, p.y))
            .collect(),
        work,
        choices,
    })
}

/// A drawing's choices' values (`_choices_of`), each read in its fields'
/// order: a room refused where a via's cut comes twice, its way or its
/// mode is UNSPECIFIED or unknown, or its choice's name comes twice, after
/// the room is read, as it keys the rooms; an order refused where it is
/// unset, and as its statement's decoding refuses it; a side refused where
/// its relation is UNSPECIFIED or unknown, or its via, layer, item and
/// shape come twice, after the side is read, as they key the sides; and a gap, between
/// rows or frames, refused where its statement is unset, or as the rows'
/// decoding refuses a gap (`rows_messages::gap_of`). A gap's names aren't
/// held apart, as a room's gaps' aren't, nor an order's.
fn choices_of(message: &lowering::Choices, field: &str) -> Result<Choices, String> {
    use lowering::room_taken::Mode as M;
    let rooms = unique(
        &format!("{field}.rooms"),
        message.rooms.iter().enumerate().map(|(i, r)| {
            let at = format!("{field}.rooms[{i}]");
            let vias = r
                .vias
                .iter()
                .enumerate()
                .map(|(j, v)| {
                    let cuts = members(
                        &format!("{at}.vias[{j}].cuts"),
                        v.cuts.iter().cloned().map(Ok),
                        |k| quoted(k),
                    )?;
                    Ok(RoomVia {
                        via: v.via.clone(),
                        net: v.net.clone(),
                        cuts: cuts.into_iter().collect(),
                    })
                })
                .collect::<Result<Vec<RoomVia>, String>>()?;
            let way = way_of(&r.way, &format!("{at}.way"))?;
            let mode = match word(&r.mode, &format!("{at}.mode"))? {
                M::AUTO => RoomMode::Auto,
                _ => RoomMode::Stated,
            };
            Ok((
                r.choice.clone(),
                RoomTaken {
                    choice: r.choice.clone(),
                    vias,
                    way,
                    mode,
                    free: r.free.clone(),
                    stated: r.stated,
                },
            ))
        }),
        |k| quoted(k),
    )?;
    let orders = message
        .orders
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let at = format!("{field}.orders[{i}]");
            let order = required(o.order.as_option(), "order", &at)?;
            let statement = statements_rust_proto::ledare::Statement {
                kind: Some(
                    statements_rust_proto::ledare::__buffa::oneof::statement::Kind::Ordered(
                        Box::new(order.clone()),
                    ),
                ),
                ..Default::default()
            };
            let Stated::Ordered(order) =
                statements::from_message(&statement).map_err(|e| format!("{at}.order: {e}"))?
            else {
                unreachable!("an order's statement decodes to an order");
            };
            Ok(OrderTaken {
                order,
                open: o.open,
                stated: o.stated,
            })
        })
        .collect::<Result<Vec<OrderTaken>, String>>()?;
    let sides = unique(
        &format!("{field}.sides"),
        message
            .sides
            .iter()
            .enumerate()
            .map(|(i, s)| side_taken_of(s, &format!("{field}.sides[{i}]"))),
        side_key_repr,
    )?;
    let stated = |gap: Option<&view::Gap>, at: &str| -> Result<placed::Gap, String> {
        let gap = required(gap, "stated", at)?;
        rows_messages::gap_of(gap).map_err(|e| format!("{at}.stated: {e}"))
    };
    let gaps = message
        .gaps
        .iter()
        .enumerate()
        .map(|(i, g)| {
            Ok(GapTaken {
                upper: g.upper.clone(),
                lower: g.lower.clone(),
                frame: g.frame.clone(),
                nm: g.nm,
                stated: stated(g.stated.as_option(), &format!("{field}.gaps[{i}]"))?,
            })
        })
        .collect::<Result<Vec<GapTaken>, String>>()?;
    let frame_gaps = message
        .frame_gaps
        .iter()
        .enumerate()
        .map(|(i, g)| {
            Ok(FrameGapTaken {
                left: g.left.clone(),
                right: g.right.clone(),
                nm: g.nm,
                stated: stated(g.stated.as_option(), &format!("{field}.frame_gaps[{i}]"))?,
            })
        })
        .collect::<Result<Vec<FrameGapTaken>, String>>()?;
    let sites = site_choices_of(&message.sites, &format!("{field}.sites"))?;
    Ok(Choices {
        rooms: rooms.iter().map(|(_, r)| r.clone()).collect(),
        orders,
        sides: sides.iter().map(|(_, s)| s.clone()).collect(),
        gaps,
        frame_gaps,
        sites: sites.iter().map(|(s, a)| (s.clone(), a.clone())).collect(),
    })
}

/// A failure (`_error_of`): refused where its kind is unset, and as each
/// kind's decoding refuses it.
fn error_of(message: &lowering::Failure, field: &str) -> Result<Failure, String> {
    use lowering::__buffa::oneof::failure::Failure as F;
    use lowering::{invalid, refused};
    match &message.failure {
        Some(F::Conflict(c)) => Ok(Failure::Constraint(constraint_of(
            c,
            &format!("{field}.conflict"),
        )?)),
        Some(F::Unanchored(u)) => unanchored_of(u, &format!("{field}.unanchored")),
        Some(F::BoxDependent(names)) => Ok(Failure::BoxDependent(names.names.clone())),
        Some(F::Unproven(u)) => Ok(Failure::Unproven(unproven_of(
            u,
            &format!("{field}.unproven"),
        )?)),
        Some(F::WorkLimit(limit)) => work_limit_of(limit, &format!("{field}.work_limit")),
        Some(F::Refused(r)) => Ok(Failure::Refused {
            kind: match word(&r.kind, &format!("{field}.refused.kind"))? {
                refused::Kind::REQUEST => RefusedKind::Request,
                refused::Kind::GEOMETRY => RefusedKind::Geometry,
                _ => RefusedKind::Fault,
            },
            text: r.text.clone(),
        }),
        Some(F::Invalid(i)) => Ok(Failure::Invalid {
            kind: match word(&i.kind, &format!("{field}.invalid.kind"))? {
                invalid::Kind::CELL_ERROR => InvalidKind::CellError,
                _ => InvalidKind::TechError,
            },
            text: i.text.clone(),
        }),
        None => Err(format!("{field}: its failure is unset")),
    }
}

/// A work limit (`_work_limit_of`), read in the order limit, out of budget,
/// pass, spent, open: refused where its limit is unset, where
/// `out_of_budget` gainsays the limit, where its pass or a call's kind is
/// UNSPECIFIED or unknown, where a kind of call comes twice, and as its
/// open choices are (`open_choices_of`).
fn work_limit_of(message: &lowering::WorkLimit, field: &str) -> Result<Failure, String> {
    use lowering::__buffa::oneof::work_limit::Limit as L;
    let limit = match &message.limit {
        Some(L::Work(units)) => Limit::Work(*units),
        Some(L::Conflicts(conflicts)) => Limit::Conflicts(*conflicts),
        Some(L::Budget(units)) => Limit::Budget(*units),
        None => return Err(format!("{field}: its limit is unset")),
    };
    let gainsaid = match (message.out_of_budget, limit) {
        (true, Limit::Work(_)) => Some("true, but its limit is a solve's work limit"),
        (true, Limit::Conflicts(_)) => Some("true, but its limit is a solve's conflict limit"),
        (false, Limit::Budget(_)) => Some("false, but its limit is the budget"),
        _ => None,
    };
    if let Some(gainsaid) = gainsaid {
        return Err(format!("{field}.out_of_budget: {gainsaid}"));
    }
    let pass = pass_of(&message.r#pass, &format!("{field}.pass"))?;
    let spent = spent_of(&message.spent, &format!("{field}.spent"))?;
    let open = message
        .open
        .as_option()
        .map(|o| open_choices_of(o, &format!("{field}.open")))
        .transpose()?;
    Ok(Failure::WorkLimit {
        pass,
        limited: Limited {
            what: message.what.clone(),
            limit,
            spent,
        },
        open,
    })
}

/// What a pass left open (`_open_choices_of`), each field as the message
/// holds it, its groups' kinds by their words: refused where a word names
/// no kind of item, first then second, group by group, and where a group
/// of two kinds comes twice, either way round, as a group is of its two
/// kinds unordered, which the refusal names in their order.
fn open_choices_of(message: &lowering::OpenChoices, field: &str) -> Result<OpenChoices, String> {
    let kind = |word: &str, field: String| {
        ItemKind::named(word)
            .ok_or_else(|| format!("{field}: {} names no kind of item", quoted(word)))
    };
    let groups = unique(
        &format!("{field}.order_kinds"),
        message.order_kinds.iter().enumerate().map(|(i, g)| {
            let at = format!("{field}.order_kinds[{i}]");
            let first = kind(&g.first, format!("{at}.first"))?;
            let second = kind(&g.second, format!("{at}.second"))?;
            Ok((
                (first.min(second), first.max(second)),
                OrderKinds {
                    first,
                    second,
                    pairs: g.pairs,
                    relations: g.relations,
                },
            ))
        }),
        |(first, second)| format!("({}, {})", quoted(first.name()), quoted(second.name())),
    )?;
    Ok(OpenChoices {
        rooms: message.rooms.clone(),
        order_kinds: groups.iter().map(|(_, g)| g.clone()).collect(),
        pairs: message
            .pairs
            .iter()
            .map(|p| OpenPair {
                items: p.items.clone(),
                relations: p.relations,
            })
            .collect(),
        row_gaps: message.row_gaps,
        frame_gaps: message.frame_gaps,
        pad_sides: message.pad_sides,
        frame_sides: message.frame_sides,
        same_metal: message.same_metal,
        latch_up_steps: message.latch_up_steps,
        site_rects: message.site_rects,
    })
}

/// A ConstraintError (`_constraint_error_of`): refused where its kind or its
/// lead is UNSPECIFIED or unknown, its conflict is refused, neither is set,
/// or, where its text is its conflict's, a choice's binary that the text
/// numbers ends with no number (`check_text`).
fn constraint_of(
    message: &lowering::ConstraintFailure,
    field: &str,
) -> Result<ConstraintFailure, String> {
    use lowering::constraint_failure::{Held as H, Lead as L};
    let held = match &message.held {
        Some(value) => Some(match word(value, &format!("{field}.held"))? {
            H::UNHELD => Held::Unheld,
            H::REFLECTION_GRID => Held::ReflectionGrid,
            H::OWN_IMAGE => Held::OwnImage,
            H::OFF_GRID => Held::OffGrid,
            H::NOT_WHERE => Held::NotWhere,
            _ => Held::RunCycle,
        }),
        None => None,
    };
    let conflict = match message.conflict.as_option() {
        Some(c) => Some(conflict_of(c, &format!("{field}.conflict"))?),
        None => None,
    };
    if held.is_none() && conflict.is_none() {
        return Err(format!("{field}: neither held nor conflict is set"));
    }
    let lead = match word(&message.lead, &format!("{field}.lead"))? {
        L::CONFLICT => Lead::Conflict,
        L::ROWS => Lead::Rows,
        _ => Lead::Frames,
    };
    if let (None, Some(c)) = (held, &conflict) {
        check_text(c, &format!("{field}.conflict"))?;
    }
    let orders = orders_of(&message.orders, &format!("{field}.orders"))?;
    let crossings = match message.crossings.as_option() {
        Some(c) => Some(crossings_of(
            &c.crossings,
            &format!("{field}.crossings.crossings"),
        )?),
        None => None,
    };
    Ok(ConstraintFailure {
        held,
        conflict,
        reason: message.reason.clone(),
        lead,
        notes: message.notes.clone(),
        orders,
        crossings,
    })
}

/// Refuse `conflict` where the text that describes it can't be written
/// (`_check_text`), in the order that the text reads it: where the excess
/// that its factors add up to, which its head says, is past a float's range
/// in um; then where, of each row that the text shows, a choice's binary
/// whose option the text numbers ends with no number: of a row of a choice's
/// binaries alone, its first and its last; of a row of an option, the one.
fn check_text(conflict: &Conflict, field: &str) -> Result<(), String> {
    check_own_text(conflict, field)?;
    if let Some(sites) = &conflict.sites {
        for (i, a) in sites.alternatives.iter().enumerate() {
            if let Some(c) = &a.conflict {
                check_text(c, &format!("{field}.sites.alternatives[{i}].conflict"))?;
            }
        }
    }
    Ok(())
}

/// `check_text` of `conflict`'s own rows and factors.
fn check_own_text(conflict: &Conflict, field: &str) -> Result<(), String> {
    let says_excess = conflict.factors.is_some()
        && conflict.stopped.is_empty()
        && !conflict.chooses
        && !conflict.off_grid;
    if says_excess {
        let length = conflict.excess() * BigInt::from(conflict.grid);
        if length.magnitude() >= past_float().magnitude() {
            return Err(format!(
                "{field}.factors: they add up to an excess past a float's range in um, \
                 in which the error's text says it"
            ));
        }
    }
    if let Some((i, j)) = conflict.unnumbered() {
        return Err(format!(
            "{field}.rows[{i}].terms[{j}].variable: {}, a choice's binary without its \
             option's number, which the error's text reads",
            quoted(&conflict.rows[i].terms[j].0)
        ));
    }
    Ok(())
}

/// Whether a text describes `room`'s conflict (`_described`): an error led
/// by it, where the room has no gaps, or the room's own, where it is
/// determined and no gap widens, of the frames too where they stand side by
/// side.
fn described(room: &Room) -> bool {
    room.gaps.is_none()
}

/// An Unanchored (`_unanchored_of`): refused where a point's axis is
/// UNSPECIFIED or unknown, or the points aren't what the names give
/// (`point_of`); its names sorted, as metric.py's `Unanchored` holds them.
fn unanchored_of(message: &lowering::Unanchored, field: &str) -> Result<Failure, String> {
    use lowering::conflict_row::Axis as A;
    let points = message
        .points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let axis = match word(&p.axis, &format!("{field}.points[{i}].axis"))? {
                A::X => "x",
                A::Y => "y",
                _ => "",
            };
            Ok((p.point.clone(), axis))
        })
        .collect::<Result<Vec<(String, &str)>, String>>()?;
    let given: Vec<(String, &str)> = message
        .names
        .iter()
        .map(|n| {
            let (point, axis) = conflicts::point_of(n);
            (point.to_string(), axis)
        })
        .collect();
    if points != given {
        let pairs = |items: &[(String, &str)]| -> String {
            let shown: Vec<String> = items
                .iter()
                .map(|(p, a)| format!("({}, {})", quoted(p), quoted(a)))
                .collect();
            format!("[{}]", shown.join(", "))
        };
        return Err(format!(
            "{field}.points: {}, but its names give {}",
            pairs(&points),
            pairs(&given)
        ));
    }
    let mut names = message.names.clone();
    names.sort();
    Ok(Failure::Unanchored(names))
}

/// An Unproven (`_unproven_of`): refused where its lacking is unset, or a
/// corner's kind or an unseparated pair's `by` is UNSPECIFIED or unknown,
/// or where its pair ruled out is refused (`ruled_out_of`), whose
/// conflicts its text says.
fn unproven_of(message: &lowering::Unproven, field: &str) -> Result<Unproven, String> {
    use lowering::__buffa::oneof::unproven::Lacking as K;
    use lowering::{corner, unseparated};
    let lacking = match &message.lacking {
        Some(K::Corner(c)) => Lacking::Corner(Corner {
            first: c.first.clone(),
            second: c.second.clone(),
            layer: c.layer.clone(),
            net: c.net.clone(),
            distance: c.distance,
            kind: match word(&c.kind, &format!("{field}.corner.kind"))? {
                corner::Kind::WIDTH => CornerKind::Width,
                _ => CornerKind::Space,
            },
            figure: c.figure,
        }),
        Some(K::Unfilled(u)) => Lacking::Unfilled(Unfilled {
            first: u.first.clone(),
            first_net: u.first_net.clone(),
            second: u.second.clone(),
            second_net: u.second_net.clone(),
            layer: u.layer.clone(),
            gap: u.gap,
            space: u.space,
            fill: u.fill,
            across: u.across,
            least: u.least,
        }),
        Some(K::Unseparated(x)) => Lacking::Unseparated(Unseparated {
            first: x.first.clone(),
            first_layer: x.first_layer.clone(),
            first_net: x.first_net.clone(),
            second: x.second.clone(),
            second_layer: x.second_layer.clone(),
            second_net: x.second_net.clone(),
            by: match word(&x.by, &format!("{field}.unseparated.by"))? {
                unseparated::By::BY_NONE => By::None,
                unseparated::By::TOP_PLATE => By::TopPlate,
                unseparated::By::BOTTOM_PLATE => By::BottomPlate,
                unseparated::By::SPACING => By::Spacing,
                _ => By::Array,
            },
            gap: x.gap,
            statement: x.statement.clone(),
            one_net: x.one_net,
        }),
        None => {
            return Err(format!(
                "{field}: its lacking (corner, unfilled or unseparated) is unset"
            ));
        }
    };
    let lacks = message
        .lacks
        .iter()
        .map(|k| Lack {
            first: k.first.clone(),
            first_layer: k.first_layer.clone(),
            second: k.second.clone(),
            second_layer: k.second_layer.clone(),
            first_fill: k.first_fill.clone(),
            second_fill: k.second_fill.clone(),
            ruled_out: k.ruled_out,
            unseparated: k.unseparated,
        })
        .collect();
    let ruled_out = match message.ruled_out.as_option() {
        Some(r) => Some(ruled_out_of(r, &format!("{field}.ruled_out"))?),
        None => None,
    };
    Ok(Unproven {
        lacking,
        lacks,
        others: message.others,
        ruled_out,
    })
}

/// Crossings (`_crossings_of`): each refused where its band is unset, and
/// refused where one comes twice.
fn crossings_of(given: &[lowering::Crossing], field: &str) -> Result<BTreeSet<Crossing>, String> {
    let crossings = members(
        field,
        given
            .iter()
            .enumerate()
            .map(|(i, c)| crossing_of(c, &format!("{field}[{i}]"))),
        crossing_repr,
    )?;
    Ok(crossings.into_iter().collect())
}

/// An object of the request's own (`_object_of`): refused where its
/// rectangle is unset or empty, and after `field` where rows_messages.py
/// refuses it.
fn object_of(message: &view::Object, field: &str) -> Result<Object, String> {
    let rect = required(message.rect.as_option(), "rect", field)?;
    rect_of(rect, &format!("{field}.rect"))?;
    rows_messages::object_of_message(message, "object").map_err(|e| format!("{field}: {e}"))
}

/// The native rows that `message` holds (`_rows_of`), refused as
/// rows_messages.py refuses them, after `field`, and where the lowering
/// would read them wrongly or fail on them, each check no stricter than the
/// read that messages.py's comment names: a row's frame, a frame's first and
/// last rows, an anchor's, an owner's, a reach's, a step's and, where frames
/// stand, the alignment's rows, each naming none; and `least`, `stated`
/// unless empty, and, where frames stand, `frame_gaps`, each of another
/// length than the gaps that it lists.
fn rows_of(message: &view::Rows, field: &str) -> Result<Rows, String> {
    let rows = rows_messages::rows_of_message(message).map_err(|e| format!("{field}: {e}"))?;
    let names: HashSet<&str> = rows.rows.iter().map(|r| r.name.as_str()).collect();
    let frames: HashSet<&str> = rows.frames.iter().map(|f| f.name.as_str()).collect();
    for (i, r) in rows.rows.iter().enumerate() {
        if !frames.is_empty() && !frames.contains(r.frame.as_str()) {
            return Err(format!(
                "{field}.rows[{i}].frame: {} names no frame",
                quoted(&r.frame)
            ));
        }
    }
    let mut named: Vec<(String, &str)> = Vec::new();
    for (i, f) in message.frames.iter().enumerate() {
        if let (Some(first), Some(last)) = (f.rows.first(), f.rows.last()) {
            named.push((format!("frames[{i}].rows"), first));
            named.push((format!("frames[{i}].rows"), last));
        }
    }
    for (i, a) in message.anchors.iter().enumerate() {
        named.push((format!("anchors[{i}].row"), &a.row));
    }
    for (i, o) in message.owners.iter().enumerate() {
        named.push((format!("owners[{i}].row"), &o.row));
    }
    for (i, r) in message.reaches.iter().enumerate() {
        named.push((format!("reaches[{i}]"), &r.lower));
        named.push((format!("reaches[{i}]"), &r.upper));
    }
    for (i, s) in message.stepped.iter().enumerate() {
        for (j, step) in s.steps.iter().enumerate() {
            let at = format!("stepped[{i}].steps[{j}]");
            named.push((at.clone(), &step.reach.lower));
            named.push((at.clone(), &step.reach.upper));
            for a in &step.apart {
                named.push((at.clone(), &a.lower));
                named.push((at.clone(), &a.upper));
            }
        }
    }
    for (i, a) in message.beyond.iter().enumerate() {
        named.push((format!("beyond[{i}]"), &a.lower));
        named.push((format!("beyond[{i}]"), &a.upper));
    }
    for (i, a) in message.marker_bounds.iter().enumerate() {
        named.push((format!("marker_bounds[{i}]"), &a.lower));
        named.push((format!("marker_bounds[{i}]"), &a.upper));
    }
    if !frames.is_empty() {
        match &rows.align {
            Some(Align::Named(aligned)) => {
                for (k, n) in aligned.iter().take(rows.frames.len()).enumerate() {
                    named.push((format!("align.rows[{k}]"), n));
                }
            }
            Some(Align::Links(links)) => {
                for (k, link) in links.iter().enumerate() {
                    named.push((format!("align.links[{k}].row"), &link.row));
                    named.push((format!("align.links[{k}].ref_row"), &link.ref_row));
                }
            }
            _ => {}
        }
    }
    for (at, name) in named {
        if !names.contains(name) {
            return Err(format!("{field}.{at}: {} names no row", quoted(name)));
        }
    }
    let gaps = rows.adjacent().len();
    for (what, listed, gaps, read) in [
        ("least", rows.least.len(), gaps, true),
        ("stated", rows.stated.len(), gaps, !rows.stated.is_empty()),
        (
            "frame_gaps",
            rows.frame_gaps.len(),
            rows.frames.len().saturating_sub(1),
            !frames.is_empty(),
        ),
    ] {
        if read && listed != gaps {
            return Err(format!(
                "{field}.{what}: holds {listed}, where the rows have {gaps} gaps"
            ));
        }
    }
    Ok(rows)
}

/// A pin's shape (`_pin_shape`): refused where it is unset, and as
/// `shape_of` refuses it.
fn pin_shape(message: &view::Pin, field: &str) -> Result<Shape, String> {
    let shape = required(message.shape.as_option(), "shape", field)?;
    shape_of(shape, &format!("{field}.shape"))
}

/// The shape that `message`, `field`, holds (`shape_of`): refused where its
/// rectangle is unset or empty, or its source is a value that cell.proto
/// doesn't know.
fn shape_of(message: &ShapeMessage, field: &str) -> Result<Shape, String> {
    required(message.rect.as_option(), "rect", field)?;
    rows_messages::shape_of_message(message, field)
}

/// Each of `shapes` (`_shapes_of`), or the first refusal of them.
fn shapes_of(shapes: &[ShapeMessage], field: &str) -> Result<Vec<Shape>, String> {
    shapes
        .iter()
        .enumerate()
        .map(|(i, s)| shape_of(s, &format!("{field}[{i}]")))
        .collect()
}

/// An extent (`_extent_of`): None where it is unset, refused where empty.
fn extent_of(extent: Option<&RectMessage>, field: &str) -> Result<Option<Rect>, String> {
    extent
        .map(|e| rect_of(e, &format!("{field}.extent")))
        .transpose()
}

/// The rectangle that `message`, `field`, holds (`rect_of`): refused where
/// it is empty.
fn rect_of(message: &RectMessage, field: &str) -> Result<Rect, String> {
    rows_messages::rect_of(message, field)
}

/// An edge of a cell (`_EDGES`): refused where it is UNSPECIFIED or
/// unknown.
fn edge_of(value: &EnumValue<port::Edge>, field: &str) -> Result<Edge, String> {
    Ok(match word(value, field)? {
        port::Edge::TOP => Edge::Top,
        port::Edge::BOTTOM => Edge::Bottom,
        port::Edge::LEFT => Edge::Left,
        _ => Edge::Right,
    })
}

/// The value of an enum (`value_of`): refused where it is UNSPECIFIED (0)
/// or unknown. Every value that its file knows but 0 is a word, so that
/// the caller's match takes each of them.
fn word<E: Enumeration>(value: &EnumValue<E>, field: &str) -> Result<E, String> {
    match value {
        _ if value.to_i32() == 0 => Err(format!("{field}: unspecified")),
        EnumValue::Known(known) => Ok(*known),
        EnumValue::Unknown(number) => Err(format!("{field}: unknown value {number}")),
    }
}

/// `value`, a message's field of a message that a record requires
/// (`required`): refused, naming `field` and its `name`, where it is unset.
fn required<'a, T>(value: Option<&'a T>, name: &str, field: &str) -> Result<&'a T, String> {
    value.ok_or_else(|| format!("{field}.{name}: unset"))
}

/// `items` as a mapping, in their order, each item read before its key is
/// checked (`unique`): the first refusal of an item, or of a key that comes
/// twice, which `repr` writes as Python's repr does.
pub(crate) fn unique<K: Clone + Eq + Hash, V>(
    field: &str,
    items: impl Iterator<Item = Result<(K, V), String>>,
    repr: impl Fn(&K) -> String,
) -> Result<Ordered<K, V>, String> {
    let mut found = Ordered::new();
    for item in items {
        let (key, value) = item?;
        if found.get(&key).is_some() {
            return Err(format!("{field}: {} comes twice", repr(&key)));
        }
        found.insert(key, value);
    }
    Ok(found)
}

/// `items` as a set, each once, in their order, each item read before it
/// is checked (`members`): the first refusal of an item, or of one that
/// comes twice, which `repr` writes as Python's repr does.
fn members<T: Clone + Eq + Hash>(
    field: &str,
    items: impl Iterator<Item = Result<T, String>>,
    repr: impl Fn(&T) -> String,
) -> Result<Vec<T>, String> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let item = item?;
        if !seen.insert(item.clone()) {
            return Err(format!("{field}: {} comes twice", repr(&item)));
        }
        found.push(item);
    }
    Ok(found)
}

/// A list of strs as Python's repr writes it.
fn list(items: &[String]) -> String {
    let reprs: Vec<String> = items.iter().map(|s| quoted(s)).collect();
    format!("[{}]", reprs.join(", "))
}

/// A crossing as Python's repr writes results.py's `Crossing`.
pub(crate) fn crossing_repr(c: &Crossing) -> String {
    let b = &c.band;
    format!(
        "Crossing(owner={}, layer={}, band=Band(statement={}, row={}, y0={}, y1={}, frame={}))",
        quoted(&c.owner),
        quoted(&c.layer),
        quoted(&b.statement),
        quoted(&b.row),
        b.y0,
        b.y1,
        quoted(&b.frame)
    )
}

/// A shape as Python's repr writes cell.py's `Shape`, its source by its
/// number.
pub(crate) fn shape_repr(s: &Shape) -> String {
    let r = &s.rect;
    format!(
        "Shape(layer={}, rect=Rect(x0={}, y0={}, x1={}, y1={}), net={}, source={}, \
         relaxed_strip={})",
        quoted(&s.layer),
        r.x0,
        r.y0,
        r.x1,
        r.y1,
        quoted(&s.net),
        s.source,
        if s.relaxed_strip { "True" } else { "False" }
    )
}

#[cfg(test)]
#[path = "messages_tests.rs"]
mod tests;
