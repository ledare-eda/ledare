// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The held-equal listing of a synthetic pool of today's format: a stage of a
//! session of two members, which three simulations of two invocations are;
//! a stage of an AC analysis's session, whose plot is complex, and of a
//! Monte Carlo sample's session of two seeds with the models that deal
//! mismatch, which reads each seed back; and a last stage that plans
//! nothing. Its results are written here, its plots with `waveforms_write`.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Message};
use gate_rust_proto::ledare::spec::gate::held_file::Content;
use gate_rust_proto::ledare::spec::gate::{HeldKind, HeldPlace, HeldPool, PoolKind};
use preparation_rust_proto::ledare::spec::{
    CombinedSession, Preparation, PreparedInvocation, PreparedSession, StressedModule,
    StressedSession,
};
use session_buffa_proto::ledare::sim::{Output, SessionRequest, SessionResult, Waveform};
use waveforms_write::{Plot, Vector, write_columns};

use crate::cli::{Action, parse_args};
use crate::held::{
    Facts, MISMATCH, ORDINARY, PDK_FACTS, SessionDirectories, StageSession, held_pool,
    parse_held_build_events, place_of, stage_sessions,
};
use crate::sha256_hex;
use crate::tests::{TestDir, calibration_invocation, write_bytes, write_plan};
use pool_gate_resolve::Cells;
use spec_runner::readback::Coefficients;

pub(crate) const LABEL: &str = "//blocks/amp:amp_gf180mcuD_simulations";
pub(crate) const K1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
pub(crate) const K2: &str = "2222222222222222222222222222222222222222222222222222222222222222";

/// A deck of the block under test `XDUT`, whose cell `nfet_03v3` builds one
/// device, and whose net `mid` the capture saves; `tag` tells the decks
/// apart.
fn deck(tag: &str) -> String {
    format!(
        "* ledare testbench tb_{tag}\n.subckt amp a y vdd vss\nXM1 y a vss vss nfet_03v3 w=1u l=1u\n\
         Rint y mid 1\nRmid mid vss 1k\n.ends amp\nXDUT in out vdd 0 amp\nVVDD vdd 0 DC 3.3\n\
         VVIN in 0 DC 1 AC 1\n.control\nop\n.endc\n.end\n"
    )
}

fn plot_output(name: &str, prefix: &str) -> Output {
    Output {
        name: name.to_string(),
        plot_prefix: prefix.to_string(),
        ..Default::default()
    }
}

fn text_output(name: &str) -> Output {
    Output {
        name: name.to_string(),
        text: true,
        ..Default::default()
    }
}

fn request(tag: &str, outputs: Vec<Output>) -> SessionRequest {
    SessionRequest {
        deck: deck(tag),
        spiceinit: vec!["set ngbehavior=hsa".to_string()],
        outputs,
        ..Default::default()
    }
}

fn vector(name: &str, kind: &str) -> Vector {
    Vector {
        name: name.to_string(),
        kind: kind.to_string(),
        unit: String::new(),
    }
}

pub(crate) fn write_plot(
    path: &Path,
    name: &str,
    complex: bool,
    vectors: &[(&str, &str)],
    columns: &[&[f64]],
) {
    let plot = Plot {
        name: name.to_string(),
        complex,
        vectors: vectors.iter().map(|(n, k)| vector(n, k)).collect(),
    };
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_columns(&plot, columns, File::create(path).unwrap()).unwrap();
}

const OP: &[(&str, &str)] = &[
    ("v(in)", "voltage"),
    ("v(out)", "voltage"),
    ("i(vvdd)", "current"),
];
const CAPTURE: &[(&str, &str)] = &[
    ("v(in)", "voltage"),
    ("v(out)", "voltage"),
    ("i(vvdd)", "current"),
    ("v(xdut.mid)", "voltage"),
];

const LISTING: &str = " BSIM4v5: Berkeley Short Channel IGFET Model-4
     device m.xdut.xm1.m0
      model nfet_03v3.9
         id 0.001
        vgs ?????????

 Vsource: Independent voltage source
     device vvin vvdd
          i 0 -0.001
";

/// A read-back of the block under test's one MOSFET, its delvto `delvto`:
/// of a finger whose diffusion lengths are the coefficients' reference
/// (`facts`), so that the estimate shifts it by nothing, and a sample's two
/// read-backs, of `delvto` and of its negation, hold to it.
fn read_back(delvto: &str) -> String {
    format!(
        " BSIM4v5: Berkeley Short Channel IGFET Model-4\n     device m.xdut.xm1.m0\n      model nfet_03v3.9\n\
         \x20         w 1e-06\n          l 1e-06\n         sa 2e-06\n         sb 2e-06\n\
         \x20        nf 1\n     delvto {delvto}\n      mulu0 1\n\n"
    )
}

