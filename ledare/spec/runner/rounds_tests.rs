// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! rounds.rs's tests: a pool's rounds of two types of the tests' own, a
//! type of one stage, `probe`, and a search of at most two, `scan`, on a
//! pool's stages written to a directory of their own as the PDK's programs
//! would write them (stages_testing.rs).

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Netlist, Package, Port, SourceValue, VoltageSource,
    device, module, port,
};
use preparation_rust_proto::ledare::spec::{Preparation, WorkflowState};
use spec_format::{FileDescriptorSet, MeasurementType};
use stages_testing::{Failing, Plot, Pool, Session};

use crate::compile;
use crate::lookup::fixture_view;
use crate::protocol::{self, request::Call, response::Outcome};
use crate::rounds::{
    EXCEEDED, First, Phase, advances, collected, describe_compile_condition, extractions,
    format_call_error, gathered,
};

fn kind(name: &str, search: bool) -> MeasurementType {
    MeasurementType {
        name: name.to_string(),
        parameters: format!("test.{name}"),
        result: format!("test.{name}"),
        descriptors: FileDescriptorSet::default(),
        roles: Vec::new(),
        search,
        max_stages: if search { 2 } else { 1 },
    }
}

fn types() -> Vec<MeasurementType> {
    vec![kind("probe", false), kind("scan", true)]
}

