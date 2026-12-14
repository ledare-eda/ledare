// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The loop gain at a break, end to end on the pinned ngspice: the deck that
//! the compile program writes of a break's probe (deck.rs, `runs`), its one
//! AC analysis run twice in one session, its probe's AC magnitudes set by
//! `alter` before each run, and Tian's combination of the two runs' plots
//! (ledare/sim/compile/broken.rs), held to the circuit's own nodal matrix:
//! the bilateral loop of the proposal's known answer
//! (proposals/done/loops_inside_blocks.md, "Holding the arithmetic to a known
//! answer"), whose reverse transmission is up to 1.25 of its forward one.
//! The loop is ideal elements, which no MOSFET's terminal breaks, so its
//! testbench holds the probe as `adapt::broken` leaves one, between its own
//! nets `bx` and `by`, and the deck is lowered of that probe.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{
    CurrentSource, Device, IdealCapacitor, IdealResistor, Module, Netlist, Package, Port,
    SourceValue, Vccs, VoltageSource, device, module, port,
};
use compile_rust_proto::ledare::sim::Fixture;
use sim_compile::adapt::{Analysis, Probe, SERIES_VOLTS, SimulatorConfig, extract_fixture};
use sim_compile::deck::{OUTPUT_PLACEHOLDER, lowered};
use sim_compile::spice_writer::SpiceCache;
use sim_compile_broken::{Complex, Parts, loop_gains};

fn rlocation(env_var: &str) -> PathBuf {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let loc = std::env::var(env_var).unwrap_or_else(|_| panic!("missing env var {env_var}"));
    runfiles::rlocation!(r, loc).unwrap_or_else(|| panic!("rlocation failed for {env_var}"))
}

/// The bilateral loop's elements, as broken_tests.rs gives them: between
/// bx, the device's side, by, the net's side, and an internal node n,
/// conductances and capacitances to ground, a capacitance across the break,
/// a forward path bx → n → by with a pole of its own at n, and a reverse
/// transconductance by → bx.
const GX: f64 = 1.0 / 10e3;
const CX: f64 = 1e-12;
const GY: f64 = 1.0 / 20e3;
const CY: f64 = 2e-12;
const CC: f64 = 0.5e-12;
const GN: f64 = 1.0 / 100e3;
const CN: f64 = 100e-12;
const GM1: f64 = 1e-3;
const GM2: f64 = 1e-4;
const G3: f64 = 50e-6;

