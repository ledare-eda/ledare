// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The held-equal listing of a synthetic pool of step 6's format: a stage of
//! a session of two members, which three simulations of two invocations
//! are; a stage of an AC analysis's session, whose plot is complex, and of a
//! Monte Carlo sample's session of two seeds with the models that deal
//! mismatch, which reads each seed back; and a last stage that plans
//! nothing. Each stage's plan, simulations, index and requests are written
//! as the pool's actions write them, and its results as the solve program
//! writes them, its plots with `waveforms_write`, each column by its label.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Message, MessageField};
use gate_rust_proto::ledare::spec::gate::held_file::Content;
use gate_rust_proto::ledare::spec::gate::{HeldKind, HeldPlace, HeldPool, PoolKind};
use index_rust_proto::ledare::sim::{Bindings, Bound, Compiled, Covered, Located, Member, Outputs};
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, Simulated};
use request_rust_proto::ledare::toolbox::ngspice::{
    Named, Output, ReadBack, SessionRequest, Table, output,
};
use result_rust_proto::ledare::sim::{Count, Device, DeviceValue, Devices, Record, Values};
use session_buffa_proto::ledare::sim::SessionResult;
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use vector_rust_proto::ledare::sim::Vector;
use waveforms_write::{Plot, Vector as Written, write_columns};

use crate::cli::{Action, parse_args};
use crate::compare_held::{HeldOptions, compare_held, cross_format};
use crate::held::{
    HELD_FORMAT, HeldReader, HeldWriter, MISMATCH, ORDINARY, SessionDirectories, held_pool,
    parse_held_build_events, place_of, stage_sessions,
};
use crate::sha256_hex;
use crate::tests::{TestDir, calibration_invocation, write_bytes, write_plan};

pub(crate) const LABEL: &str = "//blocks/amp:amp_gf180mcuD_simulations";
pub(crate) const K1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
pub(crate) const K2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
/// The keys of the AC analysis's member and of the Monte Carlo sample's.
pub(crate) const KA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(crate) const KS: &str = "5555555555555555555555555555555555555555555555555555555555555555";

/// How a test edits the decks, the tables and the stored plots: not at all;
/// carrying the block's net `mid` up to the testbench, as a look's meter
/// carries the node that a pin was on; metering M1's drain, `DUT/M1.d`;
/// metering M1's source, `DUT/M1.s`, which was on the ground; the operating
/// point's table and plot of no voltage; or the operating point's table
/// naming `v(out)` and its stored plot without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    None,
    Lifted,
    Drain,
    Source,
    Voltageless,
    Unplotted,
}

/// A deck of the block under test `XDUT`; `tag` tells the decks apart. Where
/// `Lifted`, the block's subcircuit has its net `mid` as a port too, which
/// `XDUT` joins to the testbench's net `lifted`, and a 0 V source there.
/// Where `Drain`, as a look's meter of `DUT/M1.d` writes it, M1's drain is on
/// a node of its own, `M1_d`, a port of the block's subcircuit that `XDUT`
/// joins to the testbench's net `M1_d`, and a 0 V source joins that to `out`,
/// the net that the drain was on. Where `Source`, M1's source, which was on
/// `vss`, the testbench's ground, is on a node of its own, `M1_s`, so too,
/// and the source joins that to the ground.
fn deck(tag: &str, shape: Shape) -> String {
    let (port, drain, source, joined, meter) = match shape {
        Shape::None | Shape::Voltageless | Shape::Unplotted => ("", "y", "vss", "", ""),
        Shape::Lifted => (" mid", "y", "vss", " lifted", "Vmetered0 lifted 0 DC 0\n"),
        Shape::Drain => (
            " M1_d",
            "M1_d",
            "vss",
            " M1_d",
            "Vmeter_M1_d out M1_d DC 0\n",
        ),
        Shape::Source => (" M1_s", "y", "M1_s", " M1_s", "Vmeter_M1_s 0 M1_s DC 0\n"),
    };
    format!(
        "* ledare testbench tb_{tag}\n.subckt amp a y vdd vss{port}\nXM1 {drain} a {source} vss nfet_03v3 \
         w=1u l=1u\nRint y mid 1\nRmid mid vss 1k\n.ends amp\nXDUT in out vdd 0{joined} amp\n\
         VVDD vdd 0 DC 3.3\nVVIN in 0 DC 1 AC 1\n{meter}.control\nop\n.endc\n.end\n"
    )
}

/// A vector's identity, kind and unit, and ngspice's name of it.
type Column = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static str,
    &'static str,
);

const OP: &[Column] = &[
    ("v(in)", "voltage", &["in"], "voltage", "V"),
    ("v(out)", "voltage", &["out"], "voltage", "V"),
    ("i(vvdd)", "current", &["VDD"], "current", "A"),
];
const CAPTURE: &[Column] = &[
    ("v(in)", "voltage", &["in"], "voltage", "V"),
    ("v(out)", "voltage", &["out"], "voltage", "V"),
    ("i(vvdd)", "current", &["VDD"], "current", "A"),
    ("v(xdut.mid)", "voltage", &["DUT", "mid"], "voltage", "V"),
];
const AC: &[Column] = &[
    ("frequency", "frequency", &[], "frequency", "Hz"),
    ("v(out)", "voltage", &["out"], "voltage", "V"),
];

/// The testbench's net that `shape` adds to each table, as a meter adds
/// it.
fn extra(shape: Shape) -> &'static [Column] {
    match shape {
        Shape::None | Shape::Voltageless | Shape::Unplotted => &[],
        Shape::Lifted => &[("v(lifted)", "voltage", &["lifted"], "voltage", "V")],
        Shape::Drain => &[("v(m1_d)", "voltage", &["M1_d"], "voltage", "V")],
        Shape::Source => &[("v(m1_s)", "voltage", &["M1_s"], "voltage", "V")],
    }
}

