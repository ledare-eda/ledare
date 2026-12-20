// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Drive the CDAC's seven plates individually in its AC weighing fixture.
//! Each column of its admittance matrix is the complex current into each
//! plate when the column's plate is driven by 1 V and the rest are grounded.

use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::fs;
use std::path::Path;

use circuit_rust_proto::ledare::{Module, cards::card::Element, device, module};
use compile_rust_proto::ledare::sim::{Drive, analysis};
use rc_reduction::{Policy, ports::model, reduce};
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_solved_testing::{arguments, compiled_and_solved, directory, of, result};
use waveforms_read::{Values, Waveforms};

const PORTS: [&str; 7] = ["top", "b0", "b1", "b2", "b3", "b4", "bd"];
const N: usize = PORTS.len();
const GROUND: &str = "vss";

#[derive(Clone, Copy, Default)]
struct Admittance {
    re: f64,
    im: f64,
}

type Matrix = [[Admittance; N]; N];

impl Admittance {
    fn driving_ohms(self) -> f64 {
        self.re / (self.re * self.re + self.im * self.im)
    }
}

fn dut(stage: &mut StageSimulations) -> &mut Module {
    let package = stage.fixtures[0].testbench.get_or_insert_default();
    assert_eq!(package.modules.len(), 2);
    package
        .modules
        .iter_mut()
        .find(|m| m.name != package.top)
        .unwrap()
}

/// Keep the ordinary AC call, without the mismatch samples.
fn weighing(path: &Path) -> (StageSimulations, f64) {
    let mut stage: StageSimulations = build_decode::decode(&fs::read(path).unwrap()).unwrap();
    stage
        .simulations
        .retain(|call| call.invocation.starts_with("linearity/"));
    let [call] = stage.simulations.as_mut_slice() else {
        panic!("one linearity measurement");
    };
    assert_eq!(call.condition.sample, 0);
    assert!(call.estimates.is_empty() && call.condition.gradient.as_option().is_none());
    let fixture = stage.fixtures.swap_remove(call.fixture as usize);
    assert!(
        fixture.annotated.iter().all(|m| m.pins.is_empty()),
        "placed child pins require remapping their node weights"
    );
    let package = fixture.testbench.as_option().unwrap();
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .unwrap();
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("a testbench")
    };
    let [instance] = netlist.instances.as_slice() else {
        panic!("one DUT")
    };
    assert_eq!(instance.connections.len(), N + 1);
    let net = |port: &str| {
        instance
            .connections
            .iter()
            .find(|c| c.port == port)
            .unwrap()
            .net
            .as_str()
    };
    assert_eq!(netlist.devices.len(), N);
    let sources = PORTS.map(|port| {
        let name = format!("V{}", port.to_ascii_uppercase());
        let d = netlist.devices.iter().find(|d| d.name == name).unwrap();
        let Some(device::Kind::VoltageSource(v)) = &d.kind else {
            panic!("a plate source")
        };
        assert_eq!((v.p.as_str(), v.n.as_str()), (net(port), net(GROUND)));
        let mut drive = Drive {
            source: name,
            value: v.value.clone(),
            ..Default::default()
        };
        assert_eq!(drive.value.ac_phase_degrees, 0.0);
        drive.value.get_or_insert_default().ac_magnitude = 0.0;
        drive
    });
    stage.fixtures = vec![fixture];
    call.fixture = 0;
    let sim = call.simulation.get_or_insert_default();
    assert!(
        sim.probes.is_empty()
            && sim.readings.is_empty()
            && sim.drives.is_empty()
            && sim.meters.is_empty()
            && sim.saves.is_empty()
            && sim.broken.is_empty()
            && sim.kept.is_empty(),
        "only ordinary measurements at testbench ports"
    );
    assert_eq!(sim.analyses.len(), 1);
    let Some(analysis::Kind::Ac(ac)) = &sim.analyses[0].kind else {
        panic!("an AC analysis")
    };
    assert_eq!(ac.start, ac.stop);
    assert_eq!(ac.start.unit.as_deref(), Some("Hz"));
    let hz = ac.start.value.unwrap();
    stage.simulations = (0..N)
        .map(|j| {
            let mut drive = call.clone();
            drive.position = j as u32;
            let sim = drive.simulation.get_or_insert_default();
            sim.drives = sources.to_vec();
            sim.drives[j].value.get_or_insert_default().ac_magnitude = 1.0;
            drive
        })
        .collect();
    (stage, hz)
}

