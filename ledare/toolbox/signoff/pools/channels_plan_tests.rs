// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! channels_plan.rs's tests, of the current mirror fed in its testbench,
//! its hooks given by hand, on gf180mcuD: the pool's entries, and its one
//! stage, a transient of the metered testbench that saves every device's
//! currents too.

use preparation_rust_proto::ledare::spec::{
    Preparation, PreparedInvocation, Simulated, WorkflowState,
};
use signoff_prepared::{Fault, Stage, last_stage, plan_stage};
use signoff_readings::{Class, Raised};
use spec_decode::stages::Stages;
use spec_fixtures::compile;

use super::{Channels, EXCEEDED, catalog};
use crate::em_plan::{CHANNEL_CURRENT, conditions, kept_channels};
use crate::layout_pool::{Catalog, Entry, Measure, Measuring, Pooled};
use crate::pools_testing::{Fixed, given};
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

/// The pool's planning of no stage before.
fn no_stages() -> Stages {
    // SAFETY: no results directory, so nothing to read.
    unsafe { Stages::new(Vec::new(), Vec::new(), Vec::new()) }.expect("no stages")
}

/// Replaces channels_test.py's `PartsTest.test_a_channels_deck_saves_each_devices_currents`,
/// of the pool: its one stage, each activity's transient of the metered
/// testbench, complete, which keeps every metered MOSFET's static drain
/// current, its channel current (`kept_channels`), as the compile program
/// saves it of every BSIM4 device (`.options savecurrents_bsim4`).
#[test]
fn its_stage_keeps_every_devices_channel_current() {
    let at = planned_at(1);
    let dut = mirror();
    let pool = Channels {
        hooks: Some(Box::new(Fixed::of(&["rest"], &["cycling"]))),
        dut: &dut,
    };
    let entries = Pooled::apart(catalog(pool.hooks.as_deref(), &at));
    let stage = plan_stage(
        &Catalog::new(&entries, &pool, ""),
        "channels",
        &[],
        None,
        &no_stages(),
        1,
        0,
    )
    .expect("the stage's plan");
    assert_eq!(
        stage.plan,
        Preparation {
            identity: "channels".to_string(),
            invocations: vec![PreparedInvocation {
                id: "bench/0".to_string(),
                complete: true,
                stages: 1,
                history: vec![Simulated {
                    stage: 0,
                    simulations: vec![0],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }
    );
    let [simulation] = stage.simulations.simulations.as_slice() else {
        panic!("one simulation: {:?}", stage.simulations.simulations);
    };
    assert_eq!(
        (simulation.invocation.as_str(), simulation.position),
        ("bench/0", 0)
    );
    let plan = simulation.simulation.as_option().expect("its simulation");
    assert!(matches!(
        plan.analyses.as_slice(),
        [compile::Analysis {
            kind: Some(compile::analysis::Kind::Tran(_)),
            ..
        }]
    ));
    let fixture = &stage.simulations.fixtures[simulation.fixture as usize];
    let testbench = fixture.testbench.as_option().expect("its testbench");
    assert_eq!(plan.kept, kept_channels(testbench));
    assert!(!plan.kept.is_empty());
    assert!(
        plan.kept
            .iter()
            .all(|kept| kept.quantity == CHANNEL_CURRENT && kept.device[0].starts_with("METERED"))
    );
    // Its last stage, which plans nothing more, passes; an open measurement
    // fails it, in the planner's words.
    let done = Stage {
        plan: stage.plan.clone(),
        ..Default::default()
    };
    assert_eq!(last_stage(&done, EXCEEDED), Ok(()));
    let open = Stage {
        plan: Preparation {
            invocations: vec![PreparedInvocation::default()],
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        last_stage(&open, EXCEEDED),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "the activities' channels exceeded their allocated stages"
        )))
    );
    // And so does one that plans a simulation.
    assert_eq!(
        last_stage(&stage, EXCEEDED),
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
