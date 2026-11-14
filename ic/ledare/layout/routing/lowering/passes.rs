//! The passes of a lowering, in Rust (proposals/lowering_in_rust.md, step
//! 6): passes.py's entries as far as the port goes. A first request
//! (`first`), a failed lowering's room (`room_of`) and the room that a
//! request needs (`needed_room`) each run their preamble, the checks of
//! the request that come before any pass (`_current`, `_unreserved`, the
//! rules built from the request's PDK descriptor, `stated_orders`,
//! `stated_alike`), and their first pass's start, in the Python's order:
//! its reading (reading's `read` and `rows_held`) and its assembly
//! (graph_footprints' `assembled`), whose `assembled` event they give to
//! their trace (`traces::Events`); they stop there, `Stopped::NotYet`,
//! where the discovery, which follows, isn't ported yet; a drawing request
//! (`drawing`) stops at its start. A failure on the way is the Python's,
//! as the program's result holds it (`Failure`); where the Python's
//! entries catch it, a room's request and a request's room, the result is
//! theirs, no room. An error that is none of the lowering's failures, the
//! Python's bare exception, is a bug's, a panic.

use exact::Ordered;
use failures::{ConstraintFailure, Failure, InvalidKind, Lead, RefusedKind};
use graph_footprints::assembled;
use graph_order::UNHELD;
use graph_rust_proto::ledare::routing::Graph;
use lowered_rows::Object;
use python_format::repr;
use request::{Drawing, Request, RoomRequest};
use results::{Decision, Drawn, Room};
use shapes::Shape;
use tech::Tech;
use traces::Events;

/// What an entry gives (lower.py's `_result`): what a request drew, its
/// decision, a room, or no room.
#[derive(Clone, Debug)]
pub enum Lowered {
    Drawn(Box<Drawn>),
    Decision(Box<Decision>),
    Room(Box<Room>),
    NoRoom,
}

/// Why an entry gave nothing: it failed, as the Python's raises, which the
/// program's result holds; or the port stops here, where what follows
/// isn't ported yet.
#[derive(Clone, Debug, PartialEq)]
pub enum Stopped {
    Failed(Box<Failure>),
    NotYet,
}

/// The lowering's refusal of a request, in its words (a `LayoutError`).
fn refused(text: String) -> Stopped {
    Stopped::Failed(Box::new(Failure::Refused {
        kind: RefusedKind::Request,
        text,
    }))
}

/// The failure of the rules' `error`: a `TechError`, which the result
/// holds; else Python's own error of the rules', a bug's.
fn rules_failed(error: tech::Error) -> Stopped {
    match error {
        tech::Error::Rules(text) => Stopped::Failed(Box::new(Failure::Invalid {
            kind: InvalidKind::TechError,
            text,
        })),
        // Python's ZeroDivisionError, OverflowError or IndexError.
        other => panic!("the rules' {other}"),
    }
}

/// What a pass's reading's `error` raises out of the entry: a refusal, the
/// graph's straight runs in a cycle (a ConstraintError, which the
/// lowering raises before it makes its constraints, so with no orders and
/// no crossings), or the rules' failure.
fn read_failed(error: reading::Error) -> Stopped {
    match error {
        reading::Error::Layout(text) => refused(text),
        reading::Error::RunCycle => {
            Stopped::Failed(Box::new(Failure::Constraint(ConstraintFailure {
                held: Some(conflicts::Held::RunCycle),
                conflict: None,
                reason: String::new(),
                lead: Lead::Conflict,
                notes: Vec::new(),
                orders: Vec::new(),
                crossings: None,
            })))
        }
        reading::Error::Rules(error) => rules_failed(error),
    }
}

/// What a room's pass gives of its reading's `error`: no room where the
/// Python's entry catches it, a LayoutError, the run cycle among them;
/// else the rules' failure, which it raises.
fn room_failed(error: reading::Error) -> Result<Lowered, Stopped> {
    match error {
        reading::Error::Layout(_) | reading::Error::RunCycle => Ok(Lowered::NoRoom),
        reading::Error::Rules(error) => Err(rules_failed(error)),
    }
}

/// Why a pass couldn't begin: its reading's error, or its assembly's.
enum Begun {
    Read(reading::Error),
    Assembled(graph_footprints::Error),
}

/// A ConstraintError that a pass raises before it makes its constraints'
/// solve, of `held` and the constraint's `reason`, or of a conflict, with
/// no orders and no crossings, its lead the default.
fn constraint_failed(
    held: Option<conflicts::Held>,
    reason: String,
    conflict: Option<conflicts::Conflict>,
) -> Stopped {
    Stopped::Failed(Box::new(Failure::Constraint(ConstraintFailure {
        held,
        conflict,
        reason,
        lead: Lead::Conflict,
        notes: Vec::new(),
        orders: Vec::new(),
        crossings: None,
    })))
}

