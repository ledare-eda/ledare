//! The passes of a lowering, in Rust (proposals/lowering_in_rust.md, steps
//! 6 and 7): passes.py's entries as far as the port goes. A first request
//! (`first`), a failed lowering's room (`room_of`) and the room that a
//! request needs (`needed_room`) each run their preamble, the checks of
//! the request that come before any pass (`_current`, `_unreserved`, the
//! rules built from the request's PDK descriptor, `stated_orders`,
//! `stated_alike`), and their single-cut pass in the Python's order
//! (`assembly::lower`): its reading, its assembly, its discovery and its
//! solve, whose events, and each metric's, go to their trace
//! (`traces::Recorder`); they stop there, `Stopped::NotYet`, where the
//! fills, which follow, aren't ported yet, and a room after its builds; a
//! drawing request (`drawing`) stops at its start. A failure on the way is
//! the Python's, as the program's result holds it (`Failure`); where the
//! Python's entries catch it, a room's request and a request's room, the
//! result is theirs, no room. An error that is none of the lowering's
//! failures, the Python's bare exception, is a bug's, a panic.

use std::collections::BTreeSet;

use assembly::{Built, How};
use exact::Ordered;
use failures::{ConstraintFailure, Failure, InvalidKind, Lead, RefusedKind};
use graph_order::UNHELD;
use graph_rust_proto::ledare::routing::Graph;
use lowered_rows::Object;
use open_orders::held_as_drawn;
use python_format::repr;
use request::{Drawing, Request, RoomRequest};
use results::{Crossing, Decision, Drawn, Room};
use shapes::Shape;
use tech::Tech;
use traces::{Events, Recorder};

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

/// What a lowering's `error` raises out of the entry, as the program's
/// result holds it: a refusal, an UnspecifiedGeometry, a ConstraintError
/// with the orders and the crossings that the lowering gave it, the
/// metric's other failures (an Unanchored, a BoxDependent, a work limit or
/// the budget run out, a fault), or the rules'; or where the port stops.
fn failed(error: assembly::Error) -> Stopped {
    let failure = match error {
        assembly::Error::Layout(text) => Failure::Refused {
            kind: RefusedKind::Request,
            text,
        },
        assembly::Error::Geometry(text) => Failure::Refused {
            kind: RefusedKind::Geometry,
            text,
        },
        assembly::Error::Constraint {
            error:
                metric::Error::Constraint {
                    held,
                    reason,
                    conflict,
                },
            orders,
            crossings,
        } => Failure::Constraint(ConstraintFailure {
            held,
            conflict: conflict.map(|c| *c),
            reason,
            lead: Lead::Conflict,
            notes: Vec::new(),
            orders,
            crossings,
        }),
        assembly::Error::Constraint { error, .. } | assembly::Error::Metric(error) => match error {
            metric::Error::Unanchored(names) => Failure::Unanchored(names),
            metric::Error::BoxDependent(names) => Failure::BoxDependent(names),
            metric::Error::WorkLimit(text) => Failure::WorkLimit {
                text,
                out_of_budget: false,
            },
            error @ metric::Error::OutOfBudget => Failure::WorkLimit {
                text: error.message().expect("the budget's words"),
                out_of_budget: true,
            },
            metric::Error::Fault(text) => Failure::Refused {
                kind: RefusedKind::Fault,
                text,
            },
            metric::Error::Refused(text) => Failure::Refused {
                kind: RefusedKind::Request,
                text,
            },
            metric::Error::Constraint { .. } => unreachable!("a ConstraintError, matched above"),
        },
        assembly::Error::Rules(error) => return rules_failed(error),
        assembly::Error::NotYet => return Stopped::NotYet,
    };
    Stopped::Failed(Box::new(failure))
}

