// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! em_plan.rs's tests, of the current mirror fed in its testbench, its
//! hooks given by hand (pools_testing.rs's `Fixed`), on gf180mcuD with its
//! pool's answers: the pool's entries, the conditions that it plans at, its
//! first stage's plan and requests, a DC state's stages after it, its
//! catalog of the stages', its state's bytes, which are the Python's, and
//! each refusal by its words. One case simulates, `physics_`: an
//! activity's metered transient of a nested block, by the solver's kernel
//! (layout_pools_physics_test).

use std::collections::BTreeMap;

use buffa::{EnumValue, Message, MessageField, MessageName};
use circuit_rust_proto::ledare::{Package, Pulse, SourceValue, device, module, source_value};
use dc_terminals_rust_proto::ledare::DcTerminalsState;
use dc_terminals_rust_proto::ledare::dc_terminals_state::{TerminalCurrents, TerminalVolts};
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimate_part_rust_proto::ledare::EstimatePart;
use preparation_rust_proto::ledare::spec::{
    Preparation, PreparedInvocation, PreparedSession, WorkflowState,
};
use quantity_rust_proto::ledare::Quantity;
use raw_plot::Vector;
use sha2::{Digest, Sha256};
use signoff_measure::extract::{
    Analysis, Terminals, channels_of, metered_currents, metered_voltages, period,
};
use signoff_measure::hooks::{condition_proto, conditions_of};
use signoff_measure::transform::held_devices;
use signoff_prepared::{
    Cells, Fault, Measurement, Next, Simulation, Stage, Start, data_of, decoded, last_stage,
    plan_stage,
};
use signoff_readings::{Class, Failure, Raised};
use spec_decode::results::Results;
use spec_fixtures::compile;

use super::{
    EXCEEDED, Electromigration, Period, Stored, catalog, conditions, metered_transient,
    state_bytes, stored, transient, workflow,
};
use crate::layout_pool::{Catalog, Entry, Measure, Measuring};
use crate::pools_testing::{
    Fixed, Scratch, gf180, given, operating_point, runfile, runfile_path, write_result,
};
use crate::testing::{analysis, fed, mirror, nested, pulsed};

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
                        &[
                            "option reltol=1e-3\noption method=trap\ntran 1e-11 2e-08 9.98e-09 1e-11"
                        ],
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

/// A measurement of one stage, `bench/0`, that simulates `0` and ends, as
/// an activity's entry does (`Start::Once`).
struct Once(Vec<Simulation>);

impl Measurement for Once {
    fn ids(&self) -> Vec<String> {
        vec!["bench/0".to_string()]
    }

    fn max_stages(&self, _: &str) -> u32 {
        1
    }

    fn type_name(&self) -> &str {
        DcTerminalsState::FULL_NAME
    }

    fn start(&self, _: &str) -> Result<Start, Fault> {
        Ok(Start::Once(self.0.clone()))
    }

    fn advance(&self, _: &str, _: &WorkflowState, _: Vec<Vec<Analysis>>) -> Result<Next, Fault> {
        unreachable!("one stage")
    }
}

/// testing.rs's `pulsed`, its IIN the pulse of operating_point_test.py's
/// `_pulsed`: 10 uA from 1 ns for 6 ns, its edges 0.1 ns, every 20 ns.
fn pulsing() -> Package {
    let mut bench = pulsed(false);
    let top = bench.top.clone();
    let module = bench
        .modules
        .iter_mut()
        .find(|m| m.name == top)
        .expect("the testbench");
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("the testbench's netlist")
    };
    let iin = netlist
        .devices
        .iter_mut()
        .find(|d| d.name == "IIN")
        .expect("IIN");
    let Some(device::Kind::CurrentSource(source)) = &mut iin.kind else {
        panic!("IIN a current source")
    };
    source.value = MessageField::some(SourceValue {
        transient: Some(source_value::Transient::Pulse(Box::new(Pulse {
            initial: 0.0,
            pulsed: 10e-6,
            delay_s: 1e-9,
            rise_s: 0.1e-9,
            fall_s: 0.1e-9,
            width_s: 6e-9,
            period_s: 20e-9,
            ..Default::default()
        }))),
        ..Default::default()
    });
    bench
}

/// A real vector's values.
fn reals_of(vector: Vector) -> Vec<f64> {
    match vector {
        Vector::Real(values) => values,
        Vector::Complex(_) => panic!("a real vector"),
    }
}

