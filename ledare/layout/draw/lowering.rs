// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The routing lowering of the drawing program (proposals/done/layout_in_rust.md,
//! step 6c): what the Python drawing's `draw` did once the rows were placed, up to
//! applying what the lowering drew. The cell's edges that abut and its
//! pins' places are stated, as `Layout.abut` and `Layout.pins_at` state
//! them, those of the parameters first held to the expansion's; the
//! expansion's statements stated, as `Layout.state` states them; and the
//! expansion's graph lowered on a snapshot of the drawing, as routing/
//! lowered.py's `lower` lowers it: each request (`request`) handed to the
//! lowering's program as a process of its own, found in the program's
//! runfiles, its result read as `result_of` and `_lowered` read it; where
//! the first request's solve moves the rows, the rows placed again at its
//! decision, as `Snapshot.widened` places them, and the drawing request
//! drawn on them. A failure is said as the Python's step said it: a
//! refusal in its words, the lowering's own located in the diagram's names
//! (`failure_words`), and what the Python didn't catch as its traceback.
//!
//! A conflict between native rows says the room between them that its
//! constraints need, a request of its own (`RoomRequest`) of the first
//! request, as lowered.py's `_failed` and `room_of` ask for it (`failed`):
//! when its words are written, or, where the request lets gaps widen, at
//! once, its conflict then led by what can't hold whatever the gaps.
//! Statements that change the nets whose rows' heads keep single cuts,
//! once the rows are placed, place them again where they stand
//! (`Layout._replaced`), as `apply` places rows again
//! (`applied::placed_again`); the lowering is given the pins and objects of
//! the rows as first placed, as the Python drawing's `draw` gave them. So do
//! statements that name heads by their pins (`at`), which a diagram's
//! expansion states once its rows are placed (`head_cuts`); the lowering is
//! then given the pins as the rows stand, as its graph names pins alone, and
//! the statements' heads stay out of the lowering's `at` (`lowered_stated`).
//!
//! A refusal that is the lowering's own carries, besides its words, what
//! they were made from (`Refusal`, `LoweringRefusal`), which the program
//! writes into its failure's record for a caller in a tool's process
//! (draw_failure.proto): the lowering's failure, the limits that the request
//! was solved at, and the room that the words asked for. Each request is
//! run at the limits that the program's own flags give (draw_arguments.rs's
//! `LIMITS`), which a
//! tool or a test gives, a build's where they're left out, as no build
//! gives them (decisions/routing.md, "Budget the metric solve's work in
//! CP-SAT's deterministic time and its conflicts, ...").

#[path = "lowering_request.rs"]
pub mod request;

#[path = "applied.rs"]
pub mod applied;

#[path = "cell_cuts.rs"]
mod cell_cuts;

#[path = "strips.rs"]
pub mod strips;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use buffa::{Enumeration, Message, MessageField};
use cell_rust_proto::ledare::{Placement as PlacementMessage, Rect as RectMessage, Shape};
use circuit_rust_proto::ledare::{Module, port};
use draw_inputs::{Failure, Inputs, Raised, os_unread, raised};
use draw_rows::{Drawing, Object};
use draw_state::{Edge, Named, Record};
use expansion_rust_proto::ledare::stick::Expanded;
use failure_words::drawing_parts::DrawingParts;
use failure_words::{Asked, RoomFound};
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing::SpatialOrder;
use lowering_rust_proto::ledare::lowering::{
    Drawing as DrawingRequest, Failure as FailureMessage, Limits as LimitsMessage, LoweringRequest,
    Part as PartMessage, PartLevel, Parts as PartsMessage, Request as RequestMessage,
    Result as Outcome, Room as RoomMessage, RoomRequest as RoomRequestMessage, lowering_request,
    result,
};
use placed_rust_proto::ledare::rows::{Gap, contact as placed_contact, gap};
use placement_rust_proto::ledare::rows::{
    Again, At, Declarations, DeclaredFrame, DeclaredRow, FramesApart, Gaps, PlaceRequest, Placed,
    StatedGap, place_result, stated_gap,
};
use request::Snapshot;
use statements::Stated;
use statements::{Row as StateRow, RowKind};

/// The lowering's program, by its path in Ledare's repository.
const PROGRAM: &str = "ledare/layout/routing/lowering/program/lower";

/// What a malformed request's refusal starts with, the request read from
/// stdin (lower.rs).
const REFUSES: &str = "lower: - is malformed: ";

/// A failure of the lowering's step, as the Python's step said it
/// (`failure`); where it is the lowering's own refusal, what its words were
/// made from (`lowering`); and, of a refusal that the Python's step raised
/// as another class than LayoutError itself, that class (`class`, empty
/// otherwise): each of which the program's failure's record holds
/// (draw_failure.proto's `lowering` and `refusal_class`).
pub struct Refusal {
    pub failure: Failure,
    pub lowering: Option<Box<LoweringRefusal>>,
    pub class: &'static str,
}

impl Refusal {
    /// A refusal in `words` that the Python's step raised as `class`, which
    /// isn't LayoutError itself: a ValueError, or a subclass of LayoutError's
    /// or of ValueError's.
    pub fn raised_as(class: &'static str, words: String) -> Refusal {
        Refusal {
            failure: Failure::Refused(words),
            lowering: None,
            class,
        }
    }
}

impl From<Failure> for Refusal {
    /// A failure that isn't the lowering's own refusal, a refusal the
    /// Python's LayoutError.
    fn from(failure: Failure) -> Refusal {
        Refusal {
            failure,
            lowering: None,
            class: "",
        }
    }
}

impl From<Stopped> for Refusal {
    /// What a request's run raised, the step's failure (`Failure::from`).
    fn from(stopped: Stopped) -> Refusal {
        Failure::from(stopped).into()
    }
}

/// What the words of the lowering's own refusal were made from, as its
/// failure's record holds it (draw_failure.proto): the lowering's failure,
/// as a result gives one, re-encoded (`messages::failure_message`), None
/// where it can't be, as no failure read of a result is; the limits that
/// the request that failed was solved at (`Result.limits`); and of a
/// conflict between native rows, the room that the words asked for, as its
/// request found it, None where they asked for none or finding it at once
/// met a work limit, which is then the failure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoweringRefusal {
    pub failure: Option<FailureMessage>,
    pub limits: Option<LimitsMessage>,
    pub room: Option<RoomRecord>,
}

/// The room of a conflict between native rows that its words asked for: the
/// room, re-encoded (`messages::room_message`); none; why it couldn't be
/// found, as failures.py's `Unfound` says it; or the work limit that
/// finding it met, re-encoded, which the words say in the conflict's place,
/// as the Python's ConstraintError held it then.
#[derive(Clone, Debug, PartialEq)]
pub enum RoomRecord {
    Found(Box<RoomMessage>),
    None,
    Unfound(String),
    Limit(Box<FailureMessage>),
}

/// What the lowering drew, as its program's last result gave it: the
/// result's bytes; and the rows that it drew on, the placement's result,
/// placed again where the first request's decision moved them, else None.
pub struct Lowered {
    pub result: Vec<u8>,
    pub moved: Option<Placed>,
    /// Its choices' values written again, as `_choices_message` writes
    /// those that the Python read, each via's cuts sorted.
    pub choices: lowering_rust_proto::ledare::lowering::Choices,
    /// What it drew written again of its values, as `message_of` writes
    /// the `Drawn` that the Python read (`_drawn_message`), its sets sorted,
    /// which stick_layout.py's `_lowering_snapshot` writes (`--drawn`).
    pub drawn: lowering_rust_proto::ledare::lowering::Drawn,
}

/// Where the step's failure is said: the block, the diagram's or script's
/// file, as its errors name it (`Diagram.name`) and as its text is read
/// (`Diagram.path`), whether it is a script's, and the module's name,
/// which the layout's own refusals name.
pub struct Said<'a> {
    pub block: &'a str,
    pub name: &'a str,
    pub path: &'a OsStr,
    pub script: bool,
}

impl Said<'_> {
    fn kind(&self) -> &'static str {
        if self.script {
            "procedural layout"
        } else {
            "stick diagram"
        }
    }

    fn writer(&self) -> &'static str {
        if self.script { "script" } else { "diagram" }
    }
}

/// The graph of `expanded` lowered on `drawing`, as the Python drawing's `draw`
/// lowered it, its cell's edges, pins and statements stated first, each
/// request run with `flags`, the program's own flags of the lowering's
/// limits (draw_arguments.rs's `LIMITS`), each as `--name=value`, none of a
/// build's: what the
/// lowering drew, or the failure that the Python's step said, with what the
/// words of the lowering's own refusal were made from (`Refusal`).
pub fn lowered(
    drawing: &mut Drawing,
    inputs: &Inputs,
    expanded: &Expanded,
    said: &Said<'_>,
    flags: &[OsString],
) -> Result<Lowered, Refusal> {
    let module = top(inputs)?;
    let Prepared {
        graph,
        given,
        placed,
    } = prepare(drawing, inputs, module, expanded, said)?;
    let snapshot = snapshot(drawing, inputs, module, &placed, &given)?;
    withins(&graph)?;
    let mut first = request::first(&snapshot, &graph);
    if !expanded.bound_lines.is_empty() {
        first.placed.get_or_insert_default().bound_lines = expanded.bound_lines.clone();
    }
    if let Some(parts) = parts_message(expanded, said) {
        *first.parts.get_or_insert_default() = parts;
    }
    lower_first(
        drawing, inputs, module, &placed, &first, expanded, said, flags,
    )
}