/// The result of `request`, its digest `digest`, in `directory`: its
/// `session.binpb`, of its text outputs, and each plot's file, of `op`'s
/// vectors (or the capture's, or of an AC analysis), its values by `scale`.
fn write_result(directory: &Path, digest: &str, request: &SessionRequest, scale: f64) {
    let mut texts = Vec::new();
    for output in &request.outputs {
        if output.text {
            let raw = if output.name.contains("stress_") {
                read_back(if output.name.ends_with("n.show") {
                    "-0.001"
                } else {
                    "0.001"
                })
            } else {
                LISTING.to_string()
            };
            texts.push(Waveform {
                name: output.name.clone(),
                raw: raw.into_bytes(),
                ..Default::default()
            });
            continue;
        }
        let path = directory.join(output.name.replace(".raw", ".arrow"));
        if output.plot_prefix == "ac analysis" {
            write_plot(
                &path,
                "AC Analysis",
                true,
                &[("frequency", "frequency"), ("v(out)", "voltage")],
                &[
                    &[1.0, 10.0, 100.0],
                    &[0.0; 3],
                    &[scale, 0.5, 0.1],
                    &[0.0, -0.1, -0.2],
                ],
            );
        } else if output.name.contains("_op.") {
            write_plot(
                &path,
                "Operating Point",
                false,
                CAPTURE,
                &[&[1.0], &[scale], &[-1e-3], &[0.5]],
            );
        } else {
            write_plot(
                &path,
                "Operating Point",
                false,
                OP,
                &[&[1.0], &[scale], &[-1e-3]],
            );
        }
    }
    let result = SessionResult {
        request_digest: digest.to_string(),
        waveforms: texts,
        ..Default::default()
    };
    write_bytes(&directory.join("session.binpb"), &result.encode_to_vec());
}

fn simulation(digest: &str, seed: u32, analysis: (&str, &str), mismatch: bool) -> PreparedSession {
    PreparedSession {
        digest: digest.to_string(),
        seed,
        commands: vec![analysis.0.to_string()],
        plot_prefixes: vec![analysis.1.to_string()],
        mismatch_models: mismatch,
        estimates: if mismatch {
            vec!["estimated_mismatch".to_string()]
        } else {
            Vec::new()
        },
        read_back: if mismatch {
            "show".to_string()
        } else {
            String::new()
        },
        mosfets: u32::from(mismatch),
        fingers: u32::from(mismatch),
        ..Default::default()
    }
}

const OP_ANALYSIS: (&str, &str) = ("op", "operating point");
const AC_ANALYSIS: (&str, &str) = ("ac dec 1 1 100", "ac analysis");

/// A synthetic pool in `root`: its directory, of its merged plans and its
/// requests, and its sessions' results, by their sets and digests.
pub(crate) struct Fixture {
    pub(crate) pool_dir: PathBuf,
    pub(crate) sessions: SessionDirectories,
    pub(crate) combined: String,
    pub(crate) ac: String,
    pub(crate) sample: String,
}