/// A minimal valid testbench fixture with net `vdd`, ground `gnd` and voltage
/// source `VDD`.
fn bench_fixture() -> compile::Fixture {
    compile::Fixture {
        testbench: MessageField::some(Package {
            top: "bench".to_string(),
            modules: vec![Module {
                name: "bench".to_string(),
                kind: EnumValue::from(module::Kind::TESTBENCH),
                ports: vec![Port {
                    name: "gnd".to_string(),
                    direction: EnumValue::from(port::Direction::INOUT),
                    role: EnumValue::from(port::Role::GROUND),
                    ..Default::default()
                }],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string(), "vdd".to_string()],
                    devices: vec![Device {
                        name: "VDD".to_string(),
                        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                            p: "vdd".to_string(),
                            n: "gnd".to_string(),
                            value: MessageField::some(SourceValue {
                                dc: 1.8,
                                ..Default::default()
                            }),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The first round's calls: two of `probe` and one of `scan`, each on its
/// fixture at its condition, on `pdk()`.
fn first() -> First {
    first_with(&bench_fixture)
}

/// `first`'s calls, each fixture `fixture()`.
fn first_with(fixture: &dyn Fn() -> compile::Fixture) -> First {
    first_of(
        fixture,
        &[("t/0/a/0", "tt"), ("t/1/a/0", "ss")],
        &[("t/0/s/0", "tt")],
    )
}

/// A first round's calls of `probe`, `probes`, and of `scan`, `scans`,
/// each its id and its corner, each fixture `fixture()`.
fn first_of(
    fixture: &dyn Fn() -> compile::Fixture,
    probes: &[(&str, &str)],
    scans: &[(&str, &str)],
) -> First {
    let call = |id: &str, corner: &str| {
        let fixture_name = format!("bench_{corner}");
        (
            protocol::Request {
                id: id.to_string(),
                parameters: MessageField::some(protocol::Packed {
                    type_name: "test.parameters".to_string(),
                    payload: id.as_bytes().to_vec(),
                    ..Default::default()
                }),
                fixture: fixture_name.clone(),
                call: Some(Call::Plan(Box::default())),
                ..Default::default()
            },
            protocol::CompileCall {
                id: id.to_string(),
                fixture: fixture_name,
                condition: MessageField::some(compile::Condition {
                    corner: corner.to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
    };
    let build = |entries: Vec<(protocol::Request, protocol::CompileCall)>| {
        let mut requests = protocol::Requests::default();
        let mut inputs = protocol::CompileInputs::default();
        for (req, compile_call) in entries {
            if !inputs.fixtures.contains_key(&req.fixture) {
                let fixture = fixture();
                let view = fixture_view(&fixture, &[]).expect("a view");
                inputs.fixtures.insert(req.fixture.clone(), fixture);
                requests.views.insert(req.fixture.clone(), view);
            }
            requests.requests.push(req);
            inputs.calls.push(compile_call);
        }
        (requests, inputs)
    };
    let calls = |given: &[(&str, &str)]| {
        given
            .iter()
            .map(|(id, corner)| call(id, corner))
            .collect::<Vec<_>>()
    };
    let (probe_reqs, probe_inputs) = build(calls(probes));
    let (scan_reqs, scan_inputs) = build(calls(scans));
    First::new(
        BTreeMap::from([
            ("probe".to_string(), probe_reqs),
            ("scan".to_string(), scan_reqs),
        ]),
        BTreeMap::from([
            ("probe".to_string(), probe_inputs),
            ("scan".to_string(), scan_inputs),
        ]),
    )
    .expect("a round")
}

/// A simulation of one operating point that saves `probe`, as a type plans
/// it (`Planned.plans`).
fn simulation(probe: &str) -> compile::Simulation {
    compile::Simulation {
        analyses: vec![compile::Analysis {
            kind: Some(compile::analysis::Kind::Op(Box::default())),
            ..Default::default()
        }],
        probes: vec![probe.to_string()],
        ..Default::default()
    }
}

fn planned(plans: Vec<compile::Simulation>, state: Option<&str>) -> protocol::Response {
    protocol::Response {
        outcome: Some(Outcome::Planned(Box::new(protocol::Planned {
            plans,
            state: MessageField::from(state.map(|name| WorkflowState {
                type_name: name.to_string(),
                payload: name.as_bytes().to_vec(),
                ..Default::default()
            })),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The first round's responses, the types' plans: the probes plan one
/// simulation each, and the scan plans its first stage.
fn responses() -> BTreeMap<String, protocol::Response> {
    BTreeMap::from([
        ("t/0/a/0".to_string(), planned(vec![simulation("a")], None)),
        ("t/1/a/0".to_string(), planned(vec![simulation("a")], None)),
        (
            "t/0/s/0".to_string(),
            planned(vec![simulation("s1"), simulation("s2")], Some("test.State")),
        ),
    ])
}

/// A look's readings of a voltage at a terminal or a port, of a call's
/// compile inputs, stand beside each of its simulations' readings, in every
/// stage (proposals/done/names_and_terminals.md, step 5, "In a look"): each
/// that its type doesn't read, once, in their order; and a call of none gathers
/// what its type planned.
#[test]
fn a_calls_readings_stand_beside_its_simulations_readings() {
    let mut first = first();
    first
        .compile_inputs
        .get_mut("scan")
        .expect("the scan's inputs")
        .calls[0]
        .readings = vec!["DUT/M1.g".to_string(), "DUT/X1.out".to_string()];
    let mut planned_responses = responses();
    if let Some(Outcome::Planned(planned)) = &mut planned_responses
        .get_mut("t/0/s/0")
        .expect("the scan's response")
        .outcome
    {
        planned.plans[0].readings = vec!["DUT/X1.out".to_string()];
    }
    let round = gathered(
        None,
        &first,
        &types(),
        &planned_responses,
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    let read: Vec<(String, Vec<String>)> = round
        .simulations
        .simulations
        .iter()
        .map(|simulation| {
            (
                simulation.invocation.clone(),
                simulation.simulation.readings.clone(),
            )
        })
        .collect();
    let owned = |names: &[&str]| {
        names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        read,
        [
            ("t/0/a/0".to_string(), owned(&[])),
            ("t/0/s/0".to_string(), owned(&["DUT/X1.out", "DUT/M1.g"])),
            ("t/0/s/0".to_string(), owned(&["DUT/M1.g", "DUT/X1.out"])),
            ("t/1/a/0".to_string(), owned(&[])),
        ]
    );
}

/// A look's saves, of a call's compile inputs, stand beside each of its
/// simulations' probes, in every stage (proposals/done/looks.md, step 9): each
/// that its type doesn't probe, once, in their order; a call of none, as
/// every spec's, gathers what its type planned to the byte; and a type's
/// simulation that states saves of its own is refused.
#[test]
fn a_calls_saves_stand_beside_its_simulations_probes() {
    let saving = || {
        let mut first = first();
        first
            .compile_inputs
            .get_mut("scan")
            .expect("the scan's inputs")
            .calls[0]
            .saves = vec!["DUT/tail".to_string(), "s1".to_string()];
        first
    };
    let first = saving();
    let round = gathered(
        None,
        &first,
        &types(),
        &responses(),
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    let saves = |found: &[simulations_rust_proto::ledare::sim::StageSimulation]| {
        found
            .iter()
            .map(|simulation| {
                (
                    simulation.invocation.clone(),
                    simulation.simulation.saves.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    let owned = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    // The scan's first simulation probes s1, which its look saves no more.
    assert_eq!(
        saves(&round.simulations.simulations),
        [
            ("t/0/a/0".to_string(), owned(&[])),
            ("t/0/s/0".to_string(), owned(&["DUT/tail"])),
            ("t/0/s/0".to_string(), owned(&["DUT/tail", "s1"])),
            ("t/1/a/0".to_string(), owned(&[])),
        ]
    );
    // A call of no saves gathers what its type planned, and a simulation
    // that saves is what its type planned but for its saves.
    let plain = gathered(
        None,
        &first_with(&bench_fixture),
        &types(),
        &responses(),
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    for (found, unsaved) in round
        .simulations
        .simulations
        .iter()
        .zip(&plain.simulations.simulations)
    {
        let mut cleared = found.clone();
        cleared.simulation.get_or_insert_default().saves.clear();
        assert_eq!(&cleared, unsaved);
    }
    assert_eq!(
        round.simulations.simulations[0],
        plain.simulations.simulations[0]
    );
    // A search's next stage saves them too.
    let next = BTreeMap::from([(
        "t/0/s/0".to_string(),
        planned(vec![simulation("s3")], Some("test.State2")),
    )]);
    let second = gathered(
        Some(&round.plan),
        &first,
        &types(),
        &next,
        &BTreeSet::new(),
        false,
        1,
    )
    .expect("a round");
    assert_eq!(
        saves(&second.simulations.simulations),
        [("t/0/s/0".to_string(), owned(&["DUT/tail", "s1"]))]
    );
    // A type's simulation saves nothing of a look's.
    let mut stating = responses();
    let mut own = simulation("a");
    own.saves = vec!["DUT/tail".to_string()];
    stating.insert("t/0/a/0".to_string(), planned(vec![own], None));
    assert_eq!(
        gathered(
            None,
            &first,
            &types(),
            &stating,
            &BTreeSet::new(),
            false,
            0
        )
        .err(),
        Some(vec![
            "test t, measure a [t/0/a/0] (tt), plan (stage 1): its type's simulation states saves, which are a look's alone: a type saves what it reads by its probes".to_string()
        ])
    );
}

/// A look's meters, of a call's compile inputs, stand beside each of its
/// simulations' probes, in every stage, a search's later stage among them
/// (proposals/done/looks.md, step 15): each of them, once, in their order, the
/// planner's, which sorts them; a call of none gathers what its type
/// planned to the byte; and a type's simulation that states meters of its
/// own is refused.
#[test]
fn a_calls_meters_stand_beside_its_simulations_probes_in_every_stage() {
    let mut first = first();
    first
        .compile_inputs
        .get_mut("scan")
        .expect("the scan's inputs")
        .calls[0]
        .meters = vec!["DUT/M1.d".to_string(), "DUT/M1.g".to_string()];
    let round = gathered(
        None,
        &first,
        &types(),
        &responses(),
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    let meters = |found: &[simulations_rust_proto::ledare::sim::StageSimulation]| {
        found
            .iter()
            .map(|simulation| {
                (
                    simulation.invocation.clone(),
                    simulation.simulation.meters.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    let owned = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    assert_eq!(
        meters(&round.simulations.simulations),
        [
            ("t/0/a/0".to_string(), owned(&[])),
            ("t/0/s/0".to_string(), owned(&["DUT/M1.d", "DUT/M1.g"])),
            ("t/0/s/0".to_string(), owned(&["DUT/M1.d", "DUT/M1.g"])),
            ("t/1/a/0".to_string(), owned(&[])),
        ]
    );
    // A call of no meters gathers what its type planned to the byte.
    let plain = gathered(
        None,
        &first_with(&bench_fixture),
        &types(),
        &responses(),
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    assert_eq!(
        round.simulations.simulations[0],
        plain.simulations.simulations[0]
    );
    // A search's later stage meters them too.
    let next = BTreeMap::from([(
        "t/0/s/0".to_string(),
        planned(vec![simulation("s3")], Some("test.State2")),
    )]);
    let second = gathered(
        Some(&round.plan),
        &first,
        &types(),
        &next,
        &BTreeSet::new(),
        false,
        1,
    )
    .expect("a round");
    assert_eq!(
        meters(&second.simulations.simulations),
        [("t/0/s/0".to_string(), owned(&["DUT/M1.d", "DUT/M1.g"]))]
    );
    // A type's simulation meters nothing of a look's.
    let mut stating = responses();
    let mut own = simulation("a");
    own.meters = vec!["DUT/M1.d".to_string()];
    stating.insert("t/0/a/0".to_string(), planned(vec![own], None));
    assert_eq!(
        gathered(
            None,
            &first,
            &types(),
            &stating,
            &BTreeSet::new(),
            false,
            0
        )
        .err(),
        Some(vec![
            "test t, measure a [t/0/a/0] (tt), plan (stage 1): its type's simulation states meters, which are a look's alone: a type reads what its simulation saves".to_string()
        ])
    );
}

/// A case of a look's wiring ablation, of a call's condition, is each of its
/// simulations', a search's later stage's too, and a later stage's failure names
/// it.
#[test]
fn a_calls_wiring_ablation_is_its_simulations_in_every_stage() {
    let ablation = compile::WiringAblation {
        instance: "DUT".to_string(),
        resistance: vec!["XC.outn".to_string(), "XC.outp".to_string()],
        case: "R XC/outn+XC/outp".to_string(),
        ..Default::default()
    };
    let mut first = first();
    (first.compile_inputs.get_mut("scan"))
        .expect("the scan's inputs")
        .calls[0]
        .condition
        .get_or_insert_default()
        .wiring_ablation = MessageField::some(ablation.clone());
    let gather = |previous, responses: &BTreeMap<_, _>, stage| {
        let none = BTreeSet::new();
        gathered(previous, &first, &types(), responses, &none, false, stage)
    };
    let left_out = |found: &[simulations_rust_proto::ledare::sim::StageSimulation]| {
        (found.iter())
            .map(|found| {
                let condition = &found.condition;
                (
                    found.invocation.clone(),
                    condition.wiring_ablation.as_option().cloned(),
                )
            })
            .collect::<Vec<_>>()
    };
    let round = gather(None, &responses(), 0).expect("a round");
    let scan = ("t/0/s/0".to_string(), Some(ablation));
    assert_eq!(
        left_out(&round.simulations.simulations),
        [
            ("t/0/a/0".to_string(), None),
            scan.clone(),
            scan.clone(),
            ("t/1/a/0".to_string(), None),
        ]
    );
    let of_scan = |response| BTreeMap::from([("t/0/s/0".to_string(), response)]);
    let next = of_scan(planned(vec![simulation("s3")], Some("test.State2")));
    let second = gather(Some(&round.plan), &next, 1).expect("a round");
    assert_eq!(left_out(&second.simulations.simulations), [scan]);
    let failed = of_scan(protocol::Response {
        outcome: Some(Outcome::Error("no crossing".to_string())),
        ..Default::default()
    });
    assert_eq!(
        gather(Some(&round.plan), &failed, 1).err(),
        Some(vec![
            "test t, measure s [t/0/s/0] (tt, without R XC/outn+XC/outp), advance from stage 1: no crossing".to_string()
        ])
    );
}

#[test]
fn the_first_rounds_plan_is_plan_stage_s() {
    let first = first();
    let round = gathered(
        None,
        &first,
        &types(),
        &responses(),
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    let plan = &round.plan;
    assert_eq!(plan.identity, first.identity());
    assert_eq!(plan.identity.len(), 64);
    let ids: Vec<&str> = plan.invocations.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["t/0/a/0", "t/0/s/0", "t/1/a/0"]);
    let probe = &plan.invocations[0];
    assert!(probe.complete);
    assert_eq!(probe.stages, 1);
    assert!(!probe.state.is_set());
    let scan = &plan.invocations[1];
    assert!(!scan.complete);
    assert_eq!(
        scan.state.as_option().map(|s| s.type_name.as_str()),
        Some("test.State")
    );
    // Each invocation's history names the stage and its simulations'
    // positions in the stage's file, in the invocations' order and each
    // one's own.
    let history: Vec<(u32, Vec<u32>)> = plan
        .invocations
        .iter()
        .map(|i| {
            assert_eq!(i.history.len(), 1, "{}", i.id);
            (i.history[0].stage, i.history[0].simulations.clone())
        })
        .collect();
    assert_eq!(history, [(0, vec![0]), (0, vec![1, 2]), (0, vec![3])]);
    let file = &round.simulations;
    let places: Vec<(&str, u32)> = file
        .simulations
        .iter()
        .map(|found| (found.invocation.as_str(), found.position))
        .collect();
    assert_eq!(
        places,
        [
            ("t/0/a/0", 0),
            ("t/0/s/0", 0),
            ("t/0/s/0", 1),
            ("t/1/a/0", 0)
        ]
    );
    // Each fixture once, by its bytes: the calls' fixtures are one circuit.
    assert_eq!(file.fixtures, vec![bench_fixture()]);
    assert!(file.simulations.iter().all(|found| found.fixture == 0));
    // Each simulation at its call's condition, as the type planned it.
    let corners: Vec<&str> = file
        .simulations
        .iter()
        .map(|found| {
            found
                .condition
                .as_option()
                .expect("a condition")
                .corner
                .as_str()
        })
        .collect();
    assert_eq!(corners, ["tt", "tt", "tt", "ss"]);
    assert_eq!(
        file.simulations[2].simulation.as_option(),
        Some(&simulation("s2"))
    );
    // A nominal condition deals no estimate, and the block chose none.
    assert!(file.estimates.is_empty());
    assert!(
        file.simulations
            .iter()
            .all(|found| found.estimates.is_empty())
    );
    // Its last round refuses the scan, which isn't done.
    assert_eq!(
        gathered(
            None,
            &first,
            &types(),
            &responses(),
            &BTreeSet::new(),
            true,
            0
        )
        .err(),
        Some(vec![EXCEEDED.to_string()])
    );
}

/// A Monte Carlo sample deals every choice of the block's of its
/// simulator's estimates, which the first round's compile inputs carry
/// (`CompileInputs.estimates`), and a nominal simulation none.
#[test]
fn a_monte_carlo_sample_deals_the_blocks_choices() {
    let mut first = first();
    let taken = vec![
        simulations_rust_proto::ledare::sim::TakenEstimate {
            name: "a".to_string(),
            declined: true,
            ..Default::default()
        },
        simulations_rust_proto::ledare::sim::TakenEstimate {
            name: "b".to_string(),
            ..Default::default()
        },
    ];
    for inputs in first.compile_inputs.values_mut() {
        inputs.estimates = taken.clone();
        for call in &mut inputs.calls {
            if call.id == "t/1/a/0" {
                let condition = call.condition.get_or_insert_default();
                condition.sample = 3;
                condition.mismatch = true;
            }
        }
    }
    let round = gathered(
        None,
        &first,
        &types(),
        &responses(),
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    let file = &round.simulations;
    assert_eq!(file.estimates, taken);
    let dealt: Vec<(&str, Vec<u32>)> = file
        .simulations
        .iter()
        .map(|found| (found.invocation.as_str(), found.estimates.clone()))
        .collect();
    assert_eq!(
        dealt,
        [
            ("t/0/a/0", vec![]),
            ("t/0/s/0", vec![]),
            ("t/0/s/0", vec![]),
            ("t/1/a/0", vec![0, 1]),
        ]
    );
}

#[test]
fn a_round_refuses_what_plan_stage_refuses() {
    let first = first();
    let mut given = responses();
    given.insert(
        "t/1/a/0".to_string(),
        protocol::Response {
            outcome: Some(Outcome::Error("it raised".to_string())),
            ..Default::default()
        },
    );
    given.insert("t/0/a/0".to_string(), planned(Vec::new(), None));
    given.insert("t/0/s/0".to_string(), planned(vec![simulation("s1")], None));
    let errors =
        gathered(None, &first, &types(), &given, &BTreeSet::new(), false, 0).expect_err("refused");
    assert_eq!(
        errors,
        [
            "test t, measure s [t/0/s/0] (tt), plan (stage 1): scan planned no state, which a search's first stage gives".to_string(),
            "test t, measure a [t/1/a/0] (ss), plan (stage 1): it raised".to_string(),
            "test t, measure a [t/0/a/0] (tt), plan (stage 1): a measurement step must request simulations".to_string(),
        ]
    );
}

/// `response`, a plan, with its simulations named `names`, as a type's
/// program writes them (`Planned.names`).
fn named(mut response: protocol::Response, names: &[&str]) -> protocol::Response {
    let Some(Outcome::Planned(planned)) = &mut response.outcome else {
        panic!("a plan");
    };
    planned.names = names.iter().map(|name| name.to_string()).collect();
    response
}

/// A name that a type gave a simulation travels with it into its stage's
/// file of simulations, of a first round and of a search's next, beside the
/// simulation as the type planned it, which holds none; a round of names
/// that aren't one a simulation, or of two alike in a call's stage, is
/// refused.
#[test]
fn a_rounds_simulations_carry_their_types_names() {
    let first = first();
    let mut given = responses();
    given.insert(
        "t/0/s/0".to_string(),
        named(
            planned(vec![simulation("s1"), simulation("s2")], Some("test.State")),
            &["coarse scan", ""],
        ),
    );
    let round =
        gathered(None, &first, &types(), &given, &BTreeSet::new(), false, 0).expect("a round");
    let unnamed = gathered(
        None,
        &first,
        &types(),
        &responses(),
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    let found: Vec<(&str, u32, &str)> = round
        .simulations
        .simulations
        .iter()
        .map(|found| {
            (
                found.invocation.as_str(),
                found.position,
                found.name.as_str(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("t/0/a/0", 0, ""),
            ("t/0/s/0", 0, "coarse scan"),
            ("t/0/s/0", 1, ""),
            ("t/1/a/0", 0, "")
        ]
    );
    // The plan and every simulation are the unnamed round's: the name
    // alone is new.
    assert_eq!(round.plan, unnamed.plan);
    for (named, unnamed) in round
        .simulations
        .simulations
        .iter()
        .zip(&unnamed.simulations.simulations)
    {
        assert_eq!(named.simulation, unnamed.simulation);
        assert_eq!(named.condition, unnamed.condition);
    }
    // A search's next stage names its own.
    let next = BTreeMap::from([(
        "t/0/s/0".to_string(),
        named(
            planned(
                vec![simulation("s3"), simulation("s4")],
                Some("test.State2"),
            ),
            &["lower end's scan", "upper end's scan"],
        ),
    )]);
    let second = gathered(
        Some(&round.plan),
        &first,
        &types(),
        &next,
        &BTreeSet::new(),
        false,
        1,
    )
    .expect("a round");
    let found: Vec<&str> = second
        .simulations
        .simulations
        .iter()
        .map(|found| found.name.as_str())
        .collect();
    assert_eq!(found, ["lower end's scan", "upper end's scan"]);
    // Names that aren't one a simulation, or two alike, are refused.
    let mut refused = responses();
    refused.insert(
        "t/0/a/0".to_string(),
        named(planned(vec![simulation("a")], None), &["one", "two"]),
    );
    refused.insert(
        "t/0/s/0".to_string(),
        named(
            planned(vec![simulation("s1"), simulation("s2")], Some("test.State")),
            &["fine scan", "fine scan"],
        ),
    );
    assert_eq!(
        gathered(None, &first, &types(), &refused, &BTreeSet::new(), false, 0).err(),
        Some(vec![
            "test t, measure a [t/0/a/0] (tt), plan (stage 1): expected either no names or one entry per simulation, got 2 for 1 simulations"
                .to_string(),
            "test t, measure s [t/0/s/0] (tt), plan (stage 1): two simulations of a stage are named 'fine scan'".to_string(),
        ])
    );
}

/// A search's next stage, after the round before's plan: its history gains
/// the stage and its simulations' positions in the stage's file, which
/// holds the advancing invocations' simulations alone, and the complete
/// invocations are carried on as they were; past its type's stages, the
/// runner refuses it; done, its last round plans nothing.
#[test]
fn a_search_advances_until_it_is_done_and_no_further_than_its_stages() {
    let first = first();
    let round = gathered(
        None,
        &first,
        &types(),
        &responses(),
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    let previous = round.plan.clone();
    let next = BTreeMap::from([(
        "t/0/s/0".to_string(),
        planned(vec![simulation("s3")], Some("test.State2")),
    )]);
    let second = gathered(
        Some(&previous),
        &first,
        &types(),
        &next,
        &BTreeSet::new(),
        false,
        1,
    )
    .expect("a round");
    assert_eq!(second.plan.invocations[0], previous.invocations[0]);
    assert_eq!(second.plan.invocations[2], previous.invocations[2]);
    let scan = &second.plan.invocations[1];
    assert_eq!((scan.stages, scan.complete), (2, false));
    let history: Vec<(u32, Vec<u32>)> = scan
        .history
        .iter()
        .map(|found| (found.stage, found.simulations.clone()))
        .collect();
    assert_eq!(history, [(0, vec![1, 2]), (1, vec![0])]);
    assert_eq!(second.simulations.simulations.len(), 1);
    assert_eq!(
        second.simulations.simulations[0].simulation.as_option(),
        Some(&simulation("s3"))
    );
    // A third, past its type's two stages, is the runner's to refuse.
    assert_eq!(
        gathered(
            Some(&second.plan),
            &first,
            &types(),
            &next,
            &BTreeSet::new(),
            false,
            2
        )
        .err(),
        Some(vec![
            "test t, measure s [t/0/s/0] (tt), advance from stage 2: exceeded its 2 stage budget"
                .to_string()
        ])
    );
    // Done, with its state, in the last round.
    let done = BTreeMap::from([(
        "t/0/s/0".to_string(),
        protocol::Response {
            outcome: Some(Outcome::Done(Box::new(WorkflowState {
                type_name: "test.End".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        },
    )]);
    let last = gathered(
        Some(&second.plan),
        &first,
        &types(),
        &done,
        &BTreeSet::new(),
        true,
        2,
    )
    .expect("done");
    assert!(last.plan.invocations.iter().all(|i| i.complete));
    assert_eq!(last.plan.invocations[1].history, scan.history);
    assert!(last.simulations.simulations.is_empty());
}

/// A directory of the test's own.
fn scratch(name: &str) -> PathBuf {
    let base: PathBuf =
        std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), Into::into);
    let path = base.join(format!("rounds_tests-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path
}

/// The operating point of the simulation at `position` of the first round:
/// `v(vdd)` 1.5 V and a quarter volt a position more, and its source's
/// current.
fn point(position: u32) -> Plot {
    Plot::real(
        "op",
        &[
            ("v(vdd)", &[1.5 + 0.25 * f64::from(position)]),
            ("i(VDD)", &[-1e-3]),
        ],
    )
}

/// The first round's responses, as `responses` plans them, each simulation
/// an operating point that probes nothing, which the readers' tests read.
fn reading_responses() -> BTreeMap<String, protocol::Response> {
    let point = || compile::Simulation {
        probes: Vec::new(),
        ..simulation("")
    };
    BTreeMap::from([
        ("t/0/a/0".to_string(), planned(vec![point()], None)),
        ("t/1/a/0".to_string(), planned(vec![point()], None)),
        (
            "t/0/s/0".to_string(),
            planned(vec![point(), point()], Some("test.State")),
        ),
    ])
}

/// The first round of `reading_responses`, and its stage's pool, each
/// simulation's operating point written (`point`), and each session
/// `sessions` makes of it, in the test's directory `name`.
fn first_round(
    name: &str,
    sessions: impl Fn(Vec<Session>) -> Vec<Session>,
) -> (First, Preparation, Pool) {
    let first = first();
    let round = gathered(
        None,
        &first,
        &types(),
        &reading_responses(),
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    let made = (0..u32::try_from(round.simulations.simulations.len()).expect("a test's"))
        .map(|position| Session::of(vec![point(position)]))
        .collect();
    let mut pool = Pool::new(&scratch(name));
    pool.stage(round.simulations, sessions(made));
    (first, round.plan, pool)
}

/// The first round's plan, every call complete, and its stage's pool
/// (`first_round`).
fn complete(name: &str) -> (First, Preparation, Pool) {
    let (first, mut plan, pool) = first_round(name, |sessions| sessions);
    for invocation in &mut plan.invocations {
        invocation.complete = true;
    }
    (first, plan, pool)
}

#[test]
fn each_call_is_extracted_or_refused_with_why() {
    let (first, plan, mut pool) = complete("extract");
    // The second probe's simulation, the stage's last, names a session that
    // its results lack.
    pool.compiled_mut()[0].members[3].session = "f".repeat(64);
    let (calls, refused) = extractions(&plan, &first, &pool.stages()).expect("extractions");
    assert_eq!(calls["probe"].requests.len(), 1);
    assert_eq!(calls["probe"].views["bench_tt"].ground, "gnd");
    assert_eq!(calls["scan"].views["bench_tt"].ground, "gnd");
    let Some(Call::Extract(extract)) = &calls["scan"].requests[0].call else {
        panic!("no extraction");
    };
    assert_eq!(
        extract.state.as_option().map(|s| s.type_name.as_str()),
        Some("test.State")
    );
    // The scan's simulations, the stage's second and third, each read of
    // the plot that it names, as a type's program reads it.
    assert_eq!(extract.results.len(), 2);
    let analysis = &extract.results[0].analyses[0];
    assert_eq!(analysis.voltages[0].name, "vdd");
    assert_eq!(
        pool.real(analysis, &analysis.voltages[0].values),
        vec![1.75]
    );
    assert_eq!(analysis.currents[0].name, "VDD");
    assert_eq!(
        pool.real(analysis, &analysis.currents[0].values),
        vec![-1e-3]
    );
    let second = &extract.results[1].analyses[0];
    assert_eq!(pool.real(second, &second.voltages[0].values), vec![2.0]);
    assert_eq!(refused.responses.len(), 1);
    assert_eq!(refused.responses[0].id, "t/1/a/0");
    assert_eq!(
        refused.responses[0].outcome,
        Some(Outcome::Error("missing simulation result k0_3".to_string()))
    );
    let answered = protocol::Responses {
        responses: vec![protocol::Response {
            id: "t/0/a/0".to_string(),
            outcome: Some(Outcome::Result(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };
    let all = collected(vec![answered.clone(), refused.clone()]).expect("collected");
    let ids: Vec<&str> = all.responses.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["t/0/a/0", "t/1/a/0"]);
    assert_eq!(
        collected(vec![answered.clone(), answered]).err(),
        Some("t/0/a/0 is extracted twice".to_string())
    );
}

/// A search's advance is given its last stage's results, each simulation's
/// as the stage's index places it.
#[test]
fn a_search_advances_from_its_last_stages_results() {
    let (first, plan, pool) = first_round("advance", |sessions| sessions);
    let calls = advances(&plan, &first, &pool.stages())
        .expect("advances")
        .calls;
    assert_eq!(calls.keys().collect::<Vec<_>>(), ["scan"]);
    let Some(Call::Advance(advance)) = &calls["scan"].requests[0].call else {
        panic!("no advance");
    };
    assert_eq!(advance.stage, 1);
    let values: Vec<f64> = advance
        .results
        .iter()
        .map(|result| {
            let analysis = &result.analyses[0];
            pool.real(analysis, &analysis.voltages[0].values)[0]
        })
        .collect();
    assert_eq!(values, [1.75, 2.0]);
}

/// A read-back that found its netlist simulated otherwise refuses the call
/// in its words, naming the call and its member's session.
#[test]
fn a_read_back_that_found_problems_refuses_its_call() {
    let (first, mut plan, pool) = first_round("read_back", |mut sessions| {
        sessions[0].whole = Some(Default::default());
        sessions[0].seeded = Some(stages_testing::problems(&["seed 0: one", "seed 0: two"]));
        sessions
    });
    for invocation in &mut plan.invocations {
        invocation.complete = true;
    }
    let (_, refused) = extractions(&plan, &first, &pool.stages()).expect("extractions");
    assert_eq!(
        refused.responses[0].outcome,
        Some(Outcome::Error(
            "t/0/a/0: session k0_0: ngspice didn't simulate Ledare's estimate of each \
             finger's stress as its netlist states it: seed 0: one (and 1 more)"
                .to_string()
        ))
    );
}

#[test]
fn a_result_that_the_filesystem_fails_to_give_fails_the_extraction() {
    // A directory where the probe's result is, which no data puts there.
    let (first, plan, pool) = complete("unread");
    let path = pool
        .directory("ordinary", 0)
        .join("s0_0")
        .join("session.binpb");
    std::fs::remove_file(&path).expect("removed");
    std::fs::create_dir(&path).expect("a directory in its place");
    let why =
        extractions(&plan, &first, &pool.stages()).expect_err("the action fails, refusing no call");
    assert!(
        why.starts_with(&format!("t/0/a/0: {}: ", path.display())),
        "{why}"
    );

    // A result that can't be read, of the scan; of a user whom permissions
    // don't hold, as root, it reads.
    let (first, plan, pool) = complete("unreadable");
    let path = pool
        .directory("ordinary", 0)
        .join("s0_1")
        .join("session.binpb");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).expect("its mode");
    if std::fs::read(&path).is_err() {
        let why = extractions(&plan, &first, &pool.stages())
            .expect_err("the action fails, refusing no call");
        assert!(
            why.starts_with(&format!("t/0/s/0: {}: ", path.display())),
            "{why}"
        );
    }
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("its mode");
}

/// Two members simulated in one session, each its own plot's file in it,
/// as the index names them, and one key simulated in each set, each its
/// set's session.
#[test]
fn each_member_reads_its_own_plots_of_its_set() {
    let (first, plan, mut pool) = complete("members");
    // The scan's second simulation simulated in its first's session, its
    // plot beside the first's.
    let shared = pool.directory("ordinary", 0).join("s0_1");
    std::fs::copy(
        pool.directory("ordinary", 0)
            .join("s0_2")
            .join("2_0_op.arrow"),
        shared.join("m1_0_op.arrow"),
    )
    .expect("copied");
    std::fs::remove_dir_all(pool.directory("ordinary", 0).join("s0_2")).expect("removed");
    let index = &mut pool.compiled_mut()[0];
    index.members[2].session = "s0_1".to_string();
    index.simulations[2]
        .outputs
        .as_option_mut()
        .expect("its outputs")
        .analyses = vec!["m1_0_op.arrow".to_string()];
    // The second probe's key simulated with the models that deal mismatch,
    // in that set's session of the same name.
    let ordinary = pool.directory("ordinary", 0).join("s0_3");
    let dealt = pool.directory("mismatch", 0).join("s0_3");
    std::fs::create_dir_all(&dealt).expect("a directory");
    for file in ["session.binpb", "3_0_op.arrow"] {
        std::fs::copy(ordinary.join(file), dealt.join(file)).expect("copied");
    }
    point(9).write(&dealt.join("3_0_op.arrow"));
    std::fs::remove_dir_all(&ordinary).expect("removed");
    pool.compiled_mut()[0].members[3].set = "mismatch".to_string();
    let (calls, refused) = extractions(&plan, &first, &pool.stages()).expect("extractions");
    assert_eq!(refused.responses, Vec::new());
    let Some(Call::Extract(scan)) = &calls["scan"].requests[0].call else {
        panic!("no extraction");
    };
    let values: Vec<f64> = scan
        .results
        .iter()
        .map(|result| {
            let analysis = &result.analyses[0];
            pool.real(analysis, &analysis.voltages[0].values)[0]
        })
        .collect();
    assert_eq!(values, [1.75, 2.0]);
    let probe = calls["probe"]
        .requests
        .iter()
        .find(|request| request.id == "t/1/a/0")
        .expect("the second probe's");
    let Some(Call::Extract(probe)) = &probe.call else {
        panic!("no extraction");
    };
    let dealt = &probe.results[0].analyses[0];
    assert_eq!(
        dealt.plot.as_option().map(|place| place.set.as_str()),
        Some("mismatch")
    );
    assert_eq!(
        pool.real(dealt, &dealt.voltages[0].values),
        vec![1.5 + 0.25 * 9.0]
    );
}

#[test]
fn identity_covers_both_requests_and_compile_inputs() {
    let base = first();
    let mut changed = first();
    changed
        .compile_inputs
        .get_mut("probe")
        .expect("probe")
        .calls[0]
        .condition
        .as_option_mut()
        .expect("condition")
        .corner = "ff".to_string();
    assert_eq!(base.calls, changed.calls);
    assert_ne!(base.identity(), changed.identity());
}

/// The block under test, `tests::dut`'s amplifier, given directly or as
/// the child X1 of a wrapper, the extracted block at `scale` of Ledare's
/// estimate of each finger's stress, or at none, as
/// ledare/spec/measurements/framework/protocol.py's `fixture_proto`
/// annotates its module, by its name, whether it is the top or placed.
fn scaled(wrapped: bool, scale: Option<f64>) -> compile::Fixture {
    let mut dut = crate::tests::dut();
    let package = dut.testbench.as_option_mut().expect("its package");
    let amp = package.modules[0].clone();
    if wrapped {
        let wrapper = Module {
            name: "wrapper_0123456789ab".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: amp.ports.clone(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: amp.ports.iter().map(|port| port.name.clone()).collect(),
                instances: vec![Instance {
                    name: "X1".to_string(),
                    module: amp.name.clone(),
                    connections: amp
                        .ports
                        .iter()
                        .map(|port| Connection {
                            port: port.name.clone(),
                            net: port.name.clone(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        package.top = wrapper.name.clone();
        package.modules.push(wrapper);
    }
    dut.annotated = scale
        .map(|scale| {
            vec![compile::Annotated {
                module: amp.name.clone(),
                stress_scale: Some(scale),
                ..Default::default()
            }]
        })
        .unwrap_or_default();
    dut
}

/// Replaces preparation_test.py's
/// `test_identity_rejects_another_scale_of_the_stress`: a pool of an
/// extracted block at one scale of Ledare's estimate of each finger's
/// stress is another pool than the same calls and circuits at another scale
/// or none, which the circuits' bytes don't say, so that its plans can't be
/// carried on there (`gathered`); at the same scale, the same pool, whose
/// next round carries them on. Of the block given directly and of the child
/// of a wrapper, each testbench built around it as a bench builds one
/// (`testbench::built`).
#[test]
fn a_plan_at_one_scale_of_the_stress_is_refused_at_another() {
    for wrapped in [false, true] {
        let at = |scale: Option<f64>| {
            let fixture = crate::tests::follower_of(&scaled(wrapped, scale));
            (fixture.clone(), first_with(&move || fixture.clone()))
        };
        let (fixture, first) = at(Some(1.0));
        assert_eq!(fixture.annotated.len(), 1, "wrapped {wrapped}");
        let round = gathered(
            None,
            &first,
            &types(),
            &responses(),
            &BTreeSet::new(),
            false,
            0,
        )
        .expect("a round");
        let previous = round.plan.clone();
        let next = BTreeMap::from([(
            "t/0/s/0".to_string(),
            planned(vec![simulation("s3")], Some("test.State2")),
        )]);
        let again = at(Some(1.0)).1;
        assert_eq!(again.identity(), previous.identity, "wrapped {wrapped}");
        assert!(
            gathered(
                Some(&previous),
                &again,
                &types(),
                &next,
                &BTreeSet::new(),
                false,
                1
            )
            .is_ok(),
            "wrapped {wrapped}"
        );
        for scale in [Some(0.0), Some(0.5), None] {
            let (other, first) = at(scale);
            // The same circuits: only what the block carries differs.
            assert_eq!(
                other.testbench.encode_to_vec(),
                fixture.testbench.encode_to_vec(),
                "wrapped {wrapped}, {scale:?}"
            );
            assert_eq!(
                gathered(
                    Some(&previous),
                    &first,
                    &types(),
                    &next,
                    &BTreeSet::new(),
                    false,
                    1
                )
                .err(),
                Some(vec![
                    "the previous plan is another pool's, of other calls".to_string()
                ]),
                "wrapped {wrapped}, {scale:?}"
            );
        }
    }
}

#[test]
fn first_refuses_inconsistent_call_pairing() {
    let base = first();

    // Mismatched type sets between requests and compile inputs.
    let err = First::new(
        base.calls.clone(),
        BTreeMap::from([("probe".to_string(), base.compile_inputs["probe"].clone())]),
    )
    .err()
    .expect("mismatched type sets refused");
    assert_eq!(
        err,
        "the first round's requests and compile inputs don't name the same types"
    );

    // Duplicate request id across types.
    let mut duplicate_across_types_calls = base.calls.clone();
    let mut duplicate_across_types_inputs = base.compile_inputs.clone();
    duplicate_across_types_calls
        .get_mut("scan")
        .unwrap()
        .requests[0]
        .id = "t/0/a/0".to_string();
    duplicate_across_types_inputs.get_mut("scan").unwrap().calls[0].id = "t/0/a/0".to_string();
    let err = First::new(duplicate_across_types_calls, duplicate_across_types_inputs)
        .err()
        .expect("duplicate request id across types refused");
    assert_eq!(err, "t/0/a/0 is called twice");

    // Missing compile input for a request id.
    let mut missing_input = base.compile_inputs.clone();
    missing_input.get_mut("probe").unwrap().calls.pop();
    let err = First::new(base.calls.clone(), missing_input)
        .err()
        .expect("missing compile input refused");
    assert!(err.contains("has no compile input"), "{err}");

    // Extra compile input not present in requests.
    let mut extra_input = base.compile_inputs.clone();
    extra_input
        .get_mut("probe")
        .unwrap()
        .calls
        .push(protocol::CompileCall {
            id: "t/9/extra/0".to_string(),
            fixture: "bench_tt".to_string(),
            ..Default::default()
        });
    let err = First::new(base.calls.clone(), extra_input)
        .err()
        .expect("extra compile input refused");
    assert!(err.contains("extra call t/9/extra/0"), "{err}");

    // Duplicate compile input id.
    let mut duplicate_input = base.compile_inputs.clone();
    let dup = duplicate_input["probe"].calls[0].clone();
    duplicate_input.get_mut("probe").unwrap().calls.push(dup);
    let err = First::new(base.calls.clone(), duplicate_input)
        .err()
        .expect("duplicate compile input refused");
    assert!(err.contains("compile inputs name t/0/a/0 twice"), "{err}");

    // Fixture name mismatch between request and compile input.
    let mut wrong_fixture = base.compile_inputs.clone();
    wrong_fixture.get_mut("probe").unwrap().calls[0].fixture = "bench_ss".to_string();
    let err = First::new(base.calls.clone(), wrong_fixture)
        .err()
        .expect("mismatched fixture refused");
    assert!(
        err.contains("names fixture bench_tt in requests but bench_ss in compile inputs"),
        "{err}"
    );
}

/// The analysis of `calls`' type `name`'s first call, an extraction's or
/// an advance's, of its first simulation.
fn first_analysis(
    calls: &BTreeMap<String, protocol::Requests>,
    name: &str,
) -> protocol::AnalysisResult {
    let results = match &calls[name].requests[0].call {
        Some(Call::Extract(extract)) => &extract.results,
        Some(Call::Advance(advance)) => &advance.results,
        other => panic!("{other:?}"),
    };
    results[0].analyses[0].clone()
}

/// A spec check's extractions name each analysis's plot, by its member's
/// set, its session, its file as its stage's index names it and its
/// points, and each series its vector there, holding no value, which a
/// type's program reads of the plot.
#[test]
fn extractions_name_their_plots() {
    let (first, plan, pool) = complete("named_extract");
    let (named, refused) = extractions(&plan, &first, &pool.stages()).expect("extractions");
    assert_eq!(refused.responses, Vec::new());
    let analysis = first_analysis(&named, "probe");
    let place = analysis.plot.as_option().expect("its plot");
    assert_eq!(
        (
            place.set.as_str(),
            place.session.as_str(),
            place.file.as_str(),
            place.points
        ),
        ("ordinary", "s0_0", "0_0_op.arrow", 1)
    );
    // `v(vdd)` and `i(VDD)`, the plot's vectors 0 and 1, the sweep the
    // first's.
    assert_eq!(
        (
            analysis.sweep.vector,
            analysis.voltages[0].values.vector,
            analysis.currents[0].values.vector,
        ),
        (Some(0), Some(0), Some(1))
    );
    assert_eq!(analysis.voltages[0].name, "vdd");
    assert_eq!(
        pool.real(&analysis, &analysis.voltages[0].values),
        vec![1.5]
    );
    assert_eq!(pool.real(&analysis, &analysis.sweep), vec![1.5]);
}

/// A search's advances name their plots as extractions do, and refuse what
/// a session read back otherwise in the words in which an extraction
/// refuses its call, failing the round.
#[test]
fn advances_name_their_plots_and_refuse_in_their_words() {
    let (first, plan, pool) = first_round("named_advance", |sessions| sessions);
    let named = advances(&plan, &first, &pool.stages())
        .expect("advances")
        .calls;
    let analysis = first_analysis(&named, "scan");
    let place = analysis.plot.as_option().expect("its plot");
    assert_eq!(
        (
            place.set.as_str(),
            place.session.as_str(),
            place.file.as_str()
        ),
        ("ordinary", "s0_1", "1_0_op.arrow")
    );
    assert_eq!(analysis.voltages[0].values.vector, Some(0));
    assert_eq!(
        pool.real(&analysis, &analysis.voltages[0].values),
        vec![1.75]
    );
    let (first, plan, pool) = first_round("named_advance_read_back", |mut sessions| {
        sessions[1].whole = Some(Default::default());
        sessions[1].seeded = Some(stages_testing::problems(&["seed 0: one"]));
        sessions
    });
    let why = advances(&plan, &first, &pool.stages()).expect_err("refused");
    assert!(
        why.contains(
            "ngspice didn't simulate Ledare's estimate of each finger's stress as its netlist \
             states it: seed 0: one"
        ),
        "{why}"
    );
}

/// ngspice's words of an abort, as the tests give them.
const ABORTED: &str = "doAnalyses: TRAN:  Timestep too small; time = 1.2e-09, timestep = \
                       1.25e-22: trouble with node out";

/// The ids of `responses`.
fn ids(responses: &protocol::Responses) -> Vec<&str> {
    responses.responses.iter().map(|r| r.id.as_str()).collect()
}

/// A simulation that its session records as failed refuses its call's
/// extraction in ngspice's words, its type not asked, and the other calls
/// are extracted. A call whose analyses followed an abort, here another
/// call's, in the same reading of the circuit is refused in the abort's
/// words, naming its plot.
#[test]
fn a_failed_simulation_is_its_calls_error_and_its_type_isnt_asked() {
    let (first, mut plan, pool) = first_round("failed_extract", |mut sessions| {
        for session in &mut sessions[..3] {
            session.name = Some("shared".to_string());
        }
        sessions[0].failed = vec![Failing::aborted(0, ABORTED)];
        let abort = stages_testing::file(0, 0, "op");
        sessions[1].failed = vec![Failing::after(0, &abort, ABORTED)];
        sessions[2].failed = vec![Failing::after(0, &abort, ABORTED)];
        sessions
    });
    for invocation in &mut plan.invocations {
        invocation.complete = true;
    }
    let (calls, refused) = extractions(&plan, &first, &pool.stages()).expect("extractions");
    assert_eq!(calls.keys().collect::<Vec<_>>(), ["probe"]);
    let probes: Vec<&str> = calls["probe"]
        .requests
        .iter()
        .map(|request| request.id.as_str())
        .collect();
    assert_eq!(probes, ["t/1/a/0"]);
    assert_eq!(ids(&refused), ["t/0/a/0", "t/0/s/0"]);
    assert_eq!(
        refused.responses[0].outcome,
        Some(Outcome::Error(format!("session k0_0: {ABORTED}")))
    );
    assert_eq!(
        refused.responses[1].outcome,
        Some(Outcome::Error(format!(
            "session k0_1: it followed an analysis that aborted in the same reading of the \
             circuit, 0_0_op.arrow: {ABORTED}"
        )))
    );
}

/// Of a call of several simulations, one aborted and one that followed an
/// abort, the abort's words are its error, whichever comes first.
#[test]
fn a_calls_abort_is_its_error_before_an_analysis_that_followed_one() {
    let (first, mut plan, pool) = first_round("failed_order", |mut sessions| {
        sessions[1].failed = vec![Failing::after(0, "elsewhere.arrow", "an earlier abort")];
        sessions[2].failed = vec![Failing::aborted(0, ABORTED)];
        sessions
    });
    for invocation in &mut plan.invocations {
        invocation.complete = true;
    }
    let (_, refused) = extractions(&plan, &first, &pool.stages()).expect("extractions");
    assert_eq!(ids(&refused), ["t/0/s/0"]);
    assert_eq!(
        refused.responses[0].outcome,
        Some(Outcome::Error(format!("session k0_2: {ABORTED}")))
    );
}

/// A search whose last stage's simulation failed has no advance: it ends
/// failed, its type not asked, and the round's other calls go on. The next
/// round's plan marks it failed and complete, its history and its state
/// kept; the pool's last round accepts it, and still refuses a call that
/// isn't finished; and its extraction is its error, in ngspice's words.
#[test]
fn a_search_whose_simulation_failed_ends_failed_and_the_round_goes_on() {
    let (first, mut plan, pool) = first_round("failed_advance", |mut sessions| {
        sessions[2].failed = vec![Failing::aborted(0, ABORTED)];
        sessions
    });
    // The second probe advances too, as a search's call would, its
    // simulation complete.
    assert_eq!(plan.invocations[2].id, "t/1/a/0");
    plan.invocations[2].complete = false;
    let advanced = advances(&plan, &first, &pool.stages()).expect("advances");
    assert_eq!(advanced.calls.keys().collect::<Vec<_>>(), ["probe"]);
    assert_eq!(advanced.calls["probe"].requests[0].id, "t/1/a/0");
    assert_eq!(ids(&advanced.failed), ["t/0/s/0"]);
    assert_eq!(
        advanced.failed.responses[0].outcome,
        Some(Outcome::Error(format!("session k0_2: {ABORTED}")))
    );
    let failed: BTreeSet<String> = ids(&advanced.failed)
        .into_iter()
        .map(str::to_string)
        .collect();
    let done = BTreeMap::from([(
        "t/1/a/0".to_string(),
        protocol::Response {
            outcome: Some(Outcome::Done(Box::new(WorkflowState {
                type_name: "test.End".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        },
    )]);
    let next = gathered(Some(&plan), &first, &types(), &done, &failed, false, 1).expect("a round");
    let scan = &next.plan.invocations[1];
    assert_eq!(scan.id, "t/0/s/0");
    assert!(scan.failed && scan.complete);
    assert_eq!(scan.stages, 1);
    assert_eq!(scan.state, plan.invocations[1].state);
    assert_eq!(scan.history, plan.invocations[1].history);
    assert!(next.plan.invocations[2].complete && !next.plan.invocations[2].failed);
    assert!(next.simulations.simulations.is_empty());
    // The last round accepts a call that ended failed, and refuses one
    // that isn't finished.
    let last = gathered(Some(&plan), &first, &types(), &done, &failed, true, 1)
        .expect("a call that ended failed, accepted");
    assert_eq!(last.plan, next.plan);
    let mut unfinished = done.clone();
    unfinished.insert(
        "t/0/s/0".to_string(),
        planned(vec![simulation("s3")], Some("test.State2")),
    );
    assert_eq!(
        gathered(
            Some(&plan),
            &first,
            &types(),
            &unfinished,
            &BTreeSet::new(),
            true,
            1
        )
        .err(),
        Some(vec![EXCEEDED.to_string()])
    );
    // Its extraction is its error; the other calls are extracted.
    let (calls, refused) = extractions(&last.plan, &first, &pool.stages()).expect("extractions");
    assert_eq!(calls.keys().collect::<Vec<_>>(), ["probe"]);
    assert_eq!(ids(&refused), ["t/0/s/0"]);
    assert_eq!(
        refused.responses[0].outcome,
        Some(Outcome::Error(format!("session k0_2: {ABORTED}")))
    );
    // A call that ended failed whose sessions record no failure is
    // refused, as no type can extract it.
    let (first, mut plan, pool) = first_round("failed_unrecorded", |sessions| sessions);
    for invocation in &mut plan.invocations {
        invocation.complete = true;
    }
    plan.invocations[1].failed = true;
    let (_, refused) = extractions(&plan, &first, &pool.stages()).expect("extractions");
    assert_eq!(
        refused.responses[0].outcome,
        Some(Outcome::Error(
            "t/0/s/0 ended failed, and its last stage's sessions record no failure".to_string()
        ))
    );
}

/// The round's plan refuses a call that ended failed where the previous
/// plan doesn't advance it, or its type answered it too.
#[test]
fn a_call_ends_failed_only_where_its_advance_said_so() {
    let first = first();
    let failed = BTreeSet::from(["t/0/s/0".to_string()]);
    assert_eq!(
        gathered(None, &first, &types(), &responses(), &failed, false, 0).err(),
        Some(vec![
            "t/0/s/0 ended failed, and the previous plan advances no such call".to_string()
        ])
    );
    let round = gathered(
        None,
        &first,
        &types(),
        &responses(),
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    let answered = BTreeMap::from([(
        "t/0/s/0".to_string(),
        planned(vec![simulation("s3")], Some("test.State2")),
    )]);
    assert_eq!(
        gathered(
            Some(&round.plan),
            &first,
            &types(),
            &answered,
            &failed,
            false,
            1
        )
        .err(),
        Some(vec![
            "t/0/s/0 ended failed, and its type answered it".to_string()
        ])
    );
}

/// Of a Monte Carlo session of three seeds whose second seed's analysis
/// failed, the second seed's call is failed and the first's and the
/// third's are measured, as sessions of each seed alone would give: a seed
/// reads the circuit again.
#[test]
fn a_failed_seed_between_two_good_ones_fails_its_own_call_alone() {
    let first = first_of(
        &bench_fixture,
        &[("t/0/a/1", "tt"), ("t/0/a/2", "tt"), ("t/0/a/3", "tt")],
        &[],
    );
    let point = || compile::Simulation {
        probes: Vec::new(),
        ..simulation("")
    };
    let responses: BTreeMap<String, protocol::Response> = ["t/0/a/1", "t/0/a/2", "t/0/a/3"]
        .into_iter()
        .map(|id| (id.to_string(), planned(vec![point()], None)))
        .collect();
    let round = gathered(
        None,
        &first,
        &[kind("probe", false)],
        &responses,
        &BTreeSet::new(),
        false,
        0,
    )
    .expect("a round");
    let sessions = (0..3u32)
        .map(|seed| Session {
            name: Some("mc".to_string()),
            seed: seed + 1,
            failed: if seed == 1 {
                vec![Failing::aborted(0, ABORTED)]
            } else {
                Vec::new()
            },
            ..Session::of(vec![self::point(seed)])
        })
        .collect();
    let mut pool = Pool::new(&scratch("monte_carlo"));
    pool.stage(round.simulations, sessions);
    // One member of the three seeds, each simulation its seed's.
    let index = &mut pool.compiled_mut()[0];
    index.members.truncate(1);
    index.members[0].seeds = vec![1, 2, 3];
    for simulation in &mut index.simulations {
        simulation.member = 0;
    }
    let (calls, refused) = extractions(&round.plan, &first, &pool.stages()).expect("extractions");
    let measured: Vec<f64> = calls["probe"]
        .requests
        .iter()
        .map(|request| {
            let Some(Call::Extract(extract)) = &request.call else {
                panic!("no extraction");
            };
            let analysis = &extract.results[0].analyses[0];
            pool.real(analysis, &analysis.voltages[0].values)[0]
        })
        .collect();
    let extracted: Vec<&str> = calls["probe"]
        .requests
        .iter()
        .map(|request| request.id.as_str())
        .collect();
    assert_eq!(extracted, ["t/0/a/1", "t/0/a/3"]);
    assert_eq!(measured, [1.5, 2.0]);
    assert_eq!(ids(&refused), ["t/0/a/2"]);
    assert_eq!(
        refused.responses[0].outcome,
        Some(Outcome::Error(format!("session k0_0: {ABORTED}")))
    );
}

fn quantity(value: f64, unit: &str) -> quantity_rust_proto::ledare::Quantity {
    quantity_rust_proto::ledare::Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

/// A measurement type that raises during planning or advancing reports one
/// message naming its test, measure, sample, condition values and stage, with
/// the exception as the headline and the Python traceback indented below.
#[test]
fn a_planning_or_advancing_error_names_test_condition_measure_sample_and_stage() {
    let mut first = first_of(
        &bench_fixture,
        &[("threshold/7/probe_m/0", "fs")],
        &[("threshold/13/thresh/0", "fs")],
    );
    let strongarm_condition = compile::Condition {
        corner: "fs".to_string(),
        passive_corner: "tt".to_string(),
        temperature: MessageField::some(quantity(125.0, "degC")),
        supply_scale: MessageField::some(quantity(1.0, "1")),
        supply_class: "core".to_string(),
        swept: vec![compile::Swept {
            name: "common_mode".to_string(),
            quantity: MessageField::some(quantity(0.8, "1")),
            ..Default::default()
        }],
        ..Default::default()
    };
    first.compile_inputs.get_mut("probe").unwrap().calls[0].condition =
        MessageField::some(strongarm_condition.clone());
    first.compile_inputs.get_mut("scan").unwrap().calls[0].condition =
        MessageField::some(strongarm_condition);

    let mut three_stage = kind("scan", true);
    three_stage.max_stages = 3;
    let types = vec![kind("probe", false), three_stage];

    // Stage 1: plan raises a Python traceback.
    let plan_tb = "\
Traceback (most recent call last):
  File \"_main/ledare/spec/measurements/program.py\", line 285, in _respond
    plan = measurement_type.plan(parameters, fixture)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File \"_main/blocks/example/m.py\", line 28, in plan
    raise ValueError(\"voltage 2.64 V is too high to plan\")
ValueError: voltage 2.64 V is too high to plan
";
    let round0_failing = BTreeMap::from([
        (
            "threshold/7/probe_m/0".to_string(),
            protocol::Response {
                outcome: Some(Outcome::Error(plan_tb.to_string())),
                ..Default::default()
            },
        ),
        (
            "threshold/13/thresh/0".to_string(),
            planned(vec![simulation("s1")], Some("test.State")),
        ),
    ]);
    let errors = gathered(
        None,
        &first,
        &types,
        &round0_failing,
        &BTreeSet::new(),
        false,
        0,
    )
    .expect_err("plan failure refused");
    assert_eq!(
        errors,
        vec![
            "\
test threshold, measure probe_m [threshold/7/probe_m/0] (fs, 125 °C, supply 1x, common_mode=0.8), plan (stage 1): ValueError: voltage 2.64 V is too high to plan
  Traceback (most recent call last):
    File \"_main/ledare/spec/measurements/program.py\", line 285, in _respond
      plan = measurement_type.plan(parameters, fixture)
             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    File \"_main/blocks/example/m.py\", line 28, in plan
      raise ValueError(\"voltage 2.64 V is too high to plan\")
  ValueError: voltage 2.64 V is too high to plan"
                .to_string()
        ]
    );

    // Succeed round 0, then fail round 1 (advance from stage 1).
    let round0_ok = BTreeMap::from([
        (
            "threshold/7/probe_m/0".to_string(),
            planned(vec![simulation("a")], None),
        ),
        (
            "threshold/13/thresh/0".to_string(),
            planned(vec![simulation("s1")], Some("test.State")),
        ),
    ]);
    let r0 =
        gathered(None, &first, &types, &round0_ok, &BTreeSet::new(), false, 0).expect("round 0 ok");
    let advance_tb = "\
Traceback (most recent call last):
  File \"_main/ledare/spec/measurements/program.py\", line 299, in _respond
    step = measurement_type.advance(
           ^^^^^^^^^^^^^^^^^^^^^^^^^
  File \"_main/blocks/strongarm/measurements/decision_threshold.py\", line 210, in advance
    raise ValueError(
ValueError: threshold scan has no resolved negative-to-positive transition
";
    let round1_failing = BTreeMap::from([(
        "threshold/13/thresh/0".to_string(),
        protocol::Response {
            outcome: Some(Outcome::Error(advance_tb.to_string())),
            ..Default::default()
        },
    )]);
    let errors = gathered(
        Some(&r0.plan),
        &first,
        &types,
        &round1_failing,
        &BTreeSet::new(),
        false,
        1,
    )
    .expect_err("advance from stage 1 refused");
    assert_eq!(
        errors,
        vec![
            "\
test threshold, measure thresh [threshold/13/thresh/0] (fs, 125 °C, supply 1x, common_mode=0.8), advance from stage 1: ValueError: threshold scan has no resolved negative-to-positive transition
  Traceback (most recent call last):
    File \"_main/ledare/spec/measurements/program.py\", line 299, in _respond
      step = measurement_type.advance(
             ^^^^^^^^^^^^^^^^^^^^^^^^^
    File \"_main/blocks/strongarm/measurements/decision_threshold.py\", line 210, in advance
      raise ValueError(
  ValueError: threshold scan has no resolved negative-to-positive transition"
                .to_string()
        ]
    );

    // Advance stage 1 into stage 2, then fail on advance from stage 2 (both
    // with an error outcome and with an invalid empty-plans step).
    let round1_ok = BTreeMap::from([(
        "threshold/13/thresh/0".to_string(),
        planned(vec![simulation("s2")], Some("test.State2")),
    )]);
    let r1 = gathered(
        Some(&r0.plan),
        &first,
        &types,
        &round1_ok,
        &BTreeSet::new(),
        false,
        1,
    )
    .expect("round 1 ok");
    let round2_empty = BTreeMap::from([(
        "threshold/13/thresh/0".to_string(),
        planned(Vec::new(), Some("test.State3")),
    )]);
    let errors = gathered(
        Some(&r1.plan),
        &first,
        &types,
        &round2_empty,
        &BTreeSet::new(),
        false,
        2,
    )
    .expect_err("empty step in advance from stage 2 refused");
    assert_eq!(
        errors,
        vec![
            "test threshold, measure thresh [threshold/13/thresh/0] (fs, 125 °C, supply 1x, common_mode=0.8), advance from stage 2: a measurement step must request simulations"
                .to_string()
        ]
    );

    // Missing response and missing outcome also carry test, condition and stage.
    let missing = gathered(
        Some(&r1.plan),
        &first,
        &types,
        &BTreeMap::new(),
        &BTreeSet::new(),
        false,
        2,
    )
    .expect_err("missing response refused");
    assert_eq!(
        missing,
        vec![
            "test threshold, measure thresh [threshold/13/thresh/0] (fs, 125 °C, supply 1x, common_mode=0.8), advance from stage 2: no response"
                .to_string()
        ]
    );
    let no_outcome = BTreeMap::from([(
        "threshold/13/thresh/0".to_string(),
        protocol::Response::default(),
    )]);
    let missing_outcome = gathered(
        Some(&r1.plan),
        &first,
        &types,
        &no_outcome,
        &BTreeSet::new(),
        false,
        2,
    )
    .expect_err("empty outcome refused");
    assert_eq!(
        missing_outcome,
        vec![
            "test threshold, measure thresh [threshold/13/thresh/0] (fs, 125 °C, supply 1x, common_mode=0.8), advance from stage 2: advance gave no next stage or end"
                .to_string()
        ]
    );
}

/// `describe_compile_condition` and `format_call_error` render every condition
/// field from `CompileInputs`: corners, non-typical passives, temperature,
/// supply scale and non-core class, swept axes, Monte Carlo seeds, mismatch
/// masks, gradients, and fallbacks for empty conditions or custom ids.
#[test]
fn condition_formatting_covers_passive_corner_supply_swept_samples_masks_and_gradients() {
    let full = compile::Condition {
        corner: "ss".to_string(),
        passive_corner: "hh".to_string(),
        temperature: MessageField::some(quantity(-40.0, "degC")),
        supply_scale: MessageField::some(quantity(1.95 / 1.8, "1")),
        supply_class: "core".to_string(),
        swept: vec![
            compile::Swept {
                name: "common_mode".to_string(),
                quantity: MessageField::some(quantity(0.8, "1")),
                ..Default::default()
            },
            compile::Swept {
                name: "iin".to_string(),
                quantity: MessageField::some(quantity(20e-6, "A")),
                ..Default::default()
            },
        ],
        sample: 5,
        mismatch: true,
        process: false,
        mismatch_mask: MessageField::some(compile::MismatchMask {
            kind: Some(compile::mismatch_mask::Kind::Only(Box::new(
                compile::PathList {
                    paths: vec!["DUT/M1".to_string(), "DUT/M2".to_string()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        describe_compile_condition(&full),
        "ss, passives hh, -40 °C, supply 1.083x, common_mode=0.8, iin=2e-05 A, mismatch sample 5, only [DUT/M1, DUT/M2]"
    );

    let io_and_threshold_gradient = compile::Condition {
        corner: "tt".to_string(),
        passive_corner: "tt".to_string(),
        temperature: MessageField::some(quantity(300.0, "K")),
        supply_scale: MessageField::some(quantity(0.9, "1")),
        supply_class: "io".to_string(),
        gradient: MessageField::some(compile::Gradient {
            polarity: "nmos".to_string(),
            dx: 1.0,
            dy: 0.0,
            size: Some(compile::gradient::Size::Threshold(Box::new(quantity(
                10.0, "V/m",
            )))),
            ..Default::default()
        }),
        ..Default::default()
    };
    // `degC` is a dimension apart from `K` in Ledare's unit system, so a
    // Kelvin quantity falls back to its written unit rather than converting.
    assert_eq!(
        describe_compile_condition(&io_and_threshold_gradient),
        "tt, 300 K, io supply 0.9x, NMOS threshold gradient 10 V/m along (1, 0)"
    );

    let process_and_current_gradient = compile::Condition {
        corner: "ff".to_string(),
        temperature: MessageField::some(quantity(27.0, "degC")),
        supply_scale: MessageField::some(quantity(1.1, "1")),
        sample: 2,
        mismatch: true,
        process: true,
        mismatch_mask: MessageField::some(compile::MismatchMask {
            kind: Some(compile::mismatch_mask::Kind::Without(Box::new(
                compile::PathList {
                    paths: vec!["DUT/X1".to_string()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }),
        gradient: MessageField::some(compile::Gradient {
            polarity: "pmos".to_string(),
            dx: 0.0,
            dy: 1.0,
            size: Some(compile::gradient::Size::CurrentFactor(Box::new(quantity(
                -10.0, "1/m",
            )))),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        describe_compile_condition(&process_and_current_gradient),
        "ff, 27 °C, supply 1.1x, mismatch and process sample 2, without [DUT/X1], PMOS current factor gradient -10 /m along (0, 1)"
    );

    let no_mismatch = compile::Condition {
        corner: "tt".to_string(),
        sample: 1,
        mismatch: false,
        process: true,
        mismatch_mask: MessageField::some(compile::MismatchMask {
            kind: Some(compile::mismatch_mask::Kind::None(true)),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        describe_compile_condition(&no_mismatch),
        "tt, process sample 1, no mismatch"
    );

    // Empty condition omits parentheses; non-4-part id stays verbatim.
    assert_eq!(
        format_call_error(
            "search",
            Some(&compile::Condition::default()),
            Phase::Plan,
            "bad setup"
        ),
        "search, plan (stage 1): bad setup"
    );
    assert_eq!(
        format_call_error("offset/0/vos/4", None, Phase::Advance { stage: 2 }, "boom"),
        "test offset, measure vos [offset/0/vos/4], advance from stage 2: boom"
    );
}

/// Headline extraction keeps the traceback out of the headline for multi-line
/// exception messages, chained tracebacks, Python 3.11+ `ExceptionGroup`s, and
/// plain multi-line errors, while keeping the full details indented below.
#[test]
fn traceback_headline_handles_multiline_chained_exception_group_and_plain_errors() {
    let cond = compile::Condition {
        corner: "fs".to_string(),
        temperature: MessageField::some(quantity(125.0, "degC")),
        supply_scale: MessageField::some(quantity(1.0, "1")),
        ..Default::default()
    };

    // Multi-line exception message takes the exception's first line, not its tail.
    let multiline_tb = "\
Traceback (most recent call last):
  File \"m.py\", line 10, in advance
    raise ValueError(\"threshold scan failed\\ndetail line 1\\ndetail line 2\")
ValueError: threshold scan failed
detail line 1
detail line 2
";
    let formatted = format_call_error(
        "offset/0/thresh/0",
        Some(&cond),
        Phase::Advance { stage: 1 },
        multiline_tb,
    );
    assert_eq!(
        formatted.lines().next(),
        Some(
            "test offset, measure thresh [offset/0/thresh/0] (fs, 125 °C, supply 1x), advance from stage 1: ValueError: threshold scan failed"
        )
    );
    assert!(formatted.contains("\n  Traceback (most recent call last):"));
    assert!(formatted.contains("\n  detail line 2"));

    // Chained traceback takes the outer exception as headline and preserves
    // both tracebacks without trailing spaces on blank lines.
    let chained_tb = "\
Traceback (most recent call last):
  File \"m.py\", line 5, in helper
    1 / 0
ZeroDivisionError: division by zero

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File \"m.py\", line 12, in advance
    raise RuntimeError(\"outer failure\") from exc
RuntimeError: outer failure
";
    let formatted = format_call_error(
        "offset/0/thresh/0",
        Some(&cond),
        Phase::Advance { stage: 2 },
        chained_tb,
    );
    assert_eq!(
        formatted.lines().next(),
        Some(
            "test offset, measure thresh [offset/0/thresh/0] (fs, 125 °C, supply 1x), advance from stage 2: RuntimeError: outer failure"
        )
    );
    assert!(formatted.contains("\n\n  The above exception was the direct cause"));
    assert!(formatted.contains("\n  ZeroDivisionError: division by zero"));

    // Python 3.11+ ExceptionGroup with a nested sub-exception traceback takes
    // the outer ExceptionGroup line, not the nested sub-exception.
    let group_tb = concat!(
        "  + Exception Group Traceback (most recent call last):\n",
        "  |   File \"m.py\", line 10, in plan\n",
        "  |     raise ExceptionGroup(\"two failures\", [exc1, exc2])\n",
        "  | ExceptionGroup: two failures (2 sub-exceptions)\n",
        "  +-+---------------- 1 ----------------\n",
        "    | Traceback (most recent call last):\n",
        "    |   File \"m.py\", line 3, in helper\n",
        "    |     raise ValueError(\"first\")\n",
        "    | ValueError: first\n",
        "    +---------------- 2 ----------------\n",
        "    | KeyError: 'second'\n",
        "    +------------------------------------\n",
    );
    let formatted = format_call_error("offset/0/thresh/0", Some(&cond), Phase::Plan, group_tb);
    assert_eq!(
        formatted.lines().next(),
        Some(
            "test offset, measure thresh [offset/0/thresh/0] (fs, 125 °C, supply 1x), plan (stage 1): ExceptionGroup: two failures (2 sub-exceptions)"
        )
    );
    assert!(formatted.contains("\n    + Exception Group Traceback (most recent call last):"));
    assert!(formatted.contains("\n      | KeyError: 'second'"));

    // Plain multi-line non-traceback error puts first line in headline and
    // indents the remaining lines below without duplicating the first line.
    let plain_multi = "circuit failed to compile\nnode out is floating\n";
    assert_eq!(
        format_call_error("offset/0/thresh/0", Some(&cond), Phase::Plan, plain_multi),
        "test offset, measure thresh [offset/0/thresh/0] (fs, 125 °C, supply 1x), plan (stage 1): circuit failed to compile\n  node out is floating"
    );
}