/// `ys` of `xs`, ascending, at `x`, linearly between the two about it
/// (numpy's `interp`).
fn interpolated(x: f64, xs: &[f64], ys: &[f64]) -> f64 {
    let after = xs.partition_point(|&at| at <= x);
    if after == 0 {
        return ys[0];
    }
    if after == xs.len() {
        return ys[xs.len() - 1];
    }
    let (x0, x1) = (xs[after - 1], xs[after]);
    ys[after - 1] + (ys[after] - ys[after - 1]) * (x - x0) / (x1 - x0)
}

/// `simulations` on gf180mcuD, planned into one stage's requests
/// (`plan_stage`), each simulated by the solver's kernel on Ledare's copy of
/// the PDK's models, as a `LedareSimulate` action runs it, in a scratch
/// directory of `name`, and read as the readings read them (`data_of`,
/// each session held to its read-back of the stress): each simulation's
/// analyses.
fn simulated(simulations: Vec<Simulation>, name: &str) -> Vec<Vec<Analysis>> {
    let pdk = gf180();
    let coefficients: EstimatePart =
        decoded(&runfile("GF180MCUD_STRESS_COEFFICIENTS")).expect("the coefficients");
    let cells = Cells(Some(
        signoff_prepared::cells(&pdk, &[coefficients]).expect("the cells"),
    ));
    let stage = plan_stage(
        &Once(simulations),
        "pool",
        &pdk,
        None,
        &mut Results::new(Vec::new(), Vec::new(), &[]),
        &cells,
        1,
    )
    .expect("the stage");
    let scratch = Scratch::new(name);
    let results = scratch.0.join("results");
    std::fs::create_dir_all(&results).expect("the results' directory");
    for (digest, request) in &stage.requests {
        let path = scratch.0.join(format!("{digest}.request.binpb"));
        std::fs::write(&path, request).expect("the request");
        let output = std::process::Command::new(runfile_path("KERNEL"))
            .arg(format!("--request={}", path.display()))
            .arg(format!(
                "--output={}",
                results.join(format!("{digest}.binpb")).display()
            ))
            .arg(format!(
                "--model-root={}",
                runfile_path("GF180MCUD_MODELS").display()
            ))
            .arg("--timeout-s=600")
            .output()
            .expect("the kernel");
        assert!(
            output.status.success(),
            "the kernel of {digest}: {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
    data_of(
        &stage.plan.invocations[0],
        &mut Results::new(vec![results], Vec::new(), &[]),
        &cells,
    )
    .expect("the sessions")
}

/// Replaces operating_point_test.py's `MeteredTest.test_a_transient_of_the_
/// devices_placed_in_the_bench`, which the Python's activities simulated
/// alike: the nested stack's devices, at both levels of its hierarchy, in
/// a metered copy of the pulsed bench, as an activity's entry simulates it
/// (`metered_transient`), and the bench itself, saving the net inside the
/// block, planned into one stage's requests (`plan_stage`), each simulated
/// by the solver's kernel on Ledare's copy of gf180mcuD's models, as a
/// `LedareSimulate` action runs it, and read as the readings read them
/// (`data_of`, each session held to its read-back of the stress). Each
/// device's terminals' currents add up to nothing over the transient;
/// settled within the pulse, M1 and M2 each carry its 10 uA; and the
/// metered copy's net inside the block is where the bench's own transient
/// puts it.
#[test]
fn physics_a_metered_transient_of_a_nested_block() {
    let dut = nested();
    let bench = pulsing();
    let condition = planned_at(1).remove(0);
    let seconds = |value: f64| Quantity {
        value: Some(value),
        unit: Some("s".to_string()),
        ..Default::default()
    };
    let period = Period {
        fixture: compile::Fixture {
            testbench: MessageField::some(bench.clone()),
            ..Default::default()
        },
        transient: compile::Analysis {
            kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
                step: MessageField::some(seconds(10e-12)),
                stop: MessageField::some(seconds(9e-9)),
                max_step: MessageField::some(seconds(20e-12)),
                method: EnumValue::from(compile::tran::Method::TRAPEZOIDAL),
                ..Default::default()
            }))),
            ..Default::default()
        },
        start_s: 0.0,
        stop_s: 9e-9,
    };
    let metered = metered_transient(&period, &dut, &condition, false).expect("the metered copy");
    let plain = Simulation {
        fixture: period.fixture.clone(),
        condition: condition_proto(&condition),
        plan: compile::Simulation {
            analyses: vec![period.transient.clone()],
            probes: vec!["DUT.X1.mid".to_string()],
            ..Default::default()
        },
    };
    let sessions = simulated(vec![metered, plain], "metered");
    let [metered, plain] = [&sessions[0][0], &sessions[1][0]];
    let currents = metered_currents(&bench, &dut, metered).expect("the currents");
    assert_eq!(
        currents.keys().map(String::as_str).collect::<Vec<_>>(),
        ["XX1.M1", "XX1.M2"]
    );
    for (device, terminals) in currents.iter() {
        let mut names: Vec<&str> = terminals.keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(names, ["b", "d", "g", "s"], "{device}");
        let points = terminals.values().next().map_or(0, Vec::len);
        assert!(points > 0, "{device}");
        for point in 0..points {
            let total: f64 = terminals.values().map(|values| values[point]).sum();
            assert!(total.abs() < 1e-12, "{device} at {point}: {total}");
        }
    }
    let t = metered.x().expect("the times");
    // Settled within the pulse, the diode-connected M1 carries it all, and
    // M2 the same, through mid.
    let settled = t.partition_point(|&at| at < 6.5e-9);
    for name in ["XX1.M1", "XX1.M2"] {
        let drain = currents
            .get(&name.to_string())
            .and_then(|terminals| terminals.get(&"d".to_string()))
            .expect("the drain's current")[settled];
        assert!((drain - 10e-6).abs() <= 0.1e-6, "{name}: {drain}");
    }
    let inside = reals_of(
        plain
            .v("mid", &["DUT".to_string(), "X1".to_string()])
            .expect("the plain bench's mid"),
    );
    let plain_t = plain.x().expect("the plain bench's times");
    let mid = reals_of(
        metered
            .v("DUT.X1.mid", &[])
            .expect("the metered copy's mid"),
    );
    assert_eq!(mid.len(), t.len());
    for (k, &at) in t.iter().enumerate() {
        let expected = interpolated(at, &plain_t, &inside);
        assert!(
            (mid[k] - expected).abs() <= 2e-3 + 1e-7 * expected.abs(),
            "at {at}: {} where the bench's is {expected}",
            mid[k]
        );
    }
}