pub(crate) fn fixture(root: &Path) -> Fixture {
    let pool_dir = root.join("blocks/amp/amp_gf180mcuD_simulations");
    let mut sessions = SessionDirectories::new();
    // Stage 0: one session of the two members K1 and K2.
    let combined_request = request(
        "combined",
        vec![
            plot_output("m0_0_0.raw", "operating point"),
            plot_output("m0_0_op.raw", "operating point"),
            text_output("m0_0_devices.show"),
            plot_output("m1_0_0.raw", "operating point"),
            plot_output("m1_0_op.raw", "operating point"),
            text_output("m1_0_devices.show"),
        ],
    );
    let combined_bytes = combined_request.encode_to_vec();
    let combined = sha256_hex(&combined_bytes);
    write_bytes(
        &pool_dir.join(format!("requests_0/{combined}.binpb")),
        &combined_bytes,
    );
    let directory = root.join("results").join(&combined);
    write_result(&directory, &combined, &combined_request, 2.0);
    sessions.insert((false, combined.clone()), directory);
    // Stage 1: an AC analysis's session, and a Monte Carlo sample's.
    let ac_request = request(
        "ac",
        vec![
            plot_output("0_0.raw", "ac analysis"),
            plot_output("0_op.raw", "operating point"),
            text_output("0_devices.show"),
        ],
    );
    let ac_bytes = ac_request.encode_to_vec();
    let ac = sha256_hex(&ac_bytes);
    write_bytes(&pool_dir.join(format!("requests_1/{ac}.binpb")), &ac_bytes);
    let directory = root.join("results").join(&ac);
    write_result(&directory, &ac, &ac_request, 3.0);
    sessions.insert((false, ac.clone()), directory);
    let sample_request = request(
        "sample",
        vec![
            plot_output("1_0.raw", "operating point"),
            plot_output("2_0.raw", "operating point"),
            plot_output("1_op.raw", "operating point"),
            text_output("1_devices.show"),
            text_output("stress_1.show"),
            text_output("stress_1n.show"),
            plot_output("2_op.raw", "operating point"),
            text_output("2_devices.show"),
            text_output("stress_2.show"),
            text_output("stress_2n.show"),
        ],
    );
    let sample_bytes = sample_request.encode_to_vec();
    let sample = sha256_hex(&sample_bytes);
    write_bytes(
        &pool_dir.join(format!("mismatch_requests_1/{sample}.binpb")),
        &sample_bytes,
    );
    let directory = root.join("mismatch_results").join(&sample);
    write_result(&directory, &sample, &sample_request, 4.0);
    sessions.insert((true, sample.clone()), directory);

    let invocation = |id: &str, stages: u32, complete: bool, sessions: Vec<PreparedSession>| {
        PreparedInvocation {
            id: id.to_string(),
            complete,
            stages,
            sessions,
            ..Default::default()
        }
    };
    let merged = CombinedSession {
        digest: combined.clone(),
        members: vec![K1.to_string(), K2.to_string()],
        ..Default::default()
    };
    let stage_0 = Preparation {
        identity: "identity".to_string(),
        invocations: vec![
            invocation(
                "a",
                1,
                false,
                vec![
                    simulation(K2, 0, OP_ANALYSIS, false),
                    simulation(K1, 0, OP_ANALYSIS, false),
                ],
            ),
            invocation("b", 1, true, vec![simulation(K1, 0, OP_ANALYSIS, false)]),
        ],
        seen_requests: vec![K1.to_string(), K2.to_string()],
        combined: vec![merged.clone()],
        ..Default::default()
    };
    let mut a = invocation(
        "a",
        2,
        true,
        vec![
            simulation(&ac, 0, AC_ANALYSIS, false),
            simulation(&sample, 1, OP_ANALYSIS, true),
            simulation(&sample, 2, OP_ANALYSIS, true),
        ],
    );
    a.stressed = vec![StressedSession {
        digest: sample.clone(),
        mismatch_models: true,
        modules: vec![StressedModule {
            module: "amp".to_string(),
            instances: 1,
            scaled: 1,
            scales: vec![1.0],
            ..Default::default()
        }],
        read_back: "show".to_string(),
        mosfets: 1,
        fingers: 1,
        ..Default::default()
    }];
    let mut seen = vec![K1.to_string(), K2.to_string(), ac.clone()];
    seen.sort();
    let stage_1 = Preparation {
        identity: "identity".to_string(),
        invocations: vec![a, stage_0.invocations[1].clone()],
        seen_requests: seen,
        seen_mismatch_requests: vec![sample.clone()],
        combined: vec![merged],
        ..Default::default()
    };
    write_plan(&pool_dir.join("stage_0.binpb"), &stage_0);
    write_plan(&pool_dir.join("stage_1.binpb"), &stage_1);
    write_plan(&pool_dir.join("stage_2.binpb"), &stage_1);
    for stage in 0..3 {
        for kind in ["requests", "mismatch_requests"] {
            fs::create_dir_all(pool_dir.join(format!("{kind}_{stage}"))).unwrap();
        }
    }
    Fixture {
        pool_dir,
        sessions,
        combined,
        ac,
        sample,
    }
}

/// The fixture's PDK: its cell `nfet_03v3`, which builds one MOSFET, and its
/// stress estimate's coefficients, whose reference is the fixture's
/// fingers' diffusion lengths.
pub(crate) fn facts() -> Facts {
    let mut cells = Cells::default();
    cells.add_devices("nfet_03v3", &["m0".to_string()]).unwrap();
    cells.add_class("nfet_03v3", "mosfet").unwrap();
    let coefficients = Coefficients {
        kvth0: 2.5e-9,
        ku0: 4.0e-8,
        wkvth0: 1.0e-7,
        wku0: 1.0e-7,
        reference: 2.0e-6,
    };
    Facts {
        cells,
        coefficients: [("nfet_03v3".to_string(), coefficients)]
            .into_iter()
            .collect(),
    }
}

