// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! em_plan.rs's tests, of the current mirror fed in its testbench, its
//! hooks given by hand (pools_testing.rs's `Fixed`), on gf180mcuD with its
//! pool's answers: the pool's entries, the conditions that it plans at, its
//! first stage's plan and requests, a DC state's stages after it, its
//! catalog of the stages', its state's bytes, which are the Python's, and
//! each refusal by its words.

use std::collections::BTreeMap;

use buffa::{Message, MessageField, MessageName};
use dc_terminals_rust_proto::ledare::DcTerminalsState;
use dc_terminals_rust_proto::ledare::dc_terminals_state::{TerminalCurrents, TerminalVolts};
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use preparation_rust_proto::ledare::spec::{
    Preparation, PreparedInvocation, PreparedSession, WorkflowState,
};
use sha2::{Digest, Sha256};
use signoff_measure::extract::Analysis;
use signoff_measure::hooks::{condition_proto, conditions_of};
use signoff_measure::transform::held_devices;
use signoff_prepared::{
    Cells, Fault, Measurement, Next, Simulation, Stage, Start, last_stage, plan_stage,
};
use signoff_readings::{Class, Failure, Raised};
use spec_decode::results::Results;
use spec_fixtures::compile;

use super::{EXCEEDED, Electromigration, catalog, conditions, state_bytes, workflow};
use crate::layout_pool::{Catalog, Entry, Measure, Measuring};
use crate::pools_testing::{Fixed, Scratch, given, operating_point, write_result};
use crate::testing::{analysis, fed, mirror};

/// The conditions of the mirror's use, 125 °C at the nominal supply, the
/// first `most` of them.
fn planned_at(most: usize) -> Vec<signoff_readings::Condition> {
    let given = given(Some(most));
    let hooks = Fixed::of(&["rest"], &[]);
    let tech = given.tech().expect("the limits");
    conditions(&given, Some(&hooks), || Ok(tech)).expect("the conditions")
}

/// Replaces simulation_test.py's `ConditionsTest.test_the_pools_benches`:
/// a bench of each kind at each condition, its DC states, then its
/// activities, each in the order of its names, numbered across them; none
/// without a spec or conditions.
#[test]
fn a_bench_of_each_kind_at_each_condition() {
    let at = planned_at(2);
    assert_eq!(
        at.iter().map(|c| c.described.as_str()).collect::<Vec<_>>(),
        [
            "tt, 125 °C, vdd 3.3 V",
            "tt, passives ll, 125 °C, vdd 3.3 V"
        ]
    );
    let hooks = Fixed::of(&["high", "rest"], &["cycling"]);
    let entry = |k: usize, c: usize, measure: Measure| Entry {
        id: format!("bench/{k}"),
        condition: at[c].clone(),
        measure,
    };
    assert_eq!(
        catalog(Some(&hooks), &at),
        [
            entry(0, 0, Measure::Terminals("high".to_string())),
            entry(1, 0, Measure::Terminals("rest".to_string())),
            entry(2, 0, Measure::Period("cycling".to_string())),
            entry(3, 1, Measure::Terminals("high".to_string())),
            entry(4, 1, Measure::Terminals("rest".to_string())),
            entry(5, 1, Measure::Period("cycling".to_string())),
        ]
    );
    assert_eq!(catalog(None, &at), []);
    assert_eq!(catalog(Some(&hooks), &[]), []);
}

/// Replaces simulation_test.py's `ConditionsTest.test_a_pdk_without_limits`:
/// the check's error, which its report says, of a PDK whose limits the
/// pool's answers don't fill, and of a use without a lifetime, plans
/// nothing; a block without a spec plans nothing.
#[test]
fn what_the_report_says_plans_nothing() {
    let mut bare = given(None);
    bare.answers = DescriptorAnswers::default();
    let hooks = Fixed::of(&["rest"], &[]);
    let tech = bare.tech().expect("the rules");
    assert_eq!(
        conditions_of(&hooks, &tech, &bare.block, &bare.pdk),
        Err(Failure::Reported(
            "//t:mirror on gf180mcuD: gf180mcuD's descriptor gives no electromigration limits, \
             which the check holds the layout's wires and cuts to: give it its sources' limits \
             (`electromigration` in the descriptor, ElectromigrationRules in ledare/pdk/pdk.proto)"
                .to_string()
        ))
    );
    assert_eq!(
        conditions(&bare, Some(&hooks), || bare.tech()),
        Ok(Vec::new())
    );
    let unlived = Fixed {
        lifetime: Err("no lifetime".to_string()),
        ..Fixed::of(&["rest"], &[])
    };
    let full = given(None);
    assert_eq!(
        conditions(&full, Some(&unlived), || full.tech()),
        Ok(Vec::new())
    );
    assert_eq!(conditions(&full, None, || full.tech()), Ok(Vec::new()));
    // A fault of the limits that is no ValueError fails the planner.
    let io = Fault::Io("the answers: gone".to_string());
    assert_eq!(conditions(&full, Some(&hooks), || Err(io.clone())), Err(io));
}

