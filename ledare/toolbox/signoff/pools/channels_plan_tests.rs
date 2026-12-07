// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! channels_plan.rs's tests, of the current mirror fed in its testbench,
//! its hooks given by hand, on gf180mcuD: the pool's entries, and its one
//! stage, a transient of the metered testbench that saves every device's
//! currents too.

use preparation_rust_proto::ledare::spec::{
    Preparation, PreparedInvocation, PreparedSession, WorkflowState,
};
use signoff_prepared::{Fault, last_stage, plan_stage};
use signoff_readings::{Class, Raised};
use spec_decode::results::Results;

use super::{Channels, EXCEEDED, catalog};
use crate::em_plan::conditions;
use crate::layout_pool::{Catalog, Entry, Measure, Measuring, Pooled};
use crate::pools_testing::{Fixed, Scratch, given};
use crate::testing::mirror;

/// The first `most` conditions of the mirror's use.
fn planned_at(most: usize) -> Vec<signoff_readings::Condition> {
    let given = given(Some(most));
    let hooks = Fixed::of(&["rest"], &[]);
    conditions(&given, Some(&hooks), || given.tech()).expect("the conditions")
}

/// Replaces channels.py's `catalog`'s cases of channels_test.py: a bench at
/// each condition, of each activity, numbered across them; none without an
/// activity or a spec.
#[test]
fn a_bench_of_the_activities_at_each_condition() {
    let at = planned_at(2);
    let hooks = Fixed::of(&["rest"], &["cycling", "rising"]);
    let entry = |k: usize, c: usize, name: &str| Entry {
        id: format!("bench/{k}"),
        condition: at[c].clone(),
        measure: Measure::Channels(name.to_string()),
    };
    assert_eq!(
        catalog(Some(&hooks), &at),
        [
            entry(0, 0, "cycling"),
            entry(1, 0, "rising"),
            entry(2, 1, "cycling"),
            entry(3, 1, "rising"),
        ]
    );
    assert_eq!(catalog(Some(&Fixed::of(&["rest"], &[])), &at), []);
    assert_eq!(catalog(None, &at), []);
}

// Left out of the build until step 6's readers read each stage's index, which rewrites it.
#[cfg(any())]
/// Replaces channels_test.py's `PartsTest.test_a_channels_deck_saves_each_devices_currents`,
/// of the pool: its one stage, each activity's transient of the metered
/// testbench, complete, whose deck saves every BSIM4 device's currents
/// (`.options savecurrents_bsim4` before its control section).
#[test]
fn its_stage_saves_every_devices_currents() {
    let at = planned_at(1);
    let dut = mirror();
    let pool = Channels {
        hooks: Some(Box::new(Fixed::of(&["rest"], &["cycling"]))),
        dut: &dut,
    };
    let entries = Pooled::apart(catalog(pool.hooks.as_deref(), &at));
    let given = given(Some(1));
    let scratch = Scratch::new("channels_stage");
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut results = unsafe { Results::new(Vec::new(), Vec::new(), &[]) };
    let stage = plan_stage(
        &Catalog::new(&entries, &pool, ""),
        "channels",
        &[],
        None,
        &mut results,
        &given.cells,
        1,
        0,
    )
    .expect("the stage's plan");
    let plan = stage.plan;
    let digest = plan.invocations[0].sessions[0].digest.clone();
    assert_eq!(
        plan,
        Preparation {
            identity: "channels".to_string(),
            invocations: vec![PreparedInvocation {
                id: "bench/0".to_string(),
                complete: true,
                sessions: vec![PreparedSession {
                    digest: digest.clone(),
                    commands: vec![
                        "option reltol=1e-3\noption method=trap\noption sparse\n\
                         tran 1e-11 2e-08 9.98e-09 1e-11\noption klu"
                            .to_string()
                    ],
                    plot_prefixes: vec!["transient analysis".to_string()],
                    read_back: "show".to_string(),
                    mosfets: 2,
                    ..Default::default()
                }],
                stages: 1,
                ..Default::default()
            }],
            ..Default::default()
        }
    );
    assert_eq!(stage.requests.keys().collect::<Vec<_>>(), [&digest]);
    let deck = String::from_utf8_lossy(&stage.requests[&digest]);
    assert!(deck.contains("\n.options savecurrents_bsim4\n.control\n"));
    assert_eq!(deck.matches("savecurrents_bsim4").count(), 1);
    // Its last stage, which plans nothing more, passes; an open measurement
    // fails it, in the planner's words.
    let empty = scratch.0.join("empty");
    std::fs::create_dir_all(&empty).expect("a directory");
    assert_eq!(last_stage(&plan, &empty, EXCEEDED), Ok(()));
    let open = Preparation {
        invocations: vec![PreparedInvocation::default()],
        ..Default::default()
    };
    assert_eq!(
        last_stage(&open, &empty, EXCEEDED),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "the activities' channels exceeded their allocated stages"
        )))
    );
}

/// Its measurements refuse an entry of another kind, and an advance, which
/// a measurement of one stage never takes.
#[test]
fn an_entry_of_another_kind_is_refused() {
    let at = planned_at(1);
    let dut = mirror();
    let pool = Channels {
        hooks: Some(Box::new(Fixed::of(&["rest"], &["cycling"]))),
        dut: &dut,
    };
    let entry = Entry {
        id: "bench/0".to_string(),
        condition: at[0].clone(),
        measure: Measure::Terminals("rest".to_string()),
    };
    assert_eq!(
        pool.prepare(&entry),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "bench/0: the channels' pool measures channels alone"
        )))
    );
    assert_eq!(
        pool.advance(&entry, &WorkflowState::default(), Vec::new()),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "bench/0: unfinished measurement without advance"
        )))
    );
}