/// What a pass's assembly's `error` raises out of the entry: a refusal, an
/// UnspecifiedGeometry, a ConstraintError, which the assembly raises
/// before its discovery, so with no orders and no crossings, or the rules'
/// failure. The assembly solves nothing, so no other failure of the
/// metric's.
fn assembly_failed(error: graph_footprints::Error) -> Stopped {
    match error {
        graph_footprints::Error::Layout(text) => refused(text),
        graph_footprints::Error::Geometry(text) => Stopped::Failed(Box::new(Failure::Refused {
            kind: RefusedKind::Geometry,
            text,
        })),
        graph_footprints::Error::Constraint(metric::Error::Constraint {
            held,
            reason,
            conflict,
        }) => constraint_failed(held, reason, conflict.map(|c| *c)),
        graph_footprints::Error::Constraint(other) => {
            panic!("the assembly, which solves nothing, failed as a solve does: {other:?}")
        }
        graph_footprints::Error::Rules(error) => rules_failed(error),
    }
}

/// What a pass's start's `error` raises out of the first request.
fn begun_failed(error: Begun) -> Stopped {
    match error {
        Begun::Read(error) => read_failed(error),
        Begun::Assembled(error) => assembly_failed(error),
    }
}

/// What a room's pass gives of its start's `error`: no room where the
/// Python's entry catches it, a LayoutError, a ConstraintError among them;
/// else the rules' failure, which it raises.
fn room_begun(error: Begun) -> Result<Lowered, Stopped> {
    match error {
        Begun::Read(error) => room_failed(error),
        Begun::Assembled(graph_footprints::Error::Rules(error)) => Err(rules_failed(error)),
        Begun::Assembled(error) => {
            // A LayoutError (a refusal, an UnspecifiedGeometry or a
            // ConstraintError), which the entry catches.
            let _failed = assembly_failed(error);
            Ok(Lowered::NoRoom)
        }
    }
}

/// The lowering's first request (`first`): refused where its pins and
/// objects are of the rows as they stood before a lowering placed them
/// again (`_current`), or it names a node, a segment or an object as the
/// lowering names its own (`_unreserved`); its rules built from its PDK
/// descriptor (`_rules`), its graph with the orders that the layout
/// states (`stated_orders`) and the gaps that the statements hold equal
/// (`stated_alike`); and its single-cut pass (`_lower_cut_choices`,
/// `_choices_of`, `_single_cut`), every via one cut and every gap free,
/// completing the graph's open orders, as far as its assembly, whose event
/// goes to `events`.
pub fn first(request: &Request, events: &mut dyn Events) -> Result<Lowered, Stopped> {
    let objects = request.objects.clone().unwrap_or_default();
    current(request, &request.pins, &objects).map_err(refused)?;
    unreserved(&request.graph, &objects).map_err(refused)?;
    let tech = rules(request)?;
    let (stated, _used) = open_orders::stated_orders(request, &request.graph, &objects);
    let _alike = least_gaps::stated_alike(request.placed.native_rows.as_ref(), &request.stated)
        .map_err(refused)?;
    begun(
        request,
        &stated,
        &request.pins,
        request.objects.as_ref(),
        &tech,
        true,
        events,
    )
    .map_err(begun_failed)?;
    Err(Stopped::NotYet)
}

/// The lowering's drawing request (`drawing`), which isn't ported yet: its
/// preamble places the pins and objects again with the rows
/// (`row_places.moved_again`), which step 7 brings.
pub fn drawing(_request: &Drawing) -> Result<Lowered, Stopped> {
    Err(Stopped::NotYet)
}

/// The room between the native rows that a failed lowering's conflict
/// needs (`room_of`): none where the rows aren't native; refused where its
/// request names what the lowering names its own (`_unreserved`) or a gap
/// that no two adjacent rows are (`stated_alike`); and the single-cut
/// pass that builds again the constraints that the room reads
/// (`_room_made`, `_single_room`), completing, as far as its assembly,
/// whose event goes to `events`, and whose refusal, or its reading's,
/// gives no room: the pass, refused, builds again with the stated orders
/// held on their own (`held_orders`), which reads and assembles the same
/// request and is refused alike, before any event.
pub fn room_of(room: &RoomRequest, events: &mut dyn Events) -> Result<Lowered, Stopped> {
    let request = &room.request;
    if request.placed.native_rows.is_none() {
        return Ok(Lowered::NoRoom);
    }
    let objects = request.objects.clone().unwrap_or_default();
    unreserved(&request.graph, &objects).map_err(refused)?;
    let tech = rules(request)?;
    let _alike = least_gaps::stated_alike(request.placed.native_rows.as_ref(), &request.stated)
        .map_err(refused)?;
    let (stated, _) = open_orders::stated_orders(request, &request.graph, &objects);
    if let Err(error) = begun(
        request,
        &stated,
        &request.pins,
        request.objects.as_ref(),
        &tech,
        true,
        events,
    ) {
        return room_begun(error);
    }
    Err(Stopped::NotYet)
}

