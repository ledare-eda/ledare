// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end acceptance tests for step 6 of
//! `docs/proposals/done/pdk_packages.md`, running the ngspice simulator's two
//! programs (`ngspice_compile` and `kernel`, on pinned `//third_party/ngspice`
//! and real PDK models) through the runner's index/decoder
//! (`spec_decode::stages`), the spec report (`spec_runner::report`), and the
//! spec view (`bench_view::op`, `bench_view::curves`):
//!
//! - Case 5: D1/DD1 pair (schematic diode `D1` vs external SPICE card `DD1` on
//!   gf180mcuD), from compile and solve through the index, the view's join to
//!   its schematic device, and a declined estimate (`estimated_resistor_mismatch`)
//!   reported of the schematic child's test alone.
//! - Case 6: a card that a neighbour's letter decides (`DD1` instance holding
//!   net `mid` beside diode `D1`) on both gf180mcuD (`v(DUT/XDD1/mid)`) and
//!   sky130A (`v(DUT/DD1/mid)`), through compile, solve, the runner's probe,
//!   net and source columns, and the view's join of the instance and the diode.
//! - Case 11: a real compiled and solved mismatch condition (`mismatch: true`
//!   in the `mismatch` model set, with a real multi-point transient plot on
//!   disk) skipped at the view's selection step for curves and operating
//!   points, beside an ordinary simulation in the same pool.
//! - A look's save (proposals/done/looks.md, step 9): a transient whose look
//!   saves a net that its type doesn't probe, another session, gives the
//!   type the results of the transient without it, to the bit, on both
//!   PDKs.
//! - A look's meters (proposals/done/looks.md, step 15): a MOSFET's, a PDK
//!   resistor's and a PDK capacitor's terminals' currents, each the sum of
//!   its meters' as the index binds them, sum to zero in a transient, an AC
//!   and a DC analysis on both PDKs, and so do the currents at a net that
//!   joins meters alone; and a metered deck's noise analysis solves, its
//!   plots holding no meter, its operating point's each.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bench_view::curves::{Call, Pool};
use buffa::{EnumValue, Inline, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use circuit_rust_proto::ledare::{
    Cards, Connection, Device, IdealCapacitor, IdealResistor, Instance, Module, Mosfet, Netlist,
    Package, PdkCapacitor, PdkDiode, PdkResistor, Polarity, Port, Pulse, SourceValue,
    VoltageSource, cards, device, module, port, source_value,
};
use compile_rust_proto::ledare::sim::{
    Ac, Analysis, Annotated, Condition, Dc, Fixture, Noise, Place, Places, Simulation, Tran,
    analysis, tran,
};
use index_rust_proto::ledare::sim::Compiled;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, Simulated as Placed};
use quantity_rust_proto::ledare::Quantity;
use request_rust_proto::ledare::toolbox::ngspice::{
    SessionRequest as NgspiceSessionRequest, output as ngspice_output,
};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations, TakenEstimate};
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use spec_decode::lookup::Lookup;
use spec_decode::stages::{Stages, decoded_reading};
use spec_format::model::{Bench, Spec, Test};
use spec_report_rust_proto::ledare::{ChosenMismatch, SpecReport};
use spec_runner::BlockUnderTest;
use spec_runner::figures::Extracted;
use spec_runner::protocol;
use spec_runner::report::{Check, Shard, report};
use spec_runner::scope::Messages;
use waveforms_read::{Values, Waveforms};

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn fresh_temp_dir(label: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = base.join(format!(
        "acceptance_e2e_test_{label}_{}_{seq}",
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

#[derive(Clone, Copy)]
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

    fn diode_cell(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130_fd_pr__diode_pw2nd_05v5",
            RealPdk::Gf180McuD => "diode_nd2ps_03v3",
        }
    }

    fn resistor_cell(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130_fd_pr__res_high_po_0p35",
            RealPdk::Gf180McuD => "ppolyf_u_1k",
        }
    }

    fn nmos_cell(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130_fd_pr__nfet_01v8",
            RealPdk::Gf180McuD => "nfet_03v3",
        }
    }

    fn capacitor_cell(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130_fd_pr__cap_mim_m3_1",
            RealPdk::Gf180McuD => "cap_mim_2f0fF",
        }
    }

    fn vdd(self) -> f64 {
        match self {
            RealPdk::Sky130A => 1.8,
            RealPdk::Gf180McuD => 3.3,
        }
    }

    fn resistor_width_nm(self) -> i64 {
        match self {
            RealPdk::Sky130A => 350,
            RealPdk::Gf180McuD => 1000,
        }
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
            (RealPdk::Gf180McuD, "ordinary") => rlocation("GF180MCUD_MODELS"),
            (RealPdk::Gf180McuD, "mismatch") => rlocation("GF180MCUD_MISMATCH_MODELS"),
            (pdk, set) => panic!(
                "no models directory configured for {} set {set}",
                pdk.name()
            ),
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

fn process_mc_condition(sample: u32, session_seeds: Vec<u32>) -> Condition {
    Condition {
        sample,
        mismatch: false,
        process: true,
        session_seeds,
        ..nominal_condition()
    }
}

fn port_inout(name: &str, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::Known(port::Direction::INOUT),
        role: EnumValue::Known(role),
        ..Default::default()
    }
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

fn ideal_res(name: &str, a: &str, b: &str, ohms: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::IdealResistor(Box::new(IdealResistor {
            a: a.to_string(),
            b: b.to_string(),
            ohms,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn pdk_diode_dev(name: &str, anode: &str, cathode: &str, cell: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            a: anode.to_string(),
            c: cathode.to_string(),
            device_class: "diode".to_string(),
            cell: cell.to_string(),
            width_nm: 1000,
            length_nm: 1000,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn pdk_resistor_dev(name: &str, a: &str, b: &str, body: &str, cell: &str, width_nm: i64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: body.to_string(),
            device_class: "poly_high".to_string(),
            cell: cell.to_string(),
            width_nm,
            length_nm: 2000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

struct CompiledAndSolved {
    compiled: Compiled,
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

    fn pool(&self, invocations: &[(&str, Vec<u32>)]) -> Pool {
        let plan = Preparation {
            invocations: invocations
                .iter()
                .map(|(id, positions)| PreparedInvocation {
                    id: (*id).to_string(),
                    stages: 1,
                    history: vec![Placed {
                        stage: 0,
                        simulations: positions.clone(),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        Pool {
            plan: plan.encode_to_vec(),
            compiled: vec![self.compiled_path.clone()],
            simulations: vec![self.simulations_path.clone()],
            results: self.results.clone(),
            compile_inputs: Vec::new(),
        }
    }

    fn session_dir(&self, set: &str, session: &str) -> PathBuf {
        self.results
            .iter()
            .find(|(s, _)| s == set)
            .unwrap_or_else(|| panic!("missing results dir for set {set}"))
            .1
            .join(session)
    }
}

/// Runs the PDK simulator's compile program (`ngspice_compile`) on `stage_sims`
/// without solving, returning the decoded `Compiled` index and session requests.
fn compile_only(
    pdk: RealPdk,
    stage_sims: &StageSimulations,
    root: &Path,
) -> (
    Compiled,
    BTreeMap<String, BTreeMap<String, NgspiceSessionRequest>>,
) {
    let ngspice_compile_bin = rlocation("NGSPICE_COMPILE_BIN");

    let simulations_path = root.join("simulations_0.binpb");
    let compiled_path = root.join("compiled_0.binpb");
    let next_state_path = root.join("compile_state_0.binpb");
    let ord_req_dir = root.join("ordinary_requests_0");
    let mm_req_dir = root.join("mismatch_requests_0");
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

    let compiled =
        build_decode::decode::<Compiled>(&fs::read(&compiled_path).expect("read compiled_0.binpb"))
            .expect("decode Compiled");

    let mut requests: BTreeMap<String, BTreeMap<String, NgspiceSessionRequest>> = BTreeMap::new();
    for (set, req_dir) in [("ordinary", &ord_req_dir), ("mismatch", &mm_req_dir)] {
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
            let req_bytes = fs::read(&req_path).expect("read request");
            let req = build_decode::decode::<NgspiceSessionRequest>(&req_bytes)
                .expect("decode NgspiceSessionRequest");
            by_session.insert(session_name, req);
        }
        requests.insert(set.to_string(), by_session);
    }

    (compiled, requests)
}

/// Runs the PDK simulator's compile program (`ngspice_compile`) on `stage_sims`
/// and then runs its solve program (`kernel`, on pinned `//third_party/ngspice`
/// and `pdk`'s real models) on every session request emitted in either set.
fn compile_and_solve(
    pdk: RealPdk,
    stage_sims: &StageSimulations,
    root: &Path,
) -> CompiledAndSolved {
    let kernel_bin = rlocation("KERNEL_BIN");
    let (compiled, requests) = compile_only(pdk, stage_sims, root);

    let simulations_path = root.join("simulations_0.binpb");
    let compiled_path = root.join("compiled_0.binpb");
    let ord_req_dir = root.join("ordinary_requests_0");
    let mm_req_dir = root.join("mismatch_requests_0");
    let ord_res_dir = root.join("ordinary_results_0");
    let mm_res_dir = root.join("mismatch_results_0");
    fs::create_dir_all(&ord_res_dir).expect("mkdir ord results");
    fs::create_dir_all(&mm_res_dir).expect("mkdir mm results");

    for (set, req_dir, res_dir) in [
        ("ordinary", &ord_req_dir, &ord_res_dir),
        ("mismatch", &mm_req_dir, &mm_res_dir),
    ] {
        for (session_name, req) in &requests[set] {
            let req_path = req_dir.join(format!("{session_name}.binpb"));
            let out_dir = res_dir.join(session_name);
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
        }
    }

    CompiledAndSolved {
        compiled,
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
    currents: BTreeMap<String, f64>,
    probes: BTreeMap<(Vec<String>, String), f64>,
}

/// Decodes simulation `position` of stage 0 through `Stages` and the runner's
/// `Lookup` + `decoded_reading`, returning the first value of each net voltage,
/// source current, and probe voltage from the solved Arrow v3 plot.
fn decode_op(stages: &Stages, position: u32) -> DecodedOp {
    let simulated = stages.simulated(0, position).expect("simulated");
    let session = stages
        .session(simulated.member, false)
        .expect("read solved session");
    let lookup =
        Lookup::for_fixture(simulated.fixture, &simulated.simulation.probes).expect("lookup");
    let mut found = DecodedOp {
        voltages: BTreeMap::new(),
        currents: BTreeMap::new(),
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
        for c in &analysis.currents {
            let val = read_first(plot, c.values.as_option().expect("current series"));
            found.currents.insert(c.name.clone(), val);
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

fn call(test: &str, condition: u32, measure: &str) -> Call {
    Call {
        test: test.to_string(),
        condition,
        measure: measure.to_string(),
        index: condition,
    }
}

/// Builds a minimal in-memory `DescriptorPool` with an empty message so
/// `spec_runner::report::report` can run without external descriptor files.
fn empty_descriptor_pool() -> Arc<DescriptorPool> {
    let fds = FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("acceptance_e2e_empty.proto".to_string()),
            package: Some("acceptance_e2e".to_string()),
            syntax: Some("proto3".to_string()),
            message_type: vec![DescriptorProto {
                name: Some("Empty".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    Arc::new(DescriptorPool::new(fds).expect("empty DescriptorPool"))
}

// ---------------------------------------------------------------------------
// Case 5: D1/DD1 pair (schematic D1 vs external SPICE DD1) end to end
// ---------------------------------------------------------------------------

/// Step 6 gate case 5: a child given as a schematic with diode `D1` (and a
/// `ppolyf_u_1k` resistor `R1`, a unit of `estimated_resistor_mismatch`) and as
/// external SPICE (`Cards`) with cards `DD1` and `XR1` on gf180mcuD:
///
/// - Both diodes keep Ledare card identity `["DUT", "D1"]` (two members due to
///   `.ends diode_blk` vs `.ends`, the accepted 6.3 departure, plus `m=1` on
///   the schematic resistor card, which `Cards` omits because `ppolyf_u_1k`
///   cards take only `r_length` and `r_width`); each simulation's `Located`
///   entry resolves to its own fixture's compiled member key and session digest;
/// - Through compile (`ngspice_compile`), solve (`kernel` on pinned ngspice and
///   real gf180mcuD models), and the stage index (`Stages`), each simulation
///   reads its own net, source, and probe values by its own names;
/// - `bench_view::op::read` joins both fixtures' `["DUT", "D1"]` to schematic
///   device `"D1"` (and `"R1"`), with identical diode current and nothing
///   unjoined;
/// - Under Monte Carlo with `estimated_resistor_mismatch` declined, the
///   schematic child's simulation records `"estimated_resistor_mismatch"` in
///   `Located.estimates` (writing no `ledare_mm_` draw into the deck), the
///   external SPICE child's simulation records none, and
///   `spec_runner::report::report` names the declined estimate of the schematic
///   child's test alone.
#[test]
fn gate_case_5_d1_and_dd1_end_to_end_solve_view_and_declined_estimate_report() {
    let pdk = RealPdk::Gf180McuD;
    let diode_cell = pdk.diode_cell();
    let res_cell = pdk.resistor_cell();

    let diode_ports = vec![
        port_inout("inp", port::Role::SIGNAL),
        port_inout("vss", port::Role::GROUND),
    ];

    // Fixture 1: schematic Netlist child `diode_blk` with diode `D1` and
    // resistor `R1` (a unit of `estimated_resistor_mismatch`) joined at `mid`.
    let schem_blk = Module {
        name: "diode_blk".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: diode_ports.clone(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["inp".to_string(), "mid".to_string(), "vss".to_string()],
            devices: vec![
                pdk_resistor_dev("R1", "inp", "mid", "vss", res_cell, pdk.resistor_width_nm()),
                pdk_diode_dev("D1", "vss", "mid", diode_cell),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    // Fixture 2: external SPICE (`Cards`) child `diode_blk` with the matching
    // cards `XR1` and `DD1`, annotated with places mapping its cards to their
    // schematic devices and its source schematic for internal net `mid`, and
    // carrying no `units` of its own.
    let cards_blk = Module {
        name: "diode_blk".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: diode_ports,
        body: Some(module::Body::Cards(Box::new(Cards {
            cards: vec![
                cards::Card {
                    name: "XR1".to_string(),
                    element: Some(cards::card::Element::Device(Box::new(cards::Device {
                        cell: res_cell.to_string(),
                        nets: vec!["inp".to_string(), "mid".to_string(), "vss".to_string()],
                        parameters: vec![
                            cards::Parameter {
                                name: "r_width".to_string(),
                                value: "1u".to_string(),
                                ..Default::default()
                            },
                            cards::Parameter {
                                name: "r_length".to_string(),
                                value: "2u".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                cards::Card {
                    name: "DD1".to_string(),
                    element: Some(cards::card::Element::Device(Box::new(cards::Device {
                        cell: diode_cell.to_string(),
                        nets: vec!["vss".to_string(), "mid".to_string()],
                        parameters: vec![
                            cards::Parameter {
                                name: "area".to_string(),
                                value: "1p".to_string(),
                                ..Default::default()
                            },
                            cards::Parameter {
                                name: "pj".to_string(),
                                value: "4u".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let make_tb = |blk: Module, annotated: Vec<Annotated>| Fixture {
        testbench: MessageField::some(Package {
            top: "bench_d1_000000".to_string(),
            modules: vec![
                blk,
                Module {
                    name: "bench_d1_000000".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: vec![port_inout("gnd", port::Role::GROUND)],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["gnd".to_string(), "inp".to_string()],
                        // -0.8 V forward-biases `diode_nd2ps_03v3` (anode at
                        // `vss` = 0 V, cathode at `mid`) through `R1`, giving
                        // clear non-zero node voltage and diode current.
                        devices: vec![vsource("VIN", "inp", "gnd", -0.8)],
                        instances: vec![Instance {
                            name: "DUT".to_string(),
                            module: "diode_blk".to_string(),
                            connections: vec![conn("inp", "inp"), conn("vss", "gnd")],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        annotated,
        ..Default::default()
    };

    let fix_schem = make_tb(schem_blk.clone(), Vec::new());
    let fix_cards = make_tb(
        cards_blk,
        vec![Annotated {
            module: "diode_blk".to_string(),
            places: MessageField::some(Places {
                places: vec![
                    Place {
                        device: "D1".to_string(),
                        polarity: "nmos".to_string(),
                        x: qty(0.0, "um"),
                        y: qty(0.0, "um"),
                        instance: "DD1".to_string(),
                        ..Default::default()
                    },
                    Place {
                        device: "R1".to_string(),
                        polarity: "nmos".to_string(),
                        x: qty(1.0, "um"),
                        y: qty(0.0, "um"),
                        instance: "XR1".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            schematic: MessageField::some(Package {
                top: "diode_blk".to_string(),
                modules: vec![schem_blk],
                ..Default::default()
            }),
            ..Default::default()
        }],
    );

    let op_sim = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Op(Box::default())),
            ..Default::default()
        }],
        probes: vec!["DUT/mid".to_string()],
        ..Default::default()
    };

    // -----------------------------------------------------------------------
    // Part A: Nominal compile -> solve -> index/decode -> view join
    // -----------------------------------------------------------------------
    let nominal_stage = StageSimulations {
        fixtures: vec![fix_schem.clone(), fix_cards.clone()],
        simulations: vec![
            StageSimulation {
                invocation: "from_schem/0/m/0".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(op_sim.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "from_cards/0/m/0".to_string(),
                position: 0,
                fixture: 1,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(op_sim.clone()),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let tmp_nom = fresh_temp_dir("case5_nominal");
    let solved_nom = compile_and_solve(pdk, &nominal_stage, &tmp_nom);

    // Compile each fixture alone to pin its own member key, session digest,
    // and lowered deck: in the two-fixture stage, each simulation's `Located`
    // entry must resolve to its OWN fixture's compiled member (never sharing
    // or redirecting to the other fixture's member).
    let alone_stage =
        |fix: Fixture, inv: &str, cond: Condition, est: Vec<TakenEstimate>, sim_est: Vec<u32>| {
            StageSimulations {
                fixtures: vec![fix],
                estimates: est,
                simulations: vec![StageSimulation {
                    invocation: inv.to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(cond),
                    simulation: MessageField::some(op_sim.clone()),
                    estimates: sim_est,
                    ..Default::default()
                }],
                ..Default::default()
            }
        };
    let (schem_alone_c, schem_alone_reqs) = compile_only(
        pdk,
        &alone_stage(
            fix_schem.clone(),
            "from_schem/0/m/0",
            nominal_condition(),
            Vec::new(),
            Vec::new(),
        ),
        &fresh_temp_dir("case5_nom_schem_alone"),
    );
    let (cards_alone_c, cards_alone_reqs) = compile_only(
        pdk,
        &alone_stage(
            fix_cards.clone(),
            "from_cards/0/m/0",
            nominal_condition(),
            Vec::new(),
            Vec::new(),
        ),
        &fresh_temp_dir("case5_nom_cards_alone"),
    );
    let schem_nom_member = &schem_alone_c.members[0];
    let cards_nom_member = &cards_alone_c.members[0];
    assert_ne!(schem_nom_member.key, cards_nom_member.key);
    assert_ne!(schem_nom_member.session, cards_nom_member.session);
    // The two lowered decks differ only in the testbench-hash comment lines,
    // `m=1` on the schematic resistor card (`Cards` rejects `m` on
    // `ppolyf_u_1k`, which takes only `r_length` and `r_width`), and the
    // accepted 6.3 `.ends diode_blk` vs bare `.ends` trailer.
    let schem_nom_deck = &schem_alone_reqs["ordinary"][&schem_nom_member.session].deck;
    let cards_nom_deck = &cards_alone_reqs["ordinary"][&cards_nom_member.session].deck;
    assert!(schem_nom_deck.contains(".ends diode_blk\n"));
    assert!(!cards_nom_deck.contains(".ends diode_blk\n"));
    assert!(schem_nom_deck.contains("r_length=2u m=1\n"));
    assert!(!cards_nom_deck.contains("m=1"));
    let non_comment_lines = |deck: &str| -> String {
        deck.lines()
            .filter(|line| !line.starts_with('*'))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        non_comment_lines(
            &schem_nom_deck
                .replace("r_length=2u m=1\n", "r_length=2u\n")
                .replace(".ends diode_blk\n", ".ends\n")
        ),
        non_comment_lines(cards_nom_deck),
        "schematic and external SPICE decks must differ only by comments, `m=1` on XR1, and `.ends diode_blk` vs `.ends`"
    );

    // Two members (`.ends diode_blk` vs bare `.ends`, plus `m=1` on the
    // schematic resistor card), each simulation pointing at its own fixture's
    // compiled member, both holding the identical Ledare card identity
    // `["DUT", "D1"]` in both compiled requests and solved `session.binpb`
    // device listings, and both binding `["DUT", "D1"] -> ["DUT", "D1"]`.
    assert_eq!(solved_nom.compiled.members.len(), 2);
    assert_eq!(solved_nom.requests["ordinary"].len(), 2);
    assert_ne!(
        solved_nom.compiled.simulations[0].member, solved_nom.compiled.simulations[1].member,
        "schematic and external SPICE simulations must not share a member index"
    );
    for (pos, expected_member) in [(0u32, schem_nom_member), (1u32, cards_nom_member)] {
        let loc = &solved_nom.compiled.simulations[pos as usize];
        let got_member = &solved_nom.compiled.members[loc.member as usize];
        assert_eq!(got_member.key, expected_member.key, "pos={pos} member key");
        assert_eq!(
            got_member.session, expected_member.session,
            "pos={pos} session digest"
        );
    }
    for req in solved_nom.requests["ordinary"].values() {
        let diode = req
            .devices
            .iter()
            .find(|d| d.device_class == "diode")
            .expect("listed diode");
        assert_eq!(diode.ngspice, "d.xdut.dd1");
        assert_eq!(diode.card, vec!["DUT", "D1"]);
    }
    let stages_nom = solved_nom.stages();
    for (pos, expected_session) in [
        (0u32, schem_nom_member.session.as_str()),
        (1u32, cards_nom_member.session.as_str()),
    ] {
        let sim = stages_nom.simulated(0, pos).expect("simulated");
        assert!(
            sim.bindings
                .parts
                .iter()
                .any(|p| p.name == ["DUT", "D1"] && p.path == ["DUT", "D1"]),
            "pos={pos}: missing [DUT, D1] part binding in {:?}",
            sim.bindings.parts
        );
        let session = stages_nom.session(sim.member, false).expect("session");
        assert_eq!(session.name(), expected_session, "pos={pos} solved session");
        let listing_name = &sim.located.outputs.as_option().expect("outputs").devices;
        let listing = session.devices(listing_name).expect("solved devices");
        assert!(listing.solved, "pos={pos}: listing solved");
        let diode = listing
            .devices
            .iter()
            .find(|d| d.device_class == "diode")
            .expect("solved diode device");
        assert_eq!(diode.card, vec!["DUT", "D1"], "pos={pos}");
    }

    // Both simulations read their own values by their own names through solve
    // and the stage index, and agree bit for bit.
    let dec_schem = decode_op(&stages_nom, 0);
    let dec_cards = decode_op(&stages_nom, 1);
    let v_inp_s = dec_schem.voltages["inp"];
    let v_inp_c = dec_cards.voltages["inp"];
    let i_vin_s = dec_schem.currents["VIN"];
    let i_vin_c = dec_cards.currents["VIN"];
    let v_mid_s = dec_schem.probes[&(vec!["DUT".to_string()], "mid".to_string())];
    let v_mid_c = dec_cards.probes[&(vec!["DUT".to_string()], "mid".to_string())];
    assert!((v_inp_s - (-0.8)).abs() < 1e-6, "v(inp)={v_inp_s}");
    assert!(
        v_mid_s > -0.8 && v_mid_s < 0.0,
        "forward-biased mid voltage {v_mid_s}"
    );
    assert!(i_vin_s.abs() > 1e-6, "non-zero forward current {i_vin_s}");
    assert_eq!(v_inp_s.to_bits(), v_inp_c.to_bits());
    assert_eq!(i_vin_s.to_bits(), i_vin_c.to_bits());
    assert_eq!(v_mid_s.to_bits(), v_mid_c.to_bits());

    // View joins BOTH fixtures' `["DUT", "D1"]` (and `"R1"`) to their schematic
    // devices, with matching diode currents and nothing unjoined.
    let pool_nom = solved_nom.pool(&[("from_schem/0/m/0", vec![0]), ("from_cards/0/m/0", vec![1])]);
    let calls_nom = vec![call("from_schem", 0, "m"), call("from_cards", 0, "m")];
    // SAFETY: the test's own directories, which nothing modifies while read.
    let ops = unsafe {
        bench_view::op::read(&pool_nom, &calls_nom, &BTreeSet::new(), usize::MAX, &|_| {
            None
        })
    };
    assert_eq!(ops.note, "");
    assert_eq!(ops.calls.len(), 2);
    let snap_for = |test: &str| {
        let entry = ops
            .calls
            .iter()
            .find(|c| c.test == test)
            .unwrap_or_else(|| panic!("missing op call {test}"));
        assert_eq!(entry.error, "", "call {test} error");
        &ops.snapshots[entry.snapshot as usize]
    };
    let snap_schem = snap_for("from_schem");
    let snap_cards = snap_for("from_cards");
    for (label, snap) in [("from_schem", snap_schem), ("from_cards", snap_cards)] {
        assert_eq!(snap.error, "", "{label}");
        assert!(snap.unjoined.is_empty(), "{label}: {:?}", snap.unjoined);
        assert_eq!(snap.nets, ["inp", "xdut.mid"], "{label}");
        assert_eq!(snap.sources, ["vvin"], "{label}");
        let d1 = snap
            .devices
            .iter()
            .find(|d| d.part == "D1")
            .unwrap_or_else(|| panic!("{label}: missing joined D1 in {:?}", snap.devices));
        assert!(!d1.mosfet, "{label}");
        assert_eq!(d1.pieces, 1, "{label}");
        assert!(!d1.no_current, "{label}");
        assert!(d1.id.abs() > 1e-6, "{label}: diode current {}", d1.id);
        assert!(
            snap.devices.iter().any(|d| d.part == "R1"),
            "{label}: missing joined R1 in {:?}",
            snap.devices
        );
    }
    let d1_id = |snap: &bench_view::proto::Snapshot| {
        snap.devices.iter().find(|d| d.part == "D1").expect("D1").id
    };
    assert_eq!(d1_id(snap_schem).to_bits(), d1_id(snap_cards).to_bits());

    // -----------------------------------------------------------------------
    // Part B: Declined estimate on Monte Carlo -> Located.estimates + report
    // -----------------------------------------------------------------------
    let declined_est = vec![TakenEstimate {
        name: "estimated_resistor_mismatch".to_string(),
        declined: true,
        ..Default::default()
    }];
    let (schem_mc_alone_c, _) = compile_only(
        pdk,
        &alone_stage(
            fix_schem.clone(),
            "from_schem/0/m/0",
            mc_condition(1, vec![1]),
            declined_est.clone(),
            vec![0],
        ),
        &fresh_temp_dir("case5_mc_schem_alone"),
    );
    let (cards_mc_alone_c, _) = compile_only(
        pdk,
        &alone_stage(
            fix_cards.clone(),
            "from_cards/0/m/0",
            mc_condition(1, vec![1]),
            declined_est.clone(),
            vec![0],
        ),
        &fresh_temp_dir("case5_mc_cards_alone"),
    );
    let schem_mc_member = &schem_mc_alone_c.members[0];
    let cards_mc_member = &cards_mc_alone_c.members[0];
    assert_ne!(schem_mc_member.key, cards_mc_member.key);
    assert_ne!(schem_mc_member.session, cards_mc_member.session);

    let mc_stage = StageSimulations {
        fixtures: vec![fix_schem, fix_cards],
        estimates: declined_est,
        simulations: vec![
            StageSimulation {
                invocation: "from_schem/0/m/0".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(mc_condition(1, vec![1])),
                simulation: MessageField::some(op_sim.clone()),
                estimates: vec![0],
                ..Default::default()
            },
            StageSimulation {
                invocation: "from_cards/0/m/0".to_string(),
                position: 0,
                fixture: 1,
                condition: MessageField::some(mc_condition(1, vec![1])),
                simulation: MessageField::some(op_sim),
                estimates: vec![0],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let tmp_mc = fresh_temp_dir("case5_declined_mc");
    let solved_mc = compile_and_solve(pdk, &mc_stage, &tmp_mc);

    // Each MC simulation resolves to its own fixture's compiled member.
    assert_eq!(solved_mc.compiled.members.len(), 2);
    assert_ne!(
        solved_mc.compiled.simulations[0].member,
        solved_mc.compiled.simulations[1].member
    );
    for (pos, expected_member) in [(0u32, schem_mc_member), (1u32, cards_mc_member)] {
        let loc = &solved_mc.compiled.simulations[pos as usize];
        let got_member = &solved_mc.compiled.members[loc.member as usize];
        assert_eq!(got_member.key, expected_member.key, "mc pos={pos} key");
        assert_eq!(
            got_member.session, expected_member.session,
            "mc pos={pos} session"
        );
    }

    // Schematic child's simulation names the declined estimate in
    // `Located.estimates` while writing no `ledare_mm_` draw into its deck;
    // the external SPICE child's simulation names none.
    assert_eq!(
        solved_mc.compiled.simulations[0].estimates,
        vec!["estimated_resistor_mismatch"]
    );
    assert!(solved_mc.compiled.simulations[1].estimates.is_empty());
    for req in solved_mc.requests["mismatch"].values() {
        assert!(
            !req.deck.contains("ledare_mm_"),
            "declined estimate must write no mismatch draw into deck:\n{}",
            req.deck
        );
    }

    // Both MC simulations solve and decode through the index.
    let stages_mc = solved_mc.stages();
    let mc_s = decode_op(&stages_mc, 0);
    let mc_c = decode_op(&stages_mc, 1);
    assert_eq!(
        mc_s.probes[&(vec!["DUT".to_string()], "mid".to_string())].to_bits(),
        mc_c.probes[&(vec!["DUT".to_string()], "mid".to_string())].to_bits()
    );

    // Run `spec_runner::report::report` on a spec with both tests: the report
    // names `estimated_resistor_mismatch` (declined) of `test_from_schem`
    // alone, not `test_from_cards`.
    let pdk_proto =
        build_decode::decode::<Pdk>(&fs::read(pdk.descriptor_path()).expect("read pdk"))
            .expect("decode Pdk");
    let facts_proto =
        build_decode::decode::<SimulatorFacts>(&fs::read(pdk.facts_path()).expect("read facts"))
            .expect("decode SimulatorFacts");
    let desc_pool = empty_descriptor_pool();
    let messages = Messages::decode(
        desc_pool.clone(),
        "acceptance_e2e.Empty",
        &[],
        "acceptance_e2e.Empty",
        &[],
    )
    .expect("Messages::decode");
    let extracted = Extracted::new(
        desc_pool,
        &spec_runner::figures::ExpectedResults::default(),
        &protocol::Responses::default(),
    )
    .expect("Extracted::new");
    let spec = Spec {
        tests: vec![
            Test {
                name: "from_schem".to_string(),
                ..Default::default()
            },
            Test {
                name: "from_cards".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let plan_mc = Preparation {
        invocations: vec![
            PreparedInvocation {
                id: "from_schem/0/m/0".to_string(),
                stages: 1,
                history: vec![Placed {
                    stage: 0,
                    simulations: vec![0],
                    ..Default::default()
                }],
                ..Default::default()
            },
            PreparedInvocation {
                id: "from_cards/0/m/0".to_string(),
                stages: 1,
                history: vec![Placed {
                    stage: 0,
                    simulations: vec![1],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let block = BlockUnderTest {
        pdk: MessageField::some(pdk_proto),
        facts: MessageField::some(facts_proto),
        report: MessageField::some(SpecReport {
            block: "//test:diode_blk".to_string(),
            pdk: pdk.name().to_string(),
            module: "diode_blk".to_string(),
            ..Default::default()
        }),
        mismatches: vec![ChosenMismatch {
            estimate: "estimated_resistor_mismatch".to_string(),
            cell: res_cell.to_string(),
            declined: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let bench = Bench::default();
    let written = report(
        &Check {
            bench: &bench,
            spec: &spec,
            spec_file: "diode_blk.spec",
            messages: &messages,
            block: &block,
            plan: &plan_mc,
            extracted: &extracted,
            unsimulated: &[],
            defers_layout: false,
            shard: Shard::WHOLE,
            // Of a spec that no checker typed: its records name no typed
            // unit, which what this test reads of the report doesn't hold.
            typed: &spec_runner::evaluation::UNTYPED,
        },
        &stages_mc,
    )
    .expect("spec_runner::report");
    let [chosen] = written.chosen.as_slice() else {
        panic!("expected one chosen mismatch, got {:?}", written.chosen);
    };
    assert_eq!(chosen.estimate, "estimated_resistor_mismatch");
    assert!(chosen.declined);
    assert_eq!(chosen.device_class, "poly_high");
    assert_eq!(chosen.tests, vec!["test_from_schem"]);
}

// ---------------------------------------------------------------------------
// Case 6: A card that a neighbour's letter decides, on both PDKs, end to end
// ---------------------------------------------------------------------------

/// Step 6 gate case 6: a block under test whose instance `DD1` holds the net
/// `mid` (a matched PDK resistor divider `R1`/`R2`) beside its diode `D1`, on
/// both gf180mcuD (`v(DUT/XDD1/mid)`) and sky130A (`v(DUT/DD1/mid)`):
///
/// - The solved Arrow v3 plot carries `v(DUT/XDD1/mid)` on gf180mcuD and
///   `v(DUT/DD1/mid)` on sky130A, and the listed resistor cards carry
///   `["DUT", "XDD1", "R1"]`/`["DUT", "XDD1", "R2"]` on gf180mcuD vs
///   `["DUT", "DD1", "R1"]`/`["DUT", "DD1", "R2"]` on sky130A, beside diode
///   `["DUT", "D1"]` on both;
/// - Through solve and the stage index (`Stages` + `decoded_reading`), the
///   probe `DUT/DD1/mid` (~0.5 V), testbench net `inp` (1.0 V), and testbench
///   source `VIN` each find their columns on both PDKs;
/// - `bench_view::op::read` joins the instance's devices (`DD1/R1`, `DD1/R2`),
///   its internal net (`xdut.dd1/mid`), the diode (`D1`), testbench net `inp`,
///   and source `vvin` on both PDKs with nothing unjoined.
#[test]
fn gate_case_6_dd1_instance_beside_d1_diode_end_to_end_both_pdks() {
    for pdk in RealPdk::BOTH {
        let sub = Module {
            name: "sub_cell".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_inout("a", port::Role::SIGNAL),
                port_inout("b", port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".to_string(), "b".to_string(), "mid".to_string()],
                devices: vec![
                    pdk_resistor_dev(
                        "R1",
                        "a",
                        "mid",
                        "b",
                        pdk.resistor_cell(),
                        pdk.resistor_width_nm(),
                    ),
                    pdk_resistor_dev(
                        "R2",
                        "mid",
                        "b",
                        "b",
                        pdk.resistor_cell(),
                        pdk.resistor_width_nm(),
                    ),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let dut = Module {
            name: "dut_dd1".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_inout("inp", port::Role::SIGNAL),
                port_inout("vss", port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["inp".to_string(), "vss".to_string()],
                devices: vec![pdk_diode_dev("D1", "vss", "inp", pdk.diode_cell())],
                instances: vec![Instance {
                    name: "DD1".to_string(),
                    module: "sub_cell".to_string(),
                    connections: vec![conn("a", "inp"), conn("b", "vss")],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let tb = Module {
            name: "bench_dd1_000000".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            ports: vec![port_inout("gnd", port::Role::GROUND)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["gnd".to_string(), "inp".to_string()],
                devices: vec![vsource("VIN", "inp", "gnd", 1.0)],
                instances: vec![Instance {
                    name: "DUT".to_string(),
                    module: "dut_dd1".to_string(),
                    connections: vec![conn("inp", "inp"), conn("vss", "gnd")],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };

        let fix = Fixture {
            testbench: MessageField::some(Package {
                top: "bench_dd1_000000".to_string(),
                modules: vec![sub, dut, tb],
                ..Default::default()
            }),
            ..Default::default()
        };
        let sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            probes: vec!["DUT/DD1/mid".to_string()],
            ..Default::default()
        };
        let stage_sims = StageSimulations {
            fixtures: vec![fix],
            simulations: vec![StageSimulation {
                invocation: "dd1/0/m/0".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(sim),
                ..Default::default()
            }],
            ..Default::default()
        };

        let tmp = fresh_temp_dir(&format!("case6_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);

        // Verify the solved Arrow v3 plot column and listed devices carry the
        // PDK-dependent Ledare names (`XDD1` on gf180mcuD, `DD1` on sky130A).
        let (expected_inst, expected_label, other_label) = match pdk {
            RealPdk::Gf180McuD => ("XDD1", "v(DUT/XDD1/mid)", "v(DUT/DD1/mid)"),
            RealPdk::Sky130A => ("DD1", "v(DUT/DD1/mid)", "v(DUT/XDD1/mid)"),
        };
        let req = solved.requests["ordinary"].values().next().expect("req");
        assert!(
            req.devices
                .iter()
                .any(|d| d.device_class == "diode" && d.card == ["DUT", "D1"]),
            "{}: missing listed diode [DUT, D1] in {:?}",
            pdk.name(),
            req.devices
        );
        for res_name in ["R1", "R2"] {
            assert!(
                req.devices
                    .iter()
                    .any(|d| d.card == ["DUT", expected_inst, res_name]),
                "{}: missing listed resistor [DUT, {expected_inst}, {res_name}] in {:?}",
                pdk.name(),
                req.devices
            );
        }

        let located = &solved.compiled.simulations[0];
        let member = &solved.compiled.members[located.member as usize];
        let op_file = &located.outputs.as_option().expect("outputs").analyses[0];
        let plot_path = solved
            .session_dir(&member.set, &member.session)
            .join(op_file);
        // SAFETY: the test's own file, unmodified while read.
        let wf = unsafe { Waveforms::open(&plot_path) }.expect("open solved op plot");
        let vector_names: Vec<&str> = wf.vectors().iter().map(|v| v.name.as_str()).collect();
        assert!(
            vector_names.contains(&expected_label),
            "{}: expected {expected_label} in solved plot {vector_names:?}",
            pdk.name()
        );
        assert!(
            !vector_names.contains(&other_label),
            "{}: unexpected {other_label} in solved plot {vector_names:?}",
            pdk.name()
        );
        assert!(
            vector_names.contains(&"v(inp)") && vector_names.contains(&"i(VIN)"),
            "{}: expected v(inp) and i(VIN) in {vector_names:?}",
            pdk.name()
        );
        drop(wf);

        // Runner decode through `Stages` and `Bindings`: probe `DUT/DD1/mid`,
        // testbench net `inp`, and testbench source `VIN` each find their
        // columns and exact solved values on both PDKs, and the solved
        // `session.binpb` listing holds the PDK-dependent card paths.
        let stages = solved.stages();
        let sim = stages.simulated(0, 0).expect("simulated");
        assert_eq!(sim.bindings.probes[0].name, ["DUT", "DD1", "mid"]);
        assert_eq!(sim.bindings.probes[0].path, ["DUT", expected_inst, "mid"]);
        assert!(
            sim.bindings
                .part_nets
                .iter()
                .any(|n| n.name == ["DUT", "DD1", "mid"] && n.path == ["DUT", expected_inst, "mid"]),
            "{}: missing part_net binding in {:?}",
            pdk.name(),
            sim.bindings.part_nets
        );
        let session = stages.session(sim.member, false).expect("session");
        let listing = session
            .devices(&sim.located.outputs.as_option().expect("outputs").devices)
            .expect("solved devices");
        assert!(listing.solved, "{}", pdk.name());
        // Independently look up the diode and resistor currents from the solved
        // `session.binpb` listing by their literal card paths, so the view's
        // `D1` row cannot be satisfied by a resistor's solved data.
        let listed_current_by_card = |card: &[&str]| -> f64 {
            listing
                .devices
                .iter()
                .filter(|d| d.card.iter().map(String::as_str).eq(card.iter().copied()))
                .find_map(|d| {
                    d.values
                        .iter()
                        .find(|v| v.quantity == "i" || v.quantity == "id")
                        .and_then(|v| v.value)
                })
                .unwrap_or_else(|| {
                    panic!(
                        "{}: solved listing missing current for card {card:?} in {:?}",
                        pdk.name(),
                        listing.devices
                    )
                })
        };
        assert!(
            listing
                .devices
                .iter()
                .any(|d| d.device_class == "diode" && d.card == ["DUT", "D1"]),
            "{}: solved listing missing diode [DUT, D1]",
            pdk.name()
        );
        let listed_d1_id = listed_current_by_card(&["DUT", "D1"]);
        let listed_r1_id = listed_current_by_card(&["DUT", expected_inst, "R1"]);
        let listed_r2_id = listed_current_by_card(&["DUT", expected_inst, "R2"]);
        assert!(
            (listed_d1_id.abs() - listed_r1_id.abs()).abs() > 1e-5,
            "{}: expected distinct diode ({listed_d1_id}) and resistor ({listed_r1_id}) currents",
            pdk.name()
        );
        let dec = decode_op(&stages, 0);
        let v_inp = dec.voltages["inp"];
        let i_vin = dec.currents["VIN"];
        let v_mid = dec.probes[&(
            vec!["DUT".to_string(), "DD1".to_string()],
            "mid".to_string(),
        )];
        assert!((v_inp - 1.0).abs() < 1e-6, "{}: v(inp)={v_inp}", pdk.name());
        assert!(
            (v_mid - 0.5).abs() < 2e-2,
            "{}: {expected_label}={v_mid}",
            pdk.name()
        );
        assert!(
            i_vin < -1e-6,
            "{}: expected negative source current i(VIN)={i_vin}",
            pdk.name()
        );

        // Spec view operating-point join: joins the diode `D1`, the instance
        // `DD1`'s resistors (`DD1/R1`, `DD1/R2`), the instance's internal net
        // `xdut.dd1/mid`, testbench net `inp`, and source `vvin`, with nothing
        // unjoined on either PDK.
        let pool = solved.pool(&[("dd1/0/m/0", vec![0])]);
        let calls = vec![call("dd1", 0, "m")];
        // SAFETY: the test's own directories, unmodified while read.
        let ops =
            unsafe { bench_view::op::read(&pool, &calls, &BTreeSet::new(), usize::MAX, &|_| None) };
        assert_eq!(ops.note, "", "{}", pdk.name());
        assert_eq!(ops.calls.len(), 1, "{}", pdk.name());
        assert_eq!(ops.calls[0].error, "", "{}", pdk.name());
        let snap = &ops.snapshots[ops.calls[0].snapshot as usize];
        assert_eq!(snap.error, "", "{}", pdk.name());
        assert!(
            snap.unjoined.is_empty(),
            "{}: unjoined {:?}",
            pdk.name(),
            snap.unjoined
        );
        assert_eq!(snap.nets, ["inp", "xdut.dd1/mid"], "{}", pdk.name());
        assert!(
            (snap.volts[0] - v_inp).abs() < 1e-12 && (snap.volts[1] - v_mid).abs() < 1e-12,
            "{}: view volts {:?} vs decoded ({v_inp}, {v_mid})",
            pdk.name(),
            snap.volts
        );
        assert_eq!(snap.sources, ["vvin"], "{}", pdk.name());
        assert!(
            (snap.amps[0] - i_vin).abs() < 1e-12,
            "{}: view amps {:?} vs decoded {i_vin}",
            pdk.name(),
            snap.amps
        );
        let parts: Vec<&str> = snap.devices.iter().map(|d| d.part.as_str()).collect();
        assert_eq!(parts, ["D1", "DD1/R1", "DD1/R2"], "{}", pdk.name());
        for dev in &snap.devices {
            assert!(!dev.mosfet, "{}: {}", pdk.name(), dev.part);
            assert!(dev.pieces >= 1, "{}: {}", pdk.name(), dev.part);
            assert!(!dev.no_current, "{}: {}", pdk.name(), dev.part);
        }
        let d1 = snap.devices.iter().find(|d| d.part == "D1").unwrap();
        let r1 = snap.devices.iter().find(|d| d.part == "DD1/R1").unwrap();
        let r2 = snap.devices.iter().find(|d| d.part == "DD1/R2").unwrap();
        assert_eq!(
            d1.id.to_bits(),
            listed_d1_id.to_bits(),
            "{}: view D1 current {} must match solved [DUT, D1] current {}",
            pdk.name(),
            d1.id,
            listed_d1_id
        );
        assert_eq!(
            r1.id.to_bits(),
            listed_r1_id.to_bits(),
            "{}: view DD1/R1 current {} must match solved [DUT, {expected_inst}, R1] current {}",
            pdk.name(),
            r1.id,
            listed_r1_id
        );
        assert_eq!(
            r2.id.to_bits(),
            listed_r2_id.to_bits(),
            "{}: view DD1/R2 current {} must match solved [DUT, {expected_inst}, R2] current {}",
            pdk.name(),
            r2.id,
            listed_r2_id
        );
        assert!(
            r1.id.abs() > 1e-6 && (r1.id.abs() - r2.id.abs()).abs() < 1e-9,
            "{}: series resistors DD1/R1={} DD1/R2={}",
            pdk.name(),
            r1.id,
            r2.id
        );
        assert!(
            (r1.id.abs() - i_vin.abs()).abs() < 1e-6,
            "{}: DD1/R1={} vs i(VIN)={i_vin}",
            pdk.name(),
            r1.id
        );
    }
}

// ---------------------------------------------------------------------------
// Case 11: Real compiled and solved mismatch condition skipped by the view
// ---------------------------------------------------------------------------

/// Step 6 gate case 11 (end to end): compiles and solves a stage containing
/// an ordinary transient (`mismatch: false, sample: 0`, `ordinary` set), a real
/// Monte Carlo mismatch transient (`mismatch: true, sample: 1`, `mismatch` set
/// on real `gf180mcuD_mismatch_models`), and a real process-only Monte Carlo
/// transient (`mismatch: false, process: true, sample: 1`, `ordinary` set).
/// Even though the mismatch session writes a multi-point Arrow v3 transient
/// plot and operating-point capture on disk, `bench_view::curves::read` and
/// `bench_view::op::read` skip it at selection while keeping both the ordinary
/// call and the process-only Monte Carlo control (pinning selection to
/// `condition.mismatch` rather than `sample > 0`).
#[test]
fn gate_case_11_real_solved_mismatch_condition_skipped_by_view() {
    let pdk = RealPdk::Gf180McuD;

    let dut = Module {
        name: "dut_div".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("inp", port::Role::SIGNAL),
            port_inout("out", port::Role::SIGNAL),
            port_inout("vss", port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["inp".to_string(), "out".to_string(), "vss".to_string()],
            devices: vec![
                ideal_res("R1", "inp", "out", 1e3),
                ideal_res("R2", "out", "vss", 1e3),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tb = Module {
        name: "bench_mc_view_000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["gnd".to_string(), "inp".to_string(), "out".to_string()],
            devices: vec![vsource("VIN", "inp", "gnd", 1.0)],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: "dut_div".to_string(),
                connections: vec![conn("inp", "inp"), conn("out", "out"), conn("vss", "gnd")],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let fix = Fixture {
        testbench: MessageField::some(Package {
            top: "bench_mc_view_000000".to_string(),
            modules: vec![dut, tb],
            ..Default::default()
        }),
        ..Default::default()
    };
    let tran_sim = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Tran(Box::new(Tran {
                step: qty(1e-9, "s"),
                stop: qty(10e-9, "s"),
                method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                solver: EnumValue::Known(tran::Solver::SPARSE),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let stage_sims = StageSimulations {
        fixtures: vec![fix],
        simulations: vec![
            StageSimulation {
                invocation: "ord/0/m/0".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(tran_sim.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "mc/0/m/0".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(mc_condition(1, vec![1])),
                simulation: MessageField::some(tran_sim.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "proc_mc/0/m/0".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(process_mc_condition(1, vec![1])),
                simulation: MessageField::some(tran_sim),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let tmp = fresh_temp_dir("case11_mc_view");
    let solved = compile_and_solve(pdk, &stage_sims, &tmp);

    // Confirm the mismatch simulation actually solved into the `mismatch` set
    // and produced a real multi-point Arrow v3 transient plot on disk, while
    // the process-only MC control compiled with seed 1 into the `ordinary` set.
    let mm_loc = &solved.compiled.simulations[1];
    let mm_member = &solved.compiled.members[mm_loc.member as usize];
    assert_eq!(mm_member.set, "mismatch");
    let mm_plot_path = solved
        .session_dir(&mm_member.set, &mm_member.session)
        .join(&mm_loc.outputs.as_option().expect("mm outputs").analyses[0]);
    // SAFETY: the test's own file, unmodified while read.
    let mm_wf = unsafe { Waveforms::open(&mm_plot_path) }.expect("open mismatch tran plot");
    assert!(mm_wf.vectors().len() >= 2, "mismatch plot vectors");
    assert!(mm_wf.points() >= 2, "mismatch plot points");
    drop(mm_wf);

    let proc_loc = &solved.compiled.simulations[2];
    let proc_member = &solved.compiled.members[proc_loc.member as usize];
    assert_eq!(proc_member.set, "ordinary");
    assert_eq!(proc_loc.seed, 1);

    let pool = solved.pool(&[
        ("ord/0/m/0", vec![0]),
        ("mc/0/m/0", vec![1]),
        ("proc_mc/0/m/0", vec![2]),
    ]);
    let calls = vec![
        call("ord", 0, "m"),
        call("mc", 0, "m"),
        call("proc_mc", 0, "m"),
    ];

    // Curves: `ord` and the process-only MC control `proc_mc` (sample=1,
    // mismatch=false) both keep their transient curves; `mc` (mismatch=true)
    // is skipped at selection with no analyses and no error.
    // SAFETY: the test's own directories, unmodified while read.
    let found = unsafe { bench_view::curves::read(&pool, &calls, &BTreeSet::new(), usize::MAX) };
    assert_eq!(found.note, "");
    assert_eq!(found.calls.len(), 3);
    let ord_c = found.calls.iter().find(|c| c.test == "ord").expect("ord");
    let mc_c = found.calls.iter().find(|c| c.test == "mc").expect("mc");
    let proc_c = found
        .calls
        .iter()
        .find(|c| c.test == "proc_mc")
        .expect("proc_mc");
    assert_eq!(ord_c.error, "");
    assert_eq!(ord_c.analyses.len(), 1);
    assert_eq!(ord_c.analyses[0].kind, "tran");
    assert_eq!(mc_c.error, "");
    assert!(mc_c.analyses.is_empty());
    assert_eq!(proc_c.error, "");
    assert_eq!(proc_c.analyses.len(), 1);
    assert_eq!(proc_c.analyses[0].kind, "tran");

    // Operating points: `ord` and `proc_mc` both get their captured snapshots;
    // `mc` is skipped at selection.
    // SAFETY: the test's own directories, unmodified while read.
    let ops =
        unsafe { bench_view::op::read(&pool, &calls, &BTreeSet::new(), usize::MAX, &|_| None) };
    assert_eq!(ops.note, "");
    let ord_op = ops.calls.iter().find(|c| c.test == "ord").expect("ord op");
    let mc_op = ops.calls.iter().find(|c| c.test == "mc").expect("mc op");
    let proc_op = ops
        .calls
        .iter()
        .find(|c| c.test == "proc_mc")
        .expect("proc_mc op");
    assert_eq!(ord_op.error, "");
    assert!(ord_op.snapshot >= 0);
    assert_eq!(mc_op.snapshot, -1);
    assert_eq!(mc_op.error, "its simulations kept no operating point");
    assert_eq!(proc_op.error, "");
    assert!(proc_op.snapshot >= 0);
}

/// The values of each vector of a type's results of a simulation's one
/// analysis, by the series' names, each value's bits: its sweep, its nets'
/// voltages, its sources' currents and its probes' voltages, read of its
/// plot as a type's program reads them.
type TypesValues = Vec<(String, Vec<u64>)>;

/// The results that a type is given of simulation `position` of stage 0 of
/// `stages`, its probes `probes`, by their values' bits; and its plot's
/// vectors, by their labels, each value's bits.
fn types_values(stages: &Stages, position: u32, probes: &[String]) -> (TypesValues, TypesValues) {
    let simulated = stages.simulated(0, position).expect("simulated");
    let session = stages
        .session(simulated.member, false)
        .expect("read solved session");
    let lookup = Lookup::for_fixture(simulated.fixture, probes).expect("lookup");
    let bits = |plot: &Waveforms, index: usize| -> Vec<u64> {
        match plot.vector(index).expect("vector values") {
            Values::Real(series) => series
                .to_vec()
                .iter()
                .map(|value| value.to_bits())
                .collect(),
            Values::Complex { .. } => panic!("unexpected complex plot"),
        }
    };
    let mut given = Vec::new();
    let mut plotted = Vec::new();
    decoded_reading(&simulated, &session, &lookup, |analysis, plot| {
        let series =
            |series: &protocol::Series| bits(plot, series.vector.expect("vector index") as usize);
        given.push((
            "sweep".to_string(),
            series(analysis.sweep.as_option().expect("a sweep")),
        ));
        for found in analysis.voltages.iter().chain(&analysis.currents) {
            given.push((
                found.name.clone(),
                series(found.values.as_option().expect("a series")),
            ));
        }
        for found in &analysis.probes {
            given.push((
                format!("{}/{}", found.inside.join("/"), found.net),
                series(found.values.as_option().expect("a series")),
            ));
        }
        for (index, vector) in plot.vectors().iter().enumerate() {
            plotted.push((vector.name.clone(), bits(plot, index)));
        }
        Ok(())
    })
    .expect("decoded_reading");
    (given, plotted)
}

/// A look's save of a net that the type doesn't probe changes no figure of
/// the type's (proposals/done/looks.md, step 9): a transient of a diode and an RC
/// ladder inside the block under test, its type probing `DUT/a`, compiled
/// and solved on the pinned ngspice and each PDK's models without a save and
/// with the look's save of `DUT/b`, is another session, and the type is
/// given the same results, each value to the bit; every vector of the plot
/// without the save is in the plot with it, to the bit, which holds the
/// saved net's beside them, bound apart from the probes.
#[test]
fn a_looks_save_leaves_a_types_results_the_same_to_the_bit() {
    for pdk in RealPdk::BOTH {
        let capacitor = |name: &str, a: &str, b: &str| Device {
            name: name.to_string(),
            kind: Some(device::Kind::IdealCapacitor(Box::new(IdealCapacitor {
                a: a.to_string(),
                b: b.to_string(),
                farads: 1e-12,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let dut = Module {
            name: "dut_ladder".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_inout("inp", port::Role::SIGNAL),
                port_inout("out", port::Role::SIGNAL),
                port_inout("vss", port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["inp", "a", "b", "out", "vss"]
                    .iter()
                    .map(|net| net.to_string())
                    .collect(),
                devices: vec![
                    ideal_res("R1", "inp", "a", 1e3),
                    pdk_diode_dev("D1", "a", "vss", pdk.diode_cell()),
                    ideal_res("R2", "a", "b", 1e3),
                    capacitor("C1", "b", "vss"),
                    ideal_res("R3", "b", "out", 1e3),
                    capacitor("C2", "out", "vss"),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let mut source = vsource("VIN", "inp", "gnd", 0.0);
        if let Some(device::Kind::VoltageSource(found)) = &mut source.kind {
            found.value.get_or_insert_default().transient =
                Some(source_value::Transient::Pulse(Box::new(Pulse {
                    initial: 0.0,
                    pulsed: 1.5,
                    delay_s: 1e-9,
                    rise_s: 1e-10,
                    fall_s: 1e-10,
                    width_s: 4e-9,
                    period_s: 1e-8,
                    ..Default::default()
                })));
        }
        let tb = Module {
            name: "bench_ladder_000000".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            ports: vec![port_inout("gnd", port::Role::GROUND)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["gnd".to_string(), "inp".to_string(), "out".to_string()],
                devices: vec![source],
                instances: vec![Instance {
                    name: "DUT".to_string(),
                    module: "dut_ladder".to_string(),
                    connections: vec![conn("inp", "inp"), conn("out", "out"), conn("vss", "gnd")],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let fixture = Fixture {
            testbench: MessageField::some(Package {
                top: "bench_ladder_000000".to_string(),
                modules: vec![dut, tb],
                ..Default::default()
            }),
            ..Default::default()
        };
        let probes = vec!["DUT/a".to_string()];
        let transient = |saves: Vec<String>| Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Tran(Box::new(Tran {
                    step: qty(1e-10, "s"),
                    stop: qty(1e-8, "s"),
                    method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            probes: probes.clone(),
            saves,
            ..Default::default()
        };
        let stage_sims = StageSimulations {
            fixtures: vec![fixture],
            simulations: [Vec::new(), vec!["DUT/b".to_string()]]
                .into_iter()
                .enumerate()
                .map(|(at, saves)| StageSimulation {
                    invocation: format!("q/0/m/{at}"),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(transient(saves)),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let tmp = fresh_temp_dir(&format!("saves_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        // A saved net is in the deck, so the two are two sessions.
        assert_eq!(solved.compiled.members.len(), 2, "{}", pdk.name());
        let stages = solved.stages();
        let (plain, plain_plot) = types_values(&stages, 0, &probes);
        let (saved, saved_plot) = types_values(&stages, 1, &probes);
        assert!(
            plain.iter().all(|(_, bits)| bits.len() > 10),
            "{}",
            pdk.name()
        );
        assert_eq!(
            plain
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["sweep", "inp", "out", "VIN", "DUT/a"],
            "{}",
            pdk.name()
        );
        assert_eq!(saved, plain, "{}", pdk.name());
        for (label, bits) in &plain_plot {
            let found = saved_plot
                .iter()
                .find(|(name, _)| name == label)
                .unwrap_or_else(|| panic!("{}: no {label} with the save", pdk.name()));
            assert_eq!(&found.1, bits, "{}: {label}", pdk.name());
        }
        assert_eq!(saved_plot.len(), plain_plot.len() + 1, "{}", pdk.name());
        // The save's vector, by its own binding.
        let simulated = stages.simulated(0, 1).expect("simulated");
        let labels = spec_decode::stages::Labels::of(&simulated).expect("labels");
        let label = labels.inside("DUT/b").expect("bound").to_string();
        assert!(
            saved_plot.iter().any(|(name, bits)| *name == label
                && bits.iter().any(|bits| f64::from_bits(*bits) > 0.1)),
            "{}: {label}",
            pdk.name()
        );
        let _ = fs::remove_dir_all(&tmp);
    }
}

/// A look's meters, as the index binds them (`Bindings.meters`): of each
/// terminal of `terminals`, the sum of its meters' currents at each row of
/// each analysis's plot of simulation `position` of stage 0 of `stages`,
/// each analysis's rows of real parts and imaginary parts, by the terminal.
type Metered = Vec<BTreeMap<String, (Vec<f64>, Vec<f64>)>>;

fn metered_currents(stages: &Stages, position: u32) -> Metered {
    let simulated = stages.simulated(0, position).expect("simulated");
    let session = stages
        .session(simulated.member, false)
        .expect("read solved session");
    let labels = spec_decode::stages::Labels::of(&simulated).expect("labels");
    let lookup = Lookup::for_fixture(simulated.fixture, &[]).expect("lookup");
    let mut found: Metered = Vec::new();
    decoded_reading(&simulated, &session, &lookup, |_, plot| {
        let mut by_terminal = BTreeMap::new();
        for terminal in &simulated.simulation.meters {
            let mut real: Vec<f64> = Vec::new();
            let mut imaginary: Vec<f64> = Vec::new();
            for label in labels.meter(terminal).expect("a meter") {
                let index = plot
                    .last(label)
                    .unwrap_or_else(|| panic!("no vector {label}"));
                let (re, im) = match plot.vector(index).expect("vector values") {
                    Values::Real(series) => {
                        let values = series.to_vec();
                        let zeros = vec![0.0; values.len()];
                        (values, zeros)
                    }
                    Values::Complex { real, imaginary } => (real.to_vec(), imaginary.to_vec()),
                };
                if real.is_empty() {
                    real = re;
                    imaginary = im;
                } else {
                    for (to, from) in real.iter_mut().zip(re) {
                        *to += from;
                    }
                    for (to, from) in imaginary.iter_mut().zip(im) {
                        *to += from;
                    }
                }
            }
            by_terminal.insert(terminal.clone(), (real, imaginary));
        }
        found.push(by_terminal);
        Ok(())
    })
    .expect("decoded_reading");
    found
}

/// The most that `terms`' currents, summed row by row, are from zero, of
/// both parts, and the largest of any one of them.
fn summed(currents: &BTreeMap<String, (Vec<f64>, Vec<f64>)>, terms: &[&str]) -> (f64, f64) {
    let rows = currents[terms[0]].0.len();
    let mut worst = 0.0_f64;
    let mut largest = 0.0_f64;
    for row in 0..rows {
        let (mut real, mut imaginary) = (0.0, 0.0);
        for term in terms {
            let (re, im) = &currents[*term];
            real += re[row];
            imaginary += im[row];
            largest = largest.max(re[row].hypot(im[row]));
        }
        worst = worst.max(real.hypot(imaginary));
    }
    (worst, largest)
}

/// A look's meters of every terminal of a MOSFET, a PDK resistor and a PDK
/// capacitor before layout (proposals/done/looks.md, step 15): the testbench
/// drives the MOSFET's gate and supplies its drain through the resistor, the
/// capacitor from the drain to ground, so that the drain's net joins the
/// three's meters alone. In a transient of a pulse at the gate, an AC
/// analysis and a DC sweep of the gate, compiled and solved on the pinned
/// ngspice and each PDK's models, each device's terminals' currents, each
/// the sum of its meters' as the index binds them, sum to zero at every row,
/// and so do the currents into the drain's net.
#[test]
fn a_devices_metered_terminals_sum_to_zero_in_each_analysis() {
    for pdk in RealPdk::BOTH {
        let vdd = pdk.vdd();
        let dut = Module {
            name: "dut_metered".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_inout("inp", port::Role::SIGNAL),
                port_inout("vdd", port::Role::SUPPLY),
                port_inout("vss", port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["inp", "vdd", "vss", "x"]
                    .iter()
                    .map(|net| net.to_string())
                    .collect(),
                devices: vec![
                    Device {
                        name: "M1".to_string(),
                        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                            d: "x".to_string(),
                            g: "inp".to_string(),
                            s: "vss".to_string(),
                            b: "vss".to_string(),
                            polarity: EnumValue::Known(Polarity::NMOS),
                            device_class: "core".to_string(),
                            cell: pdk.nmos_cell().to_string(),
                            finger_width_nm: 1000,
                            length_nm: 500,
                            fingers: 2,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    pdk_resistor_dev(
                        "R1",
                        "vdd",
                        "x",
                        "vss",
                        pdk.resistor_cell(),
                        pdk.resistor_width_nm(),
                    ),
                    Device {
                        name: "C1".to_string(),
                        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                            a: "x".to_string(),
                            b: "vss".to_string(),
                            device_class: "mim".to_string(),
                            cell: pdk.capacitor_cell().to_string(),
                            width_nm: 5000,
                            length_nm: 5000,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let mut source = vsource("VIN", "inp", "gnd", 0.5 * vdd);
        if let Some(device::Kind::VoltageSource(found)) = &mut source.kind {
            let value = found.value.get_or_insert_default();
            value.ac_magnitude = 1.0;
            value.transient = Some(source_value::Transient::Pulse(Box::new(Pulse {
                initial: 0.0,
                pulsed: vdd,
                delay_s: 1e-9,
                rise_s: 2e-10,
                fall_s: 2e-10,
                width_s: 3e-9,
                period_s: 1e-8,
                ..Default::default()
            })));
        }
        let tb = Module {
            name: "bench_metered_0000".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            ports: vec![port_inout("gnd", port::Role::GROUND)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["gnd".to_string(), "inp".to_string(), "vdd".to_string()],
                devices: vec![source, vsource("VDD", "vdd", "gnd", vdd)],
                instances: vec![Instance {
                    name: "DUT".to_string(),
                    module: "dut_metered".to_string(),
                    connections: vec![conn("inp", "inp"), conn("vdd", "vdd"), conn("vss", "gnd")],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let fixture = Fixture {
            testbench: MessageField::some(Package {
                top: "bench_metered_0000".to_string(),
                modules: vec![dut, tb],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mosfet = ["DUT/M1.b", "DUT/M1.d", "DUT/M1.g", "DUT/M1.s"];
        let resistor = ["DUT/R1.a", "DUT/R1.b", "DUT/R1.body"];
        let capacitor = ["DUT/C1.a", "DUT/C1.b"];
        let drain = ["DUT/C1.a", "DUT/M1.d", "DUT/R1.b"];
        let mut meters: Vec<String> = mosfet
            .iter()
            .chain(&resistor)
            .chain(&capacitor)
            .map(|path| path.to_string())
            .collect();
        meters.sort();
        let analyses = [
            analysis::Kind::Tran(Box::new(Tran {
                step: qty(2e-11, "s"),
                stop: qty(6e-9, "s"),
                method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                ..Default::default()
            })),
            analysis::Kind::Ac(Box::new(Ac {
                start: qty(1e3, "Hz"),
                stop: qty(1e10, "Hz"),
                points_per_decade: 5,
                ..Default::default()
            })),
            analysis::Kind::Dc(Box::new(Dc {
                source: "VIN".to_string(),
                start: qty(0.0, "V"),
                stop: qty(vdd, "V"),
                step: qty(0.1, "V"),
                ..Default::default()
            })),
        ];
        let stage_sims = StageSimulations {
            fixtures: vec![fixture],
            simulations: analyses
                .iter()
                .enumerate()
                .map(|(at, kind)| StageSimulation {
                    invocation: format!("q/{at}/m/0"),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(Simulation {
                        analyses: vec![Analysis {
                            kind: Some(kind.clone()),
                            ..Default::default()
                        }],
                        meters: meters.clone(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let tmp = fresh_temp_dir(&format!("meters_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        let stages = solved.stages();
        // A metered transient solves on SPARSE, and the point kept after
        // it; the AC analysis and the DC sweep keep KLU.
        let decks: Vec<&str> = solved.requests["ordinary"]
            .values()
            .map(|request| request.deck.as_str())
            .collect();
        assert_eq!(
            decks
                .iter()
                .filter(|deck| deck.lines().any(|line| line == "option sparse"))
                .count(),
            1,
            "{}",
            pdk.name()
        );
        for (position, kind) in ["tran", "ac", "dc"].iter().enumerate() {
            let currents = metered_currents(&stages, position as u32);
            assert_eq!(currents.len(), 1, "{} {kind}", pdk.name());
            let currents = &currents[0];
            assert!(currents[&meters[0]].0.len() > 1, "{} {kind}", pdk.name());
            for (what, terms) in [
                ("M1", &mosfet[..]),
                ("R1", &resistor[..]),
                ("C1", &capacitor[..]),
                ("x", &drain[..]),
            ] {
                let (worst, largest) = summed(currents, terms);
                eprintln!(
                    "{} {kind} {what}: the terminals' currents sum to within {worst:e} A of zero, of up to {largest:e} A",
                    pdk.name()
                );
                // A capacitor carries no current at DC.
                if (*kind, what) == ("dc", "C1") {
                    assert!(
                        largest <= 1e-15,
                        "{} {kind} {what}: {largest:e} A",
                        pdk.name()
                    );
                } else {
                    assert!(
                        largest > 1e-9,
                        "{} {kind} {what}: {largest:e} A",
                        pdk.name()
                    );
                }
                assert!(
                    worst <= 1e-12 * largest.max(1e-6),
                    "{} {kind} {what}: {worst:e} A of {largest:e} A",
                    pdk.name()
                );
            }
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}

/// A metered deck's noise analysis (proposals/done/looks.md, step 15): a
/// common-source NMOS with an ideal load, metered at its four terminals,
/// compiled and solved with a noise analysis and an operating point on the
/// pinned ngspice and each PDK's models, whose meters, sources of 0 V, add no
/// noise of their own to its totals and none of its spectra: its noise
/// plots hold the spectra alone, as of any deck, and its operating point's
/// plot each meter's current, whose four sum to zero.
#[test]
fn a_metered_decks_noise_analysis_solves_and_its_operating_point_holds_the_meters() {
    for pdk in RealPdk::BOTH {
        let vdd = pdk.vdd();
        let dut = Module {
            name: "dut_common_source".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_inout("inp", port::Role::SIGNAL),
                port_inout("out", port::Role::SIGNAL),
                port_inout("vdd", port::Role::SUPPLY),
                port_inout("vss", port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["inp", "out", "vdd", "vss"]
                    .iter()
                    .map(|net| net.to_string())
                    .collect(),
                devices: vec![
                    Device {
                        name: "M1".to_string(),
                        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                            d: "out".to_string(),
                            g: "inp".to_string(),
                            s: "vss".to_string(),
                            b: "vss".to_string(),
                            polarity: EnumValue::Known(Polarity::NMOS),
                            device_class: "core".to_string(),
                            cell: pdk.nmos_cell().to_string(),
                            finger_width_nm: 1000,
                            length_nm: 500,
                            fingers: 1,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    ideal_res("RL", "vdd", "out", 1e4),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let mut source = vsource("VIN", "inp", "gnd", 0.4 * vdd);
        if let Some(device::Kind::VoltageSource(found)) = &mut source.kind {
            found.value.get_or_insert_default().ac_magnitude = 1.0;
        }
        let tb = Module {
            name: "bench_noise_000000".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            ports: vec![port_inout("gnd", port::Role::GROUND)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["gnd", "inp", "out", "vdd"].map(String::from).to_vec(),
                devices: vec![source, vsource("VDD", "vdd", "gnd", vdd)],
                instances: vec![Instance {
                    name: "DUT".to_string(),
                    module: "dut_common_source".to_string(),
                    connections: vec![
                        conn("inp", "inp"),
                        conn("out", "out"),
                        conn("vdd", "vdd"),
                        conn("vss", "gnd"),
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let meters: Vec<String> = ["DUT/M1.b", "DUT/M1.d", "DUT/M1.g", "DUT/M1.s"]
            .map(String::from)
            .to_vec();
        let stage_sims = StageSimulations {
            fixtures: vec![Fixture {
                testbench: MessageField::some(Package {
                    top: "bench_noise_000000".to_string(),
                    modules: vec![dut, tb],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            simulations: vec![StageSimulation {
                invocation: "q/0/m/0".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(Simulation {
                    analyses: vec![
                        Analysis {
                            kind: Some(analysis::Kind::Noise(Box::new(Noise {
                                output: "out".to_string(),
                                source: "VIN".to_string(),
                                start: qty(1e3, "Hz"),
                                stop: qty(1e6, "Hz"),
                                points_per_decade: 5,
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                        Analysis {
                            kind: Some(analysis::Kind::Op(Box::default())),
                            ..Default::default()
                        },
                    ],
                    meters: meters.clone(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let tmp = fresh_temp_dir(&format!("metered_noise_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        let stages = solved.stages();
        let simulated = stages.simulated(0, 0).expect("simulated");
        let session = stages
            .session(simulated.member, false)
            .expect("read solved session");
        let labels = spec_decode::stages::Labels::of(&simulated).expect("labels");
        let lookup = Lookup::for_fixture(simulated.fixture, &[]).expect("lookup");
        let mut roles: Vec<String> = Vec::new();
        let mut sum = f64::NAN;
        decoded_reading(&simulated, &session, &lookup, |_, plot| {
            roles.push(plot.plot().to_string());
            let names: Vec<&str> = plot.vectors().iter().map(|v| v.name.as_str()).collect();
            let metered: Vec<usize> = meters
                .iter()
                .flat_map(|terminal| labels.meter(terminal).expect("a meter").iter())
                .filter_map(|label| plot.last(label))
                .collect();
            if plot.plot() == "noise" {
                // The spectra alone, no meter's current.
                assert!(metered.is_empty(), "{}: {names:?}", pdk.name());
            } else {
                assert_eq!(metered.len(), 4, "{}: {names:?}", pdk.name());
                sum = metered
                    .iter()
                    .map(|&index| match plot.vector(index).expect("values") {
                        Values::Real(series) => series.to_vec()[0],
                        Values::Complex { .. } => panic!("a complex operating point"),
                    })
                    .sum();
            }
            Ok(())
        })
        .expect("decoded_reading");
        assert_eq!(roles, ["noise", "op"], "{}", pdk.name());
        assert!(sum.abs() <= 1e-15, "{}: {sum:e} A", pdk.name());
        let _ = fs::remove_dir_all(&tmp);
    }
}

/// The fixture of the readings before layout: a block of an NMOS `M1`, its
/// drain on the block's own net `x`, its gate on the port `inp` and its
/// source on the ground `vss`, which the testbench grounds, and a resistor
/// and a capacitor on `x`, its input a pulse at half the supply.
fn read_fixture(pdk: RealPdk) -> Fixture {
    let vdd = pdk.vdd();
    let dut = Module {
        name: "dut_read".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("inp", port::Role::SIGNAL),
            port_inout("vdd", port::Role::SUPPLY),
            port_inout("vss", port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["inp", "vdd", "vss", "x"]
                .iter()
                .map(|net| net.to_string())
                .collect(),
            devices: vec![
                Device {
                    name: "M1".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "x".to_string(),
                        g: "inp".to_string(),
                        s: "vss".to_string(),
                        b: "vss".to_string(),
                        polarity: EnumValue::Known(Polarity::NMOS),
                        device_class: "core".to_string(),
                        cell: pdk.nmos_cell().to_string(),
                        finger_width_nm: 1000,
                        length_nm: 500,
                        fingers: 2,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                pdk_resistor_dev(
                    "R1",
                    "vdd",
                    "x",
                    "vss",
                    pdk.resistor_cell(),
                    pdk.resistor_width_nm(),
                ),
                Device {
                    name: "C1".to_string(),
                    kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                        a: "x".to_string(),
                        b: "vss".to_string(),
                        device_class: "mim".to_string(),
                        cell: pdk.capacitor_cell().to_string(),
                        width_nm: 5000,
                        length_nm: 5000,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut source = vsource("VIN", "inp", "gnd", 0.5 * vdd);
    if let Some(device::Kind::VoltageSource(found)) = &mut source.kind {
        found.value.get_or_insert_default().transient =
            Some(source_value::Transient::Pulse(Box::new(Pulse {
                initial: 0.0,
                pulsed: vdd,
                delay_s: 1e-9,
                rise_s: 2e-10,
                fall_s: 2e-10,
                width_s: 3e-9,
                period_s: 1e-8,
                ..Default::default()
            })));
    }
    let tb = Module {
        name: "bench_read_000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["gnd".to_string(), "inp".to_string(), "vdd".to_string()],
            devices: vec![source, vsource("VDD", "vdd", "gnd", vdd)],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: "dut_read".to_string(),
                connections: vec![conn("inp", "inp"), conn("vdd", "vdd"), conn("vss", "gnd")],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Fixture {
        testbench: MessageField::some(Package {
            top: "bench_read_000000".to_string(),
            modules: vec![dut, tb],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A simulation's readings before layout
/// (proposals/done/names_and_terminals.md, step 5): the voltage at each of a
/// MOSFET's, a PDK resistor's and a PDK capacitor's terminals is the net that
/// the terminal is on, one node of weight 1, through each port to the net that
/// it joins. Compiled and solved on the pinned ngspice and each PDK's models,
/// in an operating point and a transient: the drain's node, on the block's own
/// net `x`, is the node that a probe of `x` saves, the same vector of each
/// plot; the gate's and the resistor's end's, on the block's ports, the
/// testbench's nets `inp` and `vdd`, which every deck saves; and the source's,
/// on the block's ground that the testbench grounds, none, 0 V with its weight.
/// Every node that a reading binds is a vector of each analysis's plot.
#[test]
fn a_readings_nodes_before_layout_are_its_nets_vectors() {
    for pdk in RealPdk::BOTH {
        let fixture = read_fixture(pdk);
        let readings: Vec<String> = ["DUT/M1.d", "DUT/M1.g", "DUT/M1.s", "DUT/R1.a", "DUT/C1.a"]
            .map(String::from)
            .to_vec();
        let stage_sims = StageSimulations {
            fixtures: vec![fixture],
            simulations: vec![StageSimulation {
                invocation: "q/0/m/0".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(Simulation {
                    analyses: vec![
                        Analysis {
                            kind: Some(analysis::Kind::Op(Box::default())),
                            ..Default::default()
                        },
                        Analysis {
                            kind: Some(analysis::Kind::Tran(Box::new(Tran {
                                step: qty(2e-11, "s"),
                                stop: qty(6e-9, "s"),
                                method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                    ],
                    probes: vec!["DUT/x".to_string()],
                    readings: readings.clone(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let tmp = fresh_temp_dir(&format!("readings_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        let stages = solved.stages();
        let simulated = stages.simulated(0, 0).expect("simulated");
        let bindings = simulated.bindings;
        assert_eq!(bindings.readings.len(), readings.len(), "{}", pdk.name());
        let one = |at: usize| -> (Option<&index_rust_proto::ledare::sim::Bound>, f64) {
            let reading = &bindings.readings[at];
            assert_eq!(reading.terms.len(), 1, "{} {}", pdk.name(), readings[at]);
            assert_eq!(reading.mean, "", "{}", pdk.name());
            let term = &reading.terms[0];
            (term.node.as_option(), term.weight)
        };
        // The drain's node is the probe's of `x`, which every reading of
        // the net's names alike.
        let (drain, weight) = one(0);
        assert_eq!(weight, 1.0);
        let drain = drain.expect("the drain's node");
        assert_eq!(drain.path, bindings.probes[0].path, "{}", pdk.name());
        assert_eq!(
            one(4).0.map(|bound| &bound.path),
            Some(&drain.path),
            "{}",
            pdk.name()
        );
        // The gate's and the resistor's end's, the testbench's own nets.
        for (at, net) in [(1, "inp"), (3, "vdd")] {
            let (node, weight) = one(at);
            assert_eq!(weight, 1.0);
            assert_eq!(
                node.map(|bound| bound.name.clone()),
                Some(vec![net.to_string()]),
                "{}",
                pdk.name()
            );
        }
        // The source's, the testbench's ground: none, of weight 1.
        assert_eq!(one(2), (None, 1.0), "{}", pdk.name());
        let session = stages
            .session(simulated.member, false)
            .expect("read solved session");
        let lookup =
            Lookup::for_fixture(simulated.fixture, &simulated.simulation.probes).expect("lookup");
        let mut analyses = 0;
        decoded_reading(&simulated, &session, &lookup, |analysis, plot| {
            analyses += 1;
            for reading in &bindings.readings {
                for term in &reading.terms {
                    let Some(node) = term.node.as_option() else {
                        continue;
                    };
                    let label = sim_label::label("voltage", &node.path).expect("a label");
                    assert!(
                        plot.last(&label).is_some(),
                        "{}: no vector {label}",
                        pdk.name()
                    );
                }
            }
            // The drain's vector is the probe's.
            let probe = analysis.probes[0]
                .values
                .as_option()
                .expect("the probe's series")
                .vector
                .expect("its vector");
            let label = sim_label::label("voltage", &drain.path).expect("a label");
            assert_eq!(plot.last(&label), Some(probe as usize), "{}", pdk.name());
            Ok(())
        })
        .expect("decoded_reading");
        assert_eq!(analyses, 2, "{}", pdk.name());
        let _ = fs::remove_dir_all(&tmp);
    }
}

/// A reading of a terminal that a look's meter meters too, of a pin that
/// was on the testbench's ground before layout: the meter moves M1's source
/// onto a node of its own, which the deck saves, and the reading binds that
/// node, of its weight, the meter's negative side, though the source's net
/// had no vector; C1's `b`, on the ground and no meter's, reads 0 V unbound.
/// Compiled and solved on the pinned ngspice and each PDK's models: the
/// source's node is a vector of the operating point's plot, at 0 V through
/// the meter's 0 V.
#[test]
fn a_metered_pin_that_was_on_the_ground_reads_its_meters_node_before_layout() {
    for pdk in RealPdk::BOTH {
        let readings: Vec<String> = ["DUT/M1.s", "DUT/C1.b"].map(String::from).to_vec();
        let stage_sims = StageSimulations {
            fixtures: vec![read_fixture(pdk)],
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
                    meters: vec!["DUT/M1.s".to_string()],
                    readings: readings.clone(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let tmp = fresh_temp_dir(&format!("readings_metered_ground_{}", pdk.name()));
        let solved = compile_and_solve(pdk, &stage_sims, &tmp);
        let stages = solved.stages();
        let simulated = stages.simulated(0, 0).expect("simulated");
        let bindings = simulated.bindings;
        assert_eq!(bindings.readings.len(), readings.len(), "{}", pdk.name());
        let source = &bindings.readings[0];
        assert_eq!(source.terms.len(), 1, "{}", pdk.name());
        assert_eq!(source.terms[0].weight, 1.0, "{}", pdk.name());
        let node = source.terms[0].node.as_option().expect("the meter's node");
        assert_eq!(node.path.len(), 1, "{}: {:?}", pdk.name(), node.path);
        assert_eq!(node.name, node.path, "{}", pdk.name());
        // C1's `b`, no meter's, on the ground: unbound.
        let capacitor = &bindings.readings[1];
        assert_eq!(capacitor.terms.len(), 1, "{}", pdk.name());
        assert!(
            capacitor.terms[0].node.as_option().is_none(),
            "{}",
            pdk.name()
        );
        let session = stages
            .session(simulated.member, false)
            .expect("read solved session");
        let lookup = Lookup::for_fixture(simulated.fixture, &[]).expect("lookup");
        let mut read = f64::NAN;
        decoded_reading(&simulated, &session, &lookup, |_, plot| {
            let label = sim_label::label("voltage", &node.path).expect("a label");
            let index = plot
                .last(&label)
                .unwrap_or_else(|| panic!("{}: no vector {label}", pdk.name()));
            read = match plot.vector(index).expect("vector values") {
                Values::Real(series) => series.to_vec()[0],
                Values::Complex { .. } => panic!("a complex operating point"),
            };
            Ok(())
        })
        .expect("decoded_reading");
        assert!(read.abs() <= 1e-9, "{}: {read:e} V", pdk.name());
        let _ = fs::remove_dir_all(&tmp);
    }
}