/// The parts of the drawing of `expanded` that a conflict's narrowing drops
/// whole before it drops rows, as the request gives them (lowering.proto's
/// `Parts`; failure_words' `drawing_parts`): a diagram's frames, where it
/// has several, and its items, or a script's items; none where it has no
/// item. They change no result but a conflict's, which names those that its
/// narrowing kept, and which the words count its rows by.
fn parts_message(expanded: &Expanded, said: &Said<'_>) -> Option<PartsMessage> {
    let parts = DrawingParts::of(expanded, said.script).parts();
    if parts.is_empty() {
        return None;
    }
    Some(PartsMessage {
        levels: parts
            .levels
            .into_iter()
            .map(|level| PartLevel {
                parts: level
                    .into_iter()
                    .map(|part| PartMessage {
                        name: part.name,
                        members: part.members,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    })
}

/// The first request `first` lowered on `drawing` as `lowered` lowers the
/// one that it builds, from its run on: for a test whose first request is
/// its own, of pins that no drawing holds, as lowered.py's `lower` took a
/// test's pins, which `lowered` would build otherwise. The drawing as
/// `lowered` stands it once prepared, its rows as placed.
pub fn lowered_from(
    drawing: &mut Drawing,
    inputs: &Inputs,
    first: &RequestMessage,
    expanded: &Expanded,
    said: &Said<'_>,
    flags: &[OsString],
) -> Result<Lowered, Refusal> {
    let module = top(inputs)?;
    let placed = placed(drawing)?;
    lower_first(
        drawing, inputs, module, &placed, first, expanded, said, flags,
    )
}

/// `first` run on `drawing`, its rows `placed` as `prepare` left them, and
/// where it decides, the rows placed again at its gaps and the drawing
/// request run: what the lowering drew, or the failure that the Python's
/// step said (`lowered`).
#[allow(
    clippy::too_many_arguments,
    reason = "`lowered`'s own values, which it hands on as they are"
)]
fn lower_first(
    drawing: &mut Drawing,
    inputs: &Inputs,
    module: &Module,
    placed: &Placed,
    first: &RequestMessage,
    expanded: &Expanded,
    said: &Said<'_>,
    flags: &[OsString],
) -> Result<Lowered, Refusal> {
    // The rows' declarations, whose gap statements say a conflict's room,
    // as stick_layout.py gives them `draw`; a script's drawing gives none
    // (script_layout.py).
    let declared = (!said.script).then_some(&inputs.declarations);
    let (bytes, outcome) = run(
        LoweringRequest {
            request: Some(lowering_request::Request::First(Box::new(first.clone()))),
            ..Default::default()
        },
        flags,
    )?;
    match read(&outcome)? {
        Read::Drawn(drawn) => {
            slots_resolved(drawing, expanded, &drawn.choices);
            Ok(Lowered {
                result: bytes,
                moved: None,
                choices: drawn.choices,
                drawn: drawn.message,
            })
        }
        Read::Decision(decision) => {
            let moved = again(
                drawing,
                inputs,
                module,
                placed,
                &decision.gaps,
                &decision.apart,
            )?;
            let drawing_request =
                drawing_request(drawing, module, first, decision.message, &moved)?;
            let (bytes, outcome) = run(
                LoweringRequest {
                    request: Some(lowering_request::Request::Drawing(Box::new(
                        drawing_request,
                    ))),
                    ..Default::default()
                },
                flags,
            )?;
            match read(&outcome)? {
                Read::Drawn(drawn) => {
                    slots_resolved(drawing, expanded, &drawn.choices);
                    Ok(Lowered {
                        result: bytes,
                        moved: Some(moved),
                        choices: drawn.choices,
                        drawn: drawn.message,
                    })
                }
                Read::Failure(found) => {
                    let asked = Failing {
                        first,
                        limits: outcome.limits.as_option(),
                        declared,
                        rows: Some(&inputs.declarations),
                        flags,
                    };
                    Err(failed(*found, &asked, expanded, said))
                }
                other => {
                    Err(program_error(format!("the drawing request gave {}", other.kind())).into())
                }
            }
        }
        Read::Failure(found) => {
            let asked = Failing {
                first,
                limits: outcome.limits.as_option(),
                declared,
                rows: Some(&inputs.declarations),
                flags,
            };
            Err(failed(*found, &asked, expanded, said))
        }
        other => Err(program_error(format!("the first request gave {}", other.kind())).into()),
    }
}

/// The drawing's statements once the lowering chose an alternative of each
/// of `expanded`'s graph's sites, `choices`: each slot of a site that a
/// statement names, as a statement of cuts' `at` or a no_end_pads' does, the
/// node that the chosen alternative binds to it, and a statement whose `at`
/// names only slots that the choice leaves unbound dropped, each record
/// keyed again (`sites::stated_resolved`). The lowering resolves them so
/// for itself (`sites::materialized`); `finish`'s checks, which read the
/// drawing's statements, read them so too (internal/site_lowering.md, "Slots
/// in the drawing's statements"). Nothing of a graph without sites.
pub(crate) fn slots_resolved(
    drawing: &mut Drawing,
    expanded: &Expanded,
    choices: &lowering_rust_proto::ledare::lowering::Choices,
) {
    let Some(graph) = expanded.graph.as_option().filter(|g| !g.sites.is_empty()) else {
        return;
    };
    let chosen: Vec<(String, String)> = choices
        .sites
        .iter()
        .map(|c| (c.site.clone(), c.alternative.clone()))
        .collect();
    let bound = sites::bound(graph, &chosen);
    let slots: BTreeSet<&str> = graph
        .sites
        .iter()
        .flat_map(|s| s.slots.iter().map(String::as_str))
        .collect();
    let resolve = |name: &str| -> Option<String> {
        if slots.contains(name) {
            bound.get(name).cloned()
        } else {
            Some(name.to_string())
        }
    };
    for mut record in drawing.statements.clear() {
        if let Object::Stated(stated) = &record.object {
            let Some(resolved) =
                sites::stated_resolved(std::slice::from_ref(stated), &resolve).pop()
            else {
                continue;
            };
            record.key = draw_rows::key_of(&resolved);
            record.object = Object::Stated(resolved);
        }
        drawing.statements.push(record);
    }
}

/// The setup `lowered` does on `drawing` before building its snapshot:
/// `stated_pins`, graph check and `request::known`, `abut`, `pins_at`, and
/// `state`, returning the checked graph and the rows `given` and `placed`
/// that `snapshot` takes.
fn prepare(
    drawing: &mut Drawing,
    inputs: &Inputs,
    module: &Module,
    expanded: &Expanded,
    said: &Said<'_>,
) -> Result<Prepared, Refusal> {
    stated_pins(inputs, expanded, said)?;
    // The graph as graph_messages.py's `graph_of_message` reads it, before
    // the cell's edges, as the Python drawing's `draw` read it, and as its
    // `message_of` writes it again: of the fields that graph.proto knows.
    // Its refusal a ValueError, as `graph_of_message` raises each.
    let graph = expanded.graph.as_option().cloned().unwrap_or_default();
    messages::graph_messages::check_graph(&graph)
        .map_err(|words| Refusal::raised_as("ValueError", words))?;
    let graph = request::known(graph);
    // The rows as the placement placed them, whose pins and objects
    // the Python drawing's `draw` gave the lowering, as they were before its
    // statements of single cuts place them again.
    let given = placed(drawing)?;
    abut(drawing, expanded)?;
    pins_at(drawing, inputs, module, expanded, said)?;
    let heads = state(drawing, inputs, module, expanded)?;
    let placed = placed(drawing)?;
    // Of rows placed again for the heads that the expansion's statements
    // name by their pins, the lowering takes the pins as they stand: the
    // graph names pins alone, and only a diagram's expansion states a head
    // once the rows are placed, a script's parameters stating theirs before
    // its rows.
    let given = if heads { placed.clone() } else { given };
    named_alike(drawing, &graph, &module.name)?;
    heads_paired(drawing, &graph, &module.name)?;
    cell_cuts::check(expanded, &placed, inputs, module)?;
    Ok(Prepared {
        graph,
        given,
        placed,
    })
}

/// The drawing request built from `first`, `decision` (already written of its
/// decoded values) and `moved`, as `lowered` sends it after a `Decision`.
fn drawing_request(
    drawing: &Drawing,
    module: &Module,
    first: &RequestMessage,
    decision: lowering_rust_proto::ledare::lowering::Decision,
    moved: &Placed,
) -> Result<DrawingRequest, Failure> {
    let (shapes, extent, cells) = moved_drawing(drawing, &module.name, moved)?;
    Ok(DrawingRequest {
        // Kept, as the room of the drawing's conflict is the first
        // request's (lowered.py's `_failed`).
        first: MessageField::some(first.clone()),
        // Written again of its values, as `_decision_message` writes
        // the decision that it read.
        decision: MessageField::some(decision),
        native_rows: MessageField::some(request::request_rows(moved, &cells)),
        shapes: shapes.iter().map(request::shape_message).collect(),
        extent: extent.map_or_else(MessageField::none, MessageField::some),
        ..Default::default()
    })
}

/// The graph's withins as graph_messages.py's `_within_message` writes
/// them into the first request, refused where one holds its item's points
/// at an end or on layers, which the lowering's reading refuses, a
/// LayoutError in its words at the within's label, before the request is
/// set.
fn withins(graph: &graph_rust_proto::ledare::routing::Graph) -> Result<(), Failure> {
    use graph_rust_proto::ledare::routing::within::End;
    for within in graph.withins.iter().filter(|w| w.points) {
        let label = if within.label.is_empty() {
            format!("within {}", within.name)
        } else {
            within.label.clone()
        };
        let end = match within.end.as_known() {
            Some(End::LEFT) => "left",
            Some(End::RIGHT) => "right",
            _ => "neither",
        };
        if end != "neither" {
            return Err(Failure::Refused(format!(
                "{label}: a within by its points takes no end, {end}, as a point flush with \
                 {}'s {end} edge would put half of {} past it",
                within.object, within.item
            )));
        }
        if !within.layers.is_empty() {
            return Err(Failure::Refused(format!(
                "{label}: a within by its points names no layers, {}, as it holds no shape \
                 whose layer they would choose",
                within.layers.join(", ")
            )));
        }
    }
    Ok(())
}

/// What a result held, read as `_lowered` reads it: a drawing, a decision,
/// a room, none, or a failure.
enum Read {
    Drawn(Box<ReadDrawn>),
    Decision(Box<Decided>),
    Room(Box<results::Room>),
    NoRoom,
    Failure(Box<failures::Failure>),
}

impl Read {
    /// What it is, as `_kind` names it.
    fn kind(&self) -> &'static str {
        match self {
            Read::Drawn(_) => "a Drawn",
            Read::Decision(_) => "a Decision",
            Read::Room(_) => "a Room",
            Read::NoRoom | Read::Failure(_) => "no room",
        }
    }
}

/// What a request's run raised where its program gave nothing to read, as
/// lowered.py raised it: the LayoutError of a request that the program
/// refused as malformed, in its words; or another error, an OSError or a
/// ProgramError, by its class and its words, of what it names (`at`), the
/// program, as the step's traceback names it.
enum Stopped {
    Refused(String),
    Raised {
        at: String,
        class: &'static str,
        words: String,
    },
}

impl Stopped {
    /// Why a conflict's room couldn't be found, where finding it raised
    /// this (failures.py's `Unfound`): its class and its words.
    fn unfound(&self) -> String {
        match self {
            Stopped::Refused(words) => format!("LayoutError: {words}"),
            Stopped::Raised { class, words, .. } => format!("{class}: {words}"),
        }
    }
}

impl From<Stopped> for Failure {
    /// The step's failure: a refusal in its words, else its traceback, each
    /// part apart, as a caller in a tool's process raises it again (Sol's
    /// Commit d5eedcf6d).
    fn from(stopped: Stopped) -> Failure {
        match stopped {
            Stopped::Refused(words) => Failure::Refused(words),
            Stopped::Raised { at, class, words } => {
                Failure::Raised(Box::new(Raised::new(at.as_bytes(), class, words)))
            }
        }
    }
}

/// A drawing as it was read: its choices' values and the drawing written
/// again of its values, as `_choices_message` and `_drawn_message` write
/// them.
#[derive(Default)]
struct ReadDrawn {
    choices: lowering_rust_proto::ledare::lowering::Choices,
    message: lowering_rust_proto::ledare::lowering::Drawn,
}

/// A first request's decision as it was read: the gaps at which it places
/// the rows and those between the frames, and its message written again of
/// its values, as `_decision_message` writes the decision that it read.
struct Decided {
    gaps: Vec<i64>,
    apart: Vec<i64>,
    message: lowering_rust_proto::ledare::lowering::Decision,
}

/// What `outcome` holds, read in the message's order as `_lowered` reads
/// it, as the messages refuse the first that they meet: what it holds,
/// each read as messages.py reads it, then its limits; a ProgramError where
/// the messages refuse it, or where it holds nothing.
fn read(outcome: &Outcome) -> Result<Read, Stopped> {
    let refused = |words: String| {
        program_error(format!(
            "the lowering wrote a result that its messages refuse: {words}"
        ))
    };
    let found = match &outcome.result {
        Some(result::Result::Drawn(drawn)) => {
            let drawn = messages::drawn_of_message(drawn).map_err(refused)?;
            Read::Drawn(Box::new(ReadDrawn {
                choices: messages::encoding::choices_message(&drawn.choices),
                message: messages::drawn_message(&drawn),
            }))
        }
        Some(result::Result::Decision(decision)) => {
            let decision = messages::decision_of_message(decision).map_err(refused)?;
            Read::Decision(Box::new(Decided {
                message: messages::decision_message(&decision),
                gaps: decision.gaps,
                apart: decision.apart,
            }))
        }
        Some(result::Result::Room(room)) => {
            Read::Room(Box::new(messages::room_of_message(room).map_err(refused)?))
        }
        Some(result::Result::Failure(failure)) => Read::Failure(Box::new(
            messages::error_of_message(failure).map_err(refused)?,
        )),
        Some(result::Result::NoRoom(_)) => Read::NoRoom,
        None => {
            return Err(program_error(
                "the lowering wrote a result of no kind".to_string(),
            ));
        }
    };
    let Some(limits) = outcome.limits.as_option() else {
        return Err(refused("result.limits: unset".to_string()));
    };
    if limits.workers < 0 {
        return Err(refused(format!(
            "limits.workers: {} is negative",
            limits.workers
        )));
    }
    Ok(found)
}

/// The block's module, the circuit's top, which the step read.
fn top(inputs: &Inputs) -> Result<&Module, Failure> {
    let package = &inputs.package;
    package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| Failure::Unread(format!("the circuit has no module {}", package.top)))
}