/// The requests of `stage`, by their digests, each the SHA-256 of its
/// bytes, sorted.
fn digests(stage: &Stage) -> Vec<String> {
    for (digest, bytes) in &stage.requests {
        let found: String = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(&found, digest);
    }
    stage.requests.keys().cloned().collect()
}

/// A stage of the pool `pool` of `entries`, on gf180mcuD, of two stages,
/// after `previous`, reading its results in `results`.
fn planned(
    pool: &Electromigration<'_>,
    entries: &[Entry],
    previous: Option<&Preparation>,
    results: Vec<std::path::PathBuf>,
) -> Result<Stage, Fault> {
    let given = given(Some(1));
    let mut results = Results::new(results, Vec::new(), &[]);
    plan_stage(
        &Catalog::new(entries, pool, DcTerminalsState::FULL_NAME),
        "pool",
        &given.pdk,
        previous,
        &mut results,
        &given.cells,
        2,
    )
}

/// What a session of the mirror's pool on gf180mcuD is, of `digest`, of
/// `commands` and their plots' prefixes: its deck reads back the stress
/// (`show`), of its two MOSFETs, no finger of which has the stress, as the
/// circuit is the schematic's.
fn session(digest: &str, commands: &[&str], prefixes: &[&str]) -> PreparedSession {
    PreparedSession {
        digest: digest.to_string(),
        commands: commands.iter().map(|c| c.to_string()).collect(),
        plot_prefixes: prefixes.iter().map(|p| p.to_string()).collect(),
        read_back: "show".to_string(),
        mosfets: 2,
        ..Default::default()
    }
}

/// The phase `phase` of a DC state's measurement, as an invocation keeps it.
fn phase(phase: u32) -> WorkflowState {
    workflow(&DcTerminalsState {
        phase,
        ..Default::default()
    })
}

