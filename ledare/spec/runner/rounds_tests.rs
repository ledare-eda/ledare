// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! rounds.rs's and results.rs's tests: a pool's rounds of two types of the
//! tests' own, a type of one stage, `probe`, and a search of at most two,
//! `scan`, on results written to a directory of their own.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Netlist, Package, Port, SourceValue, VoltageSource,
    device, module, port,
};
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{
    CombinedSession, Preparation, PreparedSession, StressedModule, StressedSession, WorkflowState,
};
use session_buffa_proto::ledare::sim::{Output, SessionRequest};
use session_testing::write_session;
use sha2::{Digest, Sha256};
use spec_format::{FileDescriptorSet, MeasurementType};

use crate::compile;
use crate::lookup::{StagePlans, fixture_view};
use crate::protocol::{self, request::Call, response::Outcome};
use crate::results::{Results, Unread};
use crate::rounds::{EXCEEDED, First, advances, collected, extractions, gathered};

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

/// The PDK of the first round's calls, by its name alone.
fn pdk() -> Pdk {
    Pdk {
        name: "test".to_string(),
        ..Default::default()
    }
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
        let mut inputs = protocol::CompileInputs {
            pdk: MessageField::some(pdk()),
            ..Default::default()
        };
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
    let (probe_reqs, probe_inputs) = build(vec![call("t/0/a/0", "tt"), call("t/1/a/0", "ss")]);
    let (scan_reqs, scan_inputs) = build(vec![call("t/0/s/0", "tt")]);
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

#[test]
fn the_first_rounds_plan_is_plan_stage_s() {
    let first = first();
    let round = gathered(None, &first, &types(), &responses(), false, 0).expect("a round");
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
        [("t/0/a/0", 0), ("t/0/s/0", 0), ("t/0/s/0", 1), ("t/1/a/0", 0)]
    );
    // Each fixture once, by its bytes: the calls' fixtures are one circuit.
    assert_eq!(file.fixtures, vec![bench_fixture()]);
    assert!(file.simulations.iter().all(|found| found.fixture == 0));
    // Each simulation at its call's condition, as the type planned it.
    let corners: Vec<&str> = file
        .simulations
        .iter()
        .map(|found| found.condition.as_option().expect("a condition").corner.as_str())
        .collect();
    assert_eq!(corners, ["tt", "tt", "tt", "ss"]);
    assert_eq!(
        file.simulations[2].simulation.as_option(),
        Some(&simulation("s2"))
    );
    // A nominal condition deals no estimate, and the block chose none.
    assert!(file.estimates.is_empty());
    assert!(file.simulations.iter().all(|found| found.estimates.is_empty()));
    // Its last round refuses the scan, which isn't done.
    assert_eq!(
        gathered(None, &first, &types(), &responses(), true, 0).err(),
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
    let round = gathered(None, &first, &types(), &responses(), false, 0).expect("a round");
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
    given.insert(
        "t/0/s/0".to_string(),
        planned(vec![simulation("s1")], None),
    );
    let errors = gathered(None, &first, &types(), &given, false, 0).expect_err("refused");
    assert_eq!(
        errors,
        [
            "t/0/s/0: scan planned no state, which a search's first stage gives".to_string(),
            "t/1/a/0: it raised".to_string(),
            "t/0/a/0: a measurement step must request simulations".to_string(),
        ]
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
    let round = gathered(None, &first, &types(), &responses(), false, 0).expect("a round");
    let previous = round.plan.clone();
    let next = BTreeMap::from([(
        "t/0/s/0".to_string(),
        planned(vec![simulation("s3")], Some("test.State2")),
    )]);
    let second = gathered(Some(&previous), &first, &types(), &next, false, 1).expect("a round");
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
        gathered(Some(&second.plan), &first, &types(), &next, false, 2).err(),
        Some(vec!["t/0/s/0 exceeded its 2 stage budget".to_string()])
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
    let last = gathered(Some(&second.plan), &first, &types(), &done, true, 2).expect("done");
    assert!(last.plan.invocations.iter().all(|i| i.complete));
    assert_eq!(last.plan.invocations[1].history, scan.history);
    assert!(last.simulations.simulations.is_empty());
}

// The readers' tests, of a pool's results read by its plans' sessions,
// which step 6's readers of each stage's index replace: left out of the
// build until the readers read the index (proposals/pdk_packages.md, step 6).
#[cfg(any())]
mod readers {
use super::*;

/// A valid binary Operating Point raw plot with `v(vdd) = vdd` and
/// `i(vvdd) = current`.
fn op_raw(vdd: f64, current: f64) -> Vec<u8> {
    let header = "Title: * test\nDate: now\nPlotname: Operating Point\nFlags: real\nNo. Variables: 2\nNo. Points: 1\nVariables:\n\t0\tv(vdd)\tvoltage\n\t1\ti(vvdd)\tcurrent\nBinary:\n";
    let mut bytes = header.as_bytes().to_vec();
    bytes.extend_from_slice(&vdd.to_le_bytes());
    bytes.extend_from_slice(&current.to_le_bytes());
    bytes
}

/// Builds a `StagePlans` for stage `stage` from a round's `responses` map.
fn stage_plans(stage: u32, given: &BTreeMap<String, protocol::Response>) -> StagePlans {
    let mut plans = StagePlans::new();
    let responses = protocol::Responses {
        responses: given
            .iter()
            .map(|(id, response)| {
                let mut entry = response.clone();
                entry.id = id.clone();
                entry
            })
            .collect(),
        ..Default::default()
    };
    plans.add(stage, &responses).expect("plans");
    plans
}

/// The real values of `series` of `analysis`, which names its plot among
/// the sessions of `directory`, read as a type's program reads them.
fn values_of(
    directory: &Path,
    analysis: &protocol::AnalysisResult,
    series: &protocol::Series,
) -> Vec<f64> {
    let place = analysis.plot.as_option().expect("a named plot");
    let path = directory.join(&place.session).join(&place.file);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let plot = unsafe { waveforms_read::Waveforms::open(&path) }.expect("its plot");
    let index = series.vector.expect("its vector") as usize;
    match plot.vector(index).expect("its values") {
        waveforms_read::Values::Real(real) => real.to_vec(),
        waveforms_read::Values::Complex { .. } => panic!("an operating point read as complex"),
    }
}

/// A directory of the results of `requests`' sessions, each an Operating Point
/// raw plot at its seed, and the results' reader.
fn results(name: &str, plan: &Preparation) -> (PathBuf, Results) {
    let directory =
        std::env::temp_dir().join(format!("rounds_tests_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    for (index, session) in plan
        .invocations
        .iter()
        .flat_map(|i| &i.sessions)
        .enumerate()
    {
        write_session(
            &directory.join(&session.digest),
            &session.digest,
            &[(
                &format!("{}_0.raw", session.seed),
                &op_raw(1.5 + 0.25 * index as f64, -1e-3),
            )],
        );
    }
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { Results::new(vec![directory.clone()], Vec::new(), &plan.combined) };
    (directory, found)
}

#[test]
fn each_call_is_extracted_or_refused_with_why() {
    let first = first();
    let stage1_responses = responses();
    let mut plan = gathered(None, &first, &types(), &stage1_responses, false)
        .expect("a round")
        .plan;
    for invocation in &mut plan.invocations {
        invocation.complete = true;
    }
    let plans = stage_plans(1, &stage1_responses);
    let (directory, mut found) = results("extract", &plan);
    // The second probe's result is missing.
    let mut missing = plan.clone();
    missing.invocations[2].sessions[0].digest = "f".repeat(64);
    let (calls, refused) =
        extractions(&missing, &first, &plans, &mut found, &BTreeMap::new()).expect("extractions");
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
    assert_eq!(extract.results[0].analyses[0].voltages[0].name, "vdd");
    let analysis = &extract.results[0].analyses[0];
    assert_eq!(
        values_of(&directory, analysis, &analysis.voltages[0].values),
        vec![1.75]
    );
    assert_eq!(refused.responses.len(), 1);
    assert_eq!(refused.responses[0].id, "t/1/a/0");
    assert_eq!(
        refused.responses[0].outcome,
        Some(Outcome::Error(format!(
            "missing simulation result {}",
            "f".repeat(64)
        )))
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
    std::fs::remove_dir_all(directory).expect("removed");
}

/// The first round's plan, every call complete, its stage plans, and a
/// directory of its results.
fn complete(name: &str) -> (First, StagePlans, Preparation, PathBuf) {
    let first = first();
    let stage1_responses = responses();
    let mut plan = gathered(None, &first, &types(), &stage1_responses, false)
        .expect("a round")
        .plan;
    for invocation in &mut plan.invocations {
        invocation.complete = true;
    }
    let plans = stage_plans(1, &stage1_responses);
    let (directory, _) = results(name, &plan);
    (first, plans, plan, directory)
}

/// Replaces preparation_test.py's
/// `test_a_request_simulated_with_both_models_has_a_result_of_each`, of the
/// reader: one request simulated with the PDK's models and with the copy
/// that deals mismatch has a result of each under its one digest, each in
/// its models' directory; read with the PDK's models, then the copy's, then
/// the PDK's again through one `Results`, each read is its own models'
/// result.
#[test]
fn one_digest_is_read_of_each_models() {
    let directory =
        std::env::temp_dir().join(format!("rounds_tests_both_models_{}", std::process::id()));
    let (plain, dealt) = (directory.join("plain"), directory.join("dealt"));
    for (place, text) in [(&plain, b"plain"), (&dealt, b"dealt")] {
        write_session(&place.join("d"), "d", &[("0_0.show", text)]);
    }
    let text = |found: Result<crate::results::SessionFiles, Unread>| {
        found
            .expect("a result")
            .text("0_0.show")
            .expect("its text")
            .to_vec()
    };
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { Results::new(vec![plain.clone()], vec![dealt.clone()], &[]) };
    assert_eq!(text(found.result("d", false)), b"plain");
    assert_eq!(text(found.result("d", true)), b"dealt");
    assert_eq!(text(found.result("d", false)), b"plain");
    std::fs::remove_dir_all(directory).expect("removed");
}

#[test]
fn a_result_that_the_filesystem_fails_to_give_fails_the_extraction() {
    // A directory where the probes' result is, which no data puts there.
    let (first, plans, plan, directory) = complete("unread");
    let digest = plan.invocations[0].sessions[0].digest.clone();
    let path = directory.join(&digest).join("session.binpb");
    std::fs::remove_file(&path).expect("removed");
    std::fs::create_dir(&path).expect("a directory in its place");
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { Results::new(vec![directory.clone()], Vec::new(), &plan.combined) };
    assert!(matches!(found.result(&digest, false), Err(Unread::Io(_))));
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut found = unsafe { Results::new(vec![directory.clone()], Vec::new(), &plan.combined) };
    let why = extractions(&plan, &first, &plans, &mut found, &BTreeMap::new())
        .expect_err("the action fails, refusing no call");
    assert!(
        why.starts_with(&format!("t/0/a/0: {}: ", path.display())),
        "{why}"
    );
    std::fs::remove_dir_all(directory).expect("removed");

    // A result that can't be read, of the scan; of a user whom permissions
    // don't hold, as root, it reads.
    let (first, plans, plan, directory) = complete("unreadable");
    let digest = plan.invocations[1].sessions[0].digest.clone();
    let path = directory.join(&digest).join("session.binpb");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).expect("its mode");
    if std::fs::read(&path).is_err() {
        // SAFETY: the test's own directories, which nothing else writes while it reads them.
        let mut found =
            unsafe { Results::new(vec![directory.clone()], Vec::new(), &plan.combined) };
        let why = extractions(&plan, &first, &plans, &mut found, &BTreeMap::new())
            .expect_err("the action fails, refusing no call");
        assert!(
            why.starts_with(&format!("t/0/s/0: {}: ", path.display())),
            "{why}"
        );
    }
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("its mode");
    std::fs::remove_dir_all(directory).expect("removed");
}

#[test]
fn a_member_reads_its_own_of_its_sessions_outputs() {
    // Read through a combined session's files.
    let directory =
        std::env::temp_dir().join(format!("rounds_tests_member_{}", std::process::id()));
    let (first, second) = (op_raw(1.0, -1e-3), op_raw(2.0, -2e-3));
    write_session(
        &directory.join("s"),
        "s",
        &[
            ("m0_0_0.raw", &first),
            ("m1_0_0.raw", &second),
            ("stress_3.show", b"stress_3.show"),
            ("other", b"other"),
        ],
    );
    let combined = CombinedSession {
        digest: "s".to_string(),
        members: vec!["a".to_string(), "b".to_string()],
        shared_outputs: vec!["stress_3.show".to_string()],
        ..Default::default()
    };
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { Results::new(vec![directory.clone()], Vec::new(), &[combined]) };
    let own = found.result("b", false).expect("b's files");
    assert_eq!(own.digest(), "b");
    assert_eq!(
        own.names(),
        Ok(vec!["0_0.raw".to_string(), "stress_3.show".to_string()])
    );
    assert_eq!(
        own.plot_path("0_0.raw"),
        Ok(Some(directory.join("s").join("m1_0_0.arrow")))
    );
    assert_eq!(own.text("stress_3.show"), Some(&b"stress_3.show"[..]));
    assert_eq!(own.text("other"), None);
    assert_eq!(
        found.result("b", true).err(),
        Some(Unread::Data(
            "missing simulation result b with the models that deal mismatch".to_string()
        ))
    );
    std::fs::remove_dir_all(directory).expect("removed");
}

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
        let round = gathered(None, &first, &types(), &responses(), false, 0).expect("a round");
        let previous = round.plan.clone();
        let next = BTreeMap::from([(
            "t/0/s/0".to_string(),
            planned(vec![simulation("s3")], Some("test.State2")),
        )]);
        let again = at(Some(1.0)).1;
        assert_eq!(again.identity(), previous.identity, "wrapped {wrapped}");
        assert!(
            gathered(Some(&previous), &again, &types(), &next, false, 1).is_ok(),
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
                gathered(Some(&previous), &first, &types(), &next, false, 1).err(),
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

// The tests of the plots that a reader's results name, of a pool's results
// read by its plans' sessions, which step 6's readers of each stage's index
// replace: left out of the build until the readers read the index
// (proposals/pdk_packages.md, step 6).
#[cfg(any())]
mod named {
use super::*;

/// The analysis of `calls`' type `name`'s first call, an extraction's or
/// an advance's, of its first session.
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

/// A spec check's extractions name each analysis's plot and each series its
/// vector there, holding no value, which a type's program reads; and refuse,
/// in the words in which they refused the values that they gave before they
/// named plots, a result that is missing and a session that says that it
/// was read back otherwise than this run reads back each finger's stress.
#[test]
fn extractions_name_their_plots_and_refuse_in_their_words() {
    let (first, plans, plan, directory) = complete("named_extract");
    let mut given = plan.clone();
    given.invocations[2].sessions[0].digest = "f".repeat(64);
    given.invocations[1].sessions[0].read_back = "another".to_string();
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut found = unsafe { Results::new(vec![directory.clone()], Vec::new(), &given.combined) };
    let (named, refused_named) =
        extractions(&given, &first, &plans, &mut found, &BTreeMap::new()).expect("extractions");
    let refused: Vec<(&str, &Option<Outcome>)> = refused_named
        .responses
        .iter()
        .map(|response| (response.id.as_str(), &response.outcome))
        .collect();
    assert_eq!(refused.len(), 2);
    assert_eq!(refused[0].0, "t/0/s/0");
    assert!(
        matches!(refused[0].1, Some(Outcome::Error(why)) if why.starts_with("the session was read back by 'another'")),
        "{refused:?}"
    );
    assert_eq!(
        refused[1],
        (
            "t/1/a/0",
            &Some(Outcome::Error(format!(
                "missing simulation result {}",
                "f".repeat(64)
            )))
        )
    );
    let digest = &given.invocations[0].sessions[0].digest;
    let analysis = first_analysis(&named, "probe");
    let place = analysis.plot.as_option().expect("its plot");
    assert_eq!(
        (
            place.session.as_str(),
            place.file.as_str(),
            place.points,
            place.mismatch_models
        ),
        (digest.as_str(), "0_0.arrow", 1, false)
    );
    // `v(vdd)` and `i(vvdd)`, the plot's vectors 0 and 1, the sweep the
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
    // The probes' shared session's, the last that `results` wrote of it.
    assert_eq!(
        values_of(&directory, &analysis, &analysis.voltages[0].values),
        vec![2.0]
    );
    std::fs::remove_dir_all(directory).expect("removed");
}

/// A search's advances name their plots as extractions do, and refuse what
/// a session read back otherwise in the words in which they refused its
/// values, failing the round.
#[test]
fn advances_name_their_plots_and_refuse_in_their_words() {
    let first = first();
    let stage1_responses = responses();
    let round = gathered(None, &first, &types(), &stage1_responses, false).expect("a round");
    let previous = merged(&round);
    let plans = stage_plans(1, &stage1_responses);
    let (directory, _) = results("named_advance", &previous);
    let advanced = |plan: &Preparation| {
        // SAFETY: the test's own directories, which nothing else writes while it reads them.
        let mut found =
            unsafe { Results::new(vec![directory.clone()], Vec::new(), &plan.combined) };
        advances(plan, &first, &plans, &mut found, &BTreeMap::new())
    };
    let named = advanced(&previous).expect("advances");
    let analysis = first_analysis(&named, "scan");
    let place = analysis.plot.as_option().expect("its plot");
    assert_eq!(place.session, previous.invocations[1].sessions[0].digest);
    assert_eq!(place.file, "0_0.arrow");
    assert_eq!(analysis.voltages[0].values.vector, Some(0));
    assert_eq!(
        values_of(&directory, &analysis, &analysis.voltages[0].values),
        vec![1.75]
    );
    let mut read_back = previous.clone();
    read_back.invocations[1].sessions[0].read_back = "another".to_string();
    let why = advanced(&read_back).expect_err("refused");
    assert!(
        why.starts_with("the session was read back by 'another'"),
        "{why}"
    );
    std::fs::remove_dir_all(directory).expect("removed");
}
}