/// A pin's place as the Python drawing's `_pin` read it: its port and its place
/// in nm, as the decimal of Python's int, None where it states none.
type Placed_ = (String, Option<String>);

/// The expansion's pins' places held to those that the parameters state,
/// where they state any (the Python drawing's `draw`): the same ports in the same
/// order at the same places, refused in its words otherwise. A subcell's
/// own drawing reads none of the block's. The parameters' own refusals,
/// of two fields of pins or a place of no whole nm, the rows' step makes
/// first (`draw_rows::placed`), so none reaches here.
fn stated_pins(inputs: &Inputs, expanded: &Expanded, said: &Said<'_>) -> Result<(), Refusal> {
    if inputs.part.is_some() {
        return Ok(());
    }
    let stated =
        stated_parameters::pins(&inputs.parameters, said.block).map_err(
            |refused| match refused {
                stated_parameters::PinsRefused::Refused(words)
                | stated_parameters::PinsRefused::Value(words) => Failure::Refused(words),
                stated_parameters::PinsRefused::Raised(class, words) => {
                    raised(said.block, class, words)
                }
            },
        )?;
    if stated.is_empty() {
        return Ok(());
    }
    let mut given: Vec<Placed_> = Vec::new();
    for pin in &expanded.pins_at {
        let at = match pin.at.as_option() {
            Some(at) => Some(nm_text(length_nm(at, said.block)?)),
            None => None,
        };
        given.push((pin.port.clone(), at));
    }
    if given == stated {
        return Ok(());
    }
    Err(Failure::Refused(format!(
        "{}: the parameters state where its pins stand, but its {}, {}, doesn't place them \
         there (`pins_at`): give the parameters' pins to the {}'s `pins_at`",
        said.block,
        said.kind(),
        said.name,
        said.writer()
    ))
    .into())
}

/// A length in nm as Python's int holds it: within 64 bits, or past them,
/// the integral value of the double that `round` rounded.
enum Nm {
    Whole(i64),
    Beyond(f64),
}

/// `nm` as the decimal of Python's int.
fn nm_text(nm: Nm) -> String {
    match nm {
        Nm::Whole(nm) => nm.to_string(),
        Nm::Beyond(nm) => format!("{nm:.0}"),
    }
}

/// `length` in nm, as `units.length_nm` reads it: refused in its words
/// where it is unset or no whole number of nm, and where `round` refused
/// it, NaN in its words, each a ValueError, as units.py raises it; an
/// infinity as its OverflowError, which the step didn't catch, a traceback
/// naming `block`.
fn length_nm(length: &units_rust_proto::ledare::Length, block: &str) -> Result<Nm, Refusal> {
    use units_rust_proto::ledare::length::Value;
    // 2^63, the least magnitude past a 64-bit integer, which a double
    // holds exactly.
    const BEYOND: f64 = 9_223_372_036_854_775_808.0;
    let value = |words: String| Refusal::raised_as("ValueError", words);
    match length.value {
        Some(Value::Nm(nm)) => Ok(Nm::Whole(nm)),
        Some(Value::Um(um)) => {
            let scaled = um * 1000.0;
            if scaled.is_nan() {
                return Err(value("cannot convert float NaN to integer".to_string()));
            }
            if scaled.is_infinite() {
                return Err(raised(
                    block,
                    "OverflowError",
                    "cannot convert float infinity to integer",
                )
                .into());
            }
            let rounded = round_half_even(scaled);
            if (scaled - rounded).abs() > 1e-6 {
                return Err(value(format!(
                    "{} um is not a whole number of nanometers",
                    ledare_literals::float(um)
                )));
            }
            Ok(if (-BEYOND..BEYOND).contains(&rounded) {
                Nm::Whole(rounded as i64)
            } else {
                Nm::Beyond(rounded)
            })
        }
        None => Err(value("length is unset".to_string())),
    }
}

/// `x` rounded as Python's `round` rounds a float: half to even.
fn round_half_even(x: f64) -> f64 {
    let rounded = x.round();
    if (x - x.trunc()).abs() == 0.5 && rounded % 2.0 != 0.0 {
        rounded - x.signum()
    } else {
        rounded
    }
}

/// The edges at which the expansion says that the cell abuts, stated as
/// `Layout.abut` states them, a word of no edge refused as diagram.py's
/// `_edges` refuses it.
fn abut(drawing: &mut Drawing, expanded: &Expanded) -> Result<(), Failure> {
    let mut edges = Vec::new();
    for word in &expanded.abut {
        let Some(edge) = Edge::named(word) else {
            return Err(Failure::Refused(format!(
                "{} is no edge of a cell",
                ledare_literals::quoted(word)
            )));
        };
        edges.push(edge);
    }
    drawing.own.abutting.extend(edges);
    Ok(())
}

/// The places of the pins that the expansion places, stated as
/// `Layout.pins_at` states them: refused in a subcell's drawing, and each
/// as the statements' crate's checks refuse it.
fn pins_at(
    drawing: &mut Drawing,
    inputs: &Inputs,
    module: &Module,
    expanded: &Expanded,
    said: &Said<'_>,
) -> Result<(), Refusal> {
    if expanded.pins_at.is_empty() {
        return Ok(());
    }
    if let Some(part) = &inputs.part {
        return Err(Failure::Refused(format!(
            "{}: pins_at in a subcell's drawing: a subcell's pins are its placer's to join, at \
             no edge of the block's",
            part.name
        ))
        .into());
    }
    let mut positions = Named::default();
    let mut placed: Vec<String> = Vec::new();
    for pin in &expanded.pins_at {
        let at = pin.at.as_option();
        if let Some(wrong) =
            statements::pin_problem(module, &module.name, &pin.port, &placed, at.is_some())
        {
            return Err(Failure::Refused(wrong).into());
        }
        let nm = match at.map(|at| length_nm(at, said.block)).transpose()? {
            Some(Nm::Whole(nm)) => nm,
            // Python's int past 64 bits, which the statements' crate's
            // check took as its 64-bit integer.
            Some(Nm::Beyond(_)) => {
                return Err(raised(
                    said.block,
                    "OverflowError",
                    "Python int too large to convert to C long",
                )
                .into());
            }
            None => 0,
        };
        if let Some(wrong) = statements::pin_grid_problem(&pin.port, nm, inputs.tech.grid()) {
            return Err(Failure::Refused(wrong).into());
        }
        placed.push(pin.port.clone());
        positions.insert(pin.port.clone(), nm);
    }
    drawing.own.positions = positions;
    Ok(())
}

/// The statements that the expansion states, stated as `Layout.state`
/// states them on the placed rows, refused in its check's words. Those that
/// change the nets whose rows' heads keep single cuts, or the heads that
/// they name by their pins, place the rows again (`replaced`), rolling back
/// the statements added if that fails; whether the rows were placed again
/// for named heads alone, the nets unchanged.
fn state(
    drawing: &mut Drawing,
    inputs: &Inputs,
    module: &Module,
    expanded: &Expanded,
) -> Result<bool, Refusal> {
    if expanded.statements.is_empty() {
        return Ok(false);
    }
    let mut call = Vec::new();
    for message in &expanded.statements {
        // statements_messages.py's `statement_of_message` raises a
        // ValueError of each refusal.
        call.push(
            statements::from_message(message)
                .map_err(|words| Refusal::raised_as("ValueError", words))?,
        );
    }
    let before = stated(drawing);
    let rows = state_rows(drawing)?;
    let layout = statements::Layout {
        package: &inputs.package,
        module,
        tech: &inputs.tech,
        frozen: false,
        rows: Some(&rows),
        bare: drawing.cell.shapes.is_empty() && drawing.cell.placements.is_empty(),
        lowerings: usize::try_from(drawing.own.lowerings).unwrap_or(usize::MAX),
        cut: inputs.part.is_some(),
    };
    let single = statements::single_nets(&before);
    let heads = single_heads(drawing, &before)?;
    let count = before.len();
    let now = match statements::stating(&layout, before, call) {
        Ok(Ok(now)) => now,
        Ok(Err(words)) => return Err(Failure::Refused(words).into()),
        Err(raised) => return Err(raised_failure(&module.name, raised)),
    };
    let nets_changed = statements::single_nets(&now) != single;
    let heads_changed = single_heads(drawing, &now)? != heads;
    let changed = nets_changed || heads_changed;
    let before_len = drawing.statements.len();
    for statement in now.into_iter().skip(count) {
        let key = draw_rows::key_of(&statement);
        drawing.statements.push(Record {
            object: Object::Stated(statement),
            key,
        });
    }
    if changed {
        // The rows' heads on the stated nets, and those that the statements
        // name by their pins, keep one cut.
        if let Err(failure) = replaced(drawing, inputs, module) {
            drawing.statements.truncate(before_len);
            return Err(failure.into());
        }
    }
    Ok(heads_changed && !nets_changed)
}