/// The rest of the circuit's admittances at the break at `hz`, y11, y12,
/// y21 and y22 of bx and by, its nodal matrix with n eliminated.
fn two_port(hz: f64) -> [[Complex; 2]; 2] {
    let s = Complex::new(0.0, 2.0 * std::f64::consts::PI * hz);
    let g = Complex::real;
    let zero = g(0.0);
    let x_x = g(GX) + s * g(CX) + s * g(CC);
    let y_y = g(GY) + s * g(CY) + s * g(CC);
    let n_n = g(GN) + s * g(CN);
    let x_y = zero - s * g(CC) - g(G3);
    let y_x = zero - s * g(CC);
    // n's row and column: gm1 v(bx) leaves n, gm2 v(n) enters by.
    let n_x = g(GM1);
    let y_n = zero - g(GM2);
    [[x_x, x_y], [y_x - y_n * n_x / n_n, y_y]]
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

/// i(p → n) = `siemens` v(cp, cn).
fn vccs(name: &str, p: &str, n: &str, cp: &str, cn: &str, siemens: f64) -> Device {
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

/// The bilateral loop's testbench, its probe between bx and by as a break
/// leaves one: the series source from bx to by of [`SERIES_VOLTS`] AC and
/// the shunt source from ground into bx of none.
fn testbench() -> Package {
    let top = Module {
        name: "bilateral".to_string(),
        kind: EnumValue::from(module::Kind::TESTBENCH),
        ports: vec![Port {
            name: "gnd".to_string(),
            direction: EnumValue::from(port::Direction::INOUT),
            role: EnumValue::from(port::Role::GROUND),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["bx", "by", "gnd", "n"].map(str::to_string).to_vec(),
            devices: vec![
                capacitor("CC", "bx", "by", CC),
                capacitor("CN", "n", "gnd", CN),
                capacitor("CX", "bx", "gnd", CX),
                capacitor("CY", "by", "gnd", CY),
                vccs("G1", "n", "gnd", "bx", "gnd", GM1),
                vccs("G2", "gnd", "by", "n", "gnd", GM2),
                vccs("G3", "gnd", "bx", "by", "gnd", G3),
                resistor("RN", "n", "gnd", 1.0 / GN),
                resistor("RX", "bx", "gnd", 1.0 / GX),
                resistor("RY", "by", "gnd", 1.0 / GY),
                Device {
                    name: "broken_series".to_string(),
                    kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                        p: "bx".to_string(),
                        n: "by".to_string(),
                        value: MessageField::some(SourceValue {
                            ac_magnitude: SERIES_VOLTS,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "broken_shunt".to_string(),
                    kind: Some(device::Kind::CurrentSource(Box::new(CurrentSource {
                        p: "gnd".to_string(),
                        n: "bx".to_string(),
                        value: MessageField::some(SourceValue::default()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        modules: vec![top],
        top: "bilateral".to_string(),
        ..Default::default()
    }
}

fn nominal() -> SimulatorConfig {
    SimulatorConfig {
        corner: String::new(),
        passive_corner: String::new(),
        temperature_c: 27.0,
        params: Vec::new(),
        seed: 0,
        session_seeds: Vec::new(),
        gradient: None,
        mismatch: false,
        estimated: Vec::new(),
        mismatch_models: false,
        mismatch_mask: None,
    }
}

/// The vector `name` of the raw plot `file`, a complex one, as its parts.
fn complex(directory: &std::path::Path, file: &str, name: &str) -> (Parts, Vec<f64>) {
    let bytes = fs::read(directory.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let plots = raw_plot::read(&bytes).unwrap_or_else(|e| panic!("{file}: {e}"));
    let [plot] = plots.as_slice() else {
        panic!("{file} holds {} plots", plots.len());
    };
    let at = plot
        .index(name)
        .unwrap_or_else(|| panic!("{file} has no {name}: {:?}", plot.variables));
    let raw_plot::Vector::Complex(values) = plot.vector(at) else {
        panic!("{file}'s {name} isn't complex");
    };
    let raw_plot::Vector::Complex(sweep) = plot.vector(0) else {
        panic!("{file}'s sweep isn't complex");
    };
    (
        Parts {
            real: values.iter().map(|(re, _)| *re).collect(),
            imaginary: values.iter().map(|(_, im)| *im).collect(),
        },
        sweep.iter().map(|(re, _)| *re).collect(),
    )
}

#[test]
fn the_compiled_break_on_ngspice_gives_the_nodal_matrix_loop_gain() {
    let fixture = extract_fixture(&Fixture {
        testbench: MessageField::some(testbench()),
        ..Default::default()
    })
    .expect("the fixture");
    let probe = Probe {
        node: "bx".to_string(),
        net: "by".to_string(),
        series: "broken_series".to_string(),
        shunt: "broken_shunt".to_string(),
        added: Vec::new(),
    };
    let analysis = Analysis::Ac {
        start_hz: 1e3,
        stop_hz: 1e11,
        points_per_decade: 20,
    };
    let found = lowered(
        &fixture,
        &nominal(),
        &[analysis],
        &[],
        &[],
        Some(&probe),
        false,
        None,
        None,
        None,
        &mut SpiceCache::new(),
    )
    .expect("the deck");
    let deck = &found.request.deck;
    // Both runs, each its probe's AC magnitudes set first, in one deck, as
    // the kernel runs it: a control line of the deck's words alone.
    for line in [
        "alter Vbroken_series acmag = 1.0",
        "alter Ibroken_shunt acmag = 0.0",
        "write @LEDARE_OUTPUT@/0_0.raw all",
        "alter Vbroken_series acmag = 0.0",
        "alter Ibroken_shunt acmag = 1.0",
        "write @LEDARE_OUTPUT@/0_0_shunt.raw all",
    ] {
        assert!(deck.lines().any(|found| found == line), "{line}\n{deck}");
    }
    let control = deck
        .split_once(".control\n")
        .and_then(|(_, rest)| rest.split_once(".endc"))
        .expect("a control section")
        .0;
    for line in control.lines().filter(|line| !line.is_empty()) {
        assert!(deck_words::is_control_line(line), "{line}");
    }
    let names: Vec<&str> = found
        .request
        .outputs
        .iter()
        .map(|output| output.name.as_str())
        .collect();
    assert_eq!(names[..2], ["0_0.raw", "0_0_shunt.raw"]);

    let directory = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("broken_e2e");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("a directory");
    fs::write(
        directory.join("deck.cir"),
        deck.replace(OUTPUT_PLACEHOLDER, "."),
    )
    .expect("the deck written");
    let ran = Command::new(rlocation("NGSPICE_BIN"))
        .args(["-b", "deck.cir"])
        .current_dir(&directory)
        .output()
        .expect("ngspice runs");
    assert!(
        ran.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let (series_voltage, frequencies) = complex(&directory, "0_0.raw", "v(bx)");
    let (series_current, _) = complex(&directory, "0_0.raw", "i(vbroken_series)");
    let (shunt_voltage, shunt_frequencies) = complex(&directory, "0_0_shunt.raw", "v(bx)");
    let (shunt_current, _) = complex(&directory, "0_0_shunt.raw", "i(vbroken_series)");
    assert_eq!(frequencies, shunt_frequencies);
    assert_eq!(frequencies.len(), 161);
    let gains = loop_gains(
        &series_voltage,
        &series_current,
        &shunt_voltage,
        &shunt_current,
    )
    .expect("T");
    let mut worst = 0.0f64;
    for (at, &hz) in frequencies.iter().enumerate() {
        let y = two_port(hz);
        let expected = (y[0][1] + y[1][0]) / (y[0][0] + y[1][1]);
        let found = Complex::new(gains.real[at], gains.imaginary[at]);
        worst = worst.max((found - expected).abs() / expected.abs());
    }
    // 6.2e-15 measured on 2026-12-10, where the proposal's runs of two decks
    // gave 1.3e-14.
    assert!(worst < 1e-13, "largest relative difference {worst:e}");
}