/// The first stage, at one condition: a DC state's operating point, its
/// state's first phase, and an activity's metered transient, complete,
/// each a request of its own, by its digest, the stage's plan by the
/// entries' ids (preparation.py's `plan_stage`).
#[test]
fn the_first_stage_plans_each_state_and_activity() {
    let at = planned_at(1);
    let dut = mirror();
    let pool = Electromigration {
        hooks: Some(Box::new(Fixed::of(&["rest"], &["cycling"]))),
        dut: &dut,
    };
    let entries = catalog(pool.hooks.as_deref(), &at);
    let stage = planned(&pool, &entries, None, Vec::new()).expect("the stage's plan");
    let plan = &stage.plan;
    let digest_of = |id: &str| {
        plan.invocations
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.sessions[0].digest.clone())
            .expect("the invocation")
    };
    let (held, metered) = (digest_of("bench/0"), digest_of("bench/1"));
    // An operating point's deck shares its lines up to its sources'
    // values with its testbench's others, a transient's none.
    let shared = plan.invocations[0].sessions[0].shared;
    assert!(shared > 0);
    let mut both = vec![held.clone(), metered.clone()];
    both.sort();
    assert_eq!(both, digests(&stage));
    assert_eq!(
        plan,
        &Preparation {
            identity: "pool".to_string(),
            invocations: vec![
                PreparedInvocation {
                    id: "bench/0".to_string(),
                    state: MessageField::some(phase(0)),
                    sessions: vec![PreparedSession {
                        shared,
                        ..session(&held, &["option reltol=1e-6\nop"], &["operating point"])
                    }],
                    stages: 1,
                    ..Default::default()
                },
                PreparedInvocation {
                    id: "bench/1".to_string(),
                    complete: true,
                    sessions: vec![session(
                        &metered,
                        &["option reltol=1e-3\noption method=trap\ntran 1e-11 2e-08"],
                        &["transient analysis"],
                    )],
                    stages: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    );
}

/// An invocation of the mirror's DC state at phase `phase`, of a
/// session `digest` of an operating point, after `stages` stages.
fn invocation(phase_of: u32, digest: &str, stages: u32) -> PreparedInvocation {
    PreparedInvocation {
        id: "bench/0".to_string(),
        state: MessageField::some(phase(phase_of)),
        sessions: vec![PreparedSession {
            digest: digest.to_string(),
            commands: vec!["op".to_string()],
            plot_prefixes: vec!["operating point".to_string()],
            ..Default::default()
        }],
        stages,
        ..Default::default()
    }
}

/// The operating point of the mirror fed in its testbench.
fn point() -> Analysis {
    analysis(
        "Operating Point",
        &[("v(iin)", &[0.7]), ("v(iout)", &[1.65])],
    )
}

/// Replaces simulation_test.py's `_DcTerminals._advance`'s cases of
/// `test_the_pools_benches_give_the_devices_currents`, of its stages without
/// a simulation: after the operating point, each device held at its
/// terminals' voltages, an operating point of its own; after that, each
/// terminal's current, out of its source, and its voltage, the state's last.
#[test]
fn a_dc_states_stages_hold_its_devices_then_read_them() {
    let dut = &mirror();
    let pool = Electromigration {
        hooks: Some(Box::new(Fixed::of(&["rest"], &[]))),
        dut,
    };
    let at = planned_at(1);
    let entry = catalog(pool.hooks.as_deref(), &at).remove(0);
    let bench = fed(dut);
    assert_eq!(
        pool.advance(&entry, &phase(0), vec![vec![point()]]),
        Ok(Next::Step {
            simulations: vec![Simulation {
                fixture: compile::Fixture {
                    testbench: MessageField::some(
                        held_devices(&bench, dut, &point()).expect("the held devices")
                    ),
                    ..Default::default()
                },
                condition: condition_proto(&at[0]),
                plan: compile::Simulation {
                    analyses: vec![compile::Analysis {
                        kind: Some(compile::analysis::Kind::Op(Box::default())),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            }],
            state: state_bytes(&DcTerminalsState {
                phase: 1,
                ..Default::default()
            }),
        })
    );
    let mut vectors: Vec<(String, Vec<f64>)> = Vec::new();
    for k in 0..2 {
        for (t, terminal) in ["b", "d", "g", "s"].iter().enumerate() {
            let value = (10 * k + t) as f64;
            vectors.push((format!("i(vv{k}_{terminal})"), vec![value * 1e-6]));
            vectors.push((format!("v(n{k}_{terminal})"), vec![value / 10.0]));
        }
    }
    let named: Vec<(&str, &[f64])> = vectors
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    let held = analysis("Operating Point", &named);
    // Each current out of its source, into the terminal; each voltage its
    // held net's.
    let terminals = |k: usize, value: &dyn Fn(f64) -> f64| -> BTreeMap<String, f64> {
        ["b", "d", "g", "s"]
            .iter()
            .enumerate()
            .map(|(t, name)| (name.to_string(), value((10 * k + t) as f64)))
            .collect()
    };
    let done = DcTerminalsState {
        phase: 2,
        currents: [("M1", 0), ("M2", 1)]
            .into_iter()
            .map(|(device, k)| {
                (
                    device.to_string(),
                    TerminalCurrents {
                        amperes: terminals(k, &|v| -(v * 1e-6)),
                        ..Default::default()
                    },
                )
            })
            .collect(),
        voltages: [("M1", 0), ("M2", 1)]
            .into_iter()
            .map(|(device, k)| {
                (
                    device.to_string(),
                    TerminalVolts {
                        volts: terminals(k, &|v| v / 10.0),
                        ..Default::default()
                    },
                )
            })
            .collect(),
        ..Default::default()
    };
    assert_eq!(
        pool.advance(&entry, &phase(1), vec![vec![held]]),
        Ok(Next::Done {
            state: state_bytes(&done)
        })
    );
    // A phase past the last, and a state of another kind, refused.
    assert_eq!(
        pool.advance(&entry, &phase(2), vec![vec![point()]]),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "unknown phase of the DC currents' measurement"
        )))
    );
    assert_eq!(
        pool.advance(&entry, &WorkflowState::default(), vec![vec![point()]]),
        Err(Fault::Raised(Raised::new(
            Class::TypeError,
            "expected workflow state DcTerminalsState"
        )))
    );
    // An operating point without its sessions' analyses.
    assert_eq!(
        pool.advance(&entry, &phase(0), Vec::new()),
        Err(Fault::Raised(Raised::new(
            Class::IndexError,
            "tuple index out of range"
        )))
    );
    // An activity's measurement, complete at once, never advances.
    let mut activity = entry.clone();
    activity.measure = Measure::Period("cycling".to_string());
    assert_eq!(
        pool.advance(&activity, &phase(0), vec![vec![point()]]),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "bench/0: unfinished measurement without advance"
        )))
    );
}