/// What the statements' check raised, as `Layout.state` of the layout
/// `name` raised it and the step says it (`Raising::said`): a ValueError
/// after its banner, the rules' TechError among them, of its class; another
/// a traceback naming the layout.
fn raised_failure(name: &str, error: statements::Raised) -> Refusal {
    let raising = error.raising();
    let class = match &raising {
        statements::Raising::Rules(error) => error.class().name(),
        _ => "ValueError",
    };
    match raising.said() {
        statements::Said::Refused(words) => Refusal::raised_as(class, words),
        statements::Said::Traceback(class, words) => raised(name, class, words).into(),
    }
}

/// The pins of the placed rows' gate terminals, their heads, by name; none
/// where no rows are placed.
fn gate_pins(drawing: &Drawing) -> Result<BTreeSet<String>, Failure> {
    Ok(heads_of(drawing)?.into_keys().collect())
}

/// The placed rows' heads, their gate terminals' pins, each with its net;
/// none where no rows are placed.
fn heads_of(drawing: &Drawing) -> Result<BTreeMap<String, String>, Failure> {
    if drawing.rows.native.is_none() {
        return Ok(BTreeMap::new());
    }
    let placed = placed(drawing)?;
    Ok((placed.rows.as_option().into_iter())
        .flat_map(|rows| &rows.rows)
        .flat_map(|row| &row.contacts)
        .filter(|c| c.kind.as_known() == Some(placed_contact::Kind::GATE))
        .map(|c| {
            let net = c.shape.as_option().map_or("", |s| s.net.as_str());
            (c.name.clone(), net.to_string())
        })
        .collect())
}

/// Each head of the placed rows, by its pin, with whether the statements of
/// single cuts keep it at one cut and what says so: the statement that names
/// it (`at`), the one that states its net whole, or none.
fn head_choices(
    drawing: &Drawing,
    stated: &[Stated],
) -> Result<BTreeMap<String, (bool, String)>, Failure> {
    let mut found = BTreeMap::new();
    for (head, net) in heads_of(drawing)? {
        let by = |s: &&Stated| match s {
            Stated::SingleCuts(cuts) => cuts.at.contains(&head),
            _ => false,
        };
        let whole = |s: &&Stated| match s {
            Stated::SingleCuts(cuts) => cuts.at.is_empty() && cuts.nets.contains(&net),
            _ => false,
        };
        let choice = if let Some(s) = stated.iter().find(by) {
            (true, format!("{s} names it"))
        } else if let Some(s) = stated.iter().find(whole) {
            (true, format!("{s} states its net whole"))
        } else {
            (
                false,
                "no statement of single cuts names it or states its net whole".to_string(),
            )
        };
        found.insert(head, choice);
    }
    Ok(found)
}

/// Why a pairing of heads of `graph` can't hold: of the heads that one pairs
/// as mirror images, as what wrote the graph recorded them (graph.proto's
/// `HeadPairs`), two of which `choices` keep one at one cut and the other at
/// two, each with what says so ([`head_choices`]). A diagram's expansion
/// records the gate straps of two sets that a statement pairs, at mirror
/// places as placed, whatever joins take them and whether or not the
/// statement pairs a node; a script's host the heads of the terminals that a
/// `correspondence` or an `image` pairs, or of the vias that stand at them.
/// Neither infers a pair from where two heads stand, and neither takes the
/// centre, `about`, for one. A head that the rows didn't draw is passed
/// over, as `finish` refuses a name of `at` that names nothing. None where
/// every pair agrees.
pub(crate) fn heads_unalike(
    graph: &graph_rust_proto::ledare::routing::Graph,
    choices: &BTreeMap<String, (bool, String)>,
) -> Option<String> {
    for h in &graph.head_pairs {
        for pair in &h.heads {
            let (Some(one), Some(two)) = (choices.get(&pair.first), choices.get(&pair.second))
            else {
                continue;
            };
            if one.0 == two.0 {
                continue;
            }
            let ((kept, kept_by), (left, left_by)) = if one.0 {
                ((&pair.first, &one.1), (&pair.second, &two.1))
            } else {
                ((&pair.second, &two.1), (&pair.first, &one.1))
            };
            return Some(format!(
                "`{}` pairs the heads `{kept}` and `{left}` as mirror images: `{kept}` keeps one \
                 cut, as {kept_by}, and `{left}` two, as {left_by}; mirror images keep their \
                 cuts alike, so state both heads, or neither",
                h.name
            ));
        }
    }
    None
}

/// Refuses a pairing of `graph` of two heads of the placed rows that the
/// statements keep unalike ([`heads_unalike`]): the one check that every
/// pairing of heads that the drawing holds reaches, by the pairs that what
/// wrote the graph recorded.
fn heads_paired(
    drawing: &Drawing,
    graph: &graph_rust_proto::ledare::routing::Graph,
    name: &str,
) -> Result<(), Failure> {
    let choices = head_choices(drawing, &stated(drawing))?;
    match heads_unalike(graph, &choices) {
        Some(words) => Err(Failure::Refused(format!("{name}: {words}"))),
        None => Ok(()),
    }
}

/// The statements stated, as the lowering reads them: of each statement of
/// single cuts that names the rows' heads by their pins, which the rows
/// drew with one cut, the routing's vias of its `at` alone, and none of one
/// that names heads alone, so that the lowering holds no head to a via's
/// rules.
fn lowered_stated(drawing: &Drawing) -> Result<Vec<Stated>, Failure> {
    let stated = stated(drawing);
    let heads = single_heads(drawing, &stated)?;
    if heads.is_empty() {
        return Ok(stated);
    }
    Ok(stated
        .into_iter()
        .filter_map(|s| match s {
            Stated::SingleCuts(cuts) if cuts.at.iter().any(|v| heads.contains(v)) => {
                let at: Vec<String> = (cuts.at.iter())
                    .filter(|v| !heads.contains(*v))
                    .cloned()
                    .collect();
                (!at.is_empty())
                    .then_some(Stated::SingleCuts(statements::SingleCuts { at, ..cuts }))
            }
            other => Some(other),
        })
        .collect())
}

/// Refuses a name of the statements of single cuts (`at`) that is both a
/// head's pin of the placed rows and a via of `graph`, which a script's host
/// refuses where the via is named: the rows take a name of `at` that is a
/// head's, and the lowering is never given it (`lowered_stated`), so that a
/// via of the name would keep two cuts under a statement that names it.
fn named_alike(
    drawing: &Drawing,
    graph: &graph_rust_proto::ledare::routing::Graph,
    name: &str,
) -> Result<(), Failure> {
    use graph_rust_proto::ledare::routing::node::Kind;
    let heads = single_heads(drawing, &stated(drawing))?;
    if heads.is_empty() {
        return Ok(());
    }
    let both: Vec<&str> = (graph.nodes.iter())
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(via)) if heads.contains(&via.name) => Some(via.name.as_str()),
            _ => None,
        })
        .collect();
    match both.first() {
        Some(head) => Err(Failure::Refused(format!(
            "{name}: `{head}` names both a head of the rows, its gate terminal's pin, and a via \
             of the routing, which the statements of single cuts name: name the via otherwise"
        ))),
        None => Ok(()),
    }
}

/// The heads of the placed rows that `stated`'s statements of single cuts
/// name by their pins (`at`), which the rows draw with one cut.
fn single_heads(drawing: &Drawing, stated: &[Stated]) -> Result<BTreeSet<String>, Failure> {
    let at = rows_inputs::single_at(stated);
    if at.is_empty() {
        return Ok(BTreeSet::new());
    }
    let gates = gate_pins(drawing)?;
    Ok(at.into_iter().filter(|name| gates.contains(name)).collect())
}

/// The statements stated, in their order.
fn stated(drawing: &Drawing) -> Vec<Stated> {
    drawing
        .statements
        .records()
        .iter()
        .filter_map(|record| match &record.object {
            Object::Stated(statement) => Some(statement.clone()),
            _ => None,
        })
        .collect()
}

/// The declarations that the rows were placed of.
fn declarations(drawing: &Drawing) -> Declarations {
    match drawing.rows.native.as_ref().map(|native| &native.rows) {
        Some(Object::Rows(declarations)) => (**declarations).clone(),
        _ => Declarations::default(),
    }
}

/// The placement's result, as the state holds its bytes.
fn placed(drawing: &Drawing) -> Result<Placed, Failure> {
    let native = drawing
        .rows
        .native
        .as_ref()
        .ok_or_else(|| Failure::Unread("no rows placed".to_string()))?;
    native
        .placed()
        .unwrap_or(Ok(Placed::default()))
        .map_err(|error| Failure::Unread(format!("the rows placed: {error}")))
}

/// The declared rows of `declarations`' frames by their names, each
/// read once, the first of a name's.
fn declared_rows(declarations: &Declarations) -> HashMap<String, &DeclaredRow> {
    let mut found = HashMap::new();
    for row in declarations.frames.iter().flat_map(|frame| &frame.rows) {
        if let rows::text::Value::Str(name) = rows::messages::native_of(row).name_value() {
            found.entry(name).or_insert(row);
        }
    }
    found
}

/// The rows as placed, as the statements' checks read them: each its
/// name, its frame's and its kind (`techniques::stated_metal::row_kind`).
fn state_rows(drawing: &Drawing) -> Result<Vec<StateRow>, Failure> {
    use placement_rust_proto::ledare::rows::declared_row::Row as R;
    let placed = placed(drawing)?;
    let declarations = declarations(drawing);
    let declared = declared_rows(&declarations);
    let rows = placed
        .rows
        .as_option()
        .map(|r| r.rows.as_slice())
        .unwrap_or_default();
    Ok(rows
        .iter()
        .map(|r| {
            let kind = match declared.get(&r.name).and_then(|row| row.row.as_ref()) {
                Some(R::Transistors(_)) => RowKind::Transistors,
                Some(R::Resistors(_)) => RowKind::Resistors,
                Some(R::Capacitors(_) | R::CapacitorUnits(_)) => RowKind::Capacitors,
                Some(R::Diodes(_)) => RowKind::Diodes,
                _ => RowKind::Taps,
            };
            StateRow {
                name: r.name.clone(),
                frame: r.frame.clone(),
                kind,
            }
        })
        .collect())
}