/// A reader of each device's terminals' series of a metered transient.
type Read = fn(&Package, &Package, &Analysis) -> Result<Terminals<Vec<f64>>, Raised>;

/// The bits of each value of `series`, each device's terminals', in order,
/// which tell 0 from -0 and are equal of equal NaNs.
fn bits(series: &Terminals<Vec<f64>>) -> Vec<(String, String, Vec<u64>)> {
    series
        .iter()
        .flat_map(|(device, terminals)| {
            terminals.iter().map(move |(terminal, values)| {
                (
                    device.clone(),
                    terminal.clone(),
                    values.iter().map(|v| v.to_bits()).collect(),
                )
            })
        })
        .collect()
}

/// An activity's transient as its planner stores it (`transient`) reads as
/// the whole transient does, to the bit, by every reader of an activity's
/// results: each device's terminals' currents and voltages over the period
/// (`period`, as the electromigration check's readings read them) and each
/// MOSFET's channel (`channels_of`, the hot carrier check's), simulated by
/// the kernel with every device's currents saved. Its step is ngspice's
/// default greatest step, which the whole transient takes of its 7.2 ns, a
/// fiftieth of which is above the step, and which the stored part, a
/// fiftieth of whose span is below it, states; its period starts on the
/// pulse's falling edge, where the readers interpolate between two points.
#[test]
fn physics_a_stored_transient_reads_as_the_whole() {
    let dut = nested();
    let bench = pulsing();
    let condition = planned_at(1).remove(0);
    let (step, stop, start) = (10e-12, 7.2e-9, 7.05e-9);
    let kept = transient(step, stop, None, start);
    let Some(compile::analysis::Kind::Tran(tran)) = &kept.kind else {
        panic!("a transient")
    };
    let from = tran
        .store_from
        .as_option()
        .and_then(|q| q.value)
        .expect("a time from which it stores");
    assert!(from < start && (stop - from) / 50.0 < step && stop / 50.0 > step);
    assert_eq!(tran.max_step.as_option().and_then(|q| q.value), Some(step));
    let mut whole = kept.clone();
    if let Some(compile::analysis::Kind::Tran(tran)) = &mut whole.kind {
        tran.store_from = MessageField::none();
        tran.max_step = MessageField::none();
    }
    let fixture = compile::Fixture {
        testbench: MessageField::some(bench.clone()),
        ..Default::default()
    };
    let of = |transient: compile::Analysis| Period {
        fixture: fixture.clone(),
        transient,
        start_s: start,
        stop_s: stop,
    };
    let sessions = simulated(
        vec![
            metered_transient(&of(whole), &dut, &condition, true).expect("the whole"),
            metered_transient(&of(kept), &dut, &condition, true).expect("the stored"),
        ],
        "stored",
    );
    let [whole, kept] = [&sessions[0][0], &sessions[1][0]];
    let (all, part) = (whole.x().expect("its times"), kept.x().expect("its times"));
    assert!(
        part.len() < all.len() / 10,
        "{} of {}",
        part.len(),
        all.len()
    );
    assert!(part[0] < start, "{}", part[0]);
    assert!(!all.contains(&start) && !part.contains(&start));
    for (name, read) in [
        ("currents", metered_currents as Read),
        ("voltages", metered_voltages),
    ] {
        let [a, b] = [whole, kept].map(|result| {
            let series = read(&bench, &dut, result).expect("the series");
            let (times, kept) =
                period(&result.x().expect("its times"), &series, start, stop).expect("the period");
            (
                times.iter().map(|t| t.to_bits()).collect::<Vec<_>>(),
                bits(&kept),
            )
        });
        assert!(!a.1.is_empty(), "{name}");
        assert_eq!(a, b, "{name}");
    }
    let [a, b] = [whole, kept].map(|result| {
        let found = channels_of(&bench, &dut, result, start, stop).expect("the channels");
        let mut values: Vec<u64> = found.times.iter().map(|t| t.to_bits()).collect();
        for (_, channel) in found.channels.iter() {
            for series in [
                &channel.amperes,
                &channel.drain_volts,
                &channel.source_volts,
            ] {
                values.extend(series.iter().map(|v| v.to_bits()));
            }
        }
        (found.channels.len(), values)
    });
    assert_eq!(a.0, 2);
    assert_eq!(a, b);
}