/// The fixture's pool, listed.
pub(crate) fn listed(root: &Path) -> (Fixture, HeldPool) {
    let found = fixture(root);
    let pool = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
        &facts(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    (found, pool)
}

pub(crate) fn place(
    kind: HeldKind,
    seed: u32,
    rank: u32,
    shared: bool,
    negated: bool,
) -> HeldPlace {
    HeldPlace {
        kind: EnumValue::from(kind),
        seed,
        analysis: 0,
        negated,
        shared,
        rank,
        ..Default::default()
    }
}

#[test]
fn a_pools_simulations_are_listed_by_place_and_its_sessions_by_members() {
    let dir = TestDir::new("held-pool");
    let (found, pool) = listed(dir.path());
    assert_eq!(pool.label, LABEL);
    assert_eq!(pool.stages.len(), 3);
    let stage = &pool.stages[0];
    assert_eq!(stage.stage, Some(0));
    // One session of two members, which three simulations are.
    assert_eq!(stage.sessions.len(), 1);
    let session = &stage.sessions[0];
    assert_eq!(session.set, ORDINARY);
    assert_eq!(session.members, vec![K1.to_string(), K2.to_string()]);
    assert_eq!(session.seeds.len(), 2);
    assert_eq!(session.seeds[0].seeds, vec![0]);
    assert_eq!(session.deck_sha256, sha256_hex(deck("combined").as_bytes()));
    assert_eq!(
        session.spiceinit_sha256,
        sha256_hex(b"\0set ngbehavior=hsa")
    );
    assert_eq!(session.files.len(), 6);
    let places: Vec<(String, u32, String, u32)> = stage
        .simulations
        .iter()
        .map(|s| (s.invocation.clone(), s.position, s.key.clone(), s.rank))
        .collect();
    assert_eq!(
        places,
        vec![
            ("a".to_string(), 0, K2.to_string(), 1),
            ("a".to_string(), 1, K1.to_string(), 0),
            ("b".to_string(), 0, K1.to_string(), 0),
        ]
    );
    // What a simulation reads: its member's analysis, capture and listing.
    let reads: Vec<&str> = stage.simulations[0]
        .reads
        .iter()
        .map(|r| r.file.as_str())
        .collect();
    assert_eq!(
        reads,
        vec!["m1_0_0.raw", "m1_0_op.raw", "m1_0_devices.show"]
    );
    assert_eq!(
        stage.simulations[0].reads[1].place.as_option(),
        Some(&place(HeldKind::CAPTURE, 0, 1, false, false))
    );
    // Columns by identity: a net, a source's current, and a net inside the
    // block under test, which the capture saves.
    let table = |file: usize| {
        let Some(Content::Plot(plot)) = &session.files[file].content else {
            panic!("a plot");
        };
        &pool.tables[plot.table as usize]
    };
    assert_eq!(table(0).role, "op");
    let labels: Vec<(String, Vec<String>, String)> = table(1)
        .columns
        .iter()
        .map(|c| (c.quantity.clone(), c.path.clone(), c.unit.clone()))
        .collect();
    assert_eq!(table(1).role, "capture");
    assert_eq!(
        labels,
        vec![
            (
                "voltage".to_string(),
                vec!["in".to_string()],
                "V".to_string()
            ),
            (
                "voltage".to_string(),
                vec!["out".to_string()],
                "V".to_string()
            ),
            (
                "current".to_string(),
                vec!["VDD".to_string()],
                "A".to_string()
            ),
            (
                "voltage".to_string(),
                vec!["DUT".to_string(), "mid".to_string()],
                "V".to_string()
            ),
        ]
    );
    // The members' plots of one role share a table, and the pool's
    // sessions' plots of one role and of one deck's names too.
    assert_eq!((table(0), table(1)), (table(3), table(4)));
    // The pool's tables: an analysis's operating point, the capture, and the
    // AC analysis's.
    assert_eq!(pool.tables.len(), 3);
    // A listing's devices by their cards.
    let Some(Content::Devices(devices)) = &session.files[2].content else {
        panic!("a listing");
    };
    assert!(devices.solved);
    let cards: Vec<(Vec<String>, String)> = devices
        .devices
        .iter()
        .map(|&d| &pool.devices[d as usize])
        .map(|d| (d.card.clone(), d.device_class.clone()))
        .collect();
    assert_eq!(
        cards,
        vec![
            (
                vec!["DUT".to_string(), "M1".to_string()],
                "mosfet".to_string()
            ),
            (vec!["VIN".to_string()], "source".to_string()),
            (vec!["VDD".to_string()], "source".to_string()),
        ]
    );
    assert_eq!(
        pool.devices[devices.devices[0] as usize].quantities,
        vec!["id", "vgs"]
    );
    assert_eq!(devices.values.len(), 3);
    // Every listing of the pool has the same devices, each listed once.
    assert_eq!(pool.devices.len(), 3);
    // The last stage plans nothing and simulates nothing.
    assert!(pool.stages[2].simulations.is_empty() && pool.stages[2].sessions.is_empty());
    assert_eq!(found.combined.len(), 64);
}

#[test]
fn a_complex_plot_gives_both_parts_of_a_vector_its_identity() {
    let dir = TestDir::new("held-complex");
    let (found, pool) = listed(dir.path());
    let stage = &pool.stages[1];
    let session = stage
        .sessions
        .iter()
        .find(|s| s.members == vec![found.ac.clone()])
        .expect("the AC analysis's session");
    let Some(Content::Plot(plot)) = &session.files[0].content else {
        panic!("a plot");
    };
    assert_eq!((plot.role.as_str(), plot.points), ("ac", 3));
    let columns: Vec<(String, String, String)> = pool.tables[plot.table as usize]
        .columns
        .iter()
        .map(|c| (c.quantity.clone(), c.path.join("."), c.part.clone()))
        .collect();
    assert_eq!(
        columns,
        vec![
            ("frequency".to_string(), String::new(), "real".to_string()),
            (
                "frequency".to_string(),
                String::new(),
                "imaginary".to_string()
            ),
            ("voltage".to_string(), "out".to_string(), "real".to_string()),
            (
                "voltage".to_string(),
                "out".to_string(),
                "imaginary".to_string()
            ),
        ]
    );
    assert_eq!(plot.values.len(), 4);
    assert_ne!(plot.values[0], plot.values[1]);
}

#[test]
fn a_monte_carlo_samples_reads_are_its_seeds_and_its_read_backs() {
    let dir = TestDir::new("held-sample");
    let (found, pool) = listed(dir.path());
    let stage = &pool.stages[1];
    // The ordinary set's sessions first, then the mismatch set's.
    let sets: Vec<&str> = stage.sessions.iter().map(|s| s.set.as_str()).collect();
    assert_eq!(sets, vec![ORDINARY, MISMATCH]);
    let session = &stage.sessions[1];
    assert_eq!(session.members, vec![found.sample.clone()]);
    assert_eq!(session.seeds[0].seeds, vec![1, 2]);
    let sim = &stage.simulations[2];
    assert_eq!(
        (sim.invocation.as_str(), sim.position, sim.seed),
        ("a", 2, 2)
    );
    assert_eq!(
        (sim.set.as_str(), sim.session_stage, sim.session),
        (MISMATCH, 1, 1)
    );
    assert_eq!(sim.estimates, vec!["estimated_mismatch".to_string()]);
    let reads: Vec<&str> = sim.reads.iter().map(|r| r.file.as_str()).collect();
    assert_eq!(
        reads,
        vec![
            "2_0.raw",
            "2_op.raw",
            "2_devices.show",
            "stress_2.show",
            "stress_2n.show"
        ]
    );
    let netlisted = sim.netlisted.as_option().expect("its netlist's stress");
    assert_eq!(
        (
            netlisted.read_back.as_str(),
            netlisted.mosfets,
            netlisted.instances,
            netlisted.scales.clone()
        ),
        ("show", 1, 1, vec![1.0])
    );
    let read_back = session
        .files
        .iter()
        .find(|f| f.name == "stress_2n.show")
        .expect("the read-back");
    let Some(Content::ReadBack(held)) = &read_back.content else {
        panic!("a read-back");
    };
    assert_eq!((held.instances, held.bsim4, held.fingers), (1, 1, 1));
    assert!(held.unread.is_empty());
    assert_eq!(
        read_back.place.as_option(),
        Some(&place(HeldKind::READ_BACK, 2, 0, false, true))
    );
    // The AC analysis's simulation reads its member's plot, capture and listing.
    assert_eq!(stage.simulations[0].reads.len(), 3);
    // Its records: the whole netlist's, of its one scale, and each seed's,
    // of both read-backs, which hold to the estimate.
    type Seen = (bool, u32, Vec<(String, u64)>, Vec<String>);
    let records: Vec<Seen> = session
        .records
        .iter()
        .map(|r| {
            (
                r.whole,
                r.place.as_option().map_or(99, |p| p.seed),
                r.counts.iter().map(|c| (c.name.clone(), c.count)).collect(),
                r.problems.clone(),
            )
        })
        .collect();
    let counted = vec![("fingers".to_string(), 1), ("instances".to_string(), 1)];
    assert_eq!(
        records,
        vec![
            (true, 0, vec![], vec![]),
            (false, 1, counted.clone(), vec![]),
            (false, 2, counted, vec![]),
        ]
    );
    // The ordinary sessions read nothing back, and hold no record.
    assert!(stage.sessions[0].records.is_empty());
}

/// The fixture's stage plans `stage_1.binpb` and `stage_2.binpb` with each
/// invocation's stressed modules' scales `scales`.
fn rescaled(found: &Fixture, scales: &[f64]) {
    for stage in [1, 2] {
        let path = found.pool_dir.join(format!("stage_{stage}.binpb"));
        let mut plan: Preparation = build_decode::decode(&fs::read(&path).unwrap()).unwrap();
        for invocation in &mut plan.invocations {
            for stressed in &mut invocation.stressed {
                for module in &mut stressed.modules {
                    module.scales = scales.to_vec();
                }
            }
        }
        write_plan(&path, &plan);
    }
}

#[test]
fn a_records_problems_are_the_runners_checks() {
    let dir = TestDir::new("held-records");
    let found = fixture(dir.path());
    // Two scales of the stress: the whole netlist's record holds the one
    // problem, and no seed's holds any.
    rescaled(&found, &[1.0, 2.0]);
    let pool = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
        &facts(),
    )
    .unwrap();
    let records = &pool.stages[1].sessions[1].records;
    assert_eq!(records.len(), 3);
    assert_eq!(
        records[0].problems,
        vec![
            "its netlist carries the estimate's scales 1 and 2, which the read-back can't tell apart: one a session"
                .to_string()
        ]
    );
    assert!(
        records[1..]
            .iter()
            .all(|r| r.counts.is_empty() && r.problems.is_empty())
    );
    // One scale again, of 2: the estimate shifts the finger by nothing at
    // any scale, so that its read-backs still hold; and no coefficients of
    // its cell: each seed's record holds the problem in `check`'s words.
    rescaled(&found, &[2.0]);
    let mut bare = facts();
    bare.coefficients.clear();
    let pool = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
        &bare,
    )
    .unwrap();
    let records = &pool.stages[1].sessions[1].records;
    assert!(records[0].problems.is_empty());
    assert_eq!(
        records[1].problems,
        vec![
            "seed 1: m.xdut.xm1.m0 (nfet_03v3.9): its model is no MOSFET class's cell's"
                .to_string()
        ]
    );
    // A read-back that doesn't read: its seed's record holds `shown`'s
    // words, and nothing else.
    let directory = &found.sessions[&(true, found.sample.clone())];
    let path = directory.join("session.binpb");
    let mut result: SessionResult = build_decode::decode(&fs::read(&path).unwrap()).unwrap();
    for waveform in &mut result.waveforms {
        if waveform.name == "stress_2n.show" {
            waveform.raw = b"no block\n".to_vec();
        }
    }
    write_bytes(&path, &result.encode_to_vec());
    let pool = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
        &facts(),
    )
    .unwrap();
    let records = &pool.stages[1].sessions[1].records;
    assert_eq!(
        records[2].unread,
        "stress_2n.show: line 1: not a block's header: 'no block'"
    );
    assert!(records[2].counts.is_empty() && records[2].problems.is_empty());
    assert!(records[1].unread.is_empty() && !records[1].counts.is_empty());
}