/// The cell's placement of `name`'s transform.
fn transform_of(placement: &PlacementMessage) -> Transform {
    Transform {
        x: placement.x,
        y: placement.y,
        rotation: placement.rotation,
        mirror: placement.mirror,
    }
}

/// `rect` as a shape's message holds it.
fn rect_message(rect: &Rect) -> RectMessage {
    RectMessage {
        x0: rect.x0,
        y0: rect.y0,
        x1: rect.x1,
        y1: rect.y1,
        ..Default::default()
    }
}

/// `shape` moved by `transform`, None past 64 bits.
fn moved_shape(shape: &Shape, transform: &Transform) -> Option<Shape> {
    let rect = cell_tree::rect(shape.rect.as_option());
    let moved = transform.checked_rect(&rect)?;
    Some(Shape {
        rect: MessageField::some(rect_message(&moved)),
        ..shape.clone()
    })
}

/// A cell placed past the 64 bits of a coordinate, as the Python's
/// `Shape.transformed` and `Cell.bbox` raised it (`cell_tree::Overflow`),
/// a traceback naming `name`.
fn overflow(name: &str) -> Failure {
    raised(name, "OverflowError", cell_tree::Overflow.to_string())
}

/// The cells that the rows of cells placed, as placed, by their
/// instances' names.
fn row_cells(drawing: &Drawing) -> Vec<&draw_rows::row_cells::RowCell> {
    drawing
        .rows
        .row_cells
        .iter()
        .filter_map(|o| match o {
            Object::RowCell(cell) => Some(&**cell),
            _ => None,
        })
        .collect()
}

/// Every shape drawn, where it stands, with its nets named as the cell
/// names them (`Layout._drawn_shapes`): `own`, the cell's, then each cell
/// that a row of cells placed, where `at` puts it, its row's name with each
/// of its shapes (`Snapshot.cell_shapes`); and their extent, of `own`, the
/// boxes `more` and the placed cells' boxes, None where there is none;
/// refused where a cell stands past 64 bits, as the Python raised it.
fn drawn(
    drawing: &Drawing,
    name: &str,
    own: &[Shape],
    more: Vec<Rect>,
    at: &dyn Fn(&str) -> Option<Transform>,
) -> Result<Drawn_, Failure> {
    let mut shapes = own.to_vec();
    let mut cells = Vec::new();
    let mut boxes: Vec<Rect> = own
        .iter()
        .map(|s| cell_tree::rect(s.rect.as_option()))
        .collect();
    boxes.extend(more);
    for cell in row_cells(drawing) {
        let Some(transform) = at(&cell.name) else {
            continue;
        };
        for shape in &cell.shapes {
            let moved = moved_shape(shape, &transform).ok_or_else(|| overflow(name))?;
            cells.push((moved.clone(), cell.row.clone()));
            shapes.push(moved);
        }
        boxes.push(
            transform
                .checked_rect(&cell.bbox)
                .ok_or_else(|| overflow(name))?,
        );
    }
    let extent = Rect::bounding(boxes).map(|r| rect_message(&r));
    Ok((shapes, extent, cells))
}

/// Every shape drawn, their extent, and the placed cells' shapes with their
/// rows (`drawn`).
type Drawn_ = (Vec<Shape>, Option<RectMessage>, Vec<(Shape, String)>);

/// The drawing as a snapshot holds it for the first request.
fn snapshot<'a>(
    drawing: &'a Drawing,
    inputs: &'a Inputs,
    module: &'a Module,
    placed: &'a Placed,
    given: &'a Placed,
) -> Result<Snapshot<'a>, Failure> {
    let placements: HashMap<&str, Transform> = drawing
        .cell
        .placements
        .iter()
        .map(|p| (p.name.as_str(), transform_of(p)))
        .collect();
    let at = |name: &str| placements.get(name).copied();
    // The cell's box, of its shapes, its pins and its cells, and the pads
    // of the rooms that the lowerings kept (`_extent`, `_held`).
    let more = drawing
        .cell
        .pins
        .iter()
        .map(|p| cell_tree::rect(p.rect.as_option()))
        .chain(drawing.own.reserved_pads.iter().cloned())
        .collect();
    let (shapes, extent, cells) = drawn(drawing, &module.name, &drawing.cell.shapes, more, &at)?;
    let mut abutting: Vec<i32> = drawing
        .own
        .abutting
        .iter()
        .map(|e| edge_number(*e))
        .collect();
    abutting.sort_unstable();
    Ok(Snapshot {
        rules: inputs.tech.pdk(),
        name: &inputs.package.top,
        module,
        edges: module
            .ports
            .iter()
            .filter_map(|p| match p.edge.as_known() {
                Some(
                    e @ (port::Edge::TOP
                    | port::Edge::BOTTOM
                    | port::Edge::LEFT
                    | port::Edge::RIGHT),
                ) => Some((p.name.clone(), e.to_i32())),
                _ => None,
            })
            .collect(),
        ports: inputs.part.as_ref().map(|part| part.ports.as_slice()),
        stated: lowered_stated(drawing)?
            .iter()
            .map(statements::to_message)
            .collect(),
        shapes,
        extent,
        abutting,
        positions: drawing
            .own
            .positions
            .entries()
            .iter()
            .map(|(port, at)| (port.clone(), *at))
            .collect(),
        placed: Some(placed),
        given: Some(given),
        cells,
    })
}

/// `edge`'s number as the schematic's port writes it.
fn edge_number(edge: Edge) -> i32 {
    match edge {
        Edge::Top => port::Edge::TOP,
        Edge::Bottom => port::Edge::BOTTOM,
        Edge::Left => port::Edge::LEFT,
        Edge::Right => port::Edge::RIGHT,
    }
    .to_i32()
}

/// The rows placed again at `gaps`, and where frames stand side by side
/// `apart`, as `_Again.placed` places them, refused as it refuses: where
/// something other than the rows is drawn, where `apart` gives gaps
/// between frames that aren't there, or gaps of another count than the
/// rows', where the rows can't be placed so, and where they would draw
/// other shapes.
fn again(
    drawing: &Drawing,
    inputs: &Inputs,
    module: &Module,
    placed: &Placed,
    gaps: &[i64],
    apart: &[i64],
) -> Result<Placed, Failure> {
    let name = &module.name;
    let refused = |words: String| Failure::Refused(words);
    let rows_state = &drawing.rows;
    let counts = vec![
        drawing.cell.shapes.len(),
        drawing.cell.pins.len(),
        drawing.cell.placements.len(),
    ];
    let alone = counts == rows_state.after_rows && rows_state.before_rows.iter().all(|&n| n == 0);
    if !alone {
        return Err(refused(format!(
            "{name}: the routing needs the rows further apart, but shapes, pins, blocks or \
             passives drawn before the routing would no longer stand where the rows are: draw \
             them after it, or pin the gaps at values that leave enough room"
        )));
    }
    let none = placed_rust_proto::ledare::rows::Rows::default();
    let rows = placed.rows.as_option().unwrap_or(&none);
    if !apart.is_empty() && rows.frames.is_empty() {
        return Err(refused(format!("{name}: no frames to place again apart")));
    }
    let moved = place_again(drawing, inputs, module, placed, gaps, apart)?;
    let start = rows_state.native_at[0];
    let count = rows_state.native_at[1] - start;
    let shapes = moved.rows.as_option().map_or(0, |r| r.shapes.len());
    if shapes != count && moved.rings.is_empty() {
        return Err(refused(format!(
            "{name}: the rows placed again draw other shapes"
        )));
    }
    Ok(moved)
}

