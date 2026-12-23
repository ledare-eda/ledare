// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `tolerances.rs` and `deck.rs` (Step 4f-1b), covering
//! `simulator_test.py`'s deck/validation/capture/noise/soacheck/gradient cases,
//! `capture_test.py`'s 500-char limit and extracted inner-net capture, and
//! `SessionRequest` SHA-256 digest parity with Python `kernel.digest`.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::{
    Connection, Device, IdealCapacitor, IdealResistor, Instance, Module, Mosfet, Netlist, Package,
    PdkCapacitor, PdkDiode, PdkResistor, Port, SourceValue, Switch, VoltageSource, device, module,
    port,
};
use compile_rust_proto::ledare::sim as compile;
use lowered_rust_proto::ledare::toolbox::ngspice::{
    LoweredOutput as Output, LoweredRequest as SessionRequest,
};
use pdk_rust_proto::ledare::Pdk;
use quantity_rust_proto::ledare::Quantity;
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation as SimulationFile;

use crate::adapt::{
    Analysis, Condition, Drive, ExtractedFixture, IntegrationMethod, MatrixSolver, Simulation,
    SimulatorConfig, TYPICAL_PASSIVE_CORNER, extract_fixture,
};
use crate::deck::{
    MODELS_PLACEHOLDER, OPTRAN_OFF, OUTPUT_PLACEHOLDER, SAVE_ARGUMENTS, SAVED_LONGEST,
    SAVED_PER_LINE, analysis_saves, check_noise, check_noise_resistors, compile_simulation,
    converged, corner_sections, emit_deck, inner_nets, load_cell_devices, lowered, noise_totals,
    pdk_diodes, pdk_passives, request_digest, saves, section_file, shares, structure,
};
use crate::gradient::{Gradient, Parameter, Place, Polarity};
use crate::process::Process;
use crate::readback;
use crate::spice_writer::SpiceCache;
use crate::tolerances::{
    DEFAULT_RELTOL_OPTION, DEFAULT_VNTOL_OPTION, GRADIENT_STATIC_OPTIONS, STATIC_RELTOL,
    STATIC_RELTOL_OPTION, TRANSIENT_RELTOL, VNTOL, reltol,
};

fn runfile(env_var: &str) -> PathBuf {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let rpath = std::env::var(env_var).unwrap_or_else(|e| panic!("missing {env_var}: {e}"));
    runfiles::rlocation!(r, rpath).expect("rlocation")
}

/// The PDK whose descriptor the variable `env_var` names, `<PDK>_PDK`,
/// with its simulator's configuration, which `<PDK>_SIMULATION` names, and
/// its cards' facts, which `<PDK>_SPICE_CARD_FORMAT` names.
fn load_pdk(env_var: &str) -> Process {
    let simulation = env_var.replace("_PDK", "_SIMULATION");
    let cards = env_var.replace("_PDK", "_SPICE_CARD_FORMAT");
    Process::new(
        load_descriptor(env_var),
        load_simulation(&simulation),
        crate::process::cards_of(&cards),
    )
}

fn load_simulation(env_var: &str) -> SimulationFile {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let path = runfiles::rlocation!(r, std::env::var(env_var).expect("env")).expect("path");
    SimulationFile::decode_from_slice(&std::fs::read(path).expect("read simulation"))
        .expect("decode simulation")
}

fn load_descriptor(env_var: &str) -> Pdk {
    let bytes = fs::read(runfile(env_var)).expect("read pdk");
    Pdk::decode_from_slice(&bytes).expect("decode pdk")
}

fn load_cd(env_var: &str) -> HashMap<String, Vec<String>> {
    let bytes = fs::read(runfile(env_var)).expect("read cell_devices");
    load_cell_devices(&bytes).expect("decode cell_devices")
}

fn qty(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn ground_port(name: &str) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::Known(port::Direction::INOUT),
        role: EnumValue::Known(port::Role::GROUND),
        ..Default::default()
    }
}

fn port_io(name: &str, dir: port::Direction) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::Known(dir),
        role: EnumValue::Known(port::Role::SIGNAL),
        ..Default::default()
    }
}