/// An activity's transient stores from two of its greatest steps before its
/// period, stating its greatest step, the step where it states none and
/// ngspice's default is the step; and from 0 as it states it where the
/// margin reaches 0, the period is the whole transient, or ngspice's
/// default is a fiftieth of the transient, which no number written gives
/// to the bit.
#[test]
fn an_activitys_transient_stores_from_before_its_period() {
    let whole = |max_step_s| Stored {
        from_s: None,
        max_step_s,
    };
    // A greatest step stated.
    assert_eq!(
        stored(1e-12, 20e-9, Some(5e-12), 10e-9),
        Stored {
            from_s: Some(10e-9 - 10e-12),
            max_step_s: Some(5e-12),
        }
    );
    // None stated, ngspice's the step, below a fiftieth of 20 ns.
    assert_eq!(
        stored(10e-12, 20e-9, None, 10e-9),
        Stored {
            from_s: Some(10e-9 - 20e-12),
            max_step_s: Some(10e-12),
        }
    );
    // ngspice's a fiftieth of the transient, or the step within rounding of
    // it.
    assert_eq!(stored(1e-9, 20e-9, None, 10e-9), whole(None));
    assert_eq!(stored(0.4e-9, 20e-9, None, 10e-9), whole(None));
    // The margin reaching 0, or the period the whole transient.
    assert_eq!(stored(1e-12, 20e-9, Some(5e-9), 10e-9), whole(Some(5e-9)));
    assert_eq!(
        stored(1e-12, 20e-9, Some(5e-12), 10e-12),
        whole(Some(5e-12))
    );
    assert_eq!(stored(1e-12, 20e-9, Some(5e-12), 0.0), whole(Some(5e-12)));
    // A greatest step within ngspice's rounding of the period's start, which
    // the margin doesn't hold.
    assert_eq!(stored(1e-12, 20e-9, Some(1e-30), 10e-9), whole(Some(1e-30)));
    // Numbers that ngspice reads far from what is written, near the ends of
    // a double's range: a greatest step that it reads as 0, and a step that
    // it reads above its reading of a fiftieth of the stop.
    assert_eq!(
        stored(
            1e-307,
            1e-305,
            Some(5.34874671009054e-310),
            9.001069749342018e-306
        ),
        whole(Some(5.34874671009054e-310))
    );
    assert_eq!(
        stored(9.999999979123458e-302, 5e-300, None, 2.5e-300),
        whole(None)
    );
    assert_eq!(stored(1e-12, 1e260, Some(5e-12), 1e259), whole(Some(5e-12)));
    // Just inside the range, all of it stored from a later time.
    assert!(stored(1e-249, 1e-240, None, 5e-241).from_s.is_some());
}