/// What a room's build gives of a lowering's `error` (`except WorkLimit:
/// raise; except LayoutError: return None`): a work limit, the budget run
/// out among them, raised, as the rules' failure is, and where the port
/// stops, it stops; any other error is a LayoutError, which gives none
/// (`None`).
fn room_failed(error: assembly::Error) -> Result<(), Stopped> {
    match error {
        error @ (assembly::Error::Metric(
            metric::Error::WorkLimit(_) | metric::Error::OutOfBudget,
        )
        | assembly::Error::Rules(_)
        | assembly::Error::NotYet) => Err(failed(error)),
        _ => Ok(()),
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
/// completing the graph's open orders, as far as its solve, whose events go
/// to `events`; the fills, which follow, aren't ported yet.
pub fn first(request: &Request, events: &mut dyn Events) -> Result<Lowered, Stopped> {
    let objects = request.objects.clone().unwrap_or_default();
    current(request, &request.pins, &objects).map_err(refused)?;
    unreserved(&request.graph, &objects).map_err(refused)?;
    let tech = rules(request)?;
    let (stated, _used) = open_orders::stated_orders(request, &request.graph, &objects);
    let alike = least_gaps::stated_alike(request.placed.native_rows.as_ref(), &request.stated)
        .map_err(refused)?;
    let recorder = Recorder::new(metric::Native, events);
    single_cut(
        request,
        &stated,
        &request.pins,
        request.objects.as_ref(),
        &alike,
        true,
        &tech,
        &recorder,
    )
    .map_err(failed)?;
    // The fills, the proof and what the single-cut pass found next
    // (`_choices_of`): step 7's second part.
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
/// pass's constraints built again (`_room_made`, `_single_room`), twice:
/// through its completion, to find how its solve holds the stated orders,
/// then with them stated as the draw pass holds them, each build's events
/// going to `events`. None where they couldn't be built, or pin no row; the
/// room of frames side by side that the failed lowering stated orders on
/// (`_built`), and the room itself (`reported`), aren't ported yet.
pub fn room_of(room: &RoomRequest, events: &mut dyn Events) -> Result<Lowered, Stopped> {
    let request = &room.request;
    let Some(native) = &request.placed.native_rows else {
        return Ok(Lowered::NoRoom);
    };
    let objects = request.objects.clone().unwrap_or_default();
    unreserved(&request.graph, &objects).map_err(refused)?;
    let tech = rules(request)?;
    let alike = least_gaps::stated_alike(Some(native), &request.stated).map_err(refused)?;
    let (stated, _) = open_orders::stated_orders(request, &request.graph, &objects);
    let recorder = Recorder::new(metric::Native, events);
    let Some(built) = single_room(
        request,
        &stated,
        &request.pins,
        request.objects.as_ref(),
        &alike,
        &room.crossings,
        &tech,
        &recorder,
    )?
    else {
        return Ok(Lowered::NoRoom);
    };
    if built.constraints.pinned.is_empty() {
        return Ok(Lowered::NoRoom);
    }
    // The room of frames side by side that counts the orders that the
    // failed lowering stated (`_built`), and the room (`reported`): step
    // 7's second part.
    Err(Stopped::NotYet)
}

/// The single-cut pass's constraints, which the room that a failed
/// lowering reports reads, built again (`_single_room`), with `crossings`,
/// the shapes that the failed lowering's discovery found to cross a
/// matched band: first through its completion, to find the orders by which
/// its solve holds those that the layout states (`Opened.held`), each as
/// the draw pass holds it (`held_as_drawn`), or each stated order on its
/// own where the completion itself fails (`held_orders`); then with those
/// stated before its completion, which it doesn't reach. None where they
/// couldn't be made.
#[allow(clippy::too_many_arguments)]
fn single_room<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    alike: &[Vec<usize>],
    crossings: &BTreeSet<Crossing>,
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<Option<Built<Recorder<'e>>>, Stopped> {
    let mut how = How {
        build_only: true,
        dry: true,
        crossings: Some(crossings),
        free_gaps: true,
        alike,
        completing: true,
        ..How::default()
    };
    let holding = match lowered(request, graph, pins, objects, &how, tech, recorder) {
        Ok(assembly::Lowered::Built(found)) => held_as_drawn(&found.held),
        Ok(assembly::Lowered::Solved(_)) => unreachable!("a single-cut pass that builds only"),
        Err(error) => {
            room_failed(error)?;
            open_orders::held_orders(request, graph, true)
        }
    };
    how.holding = Some(&holding);
    match lowered(request, graph, pins, objects, &how, tech, recorder) {
        Ok(assembly::Lowered::Built(built)) => Ok(Some(*built)),
        Ok(assembly::Lowered::Solved(_)) => unreachable!("a single-cut pass that builds only"),
        Err(error) => room_failed(error).map(|()| None),
    }
}

/// The least gaps between the native rows of `request` at which the
/// constraints that lowering its graph there would state hold
/// (`needed_room`): its rules (`_rules`), the gaps that the statements
/// hold equal (`stated_alike`), and the constraints built as the decide
/// pass's discovery finds the crossings (`_built`,
/// `_discovery_crossings`), whose single-cut pass, which completes
/// nothing, goes as far as its solve, whose events go to `events`; none
/// where it fails but with a ConstraintError that carries its crossings,
/// whose build, and the fills, aren't ported yet.
pub fn needed_room(request: &Request, events: &mut dyn Events) -> Result<Lowered, Stopped> {
    let tech = rules(request)?;
    let alike = least_gaps::stated_alike(request.placed.native_rows.as_ref(), &request.stated)
        .map_err(refused)?;
    let recorder = Recorder::new(metric::Native, events);
    match single_cut(
        request,
        &request.graph,
        &request.pins,
        request.objects.as_ref(),
        &alike,
        false,
        &tech,
        &recorder,
    ) {
        // The fills that follow, and the build with the crossings that the
        // failure found (`_build`): step 7's second part.
        Ok(_)
        | Err(assembly::Error::Constraint {
            crossings: Some(_), ..
        }) => Err(Stopped::NotYet),
        Err(error) => room_failed(error).map(|()| Lowered::NoRoom),
    }
}

/// The rules that `request` reads (`_rules`): a `Tech` of its own, built
/// from its PDK descriptor, never its caller's; the rules' failure where
/// the descriptor has none.
fn rules(request: &Request) -> Result<Tech, Stopped> {
    Tech::new(request.rules.clone()).map_err(rules_failed)
}

/// One lowering of `graph` on `request` (`assembly.lower`) as `how` asks,
/// its Constraints' solves and its events recorded by `recorder`.
fn lowered<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    how: &How<'_>,
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<assembly::Lowered<Recorder<'e>>, assembly::Error> {
    assembly::lower(
        request,
        graph,
        pins,
        objects,
        how,
        tech,
        recorder.clone(),
        &|event| recorder.event(event),
    )
}

/// The single-cut pass (`_single_cut`): `assembly.lower` with every via
/// one cut and every gap free (`dry`), completing the graph's open orders
/// where `completing`, as far as its solve.
#[allow(clippy::too_many_arguments)]
fn single_cut<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    alike: &[Vec<usize>],
    completing: bool,
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<assembly::Lowered<Recorder<'e>>, assembly::Error> {
    let how = How {
        dry: true,
        free_gaps: true,
        alike,
        completing,
        ..How::default()
    };
    lowered(request, graph, pins, objects, &how, tech, recorder)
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