fn vsource(name: &str, p: &str, n: &str, dc: f64, ac_mag: f64, ac_phase: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
            p: p.to_string(),
            n: n.to_string(),
            value: MessageField::some(SourceValue {
                dc,
                ac_magnitude: ac_mag,
                ac_phase_degrees: ac_phase,
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn isource(name: &str, p: &str, n: &str, dc: f64, ac_mag: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::CurrentSource(Box::new(
            circuit_rust_proto::ledare::CurrentSource {
                p: p.to_string(),
                n: n.to_string(),
                value: MessageField::some(SourceValue {
                    dc,
                    ac_magnitude: ac_mag,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn resistor(name: &str, a: &str, b: &str, ohms: f64) -> Device {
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

fn capacitor(name: &str, a: &str, b: &str, farads: f64) -> Device {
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

fn rc_fixture() -> ExtractedFixture {
    let fixture = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "testbench".to_string(),
            modules: vec![Module {
                name: "testbench".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![ground_port("gnd")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string(), "in".to_string(), "out".to_string()],
                    devices: vec![
                        capacitor("C1", "out", "gnd", 1e-6),
                        resistor("R1", "in", "out", 1e3),
                        vsource("VIN", "in", "gnd", 1.0, 1.0, 0.0),
                    ],
                    instances: vec![],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    extract_fixture(&fixture).unwrap()
}

fn source_fixture(drive: f64, bias: f64) -> ExtractedFixture {
    let fixture = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "sources_abcdef012345".to_string(),
            modules: vec![Module {
                name: "sources_abcdef012345".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![ground_port("gnd")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec![
                        "current".to_string(),
                        "gnd".to_string(),
                        "voltage".to_string(),
                    ],
                    devices: vec![
                        isource("bias", "gnd", "current", bias, 1e-3),
                        resistor("current_load", "current", "gnd", 2e3),
                        vsource("drive", "voltage", "gnd", drive, 2.0, 90.0),
                        resistor("voltage_load", "voltage", "gnd", 1e3),
                    ],
                    instances: vec![],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    extract_fixture(&fixture).unwrap()
}

fn default_sim() -> SimulatorConfig {
    SimulatorConfig {
        corner: "tt".to_string(),
        passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
        temperature_c: 27.0,
        params: vec![],
        seed: 0,
        session_seeds: vec![],
        gradient: None,
        mismatch: false,
        estimated: vec![],
        mismatch_models: false,
        mismatch_mask: None,
    }
}

fn included_sections(deck: &str) -> Vec<String> {
    deck.lines()
        .filter(|l| l.starts_with(".include") && l.ends_with(".section\""))
        .map(|l| {
            let trimmed = l.trim_end_matches(".section\"");
            trimmed.rsplit('.').next().unwrap_or("").to_string()
        })
        .collect()
}

#[test]
fn tolerances_constants_and_reltol_parsing() {
    assert_eq!(STATIC_RELTOL_OPTION, "option reltol=1e-6");
    assert_eq!(DEFAULT_RELTOL_OPTION, "option reltol=1e-3");
    assert_eq!(
        GRADIENT_STATIC_OPTIONS,
        "option reltol=1e-9\noption vntol=1e-12"
    );
    assert_eq!(DEFAULT_VNTOL_OPTION, "option vntol=1e-6");
    assert_eq!(STATIC_RELTOL, 1e-6);
    assert_eq!(TRANSIENT_RELTOL, 1e-3);
    assert_eq!(VNTOL, 1e-6);

    assert_eq!(reltol(STATIC_RELTOL_OPTION).unwrap(), 1e-6);
    assert_eq!(reltol(DEFAULT_RELTOL_OPTION).unwrap(), 1e-3);
    assert_eq!(
        reltol("option reltol=1e-6 abstol=1e-12").unwrap_err(),
        "'option reltol=1e-6 abstol=1e-12' isn't an option that sets reltol alone"
    );
    assert_eq!(
        reltol("option abstol=1e-12").unwrap_err(),
        "'option abstol=1e-12' isn't an option that sets reltol alone"
    );
    assert_eq!(
        reltol("option reltol=").unwrap_err(),
        "'option reltol=' isn't an option that sets reltol alone"
    );
}

#[test]
fn analysis_commands_plot_prefixes_converged_and_shares() {
    assert_eq!(Analysis::Op.command(), "option reltol=1e-6\nop");
    assert_eq!(Analysis::Op.plot_prefix(), "operating point");

    let dc = Analysis::Dc {
        source: "VIN".to_string(),
        start: 0.0,
        stop: 1.0,
        step: 0.1,
    };
    assert_eq!(dc.command(), "option reltol=1e-6\ndc VVIN 0.0 1.0 0.1");
    assert_eq!(dc.plot_prefix(), "dc transfer characteristic");

    let ac = Analysis::Ac {
        start_hz: 1e3,
        stop_hz: 1e6,
        points_per_decade: 20,
    };
    assert_eq!(
        ac.command(),
        "option reltol=1e-3\nac dec 20 1000.0 1000000.0"
    );
    assert_eq!(ac.plot_prefix(), "ac analysis");

    let tran_trap = Analysis::Tran {
        step_s: 0.1,
        stop_s: 1.0,
        max_step_s: None,
        read_from_s: None,
        method: IntegrationMethod::Trapezoidal,
        solver: MatrixSolver::Klu,
    };
    assert_eq!(
        tran_trap.command(),
        "option reltol=1e-3\noption trtol=1\noption method=trap\ntran 0.1 1.0"
    );
    assert_eq!(tran_trap.plot_prefix(), "transient analysis");

    let tran_gear = Analysis::Tran {
        step_s: 0.1,
        stop_s: 1.0,
        max_step_s: Some(0.2),
        read_from_s: None,
        method: IntegrationMethod::Gear,
        solver: MatrixSolver::Klu,
    };
    assert_eq!(
        tran_gear.command(),
        "option reltol=1e-3\noption trtol=1\noption method=gear\ntran 0.1 1.0 0 0.2"
    );

    // A transient read from a later time is stored from two greatest steps
    // before it, written as tstart; without a greatest step, from two steps
    // before it, stating the step; under a startup line but `set
    // ngbehavior=<word>`, whole, as its line was.
    let read = |max_step_s, read_from_s| Analysis::Tran {
        step_s: 0.01,
        stop_s: 1.0,
        max_step_s,
        read_from_s,
        method: IntegrationMethod::Trapezoidal,
        solver: MatrixSolver::Klu,
    };
    let tran = "option reltol=1e-3\noption trtol=1\noption method=trap\ntran 0.01 1.0";
    assert_eq!(
        read(Some(0.125), Some(0.75)).command(),
        format!("{tran} 0.5 0.125")
    );
    assert_eq!(
        read(None, Some(0.75)).command(),
        format!("{tran} 0.73 0.01")
    );
    assert_eq!(read(None, None).command(), tran);
    assert_eq!(read(Some(0.125), None).command(), format!("{tran} 0 0.125"));
    for line in ["set interp", "SET NoStepSizeLimit", "set autostop"] {
        let spiceinit = ["set ngbehavior=hsa".to_string(), line.to_string()];
        assert_eq!(
            read(Some(0.125), Some(0.75)).command_under(&spiceinit),
            format!("{tran} 0 0.125"),
            "{line}"
        );
        assert_eq!(
            read(None, Some(0.75)).command_under(&spiceinit),
            tran,
            "{line}"
        );
    }
    assert_eq!(
        read(None, Some(0.75)).command_under(&["set ngbehavior=hsa".to_string()]),
        format!("{tran} 0.73 0.01")
    );

    // A transient that names SPARSE selects it after its other options and
    // restores KLU after itself, whatever it stores; one that names none
    // solves on the deck's solver, its lines as they were.
    let on_sparse = |max_step_s, read_from_s| Analysis::Tran {
        step_s: 0.01,
        stop_s: 1.0,
        max_step_s,
        read_from_s,
        method: IntegrationMethod::Gear,
        solver: MatrixSolver::Sparse,
    };
    assert_eq!(
        on_sparse(Some(0.125), Some(0.75)).command(),
        "option reltol=1e-3\noption trtol=1\noption method=gear\noption sparse\n\
         tran 0.01 1.0 0.5 0.125\noption klu"
    );
    assert_eq!(
        on_sparse(None, None).command(),
        "option reltol=1e-3\noption trtol=1\noption method=gear\noption sparse\ntran 0.01 1.0\noption klu"
    );
    assert_eq!(on_sparse(None, None).solver(), MatrixSolver::Sparse);
    assert_eq!(on_sparse(None, None).plot_prefix(), "transient analysis");
    for on_klu in [&Analysis::Op, &dc, &ac, &tran_trap, &tran_gear] {
        assert_eq!(on_klu.solver(), MatrixSolver::Klu, "{on_klu:?}");
    }

    let noise = Analysis::Noise {
        output: "out".to_string(),
        source: "VIN".to_string(),
        start_hz: 1.0,
        stop_hz: 1e6,
        points_per_decade: 10,
    };
    assert_eq!(
        noise.command(),
        "option reltol=1e-3\nunset sqrnoise\noption sparse\n\
         noise v(out) VVIN dec 10 1.0 1000000.0 1\noption klu\nsetplot previous"
    );
    assert_eq!(noise.plot_prefix(), "noise spectral density curves");
    assert_eq!(noise.solver(), MatrixSolver::Sparse);

    assert_eq!(
        converged(&Analysis::Op.command()).unwrap(),
        "option reltol=1e-9\noption vntol=1e-12\nop\noption vntol=1e-6"
    );
    assert_eq!(
        converged(&ac.command()).unwrap_err(),
        "a static analysis's command starts with 'option reltol=1e-6': \
         'option reltol=1e-3\\nac dec 20 1000.0 1000000.0'"
    );

    assert!(shares(&[Analysis::Op, ac.clone()]));
    assert!(!shares(&[Analysis::Op, dc]));
    assert!(!shares(&[Analysis::Op, tran_trap]));
    assert!(!shares(&[noise]));
}

#[test]
fn section_files_corners_passives_diodes_and_soacheck() {
    assert_eq!(
        section_file("gf180mcuD/libs.tech/ngspice/sm141064.ngspice", "TYPICAL"),
        "gf180mcuD/libs.tech/ngspice/sm141064.ngspice.typical.section"
    );

    let gf = load_pdk("GF180MCUD_PDK");
    let sky = load_pdk("SKY130A_PDK");
    let mut cache = SpiceCache::new();

    // Unknown corner and passive corner refusals.
    assert_eq!(
        corner_sections(&gf, "zz", "tt").unwrap_err(),
        "gf180mcuD has no corner 'zz'; it has ff, fs, sf, ss, tt"
    );
    assert_eq!(
        corner_sections(&gf, "ff", "ht").unwrap_err(),
        "gf180mcuD has no passive corner 'ht' with its corner ff; it has hh, hl, lh, ll, tt"
    );

    // Helper building a bench with an ideal resistor or a PDK resistor.
    let bench_with_resistor = |pdk: &Process, is_pdk: bool| -> ExtractedFixture {
        let res = if is_pdk {
            let rc = pdk
                .resistor_classes
                .iter()
                .find(|c| c.name == "poly_high")
                .unwrap();
            Device {
                name: "R".to_string(),
                kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                    a: "r".to_string(),
                    b: "gnd".to_string(),
                    body: "gnd".to_string(),
                    cell: rc.cell.clone(),
                    device_class: rc.name.clone(),
                    width_nm: rc.min_width_nm,
                    length_nm: 10_000,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            }
        } else {
            resistor("R", "r", "gnd", 1e3)
        };
        extract_fixture(&compile::Fixture {
            testbench: MessageField::some(Package {
                top: "resistor".to_string(),
                modules: vec![Module {
                    name: "resistor".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: vec![ground_port("gnd")],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["gnd".to_string(), "r".to_string()],
                        devices: vec![vsource("VR", "r", "gnd", 1.0, 0.0, 0.0), res],
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        })
        .unwrap()
    };

    for (pdk, corner, passive, is_pdk, expected) in [
        (
            &gf,
            "ff",
            "hl",
            true,
            // Resistor-only bench on gf180mcuD substitutes mimcap_typical for
            // mimcap_ff while keeping res_ss.
            vec!["cap_mim", "ff", "res_ss", "mimcap_typical"],
        ),
        (
            &gf,
            "tt",
            "tt",
            true,
            vec!["cap_mim", "typical", "res_typical", "mimcap_typical"],
        ),
        (&sky, "fs", "hl", true, vec!["sf_hl"]),
        (&sky, "tt", "lh", true, vec!["lh"]),
        (&sky, "sf", "tt", true, vec!["fs"]),
        (
            &gf,
            "ff",
            "hl",
            false,
            vec!["cap_mim", "ff", "res_typical", "mimcap_typical"],
        ),
        (&sky, "fs", "hl", false, vec!["sf"]),
    ] {
        let fix = bench_with_resistor(pdk, is_pdk);
        assert_eq!(pdk_passives(&fix.testbench), is_pdk);
        let mut sim = default_sim();
        sim.corner = corner.to_string();
        sim.passive_corner = passive.to_string();
        let rb = if pdk.simulation.stress_subcircuits.is_set() {
            Some(readback::Source::Shown)
        } else {
            None
        };
        let low = lowered(
            &fix,
            &sim,
            &[Analysis::Op],
            &[],
            &[],
            None,
            false,
            Some(pdk),
            rb,
            None,
            &mut cache,
        )
        .unwrap();
        assert_eq!(included_sections(&low.request.deck), expected);
        assert!(
            !low.request
                .deck
                .lines()
                .any(|l| l.to_ascii_lowercase().starts_with(".lib "))
        );
    }

    // On gf180mcuD, resistor-only hh and hl compile to identical requests
    // (both include res_ss + mimcap_typical), and capacitor-only hh and lh
    // compile to identical requests (both include res_typical + mimcap_ss),
    // while a circuit with both a resistor and a capacitor keeps res_ss + mimcap_ff.
    let gf_cap_fix = |with_resistor: bool| {
        let mut devices = vec![
            vsource("V", "a", "gnd", 1.0, 0.0, 0.0),
            Device {
                name: "C".to_string(),
                kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                    a: "a".to_string(),
                    b: "gnd".to_string(),
                    cell: "cap_mim_2f0fF".to_string(),
                    width_nm: 10_000,
                    length_nm: 10_000,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ];
        if with_resistor {
            let res_class = gf.resistor_classes[0].clone();
            devices.push(Device {
                name: "R".to_string(),
                kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                    a: "a".to_string(),
                    b: "gnd".to_string(),
                    body: "gnd".to_string(),
                    cell: res_class.cell,
                    device_class: res_class.name,
                    width_nm: res_class.min_width_nm.max(1000),
                    length_nm: res_class.min_length_nm.max(2000),
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        extract_fixture(&compile::Fixture {
            testbench: MessageField::some(Package {
                top: "tb".to_string(),
                modules: vec![Module {
                    name: "tb".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: vec![ground_port("gnd")],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["gnd".to_string(), "a".to_string()],
                        devices,
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        })
        .unwrap()
    };
    let lower_gf = |fix: &ExtractedFixture, passive: &str, cache: &mut SpiceCache| {
        let mut sim = default_sim();
        sim.corner = "ff".to_string();
        sim.passive_corner = passive.to_string();
        lowered(
            fix,
            &sim,
            &[Analysis::Op],
            &[],
            &[],
            None,
            false,
            Some(&gf),
            Some(readback::Source::Shown),
            None,
            cache,
        )
        .unwrap()
    };
    let res_fix = bench_with_resistor(&gf, true);
    let res_hh = lower_gf(&res_fix, "hh", &mut cache);
    let res_hl = lower_gf(&res_fix, "hl", &mut cache);
    assert_eq!(res_hh.request, res_hl.request);
    assert_eq!(
        included_sections(&res_hh.request.deck),
        vec!["cap_mim", "ff", "res_ss", "mimcap_typical"]
    );
    let cap_fix = gf_cap_fix(false);
    let cap_hh = lower_gf(&cap_fix, "hh", &mut cache);
    let cap_lh = lower_gf(&cap_fix, "lh", &mut cache);
    let cap_hl = lower_gf(&cap_fix, "hl", &mut cache);
    let cap_ll = lower_gf(&cap_fix, "ll", &mut cache);
    assert_eq!(cap_hh.request, cap_lh.request);
    assert_eq!(cap_hl.request, cap_ll.request);
    assert_eq!(
        included_sections(&cap_hh.request.deck),
        vec!["cap_mim", "ff", "res_typical", "mimcap_ss"]
    );
    assert_eq!(
        included_sections(&cap_hl.request.deck),
        vec!["cap_mim", "ff", "res_typical", "mimcap_ff"]
    );
    let both_fix = gf_cap_fix(true);
    let both_hl = lower_gf(&both_fix, "hl", &mut cache);
    assert_eq!(
        included_sections(&both_hl.request.deck),
        vec!["cap_mim", "ff", "res_ss", "mimcap_ff"]
    );

    // PDK capacitor and a module of cards both count as pdk_passives.
    let cap_pkg = Package {
        top: "tb".to_string(),
        modules: vec![Module {
            name: "tb".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices: vec![Device {
                    name: "C".to_string(),
                    kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                        a: "a".to_string(),
                        b: "gnd".to_string(),
                        cell: "cap_mim_2f0_m4m5_noshield".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(pdk_passives(&cap_pkg));

    // PDK diodes: schematic diode and extracted D card both trigger diode_typical.
    let diode_class = gf
        .diode_classes
        .iter()
        .find(|d| d.name == "ndiode")
        .unwrap();
    let schem_diode_fix = extract_fixture(&compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb".to_string(),
            modules: vec![Module {
                name: "tb".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![ground_port("gnd")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string(), "in".to_string()],
                    devices: vec![
                        vsource("VIN", "in", "gnd", -0.6, 0.0, 0.0),
                        Device {
                            name: "D1".to_string(),
                            kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
                                a: "gnd".to_string(),
                                c: "in".to_string(),
                                cell: diode_class.cell.clone(),
                                width_nm: 1000,
                                length_nm: 1000,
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
    })
    .unwrap();
    assert!(pdk_diodes(&schem_diode_fix.testbench, &gf, &mut cache).unwrap());
    let low_diode = lowered(
        &schem_diode_fix,
        &default_sim(),
        &[Analysis::Op],
        &[],
        &[],
        None,
        false,
        Some(&gf),
        Some(readback::Source::Shown),
        None,
        &mut cache,
    )
    .unwrap();
    assert_eq!(
        &included_sections(&low_diode.request.deck)[..2],
        &["cap_mim", "diode_typical"]
    );

    let ext_diode_pkg = Package {
        top: "extracted_diode".to_string(),
        modules: vec![Module {
            name: "extracted_diode".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_io("a", port::Direction::INOUT),
                port_io("y", port::Direction::INOUT),
            ],
            body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
                &format!(
                    ".subckt extracted_diode a y\nD0 y a {} pj=4u area=1p\n.ends\n",
                    diode_class.cell
                ),
            )))),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(pdk_passives(&ext_diode_pkg));
    assert!(pdk_diodes(&ext_diode_pkg, &gf, &mut cache).unwrap());

    // soacheck refusal (Unicode case-insensitive, matching Python's re.IGNORECASE:
    // ASCII uppercase plus U+017F 'ſ' -> 's' and U+212A 'K' -> 'k'; U+00DF 'ß'
    // does NOT match).
    for line in ["set SOACHECK", "set \u{017f}oacheck", "set soachec\u{212a}"] {
        let mut bad_pdk = gf.clone();
        bad_pdk.simulation.spiceinit.push(line.to_string());
        assert_eq!(
            lowered(
                &rc_fixture(),
                &default_sim(),
                &[Analysis::Op],
                &[],
                &[],
                None,
                false,
                Some(&bad_pdk),
                Some(readback::Source::Shown),
                None,
                &mut cache,
            )
            .unwrap_err(),
            "gf180mcuD's spiceinit sets soacheck, which a deck that includes its library \
             sections' files doesn't honour"
        );
    }
    // A transient read from a later time is stored from before it under the
    // PDK's startup lines, and whole, its line as before, under a line but
    // `set ngbehavior=<word>`.
    let read = [Analysis::Tran {
        step_s: 1e-9,
        stop_s: 1e-6,
        max_step_s: None,
        read_from_s: Some(5e-7),
        method: IntegrationMethod::Trapezoidal,
        solver: MatrixSolver::Klu,
    }];
    let deck_of = |pdk: &Process, cache: &mut SpiceCache| {
        lowered(
            &rc_fixture(),
            &default_sim(),
            &read,
            &[],
            &[],
            None,
            false,
            Some(pdk),
            Some(readback::Source::Shown),
            None,
            cache,
        )
        .expect("the deck")
        .request
        .deck
    };
    assert!(deck_of(&gf, &mut cache).contains("\ntran 1e-09 1e-06 4.979999999999999e-07 1e-09\n"));
    // The startup lines that Ledare supports, `set ngbehavior=<word>`, which
    // stores the transient as before, with whitespace around its `=`, and
    // `set sqrnoise`, each written as the PDK gives it, to the byte, as main
    // wrote it, and run by the kernel: a line of whitespace around `=`, or
    // `set sqrnoise`, stores the transient whole, as main stored it. Any
    // other startup line, which could change what ngspice stores, and which
    // the kernel doesn't run, is refused, naming it, `set ßoacheck` among
    // them, which isn't `soacheck`.
    let mut spaced = gf.clone();
    spaced.simulation.spiceinit = vec!["set ngbehavior = hsa".to_string()];
    let compiled = |pdk: &Process, cache: &mut SpiceCache| {
        lowered(
            &rc_fixture(),
            &default_sim(),
            &read,
            &[],
            &[],
            None,
            false,
            Some(pdk),
            Some(readback::Source::Shown),
            None,
            cache,
        )
    };
    let verbatim = compiled(&spaced, &mut cache).expect("the deck").request;
    assert_eq!(verbatim.spiceinit, ["set ngbehavior = hsa"]);
    assert!(verbatim.deck.contains("\ntran 1e-09 1e-06\n"));
    assert_eq!(refused_by_kernel(&verbatim), None);
    // Horizontal whitespace at its edges too, which main wrote and ngspice
    // reads past: written as it is, and its transient stored as main stored
    // it, whole, as a line but `set ngbehavior=<word>` as it stands.
    spaced.simulation.spiceinit = vec!["  set ngbehavior = hsa\t".to_string()];
    let edged = compiled(&spaced, &mut cache).expect("the deck").request;
    assert_eq!(edged.spiceinit, ["  set ngbehavior = hsa\t"]);
    assert!(edged.deck.contains("\ntran 1e-09 1e-06\n"));
    assert_eq!(refused_by_kernel(&edged), None);
    spaced.simulation.spiceinit = vec![" set ngbehavior=hsa".to_string()];
    let leading = compiled(&spaced, &mut cache).expect("the deck").request;
    assert_eq!(leading.spiceinit, [" set ngbehavior=hsa"]);
    assert!(leading.deck.contains("\ntran 1e-09 1e-06\n"));
    assert_eq!(refused_by_kernel(&leading), None);
    spaced.simulation.spiceinit = vec!["set ngbehavior=hsa".to_string()];
    spaced
        .simulation
        .spiceinit
        .push("set\tsqrnoise".to_string());
    let squared = compiled(&spaced, &mut cache).expect("the deck").request;
    assert_eq!(squared.spiceinit, ["set ngbehavior=hsa", "set\tsqrnoise"]);
    assert!(squared.deck.contains("\ntran 1e-09 1e-06\n"));
    assert_eq!(refused_by_kernel(&squared), None);
    for line in [
        "set interp",
        "set NOSTEPSIZELIMIT",
        "set nostep\\sizelimit",
        "set autostop",
        "set num_threads=1",
        "set ngbehavior=HSA",
        "set ngbehavior=hsa extra",
        "setngbehavior=hsa",
        "unset ngbehavior",
        "set sqrnoise=1",
        "unset sqrnoise",
        "set \u{00df}oacheck",
    ] {
        let mut refused = gf.clone();
        refused.simulation.spiceinit.push(line.to_string());
        assert_eq!(
            compiled(&refused, &mut cache).unwrap_err(),
            format!(
                "gf180mcuD's spiceinit: {} isn't a startup line that Ledare supports, \
                 set ngbehavior=<word> or set sqrnoise",
                ledare_literals::quoted(line)
            ),
            "{line}"
        );
    }
}

#[test]
fn shared_lines_seams_unicode_char_counts_and_non_shared_analyses() {
    let mut cache = SpiceCache::new();
    let analyses = [
        Analysis::Op,
        Analysis::Ac {
            start_hz: 1.0,
            stop_hz: 10.0,
            points_per_decade: 20,
        },
    ];

    // Nominal shared prefix: identical across different source DC values.
    let fix1 = source_fixture(1.0, 1e-3);
    let fix2 = source_fixture(1.25, -2e-3);
    let low1 = lowered(
        &fix1,
        &default_sim(),
        &analyses,
        &[],
        &[],
        None,
        false,
        None,
        None,
        None,
        &mut cache,
    )
    .unwrap();
    let low2 = lowered(
        &fix2,
        &default_sim(),
        &analyses,
        &[],
        &[],
        None,
        false,
        None,
        None,
        None,
        &mut cache,
    )
    .unwrap();
    assert!(low1.shared > 0);
    assert!(low1.seams.is_empty());
    assert_eq!(low1.shared, low2.shared);
    let prefix1: String = low1.request.deck.chars().take(low1.shared).collect();
    let prefix2: String = low2.request.deck.chars().take(low2.shared).collect();
    let own1: String = low1.request.deck.chars().skip(low1.shared).collect();
    let own2: String = low2.request.deck.chars().skip(low2.shared).collect();
    assert_eq!(prefix1, prefix2);
    assert!(prefix1.contains("Vdrive voltage 0 DC 0.0 AC 2.0 90.0\n"));
    assert!(prefix1.contains("Ibias 0 current DC 0.0 AC 0.001 0.0\n"));
    assert!(!prefix1.contains("sources_abcdef012345"));
    assert!(own1.starts_with("alter Ibias dc = 0.001\nalter Vdrive dc = 1.0\ndestroy all\n"));
    assert!(own2.starts_with("alter Ibias dc = -0.002\nalter Vdrive dc = 1.25\ndestroy all\n"));

    // Multi-seed MC seams with seed = 2 in session [1, 2].
    let mc_sim = SimulatorConfig {
        seed: 2,
        session_seeds: vec![1, 2],
        ..default_sim()
    };
    let mc1 = lowered(
        &fix1,
        &mc_sim,
        &analyses,
        &[],
        &[],
        None,
        false,
        None,
        None,
        None,
        &mut cache,
    )
    .unwrap();
    let mc2 = lowered(
        &fix2,
        &mc_sim,
        &analyses,
        &[],
        &[],
        None,
        false,
        None,
        None,
        None,
        &mut cache,
    )
    .unwrap();
    assert_eq!(mc1.seams.len(), 3);
    let slice_chars = |s: &str, cuts: &[usize]| -> Vec<String> {
        let chars: Vec<char> = s.chars().collect();
        cuts.windows(2)
            .map(|w| chars[w[0]..w[1]].iter().collect())
            .collect()
    };
    let mut cuts1 = vec![0, mc1.shared];
    cuts1.extend(&mc1.seams);
    cuts1.push(mc1.request.deck.chars().count());
    let mut cuts2 = vec![0, mc2.shared];
    cuts2.extend(&mc2.seams);
    cuts2.push(mc2.request.deck.chars().count());
    let parts1 = slice_chars(&mc1.request.deck, &cuts1);
    let parts2 = slice_chars(&mc2.request.deck, &cuts2);
    assert_eq!(parts1[0], parts2[0]);
    assert_eq!(parts1[2], parts2[2]);
    assert_eq!(parts1[4], parts2[4]);
    assert_eq!(parts1[4], ".endc\n.end\n");
    assert_ne!(parts1[1], parts2[1]);
    assert_ne!(parts1[3], parts2[3]);

    // Non-ASCII character in module name: `shared` must count Unicode scalar values, not UTF-8 bytes.
    let uni_fix = extract_fixture(&compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb_µV_orig".to_string(),
            modules: vec![Module {
                name: "tb_µV_orig".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![ground_port("gnd")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string(), "in".to_string()],
                    devices: vec![vsource("VIN", "in", "gnd", 1.0, 0.0, 0.0)],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    })
    .unwrap();
    let uni_low = lowered(
        &uni_fix,
        &default_sim(),
        &[Analysis::Op],
        &[],
        &[],
        None,
        false,
        None,
        None,
        None,
        &mut cache,
    )
    .unwrap();
    let uni_prefix: String = uni_low.request.deck.chars().take(uni_low.shared).collect();
    assert!(uni_prefix.contains("tb_µV_"));
    assert!(uni_prefix.ends_with("save v(in) i(VVIN)\n"));
    assert!(uni_prefix.len() > uni_low.shared);

    // Tran / Dc / Noise share nothing (`shared == 0`, `seams` empty).
    for non_shared in [
        vec![
            Analysis::Op,
            Analysis::Tran {
                step_s: 1e-4,
                stop_s: 1e-3,
                max_step_s: None,
                read_from_s: None,
                method: IntegrationMethod::Trapezoidal,
                solver: MatrixSolver::Klu,
            },
        ],
        vec![Analysis::Dc {
            source: "drive".to_string(),
            start: 0.0,
            stop: 1.0,
            step: 0.5,
        }],
        vec![Analysis::Noise {
            output: "voltage".to_string(),
            source: "drive".to_string(),
            start_hz: 1.0,
            stop_hz: 1e6,
            points_per_decade: 20,
        }],
    ] {
        let low = lowered(
            &fix2,
            &default_sim(),
            &non_shared,
            &[],
            &[],
            None,
            false,
            None,
            None,
            None,
            &mut cache,
        )
        .unwrap();
        assert_eq!(low.shared, 0);
        assert!(low.seams.is_empty());
        assert!(
            low.request
                .deck
                .contains("* ledare testbench sources_abcdef012345\n")
        );
        assert!(
            low.request
                .deck
                .contains("Vdrive voltage 0 DC 1.25 AC 2.0 90.0\n")
        );
        assert!(!low.request.deck.contains("alter Vdrive dc = 1.25"));
    }
}

/// A transient that names SPARSE (`Tran.solver`) solves on it and restores
/// KLU before its plot is written, and the operating point kept after it,
/// where it is the request's last analysis, solves on SPARSE too and
/// restores KLU, as after a `Noise`; an analysis after the transient, and
/// the operating point kept after that one, solve on the deck's solver; and
/// a transient that names none has no line of either.
#[test]
fn a_transient_on_sparse_and_the_point_kept_after_it_restore_klu() {
    let mut cache = SpiceCache::new();
    let transient = |solver| Analysis::Tran {
        step_s: 1e-9,
        stop_s: 2e-9,
        max_step_s: None,
        read_from_s: None,
        method: IntegrationMethod::Trapezoidal,
        solver,
    };
    // The lines of the control section that solve, write or select a solver.
    let solving = |analyses: &[Analysis], cache: &mut SpiceCache| -> Vec<String> {
        let mut stressed = Vec::new();
        let emitted = emit_deck(
            &rc_fixture(),
            &default_sim(),
            analyses,
            &[],
            &[],
            None,
            false,
            "/out",
            ".",
            None,
            None,
            None,
            &mut stressed,
            cache,
        )
        .unwrap();
        assert_eq!(
            emitted.text.lines().nth(1),
            Some(".options klu klu_refine=apply klu_refine_kcl=on")
        );
        emitted
            .text
            .split_once(".control\n")
            .unwrap()
            .1
            .lines()
            .filter(|line| {
                ["option sparse", "option klu", "op"].contains(line)
                    || ["tran ", "op >& ", "write "]
                        .iter()
                        .any(|prefix| line.starts_with(prefix))
            })
            .map(str::to_string)
            .collect()
    };
    let kept = [
        "write $ledare_point all",
        "write $ledare_point no_operating_point",
    ];
    assert_eq!(
        solving(&[transient(MatrixSolver::Sparse)], &mut cache),
        [
            &[
                "option sparse",
                "tran 1e-09 2e-09",
                "option klu",
                "write /out/0_0.raw all",
                "option sparse",
                "op >& ledare_capture.log",
                "option klu",
            ][..],
            &kept[..],
        ]
        .concat()
    );
    assert_eq!(
        solving(&[transient(MatrixSolver::Sparse), Analysis::Op], &mut cache),
        [
            &[
                "option sparse",
                "tran 1e-09 2e-09",
                "option klu",
                "write /out/0_0.raw all",
                "op",
                "write /out/0_1.raw all",
                "op >& ledare_capture.log",
            ][..],
            &kept[..],
        ]
        .concat()
    );
    assert_eq!(
        solving(&[transient(MatrixSolver::Klu)], &mut cache),
        [
            &[
                "tran 1e-09 2e-09",
                "write /out/0_0.raw all",
                "op >& ledare_capture.log",
            ][..],
            &kept[..],
        ]
        .concat()
    );
}

#[test]
fn noise_deck_saves_vectors_and_refuses_invalid_sources_and_resistors() {
    let mut cache = SpiceCache::new();
    let fix = rc_fixture();
    let noise = Analysis::Noise {
        output: "out".to_string(),
        source: "VIN".to_string(),
        start_hz: 1.0,
        stop_hz: 1e6,
        points_per_decade: 10,
    };
    let mut stressed = Vec::new();
    let emitted = emit_deck(
        &fix,
        &default_sim(),
        std::slice::from_ref(&noise),
        &[],
        &[],
        None,
        false,
        "/out",
        ".",
        None,
        None,
        None,
        &mut stressed,
        &mut cache,
    )
    .unwrap();
    let control: Vec<&str> = emitted
        .text
        .split_once(".control\n")
        .unwrap()
        .1
        .lines()
        .collect();
    assert_eq!(control[0], "set filetype=binary");
    assert_eq!(control[1], OPTRAN_OFF);
    assert_eq!(
        control[2],
        "save v(in) v(out) i(VVIN) onoise_spectrum inoise_spectrum onoise_total inoise_total"
    );
    assert_eq!(control[3], "save onoise_total_rr1");
    assert_eq!(control[4], "destroy all");
    assert_eq!(control[5], "option reltol=1e-3");
    assert_eq!(control[6], "unset sqrnoise");
    assert_eq!(control[7], "option sparse");
    assert_eq!(control[8], "noise v(out) VVIN dec 10 1.0 1000000.0 1");
    assert_eq!(control[9], "option klu");
    assert_eq!(control[10], "setplot previous");
    assert_eq!(control[11], "write /out/0_0.raw all");
    assert_eq!(control[12], "setplot next");
    assert_eq!(control[13], "write /out/0_0_noise.raw all");
    assert!(
        emitted.captured.iter().any(|o| {
            o.name == "0_0_noise.raw" && o.plot_prefix == "integrated noise" && !o.text
        })
    );

    // `_check_noise` refusals (exact full strings).
    let src_fix = source_fixture(1.0, 1e-3);
    let top = &src_fix.testbench.modules[0];
    assert_eq!(
        check_noise(top, "missing", "drive").unwrap_err(),
        "noise output 'missing' is not a net of sources_abcdef012345"
    );
    assert_eq!(
        check_noise(top, "gnd", "drive").unwrap_err(),
        "noise output 'gnd' is ground of sources_abcdef012345"
    );
    assert_eq!(
        check_noise(top, "voltage", "missing").unwrap_err(),
        "noise source 'missing' is not a top-level device of sources_abcdef012345; \
         use the exact schematic source name"
    );
    assert_eq!(
        check_noise(top, "voltage", "bias").unwrap_err(),
        "noise source 'bias' of sources_abcdef012345 is current_source, not a voltage source"
    );
    assert_eq!(
        check_noise(top, "voltage", "voltage_load").unwrap_err(),
        "noise source 'voltage_load' of sources_abcdef012345 is ideal_resistor, not a voltage source"
    );
    for (ac, expected) in [
        (0.0, "0.0"),
        (f64::NAN, "nan"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
    ] {
        let bad = Module {
            name: "bad_ac".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            ports: vec![ground_port("gnd")],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["gnd".to_string(), "in".to_string(), "out".to_string()],
                devices: vec![vsource("VIN", "in", "gnd", 1.0, ac, 0.0)],
                ..Default::default()
            }))),
            ..Default::default()
        };
        assert_eq!(
            check_noise(&bad, "out", "VIN").unwrap_err(),
            format!(
                "noise source 'VIN' of bad_ac needs a nonzero finite AC magnitude, got {expected}"
            )
        );
    }

    // `_check_noise_resistors` on GF180MCU: schematic, extracted X card, unknown class,
    // plain wiring R allowed, and uninstantiated module ignored.
    let gf = load_pdk("GF180MCUD_PDK");
    let poly_high = gf
        .resistor_classes
        .iter()
        .find(|c| c.name == "poly_high")
        .unwrap();
    assert!(!poly_high.noise.thermal.unwrap_or(false));

    let res_child = Module {
        name: "res_stage".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_io("a", port::Direction::INPUT),
            port_io("y", port::Direction::OUTPUT),
            ground_port("vss"),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".to_string(), "y".to_string(), "vss".to_string()],
            devices: vec![Device {
                name: "RPDK".to_string(),
                kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                    a: "a".to_string(),
                    b: "y".to_string(),
                    body: "vss".to_string(),
                    cell: poly_high.cell.clone(),
                    device_class: poly_high.name.clone(),
                    width_nm: poly_high.min_width_nm,
                    length_nm: 10_000,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let schem_pkg = Package {
        top: "tb".to_string(),
        modules: vec![
            Module {
                name: "tb".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![ground_port("gnd")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string(), "in".to_string(), "out".to_string()],
                    devices: vec![vsource("VIN", "in", "gnd", 0.0, 1.0, 0.0)],
                    instances: vec![Instance {
                        name: "DUT".to_string(),
                        module: "res_stage".to_string(),
                        connections: vec![
                            Connection {
                                port: "a".to_string(),
                                net: "in".to_string(),
                                ..Default::default()
                            },
                            Connection {
                                port: "y".to_string(),
                                net: "out".to_string(),
                                ..Default::default()
                            },
                            Connection {
                                port: "vss".to_string(),
                                net: "gnd".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            res_child.clone(),
        ],
        ..Default::default()
    };
    assert_eq!(
        check_noise_resistors(&schem_pkg, &gf, &mut cache).unwrap_err(),
        format!(
            "noise analysis refused: res_stage.RPDK is a resistor of gf180mcuD's class \
             'poly_high' ({}), whose models do not give its thermal noise",
            poly_high.cell
        )
    );

    // Extracted SPICE with PDK resistor X card refused.
    let ext_pkg = Package {
        top: "tb".to_string(),
        modules: vec![
            Module {
                name: "tb".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![ground_port("gnd")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["gnd".to_string(), "in".to_string(), "out".to_string()],
                    instances: vec![Instance {
                        name: "DUT".to_string(),
                        module: "ext_res".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "ext_res".to_string(),
                kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                ports: vec![
                    port_io("a", port::Direction::INPUT),
                    port_io("y", port::Direction::OUTPUT),
                    ground_port("vss"),
                ],
                body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
                    &format!(
                        ".subckt ext_res a y vss\nXR0 a y vss {} r_width=1u r_length=10u\n.ends\n",
                        poly_high.cell
                    ),
                )))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        check_noise_resistors(&ext_pkg, &gf, &mut cache).unwrap_err(),
        format!(
            "noise analysis refused: ext_res.XR0 is a resistor of gf180mcuD's class \
             'poly_high' ({}), whose models do not give its thermal noise",
            poly_high.cell
        )
    );

    // Unknown PDK resistor class refused.
    let unknown_pkg = Package {
        top: "tb".to_string(),
        modules: vec![Module {
            name: "tb".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices: vec![Device {
                    name: "RUK".to_string(),
                    kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                        a: "a".to_string(),
                        b: "b".to_string(),
                        cell: "mystery_res".to_string(),
                        device_class: "mystery".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        check_noise_resistors(&unknown_pkg, &gf, &mut cache).unwrap_err(),
        "noise analysis refused: tb.RUK is a PDK resistor of unknown class 'mystery' \
         (mystery_res) on gf180mcuD, whose thermal noise is not verified"
    );

    // Plain wiring R card in extracted SPICE AND uninstantiated poly_high module are allowed.
    let wiring_pkg = Package {
        top: "tb".to_string(),
        modules: vec![
            Module {
                name: "tb".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "DUT".to_string(),
                        module: "wiring".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "wiring".to_string(),
                kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                ports: vec![
                    port_io("a", port::Direction::INPUT),
                    port_io("y", port::Direction::OUTPUT),
                ],
                body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
                    ".subckt wiring a y\nR0 a y 1000\n.ends\n",
                )))),
                ..Default::default()
            },
            res_child,
        ],
        ..Default::default()
    };
    check_noise_resistors(&wiring_pkg, &gf, &mut cache).unwrap();

    // `noise_totals` helper formatting.
    assert_eq!(
        noise_totals(&[
            "m.xdut.xmn.m0".to_string(),
            "rrl".to_string(),
            "d.xdut.d0".to_string(),
            "vvin".to_string(),
        ]),
        vec![
            "onoise_total.m.xdut.xmn.m0",
            "onoise_total.m.xdut.xmn.m0.id",
            "onoise_total.m.xdut.xmn.m0.1overf",
            "onoise_total_rrl",
            "onoise_total_d.xdut.d0",
        ]
    );
}

#[test]
fn an_analysis_saves_on_one_line_what_ngspice_takes_on_one_and_splits_the_rest() {
    let names = |count: usize| -> Vec<String> { (0..count).map(|i| format!("v(n{i})")).collect() };
    assert_eq!(analysis_saves(&[]), vec!["save ".to_string()]);
    // ngspice 47's `save` takes 1,000 arguments and refuses 1,001 (`LOTS`).
    assert_eq!(SAVE_ARGUMENTS, 1000);
    let most = names(1000);
    assert_eq!(
        analysis_saves(&most),
        vec![format!("save {}", most.join(" "))]
    );
    // One name more than ngspice's `save` takes: lines of SAVED_PER_LINE,
    // every name kept, in order, however long.
    let mut more = most.clone();
    more.push(format!("v({})", "n".repeat(SAVED_LONGEST)));
    assert_eq!(more.len(), 1001);
    let lines = analysis_saves(&more);
    assert_eq!(lines.len(), (more.len()).div_ceil(SAVED_PER_LINE));
    let mut kept = Vec::new();
    for line in &lines {
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(words[0], "save");
        assert!(words.len() - 1 <= SAVED_PER_LINE);
        kept.extend(words[1..].iter().map(|w| (*w).to_string()));
    }
    assert_eq!(kept, more);
}

#[test]
fn capture_500_char_limit_chunking_and_extracted_inner_nets() {
    // Exactly 500 Unicode chars kept; 501 dropped.
    let exact_500 = format!("v({})", "µ".repeat(SAVED_LONGEST - 3));
    let too_long = format!("v({})", "µ".repeat(SAVED_LONGEST - 2));
    assert_eq!(exact_500.chars().count(), SAVED_LONGEST);
    assert_eq!(too_long.chars().count(), SAVED_LONGEST + 1);
    assert_eq!(
        saves(&[exact_500.clone(), too_long]),
        vec![format!("save {exact_500}")]
    );

    // Chunking by SAVED_PER_LINE (40).
    let many: Vec<String> = (0..(SAVED_PER_LINE + 3))
        .map(|i| format!("v(n{i})"))
        .collect();
    let lines = saves(&many);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].split_whitespace().count(), SAVED_PER_LINE + 1);
    assert_eq!(lines[1].split_whitespace().count(), 4);

    // Extracted module keeps its schematic's nets (not wiring subnodes) in inner_nets
    // and omits parasitic R cards from noise saves.
    let schem_pkg = Package {
        top: "halves".to_string(),
        modules: vec![
            Module {
                name: "halves".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![
                    port_io("a", port::Direction::INPUT),
                    port_io("y", port::Direction::OUTPUT),
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["a".to_string(), "y".to_string()],
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "pair".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "pair".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![
                    port_io("a", port::Direction::INPUT),
                    port_io("y", port::Direction::OUTPUT),
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["a".to_string(), "mid".to_string(), "y".to_string()],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let ext_fix = extract_fixture(&compile::Fixture {
        testbench: MessageField::some(Package {
            top: "bench".to_string(),
            modules: vec![
                Module {
                    name: "bench".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: vec![ground_port("gnd")],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["gnd".to_string(), "in".to_string(), "out".to_string()],
                        devices: vec![
                            vsource("VIN", "in", "gnd", 1.0, 1.0, 0.0),
                            resistor("RL", "out", "gnd", 1e3),
                        ],
                        instances: vec![Instance {
                            name: "DUT".to_string(),
                            module: "halves_extracted".to_string(),
                            connections: vec![
                                Connection {
                                    port: "a".to_string(),
                                    net: "in".to_string(),
                                    ..Default::default()
                                },
                                Connection {
                                    port: "y".to_string(),
                                    net: "out".to_string(),
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Module {
                    name: "halves_extracted".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: vec![
                        port_io("a", port::Direction::INPUT),
                        port_io("y", port::Direction::OUTPUT),
                    ],
                    body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
                        ".subckt halves_extracted a y\n\
                                R0 a XX1.mid.n0 999\n\
                                R1 XX1.mid.n0 XX1.mid 1\n\
                                R2 XX1.mid y 1000\n\
                                .ends\n",
                    )))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        annotated: vec![compile::Annotated {
            module: "halves_extracted".to_string(),
            schematic: MessageField::some(schem_pkg),
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap();
    let mut cache = SpiceCache::new();
    assert_eq!(
        inner_nets(&ext_fix, None, &mut cache).unwrap(),
        vec!["v(xDUT.XX1.mid)"]
    );
    let low = lowered(
        &ext_fix,
        &default_sim(),
        &[Analysis::Noise {
            output: "out".to_string(),
            source: "VIN".to_string(),
            start_hz: 1.0,
            stop_hz: 1e3,
            points_per_decade: 2,
        }],
        &[],
        &[],
        None,
        false,
        None,
        None,
        None,
        &mut cache,
    )
    .unwrap();
    assert!(low.request.deck.contains("save v(xDUT.XX1.mid)\n"));
    assert!(!low.request.deck.contains("XX1.mid.n0)"));
    assert!(low.request.deck.contains("save onoise_total_rrl\n"));
    assert!(!low.request.deck.contains("onoise_total_r.xdut"));
    assert!(low.request.deck.contains("delete all\nsave "));

    // Annotated schematic with valid top referencing a missing child passes
    // `extract_fixture` and fails only when `inner_nets` reads it.
    let deferred_fix = extract_fixture(&compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb".to_string(),
            modules: vec![
                Module {
                    name: "tb".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: vec![ground_port("gnd")],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["gnd".to_string()],
                        instances: vec![Instance {
                            name: "DUT".to_string(),
                            module: "dut_ext".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Module {
                    name: "dut_ext".to_string(),
                    kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                    body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
                        ".subckt dut_ext\n.ends\n",
                    )))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        annotated: vec![compile::Annotated {
            module: "dut_ext".to_string(),
            schematic: MessageField::some(Package {
                top: "schem_top".to_string(),
                modules: vec![Module {
                    name: "schem_top".to_string(),
                    kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["a".to_string()],
                        instances: vec![Instance {
                            name: "XINNER".to_string(),
                            module: "missing_schem_child".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("deferred schematic child passes extract_fixture");
    assert_eq!(
        inner_nets(&deferred_fix, None, &mut cache).unwrap_err(),
        "KeyError: 'missing_schem_child'"
    );
}

#[test]
fn gradient_tolerances_and_readback_stress_on_both_pdks() {
    let gf = load_pdk("GF180MCUD_PDK");
    let sky = load_pdk("SKY130A_PDK");
    let mut cache = SpiceCache::new();

    // Missing places refused under gradient.
    let grad = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 10.0).unwrap();
    let grad_sim = SimulatorConfig {
        gradient: Some(grad),
        ..default_sim()
    };
    assert_eq!(
        lowered(
            &rc_fixture(),
            &grad_sim,
            &[Analysis::Op],
            &[],
            &[],
            None,
            false,
            None,
            None,
            None,
            &mut cache,
        )
        .unwrap_err(),
        "testbench is simulated under a gradient, but no block in it has the places of its \
         fingers: they come from a block's layout generator, before and after layout"
    );

    // Pair of MOSFETs on GF180MCU: readback required, negated MC readback emitted,
    // and undealt mismatch_params refused.
    let core_nmos = gf
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .unwrap()
        .nmos
        .cell
        .clone();
    let gf_pair = extract_fixture(&compile::Fixture {
        testbench: MessageField::some(Package {
            top: "pair_000000000000".to_string(),
            modules: vec![Module {
                name: "pair_000000000000".to_string(),
                kind: EnumValue::Known(module::Kind::TESTBENCH),
                ports: vec![ground_port("gnd")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["drain".to_string(), "gate".to_string(), "gnd".to_string()],
                    devices: vec![
                        vsource("control", "gate", "gnd", 1.0, 0.0, 0.0),
                        vsource("drain", "drain", "gnd", 1.65, 0.0, 0.0),
                        Device {
                            name: "M1".to_string(),
                            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                                d: "drain".to_string(),
                                g: "gate".to_string(),
                                s: "gnd".to_string(),
                                b: "gnd".to_string(),
                                cell: core_nmos.clone(),
                                finger_width_nm: 1000,
                                length_nm: 500,
                                fingers: 1,
                                multiplier: 1,
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                        Device {
                            name: "M2".to_string(),
                            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                                d: "drain".to_string(),
                                g: "gate".to_string(),
                                s: "gnd".to_string(),
                                b: "gnd".to_string(),
                                cell: core_nmos,
                                finger_width_nm: 1000,
                                length_nm: 500,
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
        }),
        annotated: vec![compile::Annotated {
            module: "pair_000000000000".to_string(),
            places: MessageField::some(compile::Places {
                places: vec![
                    compile::Place {
                        device: "M1".to_string(),
                        polarity: "nmos".to_string(),
                        x: MessageField::some(qty(1e5, "nm")),
                        y: MessageField::some(qty(0.0, "nm")),
                        ..Default::default()
                    },
                    compile::Place {
                        device: "M2".to_string(),
                        polarity: "nmos".to_string(),
                        x: MessageField::some(qty(1e5, "nm")),
                        y: MessageField::some(qty(0.0, "nm")),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap();

    // Missing readback refused on GF180MCU, allowed on SKY130A.
    assert_eq!(
        lowered(
            &gf_pair,
            &default_sim(),
            &[Analysis::Op],
            &[],
            &[],
            None,
            false,
            Some(&gf),
            None,
            None,
            &mut cache,
        )
        .unwrap_err(),
        "gf180mcuD's subcircuits take the scale of Ledare's estimate of each finger's stress, \
         but no source reads back what ngspice simulated of it (readback.SOURCE)"
    );
    let sky_low = lowered(
        &rc_fixture(),
        &default_sim(),
        &[Analysis::Op],
        &[],
        &[],
        None,
        false,
        Some(&sky),
        None,
        None,
        &mut cache,
    )
    .unwrap();
    assert_eq!(sky_low.read_back, "");

    // Undealt mismatch params refused on GF180MCU.
    let undealt_sim = SimulatorConfig {
        params: gf
            .simulation
            .mismatch_params
            .iter()
            .map(|p| (p.name.clone(), p.value.clone()))
            .collect(),
        seed: 1,
        session_seeds: vec![1, 2],
        mismatch: false,
        mismatch_models: false,
        ..default_sim()
    };
    assert_eq!(
        lowered(
            &gf_pair,
            &undealt_sim,
            &[Analysis::Op],
            &[],
            &[],
            None,
            false,
            Some(&gf),
            Some(readback::Source::Shown),
            None,
            &mut cache,
        )
        .unwrap_err(),
        "on gf180mcuD, whose subcircuits take the scale of Ledare's estimate of each finger's \
         stress, a sample's mismatch is dealt (mismatch=True), as the read-back of what ngspice \
         simulated separates it from the stress so: its models' own draws it can't"
    );

    // Gradient tightens Op & Dc tolerances + capture after Op, restores default vntol.
    let grad_low = lowered(
        &gf_pair,
        &grad_sim,
        &[
            Analysis::Op,
            Analysis::Ac {
                start_hz: 1e3,
                stop_hz: 1e6,
                points_per_decade: 20,
            },
            Analysis::Dc {
                source: "control".to_string(),
                start: 0.0,
                stop: 1.8,
                step: 0.1,
            },
            Analysis::Tran {
                step_s: 1e-9,
                stop_s: 1e-8,
                max_step_s: None,
                read_from_s: None,
                method: IntegrationMethod::Trapezoidal,
                solver: MatrixSolver::Klu,
            },
        ],
        &[],
        &[],
        None,
        false,
        Some(&gf),
        Some(readback::Source::Shown),
        None,
        &mut cache,
    )
    .unwrap();
    let tight = "option reltol=1e-9\noption vntol=1e-12\n";
    let restored = "option vntol=1e-6\n";
    assert!(grad_low.request.deck.contains(&format!(
        "{tight}op\n{restored}write {OUTPUT_PLACEHOLDER}/0_0.raw all\n"
    )));
    assert!(
        grad_low
            .request
            .deck
            .contains(&format!("{tight}dc Vcontrol 0.0 1.8 0.1\n{restored}write "))
    );
    assert_eq!(grad_low.request.deck.matches("vntol").count(), 4);
    assert_eq!(grad_low.mosfets, 2);
    assert_eq!(grad_low.fingers, 0);
    assert_eq!(grad_low.read_back, "show");
    assert_eq!(refused_by_kernel(&grad_low.request), None);

    // Dealt MC compilation through `compile_simulation` with `sample = 2` in chunk `[1, 2]`:
    // checks `Compiled.seed == 2`, `stress_<s|sn>.show` outputs, `alterparam ledare_sign=-1`,
    // drives, and `cell_devices` with Noise.
    let mut gf_small_chunk = gf.clone();
    gf_small_chunk.simulation.monte_carlo_session = 2;
    let cond = Condition {
        corner: "tt".to_string(),
        passive_corner: "tt".to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample: 2,
        mismatch: true,
        process: false,
        values: vec![],
        gradient: None,
        estimated: vec![],
        session_seeds: vec![],
        mismatch_mask: None,
        wiring_ablation: None,
    };
    let sim_plan = Simulation {
        analyses: vec![Analysis::Op],
        probes: vec![],
        saves: Vec::new(),
        meters: Vec::new(),
        readings: Vec::new(),
        unsaved_nets: Vec::new(),
        drives: vec![Drive {
            source: "control".to_string(),
            value: SourceValue {
                dc: 1.25,
                ..Default::default()
            },
        }],
        device_currents: false,
        broken: None,
    };
    let compiled = compile_simulation(
        &gf_pair,
        &cond,
        &sim_plan,
        &gf_small_chunk,
        Some(readback::Source::Shown),
        None,
        &mut cache,
    )
    .unwrap();
    assert_eq!(compiled.seed, 2);
    assert!(compiled.mismatch_models);
    assert_eq!(compiled.read_back, "show");
    assert_eq!(compiled.mosfets, 2);
    assert_eq!(compiled.fingers, 0);
    assert_eq!(compiled.commands, vec!["option reltol=1e-6\nop"]);
    assert_eq!(compiled.plot_prefixes, vec!["operating point"]);
    assert!(compiled.request.deck.contains(".param ledare_sign=1\n"));
    assert!(compiled.request.deck.contains("alter Vcontrol dc = 1.25\n"));
    assert!(
        compiled
            .request
            .deck
            .contains("alterparam ledare_sign=-1\nmc_source\n")
    );
    let output_names: Vec<&str> = compiled
        .request
        .outputs
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(
        output_names,
        vec![
            "1_0.raw",
            "2_0.raw",
            "1_op.raw",
            "1_devices.show",
            "2_op.raw",
            "2_devices.show",
            "stress_1.show",
            "stress_1n.show",
            "stress_2.show",
            "stress_2n.show",
        ]
    );
    assert_eq!(compiled.digest, request_digest(&compiled.request));
    assert!(compiled.request.deck.contains(MODELS_PLACEHOLDER));
    assert_eq!(refused_by_kernel(&compiled.request), None);

    // Noise compilation with real GF180MCU cell_devices succeeds.
    let gf_cd = load_cd("GF180MCUD_CELL_DEVICES");
    let noise_plan = Simulation {
        analyses: vec![Analysis::Noise {
            output: "drain".to_string(),
            source: "control".to_string(),
            start_hz: 1e3,
            stop_hz: 1e6,
            points_per_decade: 5,
        }],
        probes: vec![],
        saves: Vec::new(),
        meters: Vec::new(),
        readings: Vec::new(),
        unsaved_nets: Vec::new(),
        drives: vec![Drive {
            source: "control".to_string(),
            value: SourceValue {
                dc: 1.0,
                ac_magnitude: 1.0,
                ..Default::default()
            },
        }],
        device_currents: false,
        broken: None,
    };
    let noise_compiled = compile_simulation(
        &gf_pair,
        &Condition {
            sample: 0,
            mismatch: false,
            ..cond.clone()
        },
        &noise_plan,
        &gf_small_chunk,
        Some(readback::Source::Shown),
        Some(&gf_cd),
        &mut cache,
    )
    .unwrap();
    assert!(noise_compiled.request.deck.contains("onoise_total.m.xm1."));
    assert_eq!(refused_by_kernel(&noise_compiled.request), None);

    // Non-testbench and empty-analyses refusals (exact full strings).
    let mfg_fix = extract_fixture(&compile::Fixture {
        testbench: MessageField::some(Package {
            top: "mfg".to_string(),
            modules: vec![Module {
                name: "mfg".to_string(),
                kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                body: Some(module::Body::Netlist(Box::default())),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        lowered(
            &mfg_fix,
            &default_sim(),
            &[Analysis::Op],
            &[],
            &[],
            None,
            false,
            None,
            None,
            None,
            &mut cache,
        )
        .unwrap_err(),
        "mfg is not a testbench"
    );
    assert_eq!(
        lowered(
            &rc_fixture(),
            &default_sim(),
            &[],
            &[],
            &[],
            None,
            false,
            None,
            None,
            None,
            &mut cache,
        )
        .unwrap_err(),
        "a simulation needs at least one analysis"
    );
    // Sanity check `structure` zeros DC without canonicalizing.
    let structured = structure(&source_fixture(1.5, 2e-3).testbench).unwrap();
    assert!(structured.top.starts_with("sources_"));
    assert_ne!(structured.top, "sources_abcdef012345");
    // Suppress unused import warning on Place in case only used via proto above.
    let _ = Place::from_proto;
}

#[test]
fn session_request_digest_matches_python_kernel_digest_vector() {
    // Independent golden vector computed by Python `ledare.sim.kernel.digest`:
    // SessionRequest(
    //   deck="* test\n.end\n",
    //   spiceinit=["set ngbehavior=hsa"],
    //   outputs=[
    //     Output(name="0_0.raw", plot_prefix="operating point"),
    //     Output(name="0_devices.show", text=True),
    //   ],
    // )
    let req = SessionRequest {
        deck: "* test\n.end\n".to_string(),
        spiceinit: vec!["set ngbehavior=hsa".to_string()],
        outputs: vec![
            Output {
                name: "0_0.raw".to_string(),
                plot_prefix: "operating point".to_string(),
                text: false,
                ..Default::default()
            },
            Output {
                name: "0_devices.show".to_string(),
                plot_prefix: String::new(),
                text: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let bytes = req.encode_to_vec();
    // Deterministic protobuf encoding:
    // field 1 (deck): 0a 0c "* test\n.end\n"
    // field 2 (spiceinit): 12 12 "set ngbehavior=hsa"
    // field 3 (output 0): 1a 1a (0a 07 "0_0.raw" 12 0f "operating point")
    // field 3 (output 1): 1a 12 (0a 0e "0_devices.show" 18 01)
    let mut expected = Vec::new();
    expected.extend_from_slice(&[0x0a, 12]);
    expected.extend_from_slice(b"* test\n.end\n");
    expected.extend_from_slice(&[0x12, 18]);
    expected.extend_from_slice(b"set ngbehavior=hsa");
    expected.extend_from_slice(&[0x1a, 26, 0x0a, 7]);
    expected.extend_from_slice(b"0_0.raw");
    expected.extend_from_slice(&[0x12, 15]);
    expected.extend_from_slice(b"operating point");
    expected.extend_from_slice(&[0x1a, 18, 0x0a, 14]);
    expected.extend_from_slice(b"0_devices.show");
    expected.extend_from_slice(&[0x18, 0x01]);
    assert_eq!(bytes, expected);
    assert_eq!(
        request_digest(&req),
        "bd16e75b6761735f9066669cc38275012b7c573b385aac1312f41deee1d40850"
    );
}

/// Replaces `ledare/sim/compile/compare_test.py::test_stress_dedup_distinguishes_positive_and_negative_zero_scale`
/// (line 874): compiling two identical GF180MCU extracted fixtures with `+0.0`
/// and `-0.0` `stress_scale` produces two distinct `SessionRequest`s (distinct
/// decks, distinct digests, and distinct `Stressed.scales` sign bits).
#[test]
fn compiled_requests_distinguish_positive_and_negative_zero_stress_scale() {
    let gf = load_pdk("GF180MCUD_PDK");
    let cell = gf
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class")
        .nmos
        .cell
        .clone();
    let spice =
        format!(".subckt dut a y\nX0 y a a a {cell} w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n.ends\n");
    let make_fixture = |scale: f64| {
        let dut = Module {
            name: "dut".to_string(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: vec![
                Port {
                    name: "a".to_string(),
                    direction: EnumValue::Known(port::Direction::INPUT),
                    role: EnumValue::Known(port::Role::SIGNAL),
                    ..Default::default()
                },
                Port {
                    name: "y".to_string(),
                    direction: EnumValue::Known(port::Direction::OUTPUT),
                    role: EnumValue::Known(port::Role::SIGNAL),
                    ..Default::default()
                },
            ],
            body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
                &spice.clone(),
            )))),
            ..Default::default()
        };
        let tb = Module {
            name: "tb_000000000000".to_string(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            ports: vec![ground_port("gnd")],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["gnd".to_string(), "out".to_string()],
                devices: vec![vsource("VIN", "out", "gnd", 1.0, 0.0, 0.0)],
                instances: vec![Instance {
                    name: "DUT".to_string(),
                    module: "dut".to_string(),
                    connections: vec![
                        Connection {
                            port: "a".to_string(),
                            net: "gnd".to_string(),
                            ..Default::default()
                        },
                        Connection {
                            port: "y".to_string(),
                            net: "out".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        extract_fixture(&compile::Fixture {
            testbench: MessageField::some(Package {
                top: "tb_000000000000".to_string(),
                modules: vec![dut, tb],
                ..Default::default()
            }),
            annotated: vec![compile::Annotated {
                module: "dut".to_string(),
                stress_scale: Some(scale),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("extract fixture")
    };

    let cond = Condition {
        corner: "tt".to_string(),
        passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample: 0,
        mismatch: false,
        process: false,
        gradient: None,
        estimated: Vec::new(),
        values: Vec::new(),
        session_seeds: Vec::new(),
        mismatch_mask: None,
        wiring_ablation: None,
    };
    let sim = Simulation {
        analyses: vec![Analysis::Op],
        probes: Vec::new(),
        saves: Vec::new(),
        meters: Vec::new(),
        readings: Vec::new(),
        unsaved_nets: Vec::new(),
        drives: Vec::new(),
        device_currents: false,
        broken: None,
    };
    let mut cache = SpiceCache::new();
    let pos = compile_simulation(
        &make_fixture(0.0),
        &cond,
        &sim,
        &gf,
        Some(readback::Source::Shown),
        None,
        &mut cache,
    )
    .expect("compile +0.0");
    let neg = compile_simulation(
        &make_fixture(-0.0),
        &cond,
        &sim,
        &gf,
        Some(readback::Source::Shown),
        None,
        &mut cache,
    )
    .expect("compile -0.0");

    assert_ne!(pos.request, neg.request);
    assert_ne!(pos.digest, neg.digest);
    assert!(pos.request.deck.contains("ledare_stress=0.0\n"));
    assert!(!pos.request.deck.contains("ledare_stress=-0.0"));
    assert!(neg.request.deck.contains("ledare_stress=-0.0\n"));
    assert!(!neg.request.deck.contains("ledare_stress=0.0"));
    assert_eq!(
        pos.request
            .deck
            .replace("ledare_stress=0.0", "ledare_stress=-0.0"),
        neg.request.deck
    );
    assert_eq!(
        pos.stressed,
        vec![crate::stress::Stressed {
            module: "dut".to_string(),
            instances: 1,
            scaled: 1,
            scales: vec![0.0],
        }]
    );
    assert_eq!(pos.stressed[0].scales[0].to_bits(), 0.0_f64.to_bits());
    assert_eq!(
        neg.stressed,
        vec![crate::stress::Stressed {
            module: "dut".to_string(),
            instances: 1,
            scaled: 1,
            scales: vec![-0.0],
        }]
    );
    assert_eq!(neg.stressed[0].scales[0].to_bits(), (-0.0_f64).to_bits());
}

/// A simulation that saves its devices' currents: its deck is the plain one
/// that `channels.py`'s `channel_deck` edited, the option the line before the
/// one control section, and all else the same; one whose analyses share a
/// session is refused (replaces channels_test.py's
/// `test_a_channels_deck_saves_each_devices_currents`, of which the deck
/// compiler writes the option itself, and holds `ChannelSimulation.lowered`'s
/// refusal).
#[test]
fn device_currents_save_the_option_before_the_control_section_and_share_no_session() {
    let mut cache = SpiceCache::new();
    let tran = [Analysis::Tran {
        step_s: 1e-9,
        stop_s: 2e-9,
        max_step_s: None,
        read_from_s: None,
        method: IntegrationMethod::Trapezoidal,
        solver: MatrixSolver::Klu,
    }];
    let plain = lowered(
        &rc_fixture(),
        &default_sim(),
        &tran,
        &[],
        &[],
        None,
        false,
        None,
        None,
        None,
        &mut cache,
    )
    .unwrap();
    let saving = lowered(
        &rc_fixture(),
        &default_sim(),
        &tran,
        &[],
        &[],
        None,
        true,
        None,
        None,
        None,
        &mut cache,
    )
    .unwrap();
    assert_eq!(plain.request.deck.matches("\n.control\n").count(), 1);
    assert!(!plain.request.deck.contains("savecurrents"));
    let mut edited = plain.clone();
    edited.request.deck = plain
        .request
        .deck
        .replace("\n.control\n", "\n.options savecurrents_bsim4\n.control\n");
    assert_eq!(saving, edited);
    assert_eq!(saving.shared, 0);
    assert_ne!(
        request_digest(&saving.request),
        request_digest(&plain.request)
    );

    for shared in [
        vec![Analysis::Op],
        vec![
            Analysis::Op,
            Analysis::Ac {
                start_hz: 1.0,
                stop_hz: 10.0,
                points_per_decade: 20,
            },
        ],
    ] {
        assert!(shares(&shared));
        assert_eq!(
            lowered(
                &rc_fixture(),
                &default_sim(),
                &shared,
                &[],
                &[],
                None,
                true,
                None,
                None,
                None,
                &mut cache,
            )
            .unwrap_err(),
            "a channels' simulation shares no session"
        );
    }
}

/// A condition's own session seeds, as the symmetry calibration's planner
/// resolves its chunks of 32: the deck runs each, in their order, and writes
/// each one's results, whatever the PDK's session (holds what
/// operating_point_test.py's `test_respects_unbatched_and_larger_pdk_sessions`
/// sizes, through the condition's message).
#[test]
fn a_conditions_own_session_seeds_are_the_decks() {
    let gf = load_pdk("GF180MCUD_PDK");
    assert_eq!(gf.simulation.monte_carlo_session, 8);
    let given: Vec<u32> = (33..=64).collect();
    let condition = Condition {
        corner: "tt".to_string(),
        passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample: 34,
        mismatch: false,
        process: true,
        values: Vec::new(),
        gradient: None,
        estimated: Vec::new(),
        session_seeds: given.clone(),
        mismatch_mask: None,
        wiring_ablation: None,
    };
    let tran = [Analysis::Tran {
        step_s: 1e-9,
        stop_s: 2e-9,
        max_step_s: None,
        read_from_s: None,
        method: IntegrationMethod::Trapezoidal,
        solver: MatrixSolver::Klu,
    }];
    let mut cache = SpiceCache::new();
    let mut seeds_of = |condition: &Condition| -> (Vec<String>, Vec<String>) {
        let low = lowered(
            &rc_fixture(),
            &condition.simulator_config(&gf).unwrap(),
            &tran,
            &[],
            &[],
            None,
            false,
            None,
            None,
            None,
            &mut cache,
        )
        .unwrap();
        let set = low
            .request
            .deck
            .lines()
            .filter(|line| line.starts_with("setseed "))
            .map(str::to_string)
            .collect();
        let raw = low
            .request
            .outputs
            .iter()
            .map(|output| output.name.clone())
            .filter(|name| name.ends_with("_0.raw"))
            .collect();
        (set, raw)
    };
    let expected = |seeds: &[u32]| -> (Vec<String>, Vec<String>) {
        (
            seeds.iter().map(|seed| format!("setseed {seed}")).collect(),
            seeds.iter().map(|seed| format!("{seed}_0.raw")).collect(),
        )
    };
    assert_eq!(seeds_of(&condition), expected(&given));
    // Unset, the PDK's session of 8 that holds sample 34.
    let pdk_session = Condition {
        session_seeds: Vec::new(),
        ..condition.clone()
    };
    assert_eq!(
        seeds_of(&pdk_session),
        expected(&(33..=40).collect::<Vec<u32>>())
    );
}

#[test]
fn every_compiled_deck_disables_optran_before_first_analysis() {
    let mut cache = SpiceCache::new();
    let fix = rc_fixture();
    let gf = load_pdk("GF180MCUD_PDK");
    let cases: Vec<(&str, SimulatorConfig, Vec<Analysis>)> = vec![
        ("op", default_sim(), vec![Analysis::Op]),
        (
            "dc",
            default_sim(),
            vec![Analysis::Dc {
                source: "VIN".to_string(),
                start: 0.0,
                stop: 1.0,
                step: 0.5,
            }],
        ),
        (
            "ac",
            default_sim(),
            vec![Analysis::Ac {
                start_hz: 1.0,
                stop_hz: 1e6,
                points_per_decade: 10,
            }],
        ),
        (
            "tran",
            default_sim(),
            vec![Analysis::Tran {
                step_s: 1e-6,
                stop_s: 1e-5,
                max_step_s: None,
                read_from_s: None,
                method: IntegrationMethod::Trapezoidal,
                solver: MatrixSolver::Klu,
            }],
        ),
        (
            "noise",
            default_sim(),
            vec![Analysis::Noise {
                output: "out".to_string(),
                source: "VIN".to_string(),
                start_hz: 1.0,
                stop_hz: 1e6,
                points_per_decade: 10,
            }],
        ),
        (
            "monte_carlo",
            Condition {
                corner: "tt".to_string(),
                passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
                temperature_c: 27.0,
                supply_scale: 1.0,
                supply_class: "core".to_string(),
                sample: 1,
                mismatch: true,
                process: false,
                values: Vec::new(),
                gradient: None,
                estimated: Vec::new(),
                session_seeds: vec![1, 2],
                mismatch_mask: None,
                wiring_ablation: None,
            }
            .simulator_config(&gf)
            .unwrap(),
            vec![Analysis::Op],
        ),
    ];
    for (name, sim, analyses) in &cases {
        let low = lowered(
            &fix,
            sim,
            analyses,
            &[],
            &[],
            None,
            false,
            None,
            None,
            None,
            &mut cache,
        )
        .unwrap();
        let control: Vec<&str> = low
            .request
            .deck
            .split_once(".control\n")
            .unwrap()
            .1
            .split_once("\n.endc")
            .unwrap()
            .0
            .lines()
            .collect();
        let optran_idx = control
            .iter()
            .position(|&l| l == OPTRAN_OFF)
            .unwrap_or_else(|| panic!("{name}: missing {OPTRAN_OFF}"));
        let first_analysis_idx = control
            .iter()
            .position(|&l| {
                l == "op"
                    || l.starts_with("op ")
                    || l.starts_with("dc ")
                    || l.starts_with("ac ")
                    || l.starts_with("tran ")
                    || l.starts_with("noise ")
            })
            .unwrap_or_else(|| panic!("{name}: missing analysis command"));
        assert!(
            optran_idx < first_analysis_idx,
            "{name}: optran at {optran_idx}, first analysis at {first_analysis_idx}"
        );
    }
}

/// What the kernel refuses of `request` before ngspice runs: a command that
/// the deck compiler doesn't write (ledare/toolbox/ngspice/solver/commands.rs).
fn refused_by_kernel(request: &SessionRequest) -> Option<String> {
    solver_kernel::commands::refused(&request.deck, &request.spiceinit)
}

/// The kernel runs each deck that the compiler writes, and refuses a request
/// of any command that it doesn't, so that each form of the compiler's
/// commands is one that the kernel allows: each analysis alone and all of
/// them in one deck, of no PDK and of one with its startup line, a Monte
/// Carlo seed's, and a switch's, which writes its plots plainly. The
/// gradient's, the read-back's and a drive's are held in
/// `gradient_tolerances_and_readback_stress_on_both_pdks`.
#[test]
fn every_compiled_deck_is_one_that_the_kernel_runs() {
    let mut cache = SpiceCache::new();
    let fix = rc_fixture();
    let gf = load_pdk("GF180MCUD_PDK");
    let gf_devices = load_cd("GF180MCUD_CELL_DEVICES");
    let tran = |method, solver, max_step_s, read_from_s| Analysis::Tran {
        step_s: 1e-6,
        stop_s: 1e-5,
        max_step_s,
        read_from_s,
        method,
        solver,
    };
    let analyses = vec![
        Analysis::Op,
        Analysis::Dc {
            source: "VIN".to_string(),
            start: 0.0,
            stop: 1.0,
            step: 0.5,
        },
        Analysis::Ac {
            start_hz: 1.0,
            stop_hz: 1e6,
            points_per_decade: 10,
        },
        tran(
            IntegrationMethod::Trapezoidal,
            MatrixSolver::Klu,
            None,
            None,
        ),
        tran(
            IntegrationMethod::Gear,
            MatrixSolver::Sparse,
            Some(1e-7),
            Some(2e-6),
        ),
        Analysis::Noise {
            output: "out".to_string(),
            source: "VIN".to_string(),
            start_hz: 1.0,
            stop_hz: 1e6,
            points_per_decade: 10,
        },
    ];
    let seeded = Condition {
        corner: "tt".to_string(),
        passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample: 1,
        mismatch: true,
        process: false,
        values: Vec::new(),
        gradient: None,
        estimated: Vec::new(),
        session_seeds: vec![1, 2],
        mismatch_mask: None,
        wiring_ablation: None,
    }
    .simulator_config(&gf)
    .unwrap();
    let mut cases: Vec<(String, SimulatorConfig, Vec<Analysis>, Option<&Process>)> = analyses
        .iter()
        .map(|analysis| {
            (
                format!("{analysis:?}"),
                default_sim(),
                vec![analysis.clone()],
                None,
            )
        })
        .collect();
    cases.push(("all".to_string(), default_sim(), analyses.clone(), None));
    cases.push((
        "all on gf180mcuD".to_string(),
        default_sim(),
        analyses,
        Some(&gf),
    ));
    cases.push(("monte carlo".to_string(), seeded, vec![Analysis::Op], None));
    for (name, sim, analyses, pdk) in &cases {
        // A PDK whose subcircuits take the stress's scale reads it back, and
        // its noise analysis lists its cells' devices.
        let read_back = pdk.map(|_| readback::Source::Shown);
        let devices = pdk.map(|_| &gf_devices);
        let low = lowered(
            &fix,
            sim,
            analyses,
            &[],
            &[],
            None,
            false,
            *pdk,
            read_back,
            devices,
            &mut cache,
        )
        .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(refused_by_kernel(&low.request), None, "{name}");
    }
    // A deck that holds a switch, which writes each plot between `set
    // plainwrite` and `unset plainwrite`: each analysis's, a noise
    // analysis's totals and the capture's operating point.
    let switch = lowered(
        &switched(),
        &default_sim(),
        &[
            Analysis::Op,
            Analysis::Noise {
                output: "out".to_string(),
                source: "VIN".to_string(),
                start_hz: 1.0,
                stop_hz: 10.0,
                points_per_decade: 1,
            },
        ],
        &[],
        &[],
        None,
        false,
        None,
        None,
        None,
        &mut cache,
    )
    .unwrap();
    assert_eq!(switch.request.deck.matches("\nset plainwrite\n").count(), 4);
    assert_eq!(
        switch.request.deck.matches("\nunset plainwrite\n").count(),
        4
    );
    assert_eq!(refused_by_kernel(&switch.request), None);
    // The save of no vector, of a fixture whose every net is its ground, and
    // saves of many, over more than one line.
    let many: Vec<String> = (0..2 * SAVED_PER_LINE)
        .map(|n| format!("v(n{n})"))
        .collect();
    for line in [analysis_saves(&[]), analysis_saves(&many), saves(&many)].concat() {
        assert!(deck_words::is_control_line(&line), "{line:?}");
    }
}

#[test]
fn a_decks_least_reltol_is_its_tightest_analysiss_and_a_gradients_of_op_and_dc() {
    use crate::deck::least_reltol;
    let op = Analysis::Op;
    let dc = Analysis::Dc {
        source: "VIN".into(),
        start: 0.0,
        stop: 1.0,
        step: 0.5,
    };
    let ac = Analysis::Ac {
        start_hz: 1.0,
        stop_hz: 10.0,
        points_per_decade: 1,
    };
    let tran = Analysis::Tran {
        step_s: 1e-9,
        stop_s: 1e-6,
        max_step_s: None,
        read_from_s: None,
        method: IntegrationMethod::Trapezoidal,
        solver: MatrixSolver::Klu,
    };
    let noise = Analysis::Noise {
        output: "out".into(),
        source: "VIN".into(),
        start_hz: 1.0,
        stop_hz: 10.0,
        points_per_decade: 1,
    };
    for (analyses, gradient, reltol) in [
        (vec![op.clone()], false, 1e-6),
        (vec![dc.clone()], false, 1e-6),
        (vec![op.clone()], true, 1e-9),
        (vec![dc.clone()], true, 1e-9),
        (vec![ac.clone()], false, 1e-3),
        (vec![tran.clone()], false, 1e-3),
        (vec![noise.clone()], false, 1e-3),
        // A gradient tightens the static analyses alone, and the operating
        // point kept after them.
        (vec![ac.clone()], true, 1e-3),
        (vec![tran.clone(), noise.clone()], true, 1e-3),
        (vec![tran.clone(), op.clone()], false, 1e-6),
        (vec![ac.clone(), dc.clone()], true, 1e-9),
    ] {
        assert_eq!(
            least_reltol(&analyses, gradient),
            reltol,
            "{analyses:?} {gradient}"
        );
    }
}

/// The RC fixture with a switch from its output to ground, which its input
/// controls.
fn switched() -> ExtractedFixture {
    let mut fixture = rc_fixture();
    let module = &mut fixture.testbench.modules[0];
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        unreachable!()
    };
    netlist.devices.push(Device {
        name: "S1".to_string(),
        kind: Some(device::Kind::Switch(Box::new(Switch {
            a: "out".to_string(),
            b: "gnd".to_string(),
            cp: "in".to_string(),
            cn: "gnd".to_string(),
            on: 1e3,
            off: 1e12,
            threshold: 0.5,
            width: 0.1,
            ..Default::default()
        }))),
        ..Default::default()
    });
    fixture
}

/// A deck that holds a switch writes each plot with ngspice's `plainwrite`
/// set, and unsets it after, so that a plot of one vector is written without
/// a copy named `all`: an analysis's, a noise analysis's totals and the
/// operating point's capture; a deck of no switch writes as it did (deck.rs,
/// `plotted`).
#[test]
fn a_switchs_deck_writes_its_plots_plainly() {
    let noise = Analysis::Noise {
        output: "out".into(),
        source: "VIN".into(),
        start_hz: 1.0,
        stop_hz: 10.0,
        points_per_decade: 1,
    };
    let writes = |fixture: &ExtractedFixture| -> Vec<String> {
        let mut stressed = Vec::new();
        let emitted = emit_deck(
            fixture,
            &default_sim(),
            &[Analysis::Op, noise.clone()],
            &[],
            &[],
            None,
            false,
            "/out",
            ".",
            None,
            None,
            None,
            &mut stressed,
            &mut SpiceCache::new(),
        )
        .unwrap();
        emitted
            .text
            .lines()
            .filter(|line| line.contains("plainwrite") || line.starts_with("write "))
            .map(str::to_string)
            .collect()
    };
    let plain = |write: &str| ["set plainwrite", write, "unset plainwrite"].map(String::from);
    assert_eq!(
        writes(&switched()),
        [
            &plain("write /out/0_0.raw all")[..],
            &plain("write /out/0_1.raw all")[..],
            &plain("write /out/0_1_noise.raw all")[..],
            &plain("write $ledare_point all")[..],
            &["write $ledare_point no_operating_point".to_string()][..],
        ]
        .concat()
    );
    assert_eq!(
        writes(&rc_fixture()),
        [
            "write /out/0_0.raw all",
            "write /out/0_1.raw all",
            "write /out/0_1_noise.raw all",
            "write $ledare_point all",
            "write $ledare_point no_operating_point",
        ]
    );
}

/// The deck compilation refuses a net that ngspice's `save` reads as a
/// keyword, `all` in any case among them, as `save v(all)` saves every
/// vector of the circuit, a switch's control's node among them, which the
/// batch converter can't map (spice_writer.rs, `saved_nets`).
#[test]
fn a_deck_refuses_a_net_that_ngspices_save_reads_as_a_keyword() {
    let named = |net: &str| {
        let mut fixture = switched();
        let Some(module::Body::Netlist(netlist)) = &mut fixture.testbench.modules[0].body else {
            unreachable!()
        };
        netlist.nets.push(net.to_string());
        netlist.devices.push(resistor("R2", "out", net, 1e3));
        fixture
    };
    let emit = |fixture: &ExtractedFixture| {
        let mut stressed = Vec::new();
        emit_deck(
            fixture,
            &default_sim(),
            &[Analysis::Op],
            &[],
            &[],
            None,
            false,
            "/out",
            ".",
            None,
            None,
            None,
            &mut stressed,
            &mut SpiceCache::new(),
        )
    };
    for net in ["all", "ALL", "allv", "alli", "nosub", "NoInternals"] {
        let refusal = emit(&named(net)).unwrap_err();
        assert!(
            refusal.starts_with(&format!(
                "testbench: net '{net}': ngspice can't save a net of that name"
            )),
            "{refusal}"
        );
    }
    emit(&named("ally")).unwrap();
}

/// The names of a testbench of the circuit's names ([`named_fixture`]).
#[derive(Clone, Debug)]
struct Named {
    /// The nets that the source drives and the resistor's other end.
    driven: String,
    output: String,
    /// The source, the resistor and the capacitor.
    source: String,
    resistor: String,
    capacitor: String,
    /// The instance of a module of two resistors in series, the net between
    /// them, and the resistors.
    instance: String,
    inner: String,
    inner_resistors: [String; 2],
}

/// A testbench of `named`'s names: its source driving its net `driven`
/// from ground, its resistor from there to its net `output`, its capacitor
/// from that to ground, and an instance of a module whose two resistors in
/// series hold its own net `inner` between its ports, which connect to
/// `driven` and `output`.
fn named_fixture(named: &Named) -> ExtractedFixture {
    let connection = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    let [first, second] = &named.inner_resistors;
    let fixture = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "testbench".to_string(),
            modules: vec![
                Module {
                    name: "testbench".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: vec![ground_port("gnd")],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec![
                            "gnd".to_string(),
                            named.driven.clone(),
                            named.output.clone(),
                        ],
                        devices: vec![
                            capacitor(&named.capacitor, &named.output, "gnd", 1e-6),
                            resistor(&named.resistor, &named.driven, &named.output, 1e3),
                            vsource(&named.source, &named.driven, "gnd", 1.0, 1.0, 0.0),
                        ],
                        instances: vec![Instance {
                            name: named.instance.clone(),
                            module: "stage".to_string(),
                            connections: vec![
                                connection("a", &named.driven),
                                connection("y", &named.output),
                            ],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Module {
                    name: "stage".to_string(),
                    kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                    ports: vec![
                        port_io("a", port::Direction::INPUT),
                        port_io("y", port::Direction::OUTPUT),
                    ],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["a".to_string(), "y".to_string(), named.inner.clone()],
                        devices: vec![
                            resistor(first, "a", &named.inner, 1e3),
                            resistor(second, &named.inner, "y", 1e3),
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    extract_fixture(&fixture).unwrap()
}

/// The deck of `named`'s testbench ([`named_fixture`]) of an operating
/// point, a sweep of its source and a noise analysis of its output, with a
/// probe of its instance's own net, as the compiler writes it.
fn named_deck(named: &Named, cache: &mut SpiceCache) -> SessionRequest {
    let analyses = [
        Analysis::Op,
        Analysis::Dc {
            source: named.source.clone(),
            start: 0.0,
            stop: 1.0,
            step: 0.5,
        },
        Analysis::Noise {
            output: named.output.clone(),
            source: named.source.clone(),
            start_hz: 1.0,
            stop_hz: 1e6,
            points_per_decade: 10,
        },
    ];
    let probe = format!("{}/{}", named.instance, named.inner);
    lowered(
        &named_fixture(named),
        &default_sim(),
        &analyses,
        &[probe],
        &[],
        None,
        false,
        None,
        None,
        None,
        cache,
    )
    .unwrap_or_else(|error| panic!("{named:?}: {error}"))
    .request
}

/// The RC testbench's names, but where `named` gives its own.
fn rc_named() -> Named {
    Named {
        driven: "in".to_string(),
        output: "out".to_string(),
        source: "VIN".to_string(),
        resistor: "R1".to_string(),
        capacitor: "C1".to_string(),
        instance: "DUT".to_string(),
        inner: "mid".to_string(),
        inner_resistors: ["R1".to_string(), "R2".to_string()],
    }
}

/// A bus's net, `signal[3]`, which the circuit's names take
/// (ledare/circuit/names.rs, `is_net_name`), is saved, `v(signal[3])`, and a
/// noise analysis's output, `noise v(signal[3]) ...`, in a deck that the
/// kernel runs; so is an instance's own net of a bus's, by the capture and a
/// probe, `v(xdut.mid[0])`.
#[test]
fn a_bus_net_is_saved_and_a_noise_analysiss_output_in_a_deck_that_the_kernel_runs() {
    let mut cache = SpiceCache::new();
    let named = Named {
        output: "signal[3]".to_string(),
        inner: "mid[0]".to_string(),
        ..rc_named()
    };
    let request = named_deck(&named, &mut cache);
    let lines: Vec<&str> = request.deck.lines().collect();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("save v(in) v(signal[3]) i(VVIN) v(xDUT.mid[0])")),
        "{}",
        request.deck
    );
    assert!(lines.contains(&"noise v(signal[3]) VVIN dec 10 1.0 1000000.0 1"));
    assert!(lines.contains(&"save v(xDUT.mid[0])"), "{}", request.deck);
    assert_eq!(refused_by_kernel(&request), None);
}

/// An instance's own net named `all` is saved by its path, `v(xDUT.all)`,
/// which ngspice's `save` reads as a node's, by the capture and a probe, in
/// a deck that the kernel runs; only a top-level net of that name is refused
/// (spice_writer.rs, `saved_nets`).
#[test]
fn an_instances_own_net_named_all_is_saved_by_its_path() {
    let mut cache = SpiceCache::new();
    for inner in ["all", "ALL", "nosub"] {
        let named = Named {
            inner: inner.to_string(),
            ..rc_named()
        };
        let request = named_deck(&named, &mut cache);
        let lines: Vec<&str> = request.deck.lines().collect();
        let saved = format!("v(xDUT.{inner})");
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("save v(in) v(out) i(VVIN) ")
                    && line.split(' ').any(|word| word == saved)),
            "{}",
            request.deck
        );
        assert!(
            lines.contains(&format!("save {saved}").as_str()),
            "{}",
            request.deck
        );
        assert_eq!(refused_by_kernel(&request), None);
    }
}

/// A PDK's model file whose path holds a space is included by its quoted
/// path, `.include "@LEDARE_MODELS@/.../model notes.inc"`, in a deck that
/// the kernel runs; one outside the model root, by `..` or as an absolute
/// path, or not on one line, the compiler refuses, naming it, as the kernel
/// would refuse the deck (`deck_words::is_model_path`).
#[test]
fn a_model_file_with_a_space_in_its_path_is_included_and_one_outside_the_root_refused() {
    let mut cache = SpiceCache::new();
    let gf = load_pdk("GF180MCUD_PDK");
    let compiled = |pdk: &Process, cache: &mut SpiceCache| {
        lowered(
            &rc_fixture(),
            &default_sim(),
            &[Analysis::Op],
            &[],
            &[],
            None,
            false,
            Some(pdk),
            Some(readback::Source::Shown),
            None,
            cache,
        )
    };
    let mut spaced = gf.clone();
    let path = "gf180mcuD/libs.tech/ngspice/model notes.inc";
    spaced.simulation.includes.push(path.to_string());
    let request = compiled(&spaced, &mut cache).unwrap().request;
    assert!(
        request
            .deck
            .lines()
            .any(|line| line == format!(".include \"{MODELS_PLACEHOLDER}/{path}\"")),
        "{}",
        request.deck
    );
    assert_eq!(refused_by_kernel(&request), None);
    for path in [
        "../escape.inc",
        "gf180mcuD/../../escape.inc",
        "/etc/escape.inc",
        "gf180mcuD/a\"b.inc",
        "gf180mcuD/a\nb.inc",
    ] {
        let mut outside = gf.clone();
        outside.simulation.includes.push(path.to_string());
        assert_eq!(
            compiled(&outside, &mut cache).unwrap_err(),
            format!(
                "gf180mcuD's model file {} isn't a path under its root that a deck includes: \
                 relative, of no `..`, and of no `\"` nor a control character",
                ledare_literals::quoted(path)
            ),
            "{path:?}"
        );
    }
}

/// Draws of names of the circuit's forms (ledare/circuit/names.rs) by a
/// fixed generator (xorshift64*), so that each run draws the same.
struct Draws(u64);

impl Draws {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn pick(&mut self, from: &[u8]) -> char {
        from[(self.next() % from.len() as u64) as usize] as char
    }

    /// A name of a first character of `[A-Za-z_]` and up to 8 of `rest`.
    fn name(&mut self, rest: &[u8]) -> String {
        const FIRST: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_";
        let length = (self.next() % 9) as usize;
        let first = self.pick(FIRST);
        std::iter::once(first)
            .chain((0..length).map(|_| self.pick(rest)))
            .collect()
    }

    /// `count` names of `rest`, none of `taken`'s nor of another's in any
    /// case, as ngspice reads names regardless of case, nor ngspice's ground
    /// or its temperature's.
    fn names<const N: usize>(&mut self, rest: &[u8], taken: &[&str]) -> [String; N] {
        let mut found: Vec<String> = Vec::new();
        while found.len() < N {
            let name = self.name(rest);
            let lower = name.to_ascii_lowercase();
            let clash = |other: &str| other.eq_ignore_ascii_case(&lower);
            if !["gnd", "temper"].contains(&lower.as_str())
                && !taken.iter().any(|other| clash(other))
                && !found.iter().any(|other| clash(other))
            {
                found.push(name);
            }
        }
        found.try_into().unwrap()
    }
}

/// Every deck of names that the circuit takes, drawn at random, is one that
/// the kernel runs: nets of letters, digits, `_`, dots and brackets
/// (`is_net_name`), saved, swept through, probed inside an instance and a
/// noise analysis's output; and devices' and instances' names
/// (`is_name`), saved as sources' currents, swept, and named by their
/// noise totals. The kernel's words are the compiler's (`deck_words`), of
/// the circuit's names, so no such deck is refused.
#[test]
fn every_deck_of_names_that_the_circuit_takes_is_one_that_the_kernel_runs() {
    const NAME: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_";
    const NET: &[u8] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_..[[]]..[[]]";
    let mut cache = SpiceCache::new();
    let mut draws = Draws(0x5EED_1EDA_2E00_0001);
    let mut nets = String::new();
    for _ in 0..64 {
        let [driven, output] = draws.names::<2>(NET, &[]);
        let [inner] = draws.names::<1>(NET, &["a", "y"]);
        let [source, resistor, capacitor] = draws.names::<3>(NAME, &[]);
        let [instance] = draws.names::<1>(NAME, &[]);
        let inner_resistors = draws.names::<2>(NAME, &[]);
        let named = Named {
            driven,
            output,
            source,
            resistor,
            capacitor,
            instance,
            inner,
            inner_resistors,
        };
        for net in [&named.driven, &named.output, &named.inner] {
            assert!(circuit::names::is_net_name(net), "{net:?}");
            nets.push_str(net);
        }
        for name in [&named.source, &named.resistor, &named.instance] {
            assert!(circuit::names::is_name(name), "{name:?}");
        }
        let request = named_deck(&named, &mut cache);
        assert_eq!(refused_by_kernel(&request), None, "{named:?}");
    }
    // The draws hold each kind of a net's characters.
    for kind in [
        char::is_ascii_uppercase,
        char::is_ascii_lowercase,
        char::is_ascii_digit,
        |c: &char| *c == '_',
        |c: &char| *c == '.',
        |c: &char| *c == '[',
        |c: &char| *c == ']',
    ] {
        assert!(nets.chars().any(|c| kind(&c)), "{nets}");
    }
}

/// A testbench whose source, switch and own net are two instances deep,
/// `DUT.CORE`: its source `VIN` drives the net `signal` of `CORE` through
/// a resistor to its net `mid` and a switch to ground, `CORE`'s `signal`
/// is `DUT`'s and the testbench's; and a source of the testbench's own,
/// `VREF`, drives its net `ref` through a resistor to ground.
fn nested_fixture() -> ExtractedFixture {
    let connection = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    let instance = |name: &str, module: &str| Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: vec![connection("signal", "signal"), connection("vss", "vss")],
        ..Default::default()
    };
    let ports = || {
        vec![
            port_io("signal", port::Direction::OUTPUT),
            port_io("vss", port::Direction::INOUT),
        ]
    };
    let switch = Device {
        name: "S1".to_string(),
        kind: Some(device::Kind::Switch(Box::new(Switch {
            a: "mid".to_string(),
            b: "vss".to_string(),
            cp: "signal".to_string(),
            cn: "vss".to_string(),
            on: 1e3,
            off: 1e12,
            threshold: 0.5,
            width: 0.1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let fixture = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "testbench".to_string(),
            modules: vec![
                Module {
                    name: "testbench".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: vec![ground_port("gnd")],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["gnd".to_string(), "signal".to_string(), "ref".to_string()],
                        devices: vec![
                            resistor("RL", "signal", "gnd", 1e3),
                            vsource("VREF", "ref", "gnd", 1.0, 1.0, 0.0),
                            resistor("RREF", "ref", "gnd", 1e3),
                        ],
                        instances: vec![Instance {
                            connections: vec![
                                connection("signal", "signal"),
                                connection("vss", "gnd"),
                            ],
                            ..instance("DUT", "outer")
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Module {
                    name: "outer".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: ports(),
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["signal".to_string(), "vss".to_string()],
                        instances: vec![instance("CORE", "core")],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Module {
                    name: "core".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: ports(),
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["signal".to_string(), "vss".to_string(), "mid".to_string()],
                        devices: vec![
                            vsource("VIN", "signal", "vss", 1.0, 0.0, 0.0),
                            resistor("RM", "signal", "mid", 1e3),
                            switch,
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    extract_fixture(&fixture).unwrap()
}

/// A look's saves (proposals/done/looks.md, step 9) are saved after the probes
/// on the analyses' save line, each as a probe is and only where no vector
/// before it saves its node: a save of a node gives the deck of a probe of
/// it, a save of a node that a probe saves gives the deck of the probe
/// alone, and a deck of no saves is the deck that it was, whose save line
/// alone a save changes.
#[test]
fn a_looks_saves_follow_the_probes_on_the_save_line() {
    let mut cache = SpiceCache::new();
    let fixture = nested_fixture();
    let mut deck = |probes: &[&str], saves: &[&str]| {
        let owned =
            |paths: &[&str]| -> Vec<String> { paths.iter().map(|path| path.to_string()).collect() };
        lowered(
            &fixture,
            &default_sim(),
            &[Analysis::Op],
            &owned(probes),
            &owned(saves),
            None,
            false,
            None,
            None,
            None,
            &mut cache,
        )
        .unwrap()
        .request
        .deck
    };
    let plain = deck(&[], &[]);
    let probed = deck(&["DUT/CORE/mid"], &[]);
    assert_eq!(deck(&[], &["DUT/CORE/mid"]), probed);
    assert_eq!(deck(&["DUT/CORE/mid"], &["DUT/CORE/mid"]), probed);
    let changed: Vec<(&str, &str)> = plain
        .lines()
        .zip(probed.lines())
        .filter(|(before, after)| before != after)
        .collect();
    assert_eq!(plain.lines().count(), probed.lines().count());
    for (before, after) in &changed {
        assert!(before.starts_with("save "), "{before}");
        assert_eq!(after.strip_prefix(*before), Some(" v(xDUT.xCORE.mid)"));
    }
    assert!(!changed.is_empty());
}

/// A simulation's readings (proposals/done/names_and_terminals.md, step 5) are
/// resolved on the fixture before layout to the nets that their terminals
/// and pins are on, through each port to the net that it joins: `RM`'s `b`
/// on CORE's own `mid`, its `a` on CORE's port `signal`, the testbench's,
/// and the switch's `b` on `vss`, the testbench's ground, which reads 0 V.
/// The deck saves a node inside an instance among a look's saves, as a save
/// of its net is saved, and a net of the testbench's own, which every deck
/// saves, and the ground, not again: a deck of no readings is the deck that
/// it was.
#[test]
fn a_readings_nodes_are_saved_among_a_looks_saves() {
    let mut cache = SpiceCache::new();
    let fixture = nested_fixture();
    let paths: Vec<String> = ["DUT/CORE/RM.b", "DUT/CORE/RM.a", "DUT/CORE/S1.b"]
        .map(String::from)
        .to_vec();
    let found = crate::readings::resolved(&fixture, &paths, None).unwrap();
    // Each term's occurrence aside, which reading_test holds.
    let unplaced: Vec<sim_compile_reading::Reading> = (found.iter().cloned())
        .map(|mut reading| {
            for term in &mut reading.terms {
                term.occurrence = None;
            }
            reading
        })
        .collect();
    let one = |node: Option<sim_compile_reading::Node>| sim_compile_reading::Reading {
        terms: vec![sim_compile_reading::Term {
            node,
            weight: 1.0,
            occurrence: None,
        }],
        mean: String::new(),
    };
    let node = |inside: &[&str], name: &str| {
        Some(sim_compile_reading::Node {
            inside: inside.iter().map(|part| part.to_string()).collect(),
            node: name.to_string(),
        })
    };
    assert_eq!(
        unplaced,
        vec![
            one(node(&["DUT", "CORE"], "mid")),
            one(node(&[], "signal")),
            one(None),
        ]
    );
    let saving = crate::readings::saving(&[], &found);
    assert_eq!(saving, ["DUT/CORE/mid"]);
    let mut deck = |saves: &[String]| {
        lowered(
            &fixture,
            &default_sim(),
            &[Analysis::Op],
            &[],
            saves,
            None,
            false,
            None,
            None,
            None,
            &mut cache,
        )
        .unwrap()
        .request
        .deck
    };
    assert_eq!(deck(&saving), deck(&["DUT/CORE/mid".to_string()]));
    assert_eq!(deck(&crate::readings::saving(&[], &found[1..])), deck(&[]));
}

/// Each name that a deck gives a source, a device or a node inside
/// instances is one that the kernel runs: a sweep of a source two instances
/// deep by its flat name without its letter, `dc V.xdut.xcore.vvin ...`, in
/// any case in which the fixture gives it, as ngspice folds a name's; a
/// probe of a net there, `v(xDUT.xCORE.mid)`, which the capture saves too;
/// and the noise totals of the devices there, of a switch's control's card
/// among them, `onoise_total_r.xdut.xcore.rs1#control`. A source inside
/// instances is named nowhere else: the compiler refuses one as a noise
/// analysis's source or a drive's, naming it, as it saves the currents of
/// the testbench's own sources alone.
#[test]
fn a_nested_source_device_and_node_are_named_as_the_kernel_runs_them() {
    let mut cache = SpiceCache::new();
    let fixture = nested_fixture();
    let nested = ".xdut.xcore.vvin";
    let analyses = [
        Analysis::Op,
        Analysis::Dc {
            source: nested.to_string(),
            start: 0.0,
            stop: 1.0,
            step: 0.5,
        },
        Analysis::Noise {
            output: "ref".to_string(),
            source: "VREF".to_string(),
            start_hz: 1.0,
            stop_hz: 1e6,
            points_per_decade: 10,
        },
    ];
    let request = lowered(
        &fixture,
        &default_sim(),
        &analyses,
        &["DUT/CORE/mid".to_string()],
        &[],
        None,
        false,
        None,
        None,
        None,
        &mut cache,
    )
    .unwrap()
    .request;
    let lines: Vec<&str> = request.deck.lines().collect();
    assert!(
        lines.contains(&"dc V.xdut.xcore.vvin 0.0 1.0 0.5"),
        "{}",
        request.deck
    );
    let saved = |vector: &str| {
        lines
            .iter()
            .any(|line| line.starts_with("save ") && line.split(' ').any(|word| word == vector))
    };
    for vector in [
        "v(xDUT.xCORE.mid)",
        "i(VVREF)",
        "onoise_total_r.xdut.xcore.rrm",
        "onoise_total_r.xdut.xcore.rs1#control",
    ] {
        assert!(saved(vector), "{vector}: {}", request.deck);
    }
    assert!(!saved("i(VVIN)"), "{}", request.deck);
    assert!(
        lines.contains(&"save v(xDUT.xCORE.mid)"),
        "{}",
        request.deck
    );
    assert_eq!(refused_by_kernel(&request), None);

    // The same source in upper and mixed case, which ngspice finds as it
    // folds a name's case, written as the fixture gives it, as main writes
    // it, and run.
    for name in [".XDUT.XCORE.VVIN", ".xDut.xCore.vVin"] {
        let sweep = Analysis::Dc {
            source: name.to_string(),
            start: 0.0,
            stop: 1.0,
            step: 0.5,
        };
        let request = lowered(
            &fixture,
            &default_sim(),
            &[Analysis::Op, sweep],
            &[],
            &[],
            None,
            false,
            None,
            None,
            None,
            &mut cache,
        )
        .unwrap()
        .request;
        let line = format!("dc V{name} 0.0 1.0 0.5");
        assert!(
            request.deck.lines().any(|found| found == line),
            "{}",
            request.deck
        );
        assert_eq!(refused_by_kernel(&request), None, "{name}");
    }

    // A source inside instances as a noise analysis's source, or a drive's.
    let noise = Analysis::Noise {
        output: "ref".to_string(),
        source: nested.to_string(),
        start_hz: 1.0,
        stop_hz: 1e6,
        points_per_decade: 10,
    };
    assert_eq!(
        lowered(
            &fixture,
            &default_sim(),
            &[noise],
            &[],
            &[],
            None,
            false,
            None,
            None,
            None,
            &mut cache
        )
        .unwrap_err(),
        format!(
            "noise source {} is not a top-level device of testbench; use the exact schematic \
             source name",
            ledare_literals::quoted(nested)
        )
    );
    let top = fixture
        .testbench
        .modules
        .iter()
        .find(|module| module.name == "testbench")
        .unwrap();
    assert_eq!(
        crate::deck::source_commands(top, &[(nested.to_string(), 1.0)]).unwrap_err(),
        format!(
            "source {} is not a top-level device of testbench; use the exact schematic source \
             name",
            ledare_literals::quoted(nested)
        )
    );
}

/// A testbench of a block, `amp`, whose MOSFET M1, a gf180mcuD core NMOS,
/// has its gate on the block's port `inp`, which VIN drives at 1 V AC, and
/// its drain on `out`, loaded by RL to the supply.
fn amplified(gf: &Process) -> compile::Fixture {
    let core_nmos = gf
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .unwrap()
        .nmos
        .cell
        .clone();
    let connection = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    let block = Module {
        name: "amp_000000000000".to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_io("inp", port::Direction::INPUT),
            port_io("out", port::Direction::OUTPUT),
            port_io("vss", port::Direction::INOUT),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["inp", "out", "vss"].map(String::from).to_vec(),
            devices: vec![Device {
                name: "M1".to_string(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    d: "out".to_string(),
                    g: "inp".to_string(),
                    s: "vss".to_string(),
                    b: "vss".to_string(),
                    cell: core_nmos,
                    finger_width_nm: 1000,
                    length_nm: 500,
                    fingers: 1,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let bench = Module {
        name: "bench_000000000000".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![ground_port("gnd")],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["gnd", "inp", "out", "vdd"].map(String::from).to_vec(),
            devices: vec![
                resistor("RL", "out", "vdd", 10e3),
                vsource("VDD", "vdd", "gnd", 3.3, 0.0, 0.0),
                vsource("VIN", "inp", "gnd", 1.0, 1.0, 0.0),
            ],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: "amp_000000000000".to_string(),
                connections: vec![
                    connection("inp", "inp"),
                    connection("out", "out"),
                    connection("vss", "gnd"),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    compile::Fixture {
        testbench: MessageField::some(Package {
            top: bench.name.clone(),
            modules: vec![block, bench],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A simulation of both a reading and a meter that the fixture refuses
/// reports the meter's refusal, as `compile_stage` does (batch_tests.rs,
/// `a_meters_refusal_is_reported_before_a_readings`).
#[test]
fn a_meters_refusal_is_reported_before_a_readings() {
    let gf = load_pdk("GF180MCUD_PDK");
    let devices = load_cd("GF180MCUD_CELL_DEVICES");
    let fixture = extract_fixture(&amplified(&gf)).unwrap();
    let simulation = Simulation {
        analyses: vec![Analysis::Op],
        probes: Vec::new(),
        saves: Vec::new(),
        meters: vec!["DUT/M9.d".to_string()],
        readings: vec!["DUT/M8.g".to_string()],
        unsaved_nets: Vec::new(),
        drives: Vec::new(),
        device_currents: false,
        broken: None,
    };
    let condition = Condition {
        corner: "tt".to_string(),
        passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample: 0,
        mismatch: false,
        process: false,
        values: Vec::new(),
        gradient: None,
        estimated: Vec::new(),
        session_seeds: Vec::new(),
        mismatch_mask: None,
        wiring_ablation: None,
    };
    let refused = compile_simulation(
        &fixture,
        &condition,
        &simulation,
        &gf,
        None,
        Some(&devices),
        &mut SpiceCache::new(),
    )
    .unwrap_err();
    assert!(
        refused.contains("M9") && !refused.contains("M8"),
        "{refused}"
    );
}

/// A simulation that meters anything under a threshold gradient is refused
/// by `compile_simulation`, naming the meter and the gradient (meters.rs,
/// `gradient_refused`), as `compile_stage` refuses it: here a drain's meter,
/// under a gradient of the PMOS threshold, which shifts no NMOS, and of a
/// block that places none of its fingers, so whatever the gradient shifts.
#[test]
fn a_meter_under_a_threshold_gradient_is_refused() {
    let gf = load_pdk("GF180MCUD_PDK");
    let devices = load_cd("GF180MCUD_CELL_DEVICES");
    let fixture = extract_fixture(&amplified(&gf)).unwrap();
    let simulation = Simulation {
        analyses: vec![Analysis::Op],
        probes: Vec::new(),
        saves: Vec::new(),
        meters: vec!["DUT/M1.d".to_string()],
        readings: Vec::new(),
        unsaved_nets: Vec::new(),
        drives: Vec::new(),
        device_currents: false,
        broken: None,
    };
    let condition = Condition {
        corner: "tt".to_string(),
        passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample: 0,
        mismatch: false,
        process: false,
        values: Vec::new(),
        gradient: Some(
            Gradient::new(Parameter::Threshold, Polarity::Pmos, 1.0, 0.0, 10.0).unwrap(),
        ),
        estimated: Vec::new(),
        session_seeds: Vec::new(),
        mismatch_mask: None,
        wiring_ablation: None,
    };
    let refused = compile_simulation(
        &fixture,
        &condition,
        &simulation,
        &gf,
        Some(readback::Source::Shown),
        Some(&devices),
        &mut SpiceCache::new(),
    )
    .unwrap_err();
    assert!(
        refused.starts_with(
            "a look meters 'DUT/M1.d' in a simulation under the condition's PMOS threshold \
             gradient 10 V/m along (1, 0)"
        ),
        "{refused}"
    );
}

/// A simulation that breaks a loop runs its AC analysis twice in its deck,
/// each run's probe's AC magnitudes set before it, of each seed, its second
/// run's plot after its first's among its outputs, and VIN's AC value
/// zeroed; and the kernel runs it, of a nominal condition and of a Monte
/// Carlo sample's session.
#[test]
fn a_breaks_deck_runs_its_ac_analysis_twice_and_the_kernel_runs_it() {
    let gf = load_pdk("GF180MCUD_PDK");
    let devices = load_cd("GF180MCUD_CELL_DEVICES");
    let fixture = extract_fixture(&amplified(&gf)).unwrap();
    let simulation = Simulation {
        analyses: vec![Analysis::Ac {
            start_hz: 1.0,
            stop_hz: 1e6,
            points_per_decade: 10,
        }],
        probes: Vec::new(),
        saves: Vec::new(),
        meters: Vec::new(),
        readings: Vec::new(),
        unsaved_nets: Vec::new(),
        drives: Vec::new(),
        device_currents: false,
        broken: Some("DUT/M1.g".to_string()),
    };
    let nominal = Condition {
        corner: "tt".to_string(),
        passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample: 0,
        mismatch: false,
        process: false,
        values: Vec::new(),
        gradient: None,
        estimated: Vec::new(),
        session_seeds: Vec::new(),
        mismatch_mask: None,
        wiring_ablation: None,
    };
    let sampled = Condition {
        sample: 1,
        mismatch: true,
        session_seeds: vec![1, 2],
        ..nominal.clone()
    };
    let mut cache = SpiceCache::new();
    for (condition, seeds) in [(nominal, vec![0]), (sampled, vec![1, 2])] {
        let compiled = compile_simulation(
            &fixture,
            &condition,
            &simulation,
            &gf,
            Some(readback::Source::Shown),
            Some(&devices),
            &mut cache,
        )
        .unwrap();
        let deck = &compiled.request.deck;
        assert_eq!(refused_by_kernel(&compiled.request), None);
        let lines: Vec<&str> = deck.lines().collect();
        for seed in &seeds {
            let series = format!("write {OUTPUT_PLACEHOLDER}/{seed}_0.raw all");
            let shunt = format!("write {OUTPUT_PLACEHOLDER}/{seed}_0_shunt.raw all");
            let at = |line: &str| {
                lines
                    .iter()
                    .position(|found| *found == line)
                    .unwrap_or_else(|| panic!("{line}\n{deck}"))
            };
            let (series_at, shunt_at) = (at(&series), at(&shunt));
            assert!(series_at < shunt_at);
            assert_eq!(
                lines[series_at - 5..series_at],
                [
                    "destroy all",
                    "alter Vbroken_series acmag = 1.0",
                    "alter Ibroken_shunt acmag = 0.0",
                    "option reltol=1e-3",
                    "ac dec 10 1.0 1000000.0",
                ]
            );
            assert_eq!(
                lines[shunt_at - 5..shunt_at],
                [
                    "destroy all",
                    "alter Vbroken_series acmag = 0.0",
                    "alter Ibroken_shunt acmag = 1.0",
                    "option reltol=1e-3",
                    "ac dec 10 1.0 1000000.0",
                ]
            );
        }
        let plots: Vec<&str> = compiled
            .request
            .outputs
            .iter()
            .filter(|output| output.plot_prefix == "ac analysis")
            .map(|output| output.name.as_str())
            .collect();
        let expected: Vec<String> = seeds
            .iter()
            .flat_map(|seed| [format!("{seed}_0.raw"), format!("{seed}_0_shunt.raw")])
            .collect();
        assert_eq!(plots, expected);
        let vin: Vec<&&str> = lines
            .iter()
            .filter(|line| line.starts_with("VVIN "))
            .collect();
        assert!(vin.len() == 1 && !vin[0].contains(" AC "), "{vin:?}");
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("Vbroken_series M1_g inp "))
        );
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("Ibroken_shunt 0 M1_g "))
        );
    }
}

/// A testbench of `pdk`'s whose block under test holds a MOSFET `M1` of two
/// fingers and two units and two instances, `X1` and `X2`, of a child that
/// holds `M3`, its gate on the block's net `mid`.
fn monte_carlo_block(pdk: &str) -> ExtractedFixture {
    let (cell, supply) = match pdk {
        "sky130A" => ("sky130_fd_pr__nfet_01v8", 1.8),
        _ => ("nfet_03v3", 3.3),
    };
    let mosfet = |name: &str, d: &str, g: &str, s: &str, fingers: i32, multiplier: i32| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            polarity: EnumValue::Known(circuit_rust_proto::ledare::Polarity::NMOS),
            device_class: "core".to_string(),
            cell: cell.to_string(),
            finger_width_nm: 1000,
            length_nm: 500,
            fingers,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let connection = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    let child = |name: &str| Instance {
        name: name.to_string(),
        module: "leaf".to_string(),
        connections: vec![
            connection("a", "mid"),
            connection("vdd", "vdd"),
            connection("vss", "vss"),
        ],
        ..Default::default()
    };
    let ports = |names: &[&str]| -> Vec<Port> {
        names
            .iter()
            .map(|name| port_io(name, port::Direction::INOUT))
            .collect()
    };
    let fixture = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "testbench".to_string(),
            modules: vec![
                Module {
                    name: "testbench".to_string(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ports: vec![ground_port("gnd")],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["gnd".to_string(), "inp".to_string(), "vdd".to_string()],
                        devices: vec![
                            vsource("VDD", "vdd", "gnd", supply, 0.0, 0.0),
                            vsource("VIN", "inp", "gnd", 0.5 * supply, 0.0, 0.0),
                        ],
                        instances: vec![Instance {
                            name: "DUT".to_string(),
                            module: "block".to_string(),
                            connections: vec![
                                connection("inp", "inp"),
                                connection("vdd", "vdd"),
                                connection("vss", "gnd"),
                            ],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Module {
                    name: "block".to_string(),
                    kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                    ports: ports(&["inp", "vdd", "vss"]),
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: ["inp", "mid", "vdd", "vss"].map(String::from).to_vec(),
                        devices: vec![
                            mosfet("M1", "mid", "inp", "vss", 2, 2),
                            resistor("R1", "vdd", "mid", 1e4),
                        ],
                        instances: vec![child("X1"), child("X2")],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Module {
                    name: "leaf".to_string(),
                    kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                    ports: ports(&["a", "vdd", "vss"]),
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: ["a", "out", "vdd", "vss"].map(String::from).to_vec(),
                        devices: vec![
                            mosfet("M3", "out", "a", "vss", 1, 1),
                            resistor("R3", "vdd", "out", 1e4),
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    extract_fixture(&fixture).unwrap()
}

/// A look's meters keep instances' and devices' names (proposals/done/looks.md,
/// step 15), so that a Monte Carlo sample of a metered deck deals the draws
/// that the check's deck deals, each unit by its identity: on each PDK, the
/// deck of a sample's session metered at M1's drain and body and at the gate
/// of X1's M3, whose module the meter copies apart from X2's, deals each
/// draw of the same units the same value at each seed as the deck of no
/// meters, and is another deck.
#[test]
fn a_metered_sample_deals_the_checks_draws() {
    for (pdk_name, env) in [("sky130A", "SKY130A_PDK"), ("gf180mcuD", "GF180MCUD_PDK")] {
        let pdk = load_pdk(env);
        let fixture = monte_carlo_block(pdk_name);
        let condition = Condition {
            corner: "tt".to_string(),
            passive_corner: "tt".to_string(),
            temperature_c: 27.0,
            supply_scale: 1.0,
            supply_class: "core".to_string(),
            sample: 3,
            mismatch: true,
            process: false,
            values: Vec::new(),
            gradient: None,
            estimated: Vec::new(),
            session_seeds: Vec::new(),
            mismatch_mask: None,
            wiring_ablation: None,
        };
        let sim = condition
            .simulator_config(&pdk)
            .expect("a sample's session");
        assert!(sim.mismatch_models, "{pdk_name}");
        let terminals: Vec<String> = ["DUT/M1.b", "DUT/M1.d", "DUT/X1/M3.g"]
            .map(String::from)
            .to_vec();
        let (metered, meters) = crate::meters::metered(&fixture, &terminals).expect("metered");
        let mut cache = SpiceCache::new();
        let emitted = |fixture: &ExtractedFixture,
                       meters: Option<&crate::meters::Meters>,
                       cache: &mut SpiceCache| {
            crate::deck::emit_metered_deck(
                fixture,
                &sim,
                &[Analysis::Op],
                (&[], &[], &[]),
                None,
                meters,
                false,
                OUTPUT_PLACEHOLDER,
                MODELS_PLACEHOLDER,
                Some(&pdk),
                Some(readback::Source::Shown),
                None,
                &mut Vec::new(),
                cache,
            )
            .expect("a deck")
        };
        let plain = emitted(&fixture, None, &mut cache);
        let with = emitted(&metered, Some(&meters), &mut cache);
        assert_ne!(plain.text, with.text, "{pdk_name}");
        let seeds = sim.seeds().expect("seeds");
        assert!(
            seeds.len() > 1 || pdk_name == "gf180mcuD",
            "{pdk_name}: {seeds:?}"
        );
        let dealt = |deck: &crate::deck::EmittedDeck| {
            let mut found: Vec<(Vec<String>, Vec<u64>)> = deck
                .dealer
                .as_ref()
                .expect("a dealer")
                .draws
                .iter()
                .map(|draw| {
                    (
                        draw.units.clone(),
                        seeds
                            .iter()
                            .map(|&seed| draw.value(seed).to_bits())
                            .collect(),
                    )
                })
                .collect();
            found.sort();
            found
        };
        let (plain_draws, metered_draws) = (dealt(&plain), dealt(&with));
        assert!(!plain_draws.is_empty(), "{pdk_name}");
        assert!(
            plain_draws
                .iter()
                .any(|(units, _)| units.iter().any(|unit| unit.starts_with("DUT/X1/M3"))),
            "{pdk_name}: {plain_draws:?}"
        );
        assert_eq!(metered_draws, plain_draws, "{pdk_name}");
    }
}

/// A sample of `monte_carlo_block` at seed 3 of its PDK's session, under
/// `mask`.
fn masked_sample(pdk: &Process, mask: Option<crate::mask::MismatchMask>) -> SimulatorConfig {
    Condition {
        corner: "tt".to_string(),
        passive_corner: "tt".to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample: 3,
        mismatch: true,
        process: false,
        values: Vec::new(),
        gradient: None,
        estimated: Vec::new(),
        session_seeds: Vec::new(),
        mismatch_mask: mask,
        wiring_ablation: None,
    }
    .simulator_config(pdk)
    .expect("a sample's session")
}

/// On each PDK, of a block whose M1 and two children's M3 vary: a mask that
/// selects every device writes the deck of no mask, to the byte; `none` and
/// `without` of every device that varies write one deck, of no draw, which
/// still sets the sign and reads the stress back in both of its passes where
/// the PDK reads it; and a mask's deck sets each draw that it deals at each
/// seed of the session to the value that the deck of no mask sets it to
/// (proposals/done/mismatch_budget.md, step 1).
#[test]
fn a_masked_samples_deck_deals_the_unmasked_decks_values_to_the_devices_that_it_selects() {
    use crate::mask::MismatchMask;
    for (pdk_name, env) in [("sky130A", "SKY130A_PDK"), ("gf180mcuD", "GF180MCUD_PDK")] {
        let pdk = load_pdk(env);
        let fixture = monte_carlo_block(pdk_name);
        let mut cache = SpiceCache::new();
        let mut deck = |mask: Option<MismatchMask>| {
            let sim = masked_sample(&pdk, mask);
            let lowered = lowered(
                &fixture,
                &sim,
                &[Analysis::Op],
                &[],
                &[],
                None,
                false,
                Some(&pdk),
                Some(readback::Source::Shown),
                None,
                &mut cache,
            );
            let emitted = crate::deck::emit_deck(
                &fixture,
                &sim,
                &[Analysis::Op],
                &[],
                &[],
                None,
                false,
                OUTPUT_PLACEHOLDER,
                MODELS_PLACEHOLDER,
                Some(&pdk),
                Some(readback::Source::Shown),
                None,
                &mut Vec::new(),
                &mut SpiceCache::new(),
            );
            (lowered, emitted, sim.seeds().expect("seeds"))
        };
        let (full, full_deck, seeds) = deck(None);
        let full = full.expect("no mask");
        let full_deck = full_deck.expect("no mask");
        let full_dealer = full_deck.dealer.as_ref().expect("a dealer");
        assert_eq!(full_dealer.draws.len() % 3, 0, "{pdk_name}");

        // Every device selected: the deck of no mask, byte for byte.
        for mask in [
            MismatchMask::without(["VDD"]).unwrap(),
            MismatchMask::only(["DUT"]).unwrap(),
            MismatchMask::only(["DUT/M1", "DUT/X1", "DUT/X2"]).unwrap(),
        ] {
            let (found, _, _) = deck(Some(mask.clone()));
            let found = found.expect("a mask of every device");
            assert_eq!(found.request, full.request, "{pdk_name} {mask:?}");
            assert_eq!(
                request_digest(&found.request),
                request_digest(&full.request)
            );
        }

        // No device: none, and without of every device that varies.
        let (none, none_deck, _) = deck(Some(MismatchMask::none()));
        let none = none.expect("none");
        let none_deck = none_deck.expect("none");
        assert!(
            none_deck
                .dealer
                .as_ref()
                .expect("a dealer")
                .draws
                .is_empty()
        );
        for mask in [
            MismatchMask::without(["DUT"]).unwrap(),
            MismatchMask::without(["DUT/M1", "DUT/X1/M3", "DUT/X2"]).unwrap(),
        ] {
            let (found, _, _) = deck(Some(mask.clone()));
            assert_eq!(
                found.expect("without every device").request,
                none.request,
                "{pdk_name} {mask:?}"
            );
        }
        assert!(!none.request.deck.contains("ledare_mm_"), "{pdk_name}");
        let sign = deck_words::alterparam_sign(false);
        let negated = deck_words::alterparam_sign(true);
        assert!(none.request.deck.contains(".param ledare_sign=1\n"));
        assert_eq!(
            none.request.deck.matches(&sign).count(),
            full.request.deck.matches(&sign).count(),
            "{pdk_name}"
        );
        // The read-back of the stress, in both of its passes, where the PDK
        // reads it back.
        assert_eq!(
            none.request.deck.matches(&negated).count(),
            full.request.deck.matches(&negated).count(),
            "{pdk_name}"
        );
        assert_eq!(none.read_back, full.read_back);
        if pdk_name == "gf180mcuD" {
            assert_eq!(none.request.deck.matches(&negated).count(), seeds.len());
        }
        assert_eq!(none.request.outputs, full.request.outputs, "{pdk_name}");

        // One child: its draws, each at each seed the value that the deck
        // of no mask sets.
        let (one, one_deck, _) = deck(Some(MismatchMask::only(["DUT/X1"]).unwrap()));
        let one = one.expect("one child");
        let one_dealer = one_deck.expect("one child").dealer.expect("a dealer");
        assert_eq!(one_dealer.draws.len(), full_dealer.draws.len() / 3);
        for draw in &one_dealer.draws {
            assert!(draw.units[0].starts_with("DUT/X1/M3#"), "{:?}", draw.units);
            let twin = full_dealer
                .draws
                .iter()
                .find(|found| found.units == draw.units)
                .expect("the unmasked draw");
            for &seed in &seeds {
                assert_eq!(draw.value(seed).to_bits(), twin.value(seed).to_bits());
                let line = deck_words::alterparam(&draw.parameter, draw.value(seed));
                let unmasked = deck_words::alterparam(&twin.parameter, twin.value(seed));
                assert!(one.request.deck.contains(&format!("{line}\n")), "{line}");
                assert!(full.request.deck.contains(&format!("{unmasked}\n")));
                assert_eq!(
                    line.split_once('=').map(|(_, value)| value),
                    unmasked.split_once('=').map(|(_, value)| value)
                );
            }
        }
        assert_ne!(one.request, full.request);
        assert_ne!(one.request, none.request);
    }
}

/// Every caller of the deck compiler is held to the mask's contract: a
/// mask of a simulation that is no sample of mismatch and `only` of no
/// device that varies are refused where the deck is written; a path that
/// names nothing of the caller's fixture is refused where a simulation is
/// compiled, on the fixture before a meter or a break edits it, so that a
/// source that a meter adds to the testbench is no path of a mask's.
#[test]
fn a_deck_refuses_a_mask_outside_its_contract() {
    use crate::mask::MismatchMask;
    let pdk = load_pdk("SKY130A_PDK");
    let fixture = monte_carlo_block("sky130A");
    let mut cache = SpiceCache::new();
    let mut refused = |sim: &SimulatorConfig| {
        lowered(
            &fixture,
            sim,
            &[Analysis::Op],
            &[],
            &[],
            None,
            false,
            Some(&pdk),
            None,
            None,
            &mut cache,
        )
        .unwrap_err()
    };
    let only = |paths: &[&str]| MismatchMask::only(paths.iter().copied()).expect("a mask");
    let without = |paths: &[&str]| MismatchMask::without(paths.iter().copied()).expect("a mask");
    let nominal = SimulatorConfig {
        mismatch_mask: Some(MismatchMask::none()),
        ..default_sim()
    };
    assert_eq!(
        refused(&nominal),
        "a mismatch mask is a Monte Carlo sample's, of mismatch on a PDK, and the simulation is \
         no such sample"
    );
    assert_eq!(
        refused(&SimulatorConfig {
            mismatch: false,
            ..masked_sample(&pdk, Some(MismatchMask::none()))
        }),
        refused(&nominal)
    );
    assert_eq!(
        refused(&masked_sample(&pdk, Some(only(&["DUT/R1"])))),
        "a mismatch mask's only, DUT/R1, selects no device of a cell that varies: a sample in \
         which no device draws is none"
    );

    // Compiled: each path is the caller's fixture's.
    let condition = |mask: MismatchMask| Condition {
        corner: "tt".to_string(),
        passive_corner: "tt".to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample: 3,
        mismatch: true,
        process: false,
        values: Vec::new(),
        gradient: None,
        estimated: Vec::new(),
        session_seeds: Vec::new(),
        mismatch_mask: Some(mask),
        wiring_ablation: None,
    };
    let simulation = |meters: &[&str]| Simulation {
        analyses: vec![Analysis::Op],
        probes: Vec::new(),
        saves: Vec::new(),
        meters: meters.iter().map(|m| (*m).to_string()).collect(),
        readings: Vec::new(),
        unsaved_nets: Vec::new(),
        drives: Vec::new(),
        device_currents: false,
        broken: None,
    };
    let compiled = |mask: MismatchMask, meters: &[&str]| {
        compile_simulation(
            &fixture,
            &condition(mask),
            &simulation(meters),
            &pdk,
            None,
            None,
            &mut SpiceCache::new(),
        )
    };
    assert_eq!(
        compiled(only(&["DUT/X3/M3"]), &[]).unwrap_err(),
        "a mismatch mask's path 'DUT/X3/M3' names no instance or device of the testbench: DUT \
         has none named X3"
    );
    // A device that doesn't vary is accepted beside one that does.
    compiled(only(&["DUT/M1", "DUT/R1", "VDD"]), &[]).expect("one that varies, two that don't");
    // A meter's source is the compiler's, metered or not.
    let terminals = ["DUT/M1.d".to_string()];
    let (_, meters) = crate::meters::metered(&fixture, &terminals).expect("metered");
    let source = (*meters.sources().first().expect("a meter's source")).to_string();
    assert!(source.starts_with("meter_"), "{source}");
    let named = format!(
        "a mismatch mask's path '{source}' names no instance or device of the testbench: the \
         testbench has none named {source}"
    );
    for meters in [&[][..], &["DUT/M1.d"]] {
        assert_eq!(
            compiled(without(&[source.as_str()]), meters).unwrap_err(),
            named,
            "{meters:?}"
        );
    }
    compiled(without(&["DUT/M1"]), &["DUT/M1.d"]).expect("a metered sample's mask");
}

#[test]
fn unsaved_nets_are_omitted_from_saves_and_refused_when_invalid() {
    let fixture = rc_fixture();
    let mut cache = SpiceCache::new();
    let all = crate::deck::saved_metered(&fixture.testbench, &[], &[], &[], None, None, &mut cache)
        .expect("saved vectors");
    assert!(all.contains(&"v(out)".to_string()), "{all:?}");
    assert!(all.contains(&"v(in)".to_string()), "{all:?}");

    let trimmed = crate::deck::saved_metered(
        &fixture.testbench,
        &[],
        &[],
        &["out".to_string()],
        None,
        None,
        &mut cache,
    )
    .expect("omitted out");
    assert!(!trimmed.contains(&"v(out)".to_string()), "{trimmed:?}");
    assert!(trimmed.contains(&"v(in)".to_string()), "{trimmed:?}");
    assert!(trimmed.contains(&"i(VVIN)".to_string()), "{trimmed:?}");

    // Refuses missing net, ground net, and duplicate net.
    assert!(
        crate::deck::saved_metered(
            &fixture.testbench,
            &[],
            &[],
            &["missing".to_string()],
            None,
            None,
            &mut cache,
        )
        .unwrap_err()
        .contains("has no net 'missing' to omit from saves")
    );
    assert!(
        crate::deck::saved_metered(
            &fixture.testbench,
            &[],
            &[],
            &["gnd".to_string()],
            None,
            None,
            &mut cache,
        )
        .unwrap_err()
        .contains("ground net 'gnd' is already unsaved")
    );
    assert!(
        crate::deck::saved_metered(
            &fixture.testbench,
            &[],
            &[],
            &["out".to_string(), "out".to_string()],
            None,
            None,
            &mut cache,
        )
        .unwrap_err()
        .contains("omits net 'out' from its saves twice")
    );

    // Refuses colliding with a top-level reading and with a look meter's added net.
    let gf = load_pdk("GF180MCUD_PDK");
    let devices = load_cd("GF180MCUD_CELL_DEVICES");
    let amp = extract_fixture(&amplified(&gf)).unwrap();
    let terminals = ["DUT/M1.d".to_string()];
    let (metered_amp, amp_meters) = crate::meters::metered(&amp, &terminals).expect("metered amp");
    let added_net = amp_meters.added.first().expect("meter added net").clone();
    assert!(
        crate::deck::saved_metered(
            &metered_amp.testbench,
            &[],
            &[],
            std::slice::from_ref(&added_net),
            Some(&amp_meters),
            None,
            &mut cache,
        )
        .unwrap_err()
        .contains("cannot omit meter net")
    );
    let cond = Condition {
        corner: "tt".to_string(),
        passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        supply_class: "core".to_string(),
        sample: 0,
        mismatch: false,
        process: false,
        values: Vec::new(),
        gradient: None,
        estimated: Vec::new(),
        session_seeds: Vec::new(),
        mismatch_mask: None,
        wiring_ablation: None,
    };
    let sim = Simulation {
        analyses: vec![Analysis::Op],
        probes: Vec::new(),
        saves: Vec::new(),
        meters: Vec::new(),
        readings: vec!["DUT/M1.g".to_string()],
        unsaved_nets: vec!["inp".to_string()],
        drives: Vec::new(),
        device_currents: false,
        broken: None,
    };
    let err = compile_simulation(
        &amp,
        &cond,
        &sim,
        &gf,
        None,
        Some(&devices),
        &mut SpiceCache::new(),
    )
    .unwrap_err();
    assert!(err.contains("unsaved_nets"), "{err}");
}
