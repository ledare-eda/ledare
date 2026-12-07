// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Equivalence, gate edge-case, CLI exit-code, determinism, and real pinned
//! ngspice end-to-end tests for `batch_compile`, `ngspice_compile`, and
//! `ngspice_convert`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use batch_compile::deck_tables::DeckModel;
use batch_compile::{PdkConfig, SET_MISMATCH, SET_ORDINARY, compile_stage, write_stage_output};
use buffa::{EnumValue, Inline, Message, MessageField, UnknownField, UnknownFieldData};
use circuit_rust_proto::ledare::{
    Cards, Connection, CurrentSource, Device, IdealCapacitor, IdealInductor, IdealResistor,
    Instance, Module, Mosfet, Netlist, Package, PdkCapacitor, PdkDiode, PdkResistor, Polarity,
    Port, SourceValue, Switch, Vccs, Vcvs, VoltageSource, cards, device, module, port,
};
use compile_rust_proto::ledare::sim::{
    Ac, Analysis, Annotated, Condition, Dc, Drive, Estimate, Fixture, Gradient, Noise, Place,
    Places, Simulation, Tran, Unit, Units, analysis, gradient, tran,
};
use estimate_part_rust_proto::ledare::{ClassStress, DiffusionStress, EstimatePart, estimate_part};
use index_rust_proto::ledare::sim::{Bindings, Bound, Compiled, Vectors};
use kept_rust_proto::ledare::sim::Kept;
use lowered_proto::ledare::toolbox::ngspice::LoweredRequest as LegacyProstRequest;
use ngspice_convert::{
    CompiledTable, DeviceTable, convert_listing, convert_read_backs, rename_output_plot,
};
use pdk_rust_proto::ledare::{
    DeviceClass, DiodeClass, DiodeSpice, MosfetCell, Pdk, ResistorClass, ResistorNoise,
    SourceDrain, SpiceGeometry,
};
use pool_gate_resolve::{
    Cells as GateCells, Deck as GateDeck, Role as GateRole, card_ids as gate_card_ids,
};
use preparation_proto::ledare::spec::{
    Preparation, PreparedInvocation, PreparedSession, StressedSession,
};
use prost::Message as ProstMessage;
use protocol_rust_proto::ledare::measurements::{
    CompileCall, CompileInputs, Planned, Response as ProtocolResponse,
    Responses as ProtocolResponses, response as protocol_response,
};
use quantity_rust_proto::ledare::Quantity;
use request_rust_proto::ledare::toolbox::ngspice::{
    SessionRequest as NgspiceSessionRequest, Table, output as ngspice_output,
};
use result_rust_proto::ledare::sim::{Count, Record, Values};
use sim_compile::deck;
use sim_names::Role;
use simulation_rust_proto::ledare::{
    Corner, PassiveCorner, Simulation as SimulatorConfig, StressSubcircuits, simulation,
};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations, TakenEstimate};
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use state_rust_proto::ledare::toolbox::ngspice::CompileState;
use vector_rust_proto::ledare::sim::Vector;

// ---------------------------------------------------------------------------
// Helpers: runfiles, temp dirs, PDK loading, circuit builders
// ---------------------------------------------------------------------------

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn fresh_temp_dir(label: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = base.join(format!(
        "batch_compile_test_{label}_{}_{seq}",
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

    fn resistor_cell(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130_fd_pr__res_high_po_0p35",
            RealPdk::Gf180McuD => "ppolyf_u_1k",
        }
    }

    fn diode_cell(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130_fd_pr__diode_pw2nd_05v5",
            RealPdk::Gf180McuD => "diode_nd2ps_03v3",
        }
    }

    fn cap_cell(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130_fd_pr__cap_mim_m3_1",
            RealPdk::Gf180McuD => "cap_mim_2f0fF",
        }
    }

    fn extracted_cap_cell(self) -> &'static str {
        match self {
            RealPdk::Sky130A => "sky130_fd_pr__cap_mim_m3_1",
            RealPdk::Gf180McuD => "cap_mim_2f0_m4m5_noshield",
        }
    }

    fn has_read_back(self) -> bool {
        matches!(self, RealPdk::Gf180McuD)
    }

    fn file_paths(self) -> (PathBuf, PathBuf, PathBuf, PathBuf, Vec<PathBuf>) {
        match self {
            RealPdk::Sky130A => (
                rlocation("SKY130A_PDK"),
                rlocation("SKY130A_SIMULATION"),
                rlocation("SKY130A_CELL_DEVICES"),
                rlocation("SKY130A_FACTS"),
                Vec::new(),
            ),
            RealPdk::Gf180McuD => (
                rlocation("GF180MCUD_PDK"),
                rlocation("GF180MCUD_SIMULATION"),
                rlocation("GF180MCUD_CELL_DEVICES"),
                rlocation("GF180MCUD_FACTS"),
                vec![
                    rlocation("GF180MCUD_STRESS_COEFFS"),
                    rlocation("GF180MCUD_RES_MISMATCH"),
                ],
            ),
        }
    }

    fn load_config(self) -> PdkConfig {
        let (pdk_path, sim_path, cd_path, facts_path, est_paths) = self.file_paths();
        let pdk = build_decode::decode::<Pdk>(&fs::read(&pdk_path).expect("read pdk"))
            .expect("decode pdk");
        let simulation =
            build_decode::decode::<SimulatorConfig>(&fs::read(&sim_path).expect("read sim"))
                .expect("decode sim");
        let cell_devices = deck::load_cell_devices(&fs::read(&cd_path).expect("read cell_devices"))
            .expect("decode cell_devices");
        let facts =
            build_decode::decode::<SimulatorFacts>(&fs::read(&facts_path).expect("read facts"))
                .expect("decode facts");
        let mut estimates = Vec::new();
        for path in est_paths {
            let bytes = fs::read(&path).expect("read estimate");
            estimates.push(estimates::parsed(&pdk.name, &bytes).expect("parse estimate"));
        }
        PdkConfig {
            pdk,
            simulation,
            cell_devices,
            facts: Some(facts),
            estimates,
        }
    }

    fn gate_cells(self) -> GateCells {
        let config = self.load_config();
        let mut cells = GateCells::default();
        for (cell, devs) in &config.cell_devices {
            cells.add_devices(cell, devs).expect("gate add_devices");
        }
        for dc in &config.pdk.device_classes {
            cells.add_class(&dc.nmos.cell, "mosfet").expect("nmos");
            cells.add_class(&dc.pmos.cell, "mosfet").expect("pmos");
        }
        for rc in &config.pdk.resistor_classes {
            cells.add_class(&rc.cell, "resistor").expect("res");
        }
        for cc in &config.pdk.capacitor_classes {
            cells.add_class(&cc.cell, "capacitor").expect("cap");
            cells
                .add_class(&cc.extracted_cell, "capacitor")
                .expect("ext cap");
        }
        for dc in &config.pdk.diode_classes {
            cells.add_class(&dc.cell, "diode").expect("diode");
        }
        cells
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

/// Wire field number of `repeated Kept kept = 6` on `ledare.sim.Simulation`,
/// pinned independently of `batch_compile::bindings` so changing the decoder's
/// field number breaks both unit and CLI tests.
const EXPECTED_SIMULATION_KEPT_FIELD: u32 = 6;

fn attach_kept(sim: &mut Simulation, kept: &[Kept]) {
    sim.kept.extend(kept.iter().cloned());
}

fn port_inout(name: &str, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::Known(port::Direction::INOUT),
        role: EnumValue::Known(role),
        ..Default::default()
    }
}