/// The pool's catalog of the stages': its entries' ids in their order, a
/// DC state's two stages and an activity's one, its states'
/// `DcTerminalsState`s; each measurement prepared by its entry, and an id
/// of no entry refused; a pool of a DC state of two stages refused one of
/// one stage (preparation.py's `plan_stage`).
#[test]
fn the_pools_catalog_of_the_stages() {
    let dut = mirror();
    let pool = Electromigration {
        hooks: Some(Box::new(Fixed::of(&["rest"], &["cycling"]))),
        dut: &dut,
    };
    let at = planned_at(1);
    let entries = catalog(pool.hooks.as_deref(), &at);
    let found = Catalog::new(&entries, &pool, DcTerminalsState::FULL_NAME);
    assert_eq!(found.ids(), ["bench/0", "bench/1"]);
    assert_eq!(
        (found.max_stages("bench/0"), found.max_stages("bench/1")),
        (2, 1)
    );
    assert_eq!(found.type_name(), "ledare.DcTerminalsState");
    assert_eq!(found.start("bench/1"), pool.prepare(&entries[1]));
    let Ok(Start::Step { state, .. }) = found.start("bench/0") else {
        panic!("a DC state's first step");
    };
    assert_eq!(state, b"");
    assert_eq!(
        found.start("bench/9"),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "bench/9 is no entry of the pool's"
        )))
    );
    let given = given(Some(1));
    let mut results = Results::new(Vec::new(), Vec::new(), &[]);
    assert_eq!(
        plan_stage(
            &found,
            "pool",
            &given.pdk,
            None,
            &mut results,
            &Cells(None),
            1
        ),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "bench/0 requires 2 stages; BUILD allocates 1"
        )))
    );
}

/// A stage after the first, of a previous plan that the merge wrote: a
/// complete activity copied; the DC state advanced from its operating
/// point, of the pool's results, its devices held, its request, which no
/// stage before simulated, written.
#[test]
fn a_later_stage_advances_the_dc_state() {
    let dut = mirror();
    let pool = Electromigration {
        hooks: Some(Box::new(Fixed::of(&["rest"], &["cycling"]))),
        dut: &dut,
    };
    let at = planned_at(1);
    let entries = catalog(pool.hooks.as_deref(), &at);
    let scratch = Scratch::new("later_stage");
    let results = scratch.0.join("results_0");
    write_result(
        &results,
        "d0",
        &[(
            "0_0.raw",
            operating_point(&[("v(iin)", 0.7), ("v(iout)", 1.65)]),
        )],
    );
    let metered = PreparedInvocation {
        id: "bench/1".to_string(),
        complete: true,
        stages: 1,
        ..Default::default()
    };
    let previous = Preparation {
        identity: "pool".to_string(),
        invocations: vec![metered.clone(), invocation(0, "d0", 1)],
        seen_requests: vec!["d0".to_string()],
        ..Default::default()
    };
    let stage = planned(&pool, &entries, Some(&previous), vec![results]).expect("the stage's plan");
    let digests = digests(&stage);
    assert_eq!(digests.len(), 1);
    let shared = stage.plan.invocations[0].sessions[0].shared;
    assert!(shared > 0);
    assert_eq!(
        stage.plan,
        Preparation {
            identity: "pool".to_string(),
            invocations: vec![
                PreparedInvocation {
                    id: "bench/0".to_string(),
                    state: MessageField::some(phase(1)),
                    sessions: vec![PreparedSession {
                        shared,
                        ..session(
                            &digests[0],
                            &["option reltol=1e-6\nop"],
                            &["operating point"]
                        )
                    }],
                    stages: 2,
                    ..Default::default()
                },
                metered,
            ],
            seen_requests: vec!["d0".to_string()],
            ..Default::default()
        }
    );
}