#[test]
fn a_corrupt_invocations_stages_fail_the_listing() {
    let dir = TestDir::new("held-stages");
    let found = fixture(dir.path());
    let path = found.pool_dir.join("stage_0.binpb");
    let mut plan: Preparation = build_decode::decode(&fs::read(&path).unwrap()).unwrap();
    plan.invocations[1].stages = 3;
    write_plan(&path, &plan);
    let refused = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
        &facts(),
    )
    .unwrap_err();
    assert_eq!(
        refused,
        format!("{LABEL} stage_0: invocation \"b\" has stages=3 in stage_0")
    );
}

#[test]
fn a_stale_calibration_batch_fails_the_listing_of_its_side() {
    let dir = TestDir::new("held-calibration");
    let found = fixture(dir.path());
    let path = found.pool_dir.join("stage_0.binpb");
    let mut plan: Preparation = build_decode::decode(&fs::read(&path).unwrap()).unwrap();
    plan.invocations.push(calibration_invocation(
        b"identity b",
        8,
        Some(b"another plan's digest"),
    ));
    write_plan(&path, &plan);
    let refused = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
        &facts(),
    )
    .unwrap_err();
    assert_eq!(
        refused,
        format!(
            "{LABEL} stage_0: invocation symmetry/0: its calibration batch's plan_digest isn't its plan's: a batch of another plan"
        )
    );
    // Its own plan's batch passes, and is counted.
    plan.invocations.pop();
    plan.invocations
        .push(calibration_invocation(b"identity b", 8, None));
    write_plan(&path, &plan);
    let pool = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
        &facts(),
    )
    .unwrap();
    assert_eq!(pool.stages[0].calibration_batches, 1);
}

