// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! symmetry_plan.rs's tests, each naming the Python case that it replaces:
//! calibration_test.py's planning cases, operating_point_test.py's
//! calibration conditions, chunks and DC state, and mirror_test.py's
//! `PlannerTest`. Every result is asserted whole, against what the fixture
//! states, and every refusal by its class and words.
//!
//! calibration_test.py's `test_only_this_batchs_samples_are_simulated`
//! retires with calibration.py's `batch`: a pool simulates each session
//! once, in a solver action of its own, and no action owns a batch of
//! samples. The reduction's cases are symmetry_readings_tests.rs's.

use std::collections::BTreeMap;

use buffa::{Message, MessageField};
use calibration_rust_proto::ledare::calibration_batch::Difference;
use calibration_rust_proto::ledare::calibration_plan::{
    Calibration as Requested, TerminalCurrents, TerminalVoltages,
};
use calibration_rust_proto::ledare::{CalibrationBatch, CalibrationPlan, CalibrationState};
use circuit_rust_proto::ledare::match_group::Electrical;
use circuit_rust_proto::ledare::{Device, Package, module};
use compile_rust_proto::ledare::sim as compile;
use preparation_rust_proto::ledare::spec::WorkflowState;
use quantity_rust_proto::ledare::Quantity;
use spec_decode::stages::Stages;
use symmetry_readings_rust_proto::ledare::SymmetryReadings;

use super::{
    Calibration, Catalog, STATE, calibration_state, identity_digest, nominal, op, overrides,
    plan_bytes, plan_digest, session_seeds, session_size, state_bytes,
};
use crate::symmetry_readings::{calibration_part, reduce};
use crate::symmetry_testing::{
    Fixed, Hooks, a_sample_a_session, array, bank, bank_currents, cells, chain, fed, given, lower,
    mirror, mirror_bank, operating_point, pdk, poly, runfile, terminals, unit_of_member, words,
};
use signoff_prepared::Process;
use signoff_prepared::{
    Measurement, Next, Simulation, Stage, Start, data_of, plan_stage, value_error,
};
use upb_maps::upb_order;

/// The calibration of `package`, extracted as `spice`, on `pdk`, of the
/// spec's `hooks`, `samples` samples a unit, Ledare's estimates `estimates`.
fn calibration(
    pdk: &Process,
    package: &Package,
    spice: &str,
    hooks: Option<Hooks>,
    samples: u32,
    estimates: Vec<Vec<u8>>,
) -> Calibration {
    Calibration::of(
        &given(pdk, package, spice, estimates),
        pdk.clone(),
        package.clone(),
        hooks.map(|hooks| Box::new(hooks) as Box<dyn signoff_measure::hooks::HooksSource>),
        samples,
    )
    .expect("the calibration")
}

/// gf180mcuD's estimates of a mismatch, each the part that programs read.
fn gf180_estimates() -> Vec<Vec<u8>> {
    vec![runfile("GF180MCUD_ESTIMATED_RESISTOR_MISMATCH")]
}

/// A pool of no stage, of a plan that simulated nothing.
fn no_stages() -> Stages {
    // SAFETY: no directory, which nothing writes.
    unsafe { Stages::new(Vec::new(), Vec::new(), Vec::new()) }.expect("no stages")
}

/// The first stage of `next` on `pdk`.
fn first_stage(next: Next, _pdk: &Process) -> Stage {
    plan_stage(&Fixed(next), "identity", &[], None, &no_stages(), 3, 0).expect("the stage")
}

/// The stage `stage` of the PDK `pdk`, its samples' fixtures `name`'s,
/// compiled as the ngspice simulator's compile program compiles it, given
/// the PDK's estimates: of gf180mcuD, its resistors' mismatch and each
/// finger's stress.
fn compiled(pdk: &Process, name: &str, stage: &Stage) -> batch_compile::StageOutput {
    let estimates = if name == "gf180mcuD" {
        [
            "GF180MCUD_ESTIMATED_RESISTOR_MISMATCH",
            "GF180MCUD_STRESS_COEFFICIENTS",
        ]
        .iter()
        .map(|variable| estimates::parsed(name, &runfile(variable)).unwrap())
        .collect()
    } else {
        Vec::new()
    };
    let config = batch_compile::PdkConfig {
        pdk: pdk.descriptor.clone(),
        simulation: crate::symmetry_testing::config(name),
        cards: crate::symmetry_testing::cards(name),
        cell_devices: sim_compile::deck::load_cell_devices(&runfile(&format!(
            "{}_CELL_DEVICES",
            name.to_uppercase()
        )))
        .unwrap(),
        facts: Some(pdk.facts.clone()),
        estimates,
    };
    batch_compile::compile_stage(&config, &stage.simulations, 0, None).unwrap()
}

/// The first stage's simulations, of a Step.
fn started(start: &Start) -> &[Simulation] {
    match start {
        Start::Step { simulations, .. } => simulations,
        Start::Once(_) => panic!("once, not a step"),
    }
}

/// The steps' simulations, of a Step.
fn simulations(next: &Next) -> &[Simulation] {
    match next {
        Next::Step { simulations, .. } => simulations,
        Next::Done { .. } => panic!("done, not a step"),
    }
}

/// A unit of `member`, a resistor or a capacitor (mirror.py's `unit_of`).
fn unit_of(member: &Device) -> Device {
    signoff_symmetry::groups::unit_of(member)
}

/// A plan's state at `phase`, of `plan`.
fn state(phase: u32, plan: &CalibrationPlan) -> CalibrationState {
    CalibrationState {
        phase,
        plan: MessageField::some(plan.clone()),
        ..Default::default()
    }
}