/// The least gaps between the native rows of `request` at which the
/// constraints that lowering its graph there would state hold
/// (`needed_room`): its rules (`_rules`), the gaps that the statements
/// hold equal (`stated_alike`), and the constraints built as the decide
/// pass's discovery finds the crossings (`_built`,
/// `_discovery_crossings`), whose single-cut pass, which completes
/// nothing, goes as far as its assembly, whose event goes to `events`, and
/// whose refusal, or its reading's, gives no room.
pub fn needed_room(request: &Request, events: &mut dyn Events) -> Result<Lowered, Stopped> {
    let tech = rules(request)?;
    let _alike = least_gaps::stated_alike(request.placed.native_rows.as_ref(), &request.stated)
        .map_err(refused)?;
    if let Err(error) = begun(
        request,
        &request.graph,
        &request.pins,
        request.objects.as_ref(),
        &tech,
        false,
        events,
    ) {
        return room_begun(error);
    }
    Err(Stopped::NotYet)
}

/// The rules that `request` reads (`_rules`): a `Tech` of its own, built
/// from its PDK descriptor, never its caller's; the rules' failure where
/// the descriptor has none.
fn rules(request: &Request) -> Result<Tech, Stopped> {
    Tech::new(request.rules.clone()).map_err(rules_failed)
}

/// What a single-cut pass makes of `graph` on `request` as it begins
/// (`assembly.lower`'s `reading.read`, `reading.rows_held` and
/// `graph_footprints.assembled`), every gap free and every via one cut, no
/// choice and no clusters, completing the graph's open orders where
/// `completing`: its `assembled` event, given to `events`, on which its
/// discovery, not ported yet, builds.
fn begun(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    tech: &Tech,
    completing: bool,
    events: &mut dyn Events,
) -> Result<(), Begun> {
    let mut read = reading::read(request, graph, pins, objects, tech).map_err(Begun::Read)?;
    // The rows as held, of the graph as read, as the Python's `rows_held`
    // reads `read.graph`, every gap free.
    let held =
        reading::rows_held(request, &read.graph, pins, &read.objects, true).map_err(Begun::Read)?;
    let found = assembled(
        &mut read,
        &held,
        pins,
        &[],
        None,
        completing,
        metric::Native,
    )
    .map_err(Begun::Assembled)?;
    events.event(traces::assembled(
        &found.footprints,
        &found.constraints,
        &found.pinned,
    ));
    Ok(())
}

/// Refuse pins and objects of the layout's native rows as they stood
/// before a lowering placed them again, wider (`_current`): what was drawn
/// on them would stand where the rows aren't. The first by the pins, then
/// the objects.
fn current(
    request: &Request,
    pins: &Ordered<String, Shape>,
    objects: &Ordered<String, Object>,
) -> Result<(), String> {
    let Some(native) = &request.placed.native_rows else {
        return Ok(());
    };
    let stale_pin = pins
        .iter()
        .find(|(n, shape)| native.pins.get(n.as_str()).is_some_and(|s| s != *shape))
        .map(|(n, _)| n);
    let stale_object = || {
        objects
            .iter()
            .find(|(n, o)| {
                native
                    .objects
                    .get(n.as_str())
                    .is_some_and(|own| own.rect != o.rect)
            })
            .map(|(n, _)| n)
    };
    match stale_pin.or_else(stale_object) {
        Some(stale) => Err(format!(
            "{}: {stale} is where a native row stood before a lowering placed the rows again, \
             wider: take the pins and objects from layout.native_rows, as the rows stand now",
            request.circuit.name
        )),
        None => Ok(()),
    }
}

/// Refuse a node, a segment or an object named `UNHELD`, the lowering's
/// own name for the shapes drawn before the routing that no object holds
/// (`_unreserved`): the owners of shapes, of lacks and of the cuts that an
/// array holds apart are names, one namespace with it. The nodes first,
/// then the segments, then the objects.
fn unreserved(graph: &Graph, objects: &Ordered<String, Object>) -> Result<(), String> {
    let reserved = |kind: &str| {
        format!(
            "{kind} {}: the name is the lowering's own, for the shapes drawn before the routing \
             that no object holds; name it otherwise",
            repr(UNHELD)
        )
    };
    if graph.nodes.iter().any(|n| proofs::name(n) == UNHELD) {
        return Err(reserved("node"));
    }
    if graph.segments.iter().any(|s| s.name == UNHELD) {
        return Err(reserved("segment"));
    }
    if objects.iter().any(|(n, _)| n == UNHELD) {
        return Err(reserved("object"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "passes_tests.rs"]
mod tests;