#[test]
fn a_vector_or_a_session_that_the_lister_cannot_read_fails_it() {
    let dir = TestDir::new("held-refused");
    let found = fixture(dir.path());
    // A capture's vector of a node that the deck hasn't.
    let directory = &found.sessions[&(false, found.ac.clone())];
    write_plot(
        &directory.join("0_op.arrow"),
        "Operating Point",
        false,
        &[("v(xdut.nowhere)", "voltage")],
        &[&[1.0]],
    );
    let refused = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
        &facts(),
    )
    .unwrap_err();
    assert!(
        refused.contains("0_op.arrow: v(xdut.nowhere): no node of the deck"),
        "{refused}"
    );
    // A session whose result the build didn't give.
    let dir = TestDir::new("held-unbuilt");
    let found = fixture(dir.path());
    let mut sessions = found.sessions.clone();
    sessions.remove(&(true, found.sample.clone()));
    let refused = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &sessions,
        &facts(),
    )
    .unwrap_err();
    assert!(
        refused.contains("no result of the mismatch session"),
        "{refused}"
    );
}

#[test]
fn each_output_name_of_today_is_a_place() {
    let solo = StageSession {
        mismatch: false,
        digest: "d".to_string(),
        members: vec![K1.to_string()],
        shared: BTreeSet::new(),
    };
    let merged = StageSession {
        mismatch: true,
        digest: "d".to_string(),
        members: vec![K1.to_string(), K2.to_string()],
        shared: ["stress_3.show".to_string()].into_iter().collect(),
    };
    let kind = |name: &str, session: &StageSession| -> (HeldKind, u32, u32, u32, bool, bool) {
        let found = place_of(name, session).unwrap_or_else(|e| panic!("{e}"));
        let EnumValue::Known(kind) = found.kind else {
            panic!("a kind");
        };
        (
            kind,
            found.seed,
            found.analysis,
            found.rank,
            found.shared,
            found.negated,
        )
    };
    assert_eq!(
        kind("3_2.raw", &solo),
        (HeldKind::ANALYSIS, 3, 2, 0, false, false)
    );
    assert_eq!(
        kind("0_1_noise.raw", &solo),
        (HeldKind::NOISE_TOTALS, 0, 1, 0, false, false)
    );
    assert_eq!(
        kind("10_op.raw", &solo),
        (HeldKind::CAPTURE, 10, 0, 0, false, false)
    );
    assert_eq!(
        kind("0_devices.show", &solo),
        (HeldKind::DEVICES, 0, 0, 0, false, false)
    );
    assert_eq!(
        kind("stress_4n.show", &solo),
        (HeldKind::READ_BACK, 4, 0, 0, false, true)
    );
    assert_eq!(
        kind("m1_3_0.raw", &merged),
        (HeldKind::ANALYSIS, 3, 0, 1, false, false)
    );
    assert_eq!(
        kind("stress_3.show", &merged),
        (HeldKind::READ_BACK, 3, 0, 0, true, false)
    );
    for refused in ["m2_0_0.raw", "0_0.raw", "m1_x.raw"] {
        assert!(place_of(refused, &merged).is_err(), "{refused}");
    }
    for refused in ["01_0.raw", "0_0.txt", "stress_.show", "ledare_capture.log"] {
        assert!(place_of(refused, &solo).is_err(), "{refused}");
    }
}