/// Replaces calibration_test.py's
/// `test_requests_are_deduplicated_and_comparisons_are_unchanged`: the four
/// MOSFETs of two groups, each at 5 uA, ask for one unit's spread, once; the
/// samples' differences, reduced, are the spread that the report's
/// comparison of the groups holds the drops to, the lower bound of the
/// population's.
#[test]
fn requests_are_deduplicated_and_comparisons_are_unchanged() {
    let pdk = a_sample_a_session(&pdk("gf180mcuD"));
    let (bank, spice) = bank(&pdk);
    let found = calibration(
        &pdk,
        &bank,
        &spice,
        Some(Hooks::typical("biased", bank.clone())),
        19,
        vec![],
    );
    let currents = terminals(&bank_currents(5e-6));
    let voltages = terminals(&BTreeMap::new());
    let plan = found.plan(Some((&currents, &voltages))).unwrap();
    let unit = unit_of_member(&pdk, 2000);
    let mut expected = CalibrationPlan {
        identity_digest: identity_digest(
            &pdk,
            &bank,
            &crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice),
            None,
        ),
        samples: 19,
        has_operating_point: true,
        calibrations: vec![Requested {
            unit: MessageField::some(unit.clone()),
            amperes: 5e-6,
            ..Default::default()
        }],
        ..Default::default()
    };
    for (device, amperes) in bank_currents(5e-6) {
        expected.currents.insert(
            device,
            TerminalCurrents {
                amperes,
                ..Default::default()
            },
        );
    }
    assert_eq!(plan, expected);
    // Each sample's difference, k^2 * 10 uV, reduced to the lower 95 % bound
    // of their spread.
    let volts: Vec<f64> = (1..=19).map(|k| f64::from(k * k) * 1e-5).collect();
    let batch = CalibrationBatch {
        plan_digest: plan_digest(&plan),
        batch_count: 1,
        differences: (1..=19)
            .map(|k| Difference {
                calibration_index: 0,
                sample: k,
                volts: volts[k as usize - 1],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let reduced = reduce(
        &plan,
        &[batch],
        &pdk,
        &bank,
        &crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice),
        None,
    )
    .unwrap();
    let samples: Vec<Quantity> = volts
        .iter()
        .map(|&v| Quantity {
            value: Some(v),
            unit: Some("V".to_string()),
            ..Default::default()
        })
        .collect();
    let bound = expectations::statistics::sigma(&samples).unwrap().0.lower;
    assert_eq!(reduced.sigmas, vec![((unit.encode_to_vec(), 5e-6), bound)]);
    // The report's comparison of the groups at that calibration.
    let mut readings = SymmetryReadings {
        netlist: MessageField::some(found.netlist().unwrap()),
        ..Default::default()
    };
    calibration_part(&reduced, &mut readings);
    let report =
        signoff_symmetry::report::report(&bank, &pdk, &found.evidence, &readings, None).unwrap();
    let held: Vec<(String, f64, f64)> = report
        .groups
        .iter()
        .flat_map(|group| {
            group
                .rules
                .iter()
                .map(|rule| (group.group.clone(), rule.finger_current, rule.unit_sigma))
        })
        .collect();
    assert_eq!(
        held,
        vec![
            ("M0+M1".to_string(), 5e-6, bound),
            ("M2+M3".to_string(), 5e-6, bound),
        ]
    );
}

/// Replaces calibration_test.py's
/// `test_declared_and_serial_calibration_requests_match`, on both PDKs: the
/// samples of a MOSFET's units and a resistor's, 35 each, are the nominal
/// condition's with each sample and its complete session of 32 seeds,
/// 1..32 and 33..64, a session's samples one request; the units' requests
/// four, each dealt mismatch.
#[test]
fn declared_requests_use_complete_32_seed_chunks() {
    for name in ["sky130A", "gf180mcuD"] {
        let pdk = pdk(name);
        let (bank, spice) = bank(&pdk);
        let found = calibration(
            &pdk,
            &bank,
            &spice,
            Some(Hooks::typical("biased", bank.clone())),
            35,
            vec![],
        );
        let currents = terminals(&bank_currents(5e-6));
        let voltages = terminals(&BTreeMap::new());
        let mut plan = found.plan(Some((&currents, &voltages))).unwrap();
        let resistor = unit_of(&poly(&pdk, "R", ["a", "b", "body"], 6000));
        plan.calibrations.push(Requested {
            passive: MessageField::some(resistor.clone()),
            ..Default::default()
        });
        let next = found.samples_of(plan.clone()).unwrap();
        // A MOSFET unit's samples deal none of the block's choices of the
        // simulator's estimates, a passive unit's all of them.
        let expected: Vec<Simulation> = [
            (
                false,
                signoff_measure::transform::unit_bench(&unit_of_member(&pdk, 2000), 5e-6).unwrap(),
            ),
            (
                true,
                signoff_measure::transform::passive_bench(&resistor).unwrap(),
            ),
        ]
        .into_iter()
        .flat_map(|(deals, testbench)| {
            (1..=35).map(move |sample| {
                let first = if sample <= 32 { 1 } else { 33 };
                Simulation {
                    fixture: compile::Fixture {
                        testbench: MessageField::some(testbench.clone()),
                        ..Default::default()
                    },
                    condition: compile::Condition {
                        sample,
                        mismatch: true,
                        session_seeds: (first..first + 32).collect(),
                        ..nominal()
                    },
                    plan: compile::Simulation {
                        analyses: vec![op()],
                        probes: vec![],
                        ..Default::default()
                    },
                    deals,
                }
            })
        })
        .collect();
        assert_eq!(
            next,
            Next::Step {
                simulations: expected,
                state: state_bytes(&state(2, &plan)),
            },
            "{name}"
        );
        let stage = first_stage(next, &pdk);
        let output = compiled(&pdk, name, &stage);
        let index = &output.compiled;
        let seeds: Vec<u32> = index.simulations.iter().map(|s| s.seed).collect();
        assert_eq!(
            seeds,
            [(1..=35).collect::<Vec<_>>(), (1..=35).collect()].concat()
        );
        let members: Vec<&index_rust_proto::ledare::sim::Member> = index
            .simulations
            .iter()
            .map(|s| &index.members[s.member as usize])
            .collect();
        assert!(members.iter().all(|m| m.set == "mismatch"), "{name}");
        // One session for each unit's chunk of 32 seeds.
        let sessions: Vec<&str> = members.iter().map(|m| m.session.as_str()).collect();
        for unit in [&sessions[..35], &sessions[35..]] {
            assert!(unit[..32].iter().all(|d| *d == unit[0]), "{name}");
            assert!(unit[32..].iter().all(|d| *d == unit[32]), "{name}");
            assert_ne!(unit[0], unit[32], "{name}");
        }
        assert_eq!(members[0].seeds, (1..=32).collect::<Vec<_>>(), "{name}");
        assert_eq!(members[32].seeds, (33..=64).collect::<Vec<_>>(), "{name}");
        assert_eq!(output.requests["mismatch"].len(), 4, "{name}");
        assert!(output.requests["ordinary"].is_empty(), "{name}");
        for (session, first) in [(sessions[0], 1), (sessions[32], 33)] {
            let request: request_rust_proto::ledare::toolbox::ngspice::SessionRequest =
                Message::decode_from_slice(&output.requests["mismatch"][session]).unwrap();
            let seeds: Vec<u32> = request
                .deck
                .lines()
                .filter_map(|line| line.strip_prefix("setseed "))
                .map(|seed| seed.parse().unwrap())
                .collect();
            assert_eq!(seeds, (first..first + 32).collect::<Vec<_>>(), "{name}");
        }
    }
}

/// Sample k's gate voltage of a unit's first device, against the second's
/// 0.5 V: k^2 * 10 uV above it, of the population's samples; NaN of a seed
/// past them, which a reduction that read it would carry.
fn gate(seed: u32) -> f64 {
    if seed > 67 {
        return f64::NAN;
    }
    0.5 + f64::from(seed * seed) * 1e-5
}

/// Replaces calibration_test.py's `test_sky130_sessions_stay_in_one_action`:
/// 67 samples on sky130A are three complete sessions of 32 seeds, 1..32,
/// 33..64 and 65..96, their requests three; each session's result read,
/// the last of its 32 seeds the first 3 alone, as the Python's last batch
/// measured 3 samples, the calibration is done, its batch whole, and its
/// reduction the population's.
#[test]
fn sky130_samples_are_three_complete_sessions() {
    let pdk = pdk("sky130A");
    for (sample, first) in [(1, 1), (32, 1), (33, 33), (64, 33), (65, 65), (67, 65)] {
        assert_eq!(
            session_seeds(&pdk.facts, sample),
            (first..first + 32).collect::<Vec<u32>>()
        );
    }
    let (bank, spice) = bank(&pdk);
    let found = calibration(
        &pdk,
        &bank,
        &spice,
        Some(Hooks::typical("biased", bank.clone())),
        67,
        vec![],
    );
    let currents = terminals(&bank_currents(5e-6));
    let voltages = terminals(&BTreeMap::new());
    let next = found.planned(Some((&currents, &voltages))).unwrap();
    assert_eq!(simulations(&next).len(), 67);
    let Next::Step { state, .. } = &next else {
        unreachable!("the samples' step");
    };
    let samples_state = WorkflowState {
        type_name: STATE.to_string(),
        payload: state.clone(),
        ..Default::default()
    };
    let stage = first_stage(next, &pdk);
    let output = compiled(&pdk, "sky130A", &stage);
    assert_eq!(output.requests["mismatch"].len(), 3);
    let index = &output.compiled;
    let invocation = &stage.plan.invocations[0];
    let mut starts: Vec<u32> = index
        .members
        .iter()
        .map(|m| m.seeds.first().copied().unwrap_or_default())
        .collect();
    starts.sort_unstable();
    starts.dedup();
    assert_eq!(starts, vec![1, 33, 65]);
    // Each session's result, as the solve program writes it, of each of its
    // simulations' seeds: each sample's plot, its vectors by the labels
    // that its bindings give its nets.
    let results = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
        .join("sky130_sessions");
    let _ = std::fs::remove_dir_all(&results);
    let directories: Vec<(String, std::path::PathBuf)> = ["ordinary", "mismatch"]
        .iter()
        .map(|set| (set.to_string(), results.join(set)))
        .collect();
    for located in &index.simulations {
        let member = &index.members[located.member as usize];
        let session = directories[1].1.join(&member.session);
        std::fs::create_dir_all(&session).unwrap();
        let bindings = &index.bindings[located.bindings as usize];
        let label = |net: &str| -> String {
            let bound = bindings
                .nets
                .iter()
                .find(|bound| bound.name == [net])
                .expect("the net's binding");
            // The label writer's spelling (sim_label::label), which this
            // crate doesn't link: parts joined by `/`, none of them escaped here.
            format!("v({})", bound.path.join("/"))
        };
        let (g1, g2) = (label("g1"), label("g2"));
        let file = &located.outputs.as_option().expect("its outputs").analyses[0];
        stages_testing::Plot::real(
            "op",
            &[(g1.as_str(), &[gate(located.seed)]), (g2.as_str(), &[0.5])],
        )
        .write(&session.join(file));
        let result = session_buffa_proto::ledare::sim::SessionResult {
            request_digest: member.session.clone(),
            ..Default::default()
        };
        std::fs::write(session.join("session.binpb"), result.encode_to_vec()).unwrap();
    }
    for (_, directory) in &directories {
        std::fs::create_dir_all(directory).unwrap();
    }
    // SAFETY: the test's own directories, which nothing else writes while
    // it reads them.
    let stages = unsafe {
        Stages::new(
            vec![output.compiled.clone()],
            vec![stage.simulations.clone()],
            directories,
        )
    }
    .unwrap();
    let sessions = data_of(invocation, &stages, &invocation.id).unwrap();
    assert_eq!(sessions.len(), 67);
    let Next::Done { state } = found.advance("bench/0", &samples_state, sessions).unwrap() else {
        panic!("the calibration done");
    };
    let terminal = calibration_state(&WorkflowState {
        type_name: STATE.to_string(),
        payload: state,
        ..Default::default()
    })
    .unwrap();
    let plan = terminal.plan.as_option().expect("the plan").clone();
    assert_eq!(plan.samples, 67);
    let volts: Vec<f64> = (1..=67).map(|k| gate(k) - 0.5).collect();
    assert_eq!(
        terminal,
        CalibrationState {
            phase: 3,
            plan: MessageField::some(plan.clone()),
            batch: MessageField::some(CalibrationBatch {
                plan_digest: plan_digest(&plan),
                batch_count: 1,
                differences: (1..=67u32)
                    .map(|k| Difference {
                        calibration_index: 0,
                        sample: k,
                        volts: volts[k as usize - 1],
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }),
            ..Default::default()
        }
    );
    let reduced = reduce(
        &plan,
        &[terminal.batch.as_option().unwrap().clone()],
        &pdk,
        &bank,
        &crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice),
        None,
    )
    .unwrap();
    let unit = plan.calibrations[0].unit.as_option().unwrap();
    assert_eq!(
        reduced.sigmas,
        vec![((unit.encode_to_vec(), 5e-6), lower(&volts, "V"))]
    );
}

/// The cells that the extraction was extracted from bind the pool and its
/// plan, as their bytes: of the same circuit and extraction, a unit given
/// another owner at the same place is another pool's and another plan's,
/// whose batches the readings refuse, and the same cells again the same;
/// the plan of no cells is bound as before the cells were read, and every
/// plan asks for what it asks, reduced alike.
#[test]
fn a_new_owner_at_the_same_place_is_another_pool() {
    let pdk = a_sample_a_session(&pdk("gf180mcuD"));
    let (bank, spice) = bank(&pdk);
    let extraction = crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice);
    let of = |drawn: Option<Vec<u8>>| {
        let mut found = given(&pdk, &bank, &spice, vec![]);
        found.cells = drawn;
        Calibration::of(
            &found,
            pdk.clone(),
            bank.clone(),
            Some(Box::new(Hooks::typical("biased", bank.clone()))),
            19,
        )
        .unwrap()
    };
    let place = [0, 0, 350, 5000];
    let none = of(None);
    let owned = of(Some(cells(&bank, &pdk, &[("R1", place)])));
    let again = of(Some(cells(&bank, &pdk, &[("R1", place)])));
    let other = of(Some(cells(&bank, &pdk, &[("R2", place)])));
    let currents = terminals(&bank_currents(5e-6));
    let voltages = terminals(&BTreeMap::new());
    let plan = |found: &Calibration| found.plan(Some((&currents, &voltages))).unwrap();
    assert_eq!(owned.identity, again.identity);
    assert_eq!(plan(&owned), plan(&again));
    assert_ne!(owned.identity, none.identity);
    assert_ne!(other.identity, owned.identity);
    assert_ne!(other.identity, none.identity);
    assert_eq!(
        plan(&none).identity_digest,
        identity_digest(&pdk, &bank, &extraction, None)
    );
    let digests = [&none, &owned, &other].map(|found| plan(found).identity_digest);
    assert_ne!(digests[0], digests[1]);
    assert_ne!(digests[1], digests[2]);
    assert_ne!(digests[0], digests[2]);
    // Apart from what binds it, each plan is the plan of no cells.
    let unbound = |mut found: CalibrationPlan| {
        found.identity_digest.clear();
        found
    };
    assert_eq!(unbound(plan(&owned)), unbound(plan(&none)));
    assert_eq!(unbound(plan(&other)), unbound(plan(&none)));
    let batch = |of: &CalibrationPlan| CalibrationBatch {
        plan_digest: plan_digest(of),
        batch_count: 1,
        differences: (1..=19u32)
            .map(|k| Difference {
                calibration_index: 0,
                sample: k,
                volts: f64::from(k) * 1e-5,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let reduced = |of: &Calibration, cells_of: &Calibration| {
        let planned = plan(of);
        reduce(
            &planned,
            &[batch(&planned)],
            &pdk,
            &bank,
            &extraction,
            cells_of.cells_sha256.as_deref(),
        )
    };
    assert_eq!(
        reduced(&owned, &owned).unwrap().sigmas,
        reduced(&none, &none).unwrap().sigmas
    );
    for (of, read) in [(&owned, &other), (&none, &owned), (&owned, &none)] {
        assert_eq!(
            words(&reduced(of, read).unwrap_err()),
            (
                "ValueError",
                "calibration plan belongs to another PDK, circuit, extraction or layout's cells"
            )
        );
    }
}

/// Replaces calibration_test.py's
/// `test_no_operating_point_and_off_groups_need_no_samples`: without a spec,
/// or of a spec that refuses DC states, the MOSFETs' groups need no
/// operating point that the pool measures, and the pool is empty; at a DC
/// state where every member is off, the plan asks for no unit, and the
/// calibration is done with its operating point and an empty batch.
#[test]
fn no_operating_point_and_off_groups_need_no_samples() {
    let pdk = pdk("gf180mcuD");
    let (bank, spice) = bank(&pdk);
    for hooks in [
        None,
        Some(Hooks::unbiased(
            "a fixture of the calibration: its block is never biased",
        )),
    ] {
        let found = calibration(&pdk, &bank, &spice, hooks, 19, vec![]);
        assert_eq!(found.catalog, Catalog::Empty);
        assert_eq!(found.ids(), Vec::<String>::new());
        assert_eq!(
            found.plan(None).unwrap(),
            CalibrationPlan {
                identity_digest: identity_digest(
                    &pdk,
                    &bank,
                    &crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice),
                    None
                ),
                samples: 19,
                ..Default::default()
            }
        );
    }
    let found = calibration(
        &pdk,
        &bank,
        &spice,
        Some(Hooks::typical("biased", bank.clone())),
        19,
        vec![],
    );
    let off = bank_currents(0.0);
    let (currents, voltages) = (terminals(&off), terminals(&BTreeMap::new()));
    let next = found.planned(Some((&currents, &voltages))).unwrap();
    let mut plan = CalibrationPlan {
        identity_digest: identity_digest(
            &pdk,
            &bank,
            &crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice),
            None,
        ),
        samples: 19,
        has_operating_point: true,
        ..Default::default()
    };
    for (device, amperes) in off.clone() {
        plan.currents.insert(
            device,
            TerminalCurrents {
                amperes,
                ..Default::default()
            },
        );
    }
    let batch = CalibrationBatch {
        plan_digest: plan_digest(&plan),
        batch_count: 1,
        ..Default::default()
    };
    assert_eq!(
        next,
        Next::Done {
            state: state_bytes(&CalibrationState {
                batch: MessageField::some(batch.clone()),
                ..state(2, &plan)
            }),
        }
    );
    let reduced = reduce(
        &plan,
        &[batch],
        &pdk,
        &bank,
        &crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice),
        None,
    )
    .unwrap();
    assert!(reduced.has_operating_point);
    assert_eq!(reduced.currents, off);
    assert!(reduced.sigmas.is_empty() && reduced.units.is_empty());
}

/// Replaces calibration_test.py's
/// `test_capacitors_units_without_an_operating_point`: a group of MIM
/// capacitors asks for its units' spread for its coupling without a DC
/// state, once for its one unit, which the pool samples at once, dealing
/// the estimates, its spread resting on the mismatch that Ledare reads from
/// the PDK's documented matching.
#[test]
fn capacitors_units_without_an_operating_point() {
    let pdk = pdk("gf180mcuD");
    let both = [
        Electrical::WIRING_DROP_MATCH,
        Electrical::EQUAL_COUPLING_PER_UNIT,
    ];
    let (array, spice) = array(&pdk, &both);
    let found = calibration(&pdk, &array, &spice, None, 19, gf180_estimates());
    assert_eq!(found.catalog, Catalog::Bench(None));
    let capacitor = match &array.modules[0].body {
        Some(module::Body::Netlist(netlist)) => netlist.devices[0].clone(),
        _ => unreachable!("a netlist"),
    };
    let plan = CalibrationPlan {
        identity_digest: identity_digest(
            &pdk,
            &array,
            &crate::symmetry_testing::bound_extraction(&pdk, &array, &spice),
            None,
        ),
        samples: 19,
        calibrations: vec![Requested {
            passive: MessageField::some(unit_of(&capacitor)),
            resting: "with the `mim` mismatch that Ledare reads from the PDK's documented \
                      matching"
                .to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(found.plan(None).unwrap(), plan);
    let next = found.start("bench/0").unwrap();
    let simulations = started(&next);
    assert_eq!(simulations.len(), 19);
    // The samples deal the block's choices of the simulator's estimates,
    // gf180mcuD's estimate of its poly resistors' mismatch, taken whole.
    let taken = found.taken().unwrap();
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].name, "estimated_resistor_mismatch");
    assert!(!taken[0].declined);
    assert!(!taken[0].figure.is_set());
    assert_eq!(
        simulations[18],
        Simulation {
            fixture: compile::Fixture {
                testbench: MessageField::some(
                    signoff_measure::transform::passive_bench(&unit_of(&capacitor)).unwrap()
                ),
                ..Default::default()
            },
            condition: compile::Condition {
                sample: 19,
                mismatch: true,
                session_seeds: (1..=32).collect(),
                ..nominal()
            },
            plan: compile::Simulation {
                analyses: signoff_measure::transform::passive_analyses(&unit_of(&capacitor))
                    .unwrap(),
                probes: vec![],
                ..Default::default()
            },
            deals: true,
        }
    );
}

/// Replaces calibration_test.py's `test_capacitors_in_series_plan_no_units`:
/// three capacitors in series share no net that every member is on, so
/// their coupling compares nothing; without a DC state, the plan asks for
/// no unit and the pool is empty.
#[test]
fn capacitors_in_series_plan_no_units() {
    let pdk = pdk("gf180mcuD");
    let (chain, spice) = chain(&pdk);
    let found = calibration(&pdk, &chain, &spice, None, 19, gf180_estimates());
    assert_eq!(found.plan(None).unwrap().calibrations, vec![]);
    assert_eq!(found.catalog, Catalog::Empty);
}

/// Replaces calibration_test.py's
/// `test_the_specs_declarations_are_read_of_its_class`, both outcomes apart,
/// of its group of capacitors whose coupling alone is matched, which asks
/// for no DC state: of a block without a spec, the capacitors' coupling
/// plans their unit; and a spec of data that doesn't decode or read is
/// refused as its hooks refuse it, never taken for a block without a spec.
/// A spec that declares a typical DC state measures none of the array, and
/// plans the same unit.
#[test]
fn the_specs_declarations_are_read_of_its_class() {
    let pdk = pdk("gf180mcuD");
    let (array, spice) = array(&pdk, &[Electrical::EQUAL_COUPLING_PER_UNIT]);
    let found = calibration(&pdk, &array, &spice, None, 19, gf180_estimates());
    let plan = found.plan(None).unwrap();
    assert_eq!(plan.calibrations.len(), 1);
    assert!(plan.calibrations[0].passive.is_set());
    let declaring = calibration(
        &pdk,
        &array,
        &spice,
        Some(Hooks::typical("biased", array.clone())),
        19,
        gf180_estimates(),
    );
    assert_eq!(declaring.catalog, Catalog::Bench(None));
    assert_eq!(declaring.plan(None).unwrap(), plan);
    let mut given = given(&pdk, &array, &spice, gf180_estimates());
    given.spec = Some(b"\xff\xff".to_vec());
    let refused = Calibration::new(&given, pdk.clone(), array.clone())
        .err()
        .expect("a refusal");
    assert_eq!(
        words(&refused),
        (
            "DecodeError",
            "Error parsing message with type 'ledare.spec.DataSpec'"
        )
    );
    // A spec of data that doesn't read: its hooks' refusal, as it is.
    let unread = data_spec_rust_proto::ledare::spec::DataSpec {
        spec_path: "array.spec".to_string(),
        spec: "this is no spec\n".to_string(),
        ..Default::default()
    };
    given.spec = Some(unread.encode_to_vec());
    let hooks = super::data_spec_hooks(&unread.encode_to_vec(), &pdk, &array, &given)
        .err()
        .expect("the hooks' refusal");
    let (class, said) = words(&hooks);
    assert_eq!(class, "ValueError");
    assert!(said.starts_with("array.spec:"), "{said}");
    let refused = Calibration::new(&given, pdk.clone(), array.clone())
        .err()
        .expect("a refusal");
    assert_eq!(refused, hooks);
    // Of a block whose groups the comparison asks nothing of, the spec is
    // never read, as calibration.py's `plan` returned before it read it.
    let (off, _) = crate::symmetry_testing::array(&pdk, &[]);
    let unasked = Calibration::new(&given, pdk.clone(), off).expect("no refusal");
    assert!(unasked.hooks.is_none());
    assert_eq!(unasked.catalog, Catalog::Empty);
}

/// Replaces calibration_test.py's `test_simulator_errors_fail_the_action`,
/// of a result that isn't there: a session without its result fails the
/// next stage's planning, in the words of the pool's results. A solver's
/// invocation that failed is symmetry_physics_tests.rs's
/// `physics_a_failed_solver_invocation_fails_its_action`.
#[test]
fn a_session_without_its_result_fails_the_stage_after() {
    let pdk = pdk("gf180mcuD");
    let (array, spice) = array(&pdk, &[Electrical::EQUAL_COUPLING_PER_UNIT]);
    let found = calibration(&pdk, &array, &spice, None, 19, gf180_estimates());
    let first = plan_stage(&found, &found.identity, &[], None, &no_stages(), 3, 0).unwrap();
    // The first stage simulated, each sample with the models that deal
    // mismatch, but the first's session lost.
    let directory = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
        .join("without_its_result");
    let _ = std::fs::remove_dir_all(&directory);
    let mut pool = stages_testing::Pool::new(&directory);
    let sessions = first
        .simulations
        .simulations
        .iter()
        .map(|_| stages_testing::Session {
            set: Some("mismatch".to_string()),
            ..Default::default()
        })
        .collect();
    pool.stage(first.simulations.clone(), sessions);
    std::fs::remove_dir_all(pool.directory("mismatch", 0).join("s0_0")).unwrap();
    let refused = plan_stage(
        &found,
        &found.identity,
        &[],
        Some(&first.plan),
        &pool.stages(),
        3,
        1,
    )
    .expect_err("a refusal");
    assert_eq!(
        words(&refused),
        (
            "ValueError",
            "missing simulation result k0_0 of the set mismatch"
        )
    );
}

/// Replaces operating_point_test.py's `CalibrationConditionTest
/// .test_preserves_dimensions_and_the_original_condition`: a sample's
/// condition is the nominal condition's every field, with its sample, its
/// mismatch and its session, sample 34 the second of 33..64 and sample 32
/// the last of 1..32.
#[test]
fn a_samples_condition_is_the_nominal_ones_with_its_session() {
    for name in ["sky130A", "gf180mcuD"] {
        let pdk = pdk(name);
        let (array, spice) = array(&pdk, &[Electrical::EQUAL_COUPLING_PER_UNIT]);
        let found = calibration(&pdk, &array, &spice, None, 34, vec![]);
        let next = found.start("bench/0").unwrap();
        let conditions: Vec<&compile::Condition> =
            started(&next).iter().map(|s| &s.condition).collect();
        for (sample, first) in [(34, 33), (32, 1)] {
            assert_eq!(
                *conditions[sample as usize - 1],
                compile::Condition {
                    sample,
                    mismatch: true,
                    session_seeds: (first..first + 32).collect(),
                    ..nominal()
                },
                "{name}"
            );
        }
        assert_eq!(
            nominal(),
            compile::Condition {
                corner: "tt".to_string(),
                passive_corner: "tt".to_string(),
                temperature: MessageField::some(Quantity {
                    value: Some(27.0),
                    unit: Some("degC".to_string()),
                    ..Default::default()
                }),
                supply_scale: MessageField::some(Quantity {
                    value: Some(1.0),
                    unit: Some("1".to_string()),
                    ..Default::default()
                }),
                supply_class: "core".to_string(),
                ..Default::default()
            }
        );
    }
}

/// Replaces operating_point_test.py's `CalibrationConditionTest
/// .test_respects_unbatched_and_larger_pdk_sessions`: a PDK that batches
/// no Monte Carlo keeps each sample alone, and a larger batch than 32 is
/// the PDK's own; sample 65's session of each.
#[test]
fn unbatched_and_larger_pdk_sessions_are_kept() {
    let base = pdk("gf180mcuD");
    for (size, expected, seeds) in [
        (0, 1, 65..=65),
        (1, 1, 65..=65),
        (8, 32, 65..=96),
        (64, 64, 65..=128),
    ] {
        let mut pdk = base.clone();
        pdk.facts.samples = size;
        assert_eq!(session_size(&pdk.facts), expected, "{size}");
        assert_eq!(
            session_seeds(&pdk.facts, 65),
            seeds.collect::<Vec<u32>>(),
            "{size}"
        );
    }
}

/// Replaces operating_point_test.py's `CalibrationSchedulingTest`'s
/// canonical chunks, of both kinds of unit: a population of 8 samples is
/// the first chunk's of one of 35, its requests among the larger
/// population's, so that it simulates nothing anew.
#[test]
fn fewer_samples_reuse_the_larger_populations_sessions() {
    for name in ["sky130A", "gf180mcuD"] {
        let pdk = pdk(name);
        let resistor = unit_of(&poly(&pdk, "R", ["a", "b", "body"], 6000));
        let (array, spice) = array(&pdk, &[Electrical::EQUAL_COUPLING_PER_UNIT]);
        let requested = |samples: u32| {
            let found = calibration(&pdk, &array, &spice, None, samples, vec![]);
            let plan = CalibrationPlan {
                samples,
                calibrations: vec![
                    Requested {
                        unit: MessageField::some(unit_of_member(&pdk, 2000)),
                        amperes: 5e-6,
                        ..Default::default()
                    },
                    Requested {
                        passive: MessageField::some(resistor.clone()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            first_stage(found.samples_of(plan).unwrap(), &pdk)
        };
        let fewer = compiled(&pdk, name, &requested(8));
        let more = compiled(&pdk, name, &requested(35));
        let (fewer, more) = (&fewer.requests["mismatch"], &more.requests["mismatch"]);
        assert_eq!(fewer.len(), 2, "{name}");
        assert_eq!(more.len(), 4, "{name}");
        for (session, request) in fewer {
            assert_eq!(more.get(session), Some(request), "{name}");
        }
    }
}

/// Replaces operating_point_test.py's `MeasureTest
/// .test_the_specs_operating_point`: the mirror's typical DC state, its
/// testbench simulated at the nominal condition; then each device held at
/// its terminals' voltages there; then each unit sampled at the current per
/// finger that the held devices drew, M1's 10 uA and M2's 20 uA over its
/// two units, 10 uA a finger.
#[test]
fn the_specs_operating_point_is_measured_in_two_stages() {
    let pdk = pdk("gf180mcuD");
    let mirror = mirror(&pdk);
    let bench = fed(&mirror);
    let spice = format!(
        ".subckt mirror iin iout vss\nX1 iin iin vss vss {0}\nX2 iout iin vss vss {0}\n\
         X3 iout iin vss vss {0}\n.ends\n",
        crate::symmetry_testing::nmos_cell(&pdk)
    );
    let found = calibration(
        &pdk,
        &mirror,
        &spice,
        Some(Hooks::typical("fed", bench.clone())),
        100,
        vec![],
    );
    let fixture = compile::Fixture {
        testbench: MessageField::some(bench.clone()),
        ..Default::default()
    };
    assert_eq!(found.catalog, Catalog::Bench(Some(fixture.clone())));
    // Phase 0: the operating point, probing nothing inside the block, whose
    // devices are its own module's.
    assert_eq!(
        found.start("bench/0").unwrap(),
        Start::Step {
            simulations: vec![Simulation {
                fixture,
                condition: nominal(),
                plan: compile::Simulation {
                    analyses: vec![op()],
                    probes: vec![],
                    ..Default::default()
                },
                deals: false,
            }],
            state: vec![],
        }
    );
    let point = operating_point(&[("v(iin)", &[0.8]), ("v(iout)", &[1.65])]);
    let held = signoff_measure::transform::held_devices(&bench, &mirror, &point).unwrap();
    let state0 = WorkflowState {
        type_name: STATE.to_string(),
        ..Default::default()
    };
    assert_eq!(
        found
            .advance("bench/0", &state0, vec![vec![point]])
            .unwrap(),
        Next::Step {
            simulations: vec![Simulation {
                fixture: compile::Fixture {
                    testbench: MessageField::some(held),
                    ..Default::default()
                },
                condition: nominal(),
                plan: compile::Simulation {
                    analyses: vec![op()],
                    probes: vec![],
                    ..Default::default()
                },
                deals: false,
            }],
            state: vec![8, 1],
        }
    );
    // Phase 1: the held devices' currents, out of each source, and the
    // voltages of their nets.
    let mut vectors: Vec<(String, Vec<f64>)> = Vec::new();
    for (k, amperes, drain) in [(0, 10e-6, 0.8), (1, 20e-6, 1.65)] {
        for (terminal, current, volts) in [
            ("d", -amperes, drain),
            ("g", 0.0, 0.8),
            ("s", amperes, 0.0),
            ("b", 0.0, 0.0),
        ] {
            vectors.push((format!("i(V{k}_{terminal})"), vec![current]));
            vectors.push((format!("v(n{k}_{terminal})"), vec![volts]));
        }
    }
    let named: Vec<(&str, &[f64])> = vectors
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    let state1 = WorkflowState {
        type_name: STATE.to_string(),
        payload: vec![8, 1],
        ..Default::default()
    };
    let next = found
        .advance("bench/0", &state1, vec![vec![operating_point(&named)]])
        .unwrap();
    let Next::Step { simulations, state } = &next else {
        panic!("the samples' step");
    };
    assert_eq!(simulations.len(), 100);
    let planned = calibration_state(&WorkflowState {
        type_name: STATE.to_string(),
        payload: state.clone(),
        ..Default::default()
    })
    .unwrap();
    let plan = planned.plan.as_option().unwrap();
    assert!(plan.has_operating_point);
    // The members' drains' currents over their three units.
    assert_eq!(
        plan.calibrations,
        vec![Requested {
            unit: MessageField::some(unit_of_member(&pdk, 2000)),
            amperes: (10e-6 + 20e-6) / 3.0,
            ..Default::default()
        }]
    );
    let terminal = |values: [(&str, f64); 4]| -> BTreeMap<String, f64> {
        values
            .into_iter()
            .map(|(t, v)| (t.to_string(), v))
            .collect()
    };
    assert_eq!(
        plan.currents["M1"],
        TerminalCurrents {
            amperes: terminal([("d", 10e-6), ("g", -0.0), ("s", -10e-6), ("b", -0.0)]),
            ..Default::default()
        }
    );
    assert_eq!(
        plan.voltages["M2"],
        TerminalVoltages {
            volts: terminal([("d", 1.65), ("g", 0.8), ("s", 0.0), ("b", 0.0)]),
            ..Default::default()
        }
    );
}

/// Replaces operating_point_test.py's `MeasureTest
/// .test_a_spec_that_declares_none`: of a spec that refuses DC states, the
/// mirror's pool measures none, and its plan has no operating point.
#[test]
fn a_spec_that_declares_no_dc_state_measures_none() {
    let pdk = pdk("gf180mcuD");
    let mirror = mirror(&pdk);
    let found = calibration(
        &pdk,
        &mirror,
        "",
        Some(Hooks::unbiased(
            "a fixture of the mirror whose spec declares no DC state",
        )),
        100,
        vec![],
    );
    assert_eq!(found.catalog, Catalog::Empty);
    assert!(!found.plan(None).unwrap().has_operating_point);
}

/// The bank of mirror_test.py's `PlannerTest`, `first` its M1's name, and
/// its calibration at every member's 10 uA a unit.
fn planner_bank(first: &str, spice: Option<String>) -> (Package, String, CalibrationPlan) {
    let pdk = pdk("gf180mcuD");
    let (bank, connected) = mirror_bank(first);
    let spice = spice.unwrap_or(connected);
    let found = calibration(
        &pdk,
        &bank,
        &spice,
        Some(Hooks::typical("biased", bank.clone())),
        100,
        vec![],
    );
    let currents: BTreeMap<String, BTreeMap<String, f64>> =
        [("M0", 1e-5), (first, 1e-5), ("M2", 1e-5), ("M3", 2e-5)]
            .into_iter()
            .map(|(name, i)| {
                (
                    name.to_string(),
                    [("d", i), ("g", 0.0), ("s", -i), ("b", 0.0)]
                        .into_iter()
                        .map(|(t, v)| (t.to_string(), v))
                        .collect(),
                )
            })
            .collect();
    let plan = found
        .plan(Some((&terminals(&currents), &terminals(&BTreeMap::new()))))
        .unwrap();
    (bank, spice, plan)
}

/// The report of `bank`, extracted as `spice`, at `plan`'s operating point,
/// each unit's spread 5 mV, as mirror_test.py's `_operating` gives it.
fn planner_report(
    bank: &Package,
    spice: &str,
    plan: &CalibrationPlan,
) -> Result<symmetry_report_rust_proto::ledare::SymmetryReport, signoff_prepared::Fault> {
    let pdk = pdk("gf180mcuD");
    let found = calibration(&pdk, bank, spice, None, 100, vec![]);
    let mut readings = SymmetryReadings {
        netlist: MessageField::some(found.netlist().unwrap()),
        spec: true,
        typical_state: Some("biased".to_string()),
        ..Default::default()
    };
    let mut reduced = crate::symmetry_readings::Reduced {
        has_operating_point: true,
        currents: plan
            .currents
            .iter()
            .map(|(d, t)| (d.clone(), t.amperes.clone()))
            .collect(),
        ..Default::default()
    };
    for item in &plan.calibrations {
        reduced
            .sigmas
            .push(((item.unit.encode_to_vec(), item.amperes), 5e-3));
    }
    calibration_part(&reduced, &mut readings);
    signoff_symmetry::report::report(bank, &pdk, &found.evidence, &readings, None)
        .map_err(crate::of_symmetry)
}

/// Replaces mirror_test.py's `PlannerTest.test_what_the_pairs_refuse_is_the_reports`:
/// of M1's drain cut from its net's pin, the planner asks what the groups'
/// comparison asks, one unit's spread at 10 uA, and the report, at that
/// spread, refuses the pairs; connected, the same request, and a report.
#[test]
fn what_the_pairs_refuse_is_the_reports() {
    let (_, connected) = mirror_bank("M1");
    let cut: String = connected
        .lines()
        .filter(|line| {
            line.split_whitespace().skip(1).take(2).collect::<Vec<_>>() != ["o1", "o1.d0"]
        })
        .map(|line| format!("{line}\n"))
        .collect();
    let (bank, spice, planned) = planner_bank("M1", Some(cut));
    let pdk = pdk("gf180mcuD");
    assert!(planned.has_operating_point);
    assert_eq!(
        planned.calibrations,
        vec![Requested {
            unit: MessageField::some(unit_of_member(&pdk, 1000)),
            amperes: 1e-5,
            ..Default::default()
        }]
    );
    let refused = planner_report(&bank, &spice, &planned).expect_err("the pairs' refusal");
    assert_eq!(
        words(&refused),
        (
            "MirrorError",
            "o1 and o1.d0 aren't connected in the network of o1"
        )
    );
    let (bank, spice, connected) = planner_bank("M1", None);
    assert_eq!(connected.calibrations, planned.calibrations);
    planner_report(&bank, &spice, &connected).unwrap();
}

/// Replaces mirror_test.py's
/// `PlannerTest.test_a_member_with_non_ascii_superscript_orders_as_text`:
/// M1 renamed M1²2, "²" plain text under the names' order, and both the
/// planner and the report take the group's name.
#[test]
fn a_member_with_a_non_ascii_superscript_orders_as_text() {
    let (bank, spice, planned) = planner_bank("M1²2", None);
    let report = planner_report(&bank, &spice, &planned).unwrap();
    assert!(
        report.groups.iter().any(|group| group.group == "M1²2+M2"),
        "{:?}",
        report.groups.iter().map(|g| &g.group).collect::<Vec<_>>()
    );
}

/// A plan's maps encode as Python's protobuf (upb) writes them: their
/// keys' bytes' order, but a key that extends another sorts before it, so
/// that a resistor's terminals are "a", "body", "b"; which the plan's
/// digest binds.
#[test]
fn a_plans_maps_encode_as_upb_writes_them() {
    assert_eq!(upb_order("a", "b"), std::cmp::Ordering::Less);
    assert_eq!(upb_order("body", "b"), std::cmp::Ordering::Less);
    assert_eq!(upb_order("M10", "M1"), std::cmp::Ordering::Less);
    assert_eq!(upb_order("M1", "M2"), std::cmp::Ordering::Less);
    assert_eq!(upb_order("x", "x"), std::cmp::Ordering::Equal);
    let mut plan = CalibrationPlan {
        samples: 2,
        ..Default::default()
    };
    plan.currents.insert(
        "R0".to_string(),
        TerminalCurrents {
            amperes: [("a", 1.0), ("b", -1.0), ("body", 0.0)]
                .into_iter()
                .map(|(t, v)| (t.to_string(), v))
                .collect(),
            ..Default::default()
        },
    );
    // Written out by hand: samples 2, then the entry of R0, its terminals
    // a, body and b, each a key and a double.
    let mut entry = Vec::new();
    for (key, value) in [("a", 1.0f64), ("body", 0.0), ("b", -1.0)] {
        let mut item = vec![0x0a, key.len() as u8];
        item.extend_from_slice(key.as_bytes());
        item.push(0x11);
        item.extend_from_slice(&value.to_le_bytes());
        entry.push(0x0a);
        entry.push(item.len() as u8);
        entry.extend(item);
    }
    let mut map = vec![0x0a, 2, b'R', b'0', 0x12, entry.len() as u8];
    map.extend(entry);
    let mut expected = vec![0x10, 2, 0x22, map.len() as u8];
    expected.extend(map);
    assert_eq!(plan_bytes(&plan), expected);
    assert_ne!(plan.encode_to_vec(), expected);
    assert_eq!(
        plan_digest(&plan),
        <sha2::Sha256 as sha2::Digest>::digest(&expected).to_vec()
    );
    // A state of the plan carries its bytes.
    let found = state_bytes(&state(2, &plan));
    let mut wanted = vec![0x08, 2, 0x12, expected.len() as u8];
    wanted.extend(expected);
    assert_eq!(found, wanted);
}

/// A block's own figures, each "<estimate>|<value>", read as Rust reads a
/// float, which Rust writes of one; a figure that isn't one, a ValueError in
/// Ledare's words, and an estimate named twice or without its figure,
/// refused.
#[test]
fn a_blocks_own_figures_are_read_as_floats() {
    let given = |arguments: &[&str]| {
        overrides(&arguments.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    };
    assert_eq!(
        given(&["e|1.5", "f|2e-05", "g|3"]),
        Ok(BTreeMap::from([
            ("e".to_string(), 1.5),
            ("f".to_string(), 2e-05),
            ("g".to_string(), 3.0),
        ]))
    );
    for (argument, words) in [
        ("e|x", "'x' isn't a number"),
        ("e| 1.5", "' 1.5' isn't a number"),
        ("e|1_5", "'1_5' isn't a number"),
    ] {
        assert_eq!(given(&[argument]), Err(value_error(words)), "{argument}");
    }
    assert_eq!(
        given(&["e|1", "e|2"]),
        Err(value_error(
            "the override e|2 isn't <estimate>|<value>, once"
        ))
    );
    assert_eq!(
        given(&["e"]),
        Err(value_error("the override e isn't <estimate>|<value>, once"))
    );
}