/// The rows placed again at `gaps`, each frame's in turn, and where frames
/// stand side by side `apart`, as `_Again.place` places them, with the
/// statements as they stand: the same declarations, their stated gaps
/// those of the rows as placed, with the meets, the line-ups, the fill
/// groups, where statements state the gaps and what the rows of cells
/// place; refused where the gaps are of another count than the rows', and
/// where the rows can't be placed so, in the rows' words after the
/// module's name.
fn place_again(
    drawing: &Drawing,
    inputs: &Inputs,
    module: &Module,
    placed: &Placed,
    gaps: &[i64],
    apart: &[i64],
) -> Result<Placed, Failure> {
    let name = &module.name;
    let refused = |words: String| Failure::Refused(words);
    let rows_state = &drawing.rows;
    let none = placed_rust_proto::ledare::rows::Rows::default();
    let rows = placed.rows.as_option().unwrap_or(&none);
    let original = declarations(drawing);
    let by_name = declared_rows(&original);
    let declared = |row: &str| by_name.get(row).map(|r| (*r).clone()).unwrap_or_default();
    let stated_of = |g: &Gap| StatedGap {
        gap: match &g.gap {
            Some(gap::Gap::AtLeast(nm)) => Some(stated_gap::Gap::AtLeast(*nm)),
            Some(gap::Gap::Nm(nm)) => Some(stated_gap::Gap::Nm(*nm)),
            None => Some(stated_gap::Gap::Nm(0)),
        },
        ..Default::default()
    };
    let mut declarations = Declarations::default();
    let mut at = At::default();
    if rows.frames.is_empty() {
        declarations.frames.push(DeclaredFrame {
            rows: rows.rows.iter().map(|r| declared(&r.name)).collect(),
            gaps: rows.stated.iter().map(stated_of).collect(),
            images: original
                .frames
                .first()
                .map(|f| f.images.clone())
                .unwrap_or_default(),
            ..Default::default()
        });
        at.frames.push(Gaps {
            nm: gaps.to_vec(),
            ..Default::default()
        });
    } else {
        let adjacent: usize = rows
            .frames
            .iter()
            .map(|f| f.rows.len().saturating_sub(1))
            .sum();
        if gaps.len() != adjacent {
            return Err(refused(format!(
                "{name}: the rows are placed again with {} gaps, where they have {adjacent}",
                gaps.len()
            )));
        }
        if apart.len() != rows.frame_gaps.len() {
            return Err(refused(format!(
                "{name}: the frames are placed again with {} gaps between them, where they \
                 have {}",
                apart.len(),
                rows.frame_gaps.len()
            )));
        }
        let mut k = 0;
        for (frame_idx, frame) in rows.frames.iter().enumerate() {
            let n = frame.rows.len().saturating_sub(1);
            declarations.frames.push(DeclaredFrame {
                name: frame.name.clone(),
                rows: frame.rows.iter().map(|r| declared(r)).collect(),
                gaps: rows.stated[k.min(rows.stated.len())..(k + n).min(rows.stated.len())]
                    .iter()
                    .map(stated_of)
                    .collect(),
                images: original
                    .frames
                    .get(frame_idx)
                    .map(|f| f.images.clone())
                    .unwrap_or_default(),
                ..Default::default()
            });
            at.frames.push(Gaps {
                nm: gaps[k..k + n].to_vec(),
                ..Default::default()
            });
            k += n;
        }
        declarations.gaps = rows.frame_gaps.iter().map(stated_of).collect();
        declarations.align = original.align.clone();
        declarations.align_links = original.align_links.clone();
    }
    declarations.meets = original.meets.clone();
    // Dropped, a lined-up row would stand on the axis again.
    declarations.line_ups = original.line_ups.clone();
    declarations.fill_groups = original.fill_groups.clone();
    let (own, between) = &rows_state.gap_sources;
    for (frame, sources) in declarations.frames.iter_mut().zip(own) {
        for (gap, source) in frame.gaps.iter_mut().zip(sources) {
            gap.source = source.clone();
        }
    }
    for (gap, source) in declarations.gaps.iter_mut().zip(between) {
        gap.source = source.clone();
    }
    let stated = stated(drawing);
    let mut request: PlaceRequest =
        rows_inputs::request(inputs.tech.pdk(), &declarations, module, &stated);
    request.again = MessageField::some(Again {
        at: MessageField::some(at),
        apart: if rows.frames.is_empty() {
            MessageField::none()
        } else {
            MessageField::some(FramesApart {
                nm: apart.to_vec(),
                ..Default::default()
            })
        },
        ..Default::default()
    });
    request.cells = decoded(&rows_state.libraries)?;
    request.modules = decoded(&rows_state.modules)?;
    request.subcells = decoded(&rows_state.subcells)?;
    request.child_interfaces = decoded(&rows_state.child_interfaces)?;
    request.units = rows_inputs::own_units(module, inputs.part.as_ref(), &request.subcells);
    request.untaken = rows_state.untaken.clone();
    request.script =
        !request.untaken.is_empty() && matches!(inputs.source, draw_inputs::Source::Script(_));
    // Kept where the drawing keeps them (`Drawing.again`): for
    // `--placed-again`, which a drawer places again, or a library caller.
    if let Some(kept) = &drawing.again {
        kept.borrow_mut().push(request.clone());
    }
    let moved = match rows::messages::place(&request).result {
        Some(place_result::Result::Placed(found)) => *found,
        Some(place_result::Result::Problems(problems)) => {
            let words = if rows::messages::has_problems(&problems) {
                rows::messages::rendered(&problems, &declarations)
            } else {
                problems
                    .failure
                    .as_option()
                    .map(|f| f.words.clone())
                    .unwrap_or_default()
            };
            return Err(refused(format!("{name}: {words}")));
        }
        None => {
            return Err(Failure::Unread(
                "the rows' placement gave no result".to_string(),
            ));
        }
    };
    Ok(moved)
}

/// The rows placed again where they stand, at the gaps between them as
/// placed, their heads drawn again for the nets that keep single cuts as
/// the statements now stand, in place of those placed before
/// (`Layout._replaced`): refused once anything but the rows is drawn, in
/// its words, and as the placement again refuses.
fn replaced(drawing: &mut Drawing, inputs: &Inputs, module: &Module) -> Result<(), Failure> {
    let name = &module.name;
    let rows_state = &drawing.rows;
    let counts = vec![
        drawing.cell.shapes.len(),
        drawing.cell.pins.len(),
        drawing.cell.placements.len(),
    ];
    if counts != rows_state.after_rows || rows_state.before_rows.iter().any(|&n| n != 0) {
        return Err(Failure::Refused(format!(
            "{name}: state single_cuts before drawing anything but the rows, whose heads it \
             draws again"
        )));
    }
    let placed = placed(drawing)?;
    let none = placed_rust_proto::ledare::rows::Rows::default();
    let rows = placed.rows.as_option().unwrap_or(&none);
    let envelope = |at: usize| cell_tree::rect(rows.rows[at].envelope.as_option());
    // Each two neighbours of one frame, top to bottom (`NativeRows.adjacent`).
    let gaps: Vec<i64> = (1..rows.rows.len())
        .filter(|&at| rows.rows[at - 1].frame == rows.rows[at].frame)
        .map(|at| envelope(at - 1).y0 - envelope(at).y1)
        .collect();
    let frame = |at: usize| cell_tree::rect(rows.frames[at].envelope.as_option());
    let apart: Vec<i64> = (1..rows.frames.len())
        .map(|at| frame(at).x0 - frame(at - 1).x1)
        .collect();
    let moved = place_again(drawing, inputs, module, &placed, &gaps, &apart)?;
    applied::placed_again(drawing, &inputs.tech, module, moved)
}

/// Each message of `held`, decoded.
fn decoded<M: Message + Default>(held: &[draw_state::Held<Object, M>]) -> Result<Vec<M>, Failure> {
    held.iter()
        .map(|h| {
            h.decoded()
                .map_err(|e| Failure::Unread(format!("the rows' inputs: {e}")))
        })
        .collect()
}

/// The drawing as a snapshot holds it once its rows are placed again as
/// `moved` (`Snapshot._moved`): the rows' own shapes, each Ledare's, then
/// the cells that their rows of cells placed, where the rows placed again
/// put them; their extent; and those cells' shapes with their rows.
fn moved_drawing(drawing: &Drawing, name: &str, moved: &Placed) -> Result<Drawn_, Failure> {
    let own: Vec<Shape> = moved
        .rows
        .as_option()
        .map(|rows| rows.shapes.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|s| Shape {
            layer: s.layer.clone(),
            net: s.net.clone(),
            rect: s.rect.clone(),
            source: cell_rust_proto::ledare::shape::Source::GENERATED.into(),
            ..Default::default()
        })
        .collect();
    let placements: HashMap<&str, Transform> = moved
        .placed_rows
        .iter()
        .flat_map(|r| &r.placements)
        .map(|p| (p.name.as_str(), transform_of(p)))
        .collect();
    let at = |name: &str| placements.get(name).copied();
    // A drawing whose rows can be placed again holds nothing but them.
    drawn(drawing, name, &own, Vec::new(), &at)
}

/// The lowering's program, found in the runfiles as Python finds it
/// (lowered.py's `_program`).
fn program() -> Result<PathBuf, Stopped> {
    let rlocation = ledare_runfiles::own_path(PROGRAM);
    let found = runfiles::Runfiles::create()
        .ok()
        .and_then(|files| files.rlocation(&rlocation));
    match found {
        Some(path) if path.exists() => Ok(path),
        _ => Err(program_error(format!(
            "the lowering's program ({rlocation}) is not in the runfiles; depend on \
             //ledare/layout/routing"
        ))),
    }
}

/// A ProgramError of `words`, which the Python didn't catch, ending the
/// step in its traceback.
fn program_error(words: String) -> Stopped {
    Stopped::Raised {
        at: ledare_runfiles::own_path(PROGRAM),
        class: "ProgramError",
        words,
    }
}

/// An OSError's words, as Python's `str` of the OSError that `subprocess`
/// raises of the program at `path`: its number, its words, which both take
/// of the C library's `strerror`, and the path's repr; of an error of no
/// number, Rust's words.
fn os_words(error: &std::io::Error, path: &std::path::Path) -> String {
    let Some(code) = error.raw_os_error() else {
        return error.to_string();
    };
    let text = error.to_string();
    let strerror = text
        .strip_suffix(&format!(" (os error {code})"))
        .unwrap_or(&text);
    format!(
        "[Errno {code}] {strerror}: {}",
        ledare_literals::quoted(&path.to_string_lossy())
    )
}

/// The OSError that `subprocess` raises where the program at `program`
/// can't be run, or its output read, of the class that CPython makes of
/// its errno (`errno_class`).
fn spawn_error(program: &std::path::Path, error: &std::io::Error) -> Stopped {
    Stopped::Raised {
        at: program.display().to_string(),
        class: error.raw_os_error().map_or("OSError", errno_class),
        words: os_words(error, program),
    }
}

/// The class of the OSError that CPython makes of `errno` on Linux, as
/// `type(OSError(errno, "")).__name__` names it (its `errnomap`): a
/// subclass of each errno that it names one of, else OSError.
fn errno_class(errno: i32) -> &'static str {
    match errno {
        1 | 13 => "PermissionError",
        2 => "FileNotFoundError",
        3 => "ProcessLookupError",
        4 => "InterruptedError",
        10 => "ChildProcessError",
        11 | 114 | 115 => "BlockingIOError",
        17 => "FileExistsError",
        20 => "NotADirectoryError",
        21 => "IsADirectoryError",
        32 | 108 => "BrokenPipeError",
        103 => "ConnectionAbortedError",
        104 => "ConnectionResetError",
        110 => "TimeoutError",
        111 => "ConnectionRefusedError",
        _ => "OSError",
    }
}

/// A plain OSError of `words`, of the file at `at`: the lowering's own I/O
/// failure (exit 4), which lowered.py raises as an OSError of what it said.
fn os_error(at: String, words: String) -> Stopped {
    Stopped::Raised {
        at,
        class: "OSError",
        words,
    }
}

/// The program's result of `request`, run as a process of its own, the
/// request on its stdin and the result on its stdout, given `flags`, the
/// lowering's limits that the program was given, none at a build's
/// (lowered.py's `result_of` and `result_of_ran`, as a caller's runner
/// gives them): the
/// result's bytes and the result; where it wrote none, a request that it
/// refused as malformed a refusal in its words, its own I/O that failed an
/// OSError, and anything else a ProgramError with what it said, as bytes
/// that don't decode as a result and a result of no kind are.
fn run(request: LoweringRequest, flags: &[OsString]) -> Result<(Vec<u8>, Outcome), Stopped> {
    let program = program()?;
    let bytes = request.encode_to_vec();
    let mut child = Command::new(&program)
        .args(flags)
        .args(["-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| spawn_error(&program, &error))?;
    let mut stdin = child.stdin.take().expect("its stdin is piped");
    // Written on a thread of its own, as `subprocess.run` writes its input
    // while it reads the outputs, so that neither pipe fills.
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&bytes);
    });
    let ran = child
        .wait_with_output()
        .map_err(|error| spawn_error(&program, &error))?;
    let _ = writer.join();
    let said = String::from_utf8_lossy(&ran.stderr);
    let said = said.strip_suffix('\n').unwrap_or(&said).to_string();
    let Some(code) = ran.status.code() else {
        use std::os::unix::process::ExitStatusExt;
        let signal = ran.status.signal().unwrap_or_default();
        return Err(program_error(format!(
            "the lowering was stopped by {}: {said}",
            signal_name(signal)
        )));
    };
    let last = said.rsplit('\n').next().unwrap_or_default();
    if code == 1
        && let Some(words) = last.strip_prefix(REFUSES)
    {
        return Err(Stopped::Refused(words.to_string()));
    }
    if code == 4 {
        return Err(os_error(ledare_runfiles::own_path(PROGRAM), said));
    }
    if code != 0 {
        return Err(program_error(if said.is_empty() {
            format!("the lowering exited {code}")
        } else {
            said
        }));
    }
    let outcome = build_decode::decode::<Outcome>(&ran.stdout).map_err(|error| {
        program_error(format!(
            "the lowering wrote a result that doesn't decode: Error parsing message with type \
             'ledare.lowering.Result': {error}"
        ))
    })?;
    if outcome.result.is_none() {
        return Err(program_error(
            "the lowering wrote a result of no kind".to_string(),
        ));
    }
    Ok((ran.stdout, outcome))
}