#[test]
fn a_stages_sessions_are_its_sets_in_turn_each_in_its_members_order() {
    let combined = |digest: &str, members: &[&str], mismatch: bool| CombinedSession {
        digest: digest.to_string(),
        members: members.iter().map(|m| (*m).to_string()).collect(),
        mismatch_models: mismatch,
        ..Default::default()
    };
    let previous = Preparation {
        seen_requests: vec!["a0".to_string()],
        ..Default::default()
    };
    let current = Preparation {
        seen_requests: ["a0", "b1", "c2", "d3"].map(String::from).to_vec(),
        seen_mismatch_requests: ["c2", "e4"].map(String::from).to_vec(),
        combined: vec![combined("x", &["c2", "d3"], false)],
        ..Default::default()
    };
    let found: Vec<(bool, String, Vec<String>)> = stage_sessions(Some(&previous), &current)
        .unwrap()
        .into_iter()
        .map(|s| (s.mismatch, s.digest, s.members))
        .collect();
    let strings = |items: &[&str]| items.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
    assert_eq!(
        found,
        vec![
            (false, "b1".to_string(), strings(&["b1"])),
            (false, "x".to_string(), strings(&["c2", "d3"])),
            (true, "c2".to_string(), strings(&["c2"])),
            (true, "e4".to_string(), strings(&["e4"])),
        ]
    );
}

