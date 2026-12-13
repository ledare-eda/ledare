// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end tests for Step 2 of `docs/proposals/done/child_forms.md`: a module of
//! cards placed more than once under Monte Carlo, run through the ngspice
//! simulator's two programs (`ngspice_compile` and `kernel`, on pinned
//! `//third_party/ngspice` and both `sky130A` and `gf180mcuD` mismatch models),
//! `spec_decode::stages`, and `bench_view::op::snapshot`:
//!
//! 1. `driver(dut())` on an extracted inverter (`Cards` module placed 5 times:
//!    `DUT` + 4 chained driver copies `XDRIVER.X1..X4`), proving independent
//!    dealt mismatch parameters per placement, clean operating-point join, and
//!    exact stress read-back on `gf180mcuD` (10 BSIM4 instances, 10 stressed
//!    fingers, scale 1, zero problems).
//! 2. Two identical parallel placements (`X1` and `X2`) of the extracted
//!    inverter driven by the same mid-rail input, proving identical nominal
//!    outputs (`v(y1) == v(y2)`) and distinct Monte Carlo outputs per copy
//!    (`v(y1) != v(y2)`) and across seeds on both PDKs, plus stress read-back
//!    on `gf180mcuD`.
//! 3. `driver(dut(), child = "X1")` shape (schematic `buffer` placing extracted
//!    `stage1` as `X1` and extracted `stage2` as `X2`, with `XDRIVER` chaining
//!    4 copies of `stage1`), proving `stage1` clones 5 times while single-placed
//!    `stage2` keeps its name, all 6 extracted subcircuits get disjoint dealt
//!    mismatch parameters, schematic net `DUT/mid` and internal cloned-Cards net
//!    `DUT/X1/a_g` both probe cleanly, DUT operating-point devices join cleanly,
//!    and stress read-back passes on `gf180mcuD` (12 instances, 12 fingers).
//! 4. A look's meter after layout (proposals/done/looks.md, step 15): an extracted
//!    inverter whose NMOS's second finger has its drain and source swapped
//!    meters the NMOS's drain at one finger's drain and the other's source,
//!    whose sum is the current that the supply gives, on both PDKs; and the
//!    compile action refuses a meter of a device whose drain and source share
//!    a net, and of a passive.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use buffa::{EnumValue, Inline, Message, MessageField};
use circuit_rust_proto::ledare::{
    Cards, Connection, Device, Instance, Module, Mosfet, Netlist, Package, Polarity, Port,
    SourceValue, VoltageSource, cards, device, module, port,
};
use compile_rust_proto::ledare::sim::{
    Analysis, Annotated, Condition, Fixture, Place, Places, Simulation, Unit, Units, analysis,
};
use quantity_rust_proto::ledare::Quantity;
use request_rust_proto::ledare::toolbox::ngspice::{
    SessionRequest as NgspiceSessionRequest, output as ngspice_output,
};
use result_rust_proto::ledare::sim::Record;
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_decode::lookup::Lookup;
use spec_decode::stages::{Stages, decoded_reading, read_backs};
use spec_runner::protocol;
use spec_runner::testbench;
use waveforms_read::{Values, Waveforms};

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn fresh_temp_dir(label: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = base.join(format!(
        "cards_mc_e2e_test_{label}_{}_{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn rlocation(env_var: &str) -> PathBuf {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let loc = std::env::var(env_var).unwrap_or_else(|_| panic!("missing env var {env_var}"));
    runfiles::rlocation!(r, loc).unwrap_or_else(|| panic!("rlocation failed for {env_var}"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RealPdk {
    Sky130A,
    Gf180McuD,
}

impl RealPdk {
    const BOTH: [RealPdk; 2] = [RealPdk::Sky130A, RealPdk::Gf180McuD];

    fn name(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130A",
            RealPdk::Gf180McuD => "gf180mcuD",
        }
    }

    fn vdd(self) -> f64 {
        match self {
            RealPdk::Sky130A => 1.8,
            RealPdk::Gf180McuD => 3.3,
        }
    }

    fn nmos_cell(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130_fd_pr__nfet_01v8",
            RealPdk::Gf180McuD => "nfet_03v3",
        }
    }

    fn pmos_cell(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130_fd_pr__pfet_01v8",
            RealPdk::Gf180McuD => "pfet_03v3",
        }
    }

    fn mosfet_mismatch_params(self) -> usize {
        match self {
            RealPdk::Sky130A => 4,
            RealPdk::Gf180McuD => 2,
        }
    }

    fn has_stress_readback(self) -> bool {
        matches!(self, RealPdk::Gf180McuD)
    }

    fn descriptor_path(self) -> PathBuf {
        match self {
            RealPdk::Sky130A => rlocation("SKY130A_PDK"),
            RealPdk::Gf180McuD => rlocation("GF180MCUD_PDK"),
        }
    }

    fn simulation_path(self) -> PathBuf {
        match self {
            RealPdk::Sky130A => rlocation("SKY130A_SIMULATION"),
            RealPdk::Gf180McuD => rlocation("GF180MCUD_SIMULATION"),
        }
    }

    fn card_format_path(self) -> PathBuf {
        match self {
            RealPdk::Sky130A => rlocation("SKY130A_SPICE_CARD_FORMAT"),
            RealPdk::Gf180McuD => rlocation("GF180MCUD_SPICE_CARD_FORMAT"),
        }
    }

    fn cell_devices_path(self) -> PathBuf {
        match self {
            RealPdk::Sky130A => rlocation("SKY130A_CELL_DEVICES"),
            RealPdk::Gf180McuD => rlocation("GF180MCUD_CELL_DEVICES"),
        }
    }

    fn facts_path(self) -> PathBuf {
        match self {
            RealPdk::Sky130A => rlocation("SKY130A_FACTS"),
            RealPdk::Gf180McuD => rlocation("GF180MCUD_FACTS"),
        }
    }

    fn estimate_paths(self) -> Vec<PathBuf> {
        match self {
            RealPdk::Sky130A => Vec::new(),
            RealPdk::Gf180McuD => vec![
                rlocation("GF180MCUD_STRESS_COEFFS"),
                rlocation("GF180MCUD_RES_MISMATCH"),
            ],
        }
    }

    fn models_dir(self, set: &str) -> PathBuf {
        match (self, set) {
            (RealPdk::Sky130A, "ordinary") => rlocation("SKY130A_MODELS"),
            (RealPdk::Sky130A, "mismatch") => rlocation("SKY130A_MISMATCH_MODELS"),
            (RealPdk::Gf180McuD, "ordinary") => rlocation("GF180MCUD_MODELS"),
            (RealPdk::Gf180McuD, "mismatch") => rlocation("GF180MCUD_MISMATCH_MODELS"),
            (pdk, set) => panic!("no models directory for {} set {set}", pdk.name()),
        }
    }
}

fn qty_val(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn qty(value: f64, unit: &str) -> MessageField<Quantity, Inline<Quantity>> {
    MessageField::some(qty_val(value, unit))
}

fn nominal_condition() -> Condition {
    Condition {
        corner: "tt".to_string(),
        passive_corner: "tt".to_string(),
        temperature: qty(27.0, "degC"),
        supply_scale: qty(1.0, "1"),
        supply_class: "core".to_string(),
        ..Default::default()
    }
}

fn mc_condition(sample: u32, session_seeds: Vec<u32>) -> Condition {
    Condition {
        sample,
        mismatch: true,
        session_seeds,
        ..nominal_condition()
    }
}

fn port_def(name: &str, direction: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::Known(direction),
        role: EnumValue::Known(role),
        ..Default::default()
    }
}

fn gate_ports() -> Vec<Port> {
    vec![
        port_def("a", port::Direction::INPUT, port::Role::SIGNAL),
        port_def("y", port::Direction::OUTPUT, port::Role::SIGNAL),
        port_def("vdd", port::Direction::INOUT, port::Role::SUPPLY),
        port_def("vss", port::Direction::INOUT, port::Role::GROUND),
    ]
}

fn conn(port: &str, net: &str) -> Connection {
    Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    }
}

fn vsource(name: &str, p: &str, n: &str, dc: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
            p: p.to_string(),
            n: n.to_string(),
            value: MessageField::some(SourceValue {
                dc,
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn param(name: &str, value: &str) -> cards::Parameter {
    cards::Parameter {
        name: name.to_string(),
        value: value.to_string(),
        ..Default::default()
    }
}

/// Builds an extracted inverter module of typed `Cards` (NMOS `X0`, PMOS `X1`,
/// gate-wire resistor `R0`, and output parasitic cap `C0`) plus its `Annotated`
/// entry carrying `units`, `places`, source `schematic`, and `stress_scale` on
/// `gf180mcuD`.
fn extracted_inverter(pdk: RealPdk, name: &str, stress_scale: Option<f64>) -> (Module, Annotated) {
    let (nmos_params, pmos_params, nw_nm, pw_nm, l_nm) = match pdk {
        RealPdk::Sky130A => (
            vec![
                param("w", "0.42"),
                param("l", "0.15"),
                param("ad", "0.1113"),
                param("pd", "1.37"),
                param("as", "0.1113"),
                param("ps", "1.37"),
                param("sa", "0.265"),
                param("sb", "0.265"),
            ],
            vec![
                param("w", "1.26"),
                param("l", "0.15"),
                param("ad", "0.3339"),
                param("pd", "3.05"),
                param("as", "0.3339"),
                param("ps", "3.05"),
                param("sa", "0.265"),
                param("sb", "0.265"),
            ],
            420,
            1260,
            150,
        ),
        RealPdk::Gf180McuD => (
            vec![
                param("w", "1e-06"),
                param("l", "2.8e-07"),
                param("ad", "4.4e-13"),
                param("pd", "2.88e-06"),
                param("as", "4.4e-13"),
                param("ps", "2.88e-06"),
                param("sa", "9.4e-07"),
                param("sb", "3e-06"),
            ],
            vec![
                param("w", "2e-06"),
                param("l", "2.8e-07"),
                param("ad", "8.8e-13"),
                param("pd", "4.88e-06"),
                param("as", "8.8e-13"),
                param("ps", "4.88e-06"),
                param("sa", "9.4e-07"),
                param("sb", "3e-06"),
            ],
            1000,
            2000,
            280,
        ),
    };

    let module = Module {
        name: name.to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: gate_ports(),
        body: Some(module::Body::Cards(Box::new(Cards {
            cards: vec![
                cards::Card {
                    name: "X0".to_string(),
                    element: Some(cards::card::Element::Device(Box::new(cards::Device {
                        cell: pdk.nmos_cell().to_string(),
                        nets: vec![
                            "y".to_string(),
                            "a_g".to_string(),
                            "vss".to_string(),
                            "vss".to_string(),
                        ],
                        parameters: nmos_params,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                cards::Card {
                    name: "X1".to_string(),
                    element: Some(cards::card::Element::Device(Box::new(cards::Device {
                        cell: pdk.pmos_cell().to_string(),
                        nets: vec![
                            "y".to_string(),
                            "a_g".to_string(),
                            "vdd".to_string(),
                            "vdd".to_string(),
                        ],
                        parameters: pmos_params,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                cards::Card {
                    name: "R0".to_string(),
                    element: Some(cards::card::Element::Resistor(Box::new(cards::Ideal {
                        nets: vec!["a".to_string(), "a_g".to_string()],
                        value: "2.0".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                cards::Card {
                    name: "C0".to_string(),
                    element: Some(cards::card::Element::Capacitor(Box::new(cards::Ideal {
                        nets: vec!["y".to_string(), "vss".to_string()],
                        value: "2f".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let schem_name = format!("{name}_schem");
    let schematic = Package {
        top: schem_name.clone(),
        modules: vec![Module {
            name: schem_name,
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: gate_ports(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "a".to_string(),
                    "vdd".to_string(),
                    "vss".to_string(),
                    "y".to_string(),
                ],
                devices: vec![
                    Device {
                        name: "MN".to_string(),
                        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                            d: "y".to_string(),
                            g: "a".to_string(),
                            s: "vss".to_string(),
                            b: "vss".to_string(),
                            cell: pdk.nmos_cell().to_string(),
                            device_class: "core".to_string(),
                            polarity: EnumValue::Known(Polarity::NMOS),
                            finger_width_nm: nw_nm,
                            length_nm: l_nm,
                            fingers: 1,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    Device {
                        name: "MP".to_string(),
                        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                            d: "y".to_string(),
                            g: "a".to_string(),
                            s: "vdd".to_string(),
                            b: "vdd".to_string(),
                            cell: pdk.pmos_cell().to_string(),
                            device_class: "core".to_string(),
                            polarity: EnumValue::Known(Polarity::PMOS),
                            finger_width_nm: pw_nm,
                            length_nm: l_nm,
                            fingers: 1,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let annotated = Annotated {
        module: name.to_string(),
        places: MessageField::some(Places {
            places: vec![
                Place {
                    device: "MN".to_string(),
                    polarity: "nmos".to_string(),
                    x: qty(0.0, "m"),
                    y: qty(-1e-6, "m"),
                    instance: "X0".to_string(),
                    ..Default::default()
                },
                Place {
                    device: "MP".to_string(),
                    polarity: "pmos".to_string(),
                    x: qty(0.0, "m"),
                    y: qty(1e-6, "m"),
                    instance: "X1".to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        units: MessageField::some(Units {
            units: vec![
                Unit {
                    instance: "X0".to_string(),
                    device: "MN".to_string(),
                    index: 0,
                    cell: pdk.nmos_cell().to_string(),
                    ..Default::default()
                },
                Unit {
                    instance: "X1".to_string(),
                    device: "MP".to_string(),
                    index: 0,
                    cell: pdk.pmos_cell().to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        stress_scale: if pdk.has_stress_readback() {
            stress_scale
        } else {
            None
        },
        schematic: MessageField::some(schematic),
        ..Default::default()
    };

    (module, annotated)
}

struct CompiledAndSolved {
    requests: BTreeMap<String, BTreeMap<String, NgspiceSessionRequest>>,
    compiled_path: PathBuf,
    simulations_path: PathBuf,
    results: Vec<(String, PathBuf)>,
}

impl CompiledAndSolved {
    fn stages(&self) -> Stages {
        // SAFETY: the test's own directories, which nothing modifies while read.
        unsafe {
            Stages::read(
                std::slice::from_ref(&self.compiled_path),
                std::slice::from_ref(&self.simulations_path),
                self.results.clone(),
            )
        }
        .expect("read stages")
    }
}

fn compile_and_solve(
    pdk: RealPdk,
    stage_sims: &StageSimulations,
    root: &Path,
) -> CompiledAndSolved {
    let ngspice_compile_bin = rlocation("NGSPICE_COMPILE_BIN");
    let kernel_bin = rlocation("KERNEL_BIN");

    let simulations_path = root.join("simulations_0.binpb");
    let compiled_path = root.join("compiled_0.binpb");
    let next_state_path = root.join("compile_state_0.binpb");
    let ord_req_dir = root.join("ordinary_requests_0");
    let mm_req_dir = root.join("mismatch_requests_0");
    let ord_res_dir = root.join("ordinary_results_0");
    let mm_res_dir = root.join("mismatch_results_0");
    let plots_dir = root.join("plots_0");
    fs::write(&simulations_path, stage_sims.encode_to_vec()).expect("write simulations");

    let mut cmd = Command::new(&ngspice_compile_bin);
    cmd.arg(format!("--descriptor={}", pdk.descriptor_path().display()))
        .arg(format!("--simulation={}", pdk.simulation_path().display()))
        .arg(format!(
            "--spice-card-format={}",
            pdk.card_format_path().display()
        ))
        .arg(format!(
            "--cell-devices={}",
            pdk.cell_devices_path().display()
        ))
        .arg(format!("--facts={}", pdk.facts_path().display()));
    for est in pdk.estimate_paths() {
        cmd.arg(format!("--estimate={}", est.display()));
    }
    cmd.arg(format!("--simulations={}", simulations_path.display()))
        .arg("--stage=0")
        .arg(format!("--compiled={}", compiled_path.display()))
        .arg(format!("--next-state={}", next_state_path.display()))
        .arg(format!("--requests=ordinary={}", ord_req_dir.display()))
        .arg(format!("--requests=mismatch={}", mm_req_dir.display()))
        .arg(format!("--plots={}", plots_dir.display()));

    let out = cmd.output().expect("spawn ngspice_compile");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}: ngspice_compile failed ({:?}):\n{}",
        pdk.name(),
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );

    let mut requests: BTreeMap<String, BTreeMap<String, NgspiceSessionRequest>> = BTreeMap::new();
    for (set, req_dir, res_dir) in [
        ("ordinary", &ord_req_dir, &ord_res_dir),
        ("mismatch", &mm_req_dir, &mm_res_dir),
    ] {
        fs::create_dir_all(res_dir).expect("mkdir results");
        let mut by_session = BTreeMap::new();
        let mut entries: Vec<PathBuf> = fs::read_dir(req_dir)
            .expect("read requests dir")
            .map(|e| e.expect("dir entry").path())
            .collect();
        entries.sort();
        for req_path in entries {
            let session_name = req_path
                .file_stem()
                .expect("request filename stem")
                .to_string_lossy()
                .into_owned();
            let req = build_decode::decode::<NgspiceSessionRequest>(
                &fs::read(&req_path).expect("read request"),
            )
            .expect("decode NgspiceSessionRequest");
            let out_dir = res_dir.join(&session_name);
            fs::create_dir_all(&out_dir).expect("mkdir session result");
            let models = pdk.models_dir(set);
            let plots: Vec<String> = req
                .outputs
                .iter()
                .filter(|o| o.kind.as_known() == Some(ngspice_output::Kind::PLOT))
                .map(|o| format!("--plot={}", out_dir.join(&o.result).display()))
                .collect();
            let solve_out = Command::new(&kernel_bin)
                .arg(format!("--request={}", req_path.display()))
                .arg(format!(
                    "--output={}",
                    out_dir.join(spec_decode::results::SESSION).display()
                ))
                .args(&plots)
                .arg(format!("--model-root={}", models.display()))
                .arg("--timeout-s=120")
                .output()
                .expect("spawn kernel");
            assert!(
                solve_out.status.success(),
                "{} {set} {session_name}: kernel failed ({:?}):\n{}",
                pdk.name(),
                solve_out.status,
                String::from_utf8_lossy(&solve_out.stderr)
            );
            by_session.insert(session_name, req);
        }
        requests.insert(set.to_string(), by_session);
    }

    CompiledAndSolved {
        requests,
        compiled_path,
        simulations_path,
        results: vec![
            ("ordinary".to_string(), ord_res_dir),
            ("mismatch".to_string(), mm_res_dir),
        ],
    }
}

struct DecodedOp {
    voltages: BTreeMap<String, f64>,
    probes: BTreeMap<(Vec<String>, String), f64>,
}

fn decode_op(stages: &Stages, position: u32) -> DecodedOp {
    let simulated = stages.simulated(0, position).expect("simulated");
    let session = stages
        .session(simulated.member, false)
        .expect("read solved session");
    let lookup =
        Lookup::for_fixture(simulated.fixture, &simulated.simulation.probes).expect("lookup");
    let mut found = DecodedOp {
        voltages: BTreeMap::new(),
        probes: BTreeMap::new(),
    };
    let read_first = |plot: &Waveforms, series: &protocol::Series| -> f64 {
        let index = series.vector.expect("vector index") as usize;
        match plot.vector(index).expect("vector values") {
            Values::Real(series) => {
                let values = series.to_vec();
                assert_eq!(values.len(), 1, "op plot has 1 point");
                values[0]
            }
            Values::Complex { .. } => panic!("unexpected complex op plot"),
        }
    };
    decoded_reading(&simulated, &session, &lookup, |analysis, plot| {
        for v in &analysis.voltages {
            let val = read_first(plot, v.values.as_option().expect("voltage series"));
            found.voltages.insert(v.name.clone(), val);
        }
        for p in &analysis.probes {
            let val = read_first(plot, p.values.as_option().expect("probe series"));
            found.probes.insert((p.inside.clone(), p.net.clone()), val);
        }
        Ok(())
    })
    .expect("decoded_reading");
    found
}

fn count_of(record: &Record, name: &str) -> u64 {
    record
        .counts
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("record {} missing count {name}", record.name))
        .count
}

fn scales_of(record: &Record) -> Vec<f64> {
    record
        .values
        .iter()
        .find(|v| v.name == "scale")
        .map(|v| v.values.iter().filter_map(|q| q.value).collect())
        .unwrap_or_default()
}

/// Extracts every `ledare_mm_<n>` token referenced inside `.subckt <name> ... .ends`.
fn subckt_mm_params(deck: &str, subckt: &str) -> BTreeSet<String> {
    let header = format!(".subckt {subckt} ");
    let mut in_subckt = false;
    let mut params = BTreeSet::new();
    for line in deck.lines() {
        if line.starts_with(&header) {
            in_subckt = true;
            continue;
        }
        if in_subckt {
            if line.starts_with(".ends") {
                break;
            }
            for token in line.split_whitespace() {
                if let Some((_, rhs)) = token.split_once('=')
                    && let Some(start) = rhs.find("ledare_mm_")
                {
                    let tail = &rhs[start..];
                    let end = tail
                        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        .unwrap_or(tail.len());
                    params.insert(tail[..end].to_string());
                }
            }
        }
    }
    params
}

/// Verifies `driver(dut())` on an extracted inverter under Monte Carlo on both
/// `sky130A` and `gf180mcuD`: 5 distinct cloned subcircuits with disjoint draws,
/// clean operating-point join, and full stress read-back on `gf180mcuD`.
#[test]
fn driver_of_extracted_dut_monte_carlo_both_pdks() {
    for pdk in RealPdk::BOTH {
        let (inv_mod, inv_ann) = extracted_inverter(pdk, "inv_extracted", Some(1.0));
        let dut_pkg = Package {
            top: inv_mod.name.clone(),
            modules: vec![inv_mod.clone()],
            ..Default::default()
        };
        let driver_mod = testbench::driver(&dut_pkg, &inv_mod.name, None).expect("build driver");

        let tb = Module {
            name: "driver_dut_tb".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            ports: vec![port_def("gnd", port::Direction::INOUT, port::Role::GROUND)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "gnd".to_string(),
                    "in".to_string(),
                    "insource".to_string(),
                    "out".to_string(),
                    "vdd".to_string(),
                ],
                devices: vec![
                    vsource("VDD", "vdd", "gnd", pdk.vdd()),
                    vsource("VIN", "insource", "gnd", pdk.vdd() / 2.0),
                ],
                instances: vec![
                    Instance {
                        name: "XDRIVER".to_string(),
                        module: driver_mod.name.clone(),
                        connections: vec![
                            conn("a", "insource"),
                            conn("y", "in"),
                            conn("vdd", "vdd"),
                            conn("vss", "gnd"),
                        ],
                        ..Default::default()
                    },
                    Instance {
                        name: "DUT".to_string(),
                        module: inv_mod.name.clone(),
                        connections: vec![
                            conn("a", "in"),
                            conn("y", "out"),
                            conn("vdd", "vdd"),
                            conn("vss", "gnd"),
                        ],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };

        let fixture = Fixture {
            testbench: MessageField::some(Package {
                top: tb.name.clone(),
                modules: vec![inv_mod, driver_mod, tb],
                ..Default::default()
            }),
            annotated: vec![inv_ann],
            ..Default::default()
        };
        let op_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            probes: vec!["XDRIVER/n1".to_string()],
            ..Default::default()
        };
        let stage_sims = StageSimulations {
            fixtures: vec![fixture],
            simulations: vec![
                StageSimulation {
                    invocation: "nom/0/op/0".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(op_sim.clone()),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "mc/1/op/0".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(mc_condition(1, vec![1, 2])),
                    simulation: MessageField::some(op_sim.clone()),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "mc/2/op/0".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(mc_condition(2, vec![1, 2])),
                    simulation: MessageField::some(op_sim),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let tmp = fresh_temp_dir(&format!("driver_dut_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);

        // Verify the compiled Monte Carlo deck cloned all 5 placements of
        // `inv_extracted` with disjoint `ledare_mm_*` parameters.
        assert_eq!(solved.requests["mismatch"].len(), 1);
        let mm_req = solved.requests["mismatch"].values().next().expect("mm req");
        assert!(
            !mm_req.deck.contains(".subckt inv_extracted "),
            "{}: original inv_extracted subcircuit should be replaced by its clones",
            pdk.name()
        );
        let expected_clones = [
            "ledare_cards__inv_extracted__XDRIVER_X1",
            "ledare_cards__inv_extracted__XDRIVER_X2",
            "ledare_cards__inv_extracted__XDRIVER_X3",
            "ledare_cards__inv_extracted__XDRIVER_X4",
            "ledare_cards__inv_extracted__DUT",
        ];
        let mut all_mm = BTreeSet::new();
        for clone in expected_clones {
            let params = subckt_mm_params(&mm_req.deck, clone);
            assert_eq!(
                params.len(),
                2 * pdk.mosfet_mismatch_params(),
                "{}: {clone} expected {} mismatch params, got {params:?}",
                pdk.name(),
                2 * pdk.mosfet_mismatch_params()
            );
            for p in params {
                assert!(
                    all_mm.insert(p.clone()),
                    "{}: {clone} reused mismatch parameter {p}",
                    pdk.name()
                );
            }
        }
        assert_eq!(all_mm.len(), 5 * 2 * pdk.mosfet_mismatch_params());

        let stages = solved.stages();
        for pos in 0..3 {
            let op = decode_op(&stages, pos);
            assert!(op.voltages["out"].is_finite(), "{}: pos {pos}", pdk.name());
            assert!(
                op.probes[&(vec!["XDRIVER".to_string()], "n1".to_string())].is_finite(),
                "{}: pos {pos} probe XDRIVER.n1",
                pdk.name()
            );
        }

        // Verify stress read-back on gf180mcuD (10 MOSFETs = 5 copies * 2 FETs).
        let mc1 = stages.simulated(0, 1).expect("mc1");
        let mc1_session = stages.session(mc1.member, false).expect("mc1 session");
        assert_eq!(
            read_backs(mc1.member, &mc1_session).expect("read_backs"),
            Vec::<String>::new(),
            "{}: read_backs reported problems",
            pdk.name()
        );
        if pdk.has_stress_readback() {
            let rb = mm_req.read_back.as_option().expect("gf180mcuD read_back");
            assert_eq!((rb.mosfets, rb.fingers), (10, 10));
            assert_eq!(rb.scales, vec![1.0]);
            assert_eq!(mm_req.deck.matches("ledare_stress=1.0 ").count(), 10);

            let netlisted = mc1.member.netlisted.as_option().expect("netlisted record");
            assert_eq!(count_of(netlisted, "instances"), 10);
            assert_eq!(count_of(netlisted, "scaled"), 10);
            assert_eq!(scales_of(netlisted), vec![1.0]);

            for rec_name in ["read_back_1", "read_back_2"] {
                let rec = mc1_session
                    .record(rec_name)
                    .unwrap_or_else(|| panic!("missing {rec_name}"));
                assert!(rec.unread.is_empty(), "{rec_name}: unread {}", rec.unread);
                assert!(
                    rec.problems.is_empty(),
                    "{rec_name}: problems {:?}",
                    rec.problems
                );
                assert_eq!(count_of(rec, "instances"), 10);
                assert_eq!(count_of(rec, "fingers"), 10);
                assert_eq!(scales_of(rec), vec![1.0]);
            }
        } else {
            assert!(mm_req.read_back.as_option().is_none());
        }

        // Verify operating-point join on DUT cards under Monte Carlo.
        let snap = bench_view::op::snapshot(&mc1, &mc1_session, "DUT").expect("op snapshot");
        assert_eq!(snap.error, "", "{}: op snapshot error", pdk.name());
        assert!(
            snap.unjoined.is_empty(),
            "{}: unexpected unjoined devices {:?}",
            pdk.name(),
            snap.unjoined
        );
        let device_names: BTreeSet<&str> = snap.devices.iter().map(|d| d.part.as_str()).collect();
        assert_eq!(device_names, BTreeSet::from(["MN", "MP"]));
    }
}

/// Verifies two identical parallel placements of an extracted inverter on both
/// PDKs: nominal outputs match identically (`v(y1) == v(y2)`), while Monte
/// Carlo gives each placement its own independent draw (`v(y1) != v(y2)` and
/// distinct across seeds), and `gf180mcuD` passes stress read-back.
#[test]
fn parallel_extracted_copies_get_independent_draws_both_pdks() {
    for pdk in RealPdk::BOTH {
        let (inv_mod, inv_ann) = extracted_inverter(pdk, "inv_extracted", Some(0.5));
        let tb = Module {
            name: "twin_inv_tb".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            ports: vec![port_def("gnd", port::Direction::INOUT, port::Role::GROUND)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "gnd".to_string(),
                    "in".to_string(),
                    "vdd".to_string(),
                    "y1".to_string(),
                    "y2".to_string(),
                ],
                devices: vec![
                    vsource("VDD", "vdd", "gnd", pdk.vdd()),
                    vsource("VIN", "in", "gnd", pdk.vdd() / 2.0),
                ],
                instances: vec![
                    Instance {
                        name: "X1".to_string(),
                        module: inv_mod.name.clone(),
                        connections: vec![
                            conn("a", "in"),
                            conn("y", "y1"),
                            conn("vdd", "vdd"),
                            conn("vss", "gnd"),
                        ],
                        ..Default::default()
                    },
                    Instance {
                        name: "X2".to_string(),
                        module: inv_mod.name.clone(),
                        connections: vec![
                            conn("a", "in"),
                            conn("y", "y2"),
                            conn("vdd", "vdd"),
                            conn("vss", "gnd"),
                        ],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };

        let fixture = Fixture {
            testbench: MessageField::some(Package {
                top: tb.name.clone(),
                modules: vec![inv_mod, tb],
                ..Default::default()
            }),
            annotated: vec![inv_ann],
            ..Default::default()
        };
        let op_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            ..Default::default()
        };
        let stage_sims = StageSimulations {
            fixtures: vec![fixture],
            simulations: vec![
                StageSimulation {
                    invocation: "nom/0/op/0".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(op_sim.clone()),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "mc/1/op/0".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(mc_condition(1, vec![1, 2])),
                    simulation: MessageField::some(op_sim.clone()),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "mc/2/op/0".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(mc_condition(2, vec![1, 2])),
                    simulation: MessageField::some(op_sim),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let tmp = fresh_temp_dir(&format!("parallel_copies_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        let stages = solved.stages();

        let nom = decode_op(&stages, 0);
        let mc1 = decode_op(&stages, 1);
        let mc2 = decode_op(&stages, 2);

        // Nominal: identical copies with identical drive produce matching output.
        assert!(
            (nom.voltages["y1"] - nom.voltages["y2"]).abs() < 1e-12,
            "{}: nominal parallel copies should match within 1 pV: y1={}, y2={}",
            pdk.name(),
            nom.voltages["y1"],
            nom.voltages["y2"]
        );

        // Monte Carlo: independent per-copy mismatch spreads y1 apart from y2
        // by a genuine physical shift (well above solver noise) and varies by seed.
        assert!(
            (mc1.voltages["y1"] - mc1.voltages["y2"]).abs() > 1e-4,
            "{}: seed 1 copies did not get independent mismatch draws: y1={}, y2={}",
            pdk.name(),
            mc1.voltages["y1"],
            mc1.voltages["y2"]
        );
        assert!(
            (mc2.voltages["y1"] - mc2.voltages["y2"]).abs() > 1e-4,
            "{}: seed 2 copies did not get independent mismatch draws: y1={}, y2={}",
            pdk.name(),
            mc2.voltages["y1"],
            mc2.voltages["y2"]
        );
        assert_ne!(
            mc1.voltages["y1"].to_bits(),
            mc2.voltages["y1"].to_bits(),
            "{}: seed 1 and seed 2 should differ on X1",
            pdk.name()
        );
        assert_ne!(
            mc1.voltages["y2"].to_bits(),
            mc2.voltages["y2"].to_bits(),
            "{}: seed 1 and seed 2 should differ on X2",
            pdk.name()
        );

        if pdk.has_stress_readback() {
            let mm_req = solved.requests["mismatch"].values().next().expect("mm req");
            let rb = mm_req.read_back.as_option().expect("gf180mcuD read_back");
            assert_eq!((rb.mosfets, rb.fingers), (4, 4));
            assert_eq!(rb.scales, vec![0.5]);

            let sim1 = stages.simulated(0, 1).expect("sim1");
            let session1 = stages.session(sim1.member, false).expect("session1");
            assert_eq!(
                read_backs(sim1.member, &session1).expect("read_backs"),
                Vec::<String>::new()
            );
            for rec_name in ["read_back_1", "read_back_2"] {
                let rec = session1
                    .record(rec_name)
                    .unwrap_or_else(|| panic!("missing {rec_name}"));
                assert!(rec.unread.is_empty());
                assert!(rec.problems.is_empty(), "{rec_name}: {:?}", rec.problems);
                assert_eq!(count_of(rec, "instances"), 4);
                assert_eq!(count_of(rec, "fingers"), 4);
                assert_eq!(scales_of(rec), vec![0.5]);
            }
        }
    }
}

/// Verifies `driver(dut(), child = "X1")` shape on both PDKs: a schematic parent
/// `buffer` placing extracted `stage1` as `X1` and extracted `stage2` as `X2`,
/// driven by `XDRIVER` chaining 4 copies of `stage1`. `stage1` is placed 5 times
/// and cloned per placement; `stage2` is placed once and keeps its original name;
/// all 6 extracted placements get disjoint mismatch parameters; probes `DUT/mid`
/// and cloned-Cards internal net `DUT/X1/a_g` resolve; DUT operating-point
/// devices join cleanly; and `gf180mcuD` passes stress read-back (12 FETs).
#[test]
fn driver_of_extracted_child_stage_monte_carlo_both_pdks() {
    for pdk in RealPdk::BOTH {
        let (stage1_mod, stage1_ann) = extracted_inverter(pdk, "stage1_extracted", Some(1.0));
        let (stage2_mod, stage2_ann) = extracted_inverter(pdk, "stage2_extracted", Some(1.0));

        let buffer_mod = Module {
            name: "buffer_spliced".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: gate_ports(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "a".to_string(),
                    "mid".to_string(),
                    "vdd".to_string(),
                    "vss".to_string(),
                    "y".to_string(),
                ],
                instances: vec![
                    Instance {
                        name: "X1".to_string(),
                        module: stage1_mod.name.clone(),
                        connections: vec![
                            conn("a", "a"),
                            conn("y", "mid"),
                            conn("vdd", "vdd"),
                            conn("vss", "vss"),
                        ],
                        ..Default::default()
                    },
                    Instance {
                        name: "X2".to_string(),
                        module: stage2_mod.name.clone(),
                        connections: vec![
                            conn("a", "mid"),
                            conn("y", "y"),
                            conn("vdd", "vdd"),
                            conn("vss", "vss"),
                        ],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };

        let dut_pkg = Package {
            top: buffer_mod.name.clone(),
            modules: vec![stage1_mod.clone(), stage2_mod.clone(), buffer_mod.clone()],
            ..Default::default()
        };
        let gate = testbench::gate_module(&dut_pkg, "X1").expect("gate X1");
        assert_eq!(gate, "stage1_extracted");
        let driver_mod = testbench::driver(&dut_pkg, &gate, None).expect("build child driver");

        let tb = Module {
            name: "buffer_driver_tb".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            ports: vec![port_def("gnd", port::Direction::INOUT, port::Role::GROUND)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "gnd".to_string(),
                    "in".to_string(),
                    "insource".to_string(),
                    "out".to_string(),
                    "vdd".to_string(),
                ],
                devices: vec![
                    vsource("VDD", "vdd", "gnd", pdk.vdd()),
                    vsource("VIN", "insource", "gnd", pdk.vdd() / 2.0),
                ],
                instances: vec![
                    Instance {
                        name: "XDRIVER".to_string(),
                        module: driver_mod.name.clone(),
                        connections: vec![
                            conn("a", "insource"),
                            conn("y", "in"),
                            conn("vdd", "vdd"),
                            conn("vss", "gnd"),
                        ],
                        ..Default::default()
                    },
                    Instance {
                        name: "DUT".to_string(),
                        module: buffer_mod.name.clone(),
                        connections: vec![
                            conn("a", "in"),
                            conn("y", "out"),
                            conn("vdd", "vdd"),
                            conn("vss", "gnd"),
                        ],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };

        let fixture = Fixture {
            testbench: MessageField::some(Package {
                top: tb.name.clone(),
                modules: vec![stage1_mod, stage2_mod, buffer_mod, driver_mod, tb],
                ..Default::default()
            }),
            annotated: vec![stage1_ann, stage2_ann],
            ..Default::default()
        };
        let op_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            probes: vec!["DUT/mid".to_string(), "DUT/X1/a_g".to_string()],
            ..Default::default()
        };
        let stage_sims = StageSimulations {
            fixtures: vec![fixture],
            simulations: vec![StageSimulation {
                invocation: "mc/1/op/0".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(mc_condition(1, vec![1, 2])),
                simulation: MessageField::some(op_sim),
                ..Default::default()
            }],
            ..Default::default()
        };

        let tmp = fresh_temp_dir(&format!("child_driver_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        let mm_req = solved.requests["mismatch"].values().next().expect("mm req");

        // `stage1_extracted` was placed 5 times -> all 5 cloned; `stage2_extracted`
        // was placed once -> kept verbatim. Every extracted subcircuit receives
        // disjoint dealt `ledare_mm_*` parameters.
        assert!(!mm_req.deck.contains(".subckt stage1_extracted "));
        assert!(mm_req.deck.contains(".subckt stage2_extracted "));
        let expected_subckts = [
            "ledare_cards__stage1_extracted__XDRIVER_X1",
            "ledare_cards__stage1_extracted__XDRIVER_X2",
            "ledare_cards__stage1_extracted__XDRIVER_X3",
            "ledare_cards__stage1_extracted__XDRIVER_X4",
            "ledare_cards__stage1_extracted__DUT_X1",
            "stage2_extracted",
        ];
        let mut all_mm = BTreeSet::new();
        for subckt in expected_subckts {
            assert!(
                mm_req.deck.contains(&format!(".subckt {subckt} ")),
                "{}: missing subckt {subckt}",
                pdk.name()
            );
            let params = subckt_mm_params(&mm_req.deck, subckt);
            assert_eq!(
                params.len(),
                2 * pdk.mosfet_mismatch_params(),
                "{}: {subckt} expected {} mismatch params, got {params:?}",
                pdk.name(),
                2 * pdk.mosfet_mismatch_params()
            );
            for p in params {
                assert!(
                    all_mm.insert(p.clone()),
                    "{}: {subckt} reused mismatch parameter {p}",
                    pdk.name()
                );
            }
        }
        assert_eq!(all_mm.len(), 6 * 2 * pdk.mosfet_mismatch_params());

        let stages = solved.stages();
        let op = decode_op(&stages, 0);
        assert!(op.voltages["out"].is_finite());
        assert!(op.probes[&(vec!["DUT".to_string()], "mid".to_string())].is_finite());
        let v_x1_ag = op.probes[&(vec!["DUT".to_string(), "X1".to_string()], "a_g".to_string())];
        assert!(
            v_x1_ag.is_finite() && (v_x1_ag - op.voltages["in"]).abs() < 1e-6,
            "{}: probed internal Cards node DUT.X1.a_g={} did not match v(in)={}",
            pdk.name(),
            v_x1_ag,
            op.voltages["in"]
        );

        let sim = stages.simulated(0, 0).expect("sim");
        let session = stages.session(sim.member, false).expect("session");
        let snap = bench_view::op::snapshot(&sim, &session, "DUT").expect("op snapshot");
        assert_eq!(snap.error, "", "{}: op snapshot error", pdk.name());
        assert!(
            snap.unjoined.is_empty(),
            "{}: unexpected unjoined devices {:?}",
            pdk.name(),
            snap.unjoined
        );
        let device_names: BTreeSet<&str> = snap.devices.iter().map(|d| d.part.as_str()).collect();
        assert_eq!(
            device_names,
            BTreeSet::from(["X1/MN", "X1/MP", "X2/MN", "X2/MP"])
        );

        if pdk.has_stress_readback() {
            let rb = mm_req.read_back.as_option().expect("gf180mcuD read_back");
            assert_eq!((rb.mosfets, rb.fingers), (12, 12));
            assert_eq!(rb.scales, vec![1.0]);

            assert_eq!(
                read_backs(sim.member, &session).expect("read_backs"),
                Vec::<String>::new()
            );
            for rec_name in ["read_back_1", "read_back_2"] {
                let rec = session
                    .record(rec_name)
                    .unwrap_or_else(|| panic!("missing {rec_name}"));
                assert!(rec.unread.is_empty());
                assert!(rec.problems.is_empty(), "{rec_name}: {:?}", rec.problems);
                assert_eq!(count_of(rec, "instances"), 12);
                assert_eq!(count_of(rec, "fingers"), 12);
                assert_eq!(scales_of(rec), vec![1.0]);
            }
        }
    }
}

/// Verifies on pinned `sky130A` mismatch models that a multi-placed `Cards`
/// module named `sky130_fd_pr` instantiated as `nfet_01v8` (an allowlisted PDK
/// cell) and `nfet_01v8_lvt` (a PDK subcircuit loaded by `tt.spice` outside the
/// extracted-card allowlist) emits `ledare_cards__` clones that neither shadow
/// nor duplicate either loaded PDK subcircuit, and solves cleanly with
/// independent draws.
#[test]
fn cards_clone_avoids_loaded_pdk_model_subcircuits_sky130() {
    let pdk = RealPdk::Sky130A;
    let (inv_mod, inv_ann) = extracted_inverter(pdk, "sky130_fd_pr", None);
    let tb = Module {
        name: "pdk_prefix_cards_tb".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_def("gnd", port::Direction::INOUT, port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "gnd".to_string(),
                "in".to_string(),
                "vdd".to_string(),
                "y1".to_string(),
                "y2".to_string(),
            ],
            devices: vec![
                vsource("VDD", "vdd", "gnd", pdk.vdd()),
                vsource("VIN", "in", "gnd", pdk.vdd() / 2.0),
            ],
            instances: vec![
                Instance {
                    name: "nfet_01v8".to_string(),
                    module: inv_mod.name.clone(),
                    connections: vec![
                        conn("a", "in"),
                        conn("y", "y1"),
                        conn("vdd", "vdd"),
                        conn("vss", "gnd"),
                    ],
                    ..Default::default()
                },
                Instance {
                    name: "nfet_01v8_lvt".to_string(),
                    module: inv_mod.name.clone(),
                    connections: vec![
                        conn("a", "in"),
                        conn("y", "y2"),
                        conn("vdd", "vdd"),
                        conn("vss", "gnd"),
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let fixture = Fixture {
        testbench: MessageField::some(Package {
            top: tb.name.clone(),
            modules: vec![inv_mod, tb],
            ..Default::default()
        }),
        annotated: vec![inv_ann],
        ..Default::default()
    };
    let op_sim = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Op(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };
    let stage_sims = StageSimulations {
        fixtures: vec![fixture],
        simulations: vec![StageSimulation {
            invocation: "mc/1/op/0".to_string(),
            position: 0,
            fixture: 0,
            condition: MessageField::some(mc_condition(1, vec![1])),
            simulation: MessageField::some(op_sim),
            ..Default::default()
        }],
        ..Default::default()
    };

    let tmp = fresh_temp_dir("pdk_prefix_cards_sky130");
    let solved = compile_and_solve(pdk, &stage_sims, &tmp);
    let mm_req = solved.requests["mismatch"].values().next().expect("mm req");
    assert!(
        mm_req
            .deck
            .contains(".subckt ledare_cards__sky130_fd_pr__nfet_01v8 ")
    );
    assert!(
        mm_req
            .deck
            .contains(".subckt ledare_cards__sky130_fd_pr__nfet_01v8_lvt ")
    );
    assert!(!mm_req.deck.contains(".subckt sky130_fd_pr__nfet_01v8 "));
    assert!(!mm_req.deck.contains(".subckt sky130_fd_pr__nfet_01v8_lvt "));

    let stages = solved.stages();
    let op = decode_op(&stages, 0);
    assert!(op.voltages["y1"].is_finite() && op.voltages["y2"].is_finite());
    assert!(
        (op.voltages["y1"] - op.voltages["y2"]).abs() > 1e-4,
        "copies should receive independent mismatch draws: y1={}, y2={}",
        op.voltages["y1"],
        op.voltages["y2"]
    );
}

/// An extracted inverter whose NMOS `MN` is two fingers, `X0A` and `X0B`,
/// the second with its drain and source swapped by the extraction, as an
/// extraction swaps some fingers' (proposals/done/looks.md, step 15), its PMOS
/// `MP` one, `X1`, their gates on the gate wire's piece of `a`, `a.n1`; with
/// the places that name them and its schematic. Where `shared`, the
/// schematic's `MN` has its drain and source on one net.
fn swapped_inverter(pdk: RealPdk, shared: bool) -> (Module, Annotated) {
    let (mut module, mut annotated) = extracted_inverter(pdk, "inv_swapped", Some(1.0));
    let Some(module::Body::Cards(cards)) = &mut module.body else {
        unreachable!("a module of cards");
    };
    // The gate's wire a piece of `a`, as an extraction names one, which the
    // fingers' gates are on.
    for card in &mut cards.cards {
        let nets = match &mut card.element {
            Some(cards::card::Element::Device(device)) => &mut device.nets,
            Some(
                cards::card::Element::Resistor(ideal) | cards::card::Element::Capacitor(ideal),
            ) => &mut ideal.nets,
            None => continue,
        };
        for net in nets.iter_mut().filter(|net| *net == "a_g") {
            *net = "a.n1".to_string();
        }
    }
    let mut second = cards.cards[0].clone();
    second.name = "X0B".to_string();
    if let Some(cards::card::Element::Device(device)) = &mut second.element {
        device.nets = ["vss", "a.n1", "y", "vss"].map(String::from).to_vec();
    }
    cards.cards[0].name = "X0A".to_string();
    cards.cards.insert(1, second);
    let places = annotated.places.as_option_mut().expect("places");
    places.places[0].instance = "X0A".to_string();
    let mut place = places.places[0].clone();
    place.instance = "X0B".to_string();
    places.places.insert(1, place);
    let units = annotated.units.as_option_mut().expect("units");
    units.units[0].instance = "X0A".to_string();
    let mut unit = units.units[0].clone();
    unit.instance = "X0B".to_string();
    unit.index = 1;
    units.units.insert(1, unit);
    let schematic = annotated.schematic.as_option_mut().expect("a schematic");
    let Some(module::Body::Netlist(netlist)) = &mut schematic.modules[0].body else {
        unreachable!("a netlist");
    };
    let Some(device::Kind::Mosfet(mosfet)) = &mut netlist.devices[0].kind else {
        unreachable!("MN");
    };
    mosfet.fingers = 2;
    if shared {
        mosfet.s = mosfet.d.clone();
    }
    (module, annotated)
}

/// A testbench of `inverter` with its input at half its supply, where both
/// its MOSFETs conduct, and its stage's simulation of one operating point,
/// metering `meters`.
fn metered_inverter(
    pdk: RealPdk,
    inverter: (Module, Annotated),
    meters: &[&str],
) -> StageSimulations {
    let (module, annotated) = inverter;
    let tb = Module {
        name: "tb_swapped_0000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_def("gnd", port::Direction::INOUT, port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["a", "gnd", "vdd", "y"].map(String::from).to_vec(),
            devices: vec![
                vsource("VDD", "vdd", "gnd", pdk.vdd()),
                vsource("VIN", "a", "gnd", 0.5 * pdk.vdd()),
            ],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: module.name.clone(),
                connections: vec![
                    conn("a", "a"),
                    conn("y", "y"),
                    conn("vdd", "vdd"),
                    conn("vss", "gnd"),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    StageSimulations {
        fixtures: vec![Fixture {
            testbench: MessageField::some(Package {
                top: tb.name.clone(),
                modules: vec![tb, module],
                ..Default::default()
            }),
            annotated: vec![annotated],
            ..Default::default()
        }],
        simulations: vec![StageSimulation {
            invocation: "q/0/m/0".to_string(),
            position: 0,
            fixture: 0,
            condition: MessageField::some(nominal_condition()),
            simulation: MessageField::some(Simulation {
                analyses: vec![Analysis {
                    kind: Some(analysis::Kind::Op(Box::default())),
                    ..Default::default()
                }],
                meters: meters.iter().map(|path| path.to_string()).collect(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A look's meter after layout (proposals/done/looks.md, step 15) attributes
/// each finger's drain or source by the net of its channel pin, as the
/// extraction swaps some fingers' drain and source: on each PDK, the
/// extracted inverter whose NMOS's second finger is swapped, its input at
/// half its supply, compiled and solved on the pinned ngspice, meters the
/// NMOS's drain at two pins, one finger's drain and the other's source,
/// whose sum is the current into the drain, which the supply gives: the
/// supply's current, into its positive side, is the drain's less the
/// PMOS's body's and the gate's leakage. The NMOS's four terminals' currents
/// sum to zero.
#[test]
fn an_extracted_mosfets_swapped_fingers_are_metered_in_the_right_sign() {
    for pdk in RealPdk::BOTH {
        let terminals = ["DUT/MN.b", "DUT/MN.d", "DUT/MN.g", "DUT/MN.s"];
        let stage_sims = metered_inverter(pdk, swapped_inverter(pdk, false), &terminals);
        let tmp = fresh_temp_dir(&format!("swapped_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        let stages = solved.stages();
        let simulated = stages.simulated(0, 0).expect("simulated");
        let session = stages
            .session(simulated.member, false)
            .expect("read solved session");
        let labels = spec_decode::stages::Labels::of(&simulated).expect("labels");
        assert_eq!(
            labels.meter("DUT/MN.d").expect("a meter").len(),
            2,
            "{}",
            pdk.name()
        );
        let lookup = Lookup::for_fixture(simulated.fixture, &[]).expect("lookup");
        let mut currents: BTreeMap<String, f64> = BTreeMap::new();
        let mut supply = 0.0;
        decoded_reading(&simulated, &session, &lookup, |analysis, plot| {
            let value = |label: &str| -> f64 {
                let index = plot
                    .last(label)
                    .unwrap_or_else(|| panic!("no vector {label}"));
                match plot.vector(index).expect("vector values") {
                    Values::Real(series) => series.to_vec()[0],
                    Values::Complex { .. } => panic!("a complex operating point"),
                }
            };
            for terminal in &terminals {
                let sum: f64 = labels
                    .meter(terminal)
                    .expect("a meter")
                    .iter()
                    .map(|label| value(label))
                    .sum();
                currents.insert((*terminal).to_string(), sum);
            }
            let vdd = analysis
                .currents
                .iter()
                .find(|found| found.name == "VDD")
                .expect("VDD's current");
            let index = vdd
                .values
                .as_option()
                .expect("a series")
                .vector
                .expect("an index");
            supply = match plot.vector(index as usize).expect("vector values") {
                Values::Real(series) => series.to_vec()[0],
                Values::Complex { .. } => panic!("a complex operating point"),
            };
            Ok(())
        })
        .expect("decoded_reading");
        let drain = currents["DUT/MN.d"];
        let sum: f64 = currents.values().sum();
        eprintln!(
            "{}: the swapped NMOS's drain draws {drain:e} A, the supply gives {:e} A, and its terminals sum to {sum:e} A",
            pdk.name(),
            -supply
        );
        // The crowbar current, into the NMOS's drain, which the supply
        // gives: had the swap been ignored, each finger's drain would cancel
        // the other's.
        assert!(drain > 1e-6, "{}: {drain:e} A", pdk.name());
        assert!(
            (drain + supply).abs() <= 1e-6 * drain,
            "{}: the drain's {drain:e} A, the supply's {supply:e} A",
            pdk.name()
        );
        // The source gives it back, less the body's junction's leakage.
        assert!(
            (currents["DUT/MN.s"] + drain).abs() <= 1e-4 * drain,
            "{}: {currents:?}",
            pdk.name()
        );
        assert!(sum.abs() <= 1e-15, "{}: {sum:e} A", pdk.name());
        let _ = fs::remove_dir_all(&tmp);
    }
}

/// The compile program's refusal of `stage_sims`, its error stream, which
/// it exits 1 of.
fn compile_refused(pdk: RealPdk, stage_sims: &StageSimulations, root: &Path) -> String {
    let simulations_path = root.join("simulations_0.binpb");
    fs::write(&simulations_path, stage_sims.encode_to_vec()).expect("write simulations");
    let mut cmd = Command::new(rlocation("NGSPICE_COMPILE_BIN"));
    cmd.arg(format!("--descriptor={}", pdk.descriptor_path().display()))
        .arg(format!("--simulation={}", pdk.simulation_path().display()))
        .arg(format!(
            "--spice-card-format={}",
            pdk.card_format_path().display()
        ))
        .arg(format!(
            "--cell-devices={}",
            pdk.cell_devices_path().display()
        ))
        .arg(format!("--facts={}", pdk.facts_path().display()));
    for est in pdk.estimate_paths() {
        cmd.arg(format!("--estimate={}", est.display()));
    }
    cmd.arg(format!("--simulations={}", simulations_path.display()))
        .arg("--stage=0")
        .arg(format!(
            "--compiled={}",
            root.join("compiled_0.binpb").display()
        ))
        .arg(format!(
            "--next-state={}",
            root.join("compile_state_0.binpb").display()
        ))
        .arg(format!(
            "--requests=ordinary={}",
            root.join("ordinary_requests_0").display()
        ))
        .arg(format!(
            "--requests=mismatch={}",
            root.join("mismatch_requests_0").display()
        ))
        .arg(format!("--plots={}", root.join("plots_0").display()));
    let out = cmd.output().expect("spawn ngspice_compile");
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}: {:?}",
        pdk.name(),
        out.status
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// After layout the compile action fails of a meter that it can't
/// attribute, naming the path and the reason (proposals/done/looks.md, step 15):
/// of a device whose drain and source share a net, every finger's channel
/// pins are on it; and of a passive of which the block's pools key no card
/// (proposals/done/names_and_terminals.md, step 6).
#[test]
fn the_compile_action_refuses_a_meter_after_layout_that_it_cant_attribute() {
    let pdk = RealPdk::Gf180McuD;
    let tmp = fresh_temp_dir("refused_meters");
    let shared = metered_inverter(pdk, swapped_inverter(pdk, true), &["DUT/MN.d"]);
    let refused = compile_refused(pdk, &shared, &tmp);
    assert!(
        refused.contains(
            "q/0/m/0 simulation 0: terminal 'DUT/MN.d': MN's drain and source are both on y, so \
             that a finger's channel pin on it may be either, which the extraction doesn't say"
        ),
        "{refused}"
    );
    let (module, mut annotated) = swapped_inverter(pdk, false);
    let schematic = annotated.schematic.as_option_mut().expect("a schematic");
    let Some(module::Body::Netlist(netlist)) = &mut schematic.modules[0].body else {
        unreachable!("a netlist");
    };
    netlist.devices.push(Device {
        name: "RP".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(
            circuit_rust_proto::ledare::PdkResistor {
                a: "y".to_string(),
                b: "vss".to_string(),
                body: "vss".to_string(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let passive = metered_inverter(pdk, (module, annotated), &["DUT/RP.a"]);
    let refused = compile_refused(pdk, &passive, &tmp);
    assert!(
        refused.contains(
            "terminal 'DUT/RP.a': inv_swapped, a block extracted from its layout, keys no card \
             of RP (`Annotated.pools`)"
        ),
        "{refused}"
    );
    let _ = fs::remove_dir_all(&tmp);
}

/// A simulation's readings after layout (proposals/done/names_and_terminals.md,
/// step 5), of the extracted inverter whose NMOS's second finger is swapped,
/// its input at half its supply, compiled and solved on the pinned ngspice
/// and each PDK's models: the NMOS's drain is each finger's pin on its net,
/// one's drain and the other's source, both on the block's port `y`, the
/// testbench's net, each of weight 1/2, whose sum is `y`'s voltage; its gate
/// each finger's gate, on the gate wire's piece `a.n1`, a node of the
/// block's that the deck saves, at the input's voltage, as no current flows
/// in the gate; its source the block's ground, none, 0 V with each weight;
/// and the PMOS's gate its one finger's, `its finger`.
#[test]
fn an_extracted_mosfets_terminals_read_the_mean_of_their_fingers_nodes() {
    for pdk in RealPdk::BOTH {
        let mut stage_sims = metered_inverter(pdk, swapped_inverter(pdk, false), &[]);
        let readings: Vec<String> = ["DUT/MN.d", "DUT/MN.g", "DUT/MN.s", "DUT/MP.g"]
            .map(String::from)
            .to_vec();
        stage_sims.simulations[0]
            .simulation
            .as_option_mut()
            .expect("a simulation")
            .readings = readings.clone();
        let tmp = fresh_temp_dir(&format!("read_swapped_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        let stages = solved.stages();
        let simulated = stages.simulated(0, 0).expect("simulated");
        let bindings = simulated.bindings;
        assert_eq!(bindings.readings.len(), readings.len(), "{}", pdk.name());
        let terms = |at: usize| -> Vec<(Option<Vec<String>>, f64)> {
            bindings.readings[at]
                .terms
                .iter()
                .map(|term| {
                    (
                        term.node.as_option().map(|node| node.name.clone()),
                        term.weight,
                    )
                })
                .collect()
        };
        let named = |parts: &[&str]| Some(parts.iter().map(|part| part.to_string()).collect());
        assert_eq!(
            terms(0),
            vec![(named(&["y"]), 0.5), (named(&["y"]), 0.5)],
            "{}",
            pdk.name()
        );
        assert_eq!(
            terms(1),
            vec![
                (named(&["DUT", "a.n1"]), 0.5),
                (named(&["DUT", "a.n1"]), 0.5)
            ],
            "{}",
            pdk.name()
        );
        assert_eq!(terms(2), vec![(None, 0.5), (None, 0.5)], "{}", pdk.name());
        assert_eq!(
            terms(3),
            vec![(named(&["DUT", "a.n1"]), 1.0)],
            "{}",
            pdk.name()
        );
        let means: Vec<&str> = bindings
            .readings
            .iter()
            .map(|reading| reading.mean.as_str())
            .collect();
        assert_eq!(
            means,
            [
                "mean of 2 fingers",
                "mean of 2 fingers",
                "mean of 2 fingers",
                "its finger"
            ],
            "{}",
            pdk.name()
        );
        let session = stages
            .session(simulated.member, false)
            .expect("read solved session");
        let lookup = Lookup::for_fixture(simulated.fixture, &[]).expect("lookup");
        let mut read: Vec<f64> = Vec::new();
        let mut output = f64::NAN;
        decoded_reading(&simulated, &session, &lookup, |analysis, plot| {
            let value = |label: &str| -> f64 {
                let index = plot
                    .last(label)
                    .unwrap_or_else(|| panic!("no vector {label}"));
                match plot.vector(index).expect("vector values") {
                    Values::Real(series) => series.to_vec()[0],
                    Values::Complex { .. } => panic!("a complex operating point"),
                }
            };
            for reading in &bindings.readings {
                let mut sum = 0.0;
                for term in &reading.terms {
                    if let Some(node) = term.node.as_option() {
                        let label = sim_label::label("voltage", &node.path).expect("a label");
                        sum += term.weight * value(&label);
                    }
                }
                read.push(sum);
            }
            // The runner's decoder gives each reading as a probe of its
            // path's instances and part's pin, its terms each its node's
            // vector, none of the ground, with its weight.
            // Each probe's instances, its part's pin, and of each term
            // whether it names a vector, with its weight.
            type Decoded = (Vec<String>, String, Vec<(bool, f64)>);
            let decoded: Vec<Decoded> = analysis
                .probes
                .iter()
                .map(|probe| {
                    (
                        probe.inside.clone(),
                        probe.net.clone(),
                        probe
                            .terms
                            .iter()
                            .map(|term| (term.values.is_set(), term.weight))
                            .collect(),
                    )
                })
                .collect();
            let dut = vec!["DUT".to_string()];
            assert_eq!(
                decoded,
                vec![
                    (
                        dut.clone(),
                        "MN.d".to_string(),
                        vec![(true, 0.5), (true, 0.5)]
                    ),
                    (
                        dut.clone(),
                        "MN.g".to_string(),
                        vec![(true, 0.5), (true, 0.5)]
                    ),
                    (
                        dut.clone(),
                        "MN.s".to_string(),
                        vec![(false, 0.5), (false, 0.5)]
                    ),
                    (dut, "MP.g".to_string(), vec![(true, 1.0)]),
                ],
                "{}",
                pdk.name()
            );
            let y = analysis
                .voltages
                .iter()
                .find(|found| found.name == "y")
                .expect("y's voltage");
            let index = y
                .values
                .as_option()
                .expect("a series")
                .vector
                .expect("an index");
            output = match plot.vector(index as usize).expect("vector values") {
                Values::Real(series) => series.to_vec()[0],
                Values::Complex { .. } => panic!("a complex operating point"),
            };
            Ok(())
        })
        .expect("decoded_reading");
        eprintln!(
            "{}: the swapped NMOS's drain reads {:e} V, y is {output:e} V, its gate {:e} V",
            pdk.name(),
            read[0],
            read[1]
        );
        assert_eq!(read[0], output, "{}", pdk.name());
        assert!(
            (read[1] - 0.5 * pdk.vdd()).abs() <= 1e-9,
            "{}: {read:?}",
            pdk.name()
        );
        assert_eq!(read[1], read[3], "{}", pdk.name());
        assert_eq!(read[2], 0.0, "{}", pdk.name());
        let _ = fs::remove_dir_all(&tmp);
    }
}

/// A reading and a meter of one terminal after layout: the reading is
/// resolved on the fixture as it is written, before the meter's edit renames
/// the extracted block's copy and moves its records with it, and its nodes
/// are bound as the meter leaves them. On each PDK, the extracted inverter
/// whose NMOS's second finger is swapped, its input at half its supply, the
/// NMOS's gate metered and read, compiled and solved on the pinned ngspice:
/// each of the NMOS's gate fingers, on the gate wire's piece `a.n1` as the
/// fixture is written, is bound to its own node, the meter's negative side;
/// the PMOS's gate, on the same piece, to the testbench's net that the meter
/// carries the piece up to, its positive side; each at the input's voltage,
/// through the meters' 0 V; and the gate's meters carry no current at DC.
#[test]
fn a_reading_of_a_metered_terminal_binds_each_finger_at_its_meters_own_node() {
    for pdk in RealPdk::BOTH {
        let mut stage_sims = metered_inverter(pdk, swapped_inverter(pdk, false), &["DUT/MN.g"]);
        let readings: Vec<String> = ["DUT/MN.g", "DUT/MP.g"].map(String::from).to_vec();
        stage_sims.simulations[0]
            .simulation
            .as_option_mut()
            .expect("a simulation")
            .readings = readings.clone();
        let tmp = fresh_temp_dir(&format!("read_metered_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        let stages = solved.stages();
        let simulated = stages.simulated(0, 0).expect("simulated");
        let bindings = simulated.bindings;
        assert_eq!(bindings.readings.len(), readings.len(), "{}", pdk.name());
        // Each gate finger's node, `a.n1` inside DUT as the fixture spells
        // it, a node of the testbench's own: the metered NMOS's fingers each
        // at its own node, the meter's negative side, two apart, and the
        // PMOS's fingers at the net that the meter carries `a.n1` up to, its
        // positive side, which neither NMOS finger is bound to.
        let paths = |at: usize| -> Vec<Vec<String>> {
            (bindings.readings[at].terms.iter())
                .map(|term| {
                    let node = term.node.as_option().expect("a node");
                    assert_eq!(node.name, ["DUT", "a.n1"], "{}", pdk.name());
                    assert_eq!(node.path.len(), 1, "{}: {:?}", pdk.name(), node.path);
                    node.path.clone()
                })
                .collect()
        };
        let (nmos, pmos) = (paths(0), paths(1));
        assert_eq!(nmos.len(), 2, "{}: {nmos:?}", pdk.name());
        assert_ne!(nmos[0], nmos[1], "{}", pdk.name());
        assert!(!pmos.is_empty(), "{}", pdk.name());
        assert!(
            pmos.iter().all(|path| *path == pmos[0]),
            "{}: {pmos:?}",
            pdk.name()
        );
        assert!(
            !nmos.contains(&pmos[0]),
            "{}: {nmos:?} {pmos:?}",
            pdk.name()
        );
        let labels = spec_decode::stages::Labels::of(&simulated).expect("labels");
        let session = stages
            .session(simulated.member, false)
            .expect("read solved session");
        let lookup = Lookup::for_fixture(simulated.fixture, &[]).expect("lookup");
        let mut read: Vec<f64> = Vec::new();
        let mut gate = f64::NAN;
        decoded_reading(&simulated, &session, &lookup, |_, plot| {
            let value = |label: &str| -> f64 {
                let index = plot
                    .last(label)
                    .unwrap_or_else(|| panic!("no vector {label}"));
                match plot.vector(index).expect("vector values") {
                    Values::Real(series) => series.to_vec()[0],
                    Values::Complex { .. } => panic!("a complex operating point"),
                }
            };
            for reading in &bindings.readings {
                let mut sum = 0.0;
                for term in &reading.terms {
                    if let Some(node) = term.node.as_option() {
                        let label = sim_label::label("voltage", &node.path).expect("a label");
                        sum += term.weight * value(&label);
                    }
                }
                read.push(sum);
            }
            gate = labels
                .meter("DUT/MN.g")
                .expect("a meter")
                .iter()
                .map(|label| value(label))
                .sum();
            Ok(())
        })
        .expect("decoded_reading");
        eprintln!(
            "{}: the metered NMOS's gate reads {:e} V, the PMOS's {:e} V, and its meters carry {gate:e} A",
            pdk.name(),
            read[0],
            read[1]
        );
        assert!(
            (read[0] - 0.5 * pdk.vdd()).abs() <= 1e-9,
            "{}: {read:?}",
            pdk.name()
        );
        assert_eq!(read[0], read[1], "{}", pdk.name());
        assert!(gate.abs() <= 1e-12, "{}: {gate:e} A", pdk.name());
        let _ = fs::remove_dir_all(&tmp);
    }
}

/// The node of each term of the reading `path` of `stage_sims`' fixture, in
/// the terms' order, as `deck`, its compiled deck, joins it: each term's
/// occurrence by the reading's walk of the fixture as written, a card of an
/// extracted block and its pin, and in the deck that card's node at that
/// pin, carried up through the block's subcircuit's ports to the testbench's
/// net that `XDUT` joins it to, folded.
fn finger_nodes(stage_sims: &StageSimulations, path: &str, deck: &str) -> Vec<String> {
    let fixture = &stage_sims.fixtures[0];
    let testbench = fixture.testbench.as_option().expect("a testbench");
    let walked = sim_compile_reading::reading_with(
        testbench,
        |module| {
            (fixture.annotated.iter())
                .find(|own| own.module == module)
                .and_then(sim_compile_reading::Records::of)
        },
        path,
        |_| Ok(None),
    )
    .expect("the reading's walk");
    // The deck's lines, each continuation joined to the line before it.
    let mut lines: Vec<String> = Vec::new();
    for line in deck.lines() {
        match line.strip_prefix('+') {
            Some(rest) => lines.last_mut().expect("a line").push_str(rest),
            None => lines.push(line.to_string()),
        }
    }
    let words = |line: &str| -> Vec<String> {
        line.split_whitespace()
            .take_while(|word| !word.contains('='))
            .map(str::to_ascii_lowercase)
            .collect()
    };
    // `XDUT`'s nodes and subcircuit, at the top level.
    let dut = (lines.iter())
        .map(|line| words(line))
        .find(|found| found.first().map(String::as_str) == Some("xdut"))
        .expect("XDUT");
    let (subckt, joined) = dut[1..].split_last().expect("XDUT's subcircuit");
    let start = (lines.iter())
        .position(|line| words(line).get(..2) == Some(&[".subckt".to_string(), subckt.clone()]))
        .expect("the block's subcircuit");
    let ports: Vec<String> = words(&lines[start])[2..].to_vec();
    let body: Vec<Vec<String>> = (lines[start + 1..].iter())
        .take_while(|line| !line.to_ascii_lowercase().starts_with(".ends"))
        .map(|line| words(line))
        .collect();
    let written = (testbench.modules.iter())
        .find(|module| module.name == testbench.top)
        .and_then(|top| match &top.body {
            Some(module::Body::Netlist(netlist)) => {
                netlist.instances.iter().find(|found| found.name == "DUT")
            }
            _ => None,
        })
        .and_then(|dut| (testbench.modules.iter()).find(|module| module.name == dut.module))
        .expect("the block as written");
    let Some(module::Body::Cards(cards)) = &written.body else {
        panic!("a module of cards");
    };
    walked
        .terms
        .iter()
        .map(|term| {
            let occurrence = term.occurrence.as_ref().expect("a finger's pin");
            let sim_compile_reading::Unit::Card(at) = occurrence.unit else {
                panic!("a card");
            };
            let name = cards.cards[at].name.to_ascii_lowercase();
            let card = (body.iter())
                .find(|card| card.first() == Some(&name))
                .unwrap_or_else(|| panic!("no card {name}"));
            let node = &card[1 + occurrence.position];
            let port = (ports.iter())
                .position(|port| port == node)
                .unwrap_or_else(|| panic!("{node} is no port of {subckt}"));
            joined[port].clone()
        })
        .collect()
}

/// A reading of a terminal that a look's meter meters too, after layout, of
/// pins that were on the testbench's ground: the swapped inverter's NMOS's
/// source, on `vss`, which the testbench grounds, metered and read. The meter
/// moves each finger's source pin onto a node of its own, and the reading
/// binds each term at its own finger's, the node that the compiled deck's card
/// of that finger joins at its source (`finger_nodes`), of weight 1/2, two
/// apart, though the source's net had no vector; each reads 0 V through the
/// meter's 0 V. Compiled and solved on each PDK on the pinned ngspice.
#[test]
fn a_metered_source_that_was_on_the_ground_reads_its_fingers_meter_nodes() {
    for pdk in RealPdk::BOTH {
        let mut stage_sims = metered_inverter(pdk, swapped_inverter(pdk, false), &["DUT/MN.s"]);
        stage_sims.simulations[0]
            .simulation
            .as_option_mut()
            .expect("a simulation")
            .readings = vec!["DUT/MN.s".to_string()];
        let tmp = fresh_temp_dir(&format!("read_metered_ground_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        let stages = solved.stages();
        let simulated = stages.simulated(0, 0).expect("simulated");
        let bindings = simulated.bindings;
        let terms = &bindings.readings[0].terms;
        assert_eq!(terms.len(), 2, "{}", pdk.name());
        let paths: Vec<Vec<String>> = terms
            .iter()
            .map(|term| {
                assert_eq!(term.weight, 0.5, "{}", pdk.name());
                let node = term.node.as_option().expect("a meter's node");
                assert_eq!(node.path.len(), 1, "{}: {:?}", pdk.name(), node.path);
                assert_eq!(node.name, node.path, "{}", pdk.name());
                node.path.clone()
            })
            .collect();
        assert_ne!(paths[0], paths[1], "{}", pdk.name());
        // Each term is its own finger's: the node that the compiled deck's
        // card of the finger that the term reads, by the reading's walk,
        // joins at its source, carried up to the testbench, its meter's
        // negative side, so that two fingers' bindings swapped fail.
        let deck = &(solved.requests["ordinary"].values().next())
            .expect("a request")
            .deck;
        let fingers = finger_nodes(&stage_sims, "DUT/MN.s", deck);
        assert_eq!(fingers.len(), 2, "{}: {fingers:?}", pdk.name());
        for (path, own) in paths.iter().zip(&fingers) {
            assert_eq!(
                path[0].to_ascii_lowercase(),
                *own,
                "{}: {paths:?} {fingers:?}",
                pdk.name()
            );
        }
        let session = stages
            .session(simulated.member, false)
            .expect("read solved session");
        let lookup = Lookup::for_fixture(simulated.fixture, &[]).expect("lookup");
        let mut read: Vec<f64> = Vec::new();
        decoded_reading(&simulated, &session, &lookup, |_, plot| {
            for path in &paths {
                let label = sim_label::label("voltage", path).expect("a label");
                let index = plot
                    .last(&label)
                    .unwrap_or_else(|| panic!("{}: no vector {label}", pdk.name()));
                read.push(match plot.vector(index).expect("vector values") {
                    Values::Real(series) => series.to_vec()[0],
                    Values::Complex { .. } => panic!("a complex operating point"),
                });
            }
            Ok(())
        })
        .expect("decoded_reading");
        assert_eq!(read.len(), 2, "{}", pdk.name());
        assert!(
            read.iter().all(|value| value.abs() <= 1e-9),
            "{}: {read:?}",
            pdk.name()
        );
        let _ = fs::remove_dir_all(&tmp);
    }
}