/// The request's tables: an operating point's, the capture's and an AC
/// analysis's; each with the testbench's net that `shape` adds too, and
/// the operating point's of no voltage where `shape` is `Voltageless`.
fn tables(shape: Shape) -> Vec<Table> {
    [OP, CAPTURE, AC]
        .iter()
        .enumerate()
        .map(|(at, columns)| Table {
            vectors: columns
                .iter()
                .filter(|column| !(at == 0 && shape == Shape::Voltageless && column.1 == "voltage"))
                .chain(extra(shape))
                .map(|(ngspice, quantity, path, kind, unit)| Named {
                    ngspice: ngspice.to_string(),
                    vector: MessageField::some(Vector {
                        quantity: quantity.to_string(),
                        path: path.iter().map(|p| p.to_string()).collect(),
                        kind: kind.to_string(),
                        unit: unit.to_string(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
        .collect()
}

/// A plot's output `name` of `role`, whose vectors table `table` names.
fn plot_output(name: &str, role: &str, table: u32) -> Output {
    Output {
        name: name.to_string(),
        kind: EnumValue::from(output::Kind::PLOT),
        role: role.to_string(),
        table,
        result: name.replace(".raw", ".arrow"),
        ..Default::default()
    }
}

fn listing_output(name: &str) -> Output {
    Output {
        name: name.to_string(),
        kind: EnumValue::from(output::Kind::LISTING),
        result: name.trim_end_matches(".show").to_string(),
        ..Default::default()
    }
}

fn read_back_output(seed: u32, negated: bool) -> Output {
    Output {
        name: format!("stress_{seed}{}.show", if negated { "n" } else { "" }),
        kind: EnumValue::from(output::Kind::READ_BACK),
        seed,
        negated,
        result: format!("read_back_{seed}"),
        ..Default::default()
    }
}

fn request(
    tag: &str,
    outputs: Vec<Output>,
    read_back: Option<ReadBack>,
    shape: Shape,
) -> SessionRequest {
    SessionRequest {
        deck: deck(tag, shape),
        spiceinit: vec!["set ngbehavior=hsa".to_string()],
        outputs,
        tables: tables(shape),
        read_back: read_back.map_or_else(MessageField::none, MessageField::some),
        ..Default::default()
    }
}

/// Writes a plot of `role`, of `columns`' labels, kinds and units, at
/// `path`, as the solve program writes it.
pub(crate) fn write_plot(
    path: &Path,
    role: &str,
    complex: bool,
    columns: &[Column],
    values: &[&[f64]],
) {
    let plot = Plot {
        name: role.to_string(),
        complex,
        vectors: columns
            .iter()
            .map(|(_, quantity, path, kind, unit)| Written {
                name: sim_label::label(quantity, path).unwrap(),
                kind: kind.to_string(),
                unit: unit.to_string(),
            })
            .collect(),
    };
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_columns(&plot, values, File::create(path).unwrap()).unwrap();
}

/// A captured operating point's listing of the block under test's MOSFET
/// and the testbench's two sources.
fn listing(name: &str) -> Devices {
    let device =
        |card: &[&str], piece: &str, class: &str, kind: &str, values: &[(&str, Option<f64>)]| {
            Device {
                card: card.iter().map(|c| c.to_string()).collect(),
                piece: piece.to_string(),
                device_class: class.to_string(),
                kind: kind.to_string(),
                model: if class == "mosfet" {
                    "nfet_03v3".to_string()
                } else {
                    String::new()
                },
                values: values
                    .iter()
                    .map(|(quantity, value)| DeviceValue {
                        quantity: quantity.to_string(),
                        value: *value,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }
        };
    Devices {
        name: name.to_string(),
        solved: true,
        devices: vec![
            device(
                &["DUT", "M1"],
                "m0",
                "mosfet",
                "BSIM4v5",
                &[("id", Some(0.001)), ("vgs", None)],
            ),
            device(&["VIN"], "", "source", "Vsource", &[("i", Some(0.0))]),
            device(&["VDD"], "", "source", "Vsource", &[("i", Some(-0.001))]),
        ],
        ..Default::default()
    }
}

/// A seed's record, of one finger read back that holds to the estimate.
fn record(name: &str) -> Record {
    Record {
        name: name.to_string(),
        counts: vec![
            Count {
                name: "fingers".to_string(),
                count: 1,
                ..Default::default()
            },
            Count {
                name: "instances".to_string(),
                count: 1,
                ..Default::default()
            },
        ],
        values: vec![Values {
            name: "scale".to_string(),
            values: vec![quantity_rust_proto::ledare::Quantity {
                value: Some(1.0),
                unit: Some("1".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The result of `request`, the session `name`, in `directory`: its
/// `session.binpb`, of its listings and its records `records`, and each
/// plot's file of the columns that its table names, its values by `scale`,
/// the operating point's without `v(out)` where `shape` is `Unplotted`.
fn write_result(
    directory: &Path,
    name: &str,
    request: &SessionRequest,
    scale: f64,
    records: Vec<Record>,
    shape: Shape,
) {
    let mut devices = Vec::new();
    for found in &request.outputs {
        match found.kind.as_known() {
            Some(output::Kind::LISTING) => devices.push(listing(&found.result)),
            Some(output::Kind::PLOT) => {
                let path = directory.join(&found.result);
                let role = found.role.as_str();
                let base = match role {
                    "ac" => AC,
                    "capture" => CAPTURE,
                    _ => OP,
                };
                // The columns that its table names, in their order.
                let named = &request.tables[found.table as usize];
                let unplotted = role == "op" && shape == Shape::Unplotted;
                let columns: Vec<Column> = (base.iter().chain(extra(shape)))
                    .filter(|column| (named.vectors.iter()).any(|known| known.ngspice == column.0))
                    .filter(|column| !(unplotted && column.0 == "v(out)"))
                    .copied()
                    .collect();
                let mut values: Vec<Vec<f64>> = Vec::new();
                for column in &columns {
                    if role == "ac" {
                        let (real, imaginary) = match column.0 {
                            "frequency" => (vec![1.0, 10.0, 100.0], vec![0.0; 3]),
                            "v(out)" => (vec![scale, 0.5, 0.1], vec![0.0, -0.1, -0.2]),
                            _ => (vec![0.0; 3], vec![0.0; 3]),
                        };
                        values.push(real);
                        values.push(imaginary);
                    } else {
                        values.push(vec![match column.0 {
                            "v(in)" => 1.0,
                            "v(out)" => scale,
                            "i(vvdd)" => -1e-3,
                            "v(xdut.mid)" => 0.5,
                            _ => 0.0,
                        }]);
                    }
                }
                let values: Vec<&[f64]> = values.iter().map(Vec::as_slice).collect();
                let written = match role {
                    "ac" | "capture" => role,
                    _ => "op",
                };
                write_plot(&path, written, role == "ac", &columns, &values);
            }
            _ => {}
        }
    }
    let result = SessionResult {
        request_digest: name.to_string(),
        devices,
        records,
        ..Default::default()
    };
    write_bytes(&directory.join("session.binpb"), &result.encode_to_vec());
}

/// An operating point's or an AC analysis's simulation, of no fixture.
fn simulated(invocation: &str, position: u32, ac: bool) -> StageSimulation {
    use compile_rust_proto::ledare::sim::{Analysis, analysis};
    let kind = if ac {
        analysis::Kind::Ac(Box::default())
    } else {
        analysis::Kind::Op(Box::default())
    };
    StageSimulation {
        invocation: invocation.to_string(),
        position,
        simulation: MessageField::some(compile_rust_proto::ledare::sim::Simulation {
            analyses: vec![Analysis {
                kind: Some(kind),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn located(member: u32, seed: u32, prefix: &str, estimates: &[&str]) -> Located {
    Located {
        member,
        seed,
        outputs: MessageField::some(Outputs {
            analyses: vec![format!("{prefix}{seed}_0.arrow")],
            noise_totals: vec![String::new()],
            capture: format!("{prefix}{seed}_op.arrow"),
            devices: format!("{prefix}{seed}_devices"),
            ..Default::default()
        }),
        estimates: estimates.iter().map(|e| e.to_string()).collect(),
        ..Default::default()
    }
}

/// The bindings of the decks' fixture, as the compile program writes them:
/// the testbench's nets and sources, the block under test's instance and its
/// cards, and its net `mid`, each by its path in the deck.
fn bindings() -> Bindings {
    let bound = |path: &[&str]| Bound {
        name: path.iter().map(|p| p.to_string()).collect(),
        path: path.iter().map(|p| p.to_string()).collect(),
        ..Default::default()
    };
    Bindings {
        nets: vec![bound(&["in"]), bound(&["out"]), bound(&["vdd"])],
        sources: vec![bound(&["VDD"]), bound(&["VIN"])],
        parts: vec![
            bound(&["DUT"]),
            bound(&["DUT", "M1"]),
            bound(&["DUT", "int"]),
            bound(&["DUT", "mid"]),
        ],
        part_nets: vec![bound(&["DUT", "mid"])],
        ..Default::default()
    }
}

/// A synthetic pool in `root`: its directory, of its plans, simulations,
/// indexes and requests, and its sessions' results, by their sets and names.
pub(crate) struct Fixture {
    pub(crate) pool_dir: PathBuf,
    pub(crate) sessions: SessionDirectories,
    pub(crate) combined: String,
    pub(crate) ac: String,
    pub(crate) sample: String,
}

pub(crate) fn fixture(root: &Path) -> Fixture {
    fixture_of(root, Shape::None)
}

/// `fixture`, its decks and tables as `deck` and `tables` give them of
/// `shape`.
fn fixture_of(root: &Path, shape: Shape) -> Fixture {
    let pool_dir = root.join("blocks/amp/amp_gf180mcuD_simulations");
    let mut sessions = SessionDirectories::new();
    let mut session = |set: &str, stage: u32, request: &SessionRequest, scale: f64, records| {
        let bytes = request.encode_to_vec();
        let name = sha256_hex(&bytes);
        write_bytes(
            &pool_dir.join(format!("{set}_requests_{stage}/{name}.binpb")),
            &bytes,
        );
        let directory = root.join(format!("{set}_results")).join(&name);
        write_result(&directory, &name, request, scale, records, shape);
        sessions.insert((set.to_string(), name.clone()), directory);
        name
    };
    // Stage 0: one session of the two members K1 and K2.
    let combined = session(
        ORDINARY,
        0,
        &request(
            "combined",
            vec![
                plot_output("m0_0_0.raw", "op", 0),
                plot_output("m0_0_op.raw", "capture", 1),
                listing_output("m0_0_devices.show"),
                plot_output("m1_0_0.raw", "op", 0),
                plot_output("m1_0_op.raw", "capture", 1),
                listing_output("m1_0_devices.show"),
            ],
            None,
            shape,
        ),
        2.0,
        Vec::new(),
    );
    // Stage 1: an AC analysis's session, and a Monte Carlo sample's.
    let ac = session(
        ORDINARY,
        1,
        &request(
            "ac",
            vec![
                plot_output("0_0.raw", "ac", 2),
                plot_output("0_op.raw", "capture", 1),
                listing_output("0_devices.show"),
            ],
            None,
            shape,
        ),
        3.0,
        Vec::new(),
    );
    let sample = session(
        MISMATCH,
        1,
        &request(
            "sample",
            vec![
                plot_output("1_0.raw", "op", 0),
                plot_output("2_0.raw", "op", 0),
                plot_output("1_op.raw", "capture", 1),
                listing_output("1_devices.show"),
                read_back_output(1, false),
                read_back_output(1, true),
                plot_output("2_op.raw", "capture", 1),
                listing_output("2_devices.show"),
                read_back_output(2, false),
                read_back_output(2, true),
            ],
            Some(ReadBack {
                scales: vec![1.0],
                mosfets: 1,
                fingers: 1,
                whole: "read_back".to_string(),
                ..Default::default()
            }),
            shape,
        ),
        4.0,
        vec![
            Record {
                name: "read_back".to_string(),
                ..Default::default()
            },
            record("read_back_1"),
            record("read_back_2"),
        ],
    );
    let member = |key: &str, set: &str, stage: u32, session: &str, seeds: &[u32]| Member {
        key: key.to_string(),
        set: set.to_string(),
        stage,
        session: session.to_string(),
        seeds: seeds.to_vec(),
        ..Default::default()
    };
    let compiled_0 = Compiled {
        stage: 0,
        members: vec![
            member(K1, ORDINARY, 0, &combined, &[0]),
            member(K2, ORDINARY, 0, &combined, &[0]),
        ],
        simulations: vec![
            located(1, 0, "m1_", &[]),
            located(0, 0, "m0_", &[]),
            located(0, 0, "m0_", &[]),
        ],
        bindings: vec![bindings()],
        ..Default::default()
    };
    let covered = |record: &str, seed: u32| Covered {
        record: record.to_string(),
        seed,
        ..Default::default()
    };
    let compiled_1 = Compiled {
        stage: 1,
        members: vec![member(KA, ORDINARY, 1, &ac, &[0]), {
            let mut found = member(KS, MISMATCH, 1, &sample, &[1, 2]);
            found.whole = MessageField::some(covered("read_back", 0));
            found.records = vec![covered("read_back_1", 1), covered("read_back_2", 2)];
            found.netlisted = MessageField::some(Record {
                counts: vec![
                    Count {
                        name: "instances".to_string(),
                        count: 1,
                        ..Default::default()
                    },
                    Count {
                        name: "scaled".to_string(),
                        count: 1,
                        ..Default::default()
                    },
                ],
                values: record("").values,
                ..Default::default()
            });
            found
        }],
        simulations: vec![
            located(0, 0, "", &[]),
            located(1, 1, "", &["estimated_mismatch"]),
            located(1, 2, "", &["estimated_mismatch"]),
        ],
        bindings: vec![bindings()],
        ..Default::default()
    };
    write_bytes(
        &pool_dir.join("compiled_0.binpb"),
        &compiled_0.encode_to_vec(),
    );
    write_bytes(
        &pool_dir.join("compiled_1.binpb"),
        &compiled_1.encode_to_vec(),
    );
    let simulations = |found: Vec<StageSimulation>| StageSimulations {
        fixtures: vec![compile_rust_proto::ledare::sim::Fixture::default()],
        simulations: found,
        ..Default::default()
    };
    write_bytes(
        &pool_dir.join("simulations_0.binpb"),
        &simulations(vec![
            simulated("a", 0, false),
            simulated("a", 1, false),
            simulated("b", 0, false),
        ])
        .encode_to_vec(),
    );
    write_bytes(
        &pool_dir.join("simulations_1.binpb"),
        &simulations(vec![
            simulated("a", 0, true),
            simulated("a", 1, false),
            simulated("a", 2, false),
        ])
        .encode_to_vec(),
    );
    let invocation =
        |id: &str, stages: u32, complete: bool, history: &[(u32, &[u32])]| PreparedInvocation {
            id: id.to_string(),
            complete,
            stages,
            history: history
                .iter()
                .map(|(stage, simulations)| Simulated {
                    stage: *stage,
                    simulations: simulations.to_vec(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
    let b = invocation("b", 1, true, &[(0, &[2])]);
    let stage_0 = Preparation {
        identity: "identity".to_string(),
        invocations: vec![invocation("a", 1, false, &[(0, &[0, 1])]), b.clone()],
        ..Default::default()
    };
    let stage_1 = Preparation {
        identity: "identity".to_string(),
        invocations: vec![
            invocation("a", 2, true, &[(0, &[0, 1]), (1, &[0, 1, 2])]),
            b,
        ],
        ..Default::default()
    };
    write_plan(&pool_dir.join("stage_0_plan.binpb"), &stage_0);
    write_plan(&pool_dir.join("stage_1_plan.binpb"), &stage_1);
    write_plan(&pool_dir.join("stage_2_plan.binpb"), &stage_1);
    Fixture {
        pool_dir,
        sessions,
        combined,
        ac,
        sample,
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
    assert_eq!(
        session.deck_sha256,
        sha256_hex(deck("combined", Shape::None).as_bytes())
    );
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
    // Columns by the identities that the request's table gives their
    // labels: a net, a source's current, and a net inside the block under
    // test, which the capture saves; each with ngspice's name.
    let table = |file: usize| {
        let Some(Content::Plot(plot)) = &session.files[file].content else {
            panic!("a plot");
        };
        &pool.tables[plot.table as usize]
    };
    assert_eq!(table(0).role, "op");
    let labels: Vec<(String, Vec<String>, String, String)> = table(1)
        .columns
        .iter()
        .map(|c| {
            (
                c.quantity.clone(),
                c.path.clone(),
                c.unit.clone(),
                c.written.clone(),
            )
        })
        .collect();
    assert_eq!(table(1).role, "capture");
    let strings = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        labels,
        vec![
            (
                "voltage".to_string(),
                strings(&["in"]),
                "V".to_string(),
                "v(in)".to_string()
            ),
            (
                "voltage".to_string(),
                strings(&["out"]),
                "V".to_string(),
                "v(out)".to_string()
            ),
            (
                "current".to_string(),
                strings(&["VDD"]),
                "A".to_string(),
                "i(vvdd)".to_string()
            ),
            (
                "voltage".to_string(),
                strings(&["DUT", "mid"]),
                "V".to_string(),
                "v(xdut.mid)".to_string()
            ),
        ]
    );
    // The members' plots of one role share a table, and the pool's
    // sessions' plots of one role too.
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
            (strings(&["DUT", "M1"]), "mosfet".to_string()),
            (strings(&["VIN"]), "source".to_string()),
            (strings(&["VDD"]), "source".to_string()),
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
    let (_, pool) = listed(dir.path());
    let stage = &pool.stages[1];
    let session = stage
        .sessions
        .iter()
        .find(|s| s.members == vec![KA.to_string()])
        .expect("the AC analysis's session");
    let Some(Content::Plot(plot)) = &session.files[0].content else {
        panic!("a plot");
    };
    assert_eq!(
        (plot.plot.as_str(), plot.role.as_str(), plot.points),
        ("ac", "ac", 3)
    );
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
fn a_monte_carlo_samples_reads_are_its_seeds_and_its_records() {
    let dir = TestDir::new("held-sample");
    let (_, pool) = listed(dir.path());
    let stage = &pool.stages[1];
    // The ordinary set's sessions first, then the mismatch set's.
    let sets: Vec<&str> = stage.sessions.iter().map(|s| s.set.as_str()).collect();
    assert_eq!(sets, vec![ORDINARY, MISMATCH]);
    let session = &stage.sessions[1];
    assert_eq!(session.members, vec![KS.to_string()]);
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
            netlisted.scaled,
            netlisted.scales.clone()
        ),
        ("show", 1, 1, 1, vec![1.0])
    );
    let read_back = session
        .files
        .iter()
        .find(|f| f.name == "stress_2n.show")
        .expect("the read-back");
    assert!(matches!(read_back.content, Some(Content::ReadBack(_))));
    assert_eq!(
        read_back.place.as_option(),
        Some(&place(HeldKind::READ_BACK, 2, 0, false, true))
    );
    // The AC analysis's simulation reads its member's plot, capture and listing.
    assert_eq!(stage.simulations[0].reads.len(), 3);
    // Its records, as the solve program wrote them: the whole netlist's, and
    // each seed's.
    type Seen = (bool, u32, Vec<(String, u64)>, Vec<f64>, Vec<String>);
    let records: Vec<Seen> = session
        .records
        .iter()
        .map(|r| {
            (
                r.whole,
                r.place.as_option().map_or(99, |p| p.seed),
                r.counts.iter().map(|c| (c.name.clone(), c.count)).collect(),
                r.scales.clone(),
                r.problems.clone(),
            )
        })
        .collect();
    let counted = vec![("fingers".to_string(), 1), ("instances".to_string(), 1)];
    assert_eq!(
        records,
        vec![
            (true, 0, vec![], vec![], vec![]),
            (false, 1, counted.clone(), vec![1.0], vec![]),
            (false, 2, counted, vec![1.0], vec![]),
        ]
    );
    // The ordinary sessions read nothing back, and hold no record.
    assert!(stage.sessions[0].records.is_empty());
}

#[test]
fn a_records_problems_and_unread_words_are_the_solve_programs() {
    let dir = TestDir::new("held-records");
    let found = fixture(dir.path());
    let directory = &found.sessions[&(MISMATCH.to_string(), found.sample.clone())];
    let path = directory.join("session.binpb");
    let mut result: SessionResult = build_decode::decode(&fs::read(&path).unwrap()).unwrap();
    result.records[0].problems = vec!["two scales".to_string()];
    result.records[2].unread = "stress_2n.show: no block".to_string();
    result.records[2].counts.clear();
    write_bytes(&path, &result.encode_to_vec());
    let pool = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
    )
    .unwrap();
    let records = &pool.stages[1].sessions[1].records;
    assert_eq!(records[0].problems, vec!["two scales".to_string()]);
    assert_eq!(records[2].unread, "stress_2n.show: no block");
    assert!(records[2].counts.is_empty());
    assert!(records[1].unread.is_empty() && !records[1].counts.is_empty());
    // A record that its member names and its result lacks fails the listing.
    result.records.pop();
    write_bytes(&path, &result.encode_to_vec());
    let refused = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
    )
    .unwrap_err();
    assert!(
        refused.contains("no record \"read_back_2\" in its result"),
        "{refused}"
    );
}

#[test]
fn a_stale_calibration_batch_fails_the_listing_of_its_side() {
    let dir = TestDir::new("held-calibration");
    let found = fixture(dir.path());
    let path = found.pool_dir.join("stage_0_plan.binpb");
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
    )
    .unwrap();
    assert_eq!(pool.stages[0].calibration_batches, 1);
}

#[test]
fn a_column_or_a_session_that_the_lister_cannot_read_fails_it() {
    let dir = TestDir::new("held-refused");
    let found = fixture(dir.path());
    // A capture's column that its request's table doesn't name.
    let directory = &found.sessions[&(ORDINARY.to_string(), found.ac.clone())];
    write_plot(
        &directory.join("0_op.arrow"),
        "capture",
        false,
        &[("v(nowhere)", "voltage", &["nowhere"], "voltage", "V")],
        &[&[1.0]],
    );
    let refused = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
    )
    .unwrap_err();
    assert!(
        refused.contains("0_op.arrow: its column v(nowhere) is no vector of its table"),
        "{refused}"
    );
    // A plot of another role than its output's.
    write_plot(
        &directory.join("0_op.arrow"),
        "op",
        false,
        OP,
        &[&[1.0], &[1.0], &[1.0]],
    );
    let refused = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
    )
    .unwrap_err();
    assert!(
        refused.contains("its plot \"op\" isn't its output's, of \"capture\""),
        "{refused}"
    );
    // A session whose result the build didn't give.
    let dir = TestDir::new("held-unbuilt");
    let found = fixture(dir.path());
    let mut sessions = found.sessions.clone();
    sessions.remove(&(MISMATCH.to_string(), found.sample.clone()));
    let refused = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &sessions,
    )
    .unwrap_err();
    assert!(
        refused.contains("no result of the mismatch session"),
        "{refused}"
    );
    // A request whose bytes aren't its session's name.
    let request = found
        .pool_dir
        .join(format!("ordinary_requests_1/{}.binpb", found.ac));
    let mut bytes = fs::read(&request).unwrap();
    bytes.push(0);
    write_bytes(&request, &bytes);
    let refused = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
    )
    .unwrap_err();
    assert!(
        refused.contains("its bytes aren't the session's name"),
        "{refused}"
    );
}

#[test]
fn each_output_name_of_the_compile_program_is_a_place() {
    let of = |name: &str, members: usize| place_of(name, "s", members);
    assert_eq!(
        of("m1_3_2.raw", 2),
        Ok(HeldPlace {
            analysis: 2,
            ..place(HeldKind::ANALYSIS, 3, 1, false, false)
        })
    );
    assert_eq!(
        of("0_1_noise.raw", 1),
        Ok(HeldPlace {
            analysis: 1,
            ..place(HeldKind::NOISE_TOTALS, 0, 0, false, false)
        })
    );
    assert_eq!(
        of("2_op.raw", 1),
        Ok(place(HeldKind::CAPTURE, 2, 0, false, false))
    );
    assert_eq!(
        of("m0_2_devices.show", 2),
        Ok(place(HeldKind::DEVICES, 2, 0, false, false))
    );
    // A read-back that a session's members share has no prefix.
    assert_eq!(
        of("stress_4n.show", 3),
        Ok(place(HeldKind::READ_BACK, 4, 0, true, true))
    );
    assert_eq!(
        of("stress_4.show", 1),
        Ok(place(HeldKind::READ_BACK, 4, 0, false, false))
    );
    for refused in [
        ("m2_0_0.raw", 2),
        ("0_0.raw", 2),
        ("01_0.raw", 1),
        ("0_0.arrow", 1),
        ("stress_x.show", 1),
    ] {
        assert!(of(refused.0, refused.1).is_err(), "{refused:?} is no place");
    }
}

#[test]
fn a_stages_sessions_are_its_sets_in_turn_each_in_its_members_order() {
    let member = |key: &str, set: &str, session: &str| Member {
        key: key.to_string(),
        set: set.to_string(),
        session: session.to_string(),
        ..Default::default()
    };
    let compiled = Compiled {
        members: vec![
            member(KS, MISMATCH, "s"),
            member(K2, ORDINARY, "c"),
            member(KA, ORDINARY, "a"),
            member(K1, ORDINARY, "c"),
            // A member of an earlier stage.
            Member {
                stage: 0,
                ..member(K1, ORDINARY, "old")
            },
        ],
        simulations: vec![
            located(0, 1, "", &[]),
            located(1, 0, "m1_", &[]),
            located(2, 0, "", &[]),
            located(3, 0, "m0_", &[]),
        ],
        stage: 1,
        ..Default::default()
    };
    let mut compiled = compiled;
    for found in &mut compiled.members[..4] {
        found.stage = 1;
    }
    let found = stage_sessions(&compiled).unwrap();
    let named: Vec<(&str, Vec<&str>)> = found
        .iter()
        .map(|s| {
            (
                s.set.as_str(),
                s.members.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        named,
        vec![
            (ORDINARY, vec![K1, K2]),
            (ORDINARY, vec![KA]),
            (MISMATCH, vec![KS]),
        ]
    );
    // Two members of one rank, and a member of no simulation, are refused.
    let mut twice = compiled.clone();
    twice.simulations[1] = located(1, 0, "m0_", &[]);
    assert!(
        stage_sessions(&twice)
            .unwrap_err()
            .contains("two members of rank 0")
    );
    let mut alone = compiled.clone();
    alone.simulations.pop();
    assert!(
        stage_sessions(&alone)
            .unwrap_err()
            .contains("has no simulation of it")
    );
}

#[test]
fn the_build_events_give_each_pools_sessions_by_their_sets() {
    let dir = TestDir::new("held-events");
    let events = dir.path().join("events.json");
    let uri = |path: &str| format!("file://{}/{path}", dir.path().display());
    let lines = [
        serde_json::json!({"id": {"namedSet": {"id": "1"}}, "namedSetOfFiles": {
            "files": [
                {"name": "blocks/amp/amp/stage_1_plan.binpb", "uri": uri("bin/blocks/amp/amp/stage_1_plan.binpb")},
                {"name": "ledare/sim/sessions/solve/ordinary_results/aa/session.binpb", "uri": uri("st0/ordinary_results/aa/session.binpb")},
                {"name": "ledare/sim/sessions/solve/ordinary_results/aa/0_0.arrow", "uri": uri("st0/ordinary_results/aa/0_0.arrow")}
            ],
            "fileSets": [{"id": "2"}]}}),
        serde_json::json!({"id": {"namedSet": {"id": "2"}}, "namedSetOfFiles": {
        "files": [
            {"name": "ledare/sim/sessions/solve/mismatch_results/bb/session.binpb", "uri": uri("st1/mismatch_results/bb/session.binpb")}
        ]}}),
        serde_json::json!({"id": {"targetCompleted": {"label": "@@//blocks/amp:amp"}},
            "completed": {"success": true, "outputGroup": [{"name": "default", "fileSets": [{"id": "1"}]}]}}),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    fs::write(&events, text).unwrap();
    let found = parse_held_build_events(&events, &["//blocks/amp:amp".to_string()]).unwrap();
    let sessions = &found.sessions["//blocks/amp:amp"];
    assert_eq!(sessions.len(), 2);
    assert_eq!(
        sessions[&(ORDINARY.to_string(), "aa".to_string())],
        dir.path().join("st0/ordinary_results/aa")
    );
    assert_eq!(
        sessions[&(MISMATCH.to_string(), "bb".to_string())],
        dir.path().join("st1/mismatch_results/bb")
    );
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
fn across_the_formats_what_one_alone_writes_is_set_aside() {
    let dir = TestDir::new("held-across");
    let (_, pool) = listed(dir.path());
    let cleared = cross_format(pool.clone());
    assert!(
        cleared
            .tables
            .iter()
            .flat_map(|t| &t.columns)
            .all(|c| c.written.is_empty() && c.written_kind.is_empty())
    );
    let identities = |p: &HeldPool| -> BTreeSet<(String, Vec<String>, String, String)> {
        p.tables
            .iter()
            .flat_map(|t| &t.columns)
            .map(|c| {
                (
                    c.quantity.clone(),
                    c.path.clone(),
                    c.kind.clone(),
                    c.unit.clone(),
                )
            })
            .collect()
    };
    assert_eq!(identities(&cleared), identities(&pool));
    for session in cleared.stages.iter().flat_map(|s| &s.sessions) {
        for file in &session.files {
            if let Some(Content::Plot(plot)) = &file.content {
                assert!(plot.plot.is_empty() && !plot.role.is_empty());
            }
        }
    }
    // The records stay whole.
    assert_eq!(
        cleared.stages[1].sessions[1].records,
        pool.stages[1].sessions[1].records
    );
}

/// The fixture's pool in `root`, its stage `stage`'s index changed by
/// `edit`, listed: or why the lister refuses it.
fn edited(root: &Path, stage: u32, edit: &dyn Fn(&mut Compiled)) -> Result<HeldPool, String> {
    let found = fixture(root);
    let path = found.pool_dir.join(format!("compiled_{stage}.binpb"));
    let mut compiled = Compiled::decode_from_slice(&fs::read(&path).unwrap()).unwrap();
    edit(&mut compiled);
    write_bytes(&path, &compiled.encode_to_vec());
    held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
    )
}

/// What `compare-held` finds of a listing of `before` against one of
/// `after`, in `dir`: the differences in words, or why it refuses them.
fn differences(dir: &Path, before: &HeldPool, after: &HeldPool) -> Result<Vec<String>, String> {
    let write = |name: &str, pool: &HeldPool| {
        let path = dir.join(name);
        let mut writer = HeldWriter::create(&path, HELD_FORMAT).unwrap();
        writer.pool(pool).unwrap();
        writer.finish().unwrap();
        path
    };
    let (a, b) = (write("before.binpb", before), write("after.binpb", after));
    compare_held(
        &mut HeldReader::open(&a).unwrap(),
        &mut HeldReader::open(&b).unwrap(),
        HeldOptions::default(),
    )
    .map(|found| {
        assert_eq!(found.differences, found.reported.len());
        found.reported
    })
}

/// The outputs that `located` points its simulation at.
fn outputs(located: &mut Located) -> &mut Outputs {
    located.outputs.get_or_insert_default()
}

/// A binding to a node or card of the deck that its name doesn't mean, as the
/// runner before step 6 read that name, fails the gate as the lister lists the
/// pool, so that neither comparison, the format before step 6's against this
/// one's, which sets the bindings' digests aside, nor this one's against
/// itself, compares it (Sol's re-check of #245, P1): the bench's net `in`
/// bound to `out`, a node that the deck has; a voltage source, a part and a
/// net inside an instance alike; and a kept vector that the table of the
/// analysis's plot that its simulation reads doesn't name, though another
/// table of its request, the capture's, does.
#[test]
fn a_binding_that_its_name_doesnt_mean_fails_the_gate() {
    let dir = TestDir::new("held-meanings");
    type Edit = Box<dyn Fn(&mut Compiled)>;
    let cases: Vec<(&str, u32, Edit, &str)> = vec![
        (
            "the bench's net in bound to out",
            0,
            Box::new(|c| c.bindings[0].nets[0].path = vec!["out".to_string()]),
            "its binding of the net [in]: it is [out], where the runner before step 6 read \
             v(in), the voltage of [in]",
        ),
        (
            "the voltage source VIN bound to VDD",
            0,
            Box::new(|c| c.bindings[0].sources[1].path = vec!["VDD".to_string()]),
            "read i(vvin), the current of [VIN]",
        ),
        (
            "the part M1 bound to the resistor mid",
            0,
            Box::new(|c| {
                c.bindings[0].parts[1].path = vec!["DUT".to_string(), "mid".to_string()];
            }),
            "its binding of the part [DUT, M1]: it is [DUT, mid], which is no card of its names",
        ),
        (
            "the net mid inside DUT bound to its port y",
            1,
            Box::new(|c| {
                c.bindings[0].part_nets[0].path = vec!["DUT".to_string(), "y".to_string()];
            }),
            "read v(xDUT.mid), the voltage of [DUT, mid]",
        ),
    ];
    for (index, (what, stage, edit, words)) in cases.into_iter().enumerate() {
        let failed = edited(
            &dir.path().join(format!("case_{index}")),
            stage,
            edit.as_ref(),
        )
        .map(|_| ())
        .expect_err(what);
        assert!(failed.contains(words), "{what}: {failed}");
    }
    // The AC simulation keeps the resistor `mid`'s voltage, which only its
    // session's capture table names, not its analysis's plot's.
    let root = dir.path().join("kept");
    let found = fixture(&root);
    let path = found.pool_dir.join("simulations_1.binpb");
    let mut simulations = StageSimulations::decode_from_slice(&fs::read(&path).unwrap()).unwrap();
    simulations.simulations[0]
        .simulation
        .get_or_insert_default()
        .kept
        .push(kept_rust_proto::ledare::sim::Kept {
            device: vec!["DUT".to_string(), "mid".to_string()],
            quantity: "voltage".to_string(),
            ..Default::default()
        });
    write_bytes(&path, &simulations.encode_to_vec());
    let path = found.pool_dir.join("compiled_1.binpb");
    let mut compiled = Compiled::decode_from_slice(&fs::read(&path).unwrap()).unwrap();
    compiled.bindings.push(Bindings {
        kept: vec![index_rust_proto::ledare::sim::Vectors {
            vectors: vec![Vector {
                quantity: "voltage".to_string(),
                path: vec!["DUT".to_string(), "mid".to_string()],
                kind: "voltage".to_string(),
                unit: "V".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..bindings()
    });
    compiled.simulations[0].bindings = 1;
    write_bytes(&path, &compiled.encode_to_vec());
    let failed = held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
    )
    .map(|_| ())
    .expect_err("a kept vector that its plot's table doesn't name");
    assert!(
        failed.contains(
            "its binding of the kept device [DUT, mid]: the table of its plot 0_0.raw doesn't \
             name its vector, the voltage of [DUT, mid]"
        ),
        "{failed}"
    );
}

/// The fixture's pool with a stage more, its third, at which a simulation
/// `c 0` reuses the Monte Carlo sample's member, simulated at stage 1, of its
/// seed 1, by its own index entry, which `edit` changes; listed.
fn reused(root: &Path, edit: &dyn Fn(&mut Member)) -> Result<HeldPool, String> {
    let found = fixture(root);
    let stage_1: Compiled =
        Compiled::decode_from_slice(&fs::read(found.pool_dir.join("compiled_1.binpb")).unwrap())
            .unwrap();
    let mut member = stage_1.members[1].clone();
    assert_eq!((member.key.as_str(), member.stage), (KS, 1));
    edit(&mut member);
    let compiled_2 = Compiled {
        stage: 2,
        members: vec![member],
        simulations: vec![located(0, 1, "", &["estimated_mismatch"])],
        bindings: vec![bindings()],
        ..Default::default()
    };
    write_bytes(
        &found.pool_dir.join("compiled_2.binpb"),
        &compiled_2.encode_to_vec(),
    );
    write_bytes(
        &found.pool_dir.join("simulations_2.binpb"),
        &StageSimulations {
            fixtures: vec![compile_rust_proto::ledare::sim::Fixture::default()],
            simulations: vec![simulated("c", 0, false)],
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let mut plan = Preparation::decode_from_slice(
        &fs::read(found.pool_dir.join("stage_1_plan.binpb")).unwrap(),
    )
    .unwrap();
    plan.invocations.push(PreparedInvocation {
        id: "c".to_string(),
        complete: true,
        stages: 1,
        history: vec![Simulated {
            stage: 2,
            simulations: vec![0],
            ..Default::default()
        }],
        ..Default::default()
    });
    write_plan(&found.pool_dir.join("stage_2_plan.binpb"), &plan);
    write_plan(&found.pool_dir.join("stage_3_plan.binpb"), &plan);
    held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        3,
        &found.sessions,
    )
}

/// A member that a later stage reuses reads back the records that its own
/// index entry names, as the runner reads them (stages.rs, `read_back`), so
/// that entry naming a record that its session's result hasn't,
/// `no_such_record`, or another seed's, fails the gate as the lister lists
/// the pool (Sol's re-check of #245, P1); unchanged, the reuse lists.
#[test]
fn a_reused_members_record_that_isnt_its_sessions_fails_the_gate() {
    let dir = TestDir::new("held-reused");
    let pool = reused(&dir.path().join("unchanged"), &|_| {}).unwrap_or_else(|e| panic!("{e}"));
    let reuse = &pool.stages[2].simulations[0];
    assert_eq!(
        (reuse.invocation.as_str(), reuse.session_stage, reuse.seed),
        ("c", 1, 1)
    );
    for (what, edit, words) in [
        (
            "a record that the session's result hasn't",
            Box::new(|m: &mut Member| m.records[0].record = "no_such_record".to_string())
                as Box<dyn Fn(&mut Member)>,
            "c simulation 0: its member 5555555555555555555555555555555555555555555555555555555555555555 \
             names the record \"no_such_record\", which its session's members don't",
        ),
        (
            "another seed's record",
            Box::new(|m: &mut Member| m.records[0].record = "read_back_2".to_string()),
            "names the record \"read_back_2\" as its seed's, which is the session's of seed 2",
        ),
        (
            "the whole netlist's record that isn't",
            Box::new(|m: &mut Member| {
                m.whole.get_or_insert_default().record = "read_back_1".to_string();
            }),
            "as its whole netlist's, which is the session's of seed 1",
        ),
    ] {
        let failed = reused(&dir.path().join(what.replace(' ', "_")), edit.as_ref())
            .map(|_| ())
            .expect_err(what);
        assert!(failed.contains(words), "{what}: {failed}");
    }
}

/// Of each kind of reference by which a stage's index points a simulation at
/// what it reads, a pointer at another file of its session, at bindings
/// that aren't its own, or a member's pointer at another stage or session
/// fails the gate: the lister refuses it, or `compare-held` refuses the
/// listing or finds it differs from the unchanged pool's (Sol's review of
/// #245, P1). The unchanged pool lists equal to itself.
#[test]
fn a_reference_that_an_index_points_wrong_fails_the_gate() {
    let dir = TestDir::new("held-references");
    let (_, before) = listed(&dir.path().join("before"));
    assert_eq!(differences(dir.path(), &before, &before), Ok(Vec::new()));
    let other = Bindings {
        part_nets: Vec::new(),
        ..bindings()
    };
    type Edit = Box<dyn Fn(&mut Compiled)>;
    let cases: Vec<(&str, u32, Edit, &str)> = vec![
        (
            "an analysis's plot at the other member's",
            0,
            Box::new(|c| outputs(&mut c.simulations[2]).analyses[0] = "m1_0_0.arrow".into()),
            "which its session holds elsewhere",
        ),
        (
            "an analysis's plot at a sample's other seed's",
            1,
            Box::new(|c| outputs(&mut c.simulations[1]).analyses[0] = "2_0.arrow".into()),
            "which its session holds elsewhere",
        ),
        (
            "an analysis's plot at the capture",
            0,
            Box::new(|c| outputs(&mut c.simulations[2]).analyses[0] = "m0_0_op.arrow".into()),
            "which is no plot of \"op\"",
        ),
        (
            "an analysis's plot at no file",
            0,
            Box::new(|c| outputs(&mut c.simulations[2]).analyses[0] = "m0_gone.arrow".into()),
            "which no output of its session writes",
        ),
        (
            "noise totals of an analysis that isn't one of noise",
            0,
            Box::new(|c| outputs(&mut c.simulations[0]).noise_totals[0] = "m1_0_0.arrow".into()),
            "the noise totals",
        ),
        (
            "the capture at the other member's",
            0,
            Box::new(|c| outputs(&mut c.simulations[2]).capture = "m1_0_op.arrow".into()),
            "which its session holds elsewhere",
        ),
        (
            "the listing at the other member's",
            0,
            Box::new(|c| outputs(&mut c.simulations[2]).devices = "m1_0_devices".into()),
            "which its session holds elsewhere",
        ),
        (
            "the listing at a plot",
            0,
            Box::new(|c| outputs(&mut c.simulations[0]).devices = "m1_0_0.arrow".into()),
            "which is no listing",
        ),
        (
            "bindings that the index hasn't",
            0,
            Box::new(|c| c.simulations[0].bindings = 1),
            "names bindings 1, of 1",
        ),
        (
            "bindings of a card that the deck hasn't",
            0,
            Box::new(|c| {
                c.bindings[0].parts[1].path = vec!["DUT".to_string(), "M9".to_string()];
            }),
            "the deck has no card M9 there",
        ),
        (
            "bindings of a node that the deck hasn't",
            1,
            Box::new(|c| c.bindings[0].nets[0].path = vec!["nowhere".to_string()]),
            "the deck has no node nowhere there",
        ),
        (
            "bindings of an instance that the deck hasn't",
            1,
            Box::new(|c| {
                c.bindings[0].part_nets[0].path = vec!["X9".to_string(), "mid".to_string()];
            }),
            "the deck has no card X9 there",
        ),
        (
            "another simulation's bindings",
            0,
            Box::new(move |c| {
                c.bindings.push(other.clone());
                c.simulations[0].bindings = 1;
            }),
            "its bindings",
        ),
        (
            "a member's stage at another stage",
            1,
            Box::new(|c| c.members[0].stage = 0),
            "which no stage up to this one simulated",
        ),
        (
            "a member's session at another session",
            1,
            Box::new(|c| c.members[1].session = c.members[0].session.clone()),
            "",
        ),
    ];
    for (index, (what, stage, edit, words)) in cases.into_iter().enumerate() {
        let root = dir.path().join(format!("case_{index}"));
        let failed = match edited(&root, stage, edit.as_ref()) {
            Err(why) => why,
            Ok(after) => match differences(&root, &before, &after) {
                Err(why) => why,
                Ok(found) if found.is_empty() => panic!("{what}: the gate passes"),
                Ok(found) => found.join("\n"),
            },
        };
        assert!(failed.contains(words), "{what}: {failed}");
    }
}

/// The testbench of the decks' fixture, as its simulations' readings walk
/// it: `tb` of the ground `gnd` places `amp` as `DUT`, `amp`'s M1 from `y`
/// to `vss` at `a`, and its resistors `int` from `y` to `mid` and `mid` from
/// `mid` to `vss`.
fn read_testbench() -> circuit_rust_proto::ledare::Package {
    use circuit_rust_proto::ledare::{
        Connection, Device, IdealResistor, Instance, Module, Mosfet, Netlist, Package, Port,
        device, module, port,
    };
    let ports = |names: &[(&str, port::Role)]| {
        names
            .iter()
            .map(|(name, role)| Port {
                name: (*name).to_string(),
                role: (*role).into(),
                ..Default::default()
            })
            .collect::<Vec<_>>()
    };
    let resistor = |name: &str, a: &str, b: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::IdealResistor(Box::new(IdealResistor {
            a: a.to_string(),
            b: b.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let netlist = |nets: &[&str], devices: Vec<Device>, instances: Vec<Instance>| {
        Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|net| (*net).to_string()).collect(),
            devices,
            instances,
            ..Default::default()
        })))
    };
    Package {
        top: "tb".to_string(),
        modules: vec![
            Module {
                name: "tb".to_string(),
                ports: ports(&[("gnd", port::Role::GROUND)]),
                body: netlist(
                    &["gnd", "in", "out", "vdd"],
                    Vec::new(),
                    vec![Instance {
                        name: "DUT".to_string(),
                        module: "amp".to_string(),
                        connections: [("a", "in"), ("y", "out"), ("vdd", "vdd"), ("vss", "gnd")]
                            .iter()
                            .map(|(port, net)| Connection {
                                port: (*port).to_string(),
                                net: (*net).to_string(),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    }],
                ),
                ..Default::default()
            },
            Module {
                name: "amp".to_string(),
                ports: ports(&[
                    ("a", port::Role::SIGNAL),
                    ("y", port::Role::SIGNAL),
                    ("vdd", port::Role::SUPPLY),
                    ("vss", port::Role::GROUND),
                ]),
                body: netlist(
                    &["a", "mid", "vdd", "vss", "y"],
                    vec![
                        Device {
                            name: "M1".to_string(),
                            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                                d: "y".to_string(),
                                g: "a".to_string(),
                                s: "vss".to_string(),
                                b: "vss".to_string(),
                                cell: "nfet_03v3".to_string(),
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                        resistor("int", "y", "mid"),
                        resistor("mid", "mid", "vss"),
                    ],
                    Vec::new(),
                ),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// The fixture's pool in `root`, its stage 0's simulations reading `paths`
/// on `read_testbench`, bound as `edit` makes their bindings of the compile
/// program's, `readings` in its order; listed.
fn read(
    root: &Path,
    paths: &[&str],
    readings: Vec<index_rust_proto::ledare::sim::Reading>,
) -> Result<HeldPool, String> {
    read_of(root, paths, readings, (&[], Vec::new()), Shape::None)
}

/// `read`, of `fixture_of(root, shape)`, each simulation saving the
/// look's saves of `saves`, bound as it gives them, and where `shape` is
/// `Drain` or `Source` metering that terminal of M1's, bound to the deck's
/// source.
fn read_of(
    root: &Path,
    paths: &[&str],
    readings: Vec<index_rust_proto::ledare::sim::Reading>,
    saves: (&[&str], Vec<Bound>),
    shape: Shape,
) -> Result<HeldPool, String> {
    let found = fixture_of(root, shape);
    let path = found.pool_dir.join("simulations_0.binpb");
    let mut simulations = StageSimulations::decode_from_slice(&fs::read(&path).unwrap()).unwrap();
    simulations.fixtures[0].testbench = MessageField::some(read_testbench());
    for simulated in &mut simulations.simulations {
        let simulation = simulated.simulation.get_or_insert_default();
        simulation.readings = paths.iter().map(|path| (*path).to_string()).collect();
        simulation.saves = saves.0.iter().map(|path| (*path).to_string()).collect();
        if let Some((terminal, _)) = metered(shape) {
            simulation.meters = vec![terminal.to_string()];
        }
    }
    write_bytes(&path, &simulations.encode_to_vec());
    let path = found.pool_dir.join("compiled_0.binpb");
    let mut compiled = Compiled::decode_from_slice(&fs::read(&path).unwrap()).unwrap();
    compiled.bindings[0].readings = readings;
    compiled.bindings[0].saves = saves.1;
    if let Some((_, source)) = metered(shape) {
        compiled.bindings[0].meters = vec![index_rust_proto::ledare::sim::Meter {
            sources: vec![bound_as(&[source], &[source])],
            ..Default::default()
        }];
    }
    write_bytes(&path, &compiled.encode_to_vec());
    // A node that a meter carries up is no net inside an instance of the
    // deck's, which the compile program binds none of (bindings.rs), in any
    // stage.
    if shape == Shape::Lifted {
        for stage in 0..2 {
            let path = found.pool_dir.join(format!("compiled_{stage}.binpb"));
            let mut compiled = Compiled::decode_from_slice(&fs::read(&path).unwrap()).unwrap();
            for bindings in &mut compiled.bindings {
                bindings
                    .part_nets
                    .retain(|found| found.name != ["DUT", "mid"]);
            }
            write_bytes(&path, &compiled.encode_to_vec());
        }
    }
    held_pool(
        LABEL,
        PoolKind::SPEC_SIMULATIONS,
        &found.pool_dir,
        2,
        &found.sessions,
    )
}

/// The terminal that `shape` meters, and the deck's source that meters
/// it; none where it meters none.
fn metered(shape: Shape) -> Option<(&'static str, &'static str)> {
    match shape {
        Shape::None | Shape::Lifted | Shape::Voltageless | Shape::Unplotted => None,
        Shape::Drain => Some(("DUT/M1.d", "meter_M1_d")),
        Shape::Source => Some(("DUT/M1.s", "meter_M1_s")),
    }
}

/// A reading of one node of weight 1, `node`, none of the ground.
fn one(node: Option<Bound>, weight: f64) -> index_rust_proto::ledare::sim::Reading {
    index_rust_proto::ledare::sim::Reading {
        terms: vec![index_rust_proto::ledare::sim::Weighted {
            node: node.map_or_else(MessageField::none, MessageField::some),
            weight,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A binding of the names `name` to the deck's node `path`.
fn bound_as(name: &[&str], path: &[&str]) -> Bound {
    Bound {
        name: name.iter().map(|p| p.to_string()).collect(),
        path: path.iter().map(|p| p.to_string()).collect(),
        ..Default::default()
    }
}

/// A simulation's readings of a voltage at a terminal or a port
/// (proposals/done/names_and_terminals.md, step 5) are held as its probes are:
/// the walk of each, by the reading's walk of the fixture's testbench, gives
/// the nodes that it reads and their weights, each node bound is the deck's
/// of its name, the ground's unbound, and each is in the table of each of
/// its analyses' plots that holds voltages, as the decoder reads it of each.
/// M1's drain and the resistor's end `int.a` read the testbench's `out`
/// through the block's port, and M1's source the ground; a node bound to
/// another, a weight other than the walk's, a ground bound to a node, a
/// count other than the simulation's, and the resistor's other end, `int.b`,
/// the block's own `mid`, which no analysis's plot holds, each fail the
/// gate.
#[test]
fn a_readings_nodes_and_weights_are_held_to_its_walk() {
    use index_rust_proto::ledare::sim::Reading;
    let dir = TestDir::new("held-readings");
    let bound = |path: &[&str]| bound_as(path, path);
    let paths = ["DUT/M1.d", "DUT/M1.s", "DUT/int.a"];
    let right = || {
        vec![
            one(Some(bound(&["out"])), 1.0),
            one(None, 1.0),
            one(Some(bound(&["out"])), 1.0),
        ]
    };
    read(&dir.path().join("right"), &paths, right()).unwrap_or_else(|why| panic!("{why}"));
    type Edit<'a> = Box<dyn Fn(&mut Vec<Reading>) + 'a>;
    let cases: Vec<(&str, Edit<'_>, &str)> = vec![
        (
            "the drain bound to in",
            Box::new(|found| found[0] = one(Some(bound(&["in"])), 1.0)),
            "its binding of the reading \"DUT/M1.d\" [in]: it is [in], where the runner before \
             step 6 read v(out), the voltage of [out]",
        ),
        (
            "the resistor's end weighed a half",
            Box::new(|found| found[2] = one(Some(bound(&["out"])), 0.5)),
            "its reading \"DUT/int.a\" weighs a node 0.5, where its walk weighs it 1",
        ),
        (
            "the source bound to out",
            Box::new(|found| found[1] = one(Some(bound(&["out"])), 1.0)),
            "it binds a node where its walk reads the testbench's ground",
        ),
        (
            "the resistor's end bound to none",
            Box::new(|found| found[2] = one(None, 1.0)),
            "its reading \"DUT/int.a\" binds no node where its walk reads out",
        ),
        (
            "a reading unbound",
            Box::new(|found| {
                found.pop();
            }),
            "it reads 3 voltages at terminals or ports, bound as 2",
        ),
    ];
    for (index, (what, edit, words)) in cases.into_iter().enumerate() {
        let mut readings = right();
        edit(&mut readings);
        let failed = read(&dir.path().join(format!("case_{index}")), &paths, readings)
            .map(|_| ())
            .expect_err(what);
        assert!(failed.contains(words), "{what}: {failed}");
    }
    // The resistor's other end reads the block's own `mid`, bound as the
    // deck names it, which no analysis's plot holds, so that the decoder
    // would refuse the result.
    let mut readings = right();
    readings.push(one(Some(bound(&["DUT", "mid"])), 1.0));
    let mut missing = paths.to_vec();
    missing.push("DUT/int.b");
    let failed = read(&dir.path().join("missing"), &missing, readings)
        .map(|_| ())
        .expect_err("a column that no plot holds");
    assert!(
        failed.contains(
            "its binding of the reading \"DUT/int.b\" [DUT, mid]: the plot of its analysis 0, \
             of op, has no column of its vector, the voltage of [DUT, mid]"
        ),
        "{failed}"
    );
}

/// A reading's vector is held to each analysis's stored plot, as the decoder
/// reads it, whatever the request's table says: M1's drain, `out`, bound
/// right, fails the gate where the operating point's table and plot hold no
/// voltage at all, and where its table names `v(out)` but its stored plot
/// hasn't the column.
#[test]
fn a_readings_vector_is_held_to_each_analysiss_stored_plot() {
    let dir = TestDir::new("held-unplotted");
    let none = || (&[][..], Vec::new());
    for (what, shape) in [
        ("no voltage in the table", Shape::Voltageless),
        ("the table's vector unplotted", Shape::Unplotted),
    ] {
        let failed = read_of(
            &dir.path().join(what.replace(' ', "_")),
            &["DUT/M1.d"],
            vec![one(Some(bound_as(&["out"], &["out"])), 1.0)],
            none(),
            shape,
        )
        .map(|_| ())
        .expect_err(what);
        assert!(
            failed.contains(
                "its binding of the reading \"DUT/M1.d\" [out]: the plot of its analysis 0, of \
                 op, has no column of its vector, the voltage of [out]"
            ),
            "{what}: {failed}"
        );
    }
}

/// A node that a look's meter carries up to the testbench, a port of the
/// block's subcircuit that the deck joins to the testbench's net `lifted`,
/// is held to the net that the deck's own connections give it, of a reading
/// and of a look's save alike: the resistor's end `int.b` and the block's
/// own `mid`, bound as the testbench's `lifted`, pass, and either bound to
/// another of the testbench's nets, `in`, fails the gate, whatever the
/// binding says.
#[test]
fn a_node_that_a_meter_carries_up_is_held_to_the_decks_connections() {
    let dir = TestDir::new("held-lifted");
    let reading = |path: &[&str]| vec![one(Some(bound_as(&["DUT", "mid"], path)), 1.0)];
    let save = |path: &[&str]| (&["DUT/mid"][..], vec![bound_as(&["DUT", "mid"], path)]);
    read_of(
        &dir.path().join("right"),
        &["DUT/int.b"],
        reading(&["lifted"]),
        save(&["lifted"]),
        Shape::Lifted,
    )
    .unwrap_or_else(|why| panic!("{why}"));
    let failed = read_of(
        &dir.path().join("reading"),
        &["DUT/int.b"],
        reading(&["in"]),
        save(&["lifted"]),
        Shape::Lifted,
    )
    .map(|_| ())
    .expect_err("a reading bound to another net");
    assert!(
        failed.contains(
            "its binding of the reading \"DUT/int.b\" [DUT, mid]: it is [in], where the runner \
             before step 6 read v(lifted), the voltage of [lifted]"
        ),
        "{failed}"
    );
    let failed = read_of(
        &dir.path().join("save"),
        &["DUT/int.b"],
        reading(&["lifted"]),
        save(&["in"]),
        Shape::Lifted,
    )
    .map(|_| ())
    .expect_err("a save bound to another net");
    assert!(
        failed.contains(
            "its binding of the look's save [DUT, mid]: it is [in], where the runner before step \
             6 read v(lifted), the voltage of [lifted]"
        ),
        "{failed}"
    );
}

/// A reading of a terminal that a look's meter meters too reads the
/// terminal's occurrence at the node that the meter moves it onto, the
/// meter's negative side, which the deck's own card of the occurrence joins
/// (`Deck::terminal_vector`), and a reading of another terminal on the node
/// that it was on at that node, the positive side. M1's drain, metered, bound
/// to `M1_d`, and the resistor's end `int.a`, on the drain's net `out`, bound
/// to `out`, pass; the drain bound to `out`, or the resistor's end to `M1_d`,
/// fails the gate, though through the meter's 0 V the voltage is the same.
#[test]
fn a_metered_terminals_own_reading_is_held_at_its_meters_node() {
    let dir = TestDir::new("held-metered");
    let paths = ["DUT/M1.d", "DUT/int.a"];
    let readings = |drain: &[&str], end: &[&str]| {
        vec![
            one(Some(bound_as(&["out"], drain)), 1.0),
            one(Some(bound_as(&["out"], end)), 1.0),
        ]
    };
    let none = || (&[][..], Vec::new());
    read_of(
        &dir.path().join("right"),
        &paths,
        readings(&["M1_d"], &["out"]),
        none(),
        Shape::Drain,
    )
    .unwrap_or_else(|why| panic!("{why}"));
    let failed = read_of(
        &dir.path().join("drain"),
        &paths,
        readings(&["out"], &["out"]),
        none(),
        Shape::Drain,
    )
    .map(|_| ())
    .expect_err("the drain at the meter's positive side");
    assert!(
        failed.contains(
            "its binding of the reading \"DUT/M1.d\" [out]: it is [out], where the runner before \
             step 6 read v(m1_d), the voltage of [M1_d]"
        ),
        "{failed}"
    );
    let failed = read_of(
        &dir.path().join("end"),
        &paths,
        readings(&["M1_d"], &["M1_d"]),
        none(),
        Shape::Drain,
    )
    .map(|_| ())
    .expect_err("another terminal at the meter's node");
    assert!(
        failed.contains(
            "its binding of the reading \"DUT/int.a\" [out]: it is [M1_d], where the runner \
             before step 6 read v(out), the voltage of [out]"
        ),
        "{failed}"
    );
}

/// A reading of a metered terminal whose pin was on the testbench's ground:
/// the walk reads M1's source on the ground, but the meter moves it onto a
/// node of its own, `M1_s`, which the deck's own card of the source joins,
/// so the reading is held there, bound; and the resistor `mid`'s end `b` on
/// the ground, which no meter moves, unbound. The source unbound, as the
/// walk alone would have it, or the resistor's end bound to `M1_s`, fails the
/// gate.
#[test]
fn a_metered_pin_that_was_on_the_ground_is_held_at_its_meters_node() {
    let dir = TestDir::new("held-metered-ground");
    let paths = ["DUT/M1.s", "DUT/mid.b"];
    let source = || Some(bound_as(&["M1_s"], &["M1_s"]));
    let none = || (&[][..], Vec::new());
    read_of(
        &dir.path().join("right"),
        &paths,
        vec![one(source(), 1.0), one(None, 1.0)],
        none(),
        Shape::Source,
    )
    .unwrap_or_else(|why| panic!("{why}"));
    let failed = read_of(
        &dir.path().join("unbound"),
        &paths,
        vec![one(None, 1.0), one(None, 1.0)],
        none(),
        Shape::Source,
    )
    .map(|_| ())
    .expect_err("the source unbound");
    assert!(
        failed.contains(
            "its reading \"DUT/M1.s\" binds no node where the deck's card of its metered \
             terminal joins it to v(m1_s)"
        ),
        "{failed}"
    );
    let failed = read_of(
        &dir.path().join("end"),
        &paths,
        vec![one(source(), 1.0), one(source(), 1.0)],
        none(),
        Shape::Source,
    )
    .map(|_| ())
    .expect_err("the resistor's end bound");
    assert!(
        failed.contains(
            "its binding of the reading \"DUT/mid.b\" [M1_s]: it binds a node where its walk \
             reads the testbench's ground"
        ),
        "{failed}"
    );
}