#[test]
fn the_build_events_give_each_pools_sessions_and_the_pdks_facts() {
    let dir = TestDir::new("held-events");
    let events = dir.path().join("events.json");
    let uri = |path: &str| format!("file://{}/{path}", dir.path().display());
    let lines = [
        serde_json::json!({"id": {"namedSet": {"id": "1"}}, "namedSetOfFiles": {
            "files": [
                {"name": "blocks/amp/amp/stage_1.binpb", "uri": uri("bin/blocks/amp/amp/stage_1.binpb")},
                {"name": "ledare/sim/sessions/solve/results/aa/session.binpb", "uri": uri("st0/results/aa/session.binpb")},
                {"name": "ledare/sim/sessions/solve/results/aa/0_0.arrow", "uri": uri("st0/results/aa/0_0.arrow")}
            ],
            "fileSets": [{"id": "2"}]}}),
        serde_json::json!({"id": {"namedSet": {"id": "2"}}, "namedSetOfFiles": {
        "files": [
            {"name": "ledare/sim/sessions/solve/mismatch_results/bb/session.binpb", "uri": uri("st1/mismatch_results/bb/session.binpb")}
        ]}}),
        serde_json::json!({"id": {"namedSet": {"id": "3"}}, "namedSetOfFiles": {
        "files": [
            {"name": "pdks/gf180mcuD/gf180mcuD.binpb", "uri": uri("bin/pdks/gf180mcuD/gf180mcuD.binpb")},
            {"name": "pdks/gf180mcuD/gf180mcuD_cell_devices.binpb", "uri": uri("bin/pdks/gf180mcuD/gf180mcuD_cell_devices.binpb")}
        ]}}),
        serde_json::json!({"id": {"targetCompleted": {"label": "@@//blocks/amp:amp"}},
            "completed": {"success": true, "outputGroup": [{"name": "default", "fileSets": [{"id": "1"}]}]}}),
        serde_json::json!({"id": {"targetCompleted": {"label": PDK_FACTS}},
            "completed": {"success": true, "outputGroup": [{"name": "default", "fileSets": [{"id": "3"}]}]}}),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    fs::write(&events, text).unwrap();
    let found = parse_held_build_events(&events, &["//blocks/amp:amp".to_string()]).unwrap();
    let sessions = &found.sessions["//blocks/amp:amp"];
    assert_eq!(sessions.len(), 2);
    assert_eq!(
        sessions[&(false, "aa".to_string())],
        dir.path().join("st0/results/aa")
    );
    assert_eq!(
        sessions[&(true, "bb".to_string())],
        dir.path().join("st1/mismatch_results/bb")
    );
    assert_eq!(found.facts.len(), 2);
    let missing =
        parse_held_build_events(&events, &["//blocks/amp:other".to_string()]).unwrap_err();
    assert_eq!(
        missing,
        "//blocks/amp:other: no completion event in build events"
    );
}

#[test]
fn held_and_compare_held_take_their_arguments() {
    let args = |items: &[&str]| items.iter().map(OsString::from).collect::<Vec<_>>();
    let Ok(Action::Held {
        output,
        patterns,
        bazel_args,
        ..
    }) = parse_args(&args(&[
        "held",
        "--output=/tmp/h.binpb",
        "//blocks/...",
        "--",
        "--jobs=8",
    ]))
    else {
        panic!("held's arguments");
    };
    assert_eq!(output, PathBuf::from("/tmp/h.binpb"));
    assert_eq!(patterns, vec!["//blocks/...".to_string()]);
    assert_eq!(bazel_args, vec![OsString::from("--jobs=8")]);
    assert!(parse_args(&args(&["held", "--pairing", "--output=x"])).is_err());
    assert_eq!(
        parse_args(&args(&["compare-held", "a.binpb", "b.binpb"])),
        Ok(Action::CompareHeld {
            before: PathBuf::from("a.binpb"),
            after: PathBuf::from("b.binpb"),
            pair_sessions_by_place: false,
        })
    );
    assert_eq!(
        parse_args(&args(&[
            "compare-held",
            "--pair-sessions-by-place",
            "a.binpb",
            "b.binpb"
        ])),
        Ok(Action::CompareHeld {
            before: PathBuf::from("a.binpb"),
            after: PathBuf::from("b.binpb"),
            pair_sessions_by_place: true,
        })
    );
    assert!(parse_args(&args(&["compare-held", "a.binpb"])).is_err());
}

#[test]
fn members_scales_are_held_as_check_reads_them() {
    // An invocation keeps a stressed entry of each of its simulations, so
    // that two invocations of one member keep it a different number of
    // times: [1.0] beside [1.0, 1.0] is one netlist, as `check` reads its
    // distinct scales.
    let dir = TestDir::new("held-scales");
    let found = fixture(dir.path());
    for stage in [1, 2] {
        let path = found.pool_dir.join(format!("stage_{stage}.binpb"));
        let mut plan: Preparation = build_decode::decode(&fs::read(&path).unwrap()).unwrap();
        let a = plan.invocations[0].clone();
        let entry = a.stressed[0].clone();
        plan.invocations[0].stressed.push(entry.clone());
        let c = PreparedInvocation {
            id: "c".to_string(),
            complete: true,
            stages: 2,
            sessions: vec![a.sessions[1].clone()],
            stressed: vec![entry],
            ..Default::default()
        };
        plan.invocations.push(c);
        write_plan(&path, &plan);
    }
    let pool = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
        &facts(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let stage = &pool.stages[1];
    assert_eq!(stage.simulations.len(), 4);
    let records = &stage.sessions[1].records;
    assert!(records[0].problems.is_empty());
    assert_eq!(records[1].counts.len(), 2);
}