/// The last stage's refusal in the planner's words, of a measurement not
/// complete (plan.py's `--simulation-final`).
#[test]
fn the_last_stage_says_its_currents_exceeded() {
    let scratch = Scratch::new("last_stage");
    let open = Preparation {
        invocations: vec![PreparedInvocation::default()],
        ..Default::default()
    };
    assert_eq!(
        last_stage(&open, &scratch.0, EXCEEDED),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "the DC states' and the activities' currents exceeded their allocated stages"
        )))
    );
}

/// A pool's measurements without the hooks of a spec, which plans no entry,
/// refuse one, naming it.
#[test]
fn an_entry_without_hooks_is_refused() {
    let dut = mirror();
    let pool = Electromigration {
        hooks: None,
        dut: &dut,
    };
    let entry = Entry {
        id: "bench/3".to_string(),
        condition: planned_at(1).remove(0),
        measure: Measure::Terminals("rest".to_string()),
    };
    assert_eq!(
        pool.prepare(&entry),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "bench/3: the block has no spec"
        )))
    );
}

/// The state of `//blocks/voltage_divider:voltage_divider_sky130A`'s first
/// DC state at its last stage, as the Python planner wrote it in the
/// build: its resistors' currents and voltages, each resistor's "a", "body"
/// and "b" in upb's order, body's currents -0.0 and its voltages 0.0, each
/// written.
const PYTHONS: &str = "080212330a025230122d0a0c0a01611180c33e12633cf93e0a0f0a04626f6479110000\
000000000080\
0a0c0a016211bec33e12633cf9be12330a025231122d0a0c0a01611180c33e12633cf93e0a0f0a04626f64791100\
000000000000800a0c0a01621196c33e12633cf9be12330a025232122d0a0c0a016111a0c33e12633cf93e0a0f0a\
04626f64791100000000000000800a0c0a01621189c33e12633cf9be1a330a025230122d0a0c0a016111ec51b81e\
85ebf93f0a0f0a04626f64791100000000000000000a0c0a0162113ee17a14ae47f13f1a330a025231122d0a0c0a\
0161113ee17a14ae47f13f0a0f0a04626f64791100000000000000000a0c0a0162113ae17a14ae47e13f1a330a02\
5232122d0a0c0a0161113ae17a14ae47e13f0a0f0a04626f64791100000000000000000a0c0a0162110000000000\
000000";

fn bytes_of(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("hex"))
        .collect()
}

/// The Python's bytes of a state, decoded, are written again as they were;
/// buffa's ordered maps would write "b" before "body", which isn't. A
/// state of phase 0 alone is no bytes, as proto3 writes no 0; a state as
/// an invocation keeps it, of its message's name.
#[test]
fn a_states_bytes_are_the_pythons() {
    let python = bytes_of(PYTHONS);
    let state = DcTerminalsState::decode_from_slice(&python).expect("the state");
    assert_eq!(state.phase, 2);
    assert_eq!(
        state.currents["R0"].amperes["body"].to_bits(),
        (-0.0f64).to_bits()
    );
    assert_eq!(state.voltages["R2"].volts["b"].to_bits(), 0);
    assert_eq!(state_bytes(&state), python);
    assert_ne!(state.encode_to_vec(), python);
    assert_eq!(state_bytes(&DcTerminalsState::default()), b"");
    // A device of no terminal, its entry's value written, empty.
    let bare = DcTerminalsState {
        currents: [("M1".to_string(), TerminalCurrents::default())]
            .into_iter()
            .collect(),
        ..Default::default()
    };
    assert_eq!(
        state_bytes(&bare),
        [0x12, 0x06, 0x0a, 0x02, b'M', b'1', 0x12, 0x00]
    );
    let kept = workflow(&state);
    assert_eq!(kept.type_name, "ledare.DcTerminalsState");
    assert_eq!(kept.payload, python);
}
