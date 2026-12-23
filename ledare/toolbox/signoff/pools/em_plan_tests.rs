// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! em_plan.rs's tests, of the current mirror fed in its testbench, its
//! hooks given by hand (pools_testing.rs's `Fixed`), on gf180mcuD with its
//! pool's answers: the pool's entries, the conditions that it plans at, its
//! first stage's plan and requests, a DC state's stages after it, its
//! catalog of the stages', its state's bytes, which are the Python's, and
//! each refusal by its words. The cases named `physics_` simulate, by the
//! solver's kernel (layout_pools_physics_test): an activity's metered
//! transient of a nested block, a stored transient against the whole one,
//! and the balance of a shift register's currents at each net inside it.

use std::collections::BTreeMap;

use buffa::{EnumValue, Message, MessageField, MessageName};
use circuit_rust_proto::ledare::{
    Device, IdealCapacitor, Mosfet, Package, PdkResistor, Polarity, Pulse, SourceValue, device,
    module, port, source_value,
};
use dc_terminals_rust_proto::ledare::DcTerminalsState;
use dc_terminals_rust_proto::ledare::dc_terminals_state::{TerminalCurrents, TerminalVolts};
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use preparation_rust_proto::ledare::spec::{
    Preparation, PreparedInvocation, Simulated, WorkflowState,
};
use quantity_rust_proto::ledare::Quantity;
use raw_plot::Vector;
use signoff_measure::extract::{
    Analysis, Terminals, channels_of, metered_currents, metered_currents_with_mode,
    metered_voltages, period,
};
use signoff_measure::extracted::Extraction;
use signoff_measure::hooks::{condition_proto, conditions_of};
use signoff_measure::transform::{Metering, Under, flat_devices, held_devices, metered_with_mode};
use signoff_prepared::{
    Fault, Measurement, Next, Simulation, Stage, Start, data_of, last_stage, plan_stage,
};
use signoff_readings::{Class, Failure, Raised};
use spec_decode::stages::Stages;
use spec_fixtures::compile;
use spec_report_rust_proto::ledare::{Pex, pex::Level};

use entries_rust_proto::ledare::ElectromigrationEntries;
use entries_rust_proto::ledare::electromigration_entries::{self as published, path};
use spec_fixtures::conditions::ALL_PASSIVE_CORNERS;

use super::{
    EXCEEDED, Electromigration, Period, catalog, conditions, entries_of, entries_of_with_mode,
    kept_channels, metered_transient, metered_transient_with_mode, start, state_bytes, workflow,
};
use crate::layout_pool::{Catalog, Entry, Measure, Measuring, Pooled, stored_id};
use crate::pools_testing::{
    Fixed, Scratch, compiled, gf180_config_without, gf180_facts, given, runfile_path,
};
use crate::testing::{
    analysis, bench, dc, divided, drawn, fed, ground, inout, instance, mirror, module, nested,
    package, port, pulsed, unit, vsource,
};

/// The solver that the one analysis of `simulation`, a transient, names.
fn solver_of(simulation: &Simulation) -> compile::tran::Solver {
    let [analysis] = &simulation.plan.analyses[..] else {
        panic!("one analysis")
    };
    let Some(compile::analysis::Kind::Tran(tran)) = &analysis.kind else {
        panic!("a transient")
    };
    match tran.solver {
        EnumValue::Known(solver) => solver,
        EnumValue::Unknown(value) => panic!("a solver that the proto has none of: {value}"),
    }
}