/// The name of signal `number`, as Python's `signal.Signals` names it on
/// Linux: each number's first name, and "signal N" of a number of none, as
/// a real-time signal's between the least and the most.
fn signal_name(number: i32) -> String {
    const NAMES: [&str; 31] = [
        "SIGHUP",
        "SIGINT",
        "SIGQUIT",
        "SIGILL",
        "SIGTRAP",
        "SIGABRT",
        "SIGBUS",
        "SIGFPE",
        "SIGKILL",
        "SIGUSR1",
        "SIGSEGV",
        "SIGUSR2",
        "SIGPIPE",
        "SIGALRM",
        "SIGTERM",
        "SIGSTKFLT",
        "SIGCHLD",
        "SIGCONT",
        "SIGSTOP",
        "SIGTSTP",
        "SIGTTIN",
        "SIGTTOU",
        "SIGURG",
        "SIGXCPU",
        "SIGXFSZ",
        "SIGVTALRM",
        "SIGPROF",
        "SIGWINCH",
        "SIGIO",
        "SIGPWR",
        "SIGSYS",
    ];
    match number {
        1..=31 => NAMES[(number - 1) as usize].to_string(),
        34 => "SIGRTMIN".to_string(),
        64 => "SIGRTMAX".to_string(),
        _ => format!("signal {number}"),
    }
}

/// What a failed request of the lowering was asked with: the first request
/// `first`, of whose lowering it is; the limits that it was solved at, as
/// its result names them; `declared`, the rows' declarations whose gap
/// statements say a conflict's room, a diagram's alone; `rows`, the same of a
/// script too, whose rows of cells say which pins are a placed child's; and
/// the flags of the limits that the program was given, which a room's request
/// is run with too.
struct Failing<'a> {
    first: &'a RequestMessage,
    limits: Option<&'a LimitsMessage>,
    declared: Option<&'a Declarations>,
    rows: Option<&'a Declarations>,
    flags: &'a [OsString],
}

/// The lowering's failure `found`, of a request `asked`, as the Python's
/// step said it: located in the diagram's names (`failure_words::located`),
/// or as the Python raised what locating it raised; of a conflict between
/// native rows, with the room between them that its constraints need, a
/// request of its own (`room`), as lowered.py's `_failed` raises it, said by
/// the gap statements of the rows' declarations, where given. A refusal in
/// the words of the lowering's failure carries what they were made from
/// (`LoweringRefusal`): the failure that they say, the request's limits
/// and the room that they asked for, as its request found it.
fn failed(
    found: failures::Failure,
    asked: &Failing<'_>,
    expanded: &Expanded,
    said: &Said<'_>,
) -> Refusal {
    // The diagram's text, read as `located` reads it, after a room found
    // at once, once, and kept, so that the room's report reads the words'
    // own text (`reported`); and the refusal in the words of `failure`, with
    // what they were made from, where they are its.
    let source: RefCell<Option<Vec<u8>>> = RefCell::new(None);
    let words = |failure: &failures::Failure,
                 room: Option<Asked<'_>>,
                 kept: &RefCell<Option<RoomFound>>| {
        match std::fs::read(std::path::Path::new(said.path)) {
            Ok(read) => *source.borrow_mut() = Some(read),
            Err(error) => return Refusal::from(os_unread(said.path, said.path, &error)),
        }
        let held = source.borrow();
        let text = held.as_deref().expect("the text, just read");
        let noted = asked.rows.and_then(|rows| {
            failure_words::with_near_child_pins(failure, expanded, rows, said.writer())
        });
        let failure = noted.as_ref().unwrap_or(failure);
        match failure_words::located_with(
            failure,
            expanded,
            text,
            said.name,
            said.writer(),
            asked.declared,
            room,
        ) {
            Ok(words) => refused(words, failure, kept.take(), asked.limits),
            Err(error) => raised(said.path.as_bytes(), error.class, error.words).into(),
        }
    };
    let none = RefCell::new(None);
    let (asking, request) = match room(&found, asked.first) {
        None => return words(&found, None, &none),
        // Refused where it is made, raised as it is to the step: the
        // refusal of the error that the conflict makes, not the lowering's,
        // metric.py's `Unwritable`, a subclass of LayoutError's.
        Some(Err(unwritable)) => return Refusal::raised_as("Unwritable", unwritable),
        Some(Ok(asking)) => asking,
    };
    // The room, as the words report it (`reported`), kept for the record,
    // so that the record says what the words do.
    let kept = RefCell::new(None);
    let keep = |found: RoomFound| {
        let found = reported(found, expanded, said, source.borrow().as_deref());
        *kept.borrow_mut() = Some(found.clone());
        found
    };
    if !(asked.first.widen && any_free(asked.first)) {
        // Found when the error's message first asks for it.
        let find = Box::new(|| keep(found_room(&request, asked.flags)));
        return words(&asking, Some(Asked { find }), &kept);
    }
    // Where the gaps may widen, found at once, and the conflict led by
    // what can't hold whatever the gaps, where the room says that no gaps
    // would do (`ConstraintError.whatever_the_gaps`); a work limit met
    // finding it raised in the conflict's place.
    match found_room(&request, asked.flags) {
        RoomFound::Limit(limit) => words(&limit, None, &none),
        RoomFound::Found(room) if room.gaps.is_none() && room.conflict.is_some() => {
            // A conflict that can be written, as a room's decoding refuses
            // another (`room_of_message`), which the Python's error would
            // refuse where it is made (`Unwritable`).
            let framed = room.framed;
            let failures::Failure::Constraint(error) = &asking else {
                unreachable!("a room is asked of a conflict alone");
            };
            let led = failures::ConstraintFailure {
                conflict: room.conflict.clone(),
                lead: if framed {
                    failures::Lead::Frames
                } else {
                    failures::Lead::Rows
                },
                ..error.clone()
            };
            // Its words ask for no room, as the error that the Python
            // raised in the conflict's place holds none.
            words(&failures::Failure::Constraint(led), None, &none)
        }
        found => {
            let find = Box::new(|| keep(found));
            words(&asking, Some(Asked { find }), &kept)
        }
    }
}

/// `found`, a conflict's room as its request found it, as the conflict's
/// words report it (failure_words.rs's `with_room`): where finding it met a
/// work limit whose words can't be said, as `located` raises of them (an
/// IndexError of an open pair of no items), why the room couldn't be found,
/// that error's class and its words, which `with_room` says then after the
/// conflict's words, as `ConstraintError.room` catches what its finding
/// raised; else as found. Of the diagram's `text` that the words read, which
/// they ask for the room after reading, so never read again: a diagram
/// renamed or changed while the room is found changes neither (Sol's
/// re-check of commit d5fa3c3a7); as found where no text is held. So the failure's
/// record says what its words say: the room that couldn't be found, of the
/// conflict, not the limit.
fn reported(
    found: RoomFound,
    expanded: &Expanded,
    said: &Said<'_>,
    text: Option<&[u8]>,
) -> RoomFound {
    let RoomFound::Limit(met) = found else {
        return found;
    };
    let Some(text) = text else {
        return RoomFound::Limit(met);
    };
    match failure_words::located(&met, expanded, text, said.name, said.writer()) {
        Ok(_) => RoomFound::Limit(met),
        Err(raised) => RoomFound::Unfound(format!("{}: {}", raised.class, raised.words)),
    }
}

/// The lowering's own refusal in `words`, made from `failure`, with what
/// they were made from: the failure, re-encoded, the request's `limits`,
/// and the room that the words asked for, `room`, as its request found it,
/// where finding it met a work limit that limit, which the words say in the
/// conflict's place, the failure still the conflict, as the Python's
/// ConstraintError was.
fn refused(
    words: String,
    failure: &failures::Failure,
    room: Option<RoomFound>,
    limits: Option<&LimitsMessage>,
) -> Refusal {
    let (failure, room) = match room {
        Some(RoomFound::Limit(limit)) => (
            messages::failure_message(failure),
            messages::failure_message(&limit)
                .ok()
                .map(|limit| RoomRecord::Limit(Box::new(limit))),
        ),
        Some(RoomFound::Found(room)) => (
            messages::failure_message(failure),
            messages::room_message(&room)
                .ok()
                .map(|room| RoomRecord::Found(Box::new(room))),
        ),
        Some(RoomFound::None) => (messages::failure_message(failure), Some(RoomRecord::None)),
        Some(RoomFound::Unfound(why)) => (
            messages::failure_message(failure),
            Some(RoomRecord::Unfound(why)),
        ),
        None => (messages::failure_message(failure), None),
    };
    Refusal {
        failure: Failure::Refused(words),
        lowering: Some(Box::new(LoweringRefusal {
            failure: failure.ok(),
            limits: limits.cloned(),
            room,
        })),
        class: "",
    }
}

