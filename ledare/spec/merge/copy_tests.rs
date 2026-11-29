// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a round that only copies writes, and which arguments it reads.
//! copy_test.py holds the tool to the bytes that the planner writes.

use super::*;

use preparation_proto::ledare::spec::{CombinedSession, PreparedInvocation, WorkflowState};

fn invocation(id: &str, complete: bool) -> PreparedInvocation {
    PreparedInvocation {
        id: id.to_string(),
        complete,
        ..Default::default()
    }
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

fn os(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

#[test]
fn a_plan_with_an_unfinished_invocation_is_planned_again() {
    let previous = Preparation {
        invocations: vec![invocation("a", true), invocation("b", false)],
        ..Default::default()
    };
    assert_eq!(copied(&previous), None);
}

#[test]
fn a_finished_plan_is_copied_in_the_planners_order() {
    let mut stated = invocation("test/10/0", true);
    stated.state = Some(WorkflowState::default());
    stated.stages = 2;
    let session = CombinedSession {
        digest: "e".repeat(64),
        members: strings(&["b", "a"]),
        ..Default::default()
    };
    let previous = Preparation {
        identity: "block/gf180mcuD/schematic".to_string(),
        invocations: vec![invocation("test/2/0", true), stated.clone()],
        seen_requests: strings(&["c", "a", "c"]),
        seen_mismatch_requests: strings(&["d"]),
        combined: vec![session.clone()],
    };
    let plan = copied(&previous).unwrap();
    assert_eq!(plan.identity, previous.identity);
    // By their ids, as strings: "test/10/0" before "test/2/0".
    assert_eq!(plan.invocations, vec![stated, invocation("test/2/0", true)]);
    assert_eq!(plan.seen_requests, strings(&["a", "c"]));
    assert_eq!(plan.seen_mismatch_requests, strings(&["d"]));
    // The sessions' members as they are, in their sessions' order.
    assert_eq!(plan.combined, vec![session]);
}

#[test]
fn a_plan_of_nothing_is_copied() {
    let previous = Preparation {
        identity: "empty".to_string(),
        ..Default::default()
    };
    assert_eq!(copied(&previous), Some(previous));
}

#[test]
fn a_round_is_read_from_the_flags_with_their_values() {
    let arguments = os(&[
        "plan",
        "--simulation-plan-out=out/plan.binpb",
        "--simulation-previous=out/stage_0.binpb",
        "--simulation-results=out/results_0",
        "--simulation-requests-out=out/requests",
        "--simulation-final",
    ]);
    assert_eq!(
        round(&arguments),
        Some(Round {
            previous: PathBuf::from("out/stage_0.binpb"),
            plan: PathBuf::from("out/plan.binpb"),
            requests: PathBuf::from("out/requests"),
        })
    );
}

#[test]
fn the_planner_reads_a_round_that_isnt_given_so() {
    let outputs = [
        "--simulation-plan-out=plan.binpb",
        "--simulation-requests-out=requests",
    ];
    for unread in [
        // The first round.
        vec![],
        // A flag apart from its value, or empty.
        vec!["--simulation-previous", "stage_0.binpb"],
        vec!["--simulation-previous="],
        // A flag twice.
        vec![
            "--simulation-previous=stage_0.binpb",
            "--simulation-previous=stage_1.binpb",
        ],
    ] {
        let arguments = os(&[unread.as_slice(), &outputs].concat());
        assert_eq!(round(&arguments), None, "{unread:?}");
    }
    assert_eq!(round(&os(&["--simulation-previous=stage_0.binpb"])), None);
}