/// An activity's metered transient is its period's, on SPARSE: the one
/// analysis of its simulation, of the period's steps, stopping where it stops,
/// of its greatest step where it states one, by the trapezoidal rule, read
/// from the period's start where that is above 0, and keeping each metered
/// MOSFET's channel current (and none when the DUT places no MOSFETs). A
/// period names no solver, and nothing else makes the simulation.
#[test]
fn a_metered_transient_is_its_periods_on_sparse() {
    let dut = nested();
    let condition = planned_at(1).remove(0);
    let seconds = |value: f64| {
        MessageField::some(Quantity {
            value: Some(value),
            unit: Some("s".to_string()),
            ..Default::default()
        })
    };
    for (max_step_s, start_s) in [(None, 7e-9), (Some(20e-12), 0.0)] {
        let period = Period {
            fixture: compile::Fixture {
                testbench: MessageField::some(pulsing()),
                ..Default::default()
            },
            step_s: 10e-12,
            max_step_s,
            start_s,
            stop_s: 9e-9,
        };
        let expected = compile::Analysis {
            kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
                step: seconds(10e-12),
                stop: seconds(9e-9),
                max_step: max_step_s.map_or_else(MessageField::none, seconds),
                method: EnumValue::from(compile::tran::Method::TRAPEZOIDAL),
                read_from: if start_s > 0.0 {
                    seconds(start_s)
                } else {
                    MessageField::none()
                },
                solver: EnumValue::from(compile::tran::Solver::SPARSE),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let metered = metered_transient(&period, &dut, &condition).expect("the copy");
        assert_eq!(metered.plan.analyses, std::slice::from_ref(&expected));
        let copy = metered_with_mode(&pulsing(), &dut, Metering::All).expect("the copy");
        assert_eq!(metered.fixture.testbench.as_option(), Some(&copy.package));
        assert_eq!(metered.plan.kept, kept_channels(&copy.mosfets));
        assert!(!metered.plan.kept.is_empty());
    }

    // A block without MOSFETs keeps no channel currents, so its deck emits
    // no `.options savecurrents_bsim4`.
    let resistor_only = package(
        "divider",
        vec![module(
            "divider",
            module::Kind::MANUFACTURABLE,
            vec![inout("in"), inout("out"), ground("gnd")],
            &["in", "out", "gnd"],
            vec![],
            vec![Device {
                name: "R1".to_string(),
                kind: Some(device::Kind::IdealResistor(Box::new(
                    circuit_rust_proto::ledare::IdealResistor {
                        a: "in".to_string(),
                        b: "out".to_string(),
                        ohms: 1_000.0,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
        )],
    );
    let resistor_bench = bench(
        "bench",
        &resistor_only,
        &["in", "out", "gnd"],
        vec![instance(
            "DUT",
            "divider",
            &[("in", "in"), ("out", "out"), ("gnd", "gnd")],
        )],
        vec![vsource("VIN", "in", "gnd", dc(3.3))],
    );
    let resistor_period = Period {
        fixture: compile::Fixture {
            testbench: MessageField::some(resistor_bench),
            ..Default::default()
        },
        step_s: 10e-12,
        max_step_s: None,
        start_s: 0.0,
        stop_s: 9e-9,
    };
    let metered = metered_transient(&resistor_period, &resistor_only, &condition)
        .expect("resistor-only metered transient");
    assert!(
        metered.plan.kept.is_empty(),
        "non-MOSFET DUT should keep no channel currents: {:?}",
        metered.plan.kept
    );
}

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

/// A pool's planning of no stage before.
fn no_stages() -> Stages {
    // SAFETY: no results directory, so nothing to read.
    unsafe { Stages::new(Vec::new(), Vec::new(), Vec::new()) }.expect("no stages")
}

/// A stage of the pool `pool` of `entries`, on gf180mcuD, of two stages,
/// after `previous`, reading the stages before in `read`.
fn planned(
    pool: &Electromigration<'_>,
    entries: &[Entry],
    previous: Option<&Preparation>,
    read: &Stages,
) -> Result<Stage, Fault> {
    let pooled = Pooled::apart(entries.to_vec());
    plan_stage(
        &Catalog::new(&pooled, pool, DcTerminalsState::FULL_NAME),
        "pool",
        &[],
        previous,
        read,
        2,
        u32::from(previous.is_some()),
    )
}

/// The one analysis of the simulation at `position` of `stage`'s file.
fn analysis_of(stage: &Stage, position: usize) -> &compile::analysis::Kind {
    let simulation = stage.simulations.simulations[position]
        .simulation
        .as_option()
        .expect("its simulation");
    let [analysis] = simulation.analyses.as_slice() else {
        panic!("one analysis: {:?}", simulation.analyses)
    };
    analysis.kind.as_ref().expect("its kind")
}

/// The history of an invocation that simulated `simulations` of stage
/// `stage`.
fn simulated_at(stage: u32, simulations: &[u32]) -> Simulated {
    Simulated {
        stage,
        simulations: simulations.to_vec(),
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
/// each a simulation of its own in the stage's file, in the entries' order,
/// the stage's plan by the entries' ids, each with the stage in its history
/// (preparation.py's `plan_stage`).
#[test]
fn the_first_stage_plans_each_state_and_activity() {
    let at = planned_at(1);
    let dut = mirror();
    let pool = Electromigration {
        hooks: Some(Box::new(Fixed::of(&["rest"], &["cycling"]))),
        dut: (&dut).into(),
        metering: Metering::All,
    };
    let entries = catalog(pool.hooks.as_deref(), &at);
    let stage = planned(&pool, &entries, None, &no_stages()).expect("the stage's plan");
    assert_eq!(
        stage.plan,
        Preparation {
            identity: "pool".to_string(),
            invocations: vec![
                PreparedInvocation {
                    id: "bench/0".to_string(),
                    state: MessageField::some(phase(0)),
                    stages: 1,
                    history: vec![simulated_at(0, &[0])],
                    ..Default::default()
                },
                PreparedInvocation {
                    id: "bench/1".to_string(),
                    complete: true,
                    stages: 1,
                    history: vec![simulated_at(0, &[1])],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    );
    let file = &stage.simulations;
    assert_eq!(
        file.simulations
            .iter()
            .map(|found| (found.invocation.as_str(), found.position))
            .collect::<Vec<_>>(),
        [("bench/0", 0), ("bench/1", 0)]
    );
    // The DC state's operating point of its testbench fed; the activity's
    // metered transient, on SPARSE, of its copy.
    assert!(matches!(
        analysis_of(&stage, 0),
        compile::analysis::Kind::Op(_)
    ));
    let compile::analysis::Kind::Tran(tran) = analysis_of(&stage, 1) else {
        panic!("a transient")
    };
    assert_eq!(tran.solver, EnumValue::from(compile::tran::Solver::SPARSE));
    assert_eq!(file.fixtures.len(), 2);
    assert_ne!(file.simulations[0].fixture, file.simulations[1].fixture);
    assert!(file.estimates.is_empty());
    assert!(
        file.simulations
            .iter()
            .all(|found| found.estimates.is_empty())
    );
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
        dut: dut.into(),
        metering: Metering::All,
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
                deals: false,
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
            vectors.push((format!("i(V{k}_{terminal})"), vec![value * 1e-6]));
            vectors.push((format!("v(n{k}_{terminal})"), vec![value / 10.0]));
        }
    }
    let named: Vec<(&str, &[f64])> = vectors
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    let held = analysis("op", &named);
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
        dut: (&dut).into(),
        metering: Metering::All,
    };
    let at = planned_at(1);
    let entries = Pooled::apart(catalog(pool.hooks.as_deref(), &at));
    let found = Catalog::new(&entries, &pool, DcTerminalsState::FULL_NAME);
    assert_eq!(found.ids(), ["bench/0", "bench/1"]);
    assert_eq!(
        (found.max_stages("bench/0"), found.max_stages("bench/1")),
        (2, 1)
    );
    assert_eq!(found.type_name(), "ledare.DcTerminalsState");
    assert_eq!(found.start("bench/1"), pool.prepare(&entries.logical[1]));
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
    assert_eq!(
        plan_stage(&found, "pool", &[], None, &no_stages(), 1, 0),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "bench/0 requires 2 stages; BUILD allocates 1"
        )))
    );
}

/// A stage after the first, of the first stage's plan: a complete activity
/// copied; the DC state advanced from its operating point, read through
/// the first stage's index, its devices held, its one simulation planned,
/// with the stage in its history after the first.
#[test]
fn a_later_stage_advances_the_dc_state() {
    let dut = mirror();
    let pool = Electromigration {
        hooks: Some(Box::new(Fixed::of(&["rest"], &["cycling"]))),
        dut: (&dut).into(),
        metering: Metering::All,
    };
    let at = planned_at(1);
    let entries = catalog(pool.hooks.as_deref(), &at);
    let first = planned(&pool, &entries, None, &no_stages()).expect("the first stage");
    let scratch = Scratch::new("later_stage");
    let mut stages = stages_testing::Pool::new(&scratch.0);
    stages.stage(
        first.simulations.clone(),
        vec![
            stages_testing::Session::of(vec![stages_testing::Plot::real(
                "op",
                &[("v(iin)", &[0.7]), ("v(iout)", &[1.65])],
            )]),
            stages_testing::Session::default(),
        ],
    );
    let stage =
        planned(&pool, &entries, Some(&first.plan), &stages.stages()).expect("the stage's plan");
    let metered = first.plan.invocations[1].clone();
    assert_eq!(
        stage.plan,
        Preparation {
            identity: "pool".to_string(),
            invocations: vec![
                PreparedInvocation {
                    id: "bench/0".to_string(),
                    state: MessageField::some(phase(1)),
                    stages: 2,
                    history: vec![simulated_at(0, &[0]), simulated_at(1, &[0])],
                    ..Default::default()
                },
                metered,
            ],
            ..Default::default()
        }
    );
    // Its one simulation, the DC state's devices each held at its
    // terminals' voltages of the operating point that it read.
    let [simulation] = stage.simulations.simulations.as_slice() else {
        panic!("one simulation: {:?}", stage.simulations.simulations)
    };
    assert_eq!(
        (simulation.invocation.as_str(), simulation.position),
        ("bench/0", 0)
    );
    let point = analysis("op", &[("v(iin)", &[0.7]), ("v(iout)", &[1.65])]);
    let held = held_devices(&fed(&dut), &dut, &point).expect("the held devices");
    let fixture = &stage.simulations.fixtures[simulation.fixture as usize];
    assert_eq!(fixture.testbench.as_option(), Some(&held));
    assert!(matches!(
        analysis_of(&stage, 0),
        compile::analysis::Kind::Op(_)
    ));
}

/// The last stage's refusal in the planner's words, of a measurement not
/// complete (plan.py's `--simulation-final`).
#[test]
fn the_last_stage_says_its_currents_exceeded() {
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
        dut: (&dut).into(),
        metering: Metering::All,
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

/// `simulations` on gf180mcuD, planned into one stage (`plan_stage`),
/// compiled as the ngspice simulator's compile program compiles it
/// (`batch_compile::compile_stage`), given Ledare's estimate of each
/// finger's stress, each session's request simulated by its solve program
/// on Ledare's copy of the PDK's models, as a `LedareSimulate` action runs
/// it, in a scratch directory of `name`, and read as the readings read them
/// through the stage's index (`data_of`, each session held to its
/// read-back of the stress): each simulation's analyses.
fn simulated(simulations: Vec<Simulation>, name: &str) -> Vec<Vec<Analysis>> {
    let stage =
        plan_stage(&Once(simulations), "pool", &[], None, &no_stages(), 1, 0).expect("the stage");
    let output = compiled(&stage.simulations, gf180_config_without(&[]), gf180_facts())
        .expect("the stage compiled");
    let scratch = Scratch::new(name);
    let results: Vec<(String, std::path::PathBuf)> = ["ordinary", "mismatch"]
        .iter()
        .map(|set| (set.to_string(), scratch.0.join(format!("{set}_results"))))
        .collect();
    for (_, directory) in &results {
        std::fs::create_dir_all(directory).expect("a results directory");
    }
    // Each session of the models that deal no mismatch: the batch has each
    // set's requests, the mismatch set's none.
    assert_eq!(
        output.requests.keys().collect::<Vec<_>>(),
        ["mismatch", "ordinary"]
    );
    assert!(output.requests["mismatch"].is_empty());
    for (session, request) in &output.requests["ordinary"] {
        let path = scratch.0.join(format!("{session}.request.binpb"));
        std::fs::write(&path, request).expect("the request");
        let ran = session_testing::simulate(
            &runfile_path("KERNEL"),
            &path,
            &results[0].1.join(session),
            &runfile_path("GF180MCUD_MODELS"),
        );
        assert!(
            ran.status.success(),
            "the kernel of {session}: {}: {}",
            ran.status,
            String::from_utf8_lossy(&ran.stderr)
        );
    }
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let stages = unsafe {
        Stages::new(
            vec![output.compiled],
            vec![stage.simulations.clone()],
            results,
        )
    }
    .expect("the stages");
    let invocation = &stage.plan.invocations[0];
    data_of(invocation, &stages, &invocation.id).expect("the sessions")
}

/// Replaces operating_point_test.py's `MeteredTest.test_a_transient_of_the_
/// devices_placed_in_the_bench`, which the Python's activities simulated
/// alike: the nested stack's devices, at both levels of its hierarchy, in
/// a metered copy of the pulsed bench, as an activity's entry simulates it
/// (`metered_transient`), and the bench itself, saving the net inside the
/// block, planned into one stage (`plan_stage`), compiled, each session
/// simulated by the solver's kernel on Ledare's copy of gf180mcuD's models,
/// as a `LedareSimulate` action runs it, and read as the readings read them
/// (`simulated`). Each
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
    let (step, greatest, stop) = (10e-12, 20e-12, 9e-9);
    let period = Period {
        fixture: compile::Fixture {
            testbench: MessageField::some(bench.clone()),
            ..Default::default()
        },
        step_s: step,
        max_step_s: Some(greatest),
        start_s: 0.0,
        stop_s: stop,
    };
    let metered = metered_transient(&period, &dut, &condition).expect("the metered copy");
    // The bench itself by a transient of the period's steps that names no
    // solver, as a bench's own names none, so on the decks', KLU.
    let plain = Simulation {
        fixture: period.fixture.clone(),
        condition: condition_proto(&condition),
        plan: compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
                    step: MessageField::some(seconds(step)),
                    stop: MessageField::some(seconds(stop)),
                    max_step: MessageField::some(seconds(greatest)),
                    method: EnumValue::from(compile::tran::Method::TRAPEZOIDAL),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            probes: vec!["DUT/X1/mid".to_string()],
            ..Default::default()
        },
        deals: false,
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

/// A shift register of `bits` flip-flops, each two latches of transmission
/// gates and inverters that its own two inverters clock from clk: bit `b`
/// takes its input, d or the bit before's output, into its first latch
/// while clk is low and gives it to its output, q of the last bit, when clk
/// rises. Its MOSFETs are a finger each, the NMOS 0.6 by 0.28 um and the
/// PMOS 1.2 by 0.28 um, in the order that it builds them, M0 on. Logic of
/// stacked latches, as an activity's metered transient simulates it.
fn register(bits: usize) -> Package {
    let mut devices: Vec<Device> = Vec::new();
    let mut nets: Vec<String> = ["d", "clk", "q", "vdd", "vss"].map(str::to_string).to_vec();
    let mut place = |polarity: Polarity, [d, g, s]: [&str; 3]| {
        let name = format!("M{}", devices.len());
        let nmos = polarity == Polarity::NMOS;
        devices.push(Device {
            name,
            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                d: d.to_string(),
                g: g.to_string(),
                s: s.to_string(),
                b: if nmos { "vss" } else { "vdd" }.to_string(),
                finger_width_nm: if nmos { 600 } else { 1200 },
                length_nm: 280,
                ..unit(polarity)
            }))),
            ..Default::default()
        });
    };
    for bit in 0..bits {
        let net = |name: &str| format!("f{bit}{name}");
        let [cn, c, m1, m2, m3, s1, s3] = ["cn", "c", "m1", "m2", "m3", "s1", "s3"].map(net);
        let input = if bit == 0 {
            "d".to_string()
        } else {
            format!("q{bit}")
        };
        let output = if bit + 1 == bits {
            "q".to_string()
        } else {
            format!("q{}", bit + 1)
        };
        let mut inverter = |a: &str, y: &str| {
            place(Polarity::NMOS, [y, a, "vss"]);
            place(Polarity::PMOS, [y, a, "vdd"]);
        };
        inverter("clk", &cn);
        inverter(&cn, &c);
        inverter(&m1, &m2);
        inverter(&m2, &m3);
        inverter(&s1, &output);
        inverter(&output, &s3);
        // A transmission gate from a to y, on while `on` is high.
        let mut gate = |a: &str, y: &str, on: &str, off: &str| {
            place(Polarity::NMOS, [y, on, a]);
            place(Polarity::PMOS, [y, off, a]);
        };
        gate(&input, &m1, &cn, &c);
        gate(&m3, &m1, &c, &cn);
        gate(&m2, &s1, &c, &cn);
        gate(&s3, &s1, &cn, &c);
        nets.extend([cn, c, m1, m2, m3, s1, s3]);
        if bit + 1 < bits {
            nets.push(output);
        }
    }
    let nets: Vec<&str> = nets.iter().map(String::as_str).collect();
    package(
        "register",
        vec![module(
            "register",
            module::Kind::MANUFACTURABLE,
            vec![
                inout("d"),
                port("clk", port::Direction::INOUT, port::Role::CLOCK),
                inout("q"),
                port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                ground("vss"),
            ],
            &nets,
            vec![],
            devices,
        )],
    )
}

/// The register clocked every 8 ns from 2 ns, its input a pulse two clock
/// periods long from 5 ns, every four, every edge 0.2 ns, at 3.3 V, with 20
/// fF on its output.
fn clocked(dut: &Package) -> Package {
    let pulse = |delay_s: f64, width_s: f64, period_s: f64| SourceValue {
        transient: Some(source_value::Transient::Pulse(Box::new(Pulse {
            initial: 0.0,
            pulsed: 3.3,
            delay_s,
            rise_s: 0.2e-9,
            fall_s: 0.2e-9,
            width_s,
            period_s,
            ..Default::default()
        }))),
        ..Default::default()
    };
    bench(
        "clocked",
        dut,
        &["gnd", "vdd", "clk", "d", "q"],
        vec![instance(
            "DUT",
            &dut.top,
            &[
                ("d", "d"),
                ("clk", "clk"),
                ("q", "q"),
                ("vdd", "vdd"),
                ("vss", "gnd"),
            ],
        )],
        vec![
            vsource("VDD", "vdd", "gnd", dc(3.3)),
            vsource("VCK", "clk", "gnd", pulse(2e-9, 3.8e-9, 8e-9)),
            vsource("VD", "d", "gnd", pulse(5e-9, 15.8e-9, 32e-9)),
            Device {
                name: "CL".to_string(),
                kind: Some(device::Kind::IdealCapacitor(Box::new(IdealCapacitor {
                    a: "q".to_string(),
                    b: "gnd".to_string(),
                    farads: 20e-15,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
    )
}

/// An activity's metered transient, which solves on SPARSE
/// (`metered_transient`), leaves no current at a net inside the block: of a
/// shift register of 10 flip-flops clocked in its bench, 200 MOSFETs
/// through 800 0 V sources, the currents into the terminals on each net
/// that joins devices alone add up to nothing at every stored time, to the
/// rounding of their sum, as each such net's row of the simulator's matrix
/// holds its 0 V sources' currents alone. On the decks' solver, KLU,
/// ngspice 47 leaves 1.2 nA at such a net of this register and aborts its
/// transient with its timestep too small at 2.5 ns, on an arm64 Mac
/// (2026-12-04; decisions/netlists_and_simulation.md, "An activity's
/// metered transient solves on SPARSE ..."), so this fails where the
/// metered transient solves on it; what KLU leaves varies with the order of
/// a deck's lines, and of this register at 8 flip-flops it leaves nothing.
#[test]
fn physics_a_metered_transients_currents_balance_at_each_net_inside() {
    let dut = register(10);
    let bench = clocked(&dut);
    let condition = planned_at(1).remove(0);
    // Four clock periods, the last two the activity's period.
    let (step, stop, start) = (20e-12, 34e-9, 18e-9);
    let period = Period {
        fixture: compile::Fixture {
            testbench: MessageField::some(bench.clone()),
            ..Default::default()
        },
        step_s: step,
        max_step_s: Some(500e-12),
        start_s: start,
        stop_s: stop,
    };
    let metered = metered_transient(&period, &dut, &condition).expect("the metered copy");
    assert_eq!(solver_of(&metered), compile::tran::Solver::SPARSE);
    let sessions = simulated(vec![metered], "balance");
    let result = &sessions[0][0];
    let times = result.x().expect("the times");
    // Stored from before the period, to the transient's end.
    assert!(times.len() > 30, "{}", times.len());
    assert!(times[0] < start && times[times.len() - 1] >= stop - step);
    let currents = metered_currents(&bench, &dut, result).expect("the currents");
    assert_eq!(currents.iter().count(), 200);
    // Each net inside the block, with the currents into the terminals on it.
    let Some(module::Body::Netlist(netlist)) = &dut.modules[0].body else {
        panic!("the register's netlist")
    };
    let mut inside: BTreeMap<&str, Vec<&Vec<f64>>> = BTreeMap::new();
    for placed in &netlist.devices {
        let Some(device::Kind::Mosfet(mosfet)) = &placed.kind else {
            panic!("a MOSFET")
        };
        let terminals = currents.get(&placed.name).expect("the device's currents");
        for (terminal, net) in [
            ("d", &mosfet.d),
            ("g", &mosfet.g),
            ("s", &mosfet.s),
            ("b", &mosfet.b),
        ] {
            if !["d", "clk", "q", "vdd", "vss"].contains(&net.as_str()) {
                inside
                    .entry(net.as_str())
                    .or_default()
                    .push(terminals.get(&terminal.to_string()).expect("its current"));
            }
        }
    }
    // Seven nets of each flip-flop and the net from each to the next.
    assert_eq!(inside.len(), 10 * 7 + 9);
    let mut most: f64 = 0.0;
    for (net, series) in &inside {
        for (point, at) in times.iter().enumerate() {
            let total: f64 = series.iter().map(|values| values[point]).sum();
            assert!(total.abs() < 1e-14, "{net} at {at} s: {total} A");
            for values in series {
                most = most.max(values[point].abs());
            }
        }
    }
    // The register switches over the period: its nets carry tens of uA.
    assert!(most > 10e-6, "{most}");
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

/// An activity's metered transient as its planner plans it
/// (`metered_transient`) and the compile program stores it reads as the same
/// transient read whole does, to the bit, by every reader of an activity's
/// results: each device's terminals' currents and voltages over the period
/// (`period`, as the electromigration check's readings read them) and each
/// MOSFET's channel (`channels_of`, the hot carrier check's), simulated by
/// the kernel keeping each metered MOSFET's channel current. Its step is ngspice's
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
    let activity = Period {
        fixture: compile::Fixture {
            testbench: MessageField::some(bench.clone()),
            ..Default::default()
        },
        step_s: step,
        max_step_s: None,
        start_s: start,
        stop_s: stop,
    };
    let kept = metered_transient(&activity, &dut, &condition).expect("the stored");
    assert_eq!(kept.plan.unsaved_nets.len(), 8);
    assert!(
        kept.plan
            .unsaved_nets
            .iter()
            .all(|n| n.starts_with("metered")),
        "{:?}",
        kept.plan.unsaved_nets
    );
    let Some(compile::analysis::Kind::Tran(tran)) = &kept.plan.analyses[0].kind else {
        panic!("a transient")
    };
    assert_eq!(
        tran.read_from.as_option().and_then(|q| q.value),
        Some(start)
    );
    assert!(tran.max_step.as_option().is_none());
    // The compiler stores it from two steps before the period, a fiftieth of
    // which span is below the step, and of the whole transient above it.
    let from = start - 2.0 * step;
    assert!((stop - from) / 50.0 < step && stop / 50.0 > step);
    // The same request but for where it is read from, so read whole.
    let mut whole = kept.clone();
    if let Some(compile::analysis::Kind::Tran(tran)) = &mut whole.plan.analyses[0].kind {
        tran.read_from = MessageField::none();
    }
    let sessions = simulated(vec![whole, kept], "stored");
    let [whole, kept] = [&sessions[0][0], &sessions[1][0]];
    // Neither the stored nor the whole metered plot saves any synthetic
    // device-side `metered<k>_<terminal>` net voltage.
    for plot in [whole, kept] {
        assert!(
            plot.v("metered0_d", &[]).is_err(),
            "metered0_d should not be saved in the plot"
        );
        assert!(plot.v("iin", &[]).is_ok(), "circuit net iin must be saved");
    }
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
        (
            "currents",
            (|bench, dut, result| metered_currents(bench, dut, result)) as Read,
        ),
        ("voltages", |bench, dut, result| {
            metered_voltages(bench, dut, result)
        }),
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

/// The conditions of the mirror's use at `supplies` of the nominal, each
/// MOSFET corner with each passive corner.
fn use_at(hooks: &Fixed) -> Vec<signoff_readings::Condition> {
    let given = given(None);
    conditions(&given, Some(hooks), || given.tech()).expect("the conditions")
}

/// The published condition of `condition`, every field of it.
fn condition_of(condition: &signoff_readings::Condition) -> published::Condition {
    published::Condition {
        corner: condition.corner.clone(),
        passive_corner: condition.passive_corner.clone(),
        temperature_c: condition.temperature_c,
        supply_scale: condition.supply_scale,
        vdd: condition.vdd,
        described: condition.described.clone(),
        ..Default::default()
    }
}

/// What the pool publishes of its entries names, of each activity at each
/// condition of the use, in its order, the logical entry and the stored
/// entry that simulates it: the conditions that differ only in their
/// passive corner, five of them, share one stored entry, which is simulated
/// at the first of them, and which publishes the activity and that
/// condition; and each stored entry stands for those conditions alone. A DC
/// state's entries it leaves out, its stored entries' ids skipped; two
/// activities each have their own entries; the bytes that the measurements
/// publish are the message's; and a pool that plans nothing publishes
/// nothing.
#[test]
fn a_stored_entry_publishes_the_conditions_that_it_stands_for() {
    let mut hooks = Fixed::of(&["rest"], &["cycling", "idling"]);
    hooks.lifetime = Ok(crate::pools_testing::lifetime(125.0, &[0.9, 1.0]));
    let at = use_at(&hooks);
    assert_eq!(at.len(), 50);
    let dut = mirror();
    let pooled = super::pooled(Some(&hooks), &dut, &at, &gf180_facts());
    assert_eq!((pooled.logical.len(), pooled.stored.len()), (150, 30));
    let found = entries_of(Some(&hooks), &dut, &pooled).expect("the entries");
    assert_eq!(
        found
            .activities
            .iter()
            .map(|activity| activity.name.as_str())
            .collect::<Vec<_>>(),
        ["cycling", "idling"]
    );
    // Each activity at each condition, in the use's order.
    let mut members: BTreeMap<String, Vec<(String, published::Condition)>> = BTreeMap::new();
    for activity in &found.activities {
        assert_eq!(activity.conditions.len(), at.len(), "{}", activity.name);
        for (place, (published, condition)) in activity.conditions.iter().zip(&at).enumerate() {
            let index = pooled
                .logical
                .iter()
                .position(|entry| entry.id == published.logical)
                .expect("a logical entry");
            let entry = &pooled.logical[index];
            assert_eq!(entry.measure, Measure::Period(activity.name.clone()));
            assert_eq!(&entry.condition, condition, "{} at {place}", activity.name);
            assert_eq!(
                published.condition.as_option(),
                Some(&condition_of(condition))
            );
            assert_eq!(published.stored, stored_id(pooled.of[index]));
            members
                .entry(published.stored.clone())
                .or_default()
                .push((activity.name.clone(), condition_of(condition)));
        }
    }
    // Each stored entry of an activity, in their order, the DC state's
    // skipped: of each supply, the state's and each activity's, five
    // MOSFET corners each.
    let ids: Vec<&str> = found.stored.iter().map(|s| s.id.as_str()).collect();
    let expected: Vec<String> = (0..30).filter(|k| k % 3 != 0).map(stored_id).collect();
    assert_eq!(ids, expected);
    for stored in &found.stored {
        let k: usize = stored.id["bench/".len()..].parse().expect("its position");
        let own = pooled.own(k);
        assert_eq!(own.measure, Measure::Period(stored.activity.clone()));
        let simulated = condition_of(&own.condition);
        assert_eq!(stored.condition.as_option(), Some(&simulated));
        // The conditions that it stands for, which differ only in their
        // passive corner, the first its own.
        let standing = &members[&stored.id];
        let passives: Vec<&str> = standing
            .iter()
            .map(|(_, condition)| condition.passive_corner.as_str())
            .collect();
        assert_eq!(passives, ALL_PASSIVE_CORNERS, "{}", stored.id);
        assert_eq!(standing[0], (stored.activity.clone(), simulated.clone()));
        for (activity, condition) in standing {
            assert_eq!(activity, &stored.activity);
            let same = |c: &published::Condition| {
                (
                    c.corner.clone(),
                    c.temperature_c.to_bits(),
                    c.supply_scale.to_bits(),
                    c.vdd.to_bits(),
                )
            };
            assert_eq!(same(condition), same(&simulated));
        }
        assert_eq!(
            standing.len(),
            pooled.stored[k].len(),
            "{}: the conditions that its group holds",
            stored.id
        );
    }
    let measured = Electromigration {
        hooks: Some(Box::new(hooks.clone())),
        dut: (&dut).into(),
        metering: Metering::All,
    };
    let bytes = measured.published(&pooled).expect("the bytes");
    assert_eq!(
        ElectromigrationEntries::decode_from_slice(&bytes).expect("the message"),
        found
    );
    // Of a pool that plans nothing, nothing.
    assert_eq!(
        entries_of(None, &dut, &Pooled::apart(Vec::new())),
        Ok(ElectromigrationEntries::default())
    );
}

/// The nested stack in testing.rs's pulsed bench, its activity "cycling"
/// at the use's first condition alone, and the pool's catalog of it, one
/// stored entry.
fn nested_pool() -> (Fixed, Package, Pooled) {
    let hooks = Fixed {
        bench: pulsing(),
        ..Fixed::of(&[], &["cycling"])
    };
    let dut = nested();
    let pooled = super::pooled(Some(&hooks), &dut, &planned_at(1), &gf180_facts());
    assert_eq!(pooled.stored.len(), 1);
    (hooks, dut, pooled)
}

/// The paths that the nested stack's one stored entry publishes, each with
/// what its simulation keeps of it: `(path, net)` or `(path, source)`.
fn published_paths(found: &ElectromigrationEntries) -> Vec<(String, path::Vector)> {
    let [stored] = found.stored.as_slice() else {
        panic!("one stored entry: {:?}", found.stored)
    };
    stored
        .paths
        .iter()
        .map(|found| {
            (
                found.path.clone(),
                found.vector.clone().expect("its vector"),
            )
        })
        .collect()
}

/// Each path into the block that the stored entry publishes is a net or a
/// source of its metered testbench that the stage's index binds, through
/// which its reader finds the plot's vector: a net inside the block,
/// "DUT/X1/mid", each device's terminal current, "DUT/X1/M1.d", and the
/// voltage at each terminal but a body and at each pin of an instance inside
/// the block, "DUT/X1.iin", the net that it is on
/// (proposals/done/names_and_terminals.md, step 5), among them. The testbench's
/// ground, which a port of the block is on, has no binding, as no vector
/// holds it.
#[test]
fn each_published_path_is_bound_in_the_stages_index() {
    let (hooks, dut, pooled) = nested_pool();
    let found = entries_of(Some(&hooks), &dut, &pooled).expect("the entries");
    let paths = published_paths(&found);
    let net = |name: &str| path::Vector::Net(name.to_string());
    let source = |name: &str| path::Vector::Source(name.to_string());
    let reading = |name: &str| path::Vector::Reading(name.to_string());
    let mut expected = vec![
        ("DUT/X1/mid".to_string(), net("DUT.X1.mid")),
        ("DUT/iin".to_string(), net("iin")),
        ("DUT/vss".to_string(), net("gnd")),
    ];
    for (k, device) in ["M1", "M2"].iter().enumerate() {
        for terminal in ["d", "g", "s", "b"] {
            expected.push((
                format!("DUT/X1/{device}.{terminal}"),
                source(&format!("VMETERED{k}_{terminal}")),
            ));
        }
    }
    for (path, net) in [
        ("DUT/X1/M1.d", "iin"),
        ("DUT/X1/M1.g", "iin"),
        ("DUT/X1/M1.s", "DUT.X1.mid"),
        ("DUT/X1/M2.d", "DUT.X1.mid"),
        ("DUT/X1/M2.g", "DUT.X1.mid"),
        ("DUT/X1/M2.s", "gnd"),
        ("DUT/X1.iin", "iin"),
        ("DUT/X1.vss", "gnd"),
    ] {
        expected.push((path.to_string(), reading(net)));
    }
    assert_eq!(paths, expected);
    let measured = Electromigration {
        hooks: Some(Box::new(hooks)),
        dut: (&dut).into(),
        metering: Metering::All,
    };
    let stage = plan_stage(
        &Catalog::new(&pooled, &measured, DcTerminalsState::FULL_NAME),
        "pool",
        &[],
        None,
        &no_stages(),
        2,
        0,
    )
    .expect("the stage");
    let output = compiled(&stage.simulations, gf180_config_without(&[]), gf180_facts())
        .expect("the stage compiled");
    let [located] = output.compiled.simulations.as_slice() else {
        panic!("one simulation")
    };
    let bindings = &output.compiled.bindings[located.bindings as usize];
    let bound = |of: &[index_rust_proto::ledare::sim::Bound], name: &str| {
        of.iter().any(|found| found.name == [name.to_string()])
    };
    for (path, vector) in &paths {
        match vector {
            path::Vector::Net(name) | path::Vector::Reading(name) if name == "gnd" => {
                assert!(!bound(&bindings.nets, name), "{path}: the ground")
            }
            path::Vector::Net(name) | path::Vector::Reading(name) => {
                assert!(bound(&bindings.nets, name), "{path}: {name}")
            }
            path::Vector::Source(name) => {
                assert!(bound(&bindings.sources, name), "{path}: {name}")
            }
            path::Vector::Sources(_) | path::Vector::Mean(_) => {
                panic!("{path}: an extraction's")
            }
        }
    }
}

/// Each path that the stored entry publishes names its vector in the stored
/// plot, as its reader finds it through the stage's index: simulated by the
/// solver's kernel, a terminal's current is the series that the check reads
/// of it (`metered_currents`), a net inside the block, "DUT/X1/mid", the
/// voltage of the nets of the terminals on it, the ground 0 V.
#[test]
fn physics_each_published_path_names_its_vector_in_the_stored_plot() {
    let (hooks, dut, pooled) = nested_pool();
    let found = entries_of(Some(&hooks), &dut, &pooled).expect("the entries");
    let Start::Once(simulations) = start(&hooks, &dut, pooled.own(0)).expect("the stage") else {
        panic!("an activity's one stage")
    };
    let sessions = simulated(simulations, "published");
    let plot = &sessions[0][0];
    let bench = hooks.bench.clone();
    let currents = metered_currents(&bench, &dut, plot).expect("the currents");
    let volts = metered_voltages(&bench, &dut, plot).expect("the voltages");
    let series = |device: &str, terminal: &str, of: &Terminals<Vec<f64>>| -> Vec<f64> {
        of.get(&device.to_string())
            .and_then(|terminals| terminals.get(&terminal.to_string()))
            .cloned()
            .expect("the terminal's series")
    };
    let mut read = 0;
    for (path, vector) in published_paths(&found) {
        match vector {
            path::Vector::Sources(_) | path::Vector::Mean(_) => {
                panic!("{path}: an extraction's")
            }
            path::Vector::Source(name) => {
                let (device, terminal) =
                    path["DUT/X1/".len()..].split_once('.').expect("a terminal");
                let found = reals_of(plot.i(&name).expect("the current"));
                assert_eq!(
                    found,
                    series(&format!("XX1.{device}"), terminal, &currents),
                    "{path}"
                );
                read += 1;
            }
            path::Vector::Net(name) | path::Vector::Reading(name) => {
                let found = reals_of(plot.v(&name, &[]).expect("the voltage"));
                // A terminal on the net, whose 0 V source holds its own net
                // at the same voltage: of a terminal's voltage, the terminal
                // itself.
                let on = match path.as_str() {
                    "DUT/X1/mid" | "DUT/X1/M1.s" | "DUT/X1/M2.d" | "DUT/X1/M2.g" => ("XX1.M2", "d"),
                    "DUT/iin" | "DUT/X1/M1.d" | "DUT/X1/M1.g" | "DUT/X1.iin" => ("XX1.M1", "d"),
                    "DUT/vss" | "DUT/X1/M2.s" | "DUT/X1.vss" => ("XX1.M2", "s"),
                    other => panic!("a net of no terminal: {other}"),
                };
                let terminal = series(on.0, on.1, &volts);
                assert_eq!(found.len(), terminal.len(), "{path}");
                for (a, b) in found.iter().zip(&terminal) {
                    assert!(
                        (a - b).abs() <= 1e-6,
                        "{path}: {a} where its terminal's is {b}"
                    );
                }
                if name == "gnd" {
                    assert!(found.iter().all(|&v| v == 0.0), "{path}: the ground");
                }
                read += 1;
            }
        }
    }
    assert_eq!(read, 19);
}

/// Under `Metering::ResistorsOnly` (circuit-only sign-off), a MOSFET-only block
/// inserts zero 0 V meter sources, omits `unsaved_nets`, keeps `Tran.solver` at
/// `SOLVER_UNSPECIFIED` (KLU), still keeps MOSFET channel currents, and publishes
/// no `Source` paths; a block with a `PdkResistor` meters only that resistor
/// and selects SPARSE.
#[test]
fn circuit_only_metering_uses_klu_without_resistors_and_sparse_with_resistors() {
    let dut = nested();
    let condition = planned_at(1).remove(0);
    let period = Period {
        fixture: compile::Fixture {
            testbench: MessageField::some(pulsing()),
            ..Default::default()
        },
        step_s: 10e-12,
        max_step_s: None,
        start_s: 7e-9,
        stop_s: 9e-9,
    };
    let unmetered = metered_transient_with_mode(&period, &dut, &condition, Metering::ResistorsOnly)
        .expect("unmetered transient");
    assert_eq!(
        solver_of(&unmetered),
        compile::tran::Solver::SOLVER_UNSPECIFIED
    );
    assert!(unmetered.plan.unsaved_nets.is_empty());
    assert_eq!(unmetered.plan.kept.len(), 2);
    let (hooks, _, pooled) = nested_pool();
    let entries = entries_of_with_mode(Some(&hooks), &dut, &pooled, Metering::ResistorsOnly)
        .expect("entries");
    assert!(
        published_paths(&entries)
            .iter()
            .all(|(_, v)| !matches!(v, path::Vector::Source(_)))
    );

    // Adding a PDK resistor puts only the resistor through 0 V meters and
    // selects SPARSE.
    let mut resistive = mirror();
    if let Some(module::Body::Netlist(netlist)) = &mut resistive.modules[0].body {
        netlist.devices.push(Device {
            name: "R1".to_string(),
            kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                a: "iout".to_string(),
                b: "vss".to_string(),
                body: "vss".to_string(),
                cell: "ppolyf_u_1k".to_string(),
                device_class: "poly_high".to_string(),
                width_nm: 1000,
                length_nm: 10000,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let res_period = Period {
        fixture: compile::Fixture {
            testbench: MessageField::some(fed(&resistive)),
            ..Default::default()
        },
        step_s: 10e-12,
        max_step_s: None,
        start_s: 7e-9,
        stop_s: 9e-9,
    };
    let res_sim =
        metered_transient_with_mode(&res_period, &resistive, &condition, Metering::ResistorsOnly)
            .expect("resistor transient");
    assert_eq!(solver_of(&res_sim), compile::tran::Solver::SPARSE);
    assert_eq!(
        res_sim.plan.unsaved_nets,
        vec!["metered2_a", "metered2_b", "metered2_body"]
    );
    assert_eq!(res_sim.plan.kept.len(), 2);
}

/// Physics check on real ngspice: a circuit-only MOSFET-only transient
/// (`Metering::ResistorsOnly`, solved on KLU with zero `VMETERED*` sources)
/// saves zero `vmetered*` / `metered*` vectors while matching the fully
/// metered SPARSE transient's terminal voltages and MOSFET channel currents;
/// and a mixed MOSFET + `PdkResistor` block under `Metering::ResistorsOnly`
/// solves on SPARSE with only the resistor metered, matching `Metering::All`'s
/// resistor currents, terminal voltages, and MOSFET channel currents.
#[test]
fn physics_circuit_only_transient_matches_metered_voltages_channels_and_resistor_currents() {
    let condition = planned_at(1).remove(0);

    // 1. MOSFET-only nested block: KLU (unmetered) vs SPARSE (all metered).
    let dut = nested();
    let bench_pkg = pulsing();
    let act = Period {
        fixture: compile::Fixture {
            testbench: MessageField::some(bench_pkg.clone()),
            ..Default::default()
        },
        step_s: 10e-12,
        max_step_s: Some(50e-12),
        start_s: 5e-9,
        stop_s: 10e-9,
    };
    let full_sim =
        metered_transient_with_mode(&act, &dut, &condition, Metering::All).expect("full");
    let circuit_sim = metered_transient_with_mode(&act, &dut, &condition, Metering::ResistorsOnly)
        .expect("circuit");
    assert_eq!(solver_of(&full_sim), compile::tran::Solver::SPARSE);
    assert_eq!(
        solver_of(&circuit_sim),
        compile::tran::Solver::SOLVER_UNSPECIFIED
    );
    let sessions = simulated(vec![full_sim, circuit_sim], "circuit_only_mos");
    let (full_plot, circuit_plot) = (&sessions[0][0], &sessions[1][0]);
    assert!(
        circuit_plot
            .names()
            .iter()
            .all(|name| !name.contains("vmetered") && !name.contains("metered")),
        "unexpected meter vector in circuit-only plot: {:?}",
        circuit_plot.names()
    );
    assert!(
        metered_currents_with_mode(&bench_pkg, &dut, circuit_plot, Metering::ResistorsOnly)
            .expect("empty currents")
            .is_empty()
    );
    let full_v = metered_voltages(&bench_pkg, &dut, full_plot).expect("full v");
    let circuit_v = metered_voltages(&bench_pkg, &dut, circuit_plot).expect("circuit v");
    let full_ch = channels_of(&bench_pkg, &dut, full_plot, 5e-9, 10e-9).expect("full ch");
    let circuit_ch = channels_of(&bench_pkg, &dut, circuit_plot, 5e-9, 10e-9).expect("circuit ch");
    assert_eq!(full_ch.channels.len(), 2);
    assert_eq!(circuit_ch.channels.len(), 2);
    for (dev, full_terms) in full_v.iter() {
        let circ_terms = circuit_v.get(dev).expect("device");
        for (term, f_vals) in full_terms.iter() {
            let c_vals = circ_terms.get(term).expect("terminal");
            let f_max = f_vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let c_max = c_vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            assert!(
                (f_max - c_max).abs() < 1e-4,
                "{dev}.{term}: full peak {f_max} vs circuit-only {c_max}"
            );
        }
    }
    for (dev, f_ch) in full_ch.channels.iter() {
        let c_ch = circuit_ch.channels.get(dev).expect("channel");
        let f_max = f_ch.amperes.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
        let c_max = c_ch.amperes.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
        assert!(f_max > 1e-6, "{dev}: expected nonzero channel current");
        assert!(
            (f_max - c_max).abs() / f_max < 1e-3,
            "{dev} channel peak: full {f_max} vs circuit-only {c_max}"
        );
    }

    // 2. Mixed MOSFET + PdkResistor block: only the resistor is metered.
    let mut mixed = mirror();
    if let Some(module::Body::Netlist(netlist)) = &mut mixed.modules[0].body {
        netlist.devices.push(Device {
            name: "R1".to_string(),
            kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                a: "iout".to_string(),
                b: "vss".to_string(),
                body: "vss".to_string(),
                cell: "ppolyf_u_1k".to_string(),
                device_class: "poly_high".to_string(),
                width_nm: 1000,
                length_nm: 10000,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let mixed_bench = fed(&mixed);
    let mixed_act = Period {
        fixture: compile::Fixture {
            testbench: MessageField::some(mixed_bench.clone()),
            ..Default::default()
        },
        step_s: 10e-12,
        max_step_s: Some(50e-12),
        start_s: 1e-9,
        stop_s: 2e-9,
    };
    let full_mixed =
        metered_transient_with_mode(&mixed_act, &mixed, &condition, Metering::All).expect("full");
    let circuit_mixed =
        metered_transient_with_mode(&mixed_act, &mixed, &condition, Metering::ResistorsOnly)
            .expect("circuit");
    assert_eq!(solver_of(&circuit_mixed), compile::tran::Solver::SPARSE);
    let mixed_sessions = simulated(vec![full_mixed, circuit_mixed], "circuit_only_res");
    let (fm_plot, cm_plot) = (&mixed_sessions[0][0], &mixed_sessions[1][0]);
    assert!(
        cm_plot
            .names()
            .iter()
            .all(|n| !n.contains("vmetered0_") && !n.contains("vmetered1_")),
        "MOSFET meters present in circuit-only mixed plot: {:?}",
        cm_plot.names()
    );
    let fm_i = metered_currents(&mixed_bench, &mixed, fm_plot).expect("full i");
    let cm_i = metered_currents_with_mode(&mixed_bench, &mixed, cm_plot, Metering::ResistorsOnly)
        .expect("res i");
    assert_eq!(cm_i.keys().collect::<Vec<_>>(), vec!["R1"]);
    let f_ra = fm_i
        .get(&"R1".to_string())
        .unwrap()
        .get(&"a".to_string())
        .unwrap();
    let c_ra = cm_i
        .get(&"R1".to_string())
        .unwrap()
        .get(&"a".to_string())
        .unwrap();
    let f_peak = f_ra.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    let c_peak = c_ra.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    assert!(f_peak > 1e-5, "expected nonzero resistor current");
    assert!(
        (f_peak - c_peak).abs() / f_peak < 1e-4,
        "R1.a peak: full {f_peak} vs circuit-only {c_peak}"
    );
    let cm_ch = channels_of(&mixed_bench, &mixed, cm_plot, 1e-9, 2e-9).expect("mixed ch");
    assert_eq!(cm_ch.channels.len(), 2);
}

/// The drawn block of testing.rs, its extraction and hooks of an activity whose
/// bench places it.
fn drawn_hooks() -> (Fixed, Package, Extraction) {
    let dut = divided();
    let placed = flat_devices(&dut).expect("the block's devices");
    let mut extracted = Extraction::of(&drawn(), &dut, &placed).expect("the extraction");
    extracted.pex = Some(Pex {
        used: Level::REDUCED.into(),
        extracted_nodes: 9,
        simulated_nodes: 7,
        ..Default::default()
    });
    let hooks = Fixed {
        bench: bench(
            "divided_bench",
            &dut,
            &["gnd", "in"],
            vec![instance("DUT", "divided", &[("iin", "in"), ("vss", "gnd")])],
            vec![vsource("VIN", "in", "gnd", dc(3.3))],
        ),
        ..Fixed::of(&["rest"], &["cycling"])
    };
    (hooks, dut, extracted)
}

/// A pool of an extraction groups the passive corners that its schematic's
/// would, though its testbenches are of cards: of a block with a resistor of
/// the PDK's, three entries of the five; and it publishes that it simulates the
/// extraction, how far its wiring is reduced, and each path by its units'
/// vectors, which the stage's index binds.
#[test]
fn an_extractions_pool_groups_and_publishes_its_units() {
    let (hooks, dut, extracted) = drawn_hooks();
    let under = Under {
        circuit: &dut,
        extracted: Some(&extracted),
    };
    let at = use_at(&hooks);
    let pooled = super::pooled(Some(&hooks), under, &at, &gf180_facts());
    let schematic = super::pooled(Some(&hooks), &dut, &at, &gf180_facts());
    assert_eq!((pooled.logical.len(), pooled.stored.len()), (50, 30));
    assert_eq!(pooled.stored, schematic.stored);
    let found = entries_of(Some(&hooks), under, &pooled).expect("the entries");
    assert!(found.extracted);
    assert_eq!(found.pex.as_option(), extracted.pex.as_ref());
    let measured = Electromigration {
        hooks: Some(Box::new(hooks.clone())),
        dut: under,
        metering: Metering::All,
    };
    let stage = plan_stage(
        &Catalog::new(&pooled, &measured, DcTerminalsState::FULL_NAME),
        "pool",
        &[],
        None,
        &no_stages(),
        2,
        0,
    )
    .expect("the stage");
    let output = compiled(&stage.simulations, gf180_config_without(&[]), gf180_facts())
        .expect("the stage compiled");
    // The first activity's, after the DC state's.
    let stored = &found.stored[0];
    let position: usize = stored.id["bench/".len()..].parse().expect("its position");
    let located = &output.compiled.simulations[position];
    let bindings = &output.compiled.bindings[located.bindings as usize];
    let bound = |of: &[index_rust_proto::ledare::sim::Bound], name: &str| {
        of.iter().any(|found| found.name == [name.to_string()])
    };
    let (mut sums, mut means) = (0, 0);
    for found in &stored.paths {
        match found.vector.as_ref().expect("its vector") {
            path::Vector::Net(net) => assert!(bound(&bindings.nets, net), "{net}"),
            path::Vector::Sources(each) => {
                sums += 1;
                for source in &each.sources {
                    assert!(bound(&bindings.sources, source), "{source}");
                }
            }
            path::Vector::Mean(each) => {
                means += 1;
                for term in &each.terms {
                    assert!(bound(&bindings.nets, &term.net), "{}", term.net);
                }
            }
            path::Vector::Source(_) | path::Vector::Reading(_) => {
                panic!("{}: a schematic's", found.path)
            }
        }
    }
    // M1's four terminals and R1's three; and all of them but the bodies.
    assert_eq!((sums, means), (7, 5));
}