/// Of a conflict that a request of the lowering of `first` raised, the
/// error that lowered.py's `_failed` raises in its place, and its room's
/// request: the conflict alone, as `ConstraintError.of` makes it, no
/// kind's, no notes, its default lead, with what the room's request reads
/// of the failure (`orders`, `crossings`); and the request of the room
/// between the native rows that its constraints need (`RoomRequest`), the
/// first request's, as messages.py writes it, its orders written again,
/// its crossings sorted. None where the step raises the failure as it is:
/// another failure, or a conflict of rows that aren't native, or one met
/// before the lowering made its constraints, which no crossings say. The
/// words of the LayoutError of a conflict that, asked anew of no kind,
/// can't be written (`Conflict::unwritable`), as `ConstraintError.of`
/// refuses it where it makes it (`Unwritable`), before any room's request:
/// one of a kind held, which its decoding took.
fn room(
    found: &failures::Failure,
    first: &RequestMessage,
) -> Option<Result<(failures::Failure, RoomRequestMessage), String>> {
    let failures::Failure::Constraint(error) = found else {
        return None;
    };
    let conflict = error.conflict.as_ref()?;
    let crossings = error.crossings.as_ref()?;
    first.placed.as_option()?.native_rows.as_option()?;
    if let Some(words) = conflict.unwritable() {
        return Some(Err(words));
    }
    // Its conflict, read of a message, written again as it was read: of no
    // factor past the digits that the encoding refuses, as the decoding
    // took none.
    let written = messages::conflict_message(conflict).ok()?;
    let request = RoomRequestMessage {
        request: MessageField::some(first.clone()),
        conflict: MessageField::some(written),
        orders: error.orders.iter().map(order_written).collect(),
        crossings: crossings.iter().map(crossing_written).collect(),
        ..Default::default()
    };
    let asking = failures::Failure::Constraint(failures::ConstraintFailure {
        held: None,
        conflict: Some(conflict.clone()),
        reason: String::new(),
        lead: failures::Lead::Conflict,
        notes: Vec::new(),
        orders: error.orders.clone(),
        crossings: Some(crossings.clone()),
    });
    Some(Ok((asking, request)))
}

/// An order written again of its fields alone, as graph_messages.py writes
/// the order that it reads (`order_message` of `order_of_message`).
fn order_written(order: &SpatialOrder) -> SpatialOrder {
    SpatialOrder {
        direction: order.direction,
        items: order.items.clone(),
        name: order.name.clone(),
        layers: order.layers.clone(),
        own: order.own,
        label: order.label.clone(),
        ..Default::default()
    }
}

/// A crossing as its message (messages.py's `_crossings_message`), of a
/// set that its order sorts already, `_crossing_key`'s, its fields' in
/// turn; its band of 64 bits, as read of a message.
fn crossing_written(
    crossing: &results::Crossing,
) -> lowering_rust_proto::ledare::lowering::Crossing {
    let band = &crossing.band;
    lowering_rust_proto::ledare::lowering::Crossing {
        owner: crossing.owner.clone(),
        layer: crossing.layer.clone(),
        band: MessageField::some(lowering_rust_proto::ledare::lowering::Band {
            statement: band.statement.clone(),
            row: band.row.clone(),
            y0: i64::try_from(band.y0).expect("a band read of a message, of 64 bits"),
            y1: i64::try_from(band.y1).expect("a band read of a message, of 64 bits"),
            frame: band.frame.clone(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Whether the first request's native rows let a lowering widen any gap,
/// between rows or between frames (rows.py's `any_free`): one stated at
/// least.
fn any_free(first: &RequestMessage) -> bool {
    let Some(rows) = first
        .placed
        .as_option()
        .and_then(|placed| placed.native_rows.as_option())
    else {
        return false;
    };
    rows.stated
        .iter()
        .chain(&rows.frame_gaps)
        .any(|g| matches!(g.gap, Some(gap::Gap::AtLeast(_))))
}

/// The room that the program finds of `request`, run with `flags`, the
/// lowering's limits that the program was given, as the Python's error
/// found it (lowered.py's `room_of`, `ConstraintError.room`): the room, or
/// none; the work limit that it met, a failure of its own; why it couldn't
/// be found, any other failure of its by its class and its text, or what
/// its run raised (`Stopped`), or a result of another kind than a room's,
/// a ProgramError (`_room`).
fn found_room(request: &RoomRequestMessage, flags: &[OsString]) -> RoomFound {
    let message = LoweringRequest {
        request: Some(lowering_request::Request::Room(Box::new(request.clone()))),
        ..Default::default()
    };
    let read = run(message, flags).and_then(|(_, outcome)| read(&outcome));
    match read {
        Err(stopped) => RoomFound::Unfound(stopped.unfound()),
        Ok(Read::Room(room)) => RoomFound::Found(room),
        Ok(Read::NoRoom) => RoomFound::None,
        Ok(Read::Failure(failure)) => match *failure {
            limit @ failures::Failure::WorkLimit { .. } => RoomFound::Limit(Box::new(limit)),
            other => RoomFound::Unfound(format!(
                "{}: {}",
                class_of(&other),
                failure_words::text(&other)
            )),
        },
        Ok(other) => RoomFound::Unfound(format!(
            "ProgramError: the room's request gave {}",
            other.kind()
        )),
    }
}

/// The class of the Python's error that the failure is (messages.py's
/// `error_of_message`).
fn class_of(failure: &failures::Failure) -> &'static str {
    use failures::{Failure as F, InvalidKind, RefusedKind};
    match failure {
        F::Constraint(_) => "ConstraintError",
        F::Unanchored(_) => "Unanchored",
        F::BoxDependent(_) => "BoxDependent",
        F::Unproven(_) => "Unproven",
        F::WorkLimit { .. } => "WorkLimit",
        F::Refused { kind, .. } => match kind {
            RefusedKind::Request => "LayoutError",
            RefusedKind::Geometry => "UnspecifiedGeometry",
            RefusedKind::Fault => "Fault",
        },
        F::Invalid { kind, .. } => match kind {
            InvalidKind::CellError => "CellError",
            InvalidKind::TechError => "TechError",
        },
    }
}

/// The snapshot that the first request of a lowering of `drawing` is built
/// of (`snapshot`), its rows `placed` as they stand and `given` as the
/// placement placed them: for a test that builds a lowering's request as
/// the drawing builds it.
pub fn snapshot_of<'a>(
    drawing: &'a Drawing,
    inputs: &'a Inputs,
    placed: &'a Placed,
    given: &'a Placed,
) -> Result<Snapshot<'a>, Failure> {
    snapshot(drawing, inputs, top(inputs)?, placed, given)
}

/// What the lowering's setup before its first request produces (`prepared_of`):
/// the checked graph, the rows as they stood before `state` (`given`), and the
/// rows as they stand after (`placed`), ready for `snapshot_of` and
/// `request::first`.
pub struct Prepared {
    pub graph: graph_rust_proto::ledare::routing::Graph,
    pub given: Placed,
    pub placed: Placed,
}

/// The setup `lowered` does on `drawing` before building its first request
/// (`prepare`), followed by `snapshot` (validated and discarded) and `withins`
/// in `lowered`'s exact order so error precedence matches `lowered`: for a
/// test that prepares a drawing as the drawing step does.
pub fn prepared_of(
    drawing: &mut Drawing,
    inputs: &Inputs,
    expanded: &Expanded,
    said: &Said<'_>,
) -> Result<Prepared, Refusal> {
    let module = top(inputs)?;
    let prepared = prepare(drawing, inputs, module, expanded, said)?;
    let _ = snapshot(drawing, inputs, module, &prepared.placed, &prepared.given)?;
    withins(&prepared.graph)?;
    Ok(prepared)
}

/// The statements of `expanded` stated on `drawing` (`state`), checking them
/// against `inputs` and placing the rows again where single cuts change: for a
/// test that states on a drawing as the drawing step does.
pub fn state_of(
    drawing: &mut Drawing,
    inputs: &Inputs,
    expanded: &Expanded,
) -> Result<(), Refusal> {
    state(drawing, inputs, top(inputs)?, expanded).map(|_| ())
}

/// The placement's result held on `drawing` (`placed`).
pub fn placed_of(drawing: &Drawing) -> Result<Placed, Failure> {
    placed(drawing)
}

/// The rows of `drawing` placed again at `gaps` and `apart` (`again`): for a
/// test that widens a drawing's rows after a first request's decision as
/// `lowered` does.
pub fn place_again_of(
    drawing: &Drawing,
    inputs: &Inputs,
    placed: &Placed,
    gaps: &[i64],
    apart: &[i64],
) -> Result<Placed, Failure> {
    again(drawing, inputs, top(inputs)?, placed, gaps, apart)
}

/// The drawing request built from `first`, `decision` and `moved`
/// (`drawing_request`, with `decision` decoded and written again through
/// `messages` as `read` does): for a test that replays a decision as `lowered`
/// does.
pub fn drawing_request_of(
    drawing: &Drawing,
    inputs: &Inputs,
    first: &RequestMessage,
    decision: &lowering_rust_proto::ledare::lowering::Decision,
    moved: &Placed,
) -> Result<DrawingRequest, Refusal> {
    let module = top(inputs)?;
    let decoded = messages::decision_of_message(decision).map_err(|words| {
        program_error(format!(
            "the lowering wrote a result that its messages refuse: {words}"
        ))
    })?;
    Ok(drawing_request(
        drawing,
        module,
        first,
        messages::decision_message(&decoded),
        moved,
    )?)
}

/// The room request that `lowered` builds for a failed first request's
/// `outcome` (`read` and `room`): `Ok(None)` only for a `Failure` that asks
/// for no room; `Err` with `Unwritable` where `room` refuses the conflict as
/// unwritable; and `Err` with `ProgramError` for any non-`Failure` outcome
/// (`"the first request gave ..."` for `Room`/`NoRoom` as `lowered` refuses
/// them, and `"room_request_of requires a Failure result"` for
/// `Drawn`/`Decision`, matching `failed_of`).
pub fn room_request_of(
    first: &RequestMessage,
    outcome: &Outcome,
) -> Result<Option<RoomRequestMessage>, Refusal> {
    let found = match read(outcome)? {
        Read::Failure(found) => found,
        Read::Drawn(_) | Read::Decision(_) => {
            return Err(
                program_error("room_request_of requires a Failure result".to_string()).into(),
            );
        }
        other => {
            return Err(program_error(format!("the first request gave {}", other.kind())).into());
        }
    };
    match room(&found, first) {
        None => Ok(None),
        Some(Err(unwritable)) => Err(Refusal::raised_as("Unwritable", unwritable)),
        Some(Ok((_, request))) => Ok(Some(request)),
    }
}

/// The refusal that `lowered` produces for a failed `outcome` of `first`
/// (`read` and `failed`, including pinned vs. free-gaps room handling and lead
/// selection): for a test that checks what the drawer says on a first request.
pub fn failed_of(
    first: &RequestMessage,
    outcome: &Outcome,
    declared: Option<&Declarations>,
    expanded: &Expanded,
    said: &Said<'_>,
    flags: &[OsString],
) -> Result<Refusal, Refusal> {
    let Read::Failure(found) = read(outcome)? else {
        return Err(program_error("failed_of requires a Failure result".to_string()).into());
    };
    let asked = Failing {
        first,
        limits: outcome.limits.as_option(),
        declared,
        rows: declared,
        flags,
    };
    Ok(failed(*found, &asked, expanded, said))
}

#[cfg(test)]
#[path = "lowering_tests.rs"]
mod tests;