fn vsource(name: &str, p: &str, n: &str, dc: f64, ac_mag: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
            p: p.to_string(),
            n: n.to_string(),
            value: MessageField::some(SourceValue {
                dc,
                ac_magnitude: ac_mag,
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn mosfet_dev(
    name: &str,
    d: &str,
    g: &str,
    s: &str,
    b: &str,
    polarity: Polarity,
    cell: &str,
    fingers: i32,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            polarity: EnumValue::Known(polarity),
            device_class: "core".to_string(),
            cell: cell.to_string(),
            finger_width_nm: 1000,
            length_nm: 500,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn pdk_resistor_dev(name: &str, a: &str, b: &str, body: &str, cell: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: body.to_string(),
            device_class: "poly".to_string(),
            cell: cell.to_string(),
            width_nm: 1000,
            length_nm: 2000,
            multiplier: 1,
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

fn pdk_capacitor_dev(name: &str, a: &str, b: &str, cell: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            device_class: "mim".to_string(),
            cell: cell.to_string(),
            width_nm: 5000,
            length_nm: 5000,
            multiplier: 1,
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

fn ideal_cap(name: &str, a: &str, b: &str, farads: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::IdealCapacitor(Box::new(IdealCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            farads,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn switch_dev(
    name: &str,
    a: &str,
    b: &str,
    cp: &str,
    cn: &str,
    on: f64,
    off: f64,
    threshold: f64,
    width: f64,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Switch(Box::new(Switch {
            a: a.to_string(),
            b: b.to_string(),
            cp: cp.to_string(),
            cn: cn.to_string(),
            on,
            off,
            threshold,
            width,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn vcvs_dev(name: &str, p: &str, n: &str, cp: &str, cn: &str, gain: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Vcvs(Box::new(Vcvs {
            p: p.to_string(),
            n: n.to_string(),
            cp: cp.to_string(),
            cn: cn.to_string(),
            gain,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn vccs_dev(name: &str, p: &str, n: &str, cp: &str, cn: &str, siemens: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Vccs(Box::new(Vccs {
            p: p.to_string(),
            n: n.to_string(),
            cp: cp.to_string(),
            cn: cn.to_string(),
            siemens,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Builds a fixture holding `Device.switch` (`B`, `R#control`, `G#control`), `Vcvs` (`E`),
/// and `Vccs` (`G`) both at top level and inside `DUT` beside MOSFETs.
fn switch_controlled_sources_fixture(pdk: RealPdk) -> Fixture {
    let dut = Module {
        name: "sw_ctrl_dut".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("vdd", port::Role::SUPPLY),
            port_inout("vss", port::Role::GROUND),
            port_inout("inp", port::Role::SIGNAL),
            port_inout("ctrl", port::Role::SIGNAL),
            port_inout("out", port::Role::SIGNAL),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "vdd".to_string(),
                "vss".to_string(),
                "inp".to_string(),
                "ctrl".to_string(),
                "out".to_string(),
                "sw_mid".to_string(),
                "e_mid".to_string(),
                "g_mid".to_string(),
            ],
            devices: vec![
                mosfet_dev(
                    "MP1",
                    "out",
                    "inp",
                    "vdd",
                    "vdd",
                    Polarity::PMOS,
                    pdk.pmos_cell(),
                    1,
                ),
                mosfet_dev(
                    "MN1",
                    "out",
                    "inp",
                    "vss",
                    "vss",
                    Polarity::NMOS,
                    pdk.nmos_cell(),
                    1,
                ),
                switch_dev("SW1", "out", "sw_mid", "ctrl", "vss", 1e3, 1e12, 0.5, 0.1),
                ideal_res("RSW_MID", "sw_mid", "vss", 10e3),
                vcvs_dev("E1", "e_mid", "vss", "sw_mid", "vss", 2.0),
                ideal_res("RE_MID", "e_mid", "vss", 10e3),
                vccs_dev("G1", "g_mid", "vss", "e_mid", "vss", 1e-3),
                ideal_res("RG_MID", "g_mid", "vss", 1e3),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let tb = Module {
        name: "bench_sw_ctrl_0000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "gnd".to_string(),
                "vdd".to_string(),
                "inp".to_string(),
                "ctrl".to_string(),
                "out".to_string(),
                "sw_out".to_string(),
                "e_out".to_string(),
                "g_out".to_string(),
            ],
            devices: vec![
                vsource("VDD", "vdd", "gnd", 1.8, 0.0),
                vsource("VIN", "inp", "gnd", 0.9, 1.0),
                vsource("VCTRL", "ctrl", "gnd", 1.0, 0.0),
                switch_dev("S1", "out", "sw_out", "ctrl", "gnd", 1e3, 1e12, 0.5, 0.1),
                ideal_res("RSW_OUT", "sw_out", "gnd", 10e3),
                vcvs_dev("EAMP", "e_out", "gnd", "out", "gnd", 1.5),
                ideal_res("RE_OUT", "e_out", "gnd", 10e3),
                vccs_dev("GGM", "g_out", "gnd", "inp", "gnd", 1e-3),
                ideal_res("RG_OUT", "g_out", "gnd", 1e3),
            ],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: "sw_ctrl_dut".to_string(),
                connections: [
                    ("vdd", "vdd"),
                    ("vss", "gnd"),
                    ("inp", "inp"),
                    ("ctrl", "ctrl"),
                    ("out", "out"),
                ]
                .into_iter()
                .map(|(k, v)| Connection {
                    port: k.to_string(),
                    net: v.to_string(),
                    ..Default::default()
                })
                .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    Fixture {
        testbench: MessageField::some(Package {
            top: "bench_sw_ctrl_0000".to_string(),
            modules: vec![dut, tb],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Builds a schematic fixture containing a hierarchical child (`DUT` -> `X1`),
/// MOSFETs, a PDK resistor, and a PDK diode.
fn rich_schematic_fixture(pdk: RealPdk, with_gradient_places: bool) -> Fixture {
    let child = Module {
        name: "stage_child".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("vdd", port::Role::SUPPLY),
            port_inout("vss", port::Role::GROUND),
            port_inout("inp", port::Role::SIGNAL),
            port_inout("out", port::Role::SIGNAL),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "vdd".to_string(),
                "vss".to_string(),
                "inp".to_string(),
                "mid".to_string(),
                "out".to_string(),
            ],
            devices: vec![
                mosfet_dev(
                    "MN1",
                    "mid",
                    "inp",
                    "vss",
                    "vss",
                    Polarity::NMOS,
                    pdk.nmos_cell(),
                    2,
                ),
                pdk_resistor_dev("RP1", "vdd", "mid", "vss", pdk.resistor_cell()),
                pdk_capacitor_dev("CMIM", "mid", "vss", pdk.cap_cell()),
                pdk_diode_dev("D1", "vss", "mid", pdk.diode_cell()),
                ideal_res("RLOAD", "mid", "out", 1e3),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let dut = Module {
        name: "amp_dut".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("vdd", port::Role::SUPPLY),
            port_inout("vss", port::Role::GROUND),
            port_inout("inp", port::Role::SIGNAL),
            port_inout("out", port::Role::SIGNAL),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "vdd".to_string(),
                "vss".to_string(),
                "inp".to_string(),
                "out".to_string(),
                "inner".to_string(),
            ],
            devices: vec![mosfet_dev(
                "MP1",
                "out",
                "inner",
                "vdd",
                "vdd",
                Polarity::PMOS,
                pdk.pmos_cell(),
                1,
            )],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "stage_child".to_string(),
                connections: [
                    ("vdd", "vdd"),
                    ("vss", "vss"),
                    ("inp", "inp"),
                    ("out", "inner"),
                ]
                .into_iter()
                .map(|(k, v)| Connection {
                    port: k.to_string(),
                    net: v.to_string(),
                    ..Default::default()
                })
                .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let tb = Module {
        name: "bench_000000000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "gnd".to_string(),
                "vdd".to_string(),
                "inp".to_string(),
                "out".to_string(),
            ],
            devices: vec![
                vsource("VDD", "vdd", "gnd", 1.8, 0.0),
                vsource("VIN", "inp", "gnd", 0.9, 1.0),
                ideal_cap("CLOAD", "out", "gnd", 1e-12),
            ],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: "amp_dut".to_string(),
                connections: [
                    ("vdd", "vdd"),
                    ("vss", "gnd"),
                    ("inp", "inp"),
                    ("out", "out"),
                ]
                .into_iter()
                .map(|(k, v)| Connection {
                    port: k.to_string(),
                    net: v.to_string(),
                    ..Default::default()
                })
                .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let mut annotated = Vec::new();
    if with_gradient_places {
        annotated.push(Annotated {
            module: "amp_dut".to_string(),
            places: MessageField::some(Places {
                places: vec![
                    Place {
                        device: "MP1".to_string(),
                        polarity: "pmos".to_string(),
                        x: qty(1.0, "um"),
                        y: qty(2.0, "um"),
                        ..Default::default()
                    },
                    Place {
                        device: "X1/MN1".to_string(),
                        polarity: "nmos".to_string(),
                        x: qty(3.0, "um"),
                        y: qty(4.0, "um"),
                        ..Default::default()
                    },
                    Place {
                        device: "X1/MN1".to_string(),
                        polarity: "nmos".to_string(),
                        x: qty(5.0, "um"),
                        y: qty(4.0, "um"),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        });
    }

    Fixture {
        testbench: MessageField::some(Package {
            top: "bench_000000000000".to_string(),
            modules: vec![child, dut, tb],
            ..Default::default()
        }),
        annotated,
        ..Default::default()
    }
}

/// Builds a post-layout fixture with a `Cards` extracted body, annotated
/// schematic, places, units, stress scale (when `stress_scale` is `Some`),
/// parasitic R/C cards, and both `XX1.mid` and wire node `XX1.mid.n0`.
fn extracted_fixture(pdk: RealPdk, stress_scale: Option<f64>, unit_device_label: &str) -> Fixture {
    let mos_params: Vec<cards::Parameter> = match pdk {
        RealPdk::Sky130A => vec![
            cards::Parameter {
                name: "w".to_string(),
                value: "1".to_string(),
                ..Default::default()
            },
            cards::Parameter {
                name: "l".to_string(),
                value: "0.5".to_string(),
                ..Default::default()
            },
        ],
        RealPdk::Gf180McuD => vec![
            cards::Parameter {
                name: "w".to_string(),
                value: "1u".to_string(),
                ..Default::default()
            },
            cards::Parameter {
                name: "l".to_string(),
                value: "0.5u".to_string(),
                ..Default::default()
            },
            cards::Parameter {
                name: "sa".to_string(),
                value: "0.48u".to_string(),
                ..Default::default()
            },
            cards::Parameter {
                name: "sb".to_string(),
                value: "0.48u".to_string(),
                ..Default::default()
            },
        ],
    };

    let res_params: Vec<cards::Parameter> = match pdk {
        RealPdk::Sky130A => vec![cards::Parameter {
            name: "l".to_string(),
            value: "2".to_string(),
            ..Default::default()
        }],
        RealPdk::Gf180McuD => vec![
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
    };

    let cap_params: Vec<cards::Parameter> = match pdk {
        RealPdk::Sky130A => vec![
            cards::Parameter {
                name: "w".to_string(),
                value: "5".to_string(),
                ..Default::default()
            },
            cards::Parameter {
                name: "l".to_string(),
                value: "5".to_string(),
                ..Default::default()
            },
        ],
        RealPdk::Gf180McuD => vec![
            cards::Parameter {
                name: "c_width".to_string(),
                value: "5u".to_string(),
                ..Default::default()
            },
            cards::Parameter {
                name: "c_length".to_string(),
                value: "5u".to_string(),
                ..Default::default()
            },
        ],
    };

    let diode_card = match pdk {
        RealPdk::Sky130A => cards::Card {
            name: "XD1".to_string(),
            element: Some(cards::card::Element::Device(Box::new(cards::Device {
                cell: pdk.diode_cell().to_string(),
                nets: vec!["vss".to_string(), "XX1.mid".to_string()],
                parameters: vec![
                    cards::Parameter {
                        name: "area".to_string(),
                        value: "1".to_string(),
                        ..Default::default()
                    },
                    cards::Parameter {
                        name: "perim".to_string(),
                        value: "4".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        },
        RealPdk::Gf180McuD => cards::Card {
            name: "DD1".to_string(),
            element: Some(cards::card::Element::Device(Box::new(cards::Device {
                cell: pdk.diode_cell().to_string(),
                nets: vec!["vss".to_string(), "XX1.mid".to_string()],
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
    };

    let dut_cards = Cards {
        cards: vec![
            cards::Card {
                name: "X0".to_string(),
                element: Some(cards::card::Element::Device(Box::new(cards::Device {
                    cell: pdk.nmos_cell().to_string(),
                    nets: vec![
                        "XX1.mid".to_string(),
                        "inp".to_string(),
                        "vss".to_string(),
                        "vss".to_string(),
                    ],
                    parameters: mos_params,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            cards::Card {
                name: "X1".to_string(),
                element: Some(cards::card::Element::Device(Box::new(cards::Device {
                    cell: pdk.resistor_cell().to_string(),
                    nets: vec![
                        "vdd".to_string(),
                        "XX1.mid.n0".to_string(),
                        "vss".to_string(),
                    ],
                    parameters: res_params,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            cards::Card {
                name: "X2".to_string(),
                element: Some(cards::card::Element::Device(Box::new(cards::Device {
                    cell: pdk.extracted_cap_cell().to_string(),
                    nets: vec!["out".to_string(), "vss".to_string()],
                    parameters: cap_params,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            diode_card,
            // Parasitic R and C cards (must not appear in ListedDevice; wire
            // node XX1.mid.n0 must not appear in Bindings.part_nets).
            cards::Card {
                name: "R0".to_string(),
                element: Some(cards::card::Element::Resistor(Box::new(cards::Ideal {
                    nets: vec!["XX1.mid".to_string(), "XX1.mid.n0".to_string()],
                    value: "10".to_string(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            cards::Card {
                name: "C0".to_string(),
                element: Some(cards::card::Element::Capacitor(Box::new(cards::Ideal {
                    nets: vec!["XX1.mid".to_string(), "vss".to_string()],
                    value: "1f".to_string(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            cards::Card {
                name: "R1".to_string(),
                element: Some(cards::card::Element::Resistor(Box::new(cards::Ideal {
                    nets: vec!["XX1.mid".to_string(), "out".to_string()],
                    value: "100".to_string(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let dut = Module {
        name: "dut_extracted".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("vdd", port::Role::SUPPLY),
            port_inout("vss", port::Role::GROUND),
            port_inout("inp", port::Role::SIGNAL),
            port_inout("out", port::Role::SIGNAL),
        ],
        body: Some(module::Body::Cards(Box::new(dut_cards))),
        ..Default::default()
    };

    let schem_child = Module {
        name: "schem_child".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("vdd", port::Role::SUPPLY),
            port_inout("vss", port::Role::GROUND),
            port_inout("inp", port::Role::SIGNAL),
            port_inout("out", port::Role::SIGNAL),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "vdd".to_string(),
                "vss".to_string(),
                "inp".to_string(),
                "mid".to_string(),
                "out".to_string(),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let schem_top = Module {
        name: "dut_extracted".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: dut.ports.clone(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "vdd".to_string(),
                "vss".to_string(),
                "inp".to_string(),
                "out".to_string(),
            ],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "schem_child".to_string(),
                connections: [
                    ("vdd", "vdd"),
                    ("vss", "vss"),
                    ("inp", "inp"),
                    ("out", "out"),
                ]
                .into_iter()
                .map(|(k, v)| Connection {
                    port: k.to_string(),
                    net: v.to_string(),
                    ..Default::default()
                })
                .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let tb = Module {
        name: "bench_ext_000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "gnd".to_string(),
                "vdd".to_string(),
                "inp".to_string(),
                "out".to_string(),
            ],
            devices: vec![
                vsource("VDD", "vdd", "gnd", 1.8, 0.0),
                vsource("VIN", "inp", "gnd", 0.9, 1.0),
            ],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: "dut_extracted".to_string(),
                connections: [
                    ("vdd", "vdd"),
                    ("vss", "gnd"),
                    ("inp", "inp"),
                    ("out", "out"),
                ]
                .into_iter()
                .map(|(k, v)| Connection {
                    port: k.to_string(),
                    net: v.to_string(),
                    ..Default::default()
                })
                .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    Fixture {
        testbench: MessageField::some(Package {
            top: "bench_ext_000000".to_string(),
            modules: vec![dut, tb],
            ..Default::default()
        }),
        annotated: vec![Annotated {
            module: "dut_extracted".to_string(),
            places: MessageField::some(Places {
                places: vec![Place {
                    device: "X1.MN1".to_string(),
                    polarity: "nmos".to_string(),
                    x: qty(1.0, "um"),
                    y: qty(2.0, "um"),
                    instance: "X0".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            units: MessageField::some(Units {
                units: vec![
                    Unit {
                        instance: "X0".to_string(),
                        device: unit_device_label.to_string(),
                        cell: pdk.nmos_cell().to_string(),
                        index: 0,
                        ..Default::default()
                    },
                    Unit {
                        instance: "X1".to_string(),
                        device: "X1.RP1".to_string(),
                        cell: pdk.resistor_cell().to_string(),
                        index: 0,
                        ..Default::default()
                    },
                    Unit {
                        instance: "X2".to_string(),
                        device: "X1.CMIM".to_string(),
                        cell: pdk.cap_cell().to_string(),
                        index: 0,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            stress_scale,
            schematic: MessageField::some(Package {
                top: "dut_extracted".to_string(),
                modules: vec![schem_child, schem_top],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Builds a metered testbench matching `signoff_measure::transform::metered`
/// (hot carriers, channels, and electromigration): top-level `METERED0` NMOS,
/// `METERED1` PMOS, and `METERED2` PDK resistor beside 0 V `VMETERED<k>_<pin>`
/// sources and dotted top-level net `"DUT.X1.mid"`.
fn metered_fixture(pdk: RealPdk) -> Fixture {
    let tb = Module {
        name: "metered_000000000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "gnd".to_string(),
                "vdd".to_string(),
                "inp".to_string(),
                "out".to_string(),
                "DUT.X1.mid".to_string(),
                "metered0_d".to_string(),
                "metered0_g".to_string(),
                "metered0_s".to_string(),
                "metered0_b".to_string(),
                "metered1_d".to_string(),
                "metered1_g".to_string(),
                "metered1_s".to_string(),
                "metered1_b".to_string(),
                "metered2_a".to_string(),
                "metered2_b".to_string(),
                "metered2_sub".to_string(),
            ],
            devices: vec![
                vsource("VDD", "vdd", "gnd", 1.8, 0.0),
                vsource("VIN", "inp", "gnd", 0.9, 1.0),
                vsource("VMETERED0_d", "DUT.X1.mid", "metered0_d", 0.0, 0.0),
                vsource("VMETERED0_g", "inp", "metered0_g", 0.0, 0.0),
                vsource("VMETERED0_s", "gnd", "metered0_s", 0.0, 0.0),
                vsource("VMETERED0_b", "gnd", "metered0_b", 0.0, 0.0),
                mosfet_dev(
                    "METERED0",
                    "metered0_d",
                    "metered0_g",
                    "metered0_s",
                    "metered0_b",
                    Polarity::NMOS,
                    pdk.nmos_cell(),
                    1,
                ),
                vsource("VMETERED1_d", "out", "metered1_d", 0.0, 0.0),
                vsource("VMETERED1_g", "DUT.X1.mid", "metered1_g", 0.0, 0.0),
                vsource("VMETERED1_s", "vdd", "metered1_s", 0.0, 0.0),
                vsource("VMETERED1_b", "vdd", "metered1_b", 0.0, 0.0),
                mosfet_dev(
                    "METERED1",
                    "metered1_d",
                    "metered1_g",
                    "metered1_s",
                    "metered1_b",
                    Polarity::PMOS,
                    pdk.pmos_cell(),
                    1,
                ),
                vsource("VMETERED2_a", "vdd", "metered2_a", 0.0, 0.0),
                vsource("VMETERED2_b", "DUT.X1.mid", "metered2_b", 0.0, 0.0),
                vsource("VMETERED2_sub", "gnd", "metered2_sub", 0.0, 0.0),
                pdk_resistor_dev(
                    "METERED2",
                    "metered2_a",
                    "metered2_b",
                    "metered2_sub",
                    pdk.resistor_cell(),
                ),
                ideal_res("RLOAD", "out", "gnd", 1e3),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Fixture {
        testbench: MessageField::some(Package {
            top: "metered_000000000000".to_string(),
            modules: vec![tb],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Builds a held-devices testbench matching `signoff_measure::transform::held_devices`
/// (electromigration): top-level `D0` NMOS, `D1` PDK resistor, and `D2` PDK
/// diode held at fixed terminal voltages by `V<k>_<pin>` DC voltage sources.
fn held_devices_fixture(pdk: RealPdk) -> Fixture {
    let tb = Module {
        name: "currents_000000000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "gnd".to_string(),
                "n0_d".to_string(),
                "n0_g".to_string(),
                "n0_s".to_string(),
                "n0_b".to_string(),
                "n1_a".to_string(),
                "n1_b".to_string(),
                "n1_sub".to_string(),
                "n2_a".to_string(),
                "n2_c".to_string(),
            ],
            devices: vec![
                vsource("V0_d", "n0_d", "gnd", 0.9, 0.0),
                vsource("V0_g", "n0_g", "gnd", 0.7, 0.0),
                vsource("V0_s", "n0_s", "gnd", 0.0, 0.0),
                vsource("V0_b", "n0_b", "gnd", 0.0, 0.0),
                mosfet_dev(
                    "D0",
                    "n0_d",
                    "n0_g",
                    "n0_s",
                    "n0_b",
                    Polarity::NMOS,
                    pdk.nmos_cell(),
                    1,
                ),
                vsource("V1_a", "n1_a", "gnd", 1.8, 0.0),
                vsource("V1_b", "n1_b", "gnd", 0.9, 0.0),
                vsource("V1_sub", "n1_sub", "gnd", 0.0, 0.0),
                pdk_resistor_dev("D1", "n1_a", "n1_b", "n1_sub", pdk.resistor_cell()),
                vsource("V2_a", "n2_a", "gnd", 0.0, 0.0),
                vsource("V2_c", "n2_c", "gnd", 0.9, 0.0),
                pdk_diode_dev("D2", "n2_a", "n2_c", pdk.diode_cell()),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Fixture {
        testbench: MessageField::some(Package {
            top: "currents_000000000000".to_string(),
            modules: vec![tb],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Builds a passive MIM capacitor AC symmetry bench on `pdk` (two matched
/// `PdkCapacitor` units driven by an AC voltage source).
fn symmetry_cap_ac_fixture(pdk: RealPdk) -> Fixture {
    let tb = Module {
        name: "sym_cap_000000000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["gnd".to_string(), "exc".to_string()],
            devices: vec![
                vsource("V1", "exc", "gnd", 0.0, 1.0),
                pdk_capacitor_dev("C1", "exc", "gnd", pdk.cap_cell()),
                pdk_capacitor_dev("C2", "exc", "gnd", pdk.cap_cell()),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Fixture {
        testbench: MessageField::some(Package {
            top: "sym_cap_000000000000".to_string(),
            modules: vec![tb],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[derive(Clone)]
struct SimCase {
    invocation: String,
    position: u32,
    fixture: usize,
    condition: Condition,
    simulation: Simulation,
    kept: Vec<Kept>,
    estimates: Vec<u32>,
}

#[derive(Clone)]
struct StageCase {
    fixtures: Vec<Fixture>,
    estimates: Vec<TakenEstimate>,
    simulations: Vec<SimCase>,
}

struct CompiledStageSnap {
    compiled: Compiled,
    next_state: CompileState,
    requests: BTreeMap<String, BTreeMap<String, NgspiceSessionRequest>>,
    plots: BTreeMap<String, BTreeSet<String>>,
}

fn gate_role_of(role: &str) -> GateRole {
    match role {
        "op" => GateRole::Op,
        "dc" => GateRole::Dc,
        "ac" => GateRole::Ac,
        "tran" => GateRole::Tran,
        "noise" => GateRole::Noise,
        "noise_totals" => GateRole::NoiseTotals,
        "capture" => GateRole::Capture,
        other => panic!("unexpected plot role {other:?}"),
    }
}

/// Cross-checks every vector `Table` entry and every `ListedDevice` of `req`
/// against both `ngspice_convert` validators and Step 6's independent resolver
/// (`//ledare/spec/gate:resolve`, `pool_gate_resolve::Deck`).
fn assert_request_matches_gate_resolver(
    req: &NgspiceSessionRequest,
    gate_cells: &GateCells,
    context: &str,
) {
    let gate_deck = GateDeck::parse(&req.deck)
        .unwrap_or_else(|err| panic!("{context}: pool_gate_resolve::Deck::parse failed: {err}"));

    let mut roles_checked = BTreeSet::new();
    for out in &req.outputs {
        if out.kind.as_known() == Some(ngspice_output::Kind::PLOT) {
            let table = &req.tables[out.table as usize];
            CompiledTable::from_proto(&out.role, table)
                .unwrap_or_else(|err| panic!("{context}: CompiledTable invalid: {err}"));
            if roles_checked.insert(out.role.clone()) {
                let gate_role = gate_role_of(&out.role);
                for named in &table.vectors {
                    let vec_proto = named.vector.as_option().expect("Named.vector");
                    let resolved = gate_deck
                        .vector(gate_cells, gate_role, &named.ngspice)
                        .unwrap_or_else(|err| {
                            panic!(
                                "{context}: pool_gate_resolve refused vector {:?} in role {}: {err}",
                                named.ngspice, out.role
                            )
                        });
                    assert_eq!(
                        vec_proto.quantity, resolved.identity.quantity,
                        "{context}: quantity mismatch for {:?} in role {}",
                        named.ngspice, out.role
                    );
                    assert_eq!(
                        vec_proto.path, resolved.identity.path,
                        "{context}: path mismatch for {:?} in role {}",
                        named.ngspice, out.role
                    );
                    assert_eq!(
                        vec_proto.kind, resolved.kind,
                        "{context}: kind mismatch for {:?} in role {}",
                        named.ngspice, out.role
                    );
                    assert_eq!(
                        vec_proto.unit,
                        pool_gate_resolve::unit(resolved.kind),
                        "{context}: unit mismatch for {:?} in role {}",
                        named.ngspice,
                        out.role
                    );
                }
            }
        }
    }
    assert_eq!(
        roles_checked.len(),
        req.tables.len(),
        "{context}: every table must be referenced by a PLOT output"
    );

    DeviceTable::from_proto(&req.devices)
        .unwrap_or_else(|err| panic!("{context}: DeviceTable invalid: {err}"));
    for listed in &req.devices {
        let card = gate_deck
            .device(gate_cells, &listed.ngspice)
            .unwrap_or_else(|err| {
                panic!(
                    "{context}: pool_gate_resolve refused device {:?}: {err}",
                    listed.ngspice
                )
            });
        assert_eq!(
            listed.card, card.card,
            "{context}: card mismatch for device {:?}",
            listed.ngspice
        );
        assert_eq!(
            listed.piece, card.piece,
            "{context}: piece mismatch for device {:?}",
            listed.ngspice
        );
        assert_eq!(
            listed.device_class, card.device_class,
            "{context}: device_class mismatch for device {:?}",
            listed.ngspice
        );
    }
}

/// One SPICE card parsed independently from a legacy deck's text.
struct IndependentCard {
    /// Written SPICE card name (`XM1_f0_1`, `VVIN`, `DD1`, ...).
    name: String,
    /// Target subcircuit/cell name for `X` cards, `None` for primitives.
    target: Option<String>,
    /// Positional tokens between the card name and parameters/target (terminal
    /// nodes for primitives and `X` cards; used to recognize auxiliary
    /// threshold-gradient gate-shift `V` cards).
    nodes: Vec<String>,
    /// Independent Ledare card component from `pool_gate_resolve::card_ids`.
    gate_id: String,
}

/// Independent scope-card index parsed directly from a legacy deck's text using
/// `pool_gate_resolve::card_ids` (no code shared with `batch_compile::bindings`
/// or `batch_compile::deck_tables`).
struct IndependentScope {
    cards: Vec<IndependentCard>,
}

impl IndependentScope {
    fn find_card(&self, spice_name: &str) -> Option<&IndependentCard> {
        self.cards
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(spice_name))
    }
}

fn parse_deck_scopes_independently(
    deck_text: &str,
) -> (IndependentScope, HashMap<String, IndependentScope>) {
    let mut joined: Vec<String> = Vec::new();
    for (idx, raw) in deck_text.split('\n').enumerate() {
        if idx == 0 {
            continue;
        }
        let line = raw.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix('+') {
            let last = joined.last_mut().expect("continuation of card");
            last.push(' ');
            last.push_str(rest);
        } else {
            joined.push(line.to_string());
        }
    }

    type RawCard = (String, Option<String>, Vec<String>);
    let mut top_raw: Vec<RawCard> = Vec::new();
    let mut subckts_raw: HashMap<String, Vec<RawCard>> = HashMap::new();
    let mut cur_subckt: Option<String> = None;
    let mut in_control = false;

    for line in &joined {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if in_control {
            if lower.starts_with(".endc") {
                in_control = false;
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        if lower.starts_with(".control") {
            in_control = true;
            continue;
        }
        let words: Vec<&str> = trimmed
            .split_whitespace()
            .take_while(|w| !w.starts_with('$') && !w.starts_with(';'))
            .collect();
        if words.is_empty() {
            continue;
        }
        if lower.starts_with(".subckt") {
            let name = words[1].to_ascii_lowercase();
            subckts_raw.entry(name.clone()).or_default();
            cur_subckt = Some(name);
            continue;
        }
        if lower.starts_with(".ends") {
            cur_subckt = None;
            continue;
        }
        if trimmed.starts_with('.') {
            continue;
        }
        let card_name = words[0].to_string();
        let positional: Vec<String> = words
            .iter()
            .skip(1)
            .take_while(|w| !w.contains('='))
            .map(|s| (*s).to_string())
            .collect();
        let (target, nodes) = if card_name.starts_with(['X', 'x']) {
            let mut nodes = positional;
            let target = nodes.pop();
            (target, nodes)
        } else {
            (None, positional)
        };
        match &cur_subckt {
            Some(sub) => subckts_raw
                .get_mut(sub)
                .unwrap()
                .push((card_name, target, nodes)),
            None => top_raw.push((card_name, target, nodes)),
        }
    }

    let finalize = |raw: Vec<RawCard>| -> IndependentScope {
        let names: Vec<&str> = raw.iter().map(|(n, _, _)| n.as_str()).collect();
        let ids = gate_card_ids(&names);
        IndependentScope {
            cards: raw
                .into_iter()
                .zip(ids)
                .map(|((name, target, nodes), gate_id)| IndependentCard {
                    name,
                    target,
                    nodes,
                    gate_id,
                })
                .collect(),
        }
    };

    let top = finalize(top_raw);
    let subckts = subckts_raw
        .into_iter()
        .map(|(k, v)| (k, finalize(v)))
        .collect();
    (top, subckts)
}

fn module_has_places(fixture: &Fixture, module_name: &str) -> bool {
    fixture
        .annotated
        .iter()
        .find(|a| a.module == module_name)
        .and_then(|a| a.places.as_option())
        .is_some()
}

/// Maps every device in a `Netlist` module to its emitted card(s) in `scope`
/// by walking the scope's cards positionally — without replaying `Names::alloc`
/// or assuming literal `<name>_f0` names for gradient-split fingers.
fn map_netlist_device_cards<'a>(
    module: &Module,
    nl: &'a Netlist,
    scope: &'a IndependentScope,
    in_placed_subtree: bool,
    sim_case: &SimCase,
    config: &PdkConfig,
) -> HashMap<&'a str, Vec<&'a IndependentCard>> {
    let canonicalized = !sim_case.simulation.drives.is_empty();
    let splits_mosfets = in_placed_subtree && sim_case.condition.gradient.as_option().is_some();

    let mut insts: Vec<&Instance> = nl.instances.iter().collect();
    let mut devs: Vec<&Device> = nl.devices.iter().collect();
    if canonicalized {
        insts.sort_by(|a, b| a.name.cmp(&b.name));
        devs.sort_by(|a, b| a.name.cmp(&b.name));
    }

    let mut cursor = 0usize;
    // Each switch's control's resistor `R<name>#control`, then each one's
    // source `G<name>#control`, in the devices' order, before every other
    // card of the module.
    let switches: Vec<&Device> = devs
        .iter()
        .copied()
        .filter(|d| matches!(d.kind, Some(device::Kind::Switch(_))))
        .collect();
    for letter in ['R', 'G'] {
        for sw in &switches {
            let expected = format!("{letter}{}#control", sw.name);
            let card = scope.cards.get(cursor).unwrap_or_else(|| {
                panic!("in {}: missing switch control card {expected}", module.name)
            });
            cursor += 1;
            assert!(
                card.name.eq_ignore_ascii_case(&expected),
                "in {}: expected switch control card {expected}, found {}",
                module.name,
                card.name
            );
        }
    }
    for inst in &insts {
        let card = scope
            .cards
            .get(cursor)
            .unwrap_or_else(|| panic!("missing instance card X{} in {}", inst.name, module.name));
        cursor += 1;
        assert!(
            card.name.eq_ignore_ascii_case(&format!("X{}", inst.name)),
            "in {}: expected instance card X{}, found {}",
            module.name,
            inst.name,
            card.name
        );
    }

    let mut by_dev: HashMap<&'a str, Vec<&'a IndependentCard>> = HashMap::with_capacity(devs.len());
    for dev in devs {
        let sname = independent_device_spice_name(dev, config);
        if splits_mosfets && let Some(device::Kind::Mosfet(m)) = &dev.kind {
            let count = (i64::from(m.fingers) * i64::from(m.multiplier)) as usize;
            let expected_letter = sname.chars().next().unwrap().to_ascii_lowercase();
            let mut dev_cards = Vec::with_capacity(count);
            for f in 0..count {
                let card = scope.cards.get(cursor).unwrap_or_else(|| {
                    panic!(
                        "in {}: missing split finger {f} for MOSFET {}",
                        module.name, dev.name
                    )
                });
                cursor += 1;
                let card_lower = card.name.to_ascii_lowercase();
                assert_eq!(
                    card_lower.chars().next(),
                    Some(expected_letter),
                    "in {}: split card {} wrong element letter for {}",
                    module.name,
                    card.name,
                    dev.name
                );
                let expected_base = format!("{}_f{f}", sname.to_ascii_lowercase());
                let suffix = card_lower.strip_prefix(&expected_base).unwrap_or_else(|| {
                    panic!(
                        "in {}: split card {} does not start with {expected_base}",
                        module.name, card.name
                    )
                });
                assert!(
                    suffix.is_empty()
                        || suffix
                            .strip_prefix('_')
                            .is_some_and(|digits| !digits.is_empty()
                                && digits.chars().all(|c| c.is_ascii_digit())),
                    "in {}: unexpected collision suffix on split card {} (base {expected_base})",
                    module.name,
                    card.name
                );
                if expected_letter == 'x' {
                    assert!(
                        card.target
                            .as_deref()
                            .is_some_and(|t| t.eq_ignore_ascii_case(&m.cell)),
                        "in {}: split card {} target {:?} != cell {}",
                        module.name,
                        card.name,
                        card.target,
                        m.cell
                    );
                }
                dev_cards.push(card);

                // Skip the auxiliary threshold-gradient gate-shift `V` source
                // emitted immediately after a shifted finger card, recognized
                // structurally by sharing the finger's shifted gate node.
                if let Some(next) = scope.cards.get(cursor)
                    && next.name.starts_with(['V', 'v'])
                    && next.nodes.len() >= 2
                    && card.nodes.len() >= 2
                    && next.nodes[1].eq_ignore_ascii_case(&card.nodes[1])
                    && next
                        .name
                        .to_ascii_lowercase()
                        .starts_with(&format!("v{card_lower}_gradient"))
                {
                    cursor += 1;
                }
            }
            by_dev.insert(dev.name.as_str(), dev_cards);
        } else if matches!(dev.kind, Some(device::Kind::Switch(_))) {
            // A switch's own card, its behavioural current source `B<name>`,
            // in its place; its control's cards come first (above).
            let sw_card = scope
                .cards
                .get(cursor)
                .unwrap_or_else(|| panic!("in {}: missing switch card {sname}", module.name));
            cursor += 1;
            assert!(
                sw_card.name.eq_ignore_ascii_case(&sname),
                "in {}: expected switch card {sname}, found {}",
                module.name,
                sw_card.name
            );
            by_dev.insert(dev.name.as_str(), vec![sw_card]);
        } else {
            let card = scope
                .cards
                .get(cursor)
                .unwrap_or_else(|| panic!("in {}: missing device card {sname}", module.name));
            cursor += 1;
            assert!(
                card.name.eq_ignore_ascii_case(&sname),
                "in {}: expected device card {sname}, found {}",
                module.name,
                card.name
            );
            by_dev.insert(dev.name.as_str(), vec![card]);
        }
    }
    assert_eq!(
        cursor,
        scope.cards.len(),
        "in {}: positional card walk left {} unmapped cards",
        module.name,
        scope.cards.len().saturating_sub(cursor)
    );
    by_dev
}

fn independent_device_spice_name(dev: &Device, config: &PdkConfig) -> String {
    let prefix = match dev.kind.as_ref().expect("device kind") {
        device::Kind::Mosfet(_) => {
            if config.simulation.mosfet_form.as_known() == Some(simulation::MosfetForm::SUBCIRCUIT)
            {
                "X"
            } else {
                "M"
            }
        }
        device::Kind::PdkResistor(_) | device::Kind::PdkCapacitor(_) => "X",
        device::Kind::PdkDiode(d) => {
            let subckt = config
                .pdk
                .diode_classes
                .iter()
                .find(|c| c.cell == d.cell)
                .expect("diode class")
                .spice
                .as_option()
                .expect("diode spice")
                .subcircuit;
            if subckt { "X" } else { "D" }
        }
        device::Kind::IdealResistor(_) => "R",
        device::Kind::IdealCapacitor(_) => "C",
        device::Kind::IdealInductor(_) => "L",
        device::Kind::VoltageSource(_) => "V",
        device::Kind::CurrentSource(_) => "I",
        device::Kind::Vcvs(_) => "E",
        device::Kind::Vccs(_) => "G",
        device::Kind::Switch(_) => "B",
    };
    format!("{prefix}{}", dev.name)
}

fn independent_resolve_voltage_node(
    gate_deck: &GateDeck,
    gate_cells: &GateCells,
    flat_node_lower: &str,
) -> Vec<String> {
    if let Ok(res) = gate_deck.vector(gate_cells, GateRole::Op, &format!("v({flat_node_lower})")) {
        return res.identity.path;
    }
    if let Ok(res) = gate_deck.vector(
        gate_cells,
        GateRole::Capture,
        &format!("v({flat_node_lower})"),
    ) {
        return res.identity.path;
    }
    gate_deck
        .vector(gate_cells, GateRole::Op, flat_node_lower)
        .unwrap_or_else(|e| panic!("independent node resolution failed for {flat_node_lower}: {e}"))
        .identity
        .path
}

/// Independently derives the complete expected `Bindings` record (`probes`,
/// `nets`, `sources`, `kept`, `parts`, `part_nets` — every name, path, vector,
/// and exact order) from the neutral `Fixture`/`SimCase` and the legacy deck
/// text using `pool_gate_resolve::{Deck, card_ids, unit}` alone.
fn independent_expected_bindings(
    config: &PdkConfig,
    gate_cells: &GateCells,
    fixture: &Fixture,
    sim_case: &SimCase,
    legacy_deck: &str,
) -> Bindings {
    let gate_deck = GateDeck::parse(legacy_deck).expect("independent GateDeck::parse");
    let (top_scope, subckt_scopes) = parse_deck_scopes_independently(legacy_deck);

    let pkg = fixture.testbench.as_option().expect("fixture.testbench");
    let modules: HashMap<&str, &Module> =
        pkg.modules.iter().map(|m| (m.name.as_str(), m)).collect();
    let top_mod = modules[pkg.top.as_str()];
    let Some(module::Body::Netlist(top_nl)) = &top_mod.body else {
        panic!("top module must be a Netlist");
    };

    // 1. Probes (in `simulation.probes` order).
    let mut probes = Vec::with_capacity(sim_case.simulation.probes.len());
    for probe in &sim_case.simulation.probes {
        let mut cur_mod = top_mod;
        let mut rest: &str = probe.as_str();
        let mut name_parts: Vec<String> = Vec::new();
        let mut flat_insts: Vec<String> = Vec::new();

        loop {
            match &cur_mod.body {
                Some(module::Body::Netlist(nl)) => {
                    if nl.nets.iter().any(|n| n == rest) {
                        name_parts.push(rest.to_string());
                        let mut flat = flat_insts.clone();
                        flat.push(rest.to_ascii_lowercase());
                        let path = independent_resolve_voltage_node(
                            &gate_deck,
                            gate_cells,
                            &flat.join("."),
                        );
                        probes.push(Bound {
                            name: name_parts,
                            path,
                            ..Default::default()
                        });
                        break;
                    }
                    let (head, tail) = rest
                        .split_once('.')
                        .unwrap_or_else(|| panic!("cannot split probe {probe:?} at {rest:?}"));
                    let inst = nl
                        .instances
                        .iter()
                        .find(|i| i.name == head)
                        .unwrap_or_else(|| panic!("no instance {head:?} in {}", cur_mod.name));
                    name_parts.push(head.to_string());
                    flat_insts.push(format!("x{}", head.to_ascii_lowercase()));
                    cur_mod = modules[inst.module.as_str()];
                    rest = tail;
                }
                Some(module::Body::Cards(_)) => {
                    // Check schematic hierarchy first (e.g. `X1.mid` -> `XX1.mid`),
                    // else treat `rest` as a literal extracted node (e.g. `XX1.mid`).
                    let ann = fixture.annotated.iter().find(|a| a.module == cur_mod.name);
                    let mut extracted_node = rest.to_string();
                    let mut schem_names: Vec<String> = vec![rest.to_string()];
                    if let Some(schem_pkg) = ann.and_then(|a| a.schematic.as_option()) {
                        let smods: HashMap<&str, &Module> = schem_pkg
                            .modules
                            .iter()
                            .map(|m| (m.name.as_str(), m))
                            .collect();
                        let mut sm = smods[schem_pkg.top.as_str()];
                        let mut srest = rest;
                        let mut sprefix = String::new();
                        let mut snames = Vec::new();
                        let mut matched_schem = false;
                        while let Some(module::Body::Netlist(snl)) = &sm.body {
                            if snl.nets.iter().any(|n| n == srest) {
                                snames.push(srest.to_string());
                                extracted_node = format!("{sprefix}{srest}");
                                schem_names = snames;
                                matched_schem = true;
                                break;
                            }
                            if let Some((h, t)) = srest.split_once('.')
                                && let Some(sinst) = snl.instances.iter().find(|i| i.name == h)
                            {
                                snames.push(h.to_string());
                                sprefix.push_str(&format!("X{h}."));
                                sm = smods[sinst.module.as_str()];
                                srest = t;
                            } else {
                                break;
                            }
                        }
                        let _ = matched_schem;
                    }
                    name_parts.extend(schem_names);
                    let mut flat = flat_insts.clone();
                    flat.push(extracted_node.to_ascii_lowercase());
                    let path =
                        independent_resolve_voltage_node(&gate_deck, gate_cells, &flat.join("."));
                    probes.push(Bound {
                        name: name_parts,
                        path,
                        ..Default::default()
                    });
                    break;
                }
                None => panic!("module {} has no body", cur_mod.name),
            }
        }
    }

    // 2. Top-level non-ground nets (in `top_nl.nets` order), each resolved via GateDeck.
    let grounds: BTreeSet<&str> = top_mod
        .ports
        .iter()
        .filter(|p| p.role.as_known() == Some(port::Role::GROUND))
        .map(|p| p.name.as_str())
        .collect();
    let mut nets = Vec::new();
    for net in &top_nl.nets {
        if !grounds.contains(net.as_str()) {
            let path =
                independent_resolve_voltage_node(&gate_deck, gate_cells, &net.to_ascii_lowercase());
            nets.push(Bound {
                name: vec![net.clone()],
                path,
                ..Default::default()
            });
        }
    }

    // 3. Top-level voltage sources (in `top_nl.devices` order), resolved independently
    //    via BOTH `gate_deck.vector(i(v<name>))` AND `gate_deck.device(v<name>)`!
    let mut sources = Vec::new();
    for dev in &top_nl.devices {
        if matches!(dev.kind, Some(device::Kind::VoltageSource(_))) {
            let flat_src = format!("v{}", dev.name.to_ascii_lowercase());
            let vec_res = gate_deck
                .vector(gate_cells, GateRole::Op, &format!("i({flat_src})"))
                .unwrap_or_else(|e| panic!("gate_deck.vector(i({flat_src})): {e}"));
            let dev_res = gate_deck
                .device(gate_cells, &flat_src)
                .unwrap_or_else(|e| panic!("gate_deck.device({flat_src}): {e}"));
            assert_eq!(vec_res.identity.path, dev_res.card);
            assert_eq!(dev_res.device_class, "source");
            sources.push(Bound {
                name: vec![dev.name.clone()],
                path: vec_res.identity.path,
                ..Default::default()
            });
        }
    }

    // 4. Kept vectors (in `sim_case.kept` order), each vector resolved through
    //    `gate_deck.vector(GateRole::Tran, "i(@<flat_dev>[id])")`!
    let mut kept = Vec::with_capacity(sim_case.kept.len());
    for item in &sim_case.kept {
        assert_eq!(item.quantity, "channel_current");
        let (leaf, insts) = item.device.split_last().expect("kept path non-empty");
        let mut cur_mod = top_mod;
        let mut cur_scope = &top_scope;
        let mut in_placed = module_has_places(fixture, &cur_mod.name);
        let mut flat_insts: Vec<String> = Vec::new();
        for inst_name in insts {
            let Some(module::Body::Netlist(nl)) = &cur_mod.body else {
                panic!("kept instance in non-netlist");
            };
            let inst = nl
                .instances
                .iter()
                .find(|i| i.name == *inst_name)
                .expect("kept instance");
            let spice_inst = format!("X{inst_name}");
            let card = cur_scope
                .find_card(&spice_inst)
                .expect("kept instance card");
            flat_insts.push(card.name.to_ascii_lowercase());
            cur_mod = modules[inst.module.as_str()];
            in_placed |= module_has_places(fixture, &cur_mod.name);
            cur_scope = &subckt_scopes[&card.target.as_ref().unwrap().to_ascii_lowercase()];
        }
        let cards_for_leaf: Vec<&IndependentCard> = match &cur_mod.body {
            Some(module::Body::Netlist(nl)) => {
                let mut by_dev =
                    map_netlist_device_cards(cur_mod, nl, cur_scope, in_placed, sim_case, config);
                by_dev
                    .remove(leaf.as_str())
                    .unwrap_or_else(|| panic!("kept dev {leaf} missing in {}", cur_mod.name))
            }
            Some(module::Body::Cards(_)) => {
                vec![cur_scope.find_card(leaf).expect("cards kept leaf")]
            }
            None => panic!("no body"),
        };
        let mut vectors = Vec::new();
        for card in cards_for_leaf {
            let mut prefix_parts = flat_insts.clone();
            prefix_parts.push(card.name.to_ascii_lowercase());
            if card.name.starts_with(['M', 'm']) {
                let flat = if flat_insts.is_empty() {
                    card.name.to_ascii_lowercase()
                } else {
                    format!("m.{}", prefix_parts.join("."))
                };
                let res = gate_deck
                    .vector(gate_cells, GateRole::Tran, &format!("i(@{flat}[id])"))
                    .expect("gate kept M vector");
                vectors.push(Vector {
                    quantity: res.identity.quantity,
                    path: res.identity.path,
                    kind: res.kind.to_string(),
                    unit: pool_gate_resolve::unit(res.kind).to_string(),
                    ..Default::default()
                });
            } else {
                let cell_lower = card.target.as_ref().expect("X target").to_ascii_lowercase();
                for cell_dev in &config.cell_devices[&cell_lower] {
                    if cell_dev.starts_with(['m', 'M']) {
                        let flat = format!(
                            "m.{}.{}",
                            prefix_parts.join("."),
                            cell_dev.to_ascii_lowercase()
                        );
                        let res = gate_deck
                            .vector(gate_cells, GateRole::Tran, &format!("i(@{flat}[id])"))
                            .expect("gate kept X vector");
                        vectors.push(Vector {
                            quantity: res.identity.quantity,
                            path: res.identity.path,
                            kind: res.kind.to_string(),
                            unit: pool_gate_resolve::unit(res.kind).to_string(),
                            ..Default::default()
                        });
                    }
                }
            }
        }
        kept.push(Vectors {
            vectors,
            ..Default::default()
        });
    }

    // 5 & 6. Parts and part_nets recursively under every top-level instance.
    #[allow(clippy::too_many_arguments)]
    fn walk_instance(
        module: &Module,
        scope: &IndependentScope,
        name_prefix: &[String],
        path_prefix: &[String],
        flat_insts: &[String],
        in_placed_parent: bool,
        fixture: &Fixture,
        sim_case: &SimCase,
        modules: &HashMap<&str, &Module>,
        subckt_scopes: &HashMap<String, IndependentScope>,
        config: &PdkConfig,
        gate_deck: &GateDeck,
        gate_cells: &GateCells,
        parts: &mut Vec<Bound>,
        part_nets: &mut Vec<Bound>,
    ) {
        let in_placed = in_placed_parent || module_has_places(fixture, &module.name);
        match &module.body {
            Some(module::Body::Netlist(nl)) => {
                let ports: BTreeSet<&str> = module.ports.iter().map(|p| p.name.as_str()).collect();
                for net in &nl.nets {
                    if !ports.contains(net.as_str()) {
                        let mut flat = flat_insts.to_vec();
                        flat.push(net.to_ascii_lowercase());
                        let path = independent_resolve_voltage_node(
                            gate_deck,
                            gate_cells,
                            &flat.join("."),
                        );
                        let mut name = name_prefix.to_vec();
                        name.push(net.clone());
                        part_nets.push(Bound {
                            name,
                            path,
                            ..Default::default()
                        });
                    }
                }
                let by_dev =
                    map_netlist_device_cards(module, nl, scope, in_placed, sim_case, config);
                for dev in &nl.devices {
                    let cards = &by_dev[dev.name.as_str()];
                    for card in cards {
                        let mut name = name_prefix.to_vec();
                        name.push(dev.name.clone());
                        let mut path = path_prefix.to_vec();
                        path.push(card.gate_id.clone());
                        // Also cross-check device card path via `gate_deck.device`!
                        let letter = card.name.chars().next().unwrap().to_ascii_lowercase();
                        if letter == 'x' {
                            let cell_lower = card.target.as_ref().unwrap().to_ascii_lowercase();
                            if let Some(first_dev) =
                                config.cell_devices.get(&cell_lower).and_then(|v| v.first())
                            {
                                let dlet = first_dev.chars().next().unwrap().to_ascii_lowercase();
                                let flat = format!(
                                    "{dlet}.{}.{}.{}",
                                    flat_insts.join("."),
                                    card.name.to_ascii_lowercase(),
                                    first_dev.to_ascii_lowercase()
                                );
                                let gcard = gate_deck
                                    .device(gate_cells, &flat)
                                    .unwrap_or_else(|e| panic!("gate_deck.device({flat}): {e}"));
                                assert_eq!(gcard.card, path);
                            }
                        } else {
                            let flat = format!(
                                "{letter}.{}.{}",
                                flat_insts.join("."),
                                card.name.to_ascii_lowercase()
                            );
                            let gcard = gate_deck
                                .device(gate_cells, &flat)
                                .unwrap_or_else(|e| panic!("gate_deck.device({flat}): {e}"));
                            assert_eq!(gcard.card, path);
                        }
                        parts.push(Bound {
                            name,
                            path,
                            ..Default::default()
                        });
                    }
                }
                for inst in &nl.instances {
                    let child_mod = modules[inst.module.as_str()];
                    let inst_card = scope
                        .find_card(&format!("X{}", inst.name))
                        .expect("child inst card");
                    let child_scope =
                        &subckt_scopes[&inst_card.target.as_ref().unwrap().to_ascii_lowercase()];
                    let mut child_name = name_prefix.to_vec();
                    child_name.push(inst.name.clone());
                    let mut child_path = path_prefix.to_vec();
                    child_path.push(inst_card.gate_id.clone());
                    let mut child_flat = flat_insts.to_vec();
                    child_flat.push(inst_card.name.to_ascii_lowercase());
                    parts.push(Bound {
                        name: child_name.clone(),
                        path: child_path.clone(),
                        ..Default::default()
                    });
                    walk_instance(
                        child_mod,
                        child_scope,
                        &child_name,
                        &child_path,
                        &child_flat,
                        in_placed,
                        fixture,
                        sim_case,
                        modules,
                        subckt_scopes,
                        config,
                        gate_deck,
                        gate_cells,
                        parts,
                        part_nets,
                    );
                }
            }
            Some(module::Body::Cards(_)) => {
                let mut seen = BTreeSet::new();
                let mut card_names = Vec::new();
                if let Some(ann) = fixture.annotated.iter().find(|a| a.module == module.name) {
                    if let Some(pl) = ann.places.as_option() {
                        for p in &pl.places {
                            if !p.instance.is_empty()
                                && seen.insert(p.instance.to_ascii_lowercase())
                            {
                                card_names.push(p.instance.as_str());
                            }
                        }
                    }
                    if let Some(un) = ann.units.as_option() {
                        for u in &un.units {
                            if !u.instance.is_empty()
                                && seen.insert(u.instance.to_ascii_lowercase())
                            {
                                card_names.push(u.instance.as_str());
                            }
                        }
                    }
                    for card_name in card_names {
                        if let Some(card) = scope.find_card(card_name) {
                            let mut name = name_prefix.to_vec();
                            name.push(card_name.to_string());
                            let mut path = path_prefix.to_vec();
                            path.push(card.gate_id.clone());
                            parts.push(Bound {
                                name,
                                path,
                                ..Default::default()
                            });
                        }
                    }
                    if let Some(schem_pkg) = ann.schematic.as_option() {
                        let smods: HashMap<&str, &Module> = schem_pkg
                            .modules
                            .iter()
                            .map(|m| (m.name.as_str(), m))
                            .collect();
                        #[allow(clippy::too_many_arguments)]
                        fn walk_schem(
                            sm: &Module,
                            smods: &HashMap<&str, &Module>,
                            name_prefix: &[String],
                            flat_insts: &[String],
                            schem_insts: &mut Vec<String>,
                            spice_prefix: &str,
                            gate_deck: &GateDeck,
                            gate_cells: &GateCells,
                            part_nets: &mut Vec<Bound>,
                        ) {
                            let Some(module::Body::Netlist(snl)) = &sm.body else {
                                return;
                            };
                            let sports: BTreeSet<&str> =
                                sm.ports.iter().map(|p| p.name.as_str()).collect();
                            for net in &snl.nets {
                                if !sports.contains(net.as_str()) {
                                    let candidate = format!("{spice_prefix}{net}");
                                    let mut flat = flat_insts.to_vec();
                                    flat.push(candidate.to_ascii_lowercase());
                                    if let Ok(res) = gate_deck.vector(
                                        gate_cells,
                                        GateRole::Capture,
                                        &format!("v({})", flat.join(".")),
                                    ) && res.identity.path.last().map(String::as_str)
                                        == Some(candidate.as_str())
                                    {
                                        let mut name = name_prefix.to_vec();
                                        name.extend(schem_insts.iter().cloned());
                                        name.push(net.clone());
                                        part_nets.push(Bound {
                                            name,
                                            path: res.identity.path,
                                            ..Default::default()
                                        });
                                    }
                                }
                            }
                            for inst in &snl.instances {
                                schem_insts.push(inst.name.clone());
                                let next_prefix = format!("{spice_prefix}X{}.", inst.name);
                                walk_schem(
                                    smods[inst.module.as_str()],
                                    smods,
                                    name_prefix,
                                    flat_insts,
                                    schem_insts,
                                    &next_prefix,
                                    gate_deck,
                                    gate_cells,
                                    part_nets,
                                );
                                schem_insts.pop();
                            }
                        }
                        let mut schem_insts = Vec::new();
                        walk_schem(
                            smods[schem_pkg.top.as_str()],
                            &smods,
                            name_prefix,
                            flat_insts,
                            &mut schem_insts,
                            "",
                            gate_deck,
                            gate_cells,
                            part_nets,
                        );
                    }
                }
            }
            None => {}
        }
    }

    let mut parts = Vec::new();
    let mut part_nets = Vec::new();
    for inst in &top_nl.instances {
        let child_mod = modules[inst.module.as_str()];
        let top_card = top_scope
            .find_card(&format!("X{}", inst.name))
            .expect("top inst card");
        let child_scope = &subckt_scopes[&top_card.target.as_ref().unwrap().to_ascii_lowercase()];
        let name_prefix = vec![inst.name.clone()];
        let path_prefix = vec![top_card.gate_id.clone()];
        let flat_insts = vec![top_card.name.to_ascii_lowercase()];
        parts.push(Bound {
            name: name_prefix.clone(),
            path: path_prefix.clone(),
            ..Default::default()
        });
        walk_instance(
            child_mod,
            child_scope,
            &name_prefix,
            &path_prefix,
            &flat_insts,
            module_has_places(fixture, &top_mod.name),
            fixture,
            sim_case,
            &modules,
            &subckt_scopes,
            config,
            &gate_deck,
            gate_cells,
            &mut parts,
            &mut part_nets,
        );
    }

    nets.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.path.cmp(&b.path)));
    sources.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.path.cmp(&b.path)));
    parts.sort_by(|a, b| a.name.cmp(&b.name));
    part_nets.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.path.cmp(&b.path)));

    Bindings {
        probes,
        nets,
        sources,
        kept,
        parts,
        part_nets,
        ..Default::default()
    }
}

fn read_request_dir<M: Default>(dir: &Path, decode_fn: impl Fn(&[u8]) -> M) -> BTreeMap<String, M> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("binpb") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let bytes = fs::read(&path).expect("read request");
        out.insert(stem, decode_fn(&bytes));
    }
    out
}

fn read_plot_markers_dir(dir: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let mut markers = BTreeMap::new();
    for entry in fs::read_dir(dir).expect("read plots dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            let session = path.file_name().unwrap().to_string_lossy().into_owned();
            let files: BTreeSet<String> = fs::read_dir(&path)
                .expect("read session plots")
                .map(|e| e.expect("e").file_name().to_string_lossy().into_owned())
                .collect();
            markers.insert(session, files);
        }
    }
    markers
}

/// Runs both the legacy binary pipeline (`compile_rust` + `preparation_merge`)
/// and the new batch binary (`ngspice_compile`) across a multi-stage sequence
/// of neutral [`StageCase`] inputs, asserting full equivalence of:
/// - the entire `Compiled` index (member keys, sets, stages/reuse, session
///   grouping, member ranks/order, seeds, `Outputs` `m<k>_` prefixes,
///   `Located` seeds/estimates/added, `Member.netlisted` vs `StressedSession`,
///   and `Member.whole`/`Member.records` vs `read_back` and
///   `CombinedSession.shared_outputs`),
/// - every fresh session's byte-for-byte `deck`, `spiceinit`, `outputs` names
///   and order, and `.raw` -> `.arrow` plot markers, and
/// - every vector `Table` entry and `ListedDevice` against Step 6's
///   independent resolver (`pool_gate_resolve::Deck`).
fn assert_stages_equivalent_via_binaries(
    pdk: RealPdk,
    stages: &[StageCase],
) -> Vec<CompiledStageSnap> {
    let config = pdk.load_config();
    let gate_cells = pdk.gate_cells();
    let (pdk_path, sim_path, cd_path, facts_path, est_paths) = pdk.file_paths();
    let compile_rust_bin = rlocation("COMPILE_RUST_BIN");
    let merge_bin = rlocation("MERGE_BIN");
    let ngspice_compile_bin = rlocation("NGSPICE_COMPILE_BIN");

    let mismatch_parts: HashMap<&str, &EstimatePart> = config
        .estimates
        .iter()
        .map(|p| (p.name.as_str(), p))
        .collect();

    let tmp = fresh_temp_dir(&format!("dual_bin_{}", pdk.name()));
    let mut snaps = Vec::with_capacity(stages.len());

    struct LegacyMemberPlacement {
        session_digest: String,
        rank: Option<usize>,
        shared_outputs: Vec<String>,
    }

    // Cross-stage tracking for the legacy side and bijection to new sessions.
    let mut prev_legacy_plan: Option<Preparation> = None;
    let mut prev_new_state_path: Option<PathBuf> = None;
    // `(set, member_digest) -> first stage it was fresh`
    let mut legacy_member_stage: BTreeMap<(String, String), u32> = BTreeMap::new();
    let mut legacy_member_session: BTreeMap<(String, String), LegacyMemberPlacement> =
        BTreeMap::new();
    // `(stage, set, legacy_session_digest) -> new_session_sha`
    let mut legacy_to_new_session: BTreeMap<(u32, String, String), String> = BTreeMap::new();
    // `(stage, set, new_session_sha) -> NgspiceSessionRequest`
    let mut new_sessions_all: BTreeMap<(u32, String, String), NgspiceSessionRequest> =
        BTreeMap::new();
    // `(stage, new_session_sha) -> plot markers`
    let mut new_plots_all: BTreeMap<(u32, String), BTreeSet<String>> = BTreeMap::new();

    for (stage_usize, stage_case) in stages.iter().enumerate() {
        let stage_idx = stage_usize as u32;
        let stage_dir = tmp.join(format!("stage_{stage_idx}"));
        let legacy_dir = stage_dir.join("legacy");
        let new_dir = stage_dir.join("new");
        fs::create_dir_all(&legacy_dir).expect("mkdir legacy");
        fs::create_dir_all(&new_dir).expect("mkdir new");

        // -------------------------------------------------------------------
        // 1. Run the legacy binaries (`compile_rust` -> `preparation_merge`).
        // -------------------------------------------------------------------
        let dealt_by_idx: Vec<Estimate> = stage_case
            .estimates
            .iter()
            .map(|taken| {
                let part = mismatch_parts[taken.name.as_str()];
                let mut declined = BTreeSet::new();
                let mut overrides = BTreeMap::new();
                if taken.declined {
                    declined.insert(taken.name.clone());
                } else if let Some(fig) = taken.figure.as_option() {
                    let v = quantity::value_in(fig, estimates::OWN_MISMATCH_UNIT).expect("qty");
                    overrides.insert(taken.name.clone(), v);
                }
                let d = estimates::dealt(
                    config.simulation.length_unit_m,
                    std::slice::from_ref(part),
                    &declined,
                    &overrides,
                )
                .expect("dealt");
                let one = &d[0];
                Estimate {
                    name: one.name.clone(),
                    cell: one.cell.clone(),
                    parameter: one.parameter.clone(),
                    parallel: one.parallel.clone(),
                    scale: one.scale,
                    ..Default::default()
                }
            })
            .collect();

        let mut legacy_fixtures: BTreeMap<String, Fixture> = BTreeMap::new();
        for (i, fix) in stage_case.fixtures.iter().enumerate() {
            legacy_fixtures.insert(format!("fix_{i}"), fix.clone());
        }
        let mut legacy_calls = Vec::with_capacity(stage_case.simulations.len());
        let mut legacy_plan_resps = Vec::with_capacity(stage_case.simulations.len());
        for (sim_idx, sc) in stage_case.simulations.iter().enumerate() {
            let call_id = format!("call_{sim_idx}");
            let mut cond = sc.condition.clone();
            cond.estimated = sc
                .estimates
                .iter()
                .map(|&ei| dealt_by_idx[ei as usize].clone())
                .collect();
            legacy_calls.push(CompileCall {
                id: call_id.clone(),
                fixture: format!("fix_{}", sc.fixture),
                condition: MessageField::some(cond),
                ..Default::default()
            });
            let mut sim = sc.simulation.clone();
            sim.kept = sc.kept.clone();
            legacy_plan_resps.push(ProtocolResponse {
                id: call_id,
                outcome: Some(protocol_response::Outcome::Planned(Box::new(Planned {
                    plans: vec![sim],
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }

        let compile_inputs = CompileInputs {
            pdk: MessageField::some(config.pdk.clone()),
            fixtures: legacy_fixtures,
            calls: legacy_calls,
            ..Default::default()
        };
        let plans_msg = ProtocolResponses {
            responses: legacy_plan_resps,
            ..Default::default()
        };
        let inputs_path = legacy_dir.join("compile_inputs.binpb");
        let plans_path = legacy_dir.join("plans.binpb");
        let responses_path = legacy_dir.join("responses.binpb");
        fs::write(&inputs_path, compile_inputs.encode_to_vec()).expect("write compile_inputs");
        fs::write(&plans_path, plans_msg.encode_to_vec()).expect("write plans");

        let cr_out = Command::new(&compile_rust_bin)
            .arg(format!("--inputs={}", inputs_path.display()))
            .arg(format!("--plans={}", plans_path.display()))
            .arg(format!("--responses={}", responses_path.display()))
            .arg("--read-back=show")
            .arg(format!("--cell-devices={}", cd_path.display()))
            .arg(format!("--simulation={}", sim_path.display()))
            .output()
            .expect("spawn compile_rust");
        assert_eq!(
            cr_out.status.code(),
            Some(0),
            "{} stage {stage_idx}: compile_rust failed:\n{}",
            pdk.name(),
            String::from_utf8_lossy(&cr_out.stderr)
        );

        let compiled_resps =
            build_decode::decode::<ProtocolResponses>(&fs::read(&responses_path).expect("read"))
                .expect("decode compile_rust responses");
        assert_eq!(compiled_resps.responses.len(), stage_case.simulations.len());

        let raw_req_dir = legacy_dir.join("raw_requests");
        fs::create_dir_all(&raw_req_dir).expect("mkdir raw_requests");
        let mut legacy_per_sim: Vec<(
            LegacyProstRequest,
            PreparedSession,
            Option<StressedSession>,
        )> = Vec::with_capacity(stage_case.simulations.len());
        let mut inv_sessions: BTreeMap<String, Vec<(u32, PreparedSession)>> = BTreeMap::new();

        for (sim_idx, (sc, resp)) in stage_case
            .simulations
            .iter()
            .zip(&compiled_resps.responses)
            .enumerate()
        {
            let Some(protocol_response::Outcome::Planned(planned)) = &resp.outcome else {
                panic!(
                    "{} stage {stage_idx} sim {sim_idx}: compile_rust did not return Planned: {:?}",
                    pdk.name(),
                    resp.outcome
                );
            };
            assert_eq!(planned.simulations.len(), 1);
            let ps = &planned.simulations[0];
            let req_prost = LegacyProstRequest::decode(
                ps.request
                    .as_option()
                    .expect("request")
                    .encode_to_vec()
                    .as_slice(),
            )
            .expect("decode prost request");
            let sess_prost = PreparedSession::decode(
                ps.session
                    .as_option()
                    .expect("session")
                    .encode_to_vec()
                    .as_slice(),
            )
            .expect("decode prost session");
            let stressed_prost = ps.stressed.as_option().map(|st| {
                StressedSession::decode(st.encode_to_vec().as_slice())
                    .expect("decode prost stressed")
            });
            assert_eq!(preparation_merge::digest(&req_prost), sess_prost.digest);
            fs::write(
                raw_req_dir.join(format!("{}.binpb", sess_prost.digest)),
                req_prost.encode_to_vec(),
            )
            .expect("write raw req");
            inv_sessions
                .entry(sc.invocation.clone())
                .or_default()
                .push((sc.position, sess_prost.clone()));
            legacy_per_sim.push((req_prost, sess_prost, stressed_prost));
        }

        let mut plan = Preparation {
            identity: format!("dual_{}_s{stage_idx}", pdk.name()),
            invocations: inv_sessions
                .into_iter()
                .map(|(id, mut items)| {
                    items.sort_by_key(|(pos, _)| *pos);
                    PreparedInvocation {
                        id,
                        sessions: items.into_iter().map(|(_, s)| s).collect(),
                        ..Default::default()
                    }
                })
                .collect(),
            ..Default::default()
        };
        if let Some(prev) = &prev_legacy_plan {
            plan.seen_requests = prev.seen_requests.clone();
            plan.seen_mismatch_requests = prev.seen_mismatch_requests.clone();
            plan.combined = prev.combined.clone();
        }
        let manifest_path = legacy_dir.join("manifest.binpb");
        let merged_plan_path = legacy_dir.join("merged_plan.binpb");
        let legacy_ord_dir = legacy_dir.join("ord");
        let legacy_mm_dir = legacy_dir.join("mm");
        let legacy_plots_dir = legacy_dir.join("plots");
        fs::write(&manifest_path, plan.encode_to_vec()).expect("write manifest");

        let pm_out = Command::new(&merge_bin)
            .arg(format!("--manifest={}", manifest_path.display()))
            .arg(format!("--requests={}", raw_req_dir.display()))
            .arg(format!("--output={}", merged_plan_path.display()))
            .arg(format!("--requests-output={}", legacy_ord_dir.display()))
            .arg(format!(
                "--mismatch-requests-output={}",
                legacy_mm_dir.display()
            ))
            .arg(format!("--plots-output={}", legacy_plots_dir.display()))
            .output()
            .expect("spawn preparation_merge");
        assert_eq!(
            pm_out.status.code(),
            Some(0),
            "{} stage {stage_idx}: preparation_merge failed:\n{}",
            pdk.name(),
            String::from_utf8_lossy(&pm_out.stderr)
        );

        let merged_plan =
            Preparation::decode(fs::read(&merged_plan_path).expect("read merged").as_slice())
                .expect("decode merged Preparation");
        let legacy_ord = read_request_dir(&legacy_ord_dir, |b| {
            LegacyProstRequest::decode(b).expect("decode legacy ord")
        });
        let legacy_mm = read_request_dir(&legacy_mm_dir, |b| {
            LegacyProstRequest::decode(b).expect("decode legacy mm")
        });
        let legacy_markers = read_plot_markers_dir(&legacy_plots_dir);

        // Record fresh legacy sessions created in this stage (combined & solo).
        let legacy_stage_sets = [
            (SET_ORDINARY, &legacy_ord, false),
            (SET_MISMATCH, &legacy_mm, true),
        ];
        for (set_name, legacy_sessions, is_mm) in legacy_stage_sets {
            let mut combined_digests = BTreeSet::new();
            for cs in &merged_plan.combined {
                if cs.mismatch_models == is_mm && legacy_sessions.contains_key(&cs.digest) {
                    combined_digests.insert(cs.digest.clone());
                    for (rank, member_digest) in cs.members.iter().enumerate() {
                        let key = (set_name.to_string(), member_digest.clone());
                        assert!(
                            legacy_member_stage.insert(key.clone(), stage_idx).is_none(),
                            "combined member {member_digest} already seen"
                        );
                        legacy_member_session.insert(
                            key,
                            LegacyMemberPlacement {
                                session_digest: cs.digest.clone(),
                                rank: Some(rank),
                                shared_outputs: cs.shared_outputs.clone(),
                            },
                        );
                    }
                }
            }
            for solo_digest in legacy_sessions.keys() {
                if !combined_digests.contains(solo_digest) {
                    let key = (set_name.to_string(), solo_digest.clone());
                    assert!(
                        legacy_member_stage.insert(key.clone(), stage_idx).is_none(),
                        "solo member {solo_digest} already seen"
                    );
                    legacy_member_session.insert(
                        key,
                        LegacyMemberPlacement {
                            session_digest: solo_digest.clone(),
                            rank: None,
                            shared_outputs: Vec::new(),
                        },
                    );
                }
            }
        }
        prev_legacy_plan = Some(merged_plan.clone());

        // -------------------------------------------------------------------
        // 2. Run the new batch binary (`ngspice_compile`).
        // -------------------------------------------------------------------
        let stage_sims = StageSimulations {
            fixtures: stage_case.fixtures.clone(),
            estimates: stage_case.estimates.clone(),
            simulations: stage_case
                .simulations
                .iter()
                .map(|sc| {
                    let mut sim = sc.simulation.clone();
                    attach_kept(&mut sim, &sc.kept);
                    StageSimulation {
                        invocation: sc.invocation.clone(),
                        position: sc.position,
                        fixture: sc.fixture as u32,
                        condition: MessageField::some(sc.condition.clone()),
                        simulation: MessageField::some(sim),
                        estimates: sc.estimates.clone(),
                        ..Default::default()
                    }
                })
                .collect(),
            ..Default::default()
        };
        let stage_sims_path = new_dir.join("stage_simulations.binpb");
        fs::write(&stage_sims_path, stage_sims.encode_to_vec()).expect("write stage_sims");

        let compiled_path = new_dir.join("compiled.binpb");
        let next_state_path = new_dir.join("next_state.binpb");
        let new_ord_dir = new_dir.join("ord");
        let new_mm_dir = new_dir.join("mm");
        let new_plots_dir = new_dir.join("plots");

        let mut cmd = Command::new(&ngspice_compile_bin);
        cmd.arg(format!("--descriptor={}", pdk_path.display()))
            .arg(format!("--simulation={}", sim_path.display()))
            .arg(format!("--cell-devices={}", cd_path.display()))
            .arg(format!("--facts={}", facts_path.display()));
        for ep in &est_paths {
            cmd.arg(format!("--estimate={}", ep.display()));
        }
        cmd.arg(format!("--simulations={}", stage_sims_path.display()))
            .arg(format!("--stage={stage_idx}"));
        if let Some(prev_state) = &prev_new_state_path {
            cmd.arg(format!("--state={}", prev_state.display()));
        }
        cmd.arg(format!("--compiled={}", compiled_path.display()))
            .arg(format!("--next-state={}", next_state_path.display()))
            .arg(format!("--requests=ordinary={}", new_ord_dir.display()))
            .arg(format!("--requests=mismatch={}", new_mm_dir.display()))
            .arg(format!("--plots={}", new_plots_dir.display()));

        let nc_out = cmd.output().expect("spawn ngspice_compile");
        assert_eq!(
            nc_out.status.code(),
            Some(0),
            "{} stage {stage_idx}: ngspice_compile failed:\n{}",
            pdk.name(),
            String::from_utf8_lossy(&nc_out.stderr)
        );

        let compiled =
            build_decode::decode::<Compiled>(&fs::read(&compiled_path).expect("read compiled"))
                .expect("decode Compiled");
        let next_state = build_decode::decode::<CompileState>(
            &fs::read(&next_state_path).expect("read next_state"),
        )
        .expect("decode CompileState");
        let new_ord = read_request_dir(&new_ord_dir, |b| {
            build_decode::decode::<NgspiceSessionRequest>(b).expect("decode new ord")
        });
        let new_mm = read_request_dir(&new_mm_dir, |b| {
            build_decode::decode::<NgspiceSessionRequest>(b).expect("decode new mm")
        });
        let new_plots = read_plot_markers_dir(&new_plots_dir);
        prev_new_state_path = Some(next_state_path);

        // -------------------------------------------------------------------
        // 3. Compare fresh sessions byte-for-byte, markers, AND cross-check
        //    every Table & ListedDevice with `pool_gate_resolve::Deck`.
        // -------------------------------------------------------------------
        for (set_name, legacy_sessions, new_sessions) in [
            (SET_ORDINARY, &legacy_ord, &new_ord),
            (SET_MISMATCH, &legacy_mm, &new_mm),
        ] {
            assert_eq!(
                new_sessions.len(),
                legacy_sessions.len(),
                "{} stage {stage_idx} set {set_name}: fresh session count mismatch",
                pdk.name()
            );
            let legacy_by_deck: BTreeMap<&str, (&String, &LegacyProstRequest)> = legacy_sessions
                .iter()
                .map(|(digest, req)| (req.deck.as_str(), (digest, req)))
                .collect();
            let mut matched_legacy_digests = BTreeSet::new();

            for (new_sha, new_req) in new_sessions {
                let (legacy_digest, legacy_req) = legacy_by_deck
                    .get(new_req.deck.as_str())
                    .unwrap_or_else(|| {
                        panic!(
                            "{} stage {stage_idx} set {set_name}: new session {new_sha} deck not in legacy sessions",
                            pdk.name()
                        )
                    });
                assert!(
                    matched_legacy_digests.insert((*legacy_digest).clone()),
                    "duplicate deck match"
                );
                assert_eq!(new_req.deck, legacy_req.deck, "deck bytes");
                assert_eq!(new_req.spiceinit, legacy_req.spiceinit, "spiceinit");

                let new_out_names: Vec<&str> =
                    new_req.outputs.iter().map(|o| o.name.as_str()).collect();
                let legacy_out_names: Vec<&str> =
                    legacy_req.outputs.iter().map(|o| o.name.as_str()).collect();
                assert_eq!(new_out_names, legacy_out_names, "outputs names and order");

                // Plot markers: 1-to-1 `.raw` -> `.arrow`.
                let expected_arrow_markers: BTreeSet<String> = legacy_markers
                    .get(*legacy_digest)
                    .into_iter()
                    .flatten()
                    .map(|raw| format!("{}.arrow", raw.strip_suffix(".raw").expect(".raw")))
                    .collect();
                let actual_arrow_markers = new_plots.get(new_sha).cloned().unwrap_or_default();
                assert_eq!(
                    actual_arrow_markers,
                    expected_arrow_markers,
                    "{} stage {stage_idx} set {set_name} session {new_sha}: plot markers mismatch",
                    pdk.name()
                );

                // Independent `pool_gate_resolve::Deck` cross-check.
                assert_request_matches_gate_resolver(
                    new_req,
                    &gate_cells,
                    &format!(
                        "{} stage {stage_idx} set {set_name} session {new_sha}",
                        pdk.name()
                    ),
                );

                legacy_to_new_session.insert(
                    (stage_idx, set_name.to_string(), (*legacy_digest).clone()),
                    new_sha.clone(),
                );
                new_sessions_all.insert(
                    (stage_idx, set_name.to_string(), new_sha.clone()),
                    new_req.clone(),
                );
                new_plots_all.insert((stage_idx, new_sha.clone()), actual_arrow_markers);
            }
            assert_eq!(matched_legacy_digests.len(), legacy_sessions.len());
        }

        // -------------------------------------------------------------------
        // 4. Compare the ENTIRE `Compiled` index against legacy merged
        //    `Preparation` + `compile_rust` `Responses`.
        // -------------------------------------------------------------------
        assert_eq!(compiled.stage, stage_idx, "Compiled.stage");
        assert_eq!(
            compiled.simulations.len(),
            stage_case.simulations.len(),
            "Compiled.simulations count"
        );

        // Verify `Compiled.members` are unique in first-simulation order.
        let mut expected_member_order: Vec<(String, String)> = Vec::new();
        for (_, legacy_sess, _) in &legacy_per_sim {
            let set = if legacy_sess.mismatch_models {
                SET_MISMATCH
            } else {
                SET_ORDINARY
            };
            let mk = (set.to_string(), legacy_sess.digest.clone());
            if !expected_member_order.contains(&mk) {
                expected_member_order.push(mk);
            }
        }
        let actual_member_order: Vec<(String, String)> = compiled
            .members
            .iter()
            .map(|m| (m.set.clone(), m.key.clone()))
            .collect();
        assert_eq!(
            actual_member_order,
            expected_member_order,
            "{} stage {stage_idx}: Compiled.members order/keys/sets mismatch",
            pdk.name()
        );

        // Verify every simulation's `Located` & `Member` fields against legacy.
        for (sim_idx, ((sc, loc), (legacy_raw_req, legacy_sess, legacy_stressed))) in stage_case
            .simulations
            .iter()
            .zip(&compiled.simulations)
            .zip(&legacy_per_sim)
            .enumerate()
        {
            let ctx = format!(
                "{} stage {stage_idx} sim {sim_idx} ({} #{})",
                pdk.name(),
                sc.invocation,
                sc.position
            );
            let member = &compiled.members[loc.member as usize];
            let expected_set = if legacy_sess.mismatch_models {
                SET_MISMATCH
            } else {
                SET_ORDINARY
            };
            let mk = (expected_set.to_string(), legacy_sess.digest.clone());
            assert_eq!(member.key, legacy_sess.digest, "{ctx}: member.key");
            assert_eq!(member.set, expected_set, "{ctx}: member.set");

            let expected_stage = legacy_member_stage[&mk];
            assert_eq!(member.stage, expected_stage, "{ctx}: member.stage (reuse)");

            let LegacyMemberPlacement {
                session_digest: legacy_sess_digest,
                rank: legacy_rank,
                shared_outputs: legacy_shared_outputs,
            } = &legacy_member_session[&mk];
            let expected_new_session = &legacy_to_new_session[&(
                expected_stage,
                expected_set.to_string(),
                legacy_sess_digest.clone(),
            )];
            assert_eq!(
                &member.session, expected_new_session,
                "{ctx}: member.session does not map to legacy session {legacy_sess_digest}"
            );

            let expected_seeds = if sc.condition.mismatch && !sc.condition.session_seeds.is_empty()
            {
                let mut s = sc.condition.session_seeds.clone();
                s.sort_unstable();
                s.dedup();
                s
            } else {
                vec![0]
            };
            assert_eq!(member.seeds, expected_seeds, "{ctx}: member.seeds");

            assert_eq!(loc.seed, legacy_sess.seed, "{ctx}: loc.seed");
            assert_eq!(loc.estimates, legacy_sess.estimates, "{ctx}: loc.estimates");
            assert_eq!(loc.added, legacy_sess.added, "{ctx}: loc.added");

            // Check `Located.outputs` exact `m<k>_` prefix and presence in session.
            let outputs = loc.outputs.as_option().expect("Located.outputs");
            let shared_set: BTreeSet<&str> =
                legacy_shared_outputs.iter().map(String::as_str).collect();
            let prefix_for = |raw_name: &str| -> String {
                match legacy_rank {
                    Some(rank) if !shared_set.contains(raw_name) => format!("m{rank}_"),
                    _ => String::new(),
                }
            };
            let session_req =
                &new_sessions_all[&(member.stage, member.set.clone(), member.session.clone())];
            let session_markers = &new_plots_all[&(member.stage, member.session.clone())];
            let raw_names: BTreeSet<&str> = legacy_raw_req
                .outputs
                .iter()
                .map(|o| o.name.as_str())
                .collect();

            assert_eq!(
                outputs.analyses.len(),
                legacy_sess.commands.len(),
                "{ctx}: outputs.analyses length"
            );
            assert_eq!(
                outputs.noise_totals.len(),
                legacy_sess.commands.len(),
                "{ctx}: outputs.noise_totals length"
            );
            for (a_idx, plot_prefix) in legacy_sess.plot_prefixes.iter().enumerate() {
                let raw = format!("{}_{a_idx}.raw", loc.seed);
                assert!(raw_names.contains(raw.as_str()), "{ctx}: raw {raw}");
                let expected_arrow = format!("{}{}_{a_idx}.arrow", prefix_for(&raw), loc.seed);
                assert_eq!(
                    outputs.analyses[a_idx], expected_arrow,
                    "{ctx}: analyses[{a_idx}]"
                );
                assert!(
                    session_markers.contains(&expected_arrow),
                    "{ctx}: missing plot marker {expected_arrow}"
                );
                assert!(
                    session_req.outputs.iter().any(|o| {
                        o.kind.as_known() == Some(ngspice_output::Kind::PLOT)
                            && o.result == expected_arrow
                    }),
                    "{ctx}: missing PLOT output {expected_arrow} in session request"
                );
                if plot_prefix == "noise spectral density curves" {
                    let nraw = format!("{}_{a_idx}_noise.raw", loc.seed);
                    assert!(raw_names.contains(nraw.as_str()), "{ctx}: raw {nraw}");
                    let expected_narrow =
                        format!("{}{}_{a_idx}_noise.arrow", prefix_for(&nraw), loc.seed);
                    assert_eq!(
                        outputs.noise_totals[a_idx], expected_narrow,
                        "{ctx}: noise_totals[{a_idx}]"
                    );
                    assert!(
                        session_markers.contains(&expected_narrow),
                        "{ctx}: missing noise marker {expected_narrow}"
                    );
                } else {
                    assert!(
                        outputs.noise_totals[a_idx].is_empty(),
                        "{ctx}: unexpected noise_totals[{a_idx}]"
                    );
                }
            }
            let op_raw = format!("{}_op.raw", loc.seed);
            let expected_cap = format!("{}{}_op.arrow", prefix_for(&op_raw), loc.seed);
            assert_eq!(outputs.capture, expected_cap, "{ctx}: outputs.capture");
            assert!(
                session_markers.contains(&expected_cap),
                "{ctx}: missing capture marker {expected_cap}"
            );
            let dev_raw = format!("{}_devices.show", loc.seed);
            let expected_dev = format!("{}{}_devices", prefix_for(&dev_raw), loc.seed);
            assert_eq!(outputs.devices, expected_dev, "{ctx}: outputs.devices");
            assert!(
                session_req.outputs.iter().any(|o| {
                    o.kind.as_known() == Some(ngspice_output::Kind::LISTING)
                        && o.result == expected_dev
                }),
                "{ctx}: missing LISTING output {expected_dev} in session request"
            );

            // Check `Member.netlisted` IN FULL against legacy `StressedSession`
            // (record metadata, counts, values, and scale quantity units).
            let expected_netlisted: Option<Record> = match legacy_stressed {
                Some(st) if !st.modules.is_empty() => {
                    let exp_instances: u64 =
                        st.modules.iter().map(|m| u64::from(m.instances)).sum();
                    let exp_scaled: u64 = st.modules.iter().map(|m| u64::from(m.scaled)).sum();
                    let mut exp_scales: Vec<f64> = Vec::new();
                    for m in &st.modules {
                        for &v in &m.scales {
                            if !exp_scales.contains(&v) {
                                exp_scales.push(v);
                            }
                        }
                    }
                    exp_scales.sort_by(f64::total_cmp);
                    let values = if exp_scales.is_empty() {
                        Vec::new()
                    } else {
                        vec![Values {
                            name: "scale".to_string(),
                            values: exp_scales
                                .into_iter()
                                .map(|value| Quantity {
                                    value: Some(value),
                                    unit: Some("1".to_string()),
                                    ..Default::default()
                                })
                                .collect(),
                            ..Default::default()
                        }]
                    };
                    Some(Record {
                        name: String::new(),
                        problems: Vec::new(),
                        counts: vec![
                            Count {
                                name: "instances".to_string(),
                                count: exp_instances,
                                ..Default::default()
                            },
                            Count {
                                name: "scaled".to_string(),
                                count: exp_scaled,
                                ..Default::default()
                            },
                        ],
                        values,
                        unread: String::new(),
                        ..Default::default()
                    })
                }
                _ => None,
            };
            assert_eq!(
                member.netlisted.as_option(),
                expected_netlisted.as_ref(),
                "{ctx}: full Member.netlisted mismatch"
            );

            // Check `Member.whole` and `Member.records` vs `read_back` and
            // `CombinedSession.shared_outputs`.
            let is_combined = legacy_rank.is_some();
            if legacy_sess.read_back.is_empty() {
                assert!(!member.whole.is_set(), "{ctx}: unexpected Member.whole");
                assert!(
                    member.records.is_empty(),
                    "{ctx}: unexpected Member.records"
                );
            } else {
                let whole = member
                    .whole
                    .as_option()
                    .unwrap_or_else(|| panic!("{ctx}: missing Member.whole"));
                assert_eq!(whole.record, "read_back", "{ctx}: whole.record");
                assert_eq!(whole.seed, 0, "{ctx}: whole.seed");
                assert_eq!(whole.shared, is_combined, "{ctx}: whole.shared");
                assert_eq!(
                    member.records.len(),
                    member.seeds.len(),
                    "{ctx}: records len"
                );
                for (cov, &seed) in member.records.iter().zip(&member.seeds) {
                    let own_show = format!("stress_{seed}.show");
                    let exp_shared = is_combined && shared_set.contains(own_show.as_str());
                    let exp_record = if exp_shared || !is_combined {
                        format!("read_back_{seed}")
                    } else {
                        format!("m{}_read_back_{seed}", legacy_rank.unwrap())
                    };
                    assert_eq!(cov.seed, seed, "{ctx}: cov.seed");
                    assert_eq!(cov.shared, exp_shared, "{ctx}: cov.shared");
                    assert_eq!(cov.record, exp_record, "{ctx}: cov.record");
                    assert!(
                        session_req.outputs.iter().any(|o| {
                            o.kind.as_known() == Some(ngspice_output::Kind::READ_BACK)
                                && o.result == exp_record
                        }),
                        "{ctx}: missing READ_BACK output {exp_record} in session request"
                    );
                }
            }
        }

        // Compare COMPLETE `Compiled.bindings` (`probes`, `nets`, `sources`,
        // `kept`, `parts`, `part_nets` — paths, order, and deduplication) and
        // every `Located.bindings` index against independently derived
        // expectations from `pool_gate_resolve::Deck` + the legacy deck.
        let mut expected_bindings_table: Vec<Bindings> = Vec::new();
        let mut expected_bindings_indices: Vec<u32> =
            Vec::with_capacity(stage_case.simulations.len());
        for (sim_idx, sc) in stage_case.simulations.iter().enumerate() {
            let expected_b = independent_expected_bindings(
                &config,
                &gate_cells,
                &stage_case.fixtures[sc.fixture],
                sc,
                &legacy_per_sim[sim_idx].0.deck,
            );
            let pos = match expected_bindings_table
                .iter()
                .position(|b| b == &expected_b)
            {
                Some(existing) => existing as u32,
                None => {
                    let next = expected_bindings_table.len() as u32;
                    expected_bindings_table.push(expected_b);
                    next
                }
            };
            expected_bindings_indices.push(pos);
        }
        assert_eq!(
            compiled.bindings,
            expected_bindings_table,
            "{} stage {stage_idx}: Compiled.bindings mismatch (paths, order, or deduplication)",
            pdk.name()
        );
        for (sim_idx, (loc, &exp_idx)) in compiled
            .simulations
            .iter()
            .zip(&expected_bindings_indices)
            .enumerate()
        {
            assert_eq!(
                loc.bindings,
                exp_idx,
                "{} stage {stage_idx} sim {sim_idx}: Located.bindings index mismatch",
                pdk.name()
            );
        }

        // Verify exact rank ordering for every combined session built in this stage.
        for (set_name, is_mm) in [(SET_ORDINARY, false), (SET_MISMATCH, true)] {
            for cs in &merged_plan.combined {
                if cs.mismatch_models != is_mm {
                    continue;
                }
                let Some(new_sha) = legacy_to_new_session.get(&(
                    stage_idx,
                    set_name.to_string(),
                    cs.digest.clone(),
                )) else {
                    continue;
                };
                // Check every member in `cs.members` has the exact rank `k` via
                // its `m<k>_` prefix in `Compiled.simulations`.
                for (rank, m_digest) in cs.members.iter().enumerate() {
                    let matching_locs: Vec<&index_rust_proto::ledare::sim::Located> = compiled
                        .simulations
                        .iter()
                        .filter(|l| {
                            let m = &compiled.members[l.member as usize];
                            m.set == set_name && m.key == *m_digest && m.session == *new_sha
                        })
                        .collect();
                    assert!(
                        !matching_locs.is_empty(),
                        "{} stage {stage_idx}: combined member {m_digest} missing in Compiled",
                        pdk.name()
                    );
                    let expected_prefix = format!("m{rank}_");
                    for l in matching_locs {
                        let out = l.outputs.as_option().unwrap();
                        assert!(
                            out.analyses[0].starts_with(&expected_prefix),
                            "{} stage {stage_idx}: expected prefix {expected_prefix} for rank {rank}, got {}",
                            pdk.name(),
                            out.analyses[0]
                        );
                    }
                }
            }
        }

        let mut req_map = BTreeMap::new();
        req_map.insert(SET_ORDINARY.to_string(), new_ord);
        req_map.insert(SET_MISMATCH.to_string(), new_mm);
        snaps.push(CompiledStageSnap {
            compiled,
            next_state,
            requests: req_map,
            plots: new_plots,
        });
    }

    let _ = fs::remove_dir_all(&tmp);
    snaps
}

// ---------------------------------------------------------------------------
// 1. Equivalence tests across BOTH PDKs and EVERY pool kind
// ---------------------------------------------------------------------------

#[test]
fn equivalence_spec_pool_both_pdks_merged_unmerged_noise_gradient_and_mc() {
    for pdk in RealPdk::BOTH {
        let fix_plain = rich_schematic_fixture(pdk, false);
        let fix_grad = rich_schematic_fixture(pdk, true);
        // For `Noise`, drop `RP1` on both PDKs (their poly resistor classes
        // have `noise.thermal = false`, refused by `check_noise_resistors`).
        let mut fix_noise = rich_schematic_fixture(pdk, false);
        for m in &mut fix_noise.testbench.get_or_insert_default().modules {
            if let Some(module::Body::Netlist(nl)) = &mut m.body {
                nl.devices.retain(|d| d.name != "RP1");
            }
        }

        let drive_1 = Drive {
            source: "VIN".to_string(),
            value: MessageField::some(SourceValue {
                dc: 0.7,
                ac_magnitude: 1.0,
                ..Default::default()
            }),
            ..Default::default()
        };
        let drive_2 = Drive {
            source: "VIN".to_string(),
            value: MessageField::some(SourceValue {
                dc: 1.1,
                ac_magnitude: 1.0,
                ..Default::default()
            }),
            ..Default::default()
        };

        let op_sim = |drives: Vec<Drive>| Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            drives,
            probes: vec!["DUT.X1.mid".to_string(), "DUT.inner".to_string()],
            ..Default::default()
        };
        let ac_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Ac(Box::new(Ac {
                    start: qty(1e3, "Hz"),
                    stop: qty(1e6, "Hz"),
                    points_per_decade: 5,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            drives: vec![drive_2.clone()],
            probes: vec!["DUT.X1.mid".to_string(), "DUT.inner".to_string()],
            ..Default::default()
        };
        let dc_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Dc(Box::new(Dc {
                    source: "VIN".to_string(),
                    start: qty(0.0, "V"),
                    stop: qty(1.8, "V"),
                    step: qty(0.3, "V"),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let tran_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Tran(Box::new(Tran {
                    step: qty(1e-9, "s"),
                    stop: qty(10e-9, "s"),
                    method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let noise_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Noise(Box::new(Noise {
                    output: "out".to_string(),
                    source: "VIN".to_string(),
                    start: qty(1e3, "Hz"),
                    stop: qty(1e6, "Hz"),
                    points_per_decade: 5,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };

        let grad_cond = Condition {
            gradient: MessageField::some(Gradient {
                polarity: "nmos".to_string(),
                dx: 1.0,
                dy: 0.0,
                size: Some(gradient::Size::Threshold(Box::new(qty_val(1e3, "V/m")))),
                ..Default::default()
            }),
            ..nominal_condition()
        };

        let taken_estimates = if matches!(pdk, RealPdk::Gf180McuD) {
            vec![TakenEstimate {
                name: "estimated_resistor_mismatch".to_string(),
                ..Default::default()
            }]
        } else {
            Vec::new()
        };
        let est_indices: Vec<u32> = if matches!(pdk, RealPdk::Gf180McuD) {
            vec![0]
        } else {
            Vec::new()
        };

        let stage = StageCase {
            fixtures: vec![fix_plain, fix_grad, fix_noise],
            estimates: taken_estimates,
            simulations: vec![
                // Two op + one ac sharing one combined ordinary session!
                SimCase {
                    invocation: "spec_op_1".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![drive_1.clone()]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "spec_op_2".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![drive_2.clone()]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "spec_ac".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: ac_sim,
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                // DC, Tran, Noise (each its own session).
                SimCase {
                    invocation: "spec_dc".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: dc_sim,
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "spec_tran".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: tran_sim,
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "spec_noise".to_string(),
                    position: 0,
                    fixture: 2,
                    condition: nominal_condition(),
                    simulation: noise_sim,
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                // Gradient simulation (adds finger splitting + VX_gradient).
                SimCase {
                    invocation: "spec_grad".to_string(),
                    position: 0,
                    fixture: 1,
                    condition: grad_cond,
                    simulation: op_sim(vec![]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                // Monte Carlo samples sharing one mismatch session across 2 drives.
                SimCase {
                    invocation: "spec_mc".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: mc_condition(1, vec![1, 2]),
                    simulation: op_sim(vec![drive_1.clone()]),
                    kept: Vec::new(),
                    estimates: est_indices.clone(),
                },
                SimCase {
                    invocation: "spec_mc".to_string(),
                    position: 1,
                    fixture: 0,
                    condition: mc_condition(2, vec![1, 2]),
                    simulation: op_sim(vec![drive_1]),
                    kept: Vec::new(),
                    estimates: est_indices.clone(),
                },
                SimCase {
                    invocation: "spec_mc_2".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: mc_condition(1, vec![1, 2]),
                    simulation: op_sim(vec![drive_2]),
                    kept: Vec::new(),
                    estimates: est_indices,
                },
            ],
        };

        let snaps = assert_stages_equivalent_via_binaries(pdk, &[stage]);
        let snap = &snaps[0];

        // Verify MIM cap `CMIM` appears in `Bindings.parts`, and its internal
        // resistor piece(s) appear in `spec_noise`'s `noise_totals` table.
        let spec_bindings = &snap.compiled.bindings[snap.compiled.simulations[0].bindings as usize];
        assert!(
            spec_bindings
                .parts
                .iter()
                .any(|p| p.name == ["DUT", "X1", "CMIM"] && p.path == ["DUT", "X1", "CMIM"]),
            "{}: missing MIM capacitor CMIM in Bindings.parts: {:?}",
            pdk.name(),
            spec_bindings.parts
        );
        let noise_member = &snap.compiled.members[snap.compiled.simulations[5].member as usize];
        let noise_req = &snap.requests[SET_ORDINARY][&noise_member.session];
        let noise_totals_out = noise_req
            .outputs
            .iter()
            .find(|o| o.role == "noise_totals")
            .expect("noise_totals output");
        let noise_totals_table = &noise_req.tables[noise_totals_out.table as usize];
        assert!(
            noise_totals_table.vectors.iter().any(|n| {
                let v = n.vector.as_option().unwrap();
                v.quantity == "noise_total"
                    && v.path
                        .starts_with(&["DUT".into(), "X1".into(), "CMIM".into()])
            }),
            "{}: missing MIM cap noise share in noise_totals table: {:?}",
            pdk.name(),
            noise_totals_table.vectors
        );

        // Verify `Located.added` records `cap_mim_2f0fF` on gf180mcuD MC.
        if matches!(pdk, RealPdk::Gf180McuD) {
            assert!(
                snap.compiled.simulations[7]
                    .added
                    .contains(&"cap_mim_2f0fF".to_string()),
                "gf180mcuD MC must record added MIM cap mismatch: {:?}",
                snap.compiled.simulations[7].added
            );
        }

        // Verify gradient finger splitting in `Bindings.parts` (`spec_grad` is sim 6).
        let grad_bindings = &snap.compiled.bindings[snap.compiled.simulations[6].bindings as usize];
        let mn1_parts: Vec<&Vec<String>> = grad_bindings
            .parts
            .iter()
            .filter(|b| b.name == ["DUT", "X1", "MN1"])
            .map(|b| &b.path)
            .collect();
        assert_eq!(
            mn1_parts,
            vec![
                &vec!["DUT".to_string(), "X1".to_string(), "MN1_f0".to_string()],
                &vec!["DUT".to_string(), "X1".to_string(), "MN1_f1".to_string()],
            ],
            "{}: expected split gradient fingers in Bindings.parts",
            pdk.name()
        );
        for member in &snap.compiled.members {
            if pdk.has_read_back() {
                assert!(
                    member.whole.is_set(),
                    "{}: expected whole read_back",
                    pdk.name()
                );
                assert_eq!(member.records.len(), member.seeds.len());
            } else {
                assert!(
                    !member.whole.is_set(),
                    "{}: unexpected read_back",
                    pdk.name()
                );
                assert!(member.records.is_empty());
            }
        }
    }
}

#[test]
fn equivalence_post_layout_pool_both_pdks_stress_mc_gradient_merged_diode_and_mim_cap() {
    for pdk in RealPdk::BOTH {
        let stress_scale = if pdk.has_read_back() { Some(1.0) } else { None };
        let fix = extracted_fixture(pdk, stress_scale, "X1.MN1");

        let drive_a = Drive {
            source: "VIN".to_string(),
            value: MessageField::some(SourceValue {
                dc: 0.7,
                ac_magnitude: 1.0,
                ..Default::default()
            }),
            ..Default::default()
        };
        let drive_b = Drive {
            source: "VIN".to_string(),
            value: MessageField::some(SourceValue {
                dc: 1.1,
                ac_magnitude: 1.0,
                ..Default::default()
            }),
            ..Default::default()
        };
        let op_sim = |drives: Vec<Drive>| Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            drives,
            probes: vec!["DUT.X1.mid".to_string()],
            ..Default::default()
        };
        let grad_cond = Condition {
            gradient: MessageField::some(Gradient {
                polarity: "nmos".to_string(),
                dx: 1.0,
                dy: 0.0,
                size: Some(gradient::Size::Threshold(Box::new(qty_val(1e3, "V/m")))),
                ..Default::default()
            }),
            ..nominal_condition()
        };
        let taken_estimates = if matches!(pdk, RealPdk::Gf180McuD) {
            vec![TakenEstimate {
                name: "estimated_resistor_mismatch".to_string(),
                ..Default::default()
            }]
        } else {
            Vec::new()
        };
        let est_indices: Vec<u32> = if matches!(pdk, RealPdk::Gf180McuD) {
            vec![0]
        } else {
            Vec::new()
        };

        let stage = StageCase {
            fixtures: vec![fix],
            estimates: taken_estimates,
            simulations: vec![
                // Two nominal drives -> merged ordinary post-layout session!
                SimCase {
                    invocation: "post_op_a".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![drive_a.clone()]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "post_op_b".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![drive_b.clone()]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                // Gradient on extracted Place (`X0`).
                SimCase {
                    invocation: "post_grad".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: grad_cond,
                    simulation: op_sim(vec![]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                // Post-layout Monte Carlo with `Units` (MOSFET + resistor +
                // extracted MIM cap) merged across two drives!
                SimCase {
                    invocation: "post_mc".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: mc_condition(1, vec![1, 2]),
                    simulation: op_sim(vec![drive_a.clone()]),
                    kept: Vec::new(),
                    estimates: est_indices.clone(),
                },
                SimCase {
                    invocation: "post_mc".to_string(),
                    position: 1,
                    fixture: 0,
                    condition: mc_condition(2, vec![1, 2]),
                    simulation: op_sim(vec![drive_a]),
                    kept: Vec::new(),
                    estimates: est_indices.clone(),
                },
                SimCase {
                    invocation: "post_mc_2".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: mc_condition(1, vec![1, 2]),
                    simulation: op_sim(vec![drive_b]),
                    kept: Vec::new(),
                    estimates: est_indices,
                },
            ],
        };

        let snaps = assert_stages_equivalent_via_binaries(pdk, &[stage]);
        let snap = &snaps[0];

        // Nominal drives merged into ONE ordinary session (plus 1 gradient = 2 ordinary).
        assert_eq!(snap.requests[SET_ORDINARY].len(), 2);
        // Two MC drives merged into ONE mismatch session!
        assert_eq!(snap.requests[SET_MISMATCH].len(), 1);
        assert_eq!(
            snap.compiled.members[0].session,
            snap.compiled.members[1].session,
            "{}: nominal post-layout drives must merge",
            pdk.name()
        );
        assert_eq!(
            snap.compiled.members[3].session,
            snap.compiled.members[4].session,
            "{}: MC post-layout drives must merge",
            pdk.name()
        );

        let member = &snap.compiled.members[0];
        if pdk.has_read_back() {
            let netlisted = member.netlisted.as_option().expect("netlisted record");
            assert_eq!(netlisted.counts[0].name, "instances");
            assert_eq!(netlisted.counts[0].count, 1);
            assert_eq!(netlisted.counts[1].name, "scaled");
            assert_eq!(netlisted.counts[1].count, 1);
            assert_eq!(netlisted.values[0].name, "scale");
            assert_eq!(netlisted.values[0].values[0].value, Some(1.0));
        }

        // Verify `Bindings.parts` and `Bindings.part_nets`:
        // - `XX1.mid` bound to `["DUT", "X1", "mid"]`, wire node `XX1.mid.n0` excluded!
        let b = &snap.compiled.bindings[0];
        assert!(
            b.part_nets
                .iter()
                .any(|p| p.name == ["DUT", "X1", "mid"] && p.path == ["DUT", "XX1.mid"]),
            "part_nets: {:?}",
            b.part_nets
        );
        assert!(
            !b.part_nets
                .iter()
                .any(|p| p.path.iter().any(|c| c.contains("n0"))),
            "wire node must not be bound in part_nets: {:?}",
            b.part_nets
        );

        // Verify parasitic R0/C0/R1 cards are excluded from ListedDevice while
        // MOSFET X0, resistor X1, extracted MIM cap X2, and diode D1 are present.
        let req = &snap.requests[SET_ORDINARY][&member.session];
        assert!(
            !req.devices
                .iter()
                .any(|d| d.ngspice.starts_with("r.") || d.ngspice.starts_with("c.")),
            "parasitic R/C must not be in ListedDevice: {:?}",
            req.devices
        );
        assert!(
            req.devices
                .iter()
                .any(|d| d.card == ["DUT", "X0"] && d.device_class == "mosfet"),
            "missing X0 mosfet in ListedDevice: {:?}",
            req.devices
        );
        assert!(
            req.devices
                .iter()
                .any(|d| d.card == ["DUT", "X1"] && d.device_class == "resistor"),
            "missing X1 resistor in ListedDevice: {:?}",
            req.devices
        );
        // Each extracted card named by the schematic device that its place
        // or unit names: X2 by its unit's `X1.CMIM`, and X0 by its place's
        // `X1.MN1`, before its unit's.
        assert!(
            !b.parts
                .iter()
                .any(|p| p.name == ["DUT", "X0"] || p.name == ["DUT", "X2"]),
            "{}: an extracted card named by its card: {:?}",
            pdk.name(),
            b.parts
        );
        assert!(
            b.parts
                .iter()
                .any(|p| p.name == ["DUT", "X1", "MN1"] && p.path == ["DUT", "X0"]),
            "{}: missing X0 placed as X1.MN1 in Bindings.parts: {:?}",
            pdk.name(),
            b.parts
        );
        assert!(
            b.parts
                .iter()
                .any(|p| p.name == ["DUT", "X1", "CMIM"] && p.path == ["DUT", "X2"]),
            "{}: missing X2 extracted MIM cap in Bindings.parts: {:?}",
            pdk.name(),
            b.parts
        );
        if matches!(pdk, RealPdk::Gf180McuD) {
            assert!(
                snap.compiled.simulations[3]
                    .added
                    .contains(&"cap_mim_2f0fF".to_string()),
                "gf180mcuD post-layout MC must map extracted_cell to added cap_mim_2f0fF: {:?}",
                snap.compiled.simulations[3].added
            );
        }
        assert!(
            req.devices
                .iter()
                .any(|d| d.card == ["DUT", "D1"] && d.device_class == "diode"),
            "missing D1 extracted diode in ListedDevice: {:?}",
            req.devices
        );
    }
}

#[test]
fn equivalence_symmetry_pool_both_pdks_passive_mim_cap_ac_and_selective_estimates() {
    for pdk in RealPdk::BOTH {
        let fix_schem = rich_schematic_fixture(pdk, false);
        let fix_cap_ac = symmetry_cap_ac_fixture(pdk);
        let seeds: Vec<u32> = (1..=4).collect();

        let op_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            ..Default::default()
        };
        let ac_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Ac(Box::new(Ac {
                    start: qty(1e3, "Hz"),
                    stop: qty(1e6, "Hz"),
                    points_per_decade: 5,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };

        let mut taken = Vec::new();
        let mut simulations = Vec::new();
        if matches!(pdk, RealPdk::Gf180McuD) {
            // Passive resistor unit deals `estimated_resistor_mismatch` (index 0)
            // with an explicit figure override; MOSFET unit deals none in the SAME stage!
            taken.push(TakenEstimate {
                name: "estimated_resistor_mismatch".to_string(),
                figure: qty(1.5, "%*um"),
                ..Default::default()
            });
            simulations.push(SimCase {
                invocation: "sym_passive_res".to_string(),
                position: 0,
                fixture: 0,
                condition: mc_condition(1, seeds.clone()),
                simulation: op_sim.clone(),
                kept: Vec::new(),
                estimates: vec![0],
            });
        }
        // Passive MIM capacitor AC symmetry bench on BOTH PDKs.
        simulations.push(SimCase {
            invocation: "sym_passive_cap_ac".to_string(),
            position: 0,
            fixture: 1,
            condition: mc_condition(1, seeds.clone()),
            simulation: ac_sim,
            kept: Vec::new(),
            estimates: Vec::new(),
        });
        // MOSFET symmetry unit on BOTH PDKs.
        simulations.push(SimCase {
            invocation: "sym_mosfet".to_string(),
            position: 0,
            fixture: 0,
            condition: mc_condition(1, seeds),
            simulation: op_sim,
            kept: Vec::new(),
            estimates: Vec::new(),
        });

        let stage = StageCase {
            fixtures: vec![fix_schem, fix_cap_ac],
            estimates: taken,
            simulations,
        };

        let snaps = assert_stages_equivalent_via_binaries(pdk, &[stage]);
        let snap = &snaps[0];
        if matches!(pdk, RealPdk::Gf180McuD) {
            assert_eq!(snap.compiled.members.len(), 3);
            assert_eq!(
                snap.compiled.simulations[0].estimates,
                vec!["estimated_resistor_mismatch"]
            );
            assert!(snap.compiled.simulations[1].estimates.is_empty());
            assert!(
                snap.compiled.simulations[1]
                    .added
                    .contains(&"cap_mim_2f0fF".to_string())
            );
            assert!(snap.compiled.simulations[2].estimates.is_empty());
        } else {
            assert_eq!(snap.compiled.members.len(), 2);
            assert!(snap.compiled.simulations[0].estimates.is_empty());
            assert!(snap.compiled.simulations[1].estimates.is_empty());
        }
    }
}

#[test]
fn equivalence_electromigration_held_devices_metered_multistage_merged_reuse_and_empty_stage() {
    for pdk in RealPdk::BOTH {
        let fix_held = held_devices_fixture(pdk);
        let fix_metered = metered_fixture(pdk);

        let drive_held = |dc: f64| Drive {
            source: "V0_d".to_string(),
            value: MessageField::some(SourceValue {
                dc,
                ..Default::default()
            }),
            ..Default::default()
        };
        let op_sim = |drives: Vec<Drive>| Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            drives,
            ..Default::default()
        };
        let em_tran = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Tran(Box::new(Tran {
                    step: qty(1e-9, "s"),
                    stop: qty(20e-9, "s"),
                    max_step: qty(2e-9, "s"),
                    read_from: qty(10e-9, "s"),
                    method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                    solver: EnumValue::Known(tran::Solver::SPARSE),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };

        // Stage 0: three `held_devices` DC op points that merge into ONE 3-member
        // session (ranks 0, 1, 2), plus one `metered` DC op point.
        let stage0 = StageCase {
            fixtures: vec![fix_held.clone(), fix_metered.clone()],
            estimates: Vec::new(),
            simulations: vec![
                SimCase {
                    invocation: "em_held_a".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![drive_held(0.7)]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "em_held_b".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![drive_held(0.9)]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "em_held_c".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![drive_held(1.1)]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "em_metered".to_string(),
                    position: 0,
                    fixture: 1,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
            ],
        };

        // Stage 1: reuses TWO members from stage 0's merged 3-member session
        // (guaranteeing at least one reused member has `rank >= 1` and `m<k>_`
        // outputs!), plus a fresh `held_devices` drive and a fresh SPARSE
        // `read_from` transient on `metered_fixture`.
        let stage1 = StageCase {
            fixtures: vec![fix_held, fix_metered],
            estimates: Vec::new(),
            simulations: vec![
                SimCase {
                    invocation: "em_held_b".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![drive_held(0.9)]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "em_held_c".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![drive_held(1.1)]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "em_held_d".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: op_sim(vec![drive_held(1.3)]),
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
                SimCase {
                    invocation: "em_metered".to_string(),
                    position: 1,
                    fixture: 1,
                    condition: nominal_condition(),
                    simulation: em_tran,
                    kept: Vec::new(),
                    estimates: Vec::new(),
                },
            ],
        };

        // Stage 2: empty stage preserves state and writes 0 sessions.
        let stage2 = StageCase {
            fixtures: Vec::new(),
            estimates: Vec::new(),
            simulations: Vec::new(),
        };

        let snaps = assert_stages_equivalent_via_binaries(pdk, &[stage0, stage1, stage2]);

        // Stage 0: 3 held drives merged into 1 session + 1 metered = 2 ordinary sessions.
        assert_eq!(snaps[0].compiled.members.len(), 4);
        assert_eq!(snaps[0].requests[SET_ORDINARY].len(), 2);
        let merged_s0_session = snaps[0].compiled.members[0].session.clone();
        assert_eq!(snaps[0].compiled.members[1].session, merged_s0_session);
        assert_eq!(snaps[0].compiled.members[2].session, merged_s0_session);

        // Stage 1: first two members reused from stage 0's merged session, at
        // least one with non-zero rank (`m1_` or `m2_` prefix preserved!).
        assert_eq!(snaps[1].compiled.members.len(), 4);
        assert_eq!(snaps[1].compiled.members[0].stage, 0);
        assert_eq!(snaps[1].compiled.members[1].stage, 0);
        assert_eq!(snaps[1].compiled.members[0].session, merged_s0_session);
        assert_eq!(snaps[1].compiled.members[1].session, merged_s0_session);
        let reused_prefixes: Vec<&str> = snaps[1].compiled.simulations[0..2]
            .iter()
            .map(|l| l.outputs.as_option().unwrap().analyses[0].as_str())
            .collect();
        assert!(
            reused_prefixes
                .iter()
                .any(|p| p.starts_with("m1_") || p.starts_with("m2_")),
            "{}: expected reuse of a non-zero-rank member from stage 0 merged session, got {reused_prefixes:?}",
            pdk.name()
        );
        // Only the 2 fresh stage-1 sessions are written in stage 1!
        assert_eq!(snaps[1].compiled.members[2].stage, 1);
        assert_eq!(snaps[1].compiled.members[3].stage, 1);
        assert_eq!(snaps[1].requests[SET_ORDINARY].len(), 2);
        assert_eq!(snaps[1].next_state.members.len(), 6);

        // Stage 2: empty stage preserves state and writes 0 sessions.
        assert_eq!(snaps[2].compiled.stage, 2);
        assert!(snaps[2].compiled.members.is_empty());
        assert!(snaps[2].compiled.simulations.is_empty());
        assert!(snaps[2].requests[SET_ORDINARY].is_empty());
        assert!(snaps[2].requests[SET_MISMATCH].is_empty());
        assert!(snaps[2].plots.is_empty());
        assert_eq!(snaps[2].next_state.last_stage, 2);
        assert_eq!(snaps[2].next_state.members.len(), 6);
    }
}

#[test]
fn equivalence_channels_and_hot_carriers_metered_kept_resolution_and_refusals() {
    for pdk in RealPdk::BOTH {
        let mut config = pdk.load_config();
        let fix_metered = metered_fixture(pdk);
        let fix_schem = rich_schematic_fixture(pdk, false);

        let tran_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Tran(Box::new(Tran {
                    step: qty(1e-9, "s"),
                    stop: qty(5e-9, "s"),
                    method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };

        let stage = StageCase {
            fixtures: vec![fix_metered, fix_schem.clone()],
            estimates: Vec::new(),
            simulations: vec![
                // Real hot-carriers / channels metered testbench (`METERED0`,
                // `METERED1`, `VMETERED<k>_<pin>`, dotted top net `DUT.X1.mid`).
                SimCase {
                    invocation: "hot_carriers_metered".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: nominal_condition(),
                    simulation: tran_sim.clone(),
                    kept: vec![
                        Kept {
                            device: vec!["METERED0".to_string()],
                            quantity: "channel_current".to_string(),
                            ..Default::default()
                        },
                        Kept {
                            device: vec!["METERED1".to_string()],
                            quantity: "channel_current".to_string(),
                            ..Default::default()
                        },
                    ],
                    estimates: Vec::new(),
                },
                // Hierarchical `Kept` on `DUT.MP1`.
                SimCase {
                    invocation: "channels_hier".to_string(),
                    position: 0,
                    fixture: 1,
                    condition: nominal_condition(),
                    simulation: tran_sim.clone(),
                    kept: vec![Kept {
                        device: vec!["DUT".to_string(), "MP1".to_string()],
                        quantity: "channel_current".to_string(),
                        ..Default::default()
                    }],
                    estimates: Vec::new(),
                },
            ],
        };

        // Deck, index, and every savecurrents table entry must match legacy +
        // `pool_gate_resolve::Deck` on BOTH PDKs!
        let snaps = assert_stages_equivalent_via_binaries(pdk, &[stage]);
        let snap = &snaps[0];

        // Metered `Bindings.kept` and dotted top-level net `DUT.X1.mid`.
        let b_metered = &snap.compiled.bindings[snap.compiled.simulations[0].bindings as usize];
        assert_eq!(b_metered.kept.len(), 2);
        assert_eq!(b_metered.kept[0].vectors[0].quantity, "channel_current");
        assert_eq!(b_metered.kept[0].vectors[0].path, vec!["METERED0"]);
        assert_eq!(b_metered.kept[1].vectors[0].quantity, "channel_current");
        assert_eq!(b_metered.kept[1].vectors[0].path, vec!["METERED1"]);
        assert!(
            b_metered
                .nets
                .iter()
                .any(|n| n.name == ["DUT.X1.mid"] && n.path == ["DUT.X1.mid"]),
            "metered dotted net binding: {:?}",
            b_metered.nets
        );

        // Hierarchical `Bindings.kept`.
        let b_hier = &snap.compiled.bindings[snap.compiled.simulations[1].bindings as usize];
        assert_eq!(b_hier.kept.len(), 1);
        assert_eq!(b_hier.kept[0].vectors.len(), 1);
        assert_eq!(b_hier.kept[0].vectors[0].quantity, "channel_current");
        assert_eq!(b_hier.kept[0].vectors[0].path, vec!["DUT", "MP1"]);
        assert_eq!(b_hier.kept[0].vectors[0].kind, "current");
        assert_eq!(b_hier.kept[0].vectors[0].unit, "A");

        // Multi-MOSFET cell in `cell_devices` yields two vectors in Bindings.kept!
        let mut hier_sim = tran_sim;
        attach_kept(
            &mut hier_sim,
            &[Kept {
                device: vec!["DUT".to_string(), "MP1".to_string()],
                quantity: "channel_current".to_string(),
                ..Default::default()
            }],
        );
        let hier_stage_sims = StageSimulations {
            fixtures: vec![fix_schem.clone()],
            simulations: vec![StageSimulation {
                invocation: "channels".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(hier_sim),
                ..Default::default()
            }],
            ..Default::default()
        };
        config.cell_devices.insert(
            pdk.pmos_cell().to_lowercase(),
            vec!["m0".into(), "m1".into()],
        );
        let multi = compile_stage(&config, &hier_stage_sims, 0, None).expect("multi-mosfet cell");
        let multi_vecs = &multi.compiled.bindings[0].kept[0].vectors;
        assert_eq!(multi_vecs.len(), 2);
        assert_eq!(multi_vecs[0].path, vec!["DUT", "MP1", "m0"]);
        assert_eq!(multi_vecs[1].path, vec!["DUT", "MP1", "m1"]);

        // Refuses `Kept` on a shared-session analysis (`op`).
        let mut op_with_kept = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            ..Default::default()
        };
        attach_kept(
            &mut op_with_kept,
            &[Kept {
                device: vec!["DUT".to_string(), "MP1".to_string()],
                quantity: "channel_current".to_string(),
                ..Default::default()
            }],
        );
        let err = compile_stage(
            &config,
            &StageSimulations {
                fixtures: vec![fix_schem.clone()],
                simulations: vec![StageSimulation {
                    invocation: "ch_op".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(op_with_kept),
                    ..Default::default()
                }],
                ..Default::default()
            },
            0,
            None,
        )
        .expect_err("shared session with kept must fail");
        assert_eq!(err.exit_code(), 1);
        assert!(err.to_string().contains("shares no session"), "{err}");

        // Refuses `Kept` on a non-MOSFET device (resistor RLOAD).
        let mut bad_kept = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Tran(Box::new(Tran {
                    step: qty(1e-9, "s"),
                    stop: qty(5e-9, "s"),
                    method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        attach_kept(
            &mut bad_kept,
            &[Kept {
                device: vec!["DUT".to_string(), "X1".to_string(), "RLOAD".to_string()],
                quantity: "channel_current".to_string(),
                ..Default::default()
            }],
        );
        let err = compile_stage(
            &config,
            &StageSimulations {
                fixtures: vec![fix_schem],
                simulations: vec![StageSimulation {
                    invocation: "ch_res".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(bad_kept),
                    ..Default::default()
                }],
                ..Default::default()
            },
            0,
            None,
        )
        .expect_err("non-MOSFET kept must fail");
        assert_eq!(err.exit_code(), 1);
        assert!(err.to_string().contains("not a MOSFET"), "{err}");
    }
}

// ---------------------------------------------------------------------------
// 2. Step 6 gate edge cases
// ---------------------------------------------------------------------------

#[test]
fn gate_case_dd1_instance_beside_d1_diode_on_both_pdks() {
    for pdk in RealPdk::BOTH {
        let config = pdk.load_config();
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
                    ideal_res("R1", "a", "mid", 1e3),
                    ideal_res("R2", "mid", "b", 1e3),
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
                    connections: [("a", "inp"), ("b", "vss")]
                        .into_iter()
                        .map(|(k, v)| Connection {
                            port: k.to_string(),
                            net: v.to_string(),
                            ..Default::default()
                        })
                        .collect(),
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
                devices: vec![vsource("VIN", "inp", "gnd", 1.0, 0.0)],
                instances: vec![Instance {
                    name: "DUT".to_string(),
                    module: "dut_dd1".to_string(),
                    connections: [("inp", "inp"), ("vss", "gnd")]
                        .into_iter()
                        .map(|(k, v)| Connection {
                            port: k.to_string(),
                            net: v.to_string(),
                            ..Default::default()
                        })
                        .collect(),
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
            probes: vec!["DUT.DD1.mid".to_string()],
            ..Default::default()
        };
        let stage_sims = StageSimulations {
            fixtures: vec![fix],
            simulations: vec![StageSimulation {
                invocation: "dd1".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(sim),
                ..Default::default()
            }],
            ..Default::default()
        };

        let batch = compile_stage(&config, &stage_sims, 0, None).expect("compile dd1");
        let probe_path = &batch.compiled.bindings[0].probes[0].path;
        let expected_inst_component = match pdk {
            // sky130A: diode is XD1 (strips to D1), instance is XDD1 (strips to DD1).
            RealPdk::Sky130A => "DD1",
            // gf180mcuD: diode is DD1 (whole DD1, strips to D1), instance is XDD1
            // (would strip to DD1 which collides with DD1 -> stays whole XDD1!).
            RealPdk::Gf180McuD => "XDD1",
        };
        assert_eq!(
            probe_path,
            &vec!["DUT", expected_inst_component, "mid"],
            "pdk={}",
            pdk.name()
        );

        let req_bytes = batch.requests[SET_ORDINARY].values().next().unwrap();
        let req = build_decode::decode::<NgspiceSessionRequest>(req_bytes).unwrap();
        let diode_listed = req
            .devices
            .iter()
            .find(|d| d.device_class == "diode")
            .expect("diode listed");
        assert_eq!(diode_listed.card, vec!["DUT", "D1"]);
    }
}

#[test]
fn gate_case_one_member_from_two_fixtures_probes_units_and_declined_estimate() {
    let config = RealPdk::Gf180McuD.load_config();
    // Same extracted deck, different unit labels, different probe spellings,
    // and declined vs absent estimate on MC!
    let fix_a = extracted_fixture(RealPdk::Gf180McuD, Some(1.0), "X1.MN1");
    let fix_b = extracted_fixture(RealPdk::Gf180McuD, Some(1.0), "X1.ALT_LABEL");

    let sim_a = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Op(Box::default())),
            ..Default::default()
        }],
        probes: vec!["DUT.X1.mid".to_string()],
        ..Default::default()
    };
    let sim_b = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Op(Box::default())),
            ..Default::default()
        }],
        probes: vec!["DUT.XX1.mid".to_string()],
        ..Default::default()
    };

    // Nominal: both lower to the EXACT same deck -> 1 member, 2 bindings!
    let stage_nominal = StageSimulations {
        fixtures: vec![fix_a.clone(), fix_b.clone()],
        simulations: vec![
            StageSimulation {
                invocation: "a".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(sim_a.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "b".to_string(),
                position: 0,
                fixture: 1,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(sim_b.clone()),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let batch = compile_stage(&config, &stage_nominal, 0, None).expect("nominal two fixtures");
    assert_eq!(batch.compiled.members.len(), 1);
    assert_eq!(batch.compiled.simulations.len(), 2);
    assert_eq!(batch.compiled.simulations[0].member, 0);
    assert_eq!(batch.compiled.simulations[1].member, 0);
    assert_eq!(batch.compiled.bindings.len(), 2);
    assert_eq!(batch.compiled.simulations[0].bindings, 0);
    assert_eq!(batch.compiled.simulations[1].bindings, 1);
    assert_eq!(
        batch.compiled.bindings[0].probes[0].name,
        vec!["DUT", "X1", "mid"]
    );
    assert_eq!(
        batch.compiled.bindings[1].probes[0].name,
        vec!["DUT", "XX1.mid"]
    );
    assert_eq!(
        batch.compiled.bindings[0].probes[0].path,
        vec!["DUT", "XX1.mid"]
    );
    assert_eq!(
        batch.compiled.bindings[1].probes[0].path,
        vec!["DUT", "XX1.mid"]
    );

    // Declined estimate in one MC simulation, no estimate in the other ->
    // same deck (declined writes nothing into deck), ONE member, distinct
    // `Located.estimates`!
    let fix_schem = rich_schematic_fixture(RealPdk::Gf180McuD, false);
    let stage_declined = StageSimulations {
        fixtures: vec![fix_schem],
        estimates: vec![TakenEstimate {
            name: "estimated_resistor_mismatch".to_string(),
            declined: true,
            ..Default::default()
        }],
        simulations: vec![
            StageSimulation {
                invocation: "with_declined".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(mc_condition(1, vec![1])),
                simulation: MessageField::some(Simulation {
                    analyses: vec![Analysis {
                        kind: Some(analysis::Kind::Op(Box::default())),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                estimates: vec![0],
                ..Default::default()
            },
            StageSimulation {
                invocation: "without_estimate".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(mc_condition(1, vec![1])),
                simulation: MessageField::some(Simulation {
                    analyses: vec![Analysis {
                        kind: Some(analysis::Kind::Op(Box::default())),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                estimates: Vec::new(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let batch_dec = compile_stage(&config, &stage_declined, 0, None).expect("declined");
    assert_eq!(batch_dec.compiled.members.len(), 1);
    assert_eq!(
        batch_dec.compiled.simulations[0].estimates,
        vec!["estimated_resistor_mismatch"]
    );
    assert!(batch_dec.compiled.simulations[1].estimates.is_empty());

    // Two invocations in one stage may make different choices (taken vs
    // declined) for the SAME estimate name; referencing both in one simulation
    // is refused with exit code 2.
    let stage_two_choices = StageSimulations {
        fixtures: vec![rich_schematic_fixture(RealPdk::Gf180McuD, false)],
        estimates: vec![
            TakenEstimate {
                name: "estimated_resistor_mismatch".to_string(),
                declined: false,
                ..Default::default()
            },
            TakenEstimate {
                name: "estimated_resistor_mismatch".to_string(),
                declined: true,
                ..Default::default()
            },
        ],
        simulations: vec![
            StageSimulation {
                invocation: "taken_inv".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(mc_condition(1, vec![1])),
                simulation: MessageField::some(Simulation {
                    analyses: vec![Analysis {
                        kind: Some(analysis::Kind::Op(Box::default())),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                estimates: vec![0],
                ..Default::default()
            },
            StageSimulation {
                invocation: "declined_inv".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(mc_condition(1, vec![1])),
                simulation: MessageField::some(Simulation {
                    analyses: vec![Analysis {
                        kind: Some(analysis::Kind::Op(Box::default())),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                estimates: vec![1],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let batch_two = compile_stage(&config, &stage_two_choices, 0, None)
        .expect("two distinct choices for same estimate name in one stage");
    assert_eq!(batch_two.compiled.members.len(), 2);
    assert_eq!(
        batch_two.compiled.simulations[0].estimates,
        vec!["estimated_resistor_mismatch"]
    );
    assert_eq!(
        batch_two.compiled.simulations[1].estimates,
        vec!["estimated_resistor_mismatch"]
    );

    let mut conflict_sim = stage_two_choices;
    conflict_sim.simulations[0].estimates = vec![0, 1];
    let err = compile_stage(&config, &conflict_sim, 0, None)
        .expect_err("one simulation referencing two choices for the same estimate name");
    assert_eq!(err.exit_code(), 2);
}

/// A noise analysis's totals' table names no total of a resistor written
/// `noisy=0`, a switch's control's, which the deck saves as it saves every
/// resistor's but of which ngspice's noise analysis writes none (pinned
/// ngspice-47 writes `v(onoise_total_rr1)` and no `v(onoise_total_rs1#control)`
/// of this deck), so that the plot of the totals is the table's exactly.
#[test]
fn a_noise_tables_totals_name_no_noiseless_resistor() {
    let deck = concat!(
        "* ledare testbench switch_noise\n",
        "Rs1#control s1#control 0 1.0 noisy=0\n",
        "Gs1#control 0 s1#control 0 0 1.0\n",
        "RR1 in out 1000.0\n",
        "BS1 out 0 I = 0\n",
        "VVIN in 0 DC 1.0 AC 1.0 0.0\n",
        ".control\n",
        "set filetype=binary\n",
        "optran 1 1 1 0 0 0\n",
        "save v(in) v(out) i(VVIN) onoise_spectrum inoise_spectrum onoise_total inoise_total\n",
        "save onoise_total_rs1#control onoise_total_rr1\n",
        "destroy all\n",
        "noise v(out) VVIN dec 10 1.0 1000000.0 1\n",
        "setplot previous\n",
        "write /out/0_0.raw all\n",
        "setplot next\n",
        "write /out/0_0_noise.raw all\n",
        "destroy all\n",
        ".endc\n",
        ".end\n",
    );
    let model = DeckModel::parse(deck, &Pdk::default(), &HashMap::new()).expect("the deck");
    let table = model
        .table_for(Role::NoiseTotals)
        .expect("the totals' table");
    let names: Vec<&str> = table.vectors.iter().map(|n| n.ngspice.as_str()).collect();
    assert_eq!(
        names,
        ["v(inoise_total)", "v(onoise_total)", "v(onoise_total_rr1)"],
        "{:?}",
        table.vectors
    );
}

#[test]
fn gate_case_subcircuit_port_shadowed_by_top_level_net() {
    // 1. At `DeckModel` level, a subcircuit's ports and ground `"0"` are never
    //    subcircuit-local nodes (ngspice aliases them to parent/global nodes),
    //    so top-level `XDUT.a` beside `.subckt s a b` resolves unambiguously
    //    to `["XDUT.a"]`, while `XDUT.mid` resolves to `["DUT", "mid"]`.
    let deck = concat!(
        "* ledare testbench port_shadow\n",
        ".subckt s a b\n",
        "R1 a b 1k\n",
        "R2 b mid 1k\n",
        "R3 mid 0 1k\n",
        ".ends\n",
        "XDUT n1 0 s\n",
        "RTOP XDUT.a 0 1k\n",
        ".control\n",
        "save v(XDUT.a) v(XDUT.mid)\n",
        "op\n",
        ".endc\n",
        ".end\n",
    );
    let model =
        batch_compile::deck_tables::DeckModel::parse(deck, &Pdk::default(), &HashMap::new())
            .expect("parse port-shadow deck");
    let table_proto = model.table_for(Role::Op).expect("op table");
    let table = CompiledTable::from_proto("op", &table_proto).expect("compiled table");
    assert_eq!(table.get("v(xdut.a)").unwrap().label, r"v(XDUT\.a)");
    assert_eq!(table.get("v(xdut.mid)").unwrap().label, "v(DUT.mid)");

    // 2. Through `compile_stage`, top-level `DUT.mid` beside instance `DUT`
    //    (SPICE card `XDUT`) with internal net `mid` escapes cleanly to
    //    `v(DUT\.mid)` vs `v(DUT.mid)`.
    let config = RealPdk::Sky130A.load_config();
    let dut = Module {
        name: "port_shadow_dut".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("vdd", port::Role::SUPPLY),
            port_inout("vss", port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["vdd".to_string(), "vss".to_string(), "mid".to_string()],
            devices: vec![
                ideal_res("R1", "vdd", "mid", 1e3),
                ideal_res("R2", "mid", "vss", 1e3),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tb = Module {
        name: "bench_shadow_000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["gnd".to_string(), "vdd".to_string(), "DUT.mid".to_string()],
            devices: vec![
                vsource("VDD", "vdd", "gnd", 1.8, 0.0),
                ideal_res("RTOP", "vdd", "DUT.mid", 1e3),
                ideal_res("RBOT", "DUT.mid", "gnd", 1e3),
            ],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: "port_shadow_dut".to_string(),
                connections: [("vdd", "vdd"), ("vss", "gnd")]
                    .into_iter()
                    .map(|(k, v)| Connection {
                        port: k.to_string(),
                        net: v.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let stage_sims = StageSimulations {
        fixtures: vec![Fixture {
            testbench: MessageField::some(Package {
                top: "bench_shadow_000000".to_string(),
                modules: vec![dut, tb],
                ..Default::default()
            }),
            ..Default::default()
        }],
        simulations: vec![StageSimulation {
            invocation: "shadow".to_string(),
            position: 0,
            fixture: 0,
            condition: MessageField::some(nominal_condition()),
            simulation: MessageField::some(Simulation {
                analyses: vec![Analysis {
                    kind: Some(analysis::Kind::Op(Box::default())),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let batch = compile_stage(&config, &stage_sims, 0, None).expect("compile dotted top net");
    let req_bytes = batch.requests[SET_ORDINARY].values().next().unwrap();
    let req = build_decode::decode::<NgspiceSessionRequest>(req_bytes).unwrap();
    let cap_out = req
        .outputs
        .iter()
        .find(|o| o.role == "capture")
        .expect("capture output");
    let table = CompiledTable::from_proto("capture", &req.tables[cap_out.table as usize]).unwrap();
    assert_eq!(table.get("v(dut.mid)").unwrap().label, r"v(DUT\.mid)");
    assert_eq!(table.get("v(xdut.mid)").unwrap().label, "v(DUT.mid)");
}

#[test]
fn gate_case_top_level_time_net_collides_with_tran_sweep_exit_1() {
    let config = RealPdk::Sky130A.load_config();
    let tb = Module {
        name: "bench_time_000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["gnd".to_string(), "time".to_string()],
            devices: vec![vsource("VIN", "time", "gnd", 1.0, 0.0)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let stage_sims = StageSimulations {
        fixtures: vec![Fixture {
            testbench: MessageField::some(Package {
                top: "bench_time_000000".to_string(),
                modules: vec![tb],
                ..Default::default()
            }),
            ..Default::default()
        }],
        simulations: vec![StageSimulation {
            invocation: "time_clash".to_string(),
            position: 3,
            fixture: 0,
            condition: MessageField::some(nominal_condition()),
            simulation: MessageField::some(Simulation {
                analyses: vec![Analysis {
                    kind: Some(analysis::Kind::Tran(Box::new(Tran {
                        step: qty(1e-9, "s"),
                        stop: qty(5e-9, "s"),
                        method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };

    let err = compile_stage(&config, &stage_sims, 0, None)
        .expect_err("top-level net `time` in tran must collide");
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.to_string().contains("time_clash simulation 3:"),
        "{err}"
    );
    assert!(err.to_string().contains("collides"), "{err}");
}

// ---------------------------------------------------------------------------
// 3. CLI binary tests: exit codes 0 / 1 / 2 / 4 and path-independence
// ---------------------------------------------------------------------------

#[test]
fn cli_exit_codes_and_determinism_across_output_paths() {
    let bin = rlocation("NGSPICE_COMPILE_BIN");
    let pdk_path = rlocation("GF180MCUD_PDK");
    let sim_path = rlocation("GF180MCUD_SIMULATION");
    let cd_path = rlocation("GF180MCUD_CELL_DEVICES");
    let facts_path = rlocation("GF180MCUD_FACTS");
    let stress_path = rlocation("GF180MCUD_STRESS_COEFFS");
    let mismatch_path = rlocation("GF180MCUD_RES_MISMATCH");

    let tmp = fresh_temp_dir("cli");
    let fix = rich_schematic_fixture(RealPdk::Gf180McuD, false);
    let good_sims = StageSimulations {
        fixtures: vec![fix.clone()],
        simulations: vec![StageSimulation {
            invocation: "ok".to_string(),
            position: 0,
            fixture: 0,
            condition: MessageField::some(nominal_condition()),
            simulation: MessageField::some(Simulation {
                analyses: vec![Analysis {
                    kind: Some(analysis::Kind::Op(Box::default())),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let good_path = tmp.join("good_stage0.binpb");
    fs::write(&good_path, good_sims.encode_to_vec()).expect("write good");

    // Run twice into two distinct directory trees and verify byte-for-byte
    // identical outputs across paths (determinism).
    let run_into = |root: &Path| {
        let status = Command::new(&bin)
            .arg(format!("--descriptor={}", pdk_path.display()))
            .arg(format!("--simulation={}", sim_path.display()))
            .arg(format!("--cell-devices={}", cd_path.display()))
            .arg(format!("--facts={}", facts_path.display()))
            .arg(format!("--estimate={}", stress_path.display()))
            .arg(format!("--estimate={}", mismatch_path.display()))
            .arg(format!("--simulations={}", good_path.display()))
            .arg("--stage=0")
            .arg(format!(
                "--compiled={}",
                root.join("compiled.binpb").display()
            ))
            .arg(format!(
                "--next-state={}",
                root.join("state0.binpb").display()
            ))
            .arg(format!(
                "--requests=ordinary={}",
                root.join("ord").display()
            ))
            .arg(format!("--requests=mismatch={}", root.join("mm").display()))
            .arg(format!("--plots={}", root.join("plots").display()))
            .output()
            .expect("spawn ngspice_compile");
        assert_eq!(
            status.status.code(),
            Some(0),
            "stderr: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    };

    let dir_a = tmp.join("alpha_dir");
    let dir_b = tmp.join("beta_nested/deeper_dir");
    run_into(&dir_a);
    run_into(&dir_b);

    let snapshot = |root: &Path| -> BTreeMap<String, Vec<u8>> {
        fn walk(base: &Path, cur: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(cur).expect("read_dir") {
                let p = entry.expect("entry").path();
                let rel = p.strip_prefix(base).unwrap().to_string_lossy().into_owned();
                if p.is_dir() {
                    out.insert(format!("{rel}/"), Vec::new());
                    walk(base, &p, out);
                } else {
                    out.insert(rel, fs::read(&p).expect("read"));
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(root, root, &mut out);
        out
    };
    let snap_a = snapshot(&dir_a);
    let snap_b = snapshot(&dir_b);
    assert_eq!(snap_a, snap_b, "outputs must not depend on directory paths");
    assert!(
        snap_a.contains_key("mm/"),
        "empty mismatch dir must be created"
    );

    // Exit 1: MULTIPLE failing simulations must ALL be printed and write no outputs.
    let bad_sims = StageSimulations {
        fixtures: vec![fix],
        simulations: vec![
            StageSimulation {
                invocation: "inv_alpha".to_string(),
                position: 2,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(Simulation {
                    analyses: vec![Analysis {
                        kind: Some(analysis::Kind::Op(Box::default())),
                        ..Default::default()
                    }],
                    drives: vec![Drive {
                        source: "NO_SUCH_SOURCE".to_string(),
                        value: MessageField::some(SourceValue::default()),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            },
            StageSimulation {
                invocation: "inv_beta".to_string(),
                position: 5,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(Simulation {
                    analyses: vec![Analysis {
                        kind: Some(analysis::Kind::Op(Box::default())),
                        ..Default::default()
                    }],
                    probes: vec!["DUT.NO_SUCH_NET".to_string()],
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let bad_path = tmp.join("bad_stage0.binpb");
    fs::write(&bad_path, bad_sims.encode_to_vec()).expect("write bad");
    let fail1_dir = tmp.join("fail1_out");
    let out1 = Command::new(&bin)
        .arg(format!("--descriptor={}", pdk_path.display()))
        .arg(format!("--simulation={}", sim_path.display()))
        .arg(format!("--cell-devices={}", cd_path.display()))
        .arg(format!("--estimate={}", stress_path.display()))
        .arg(format!("--simulations={}", bad_path.display()))
        .arg("--stage=0")
        .arg(format!(
            "--compiled={}",
            fail1_dir.join("compiled.binpb").display()
        ))
        .arg(format!(
            "--next-state={}",
            fail1_dir.join("state.binpb").display()
        ))
        .arg(format!(
            "--requests=ordinary={}",
            fail1_dir.join("ord").display()
        ))
        .arg(format!(
            "--requests=mismatch={}",
            fail1_dir.join("mm").display()
        ))
        .arg(format!("--plots={}", fail1_dir.join("plots").display()))
        .output()
        .expect("run fail1");
    assert_eq!(out1.status.code(), Some(1));
    let stderr1 = String::from_utf8_lossy(&out1.stderr);
    assert!(stderr1.contains("inv_alpha simulation 2:"), "{stderr1}");
    assert!(stderr1.contains("inv_beta simulation 5:"), "{stderr1}");
    assert!(
        !fail1_dir.exists(),
        "exit 1 must leave no partial outputs behind"
    );

    // Exit 2: --state passed on stage 0, missing --state on stage 1, bad proto,
    // unknown set.
    let out2_state_on_0 = Command::new(&bin)
        .arg(format!("--descriptor={}", pdk_path.display()))
        .arg(format!("--simulation={}", sim_path.display()))
        .arg(format!("--cell-devices={}", cd_path.display()))
        .arg(format!("--simulations={}", good_path.display()))
        .arg("--stage=0")
        .arg(format!("--state={}", dir_a.join("state0.binpb").display()))
        .arg(format!("--compiled={}", tmp.join("c2.binpb").display()))
        .arg(format!("--next-state={}", tmp.join("s2.binpb").display()))
        .arg(format!("--requests=ordinary={}", tmp.join("o2").display()))
        .arg(format!("--requests=mismatch={}", tmp.join("m2").display()))
        .arg(format!("--plots={}", tmp.join("p2").display()))
        .output()
        .expect("run exit 2");
    assert_eq!(out2_state_on_0.status.code(), Some(2));

    let corrupt_path = tmp.join("corrupt.binpb");
    fs::write(&corrupt_path, b"\xff\xff\xff\xff\xff").expect("write corrupt");
    let out2_corrupt = Command::new(&bin)
        .arg(format!("--descriptor={}", pdk_path.display()))
        .arg(format!("--simulation={}", sim_path.display()))
        .arg(format!("--cell-devices={}", cd_path.display()))
        .arg(format!("--simulations={}", corrupt_path.display()))
        .arg("--stage=0")
        .arg(format!("--compiled={}", tmp.join("c2b.binpb").display()))
        .arg(format!("--next-state={}", tmp.join("s2b.binpb").display()))
        .arg(format!("--requests=ordinary={}", tmp.join("o2b").display()))
        .arg(format!("--requests=mismatch={}", tmp.join("m2b").display()))
        .arg(format!("--plots={}", tmp.join("p2b").display()))
        .output()
        .expect("run corrupt");
    assert_eq!(out2_corrupt.status.code(), Some(2));

    // Exit 4: unreadable input file path, and unwritable output path (file in
    // place of directory).
    let out4_missing = Command::new(&bin)
        .arg(format!("--descriptor={}", pdk_path.display()))
        .arg(format!("--simulation={}", sim_path.display()))
        .arg(format!("--cell-devices={}", cd_path.display()))
        .arg(format!(
            "--simulations={}",
            tmp.join("does_not_exist.binpb").display()
        ))
        .arg("--stage=0")
        .arg(format!("--compiled={}", tmp.join("c4.binpb").display()))
        .arg(format!("--next-state={}", tmp.join("s4.binpb").display()))
        .arg(format!("--requests=ordinary={}", tmp.join("o4").display()))
        .arg(format!("--requests=mismatch={}", tmp.join("m4").display()))
        .arg(format!("--plots={}", tmp.join("p4").display()))
        .output()
        .expect("run missing");
    assert_eq!(out4_missing.status.code(), Some(4));

    let blocker = tmp.join("blocker_file");
    fs::write(&blocker, b"not a directory").expect("write blocker");
    let out4_write = Command::new(&bin)
        .arg(format!("--descriptor={}", pdk_path.display()))
        .arg(format!("--simulation={}", sim_path.display()))
        .arg(format!("--cell-devices={}", cd_path.display()))
        .arg(format!("--estimate={}", stress_path.display()))
        .arg(format!("--simulations={}", good_path.display()))
        .arg("--stage=0")
        .arg(format!(
            "--compiled={}",
            blocker.join("compiled.binpb").display()
        ))
        .arg(format!("--next-state={}", tmp.join("s4w.binpb").display()))
        .arg(format!("--requests=ordinary={}", tmp.join("o4w").display()))
        .arg(format!("--requests=mismatch={}", tmp.join("m4w").display()))
        .arg(format!("--plots={}", tmp.join("p4w").display()))
        .output()
        .expect("run write io");
    assert_eq!(out4_write.status.code(), Some(4));

    // Also verify write_stage_output directly with stage 1 reload round-trip.
    let loaded_compiled =
        build_decode::decode::<Compiled>(&fs::read(dir_a.join("compiled.binpb")).unwrap())
            .expect("decode compiled");
    let loaded_state =
        build_decode::decode::<CompileState>(&fs::read(dir_a.join("state0.binpb")).unwrap())
            .expect("decode state");
    assert_eq!(loaded_compiled.stage, 0);
    assert_eq!(loaded_state.last_stage, 0);
    assert_eq!(loaded_state.members.len(), 1);
    let stage1_out = compile_stage(
        &RealPdk::Gf180McuD.load_config(),
        &good_sims,
        1,
        Some(&loaded_state),
    )
    .expect("stage 1 reload");
    let dir_s1 = tmp.join("stage1_out");
    let req_dirs = BTreeMap::from([
        (SET_ORDINARY.to_string(), dir_s1.join("ord")),
        (SET_MISMATCH.to_string(), dir_s1.join("mm")),
    ]);
    write_stage_output(
        &stage1_out,
        &dir_s1.join("compiled.binpb"),
        &dir_s1.join("state1.binpb"),
        &req_dirs,
        &dir_s1.join("plots"),
    )
    .expect("write stage 1");
    assert_eq!(stage1_out.compiled.members[0].stage, 0);
    assert_eq!(
        stage1_out.compiled.members[0].session,
        loaded_compiled.members[0].session
    );

    // Legacy fields refused with exit 2: the reserved `device_currents`,
    // field 5, as an older format wrote it.
    let mut legacy_sim_stage = good_sims.clone();
    legacy_sim_stage.simulations[0]
        .simulation
        .get_or_insert_default()
        .__buffa_unknown_fields
        .push(UnknownField {
            number: 5,
            data: UnknownFieldData::Varint(1),
        });
    let err = compile_stage(
        &RealPdk::Gf180McuD.load_config(),
        &legacy_sim_stage,
        0,
        None,
    )
    .expect_err("legacy device_currents");
    assert_eq!(err.exit_code(), 2);

    let mut legacy_est_stage = good_sims;
    legacy_est_stage.simulations[0]
        .condition
        .get_or_insert_default()
        .estimated
        .push(Estimate {
            name: "x".to_string(),
            ..Default::default()
        });
    let err = compile_stage(
        &RealPdk::Gf180McuD.load_config(),
        &legacy_est_stage,
        0,
        None,
    )
    .expect_err("legacy Condition.estimated");
    assert_eq!(err.exit_code(), 2);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn gate_case_one_member_from_schematic_d1_and_cards_dd1_on_gf180mcud() {
    let config = RealPdk::Gf180McuD.load_config();
    let diode_cell = RealPdk::Gf180McuD.diode_cell();

    // Fixture 1: schematic Netlist module `diode_blk` with diode `D1` (1u x 1u
    // -> gf180mcuD writes `DD1 vss inp diode_nd2ps_03v3 area=1p pj=4u`).
    let schem_blk = Module {
        name: "diode_blk".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("inp", port::Role::SIGNAL),
            port_inout("vss", port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["inp".to_string(), "vss".to_string()],
            devices: vec![pdk_diode_dev("D1", "vss", "inp", diode_cell)],
            ..Default::default()
        }))),
        ..Default::default()
    };

    // Fixture 2: extracted Cards module with the exact same SPICE card `DD1`.
    let cards_blk = Module {
        name: "diode_blk".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: schem_blk.ports.clone(),
        body: Some(module::Body::Cards(Box::new(Cards {
            cards: vec![cards::Card {
                name: "DD1".to_string(),
                element: Some(cards::card::Element::Device(Box::new(cards::Device {
                    cell: diode_cell.to_string(),
                    nets: vec!["vss".to_string(), "inp".to_string()],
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
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let make_tb = |blk: Module| Fixture {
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
                        devices: vec![vsource("VIN", "inp", "gnd", 0.5, 0.0)],
                        instances: vec![Instance {
                            name: "DUT".to_string(),
                            module: "diode_blk".to_string(),
                            connections: [("inp", "inp"), ("vss", "gnd")]
                                .into_iter()
                                .map(|(k, v)| Connection {
                                    port: k.to_string(),
                                    net: v.to_string(),
                                    ..Default::default()
                                })
                                .collect(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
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
        fixtures: vec![make_tb(schem_blk), make_tb(cards_blk)],
        simulations: vec![
            StageSimulation {
                invocation: "from_schem".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(op_sim.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "from_cards".to_string(),
                position: 0,
                fixture: 1,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(op_sim),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let batch = compile_stage(&config, &stage_sims, 0, None).expect("compile d1/dd1");
    // Both fixtures produce the identical Ledare card identity `["DUT", "D1"]`
    // in `ListedDevice` and identical role tables (note: `spice_writer` emits
    // `.ends diode_blk` while `body.rs` emits `.ends`, so their decks differ by
    // the `.ends` trailer).
    let mut listed_cards = Vec::new();
    for bytes in batch.requests[SET_ORDINARY].values() {
        let req = build_decode::decode::<NgspiceSessionRequest>(bytes).unwrap();
        let diode = req
            .devices
            .iter()
            .find(|d| d.device_class == "diode")
            .expect("diode listed");
        assert_eq!(diode.ngspice, "d.xdut.dd1");
        listed_cards.push(diode.card.clone());
    }
    assert!(listed_cards.iter().all(|c| c == &vec!["DUT", "D1"]));
    assert!(
        batch.compiled.bindings[0]
            .parts
            .iter()
            .any(|p| p.name == ["DUT", "D1"] && p.path == ["DUT", "D1"])
    );
    assert!(
        !batch.compiled.bindings[1]
            .parts
            .iter()
            .any(|p| p.name == ["DUT", "D1"])
    );
}

#[test]
fn gate_case_top_level_onoise_total_before_and_after_noise_in_same_role_refused() {
    let config = RealPdk::Sky130A.load_config();
    let tb = Module {
        name: "bench_onoise_000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "gnd".to_string(),
                "inp".to_string(),
                "onoise_total".to_string(),
                "out".to_string(),
            ],
            devices: vec![
                vsource("VIN", "inp", "gnd", 1.0, 1.0),
                ideal_res("R1", "inp", "onoise_total", 1e3),
                ideal_res("R2", "onoise_total", "out", 1e3),
                ideal_res("R3", "out", "gnd", 1e3),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let stage_sims = StageSimulations {
        fixtures: vec![Fixture {
            testbench: MessageField::some(Package {
                top: "bench_onoise_000000".to_string(),
                modules: vec![tb],
                ..Default::default()
            }),
            ..Default::default()
        }],
        simulations: vec![StageSimulation {
            invocation: "split_op".to_string(),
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
                        kind: Some(analysis::Kind::Noise(Box::new(Noise {
                            output: "out".to_string(),
                            source: "VIN".to_string(),
                            start: qty(1e3, "Hz"),
                            stop: qty(1e4, "Hz"),
                            points_per_decade: 2,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    Analysis {
                        kind: Some(analysis::Kind::Op(Box::default())),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };

    let err = compile_stage(&config, &stage_sims, 0, None)
        .expect_err("Op before and after Noise with top-level onoise_total net must fail");
    assert_eq!(err.exit_code(), 1);
    assert!(err.to_string().contains("split_op simulation 0:"), "{err}");
    assert!(err.to_string().contains("onoise_total"), "{err}");
}

// ---------------------------------------------------------------------------
// 4. Real pinned //third_party/ngspice end-to-end piped through ngspice_convert
// ---------------------------------------------------------------------------

/// Parses a binary ngspice `.raw` file header to extract `(plot_name, complex,
/// vector_names)` for testing `ngspice_convert::rename_output_plot` on REAL
/// ngspice output.
fn parse_raw_header_for_test(bytes: &[u8]) -> (String, bool, Vec<String>) {
    let marker = b"Binary:\n";
    let pos = bytes
        .windows(marker.len())
        .position(|w| w == marker)
        .expect("raw file has Binary:\\n");
    let header = std::str::from_utf8(&bytes[..pos]).expect("header UTF-8");
    let mut plot_name = String::new();
    let mut complex = false;
    let mut vectors = Vec::new();
    let mut in_vars = false;
    for line in header.lines() {
        if let Some(rest) = line.strip_prefix("Plotname:") {
            plot_name = rest.trim().to_string();
            in_vars = false;
        } else if let Some(rest) = line.strip_prefix("Flags:") {
            complex = rest.contains("complex");
            in_vars = false;
        } else if line.starts_with("Variables:") {
            in_vars = true;
        } else if in_vars && (line.starts_with('\t') || line.starts_with(' ')) {
            let words: Vec<&str> = line.split_whitespace().collect();
            if words.len() >= 2 {
                vectors.push(words[1].to_ascii_lowercase());
            }
        } else {
            in_vars = false;
        }
    }
    (plot_name, complex, vectors)
}

/// Builds a self-contained synthetic PDK + synthetic ngspice models (BSIM4
/// subcircuit MOSFET, behavioral+resistor+cap resistor subcircuit, diode model)
/// and runs the REAL pinned `//third_party/ngspice` binary on decks produced by
/// `batch_compile`, piping EVERY plot, listing, and read-back through
/// `ngspice_convert`.
#[test]
fn end_to_end_pinned_ngspice_with_ngspice_convert_zero_unmapped_zero_unlisted() {
    let ngspice_bin = rlocation("NGSPICE_BIN");
    let tmp = fresh_temp_dir("e2e_ngspice");
    let models_dir = tmp.join("models");
    fs::create_dir_all(&models_dir).expect("mkdir models");

    // Synthetic BSIM4 MOSFET + behavioral resistor + diode models (no PDK text).
    // Model name `synth_nmos.0` matches cell `synth_nmos` after stripping bin
    // suffix `.0`, matching real binned BSIM4 PDK models for read-back checks.
    // The subcircuit applies Ledare's stress shift formula when `sa > 0 && sb > 0
    // && nf == 1 && ledare_stress != 0`, matching `synth_stress_estimate` below.
    fs::write(
        models_dir.join("synth.lib.tt.section"),
        concat!(
            ".model synth_nmos.0 nmos level=54 version=4.5 vth0=0.4 u0=0.04\n",
            ".model synth_dmod d is=1e-14\n",
            ".subckt synth_nmos d g s b w=1u l=0.5u nf=1 sa=0 sb=0 ad=0 as=0 pd=0 ps=0 ledare_stress=0\n",
            ".param _on = '((sa > 0) && (sb > 0) && (nf == 1) && (ledare_stress != 0)) ? 1 : 0'\n",
            ".param _od = '_on ? (1/(sa + l/2) + 1/(sb + l/2)) : 0'\n",
            ".param _ref = '2/(1e-6 + l/2)'\n",
            ".param _dvth = '_on ? (ledare_stress * (-6.733e-9) / (1 + (-3.279e-7)/w) * (_od - _ref)) : 0'\n",
            ".param _ku = '_on ? (ledare_stress * (-4.228e-8) / (1 + (-3.656e-7)/w)) : 0'\n",
            ".param _mulu0 = '_on ? ((1 + _ku * _od) / (1 + _ku * _ref)) : 1'\n",
            "m0 d g s b synth_nmos.0 w=w l=l nf=nf sa=sa sb=sb ad=ad as=as pd=pd ps=ps delvto=_dvth mulu0=_mulu0\n",
            ".ends synth_nmos\n",
            ".subckt synth_res a b sub w=1u l=2u\n",
            "rt1 a mid 500\n",
            "brb mid b i=v(mid,b)/500\n",
            "c1 mid sub 1f\n",
            ".ends synth_res\n",
        ),
    )
    .expect("write synthetic models");

    let synth_pdk = Pdk {
        name: "synth".to_string(),
        family: "synth".to_string(),
        grid_nm: 5,
        source_drain: MessageField::some(SourceDrain {
            shared_nm: 300,
            end_nm: 300,
            ..Default::default()
        }),
        device_classes: vec![DeviceClass {
            name: "core".to_string(),
            nmos: MessageField::some(MosfetCell {
                cell: "synth_nmos".to_string(),
                ..Default::default()
            }),
            pmos: MessageField::some(MosfetCell {
                cell: "synth_nmos".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        resistor_classes: vec![ResistorClass {
            name: "poly".to_string(),
            cell: "synth_res".to_string(),
            spice: MessageField::some(SpiceGeometry {
                width: "w".to_string(),
                length: "l".to_string(),
                ..Default::default()
            }),
            noise: MessageField::some(ResistorNoise {
                thermal: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        }],
        diode_classes: vec![DiodeClass {
            name: "diode".to_string(),
            cell: "synth_dmod".to_string(),
            spice: MessageField::some(DiodeSpice {
                subcircuit: false,
                area: "area".to_string(),
                perimeter: "pj".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };

    let synth_sim = SimulatorConfig {
        length_unit_m: 1.0,
        mosfet_form: EnumValue::Known(simulation::MosfetForm::SUBCIRCUIT),
        mosfet_parameters: vec![
            "w".to_string(),
            "l".to_string(),
            "nf".to_string(),
            "sa".to_string(),
            "sb".to_string(),
            "ad".to_string(),
            "as".to_string(),
            "pd".to_string(),
            "ps".to_string(),
        ],
        corners: vec![Corner {
            name: "tt".to_string(),
            libs: vec![simulation_rust_proto::ledare::LibSection {
                file: "synth.lib".to_string(),
                section: "tt".to_string(),
                ..Default::default()
            }],
            passive_corners: vec![PassiveCorner {
                name: "tt".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        stress_subcircuits: MessageField::some(StressSubcircuits {
            section: MessageField::some(simulation_rust_proto::ledare::LibSection {
                file: "synth.lib".to_string(),
                section: "tt".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };

    let synth_cell_devices: HashMap<String, Vec<String>> = HashMap::from([
        ("synth_nmos".to_string(), vec!["m0".to_string()]),
        (
            "synth_res".to_string(),
            vec!["rt1".to_string(), "brb".to_string(), "c1".to_string()],
        ),
    ]);

    let synth_stress_estimate = EstimatePart {
        name: "synth_stress".to_string(),
        fills: Some(estimate_part::Fills::Stress(Box::new(DiffusionStress {
            classes: vec![ClassStress {
                device_class: "core".to_string(),
                polarity: "nmos".to_string(),
                kvth0: qty(-6.733e-9, "V*m"),
                ku0: qty(-4.228e-8, "m"),
                wkvth0: qty(-3.279e-7, "m"),
                wku0: qty(-3.656e-7, "m"),
                reference: qty(1.0e-6, "m"),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let synth_config = PdkConfig {
        pdk: synth_pdk,
        simulation: synth_sim,
        cell_devices: synth_cell_devices,
        facts: None,
        estimates: vec![synth_stress_estimate],
    };

    // Fixture with top-level net `onoise_total`, subcircuit net `DUT.onoise_total`,
    // MOSFET, subcircuit resistor (with behavioral `brb`), primitive diode `D1`,
    // inductor, voltage/current sources, switches (`B`, `R#control`, `G#control`), VCVS (`E`),
    // and VCCS (`G`) both at top level and inside `DUT`!
    let dut = Module {
        name: "synth_dut".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("vdd", port::Role::SUPPLY),
            port_inout("vss", port::Role::GROUND),
            port_inout("inp", port::Role::SIGNAL),
            port_inout("out", port::Role::SIGNAL),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "vdd".to_string(),
                "vss".to_string(),
                "inp".to_string(),
                "onoise_total".to_string(),
                "out".to_string(),
                "sw_mid".to_string(),
                "e_mid".to_string(),
                "g_mid".to_string(),
            ],
            devices: vec![
                mosfet_dev(
                    "M1",
                    "out",
                    "inp",
                    "vss",
                    "vss",
                    Polarity::NMOS,
                    "synth_nmos",
                    1,
                ),
                pdk_resistor_dev("R1", "vdd", "onoise_total", "vss", "synth_res"),
                ideal_res("R2", "onoise_total", "out", 1e3),
                pdk_diode_dev("D1", "vss", "out", "synth_dmod"),
                switch_dev("SW1", "out", "sw_mid", "inp", "vss", 1e3, 1e12, 0.5, 0.1),
                ideal_res("RSW_MID", "sw_mid", "vss", 10e3),
                vcvs_dev("E1", "e_mid", "vss", "sw_mid", "vss", 2.0),
                ideal_res("RE_MID", "e_mid", "vss", 10e3),
                vccs_dev("G1", "g_mid", "vss", "e_mid", "vss", 1e-3),
                ideal_res("RG_MID", "g_mid", "vss", 1e3),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tb = Module {
        name: "bench_e2e_000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "gnd".to_string(),
                "vdd".to_string(),
                "inp".to_string(),
                "onoise_total".to_string(),
                "out".to_string(),
                "swout".to_string(),
                "eout".to_string(),
                "gout".to_string(),
                "unused_net".to_string(),
            ],
            devices: vec![
                vsource("VDD", "vdd", "gnd", 1.8, 0.0),
                vsource("VIN", "inp", "gnd", 0.9, 1.0),
                ideal_res("RTOP", "inp", "onoise_total", 1e3),
                ideal_res("RTOP2", "onoise_total", "gnd", 1e3),
                ideal_cap("CLOAD", "out", "gnd", 1e-12),
                Device {
                    name: "L1".to_string(),
                    kind: Some(device::Kind::IdealInductor(Box::new(IdealInductor {
                        a: "out".to_string(),
                        b: "gnd".to_string(),
                        henries: 1e-6,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "IIB".to_string(),
                    kind: Some(device::Kind::CurrentSource(Box::new(CurrentSource {
                        p: "vdd".to_string(),
                        n: "out".to_string(),
                        value: MessageField::some(SourceValue {
                            dc: 1e-6,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                switch_dev("S1", "out", "swout", "inp", "gnd", 1e3, 1e12, 0.5, 0.1),
                ideal_res("RSW1", "swout", "gnd", 10e3),
                vcvs_dev("EAMP", "eout", "gnd", "inp", "gnd", 1.0),
                ideal_res("RE1", "eout", "gnd", 1e3),
                vccs_dev("GGM", "gout", "gnd", "inp", "gnd", 1e-3),
                ideal_res("RG1", "gout", "gnd", 1e3),
            ],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: "synth_dut".to_string(),
                connections: [
                    ("vdd", "vdd"),
                    ("vss", "gnd"),
                    ("inp", "inp"),
                    ("out", "out"),
                ]
                .into_iter()
                .map(|(k, v)| Connection {
                    port: k.to_string(),
                    net: v.to_string(),
                    ..Default::default()
                })
                .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let fix = Fixture {
        testbench: MessageField::some(Package {
            top: "bench_e2e_000000".to_string(),
            modules: vec![dut, tb],
            ..Default::default()
        }),
        ..Default::default()
    };

    // Fixture 1: extracted `Cards` module with one stressed BSIM4 finger
    // (`sa = 5e-7`, `sb = 5e-7`, `nf = 1`, `stress_scale = 1.0`).
    let stressed_dut = Module {
        name: "synth_stressed_dut".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_inout("vdd", port::Role::SUPPLY),
            port_inout("vss", port::Role::GROUND),
            port_inout("inp", port::Role::SIGNAL),
            port_inout("out", port::Role::SIGNAL),
        ],
        body: Some(module::Body::Cards(Box::new(Cards {
            cards: vec![
                cards::Card {
                    name: "X0".to_string(),
                    element: Some(cards::card::Element::Device(Box::new(cards::Device {
                        cell: "synth_nmos".to_string(),
                        nets: vec![
                            "out".to_string(),
                            "inp".to_string(),
                            "vss".to_string(),
                            "vss".to_string(),
                        ],
                        parameters: vec![
                            cards::Parameter {
                                name: "w".to_string(),
                                value: "2e-6".to_string(),
                                ..Default::default()
                            },
                            cards::Parameter {
                                name: "l".to_string(),
                                value: "5e-7".to_string(),
                                ..Default::default()
                            },
                            cards::Parameter {
                                name: "nf".to_string(),
                                value: "1".to_string(),
                                ..Default::default()
                            },
                            cards::Parameter {
                                name: "sa".to_string(),
                                value: "5e-7".to_string(),
                                ..Default::default()
                            },
                            cards::Parameter {
                                name: "sb".to_string(),
                                value: "5e-7".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                cards::Card {
                    name: "R0".to_string(),
                    element: Some(cards::card::Element::Resistor(Box::new(cards::Ideal {
                        nets: vec!["vdd".to_string(), "out".to_string()],
                        value: "1000".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let stressed_tb = Module {
        name: "bench_stress_000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![port_inout("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "gnd".to_string(),
                "vdd".to_string(),
                "inp".to_string(),
                "out".to_string(),
            ],
            devices: vec![
                vsource("VDD", "vdd", "gnd", 1.8, 0.0),
                vsource("VIN", "inp", "gnd", 0.9, 0.0),
            ],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: "synth_stressed_dut".to_string(),
                connections: [
                    ("vdd", "vdd"),
                    ("vss", "gnd"),
                    ("inp", "inp"),
                    ("out", "out"),
                ]
                .into_iter()
                .map(|(k, v)| Connection {
                    port: k.to_string(),
                    net: v.to_string(),
                    ..Default::default()
                })
                .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let fix_stressed = Fixture {
        testbench: MessageField::some(Package {
            top: "bench_stress_000000".to_string(),
            modules: vec![stressed_dut, stressed_tb],
            ..Default::default()
        }),
        annotated: vec![Annotated {
            module: "synth_stressed_dut".to_string(),
            stress_scale: Some(1.0),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Fixture 2: conflicting parallel voltage sources so ngspice's operating
    // point fails (`"no operating point"` + `no_operating_point` capture vector).
    let fix_no_op = Fixture {
        testbench: MessageField::some(Package {
            top: "bench_noop_000000".to_string(),
            modules: vec![Module {
                name: "bench_noop_000000".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![port_inout("gnd", port::Role::GROUND)],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string(), "conflict".to_string()],
                    devices: vec![
                        vsource("V1", "conflict", "gnd", 1.0, 0.0),
                        vsource("V2", "conflict", "gnd", 2.0, 0.0),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };

    // Simulation 0: Op + Dc + Ac + Tran + Noise (all 7 plot roles + capture + read_back).
    let all_analyses_sim = Simulation {
        analyses: vec![
            Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            },
            Analysis {
                kind: Some(analysis::Kind::Dc(Box::new(Dc {
                    source: "VIN".to_string(),
                    start: qty(0.5, "V"),
                    stop: qty(1.0, "V"),
                    step: qty(0.5, "V"),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Analysis {
                kind: Some(analysis::Kind::Ac(Box::new(Ac {
                    start: qty(1e3, "Hz"),
                    stop: qty(1e4, "Hz"),
                    points_per_decade: 2,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Analysis {
                kind: Some(analysis::Kind::Tran(Box::new(Tran {
                    step: qty(1e-9, "s"),
                    stop: qty(2e-9, "s"),
                    method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Analysis {
                kind: Some(analysis::Kind::Noise(Box::new(Noise {
                    output: "out".to_string(),
                    source: "VIN".to_string(),
                    start: qty(1e3, "Hz"),
                    stop: qty(1e4, "Hz"),
                    points_per_decade: 2,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        probes: vec!["DUT.onoise_total".to_string()],
        ..Default::default()
    };

    // Simulation 1: All 7 plot roles WITH `Kept` (`savecurrents_bsim4` across
    // EVERY role and EVERY device letter M, D, R, C, L, B, V, I, E, G!).
    let mut all_roles_kept_sim = all_analyses_sim.clone();
    attach_kept(
        &mut all_roles_kept_sim,
        &[Kept {
            device: vec!["DUT".to_string(), "M1".to_string()],
            quantity: "channel_current".to_string(),
            ..Default::default()
        }],
    );

    let simple_op = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Op(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };

    let stage_sims = StageSimulations {
        fixtures: vec![fix, fix_stressed, fix_no_op],
        simulations: vec![
            StageSimulation {
                invocation: "all_roles".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(all_analyses_sim),
                ..Default::default()
            },
            StageSimulation {
                invocation: "all_roles_savecurrents".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(all_roles_kept_sim),
                ..Default::default()
            },
            StageSimulation {
                invocation: "stressed_finger".to_string(),
                position: 0,
                fixture: 1,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(simple_op.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "no_op_capture".to_string(),
                position: 0,
                fixture: 2,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(simple_op.clone()),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let batch = compile_stage(&synth_config, &stage_sims, 0, None).expect("compile synth");
    assert_eq!(batch.requests[SET_ORDINARY].len(), 4);

    let mut synth_gate_cells = GateCells::default();
    for (cell, devs) in &synth_config.cell_devices {
        synth_gate_cells
            .add_devices(cell, devs)
            .expect("synth add_devices");
    }
    synth_gate_cells
        .add_class("synth_nmos", "mosfet")
        .expect("nmos");
    synth_gate_cells
        .add_class("synth_res", "resistor")
        .expect("res");
    synth_gate_cells
        .add_class("synth_dmod", "diode")
        .expect("diode");

    let mut seen_roles: BTreeSet<Role> = BTreeSet::new();
    let mut saw_channel_current = false;
    let mut saw_top_onoise_net = false;
    let mut saw_bare_onoise_before_noise = false;
    let mut saw_wrapped_onoise_after_noise = false;
    let mut saw_subckt_onoise_net = false;
    let mut saw_output_noise_total = false;
    let mut saw_resistor_piece_listed = false;
    let mut saw_stressed_finger_ok = false;
    let mut saw_unsolved_capture = false;
    let mut saw_top_switch_saved_i = false;
    let mut saw_dut_switch_saved_i = false;
    let mut saw_top_vccs_saved_i = false;
    let mut saw_dut_vccs_saved_i = false;
    let mut saw_switch_devices_listed = false;

    for (session_sha, req_bytes) in &batch.requests[SET_ORDINARY] {
        let req = build_decode::decode::<NgspiceSessionRequest>(req_bytes).expect("decode req");
        assert_request_matches_gate_resolver(
            &req,
            &synth_gate_cells,
            &format!("synth session {session_sha}"),
        );
        let is_no_op = req.deck.contains("bench_noop_");
        let is_stressed = req.deck.contains("bench_stress_");
        let is_all_roles = req.deck.contains("bench_e2e_");

        let run_dir = tmp.join(format!("run_{session_sha}"));
        fs::create_dir_all(&run_dir).expect("mkdir run");
        let deck_text = req
            .deck
            .replace("@LEDARE_MODELS@", &models_dir.to_string_lossy())
            .replace("@LEDARE_OUTPUT@", ".");
        let deck_path = run_dir.join("deck.sp");
        fs::write(&deck_path, deck_text).expect("write deck");

        let out = Command::new(&ngspice_bin)
            .arg("-b")
            .arg(&deck_path)
            .current_dir(&run_dir)
            .output()
            .expect("run pinned ngspice");
        if !is_no_op {
            assert!(
                out.status.success(),
                "ngspice failed:\nstdout:\n{}\nstderr:\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }

        let mut read_back_texts: BTreeMap<String, String> = BTreeMap::new();
        for output in &req.outputs {
            let file_path = run_dir.join(&output.name);
            if is_no_op && !file_path.exists() {
                // On the failed-op testbench, the analysis `0_0.raw` is not
                // produced, while the post-analysis capture `0_op.raw` and
                // `0_devices.show` ARE produced with `no_operating_point`.
                assert_eq!(output.role, "op");
                continue;
            }
            assert!(
                file_path.exists(),
                "ngspice did not produce declared output {}",
                output.name
            );
            match output.kind.as_known() {
                Some(ngspice_output::Kind::PLOT) => {
                    let raw = fs::read(&file_path).expect("read raw");
                    let (plot_name, complex, vec_names) = parse_raw_header_for_test(&raw);
                    if !is_no_op {
                        assert!(
                            plot_name
                                .to_ascii_lowercase()
                                .starts_with(&output.plot_prefix),
                            "plot {plot_name:?} does not start with {:?}",
                            output.plot_prefix
                        );
                    }
                    // Explicitly pin ngspice-47's raw vector spelling flip for
                    // top-level net `onoise_total`: bare `onoise_total` before
                    // `noise` (`op`) and `v(onoise_total)` after `noise` (`capture`).
                    if is_all_roles && output.role == "op" {
                        assert!(
                            vec_names.contains(&"onoise_total".to_string()),
                            "expected bare raw vector `onoise_total` before noise: {vec_names:?}"
                        );
                        assert!(
                            !vec_names.contains(&"v(onoise_total)".to_string()),
                            "did not expect wrapped `v(onoise_total)` before noise: {vec_names:?}"
                        );
                        saw_bare_onoise_before_noise = true;
                    }
                    if is_all_roles && output.role == "capture" {
                        assert!(
                            vec_names.contains(&"v(onoise_total)".to_string()),
                            "expected wrapped raw vector `v(onoise_total)` after noise: {vec_names:?}"
                        );
                        assert!(
                            !vec_names.contains(&"onoise_total".to_string()),
                            "did not expect bare `onoise_total` after noise: {vec_names:?}"
                        );
                        saw_wrapped_onoise_after_noise = true;
                    }
                    let renamed = rename_output_plot(
                        &req.tables,
                        output,
                        &plot_name,
                        complex,
                        &vec_names,
                    )
                    .unwrap_or_else(|err| {
                        panic!(
                            "unmapped vector in {} (role={}): {err}\nraw vectors: {vec_names:?}",
                            output.name, output.role
                        )
                    });
                    seen_roles.insert(renamed.role);
                    for v in &renamed.vectors {
                        if v.label == "DUT.M1[channel_current]" {
                            saw_channel_current = true;
                        }
                        if v.label == "S1[saved_i]" {
                            saw_top_switch_saved_i = true;
                        }
                        if v.label == "DUT.SW1[saved_i]" {
                            saw_dut_switch_saved_i = true;
                        }
                        if v.label == "GGM[saved_i]" {
                            saw_top_vccs_saved_i = true;
                        }
                        if v.label == "DUT.G1[saved_i]" {
                            saw_dut_vccs_saved_i = true;
                        }
                        if renamed.role == Role::Op && v.label == "v(onoise_total)" {
                            saw_top_onoise_net = true;
                        }
                        if renamed.role == Role::Op && v.label == "v(DUT.onoise_total)" {
                            saw_subckt_onoise_net = true;
                        }
                        if renamed.role == Role::NoiseTotals && v.label == "output_noise_total" {
                            saw_output_noise_total = true;
                        }
                        if is_no_op
                            && renamed.role == Role::Capture
                            && v.label == "no_operating_point"
                        {
                            saw_unsolved_capture = true;
                        }
                    }
                }
                Some(ngspice_output::Kind::LISTING) => {
                    let text = fs::read_to_string(&file_path).expect("read listing");
                    let devices = convert_listing(&output.result, &text, &req.devices)
                        .unwrap_or_else(|err| {
                            panic!("unlisted/malformed listing {}: {err}\n{text}", output.name)
                        });
                    if is_no_op {
                        assert!(!devices.solved);
                        assert!(devices.devices.is_empty());
                    } else {
                        assert!(devices.solved);
                        assert!(!devices.devices.is_empty());
                        if devices
                            .devices
                            .iter()
                            .any(|d| d.card == ["DUT", "R1"] && d.piece == "brb")
                        {
                            saw_resistor_piece_listed = true;
                        }
                        if is_all_roles {
                            for (card, expected_kind) in [
                                (&["S1"][..], "ASRC"),
                                (&["GS1#control"][..], "VCCS"),
                                (&["DUT", "SW1"][..], "ASRC"),
                                (&["DUT", "GSW1#control"][..], "VCCS"),
                                (&["EAMP"][..], "VCVS"),
                                (&["DUT", "E1"][..], "VCVS"),
                                (&["GGM"][..], "VCCS"),
                                (&["DUT", "G1"][..], "VCCS"),
                            ] {
                                let dev = devices
                                    .devices
                                    .iter()
                                    .find(|d| d.card == card && d.piece.is_empty())
                                    .unwrap_or_else(|| {
                                        panic!(
                                            "missing listed device {card:?} in {:?}",
                                            devices.devices
                                        )
                                    });
                                assert_eq!(dev.device_class, "other", "{card:?}");
                                assert_eq!(dev.kind, expected_kind, "{card:?}");
                            }
                            saw_switch_devices_listed = true;
                        }
                    }
                }
                Some(ngspice_output::Kind::READ_BACK) => {
                    let text = fs::read_to_string(&file_path).expect("read read_back");
                    read_back_texts.insert(output.name.clone(), text);
                }
                _ => panic!("unexpected output kind"),
            }
        }

        if is_no_op {
            continue;
        }
        let borrowed: BTreeMap<String, &str> = read_back_texts
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str()))
            .collect();
        let records = convert_read_backs(req.read_back.as_option(), &req.outputs, &borrowed)
            .expect("convert read_backs");
        assert_eq!(records.len(), 2); // whole + seed 0
        assert_eq!(records[0].name, "read_back");
        assert!(records[0].problems.is_empty(), "{:?}", records[0]);
        assert_eq!(records[1].name, "read_back_0");
        assert!(records[1].unread.is_empty(), "{:?}", records[1]);
        assert!(records[1].problems.is_empty(), "{:?}", records[1]);
        assert_eq!(records[1].counts[0].name, "fingers");
        assert_eq!(records[1].counts[1].name, "instances");
        assert_eq!(records[1].counts[1].count, 1);
        if is_stressed {
            assert_eq!(records[1].counts[0].count, 1);
            assert_eq!(records[1].values.len(), 1);
            assert_eq!(records[1].values[0].name, "scale");
            assert_eq!(records[1].values[0].values[0].value, Some(1.0));
            saw_stressed_finger_ok = true;
        } else {
            assert_eq!(records[1].counts[0].count, 0);
        }
    }

    assert_eq!(
        seen_roles,
        BTreeSet::from(Role::ALL),
        "must cover all 7 plot roles end-to-end"
    );
    assert!(saw_channel_current, "must rename DUT.M1[channel_current]");
    assert!(saw_top_switch_saved_i, "must rename S1[saved_i]");
    assert!(saw_dut_switch_saved_i, "must rename DUT.SW1[saved_i]");
    assert!(saw_top_vccs_saved_i, "must rename GM[saved_i]");
    assert!(saw_dut_vccs_saved_i, "must rename DUT.G1[saved_i]");
    assert!(
        saw_switch_devices_listed,
        "must convert ASRC/VCVS/VCCS listings (including #control) with class other"
    );
    assert!(saw_top_onoise_net, "must rename top-level onoise_total net");
    assert!(
        saw_bare_onoise_before_noise,
        "must observe bare `onoise_total` raw vector before noise"
    );
    assert!(
        saw_wrapped_onoise_after_noise,
        "must observe wrapped `v(onoise_total)` raw vector after noise"
    );
    assert!(
        saw_subckt_onoise_net,
        "must rename subcircuit DUT.onoise_total net"
    );
    assert!(
        saw_output_noise_total,
        "must rename output_noise_total in noise_totals"
    );
    assert!(
        saw_resistor_piece_listed,
        "must convert multi-piece resistor cell listing"
    );
    assert!(
        saw_stressed_finger_ok,
        "must verify stressed BSIM4 finger read-back through real ngspice"
    );
    assert!(
        saw_unsolved_capture,
        "must convert failed capture listing and no_operating_point plot"
    );

    // Bare `save` lines and single-vector operating-point plots must be refused
    // cleanly (exit 1, naming each simulation) because ngspice-47's default save
    // writes internal nodes inside `.include`'d PDK cells (e.g. `v(xrp.mid)`),
    // drops default vectors under `savecurrents_bsim4`, and appends `v(all)` to
    // single-vector `op`/`capture` plots.
    // 1. Ground-only switch + grounded PDK resistor (`synth_res` has internal `mid`).
    let fix_gnd_pdk_res = Fixture {
        testbench: MessageField::some(Package {
            top: "bench_gndres_0000".to_string(),
            modules: vec![Module {
                name: "bench_gndres_0000".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![port_inout("gnd", port::Role::GROUND)],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string()],
                    devices: vec![
                        switch_dev("S1", "gnd", "gnd", "gnd", "gnd", 1e3, 1e12, 0.5, 0.1),
                        pdk_resistor_dev("RP", "gnd", "gnd", "gnd", "synth_res"),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    // 2. Ground-only switch pair sharing an identical `Cards` child module `ch`
    //    where one fixture attaches a schematic with 2 inner capture nets (`a`, `b`)
    //    and the other has no inner capture nets.
    let gnd_cards_pkg = Package {
        top: "bench_gndmrg_0000".to_string(),
        modules: vec![
            Module {
                name: "ch_cards".to_string(),
                kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                ports: vec![port_inout("vss", port::Role::GROUND)],
                body: Some(module::Body::Cards(Box::new(Cards {
                    cards: vec![
                        cards::Card {
                            name: "R1".to_string(),
                            element: Some(cards::card::Element::Resistor(Box::new(cards::Ideal {
                                nets: vec!["a".to_string(), "vss".to_string()],
                                value: "1000".to_string(),
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                        cards::Card {
                            name: "R2".to_string(),
                            element: Some(cards::card::Element::Resistor(Box::new(cards::Ideal {
                                nets: vec!["b".to_string(), "vss".to_string()],
                                value: "1000".to_string(),
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "bench_gndmrg_0000".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![port_inout("gnd", port::Role::GROUND)],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string()],
                    devices: vec![switch_dev(
                        "S1", "gnd", "gnd", "gnd", "gnd", 1e3, 1e12, 0.5, 0.1,
                    )],
                    instances: vec![Instance {
                        name: "CH".to_string(),
                        module: "ch_cards".to_string(),
                        connections: vec![Connection {
                            port: "vss".to_string(),
                            net: "gnd".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let fix_gnd_merged_plain = Fixture {
        testbench: MessageField::some(gnd_cards_pkg.clone()),
        ..Default::default()
    };
    let fix_gnd_merged_inner = Fixture {
        testbench: MessageField::some(gnd_cards_pkg),
        annotated: vec![Annotated {
            module: "ch_cards".to_string(),
            schematic: MessageField::some(Package {
                top: "ch_cards".to_string(),
                modules: vec![Module {
                    name: "ch_cards".to_string(),
                    kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                    ports: vec![port_inout("vss", port::Role::GROUND)],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["vss".to_string(), "a".to_string(), "b".to_string()],
                        devices: vec![
                            ideal_res("R1", "a", "vss", 1e3),
                            ideal_res("R2", "b", "vss", 1e3),
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    // 3. Ground-only switch fixture with a child having 1 internal capture net `mid`.
    let fix_gnd_single_capture = Fixture {
        testbench: MessageField::some(Package {
            top: "bench_gnd1cap_0000".to_string(),
            modules: vec![
                Module {
                    name: "ch_one".to_string(),
                    kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                    ports: vec![port_inout("vss", port::Role::GROUND)],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["vss".to_string(), "mid".to_string()],
                        devices: vec![ideal_res("R1", "mid", "vss", 1e3)],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Module {
                    name: "bench_gnd1cap_0000".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: vec![port_inout("gnd", port::Role::GROUND)],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["gnd".to_string()],
                        devices: vec![switch_dev(
                            "S1", "gnd", "gnd", "gnd", "gnd", 1e3, 1e12, 0.5, 0.1,
                        )],
                        instances: vec![Instance {
                            name: "CH".to_string(),
                            module: "ch_one".to_string(),
                            connections: vec![Connection {
                                port: "vss".to_string(),
                                net: "gnd".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    // 4. Ground-only switch `Tran` with kept MOSFET (`savecurrents_bsim4`).
    let fix_gnd_savecurrents = Fixture {
        testbench: MessageField::some(Package {
            top: "bench_gndsc_0000".to_string(),
            modules: vec![Module {
                name: "bench_gndsc_0000".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![port_inout("gnd", port::Role::GROUND)],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string()],
                    devices: vec![
                        switch_dev("S1", "gnd", "gnd", "gnd", "gnd", 1e3, 1e12, 0.5, 0.1),
                        mosfet_dev(
                            "M1",
                            "gnd",
                            "gnd",
                            "gnd",
                            "gnd",
                            Polarity::NMOS,
                            "synth_nmos",
                            1,
                        ),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut gnd_sc_sim = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Tran(Box::new(Tran {
                step: qty(1e-9, "s"),
                stop: qty(10e-9, "s"),
                method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    attach_kept(
        &mut gnd_sc_sim,
        &[Kept {
            device: vec!["M1".to_string()],
            quantity: "channel_current".to_string(),
            ..Default::default()
        }],
    );
    // 5. Non-bare single-vector `Op` and `Tran` (1 top-level net `only_net`,
    //    no voltage source, no `savecurrents` -> `save v(only_net)` alone,
    //    which makes ngspice-47's `write ... all` append `v(all)`).
    let fix_single_vec = Fixture {
        testbench: MessageField::some(Package {
            top: "bench_onevec_0000".to_string(),
            modules: vec![Module {
                name: "bench_onevec_0000".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![port_inout("gnd", port::Role::GROUND)],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string(), "only_net".to_string()],
                    devices: vec![
                        ideal_res("R1", "only_net", "gnd", 1e3),
                        Device {
                            name: "I1".to_string(),
                            kind: Some(device::Kind::CurrentSource(Box::new(CurrentSource {
                                p: "gnd".to_string(),
                                n: "only_net".to_string(),
                                value: MessageField::some(SourceValue {
                                    dc: 1e-6,
                                    ..Default::default()
                                }),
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
        }),
        ..Default::default()
    };
    let simple_tran = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Tran(Box::new(Tran {
                step: qty(1e-9, "s"),
                stop: qty(10e-9, "s"),
                method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let refused_stage = StageSimulations {
        fixtures: vec![
            fix_gnd_pdk_res,
            fix_gnd_merged_plain,
            fix_gnd_merged_inner,
            fix_gnd_single_capture,
            fix_gnd_savecurrents,
            fix_single_vec,
        ],
        simulations: vec![
            StageSimulation {
                invocation: "gnd_pdk_res".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(simple_op.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "gnd_merged_plain".to_string(),
                position: 0,
                fixture: 1,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(simple_op.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "gnd_merged_inner".to_string(),
                position: 0,
                fixture: 2,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(simple_op.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "gnd_single_capture".to_string(),
                position: 0,
                fixture: 3,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(simple_op.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "gnd_savecurrents".to_string(),
                position: 0,
                fixture: 4,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(gnd_sc_sim),
                ..Default::default()
            },
            StageSimulation {
                invocation: "single_vec_op".to_string(),
                position: 0,
                fixture: 5,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(simple_op),
                ..Default::default()
            },
            StageSimulation {
                invocation: "single_vec_capture".to_string(),
                position: 0,
                fixture: 5,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(simple_tran),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let refused_err =
        compile_stage(&synth_config, &refused_stage, 0, None).expect_err("must refuse");
    assert_eq!(refused_err.exit_code(), 1, "{refused_err}");
    let batch_compile::BatchError::Compile(refused_msgs) = refused_err else {
        panic!("expected BatchError::Compile, got {refused_err:?}");
    };
    assert_eq!(refused_msgs.len(), 7, "{refused_msgs:#?}");
    for (sim_label, expected_reason) in [
        ("gnd_pdk_res simulation 0", "bare `save`"),
        ("gnd_merged_plain simulation 0", "bare `save`"),
        ("gnd_merged_inner simulation 0", "bare `save`"),
        ("gnd_single_capture simulation 0", "bare `save`"),
        ("gnd_savecurrents simulation 0", "bare `save`"),
        ("single_vec_op simulation 0", "v(all)"),
        ("single_vec_capture simulation 0", "v(all)"),
    ] {
        assert!(
            refused_msgs
                .iter()
                .any(|m| m.contains(sim_label) && m.contains(expected_reason)),
            "missing expected refusal ({sim_label:?}, {expected_reason:?}) in {refused_msgs:#?}"
        );
    }

    // 6. The same single-vector fixture with a switch whose every pin is on
    //    `gnd` or `only_net`: its deck writes each plot plainly (`set
    //    plainwrite`), which writes `v(only_net)` alone, so its `Op` and its
    //    `Tran`'s capture compile, each table maps that vector alone, and the
    //    pinned ngspice writes it alone.
    let mut fix_plain_single = refused_stage.fixtures[5].clone();
    let Some(module::Body::Netlist(plain_netlist)) =
        &mut fix_plain_single.testbench.get_or_insert_default().modules[0].body
    else {
        unreachable!()
    };
    plain_netlist.devices.push(switch_dev(
        "S1", "only_net", "gnd", "gnd", "gnd", 1e3, 1e12, 0.5, 0.1,
    ));
    let plain_stage = StageSimulations {
        fixtures: vec![fix_plain_single],
        simulations: vec![
            StageSimulation {
                invocation: "plain_single_op".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: refused_stage.simulations[5].simulation.clone(),
                ..Default::default()
            },
            StageSimulation {
                invocation: "plain_single_capture".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: refused_stage.simulations[6].simulation.clone(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let plain_batch = compile_stage(&synth_config, &plain_stage, 0, None)
        .expect("a plain single-vector deck compiles");
    assert_eq!(plain_batch.requests[SET_ORDINARY].len(), 2);
    let mut plain_roles: BTreeSet<Role> = BTreeSet::new();
    for (session_sha, req_bytes) in &plain_batch.requests[SET_ORDINARY] {
        let req = build_decode::decode::<NgspiceSessionRequest>(req_bytes).expect("decode req");
        assert!(req.deck.contains("\nset plainwrite\n"), "{}", req.deck);
        let run_dir = tmp.join(format!("plain_{session_sha}"));
        fs::create_dir_all(&run_dir).expect("mkdir run");
        let deck_text = req
            .deck
            .replace("@LEDARE_MODELS@", &models_dir.to_string_lossy())
            .replace("@LEDARE_OUTPUT@", ".");
        let deck_path = run_dir.join("deck.sp");
        fs::write(&deck_path, deck_text).expect("write deck");
        let out = Command::new(&ngspice_bin)
            .arg("-b")
            .arg(&deck_path)
            .current_dir(&run_dir)
            .output()
            .expect("run pinned ngspice");
        assert!(
            out.status.success(),
            "ngspice failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        for output in &req.outputs {
            if output.kind.as_known() != Some(ngspice_output::Kind::PLOT)
                || !matches!(output.role.as_str(), "op" | "capture")
            {
                continue;
            }
            let table = &req.tables[output.table as usize];
            let mut mapped: Vec<&str> = table.vectors.iter().map(|v| v.ngspice.as_str()).collect();
            mapped.retain(|name| *name != "no_operating_point");
            assert_eq!(mapped, ["v(only_net)"], "{} table", output.role);
            let raw = fs::read(run_dir.join(&output.name)).expect("read raw");
            let (plot_name, complex, vec_names) = parse_raw_header_for_test(&raw);
            assert_eq!(vec_names, ["v(only_net)"], "{} plot", output.role);
            let renamed = rename_output_plot(&req.tables, output, &plot_name, complex, &vec_names)
                .unwrap_or_else(|err| panic!("{} (role={}): {err}", output.name, output.role));
            assert_eq!(
                renamed
                    .vectors
                    .iter()
                    .map(|v| v.label.as_str())
                    .collect::<Vec<_>>(),
                ["v(only_net)"]
            );
            plain_roles.insert(renamed.role);
        }
    }
    assert_eq!(plain_roles, BTreeSet::from([Role::Op, Role::Capture]));

    // Direct `DeckModel::parse` also refuses decks that run analyses without an
    // active `save` filter (either never set or cleared by `delete all`).
    for (label, bad_deck) in [
        (
            "no save before op",
            "* ledare testbench nosave\nR1 a 0 1k\nR2 b 0 1k\n.control\nop\n.endc\n.end\n",
        ),
        (
            "delete all clears save before tran",
            "* ledare testbench delsave\nR1 a 0 1k\nR2 b 0 1k\n.control\nsave v(a) v(b)\nop\ndelete all\ntran 1n 10n\n.endc\n.end\n",
        ),
    ] {
        let err = DeckModel::parse(bad_deck, &synth_config.pdk, &synth_config.cell_devices)
            .expect_err(label);
        assert!(
            err.contains("without an active `save` filter"),
            "{label}: unexpected error {err:?}"
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}

/// An operating point's plot written plainly, between `set plainwrite` and
/// `unset plainwrite`, maps its one vector, where ngspice writes no synthetic
/// `v(all)`; of none it is refused, as ngspice's plain write of a plot of
/// none writes its constants' plot; a role written plainly and ordinarily
/// both, and an ordinary write of one vector, are refused for `v(all)`.
#[test]
fn plain_operating_point_plots_map_one_vector_and_refuse_none() {
    let deck = |saves: &str, op_write: &str, capture_write: &str| {
        format!(
            "* ledare testbench plain\nR1 a 0 1k\nI1 0 a 1u\n.control\n{saves}\ndestroy all\nop\n\
             {op_write}\ndestroy all\nset ledare_status = $sim_status\nop >& ledare_capture.log\n\
             if $sim_status = 0\n{capture_write}\nelse\nlet no_operating_point = 1\n\
             setscale no_operating_point\nwrite $ledare_point no_operating_point\nend\n\
             set sim_status = $ledare_status\n.endc\n.end\n"
        )
    };
    let plain = |write: &str| format!("set plainwrite\n{write}\nunset plainwrite");
    let op_write = "write /out/0_0.raw all";
    let capture_write = "write $ledare_point all";
    let tables = |text: &str| {
        let model = DeckModel::parse(text, &Pdk::default(), &HashMap::new()).expect("parse");
        (model.table_for(Role::Op), model.table_for(Role::Capture))
    };
    let names = |table: &Table| -> Vec<String> {
        table.vectors.iter().map(|v| v.ngspice.clone()).collect()
    };

    let (op, capture) = tables(&deck("save v(a)", &plain(op_write), &plain(capture_write)));
    assert_eq!(names(&op.unwrap()), ["v(a)"]);
    assert_eq!(names(&capture.unwrap()), ["no_operating_point", "v(a)"]);

    let (op, capture) = tables(&deck("save v(a)", op_write, capture_write));
    for refusal in [op.unwrap_err(), capture.unwrap_err()] {
        assert!(refusal.contains("saves only 1"), "{refusal}");
        assert!(refusal.contains("v(all)"), "{refusal}");
    }

    // Plain and ordinary writes of the same role: the ordinary one appends
    // `v(all)`.
    let mixed = deck("save v(a)", &plain(op_write), capture_write).replace(
        "destroy all\nset ledare_status",
        &format!("destroy all\nop\n{op_write}\ndestroy all\nset ledare_status"),
    );
    let (op, capture) = tables(&mixed);
    assert!(op.unwrap_err().contains("v(all)"));
    assert!(capture.unwrap_err().contains("v(all)"));

    // No vector: `v(b)` names no node of the deck.
    let (op, capture) = tables(&deck("save v(b)", &plain(op_write), &plain(capture_write)));
    for refusal in [op.unwrap_err(), capture.unwrap_err()] {
        assert!(
            refusal.contains("saves no operating-point vector"),
            "{refusal}"
        );
        assert!(refusal.contains("constants' plot"), "{refusal}");
    }
}

// ---------------------------------------------------------------------------
// 5. Review-fix regression tests (bindings collisions, decode_kept, state
//    validation, case-insensitive Cards kept, atomic write_stage_output)
// ---------------------------------------------------------------------------

#[test]
fn gate_case_gradient_split_mosfet_collision_with_m1_f0_instance_and_sibling_device() {
    for pdk in RealPdk::BOTH {
        // Subcircuit for a child instance literally named `M1_f0`.
        let sub = Module {
            name: "tiny_load".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_inout("a", port::Role::SIGNAL),
                port_inout("b", port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".to_string(), "b".to_string()],
                devices: vec![ideal_res("R1", "a", "b", 1e3)],
                ..Default::default()
            }))),
            ..Default::default()
        };

        // Case A: 2-finger gradient-split MOSFET `M1` beside child `.subckt`
        // instance literally named `M1_f0`.
        // Case B: sibling 1-finger MOSFET `M1_f0` placed BEFORE 2-finger
        // gradient-split MOSFET `M1` so `Names::alloc` allocates `M1_f0` to
        // the sibling and suffixes `M1`'s first finger (`M1_f0_1` / `M1_f1`).
        // Case C: Case B with a `Drive` on `VIN`, which canonicalizes `M1`
        // before `M1_f0` while keeping the `M1_f0` name reservation.
        let dut_a = Module {
            name: "dut_inst_collide".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_inout("inp", port::Role::SIGNAL),
                port_inout("out", port::Role::SIGNAL),
                port_inout("vss", port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["inp".to_string(), "out".to_string(), "vss".to_string()],
                devices: vec![mosfet_dev(
                    "M1",
                    "out",
                    "inp",
                    "vss",
                    "vss",
                    Polarity::NMOS,
                    pdk.nmos_cell(),
                    2,
                )],
                instances: vec![Instance {
                    name: "M1_f0".to_string(),
                    module: "tiny_load".to_string(),
                    connections: [("a", "out"), ("b", "vss")]
                        .into_iter()
                        .map(|(k, v)| Connection {
                            port: k.to_string(),
                            net: v.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };

        let dut_b = Module {
            name: "dut_sib_collide".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: dut_a.ports.clone(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["inp".to_string(), "out".to_string(), "vss".to_string()],
                devices: vec![
                    mosfet_dev(
                        "M1_f0",
                        "out",
                        "inp",
                        "vss",
                        "vss",
                        Polarity::NMOS,
                        pdk.nmos_cell(),
                        1,
                    ),
                    mosfet_dev(
                        "M1",
                        "out",
                        "inp",
                        "vss",
                        "vss",
                        Polarity::NMOS,
                        pdk.nmos_cell(),
                        2,
                    ),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };

        let make_fixture = |dut: Module, extra_places: Vec<Place>, tb_name: &str| {
            let dut_name = dut.name.clone();
            let tb = Module {
                name: tb_name.to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![port_inout("gnd", port::Role::GROUND)],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string(), "inp".to_string(), "out".to_string()],
                    devices: vec![
                        vsource("VIN", "inp", "gnd", 0.9, 0.0),
                        ideal_res("RL", "out", "gnd", 1e3),
                    ],
                    instances: vec![Instance {
                        name: "DUT".to_string(),
                        module: dut_name.clone(),
                        connections: [("inp", "inp"), ("out", "out"), ("vss", "gnd")]
                            .into_iter()
                            .map(|(k, v)| Connection {
                                port: k.to_string(),
                                net: v.to_string(),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let mut places = vec![
                Place {
                    device: "M1".to_string(),
                    polarity: "nmos".to_string(),
                    x: qty(1.0, "um"),
                    y: qty(0.0, "um"),
                    ..Default::default()
                },
                Place {
                    device: "M1".to_string(),
                    polarity: "nmos".to_string(),
                    x: qty(3.0, "um"),
                    y: qty(0.0, "um"),
                    ..Default::default()
                },
            ];
            places.extend(extra_places);
            Fixture {
                testbench: MessageField::some(Package {
                    top: tb_name.to_string(),
                    modules: vec![sub.clone(), dut, tb],
                    ..Default::default()
                }),
                annotated: vec![Annotated {
                    module: dut_name,
                    places: MessageField::some(Places {
                        places,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }
        };

        let fix_a = make_fixture(dut_a, Vec::new(), "bench_coll_a_0000");
        let fix_b = make_fixture(
            dut_b,
            vec![Place {
                device: "M1_f0".to_string(),
                polarity: "nmos".to_string(),
                x: qty(5.0, "um"),
                y: qty(0.0, "um"),
                ..Default::default()
            }],
            "bench_coll_b_0000",
        );

        let grad_cond = Condition {
            gradient: MessageField::some(Gradient {
                polarity: "nmos".to_string(),
                dx: 1.0,
                dy: 0.0,
                size: Some(gradient::Size::Threshold(Box::new(qty_val(1e3, "V/m")))),
                ..Default::default()
            }),
            ..nominal_condition()
        };
        let tran_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Tran(Box::new(Tran {
                    step: qty(1e-9, "s"),
                    stop: qty(5e-9, "s"),
                    method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let tran_driven_sim = Simulation {
            drives: vec![Drive {
                source: "VIN".to_string(),
                value: MessageField::some(SourceValue {
                    dc: 0.95,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..tran_sim.clone()
        };
        let kept_m1 = vec![Kept {
            device: vec!["DUT".to_string(), "M1".to_string()],
            quantity: "channel_current".to_string(),
            ..Default::default()
        }];

        // Run all three collision cases through the full dual-binary
        // equivalence check (`compile_rust` + `preparation_merge` vs
        // `ngspice_compile`), `pool_gate_resolve`, and the positional
        // independent `Bindings` oracle on both PDKs.
        let snaps = assert_stages_equivalent_via_binaries(
            pdk,
            &[StageCase {
                fixtures: vec![fix_a, fix_b],
                estimates: Vec::new(),
                simulations: vec![
                    SimCase {
                        invocation: "coll_inst".to_string(),
                        position: 0,
                        fixture: 0,
                        condition: grad_cond.clone(),
                        simulation: tran_sim.clone(),
                        kept: kept_m1.clone(),
                        estimates: Vec::new(),
                    },
                    SimCase {
                        invocation: "coll_sib".to_string(),
                        position: 0,
                        fixture: 1,
                        condition: grad_cond.clone(),
                        simulation: tran_sim,
                        kept: kept_m1.clone(),
                        estimates: Vec::new(),
                    },
                    SimCase {
                        invocation: "coll_sib_driven".to_string(),
                        position: 0,
                        fixture: 1,
                        condition: grad_cond,
                        simulation: tran_driven_sim,
                        kept: kept_m1,
                        estimates: Vec::new(),
                    },
                ],
            }],
        );
        let compiled = &snaps[0].compiled;

        // Case A: `["DUT", "M1"]` gets ONLY its 2 split fingers, NOT child
        // instance `["DUT", "M1_f0"]`!
        let ba = &compiled.bindings[compiled.simulations[0].bindings as usize];
        let a_m1_parts: Vec<&Vec<String>> = ba
            .parts
            .iter()
            .filter(|b| b.name == ["DUT", "M1"])
            .map(|b| &b.path)
            .collect();
        let a_inst_parts: Vec<&Vec<String>> = ba
            .parts
            .iter()
            .filter(|b| b.name == ["DUT", "M1_f0"])
            .map(|b| &b.path)
            .collect();
        assert_eq!(
            a_m1_parts.len(),
            2,
            "{}: Case A M1 parts: {a_m1_parts:?}",
            pdk.name()
        );
        assert_eq!(
            a_inst_parts.len(),
            1,
            "{}: Case A M1_f0 inst: {a_inst_parts:?}",
            pdk.name()
        );
        assert!(
            !a_m1_parts.contains(&a_inst_parts[0]),
            "{}: Case A M1 stole child instance M1_f0! {a_m1_parts:?} vs {a_inst_parts:?}",
            pdk.name()
        );
        assert_eq!(
            ba.kept[0].vectors.len(),
            2,
            "{}: Case A Kept(M1) must have exactly 2 finger vectors: {:?}",
            pdk.name(),
            ba.kept[0].vectors
        );
        for v in &ba.kept[0].vectors {
            assert!(
                a_m1_parts.contains(&&v.path),
                "{}: Case A Kept(M1) vector {:?} not in M1's split parts {a_m1_parts:?}",
                pdk.name(),
                v.path
            );
        }

        // Cases B & C (undriven and driven): sibling MOSFET `["DUT", "M1_f0"]`
        // gets ONLY its own card, `["DUT", "M1"]` gets ONLY its 2 split fingers
        // (no overlap!), and `Kept(M1)` resolves ONLY `M1`'s 2 split fingers!
        for (label, sim_idx) in [("Case B", 1usize), ("Case C (driven)", 2usize)] {
            let bb = &compiled.bindings[compiled.simulations[sim_idx].bindings as usize];
            let b_sib_parts: Vec<&Vec<String>> = bb
                .parts
                .iter()
                .filter(|b| b.name == ["DUT", "M1_f0"])
                .map(|b| &b.path)
                .collect();
            let b_m1_parts: Vec<&Vec<String>> = bb
                .parts
                .iter()
                .filter(|b| b.name == ["DUT", "M1"])
                .map(|b| &b.path)
                .collect();
            assert_eq!(
                b_sib_parts.len(),
                1,
                "{}: {label} sibling M1_f0 parts: {b_sib_parts:?}",
                pdk.name()
            );
            assert_eq!(
                b_m1_parts.len(),
                2,
                "{}: {label} M1 parts: {b_m1_parts:?}",
                pdk.name()
            );
            assert!(
                !b_m1_parts.contains(&b_sib_parts[0]),
                "{}: {label} M1 stole sibling M1_f0! {b_m1_parts:?} vs {b_sib_parts:?}",
                pdk.name()
            );
            assert_eq!(
                bb.kept[0].vectors.len(),
                2,
                "{}: {label} Kept(M1) must have exactly 2 finger vectors: {:?}",
                pdk.name(),
                bb.kept[0].vectors
            );
            for v in &bb.kept[0].vectors {
                assert_ne!(
                    &v.path,
                    b_sib_parts[0],
                    "{}: {label} Kept(M1) must not include sibling M1_f0",
                    pdk.name()
                );
                assert!(
                    b_m1_parts.contains(&&v.path),
                    "{}: {label} Kept(M1) vector {:?} not in M1's split parts {b_m1_parts:?}",
                    pdk.name(),
                    v.path
                );
            }
        }
    }
}

#[test]
fn decode_kept_error_paths_and_unknown_simulation_fields() {
    let config = RealPdk::Sky130A.load_config();
    let fix = rich_schematic_fixture(RealPdk::Sky130A, false);
    let base_tran = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Tran(Box::new(Tran {
                step: qty(1e-9, "s"),
                stop: qty(5e-9, "s"),
                method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let run_one = |sim: Simulation| {
        compile_stage(
            &config,
            &StageSimulations {
                fixtures: vec![fix.clone()],
                simulations: vec![StageSimulation {
                    invocation: "kept_chk".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(sim),
                    ..Default::default()
                }],
                ..Default::default()
            },
            0,
            None,
        )
    };

    // 1. Wrong wire type on field 6 (varint instead of length-delimited) -> exit 2.
    let mut wrong_wire = base_tran.clone();
    wrong_wire.__buffa_unknown_fields.push(UnknownField {
        number: EXPECTED_SIMULATION_KEPT_FIELD,
        data: UnknownFieldData::Varint(1),
    });
    let err = run_one(wrong_wire).expect_err("wrong wire type on field 6");
    assert_eq!(err.exit_code(), 2, "{err}");

    // 2. Corrupt protobuf bytes inside field 6 -> exit 2.
    let mut corrupt_bytes = base_tran.clone();
    corrupt_bytes.__buffa_unknown_fields.push(UnknownField {
        number: EXPECTED_SIMULATION_KEPT_FIELD,
        data: UnknownFieldData::LengthDelimited(vec![0xff, 0xff, 0xff]),
    });
    let err = run_one(corrupt_bytes).expect_err("corrupt Kept bytes");
    assert_eq!(err.exit_code(), 2, "{err}");

    // 3. Unexpected unknown field on `Simulation` (field 99) -> exit 2.
    let mut extra_field = base_tran.clone();
    extra_field.__buffa_unknown_fields.push(UnknownField {
        number: 99,
        data: UnknownFieldData::Varint(42),
    });
    let err = run_one(extra_field).expect_err("unexpected unknown field 99 on Simulation");
    assert_eq!(err.exit_code(), 2, "{err}");
    assert!(err.to_string().contains("99"), "{err}");

    // 4. Repeated field 6 entries succeed and preserve order in `Bindings.kept`.
    let mut repeated = base_tran;
    attach_kept(
        &mut repeated,
        &[
            Kept {
                device: vec!["DUT".to_string(), "MP1".to_string()],
                quantity: "channel_current".to_string(),
                ..Default::default()
            },
            Kept {
                device: vec!["DUT".to_string(), "X1".to_string(), "MN1".to_string()],
                quantity: "channel_current".to_string(),
                ..Default::default()
            },
        ],
    );
    let out = run_one(repeated).expect("repeated Kept entries must succeed");
    let kept = &out.compiled.bindings[0].kept;
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].vectors[0].path, vec!["DUT", "MP1"]);
    assert_eq!(kept[1].vectors[0].path, vec!["DUT", "X1", "MN1"]);
}

#[test]
fn state_and_stage_simulations_validation_errors() {
    let config = RealPdk::Sky130A.load_config();
    let fix = rich_schematic_fixture(RealPdk::Sky130A, false);
    let op_sim = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Op(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };
    let good_stage = StageSimulations {
        fixtures: vec![fix.clone()],
        simulations: vec![StageSimulation {
            invocation: "ok".to_string(),
            position: 0,
            fixture: 0,
            condition: MessageField::some(nominal_condition()),
            simulation: MessageField::some(op_sim.clone()),
            ..Default::default()
        }],
        ..Default::default()
    };

    let base_member = || state_rust_proto::ledare::toolbox::ngspice::LocatedMember {
        set: SET_ORDINARY.to_string(),
        key: "abc123".to_string(),
        stage: 0,
        session: "sess0".to_string(),
        rank: 0,
        session_size: 1,
        seeds: vec![0],
        ..Default::default()
    };

    // 1. `loc.stage > state.last_stage` -> exit 2.
    let mut future_stage = base_member();
    future_stage.stage = 1;
    let bad_state = CompileState {
        has_stage: true,
        last_stage: 0,
        members: vec![future_stage],
        ..Default::default()
    };
    let err = compile_stage(&config, &good_stage, 1, Some(&bad_state))
        .expect_err("loc.stage > last_stage");
    assert_eq!(err.exit_code(), 2, "{err}");

    // 2. Empty `loc.seeds` -> exit 2.
    let mut empty_seeds = base_member();
    empty_seeds.seeds = Vec::new();
    let bad_state = CompileState {
        has_stage: true,
        last_stage: 0,
        members: vec![empty_seeds],
        ..Default::default()
    };
    let err = compile_stage(&config, &good_stage, 1, Some(&bad_state)).expect_err("empty seeds");
    assert_eq!(err.exit_code(), 2, "{err}");

    // 3. Unsorted or duplicate `loc.seeds` -> exit 2.
    for bad_seeds in [vec![2, 1], vec![1, 1]] {
        let mut m = base_member();
        m.seeds = bad_seeds;
        let bad_state = CompileState {
            has_stage: true,
            last_stage: 0,
            members: vec![m],
            ..Default::default()
        };
        let err = compile_stage(&config, &good_stage, 1, Some(&bad_state))
            .expect_err("non-strictly-increasing seeds");
        assert_eq!(err.exit_code(), 2, "{err}");
    }

    // 4. `last_stage = u32::MAX` (4294967295) with `--stage=1` must exit 2
    //    (not overflow/panic with exit 101) both in-process and via CLI!
    let overflow_state = CompileState {
        has_stage: true,
        last_stage: u32::MAX,
        members: Vec::new(),
        ..Default::default()
    };
    let err = compile_stage(&config, &good_stage, 1, Some(&overflow_state))
        .expect_err("last_stage = u32::MAX must exit 2 without overflowing");
    assert_eq!(err.exit_code(), 2, "{err}");

    let tmp_ovf = fresh_temp_dir("state_u32_max");
    let (pdk_path, sim_path, cd_path, _, _) = RealPdk::Sky130A.file_paths();
    let sims_path = tmp_ovf.join("stage1.binpb");
    let state_path = tmp_ovf.join("state_max.binpb");
    fs::write(&sims_path, good_stage.encode_to_vec()).expect("write sims");
    fs::write(&state_path, overflow_state.encode_to_vec()).expect("write state");
    let ovf_out = Command::new(rlocation("NGSPICE_COMPILE_BIN"))
        .arg(format!("--descriptor={}", pdk_path.display()))
        .arg(format!("--simulation={}", sim_path.display()))
        .arg(format!("--cell-devices={}", cd_path.display()))
        .arg(format!("--simulations={}", sims_path.display()))
        .arg("--stage=1")
        .arg(format!("--state={}", state_path.display()))
        .arg(format!(
            "--compiled={}",
            tmp_ovf.join("compiled.binpb").display()
        ))
        .arg(format!(
            "--next-state={}",
            tmp_ovf.join("next_state.binpb").display()
        ))
        .arg(format!(
            "--requests=ordinary={}",
            tmp_ovf.join("ord").display()
        ))
        .arg(format!(
            "--requests=mismatch={}",
            tmp_ovf.join("mm").display()
        ))
        .arg(format!("--plots={}", tmp_ovf.join("plots").display()))
        .output()
        .expect("spawn ngspice_compile");
    assert_eq!(
        ovf_out.status.code(),
        Some(2),
        "expected exit 2 (not panic 101) for last_stage=u32::MAX, stderr: {}",
        String::from_utf8_lossy(&ovf_out.stderr)
    );
    let _ = fs::remove_dir_all(&tmp_ovf);

    // 5. Duplicate `(invocation, position)` in `StageSimulations` -> exit 2.
    let dup_stage = StageSimulations {
        fixtures: vec![fix],
        simulations: vec![
            StageSimulation {
                invocation: "dup_inv".to_string(),
                position: 4,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(op_sim.clone()),
                ..Default::default()
            },
            StageSimulation {
                invocation: "dup_inv".to_string(),
                position: 4,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(op_sim),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let err =
        compile_stage(&config, &dup_stage, 0, None).expect_err("duplicate (invocation, position)");
    assert_eq!(err.exit_code(), 2, "{err}");
    assert!(err.to_string().contains("dup_inv"), "{err}");
}

#[test]
fn kept_matches_cards_device_name_case_insensitively() {
    let config = RealPdk::Sky130A.load_config();
    let fix = extracted_fixture(RealPdk::Sky130A, None, "X1.MN1");
    let mut tran_sim = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Tran(Box::new(Tran {
                step: qty(1e-9, "s"),
                stop: qty(5e-9, "s"),
                method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    // Card in `dut_extracted` is uppercase `"X0"`, while `Kept` spells `"x0"`.
    attach_kept(
        &mut tran_sim,
        &[Kept {
            device: vec!["DUT".to_string(), "x0".to_string()],
            quantity: "channel_current".to_string(),
            ..Default::default()
        }],
    );
    let stage_sims = StageSimulations {
        fixtures: vec![fix],
        simulations: vec![StageSimulation {
            invocation: "cards_ci".to_string(),
            position: 0,
            fixture: 0,
            condition: MessageField::some(nominal_condition()),
            simulation: MessageField::some(tran_sim),
            ..Default::default()
        }],
        ..Default::default()
    };
    let batch = compile_stage(&config, &stage_sims, 0, None)
        .expect("case-insensitive Cards Kept must succeed");
    let vecs = &batch.compiled.bindings[0].kept[0].vectors;
    assert_eq!(vecs.len(), 1);
    assert_eq!(vecs[0].quantity, "channel_current");
    assert_eq!(vecs[0].path, vec!["DUT", "X0"]);
}

#[test]
fn write_stage_output_missing_set_creates_no_directories() {
    let config = RealPdk::Sky130A.load_config();
    let fix = rich_schematic_fixture(RealPdk::Sky130A, false);
    let stage_sims = StageSimulations {
        fixtures: vec![fix],
        simulations: vec![StageSimulation {
            invocation: "ok".to_string(),
            position: 0,
            fixture: 0,
            condition: MessageField::some(nominal_condition()),
            simulation: MessageField::some(Simulation {
                analyses: vec![Analysis {
                    kind: Some(analysis::Kind::Op(Box::default())),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let out = compile_stage(&config, &stage_sims, 0, None).expect("compile");

    let tmp = fresh_temp_dir("atomic_write");
    let ord_dir = tmp.join("ord_must_not_exist");
    let plots_dir = tmp.join("plots_must_not_exist");
    let compiled_parent = tmp.join("compiled_parent_must_not_exist");
    let state_parent = tmp.join("state_parent_must_not_exist");
    let incomplete_dirs = BTreeMap::from([(SET_ORDINARY.to_string(), ord_dir.clone())]);

    let err = write_stage_output(
        &out,
        &compiled_parent.join("compiled.binpb"),
        &state_parent.join("state.binpb"),
        &incomplete_dirs,
        &plots_dir,
    )
    .expect_err("missing mismatch set must fail");
    assert_eq!(err.exit_code(), 2, "{err}");
    assert!(!ord_dir.exists(), "ord_dir must not be created");
    assert!(!plots_dir.exists(), "plots_dir must not be created");
    assert!(
        !compiled_parent.exists(),
        "compiled parent must not be created"
    );
    assert!(!state_parent.exists(), "state parent must not be created");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn cli_decodes_raw_field_6_kept_wire_bytes() {
    fn push_varint(out: &mut Vec<u8>, mut v: u64) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(byte);
                break;
            }
            out.push(byte | 0x80);
        }
    }
    fn push_len_delimited(out: &mut Vec<u8>, field_number: u64, payload: &[u8]) {
        push_varint(out, (field_number << 3) | 2);
        push_varint(out, payload.len() as u64);
        out.extend_from_slice(payload);
    }

    let bin = rlocation("NGSPICE_COMPILE_BIN");
    let (pdk_path, sim_path, cd_path, facts_path, est_paths) = RealPdk::Sky130A.file_paths();
    let tmp = fresh_temp_dir("cli_raw_field6");
    let fix = rich_schematic_fixture(RealPdk::Sky130A, false);

    // Hand-encode raw protobuf field 6 (`tag = (6 << 3) | 2 = 0x32`) on
    // `Simulation` inside `StageSimulations` without touching `UnknownField`
    // or importing any field-number constant from `batch_compile`.
    let kept_bytes = Kept {
        device: vec!["DUT".to_string(), "MP1".to_string()],
        quantity: "channel_current".to_string(),
        ..Default::default()
    }
    .encode_to_vec();
    let mut sim_bytes = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Tran(Box::new(Tran {
                step: qty(1e-9, "s"),
                stop: qty(5e-9, "s"),
                method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec();
    push_len_delimited(&mut sim_bytes, 6, &kept_bytes);

    let mut stage_sim_bytes = StageSimulation {
        invocation: "raw_kept_field6".to_string(),
        position: 0,
        fixture: 0,
        condition: MessageField::some(nominal_condition()),
        ..Default::default()
    }
    .encode_to_vec();
    // `StageSimulation.simulation` is field 5.
    push_len_delimited(&mut stage_sim_bytes, 5, &sim_bytes);

    let mut stage_sims_bytes = StageSimulations {
        fixtures: vec![fix],
        ..Default::default()
    }
    .encode_to_vec();
    // `StageSimulations.simulations` is field 2.
    push_len_delimited(&mut stage_sims_bytes, 2, &stage_sim_bytes);

    let sims_path = tmp.join("stage0_raw_field6.binpb");
    fs::write(&sims_path, &stage_sims_bytes).expect("write raw stage0");

    let out_dir = tmp.join("out");
    let mut cmd = Command::new(&bin);
    cmd.arg(format!("--descriptor={}", pdk_path.display()))
        .arg(format!("--simulation={}", sim_path.display()))
        .arg(format!("--cell-devices={}", cd_path.display()))
        .arg(format!("--facts={}", facts_path.display()));
    for est in &est_paths {
        cmd.arg(format!("--estimate={}", est.display()));
    }
    let output = cmd
        .arg(format!("--simulations={}", sims_path.display()))
        .arg("--stage=0")
        .arg(format!(
            "--compiled={}",
            out_dir.join("compiled.binpb").display()
        ))
        .arg(format!(
            "--next-state={}",
            out_dir.join("state0.binpb").display()
        ))
        .arg(format!(
            "--requests=ordinary={}",
            out_dir.join("ord").display()
        ))
        .arg(format!(
            "--requests=mismatch={}",
            out_dir.join("mm").display()
        ))
        .arg(format!("--plots={}", out_dir.join("plots").display()))
        .output()
        .expect("spawn ngspice_compile");
    assert_eq!(
        output.status.code(),
        Some(0),
        "raw field-6 kept CLI run failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let compiled = build_decode::decode::<Compiled>(
        &fs::read(out_dir.join("compiled.binpb")).expect("read compiled"),
    )
    .expect("decode compiled");
    assert_eq!(compiled.simulations.len(), 1);
    let bindings = &compiled.bindings[compiled.simulations[0].bindings as usize];
    assert_eq!(bindings.kept.len(), 1);
    assert_eq!(bindings.kept[0].vectors.len(), 1);
    assert_eq!(bindings.kept[0].vectors[0].quantity, "channel_current");
    assert_eq!(bindings.kept[0].vectors[0].path, vec!["DUT", "MP1"]);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn deck_tables_refuses_top_level_onoise_with_non_deck_noise_command() {
    let config = RealPdk::Sky130A.load_config();
    let header = "* synthetic_onoise\n\
                  VVIN in 0 DC 1 AC 1\n\
                  R1 in onoise_total 1k\n\
                  R2 onoise_total 0 1k\n\
                  .control\n";

    // Any `noise` command outside `deck.rs`'s form (reviewer's `lin 1 1k 1k 1`
    // counterexample, zero-span `dec 2 1k 1k 1`, missing summary flag, or
    // missing noise save vectors) must refuse top-level `onoise_total`.
    for (label, control) in [
        (
            "lin_single_point",
            "save v(in) v(onoise_total) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
             noise v(onoise_total) VVIN lin 1 1k 1k 1\n\
             op\n",
        ),
        (
            "dec_zero_span",
            "save v(in) v(onoise_total) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
             noise v(onoise_total) VVIN dec 2 1k 1k 1\n\
             op\n",
        ),
        (
            "missing_summary_flag",
            "save v(in) v(onoise_total) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
             noise v(onoise_total) VVIN dec 2 1k 10k\n\
             op\n",
        ),
        (
            "missing_noise_saves",
            "save v(in) v(onoise_total) onoise_spectrum\n\
             noise v(onoise_total) VVIN dec 2 1k 10k 1\n\
             op\n",
        ),
    ] {
        let deck = format!("{header}{control}.endc\n.end\n");
        let model = DeckModel::parse(&deck, &config.pdk, &config.cell_devices).expect(label);
        let err = model
            .table_for(Role::Op)
            .expect_err(&format!("{label}: must refuse top-level onoise_total"));
        assert!(
            err.contains("onoise_total") && err.contains("deck.rs"),
            "{label}: unexpected error: {err}"
        );
    }

    // By contrast, `deck.rs`'s exact form (`dec ... 1` with positive span and
    // all four spectrum+total vectors saved) succeeds and wraps `onoise_total`
    // after `noise`.
    let valid_deck = format!(
        "{header}\
         save v(in) v(onoise_total) onoise_spectrum inoise_spectrum onoise_total inoise_total\n\
         noise v(onoise_total) VVIN dec 2 1k 10k 1\n\
         op\n\
         .endc\n.end\n"
    );
    let model = DeckModel::parse(&valid_deck, &config.pdk, &config.cell_devices).expect("valid");
    let table = model.table_for(Role::Op).expect("valid deck.rs noise form");
    assert!(
        table.vectors.iter().any(|n| n.ngspice == "v(onoise_total)"),
        "expected wrapped v(onoise_total) after deck.rs noise: {:?}",
        table.vectors
    );
}

#[test]
fn equivalence_switch_vcvs_vccs_both_pdks_with_savecurrents_and_bindings() {
    for pdk in RealPdk::BOTH {
        let fix = switch_controlled_sources_fixture(pdk);
        let op_ac_probes = vec![
            "DUT.sw_mid".to_string(),
            "DUT.e_mid".to_string(),
            "DUT.g_mid".to_string(),
        ];
        let op_ac_sim = Simulation {
            analyses: vec![
                Analysis {
                    kind: Some(analysis::Kind::Op(Box::default())),
                    ..Default::default()
                },
                Analysis {
                    kind: Some(analysis::Kind::Ac(Box::new(Ac {
                        start: qty(1e3, "Hz"),
                        stop: qty(1e4, "Hz"),
                        points_per_decade: 2,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            probes: op_ac_probes.clone(),
            ..Default::default()
        };
        let op_ac_driven = Simulation {
            drives: vec![Drive {
                source: "VCTRL".to_string(),
                value: MessageField::some(SourceValue {
                    dc: 0.0,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..op_ac_sim.clone()
        };
        let tran_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Tran(Box::new(Tran {
                    step: qty(1e-9, "s"),
                    stop: qty(5e-9, "s"),
                    method: EnumValue::Known(tran::Method::TRAPEZOIDAL),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            probes: op_ac_probes,
            ..Default::default()
        };
        let noise_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Noise(Box::new(Noise {
                    output: "out".to_string(),
                    source: "VIN".to_string(),
                    start: qty(1e3, "Hz"),
                    stop: qty(1e4, "Hz"),
                    points_per_decade: 2,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };

        let snaps = assert_stages_equivalent_via_binaries(
            pdk,
            &[StageCase {
                fixtures: vec![fix.clone()],
                estimates: Vec::new(),
                simulations: vec![
                    SimCase {
                        invocation: "sw_op_ac_on".to_string(),
                        position: 0,
                        fixture: 0,
                        condition: nominal_condition(),
                        simulation: op_ac_sim,
                        kept: Vec::new(),
                        estimates: Vec::new(),
                    },
                    SimCase {
                        invocation: "sw_op_ac_off".to_string(),
                        position: 0,
                        fixture: 0,
                        condition: nominal_condition(),
                        simulation: op_ac_driven,
                        kept: Vec::new(),
                        estimates: Vec::new(),
                    },
                    SimCase {
                        invocation: "sw_tran_kept".to_string(),
                        position: 0,
                        fixture: 0,
                        condition: nominal_condition(),
                        simulation: tran_sim.clone(),
                        kept: vec![Kept {
                            device: vec!["DUT".to_string(), "MP1".to_string()],
                            quantity: "channel_current".to_string(),
                            ..Default::default()
                        }],
                        estimates: Vec::new(),
                    },
                    SimCase {
                        invocation: "sw_noise".to_string(),
                        position: 0,
                        fixture: 0,
                        condition: nominal_condition(),
                        simulation: noise_sim,
                        kept: Vec::new(),
                        estimates: Vec::new(),
                    },
                ],
            }],
        );
        let snap = &snaps[0];

        // Undriven and driven Op+Ac share one `Bindings` entry and one session.
        assert_eq!(
            snap.compiled.simulations[0].bindings,
            snap.compiled.simulations[1].bindings,
            "{}: undriven and driven switch/VCVS/VCCS simulations must deduplicate Bindings",
            pdk.name()
        );
        let b_op = &snap.compiled.bindings[snap.compiled.simulations[0].bindings as usize];
        let src_names: Vec<&[String]> = b_op.sources.iter().map(|b| b.name.as_slice()).collect();
        assert_eq!(
            src_names,
            vec![
                &["VCTRL".to_string()][..],
                &["VDD".to_string()][..],
                &["VIN".to_string()][..],
            ],
            "{}: Bindings.sources must contain only voltage sources",
            pdk.name()
        );
        for bound in b_op
            .nets
            .iter()
            .chain(b_op.part_nets.iter())
            .chain(b_op.parts.iter())
            .chain(b_op.probes.iter())
        {
            assert!(
                !bound.name.iter().any(|c| c.contains('#'))
                    && !bound.path.iter().any(|c| c.contains('#')),
                "{}: Bindings must never expose switch #control: {bound:?}",
                pdk.name()
            );
        }
        for expected_part in [&["DUT", "SW1"][..], &["DUT", "E1"][..], &["DUT", "G1"][..]] {
            assert!(
                b_op.parts
                    .iter()
                    .any(|b| b.name == expected_part && b.path == expected_part),
                "{}: missing part {expected_part:?} in {:?}",
                pdk.name(),
                b_op.parts
            );
        }

        // Check `savecurrents_bsim4` tables on the `Tran` (`Kept`) session:
        // `b` and `g` cards emit `saved_i`, `e` cards emit none, and every
        // switch (`B`, `G#control`), VCVS (`E`), and VCCS (`G`) is listed as
        // class `other`.
        let tran_member = &snap.compiled.members[snap.compiled.simulations[2].member as usize];
        let tran_req = &snap.requests[SET_ORDINARY][&tran_member.session];
        let tran_out = tran_req
            .outputs
            .iter()
            .find(|o| o.role == "tran")
            .expect("tran output");
        let tran_table = &tran_req.tables[tran_out.table as usize];
        for (ngspice_vec, expected_path) in [
            ("i(@bs1[i])", &["S1"][..]),
            ("i(@b.xdut.bsw1[i])", &["DUT", "SW1"][..]),
            ("i(@gggm[i])", &["GGM"][..]),
            ("i(@g.xdut.gg1[i])", &["DUT", "G1"][..]),
        ] {
            let named = tran_table
                .vectors
                .iter()
                .find(|n| n.ngspice == ngspice_vec)
                .unwrap_or_else(|| {
                    panic!(
                        "{}: missing savecurrents vector {ngspice_vec} in tran table",
                        pdk.name()
                    )
                });
            let v = named.vector.as_option().expect("vector");
            assert_eq!(v.quantity, "saved_i");
            assert_eq!(v.path, expected_path);
            assert_eq!(v.kind, "current");
        }
        assert!(
            !tran_table
                .vectors
                .iter()
                .any(|n| n.ngspice.starts_with("i(@e")),
            "{}: VCVS cards must not emit savecurrents vectors",
            pdk.name()
        );
        for (ngspice_dev, expected_card) in [
            ("bs1", &["S1"][..]),
            ("gs1#control", &["GS1#control"][..]),
            ("b.xdut.bsw1", &["DUT", "SW1"][..]),
            ("g.xdut.gsw1#control", &["DUT", "GSW1#control"][..]),
            ("eeamp", &["EAMP"][..]),
            ("e.xdut.ee1", &["DUT", "E1"][..]),
            ("gggm", &["GGM"][..]),
            ("g.xdut.gg1", &["DUT", "G1"][..]),
        ] {
            let listed = tran_req
                .devices
                .iter()
                .find(|d| d.ngspice == ngspice_dev)
                .unwrap_or_else(|| panic!("{}: missing listed device {ngspice_dev}", pdk.name()));
            assert_eq!(listed.card, expected_card);
            assert!(listed.piece.is_empty());
            assert_eq!(listed.device_class, "other");
        }

        // `Kept` targeting a switch, VCVS, or VCCS must be refused (exit 1).
        let config = pdk.load_config();
        for bad_leaf in ["SW1", "E1", "G1"] {
            let mut bad_sim = tran_sim.clone();
            attach_kept(
                &mut bad_sim,
                &[Kept {
                    device: vec!["DUT".to_string(), bad_leaf.to_string()],
                    quantity: "channel_current".to_string(),
                    ..Default::default()
                }],
            );
            let err = compile_stage(
                &config,
                &StageSimulations {
                    fixtures: vec![fix.clone()],
                    simulations: vec![StageSimulation {
                        invocation: format!("bad_kept_{bad_leaf}"),
                        position: 0,
                        fixture: 0,
                        condition: MessageField::some(nominal_condition()),
                        simulation: MessageField::some(bad_sim),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                0,
                None,
            )
            .expect_err("Kept on non-MOSFET switch/VCVS/VCCS must fail");
            assert_eq!(err.exit_code(), 1, "{err}");
            assert!(err.to_string().contains("not a MOSFET"), "{err}");
        }
    }
}