fn measure<const F: usize>(
    args: &BTreeMap<String, Vec<String>>,
    pdk: &str,
    stage: &StageSimulations,
    name: &str,
    frequencies: [f64; F],
) -> [Matrix; F] {
    let mut stage = stage.clone();
    for call in &mut stage.simulations {
        let sim = call.simulation.get_or_insert_default();
        let original = sim.analyses[0].clone();
        sim.analyses = frequencies
            .iter()
            .map(|&hz| {
                let mut point = original.clone();
                let Some(analysis::Kind::Ac(ac)) = &mut point.kind else {
                    panic!("an AC analysis")
                };
                ac.start.get_or_insert_default().value = Some(hz);
                ac.stop = ac.start.clone();
                point
            })
            .collect();
    }
    let root = directory(&format!("cdac_{pdk}_{name}"));
    let (stages, _, _) = compiled_and_solved(args, pdk, &stage, &root);
    let mut matrices = [Matrix::default(); F];
    for (j, call) in stage.simulations.iter().enumerate() {
        let found = result(&stages, j as u32);
        assert_eq!(found.analyses.len(), F);
        for (k, ac) in found.analyses.iter().enumerate() {
            let plot = ac.plot.as_option().expect("an AC plot");
            let path = root
                .join("ordinary_results_0")
                .join(&plot.session)
                .join(&plot.file);
            // SAFETY: this test's solver has closed its private plot.
            let waves = unsafe { Waveforms::open(&path) }.expect("a plot");
            let point = |index: u32| {
                let Values::Complex { real, imaginary } = waves.vector(index as usize).unwrap()
                else {
                    panic!("expected complex AC data");
                };
                assert_eq!(real.len(), 1);
                (real.to_vec()[0], imaginary.to_vec()[0])
            };
            assert_eq!(point(ac.sweep.vector.unwrap()).0, frequencies[k]);
            for (i, drive) in call.simulation.drives.iter().enumerate() {
                let current = ac.currents.iter().find(|v| v.name == drive.source).unwrap();
                let (re, im) = point(current.values.vector.unwrap());
                assert!(re.is_finite() && im.is_finite());
                // ngspice reports current into the source's positive terminal.
                if i == j {
                    assert!(im < 0.0, "positive self-capacitance at {}", drive.source);
                }
                matrices[k][i][j] = Admittance { re: -re, im: -im };
            }
        }
    }
    matrices
}

/// Real part of the transfer from VTOP to the grounded plates' sources,
/// as in the array's capacitor_weights measurement, including the dummy.
fn gain(y: &Matrix) -> f64 {
    let t = y[0][0];
    -y[1..]
        .iter()
        .map(|row| row[0].re * t.re + row[0].im * t.im)
        .sum::<f64>()
        / (t.re * t.re + t.im * t.im)
}

fn compare(hz: f64, full: &Matrix, fitted: &Matrix) {
    let mut worst = 0.0_f64;
    let mut loss = 0.0_f64;
    for (j, row) in full.iter().enumerate() {
        let d = row[j];
        loss = loss.max((d.driving_ohms() - fitted[j][j].driving_ohms()).abs());
        for i in 0..N {
            let a = full[i][j];
            let b = fitted[i][j];
            worst = worst.max((a.re - b.re).hypot(a.im - b.im) / d.re.hypot(d.im));
        }
    }
    println!(
        "{hz} Hz, full gain {:.12}, fitted {:.12}, max |delta Yij|/|Yjj| {worst:.6e}, max driving resistance error {loss:.6e} ohm",
        gain(full),
        gain(fitted)
    );
}

fn main() {
    let args = arguments();
    for pdk in &args["pdk"] {
        let (mut stage, hz) = weighing(&of(&args, "stage", pdk));
        // Check the sensitivity of the driving resistance to cancellation
        // at low frequency and distributed wiring effects at high frequency.
        let frequencies = [hz, hz * 10.0, hz * 100.0, hz * 1000.0];
        let full = measure(&args, pdk, &stage, "full", frequencies);
        let module = dut(&mut stage);
        let ports: Vec<_> = module.ports.iter().map(|p| p.name.clone()).collect();
        let Some(module::Body::Cards(cards)) = &mut module.body else {
            panic!("extracted cards")
        };
        println!("{pdk} full extraction {} cards", cards.cards.len());
        **cards = reduce(cards, &ports, Policy::Threshold(f64::MAX))
            .unwrap()
            .cards;
        assert!(
            !cards
                .cards
                .iter()
                .any(|card| matches!(card.element, Some(Element::Resistor(_))))
        );
        let [shorted] = measure(&args, pdk, &stage, "shorted", [hz]);
        let loss_ratio = shorted
            .iter()
            .enumerate()
            .map(|(i, row)| (row[i].re / row[i].im).abs())
            .fold(0.0, f64::max);
        println!("{pdk} at {hz} Hz, shorted max |Re(Yii) / Im(Yii)| {loss_ratio:.6e}");
        println!("{pdk} at {hz} Hz, K (fF) in order {PORTS:?}");
        let k: Vec<Vec<_>> = shorted
            .iter()
            .map(|row| row.iter().map(|y| y.im / (TAU * hz)).collect())
            .collect();
        for row in &k {
            println!("{:?}", row.iter().map(|v| v * 1e15).collect::<Vec<_>>());
        }
        let ohms = full
            .each_ref()
            .map(|y| (0..N).map(|i| y[i][i].driving_ohms()).collect::<Vec<_>>());
        for (f, values) in frequencies.iter().zip(&ohms) {
            println!("{f} Hz, full driving resistance (ohms) {values:?}");
        }
        let fitted = model(&PORTS.map(String::from), GROUND, &k, &ohms[0])
            .unwrap_or_else(|error| panic!("{pdk} cannot fit a passive network: {error}"));
        println!("Fitted network {} cards", fitted.cards.len());
        for card in &fitted.cards {
            if let Some(Element::Resistor(r)) = &card.element {
                println!("{} series resistor {} ohm", r.nets[0], r.value);
            }
        }
        // The lumped model has no physical devices. Drop all of their
        // annotations, including the extracted MIM pools and schematic.
        stage.fixtures[0].annotated.clear();
        stage.estimates.clear();
        dut(&mut stage).body = Some(module::Body::Cards(Box::new(fitted)));
        let candidate = measure(&args, pdk, &stage, "fitted", frequencies);
        for (i, f) in frequencies.iter().enumerate() {
            compare(*f, &full[i], &candidate[i]);
        }
    }
}
