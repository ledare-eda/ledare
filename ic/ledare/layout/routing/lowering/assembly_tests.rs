//! One lowering's discovery and solve as far as step 7a ports them: the
//! single-cut pass of the reading's request (`request_testing::rich`)
//! solved and settled, its choices replaced by their options; the room's
//! builds of it, through its completion and with the orders that it holds
//! stated before it; and what a ConstraintError carries, raised before the
//! discovery and after it. Each pass's events as the passes' tests hold
//! them to the Python's (passes_tests.rs); here what a caller reads of it.

#[path = "request_testing.rs"]
mod request_testing;

use request_testing::graph::segment::Direction::{RIGHT, UP};
use request_testing::{junction, request, rich, segment};

use super::*;

/// `how` of the reading's request without its order, on sky130A, edited
/// by `edit`, and its events.
fn lowered(
    how: How<'_>,
    edit: impl Fn(&mut lowering_rust_proto::ledare::lowering::Request),
) -> (Result<Lowered<metric::Native>, Error>, Vec<trace::Event>) {
    let mut m = rich("sky130A");
    m.graph.get_or_insert_default().orders.clear();
    edit(&mut m);
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("the rules");
    let events = std::cell::RefCell::new(Vec::new());
    let found = lower(
        &req,
        &req.graph,
        &req.pins,
        req.objects.as_ref(),
        &how,
        &tech,
        metric::Native,
        &|e| events.borrow_mut().push(e),
    );
    (found, events.into_inner())
}

fn kinds(events: &[trace::Event]) -> Vec<&'static str> {
    use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;
    events
        .iter()
        .map(|e| match &e.kind {
            Some(Kind::Assembled(_)) => "assembled",
            Some(Kind::Discovered(_)) => "discovered",
            _ => "other",
        })
        .collect()
}

#[test]
fn the_single_cut_pass_solves_and_settles() {
    let alike: Vec<Vec<usize>> = Vec::new();
    let how = How {
        dry: true,
        free_gaps: true,
        alike: &alike,
        completing: true,
        ..How::default()
    };
    let (found, events) = lowered(how, |_| {});
    let Ok(Lowered::Solved(pass)) = found else {
        panic!("a solved pass");
    };
    // Its events: its assembly's and its discovery's, then nothing of its
    // own, as the passes' trace them, but its metrics'.
    assert_eq!(kinds(&events)[..2], ["assembled", "discovered"]);
    // Settled: no choice left, its coordinates a value of each variable but
    // the choices' binaries.
    assert!(pass.constraints.choices.is_empty());
    let named: BTreeSet<&str> = pass
        .solved
        .coordinates
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    assert!(
        named
            .iter()
            .all(|n| pass.constraints.variables.contains(*n))
    );
    assert!(pass.solved.chosen.is_empty());
}

#[test]
fn the_rooms_builds_give_their_constraints() {
    let alike: Vec<Vec<usize>> = Vec::new();
    let none = BTreeSet::new();
    let finding = How {
        build_only: true,
        dry: true,
        crossings: Some(&none),
        free_gaps: true,
        alike: &alike,
        completing: true,
        ..How::default()
    };
    // Through its completion: its discovery's event, then Built with how
    // its solve holds the stated orders, none here.
    let (found, events) = lowered(finding, |_| {});
    let Ok(Lowered::Built(built)) = found else {
        panic!("built");
    };
    assert_eq!(kinds(&events), ["assembled", "discovered"]);
    assert_eq!(built.added, built.constraints.added().len());
    assert!(built.held.is_empty() && built.crossed.is_empty());
    // With the orders that it holds stated: Built before its discovery.
    let holding: Vec<SpatialOrder> = Vec::new();
    let held = How {
        holding: Some(&holding),
        ..finding
    };
    let (found, events) = lowered(held, |_| {});
    assert!(matches!(found, Ok(Lowered::Built(_))));
    assert_eq!(kinds(&events), ["assembled"]);
}

#[test]
fn a_constraint_error_carries_what_the_rooms_request_reads_after_the_discovery() {
    let alike: Vec<Vec<usize>> = Vec::new();
    let how = How {
        dry: true,
        free_gaps: true,
        alike: &alike,
        completing: true,
        ..How::default()
    };
    // Straight runs in a cycle, which the reading refuses before any
    // constraint: no crossings.
    let (found, events) = lowered(how, |m| {
        let g = m.graph.get_or_insert_default();
        g.nodes.push(junction("p", "m2", false));
        g.nodes.push(junction("q", "m2", false));
        g.segments.push(segment("h", "m2", "u", "p", UP, 0, false));
        g.segments
            .push(segment("y1", "m2", "p", "q", RIGHT, 0, false));
        g.segments
            .push(segment("y2", "m2", "q", "p", RIGHT, 0, false));
    });
    assert!(events.is_empty());
    let Err(Error::Constraint {
        orders, crossings, ..
    }) = found
    else {
        panic!("a ConstraintError");
    };
    assert!(orders.is_empty() && crossings.is_none());
}
