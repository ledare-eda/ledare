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

use batch_compile::bindings::SIMULATION_KEPT_FIELD;
use batch_compile::{PdkConfig, SET_MISMATCH, SET_ORDINARY, compile_stage, write_stage_output};
use buffa::{EnumValue, Inline, Message, MessageField, UnknownField, UnknownFieldData};
use circuit_rust_proto::ledare::{
    Cards, Connection, CurrentSource, Device, IdealCapacitor, IdealInductor, IdealResistor,
    Instance, Module, Mosfet, Netlist, Package, PdkDiode, PdkResistor, Polarity, Port, SourceValue,
    Vccs, Vcvs, VoltageSource, cards, device, module, port,
};
use compile_rust_proto::ledare::sim::{
    Ac, Analysis, Annotated, Condition, Dc, Drive, Estimate, Fixture, Gradient, Noise, Place,
    Places, Simulation, Tran, Unit, Units, analysis, gradient, tran,
};
use estimate_part_rust_proto::ledare::{ClassStress, DiffusionStress, EstimatePart, estimate_part};
use index_rust_proto::ledare::sim::Compiled;
use kept_rust_proto::ledare::sim::Kept;
use ngspice_convert::{
    CompiledTable, DeviceTable, convert_listing, convert_read_backs, rename_output_plot,
};
use pdk_rust_proto::ledare::{
    DeviceClass, DiodeClass, DiodeSpice, MosfetCell, Pdk, ResistorClass, ResistorNoise,
    SourceDrain, SpiceGeometry,
};
use preparation_proto::ledare::spec::{Preparation, PreparedInvocation, PreparedSession};
use prost::Message as ProstMessage;
use quantity_rust_proto::ledare::Quantity;
use request_rust_proto::ledare::toolbox::ngspice::{
    SessionRequest as NgspiceSessionRequest, output as ngspice_output,
};
use session_proto::ledare::sim::SessionRequest as LegacyProstRequest;
use sim_compile::adapt;
use sim_compile::deck;
use sim_compile::process::Process;
use sim_compile::readback;
use sim_compile::spice_writer::SpiceCache;
use sim_names::Role;
use simulation_rust_proto::ledare::{
    Corner, PassiveCorner, Simulation as SimulatorConfig, StressSubcircuits, simulation,
};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations, TakenEstimate};
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use state_rust_proto::ledare::toolbox::ngspice::CompileState;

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

    fn has_read_back(self) -> bool {
        matches!(self, RealPdk::Gf180McuD)
    }

    fn load_config(self) -> PdkConfig {
        let (pdk_env, sim_env, cd_env, facts_env) = match self {
            RealPdk::Sky130A => (
                "SKY130A_PDK",
                "SKY130A_SIMULATION",
                "SKY130A_CELL_DEVICES",
                "SKY130A_FACTS",
            ),
            RealPdk::Gf180McuD => (
                "GF180MCUD_PDK",
                "GF180MCUD_SIMULATION",
                "GF180MCUD_CELL_DEVICES",
                "GF180MCUD_FACTS",
            ),
        };
        let pdk = build_decode::decode::<Pdk>(&fs::read(rlocation(pdk_env)).expect("read pdk"))
            .expect("decode pdk");
        let simulation = build_decode::decode::<SimulatorConfig>(
            &fs::read(rlocation(sim_env)).expect("read sim"),
        )
        .expect("decode sim");
        let cell_devices =
            deck::load_cell_devices(&fs::read(rlocation(cd_env)).expect("read cell_devices"))
                .expect("decode cell_devices");
        let facts = build_decode::decode::<SimulatorFacts>(
            &fs::read(rlocation(facts_env)).expect("read facts"),
        )
        .expect("decode facts");
        let mut estimates = Vec::new();
        if matches!(self, RealPdk::Gf180McuD) {
            for env in ["GF180MCUD_STRESS_COEFFS", "GF180MCUD_RES_MISMATCH"] {
                let bytes = fs::read(rlocation(env)).expect("read estimate");
                estimates.push(estimates::parsed(&pdk.name, &bytes).expect("parse estimate"));
            }
        }
        PdkConfig {
            pdk,
            simulation,
            cell_devices,
            facts: Some(facts),
            estimates,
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

fn attach_kept(sim: &mut Simulation, kept: &[Kept]) {
    for item in kept {
        sim.__buffa_unknown_fields.push(UnknownField {
            number: SIMULATION_KEPT_FIELD,
            data: UnknownFieldData::LengthDelimited(item.encode_to_vec()),
        });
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

type LegacyPipelineOutput = (
    BTreeMap<String, LegacyProstRequest>,
    BTreeMap<String, LegacyProstRequest>,
    BTreeMap<String, BTreeSet<String>>,
    Preparation,
);

/// Runs the legacy `sim_compile` + `preparation_merge::merge` pipeline on a
/// `StageSimulations` (with `StageSimulations.estimates` converted to legacy
/// `Condition.estimated` and `Kept` converted to `device_currents = true`),
/// returning `(merged_ordinary_sessions, merged_mismatch_sessions, raw_markers)`.
fn run_legacy_pipeline(config: &PdkConfig, stage_sims: &StageSimulations) -> LegacyPipelineOutput {
    let process = Process::new(config.pdk.clone(), config.simulation.clone());
    let mismatch_parts: HashMap<&str, &EstimatePart> = config
        .estimates
        .iter()
        .map(|p| (p.name.as_str(), p))
        .collect();
    let dealt_by_idx: Vec<Estimate> = stage_sims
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

    let tmp = fresh_temp_dir("legacy");
    let raw_req_dir = tmp.join("raw_requests");
    fs::create_dir_all(&raw_req_dir).expect("mkdir");
    let mut spice_cache = SpiceCache::new();

    let mut inv_map: BTreeMap<String, Vec<PreparedSession>> = BTreeMap::new();
    for stage_sim in &stage_sims.simulations {
        let fixture =
            adapt::extract_fixture(&stage_sims.fixtures[stage_sim.fixture as usize]).expect("fix");
        let mut cond_proto = stage_sim.condition.as_option().expect("cond").clone();
        cond_proto.estimated = stage_sim
            .estimates
            .iter()
            .map(|&i| dealt_by_idx[i as usize].clone())
            .collect();
        let cond = adapt::condition_of(&cond_proto).expect("cond");
        let sim_proto = stage_sim.simulation.as_option().expect("sim");
        let kept = batch_compile::bindings::decode_kept(sim_proto).expect("kept");
        let mut sim = adapt::simulation_of(sim_proto).expect("sim");
        sim.device_currents = !kept.is_empty();

        let compiled = deck::compile_simulation(
            &fixture,
            &cond,
            &sim,
            &process,
            Some(readback::Source::Shown),
            Some(&config.cell_devices),
            &mut spice_cache,
        )
        .expect("legacy compile_simulation");

        let prost_req = LegacyProstRequest {
            deck: compiled.request.deck.clone(),
            spiceinit: compiled.request.spiceinit.clone(),
            outputs: compiled
                .request
                .outputs
                .iter()
                .map(|o| session_proto::ledare::sim::Output {
                    name: o.name.clone(),
                    plot_prefix: o.plot_prefix.clone(),
                    text: o.text,
                })
                .collect(),
        };
        let digest = preparation_merge::digest(&prost_req);
        assert_eq!(digest, compiled.digest);
        fs::write(
            raw_req_dir.join(format!("{digest}.binpb")),
            prost_req.encode_to_vec(),
        )
        .expect("write raw req");

        inv_map
            .entry(stage_sim.invocation.clone())
            .or_default()
            .push(PreparedSession {
                digest,
                seed: compiled.seed,
                commands: compiled.commands,
                plot_prefixes: compiled.plot_prefixes,
                mismatch_models: compiled.mismatch_models,
                shared: compiled.shared as u32,
                seams: compiled.seams.iter().map(|&s| s as u32).collect(),
                estimates: compiled.estimates,
                added: compiled.added,
                read_back: compiled.read_back,
                mosfets: compiled.mosfets as u32,
                fingers: compiled.fingers as u32,
            });
    }

    let plan = Preparation {
        identity: "test".to_string(),
        invocations: inv_map
            .into_iter()
            .map(|(id, sessions)| PreparedInvocation {
                id,
                sessions,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let manifest_path = tmp.join("plan.binpb");
    fs::write(&manifest_path, plan.encode_to_vec()).expect("write plan");

    let ord_dir = tmp.join("ord");
    let mm_dir = tmp.join("mm");
    let plots_dir = tmp.join("plots");
    let merged_plan = preparation_merge::merge(
        &manifest_path,
        &raw_req_dir,
        &ord_dir,
        Some(&mm_dir),
        Some(&plots_dir),
    )
    .expect("legacy merge");

    let read_dir_reqs = |dir: &Path| -> BTreeMap<String, LegacyProstRequest> {
        let mut out = BTreeMap::new();
        for entry in fs::read_dir(dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
            let req = LegacyProstRequest::decode(fs::read(&path).expect("read").as_slice())
                .expect("decode");
            out.insert(stem, req);
        }
        out
    };

    let mut raw_markers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for entry in fs::read_dir(&plots_dir).expect("plots_dir") {
        let dir_path = entry.expect("entry").path();
        if dir_path.is_dir() {
            let session = dir_path.file_name().unwrap().to_string_lossy().into_owned();
            let files: BTreeSet<String> = fs::read_dir(&dir_path)
                .expect("session plot dir")
                .map(|e| e.expect("e").file_name().to_string_lossy().into_owned())
                .collect();
            raw_markers.insert(session, files);
        }
    }

    let ord = read_dir_reqs(&ord_dir);
    let mm = read_dir_reqs(&mm_dir);
    let _ = fs::remove_dir_all(&tmp);
    (ord, mm, raw_markers, merged_plan)
}

/// Asserts full byte-for-byte deck, spiceinit, output-name/order, member-key,
/// session-grouping, marker, and convert-table equivalence between our batch
/// output and the legacy `sim_compile` + `preparation_merge` pipeline.
fn assert_equivalent_to_legacy(config: &PdkConfig, stage_sims: &StageSimulations) {
    let (legacy_ord, legacy_mm, legacy_markers, _legacy_plan) =
        run_legacy_pipeline(config, stage_sims);
    let batch = compile_stage(config, stage_sims, 0, None).expect("compile_stage");

    for (set_name, legacy_sessions) in [(SET_ORDINARY, &legacy_ord), (SET_MISMATCH, &legacy_mm)] {
        let new_sessions = &batch.requests[set_name];
        assert_eq!(
            new_sessions.len(),
            legacy_sessions.len(),
            "session count mismatch for set {set_name}"
        );

        // Compare by deck text (1-to-1 bijection between sessions: deck,
        // spiceinit, and output names/order must match byte-for-byte!).
        let legacy_by_deck: BTreeMap<&str, (&String, &LegacyProstRequest)> = legacy_sessions
            .iter()
            .map(|(digest, req)| (req.deck.as_str(), (digest, req)))
            .collect();
        let mut matched_decks = 0usize;

        for (new_sha, new_bytes) in new_sessions {
            let new_req =
                build_decode::decode::<NgspiceSessionRequest>(new_bytes).expect("decode new req");
            let (legacy_digest, legacy_req) = legacy_by_deck
                .get(new_req.deck.as_str())
                .unwrap_or_else(|| {
                    panic!(
                        "set {set_name}: new session {new_sha} deck not found in legacy sessions"
                    )
                });
            matched_decks += 1;
            assert_eq!(new_req.deck, legacy_req.deck, "deck bytes");
            assert_eq!(new_req.spiceinit, legacy_req.spiceinit, "spiceinit");

            let new_out_names: Vec<&str> =
                new_req.outputs.iter().map(|o| o.name.as_str()).collect();
            let legacy_out_names: Vec<&str> =
                legacy_req.outputs.iter().map(|o| o.name.as_str()).collect();
            assert_eq!(new_out_names, legacy_out_names, "outputs names and order");

            // Check plot markers match legacy `.raw` -> `.arrow` 1-for-1.
            let expected_arrow_markers: BTreeSet<String> = legacy_markers
                .get(*legacy_digest)
                .into_iter()
                .flatten()
                .map(|raw| format!("{}.arrow", raw.strip_suffix(".raw").expect(".raw")))
                .collect();
            let actual_arrow_markers = batch.plots.get(new_sha).cloned().unwrap_or_default();
            assert_eq!(
                actual_arrow_markers, expected_arrow_markers,
                "plot markers mismatch for session {new_sha}"
            );

            // Validate every table and listed device list with `ngspice_convert`.
            let mut roles_checked = BTreeSet::new();
            for out in &new_req.outputs {
                if out.kind.as_known() == Some(ngspice_output::Kind::PLOT) {
                    let table = &new_req.tables[out.table as usize];
                    CompiledTable::from_proto(&out.role, table).expect("valid role table");
                    roles_checked.insert(out.role.clone());
                }
            }
            assert_eq!(roles_checked.len(), new_req.tables.len());
            DeviceTable::from_proto(&new_req.devices).expect("valid listed devices");
        }
        assert_eq!(matched_decks, legacy_sessions.len());
    }
}

// ---------------------------------------------------------------------------
// 1. Equivalence tests across BOTH PDKs and EVERY pool kind
// ---------------------------------------------------------------------------

#[test]
fn equivalence_spec_pool_both_pdks_merged_unmerged_noise_gradient_and_mc() {
    for pdk in RealPdk::BOTH {
        let config = pdk.load_config();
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

        let stage_sims = StageSimulations {
            fixtures: vec![fix_plain, fix_grad, fix_noise],
            estimates: taken_estimates,
            simulations: vec![
                // Two op + one ac sharing one combined ordinary session!
                StageSimulation {
                    invocation: "spec_op_1".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(op_sim(vec![drive_1.clone()])),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "spec_op_2".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(op_sim(vec![drive_2.clone()])),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "spec_ac".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(ac_sim),
                    ..Default::default()
                },
                // DC, Tran, Noise (each its own session).
                StageSimulation {
                    invocation: "spec_dc".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(dc_sim),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "spec_tran".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(tran_sim),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "spec_noise".to_string(),
                    position: 0,
                    fixture: 2,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(noise_sim),
                    ..Default::default()
                },
                // Gradient simulation (adds finger splitting + VX_gradient).
                StageSimulation {
                    invocation: "spec_grad".to_string(),
                    position: 0,
                    fixture: 1,
                    condition: MessageField::some(grad_cond),
                    simulation: MessageField::some(op_sim(vec![])),
                    ..Default::default()
                },
                // Monte Carlo samples sharing one mismatch session across 2 drives.
                StageSimulation {
                    invocation: "spec_mc".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(mc_condition(1, vec![1, 2])),
                    simulation: MessageField::some(op_sim(vec![drive_1.clone()])),
                    estimates: est_indices.clone(),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "spec_mc".to_string(),
                    position: 1,
                    fixture: 0,
                    condition: MessageField::some(mc_condition(2, vec![1, 2])),
                    simulation: MessageField::some(op_sim(vec![drive_1])),
                    estimates: est_indices.clone(),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "spec_mc_2".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(mc_condition(1, vec![1, 2])),
                    simulation: MessageField::some(op_sim(vec![drive_2])),
                    estimates: est_indices,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        assert_equivalent_to_legacy(&config, &stage_sims);

        // Verify read-back records on gf180mcuD vs absent on sky130A, and
        // verify gradient finger splitting in `Bindings.parts` (`spec_grad` is
        // simulation 6).
        let batch = compile_stage(&config, &stage_sims, 0, None).expect("compile");
        let grad_bindings =
            &batch.compiled.bindings[batch.compiled.simulations[6].bindings as usize];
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
        for member in &batch.compiled.members {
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
fn equivalence_post_layout_pool_both_pdks_stress_parts_and_part_nets() {
    for pdk in RealPdk::BOTH {
        let config = pdk.load_config();
        let stress_scale = if pdk.has_read_back() { Some(1.0) } else { None };
        let fix = extracted_fixture(pdk, stress_scale, "X1.MN1");
        let sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            probes: vec!["DUT.X1.mid".to_string()],
            ..Default::default()
        };
        let stage_sims = StageSimulations {
            fixtures: vec![fix],
            simulations: vec![StageSimulation {
                invocation: "post_layout".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(sim),
                ..Default::default()
            }],
            ..Default::default()
        };

        assert_equivalent_to_legacy(&config, &stage_sims);

        let batch = compile_stage(&config, &stage_sims, 0, None).expect("compile");
        assert_eq!(batch.compiled.members.len(), 1);
        let member = &batch.compiled.members[0];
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
        let b = &batch.compiled.bindings[0];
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

        // Verify parasitic R0/C0 cards are excluded from ListedDevice while
        // MOSFET X0, resistor X1 (behavioral piece), and sources VDD/VIN are present.
        let req_bytes = batch.requests[SET_ORDINARY].values().next().unwrap();
        let req = build_decode::decode::<NgspiceSessionRequest>(req_bytes).unwrap();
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
    }
}

#[test]
fn equivalence_symmetry_pool_passive_and_mosfet_selective_estimates() {
    let config = RealPdk::Gf180McuD.load_config();
    let fix = rich_schematic_fixture(RealPdk::Gf180McuD, false);
    let seeds: Vec<u32> = (1..=4).collect();

    let op_sim = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Op(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Passive unit deals `estimated_resistor_mismatch` (index 0); MOSFET unit
    // deals none (`estimates: []`) in the SAME stage!
    let stage_sims = StageSimulations {
        fixtures: vec![fix],
        estimates: vec![TakenEstimate {
            name: "estimated_resistor_mismatch".to_string(),
            figure: qty(1.5, "%*um"),
            ..Default::default()
        }],
        simulations: vec![
            StageSimulation {
                invocation: "sym_passive".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(mc_condition(1, seeds.clone())),
                simulation: MessageField::some(op_sim.clone()),
                estimates: vec![0],
                ..Default::default()
            },
            StageSimulation {
                invocation: "sym_mosfet".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(mc_condition(1, seeds)),
                simulation: MessageField::some(op_sim),
                estimates: Vec::new(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    assert_equivalent_to_legacy(&config, &stage_sims);

    let batch = compile_stage(&config, &stage_sims, 0, None).expect("compile");
    assert_eq!(batch.compiled.members.len(), 2);
    assert_eq!(
        batch.compiled.simulations[0].estimates,
        vec!["estimated_resistor_mismatch"]
    );
    assert!(batch.compiled.simulations[1].estimates.is_empty());
}

#[test]
fn equivalence_electromigration_and_adaptive_multistage_reuse_and_empty_stage() {
    for pdk in RealPdk::BOTH {
        let config = pdk.load_config();
        let fix = rich_schematic_fixture(pdk, false);
        let op_sim = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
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

        // Stage 0: DC state (`op`).
        let stage0_sims = StageSimulations {
            fixtures: vec![fix.clone()],
            simulations: vec![StageSimulation {
                invocation: "em".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(op_sim.clone()),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_equivalent_to_legacy(&config, &stage0_sims);
        let stage0 = compile_stage(&config, &stage0_sims, 0, None).expect("stage 0");
        assert_eq!(stage0.compiled.members.len(), 1);
        assert_eq!(stage0.requests[SET_ORDINARY].len(), 1);
        let stage0_session = stage0.compiled.members[0].session.clone();

        // Stage 1: reuses stage 0's op member + adds SPARSE read_from transient.
        let stage1_sims = StageSimulations {
            fixtures: vec![fix],
            simulations: vec![
                StageSimulation {
                    invocation: "em".to_string(),
                    position: 0,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(op_sim),
                    ..Default::default()
                },
                StageSimulation {
                    invocation: "em".to_string(),
                    position: 1,
                    fixture: 0,
                    condition: MessageField::some(nominal_condition()),
                    simulation: MessageField::some(em_tran),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let stage1 =
            compile_stage(&config, &stage1_sims, 1, Some(&stage0.next_state)).expect("stage 1");
        assert_eq!(stage1.compiled.members.len(), 2);
        // Member 0 was reused from stage 0!
        assert_eq!(stage1.compiled.members[0].stage, 0);
        assert_eq!(stage1.compiled.members[0].session, stage0_session);
        // Only the 1 fresh transient session is written in stage 1!
        assert_eq!(stage1.compiled.members[1].stage, 1);
        assert_eq!(stage1.requests[SET_ORDINARY].len(), 1);
        assert_eq!(stage1.next_state.members.len(), 2);

        // Stage 2: empty stage preserves state and writes 0 sessions.
        let stage2 = compile_stage(
            &config,
            &StageSimulations::default(),
            2,
            Some(&stage1.next_state),
        )
        .expect("stage 2 empty");
        assert_eq!(stage2.compiled.stage, 2);
        assert!(stage2.compiled.members.is_empty());
        assert!(stage2.compiled.simulations.is_empty());
        assert!(stage2.requests[SET_ORDINARY].is_empty());
        assert!(stage2.requests[SET_MISMATCH].is_empty());
        assert!(stage2.plots.is_empty());
        assert_eq!(stage2.next_state.last_stage, 2);
        assert_eq!(stage2.next_state.members.len(), 2);
    }
}

#[test]
fn equivalence_channels_pool_kept_resolution_and_refusals() {
    for pdk in RealPdk::BOTH {
        let mut config = pdk.load_config();
        let fix = rich_schematic_fixture(pdk, false);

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
        attach_kept(
            &mut tran_sim,
            &[Kept {
                device: vec!["DUT".to_string(), "MP1".to_string()],
                quantity: "channel_current".to_string(),
                ..Default::default()
            }],
        );

        let stage_sims = StageSimulations {
            fixtures: vec![fix.clone()],
            simulations: vec![StageSimulation {
                invocation: "channels".to_string(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(nominal_condition()),
                simulation: MessageField::some(tran_sim.clone()),
                ..Default::default()
            }],
            ..Default::default()
        };

        // Deck must equal legacy `device_currents = true` deck byte-for-byte!
        assert_equivalent_to_legacy(&config, &stage_sims);

        let batch = compile_stage(&config, &stage_sims, 0, None).expect("channels compile");
        let kept_vecs = &batch.compiled.bindings[0].kept;
        assert_eq!(kept_vecs.len(), 1);
        assert_eq!(kept_vecs[0].vectors.len(), 1);
        assert_eq!(kept_vecs[0].vectors[0].quantity, "channel_current");
        assert_eq!(kept_vecs[0].vectors[0].path, vec!["DUT", "MP1"]);
        assert_eq!(kept_vecs[0].vectors[0].kind, "current");
        assert_eq!(kept_vecs[0].vectors[0].unit, "A");

        // Multi-MOSFET cell in `cell_devices` yields two vectors in Bindings.kept!
        config.cell_devices.insert(
            pdk.pmos_cell().to_lowercase(),
            vec!["m0".into(), "m1".into()],
        );
        let multi = compile_stage(&config, &stage_sims, 0, None).expect("multi-mosfet cell");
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
                fixtures: vec![fix.clone()],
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
                fixtures: vec![fix],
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

    // Legacy fields refused with exit 2.
    let mut legacy_sim_stage = good_sims.clone();
    legacy_sim_stage.simulations[0]
        .simulation
        .get_or_insert_default()
        .device_currents = true;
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
    // inductor, and voltage sources!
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
                Device {
                    name: "EAMP".to_string(),
                    kind: Some(device::Kind::Vcvs(Box::new(Vcvs {
                        p: "eout".to_string(),
                        n: "gnd".to_string(),
                        cp: "inp".to_string(),
                        cn: "gnd".to_string(),
                        gain: 1.0,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                ideal_res("RE1", "eout", "gnd", 1e3),
                Device {
                    name: "GGM".to_string(),
                    kind: Some(device::Kind::Vccs(Box::new(Vccs {
                        p: "gout".to_string(),
                        n: "gnd".to_string(),
                        cp: "inp".to_string(),
                        cn: "gnd".to_string(),
                        siemens: 1e-3,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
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
                simulation: MessageField::some(simple_op),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let batch = compile_stage(&synth_config, &stage_sims, 0, None).expect("compile synth");
    assert_eq!(batch.requests[SET_ORDINARY].len(), 4);

    let mut seen_roles: BTreeSet<Role> = BTreeSet::new();
    let mut saw_channel_current = false;
    let mut saw_top_onoise_net = false;
    let mut saw_subckt_onoise_net = false;
    let mut saw_output_noise_total = false;
    let mut saw_resistor_piece_listed = false;
    let mut saw_stressed_finger_ok = false;
    let mut saw_unsolved_capture = false;

    for (session_sha, req_bytes) in &batch.requests[SET_ORDINARY] {
        let req = build_decode::decode::<NgspiceSessionRequest>(req_bytes).expect("decode req");
        let is_no_op = req.deck.contains("bench_noop_");
        let is_stressed = req.deck.contains("bench_stress_");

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
    assert!(saw_top_onoise_net, "must rename top-level onoise_total net");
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

    let _ = fs::remove_dir_all(&tmp);
}
