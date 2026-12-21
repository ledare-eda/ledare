// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Drive the CDAC's signal plates individually in its AC weighing fixture.
//! Each column of its admittance matrix is the complex current into each
//! plate when the column's plate is driven by 1 V and the rest are grounded.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use circuit_rust_proto::ledare::{Module, device, module};
use compile_rust_proto::ledare::sim::{Drive, analysis};
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_solved_testing::{compiled_and_solved, directory, result};
use waveforms_read::{Values, Waveforms};

use super::PORTS;

pub(super) const N: usize = PORTS.len();
pub(super) const GROUND: &str = "vss";

#[derive(Clone, Copy, Default)]
pub(super) struct Admittance {
    pub re: f64,
    pub im: f64,
}

pub(super) type Matrix = [[Admittance; N]; N];

impl Admittance {
    pub fn driving_ohms(self) -> f64 {
        self.re / (self.re * self.re + self.im * self.im)
    }
}

pub(super) fn dut(stage: &mut StageSimulations) -> &mut Module {
    let package = stage.fixtures[0].testbench.get_or_insert_default();
    assert_eq!(package.modules.len(), 2);
    package
        .modules
        .iter_mut()
        .find(|m| m.name != package.top)
        .unwrap()
}

/// Keep the ordinary AC call, without the mismatch samples.
pub(super) fn weighing(path: &Path) -> (StageSimulations, f64) {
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

pub(super) fn measure<const F: usize>(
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
            assert!(waves.failed().is_none());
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
pub(super) fn gain(y: &Matrix) -> f64 {
    let t = y[0][0];
    -y[1..]
        .iter()
        .map(|row| row[0].re * t.re + row[0].im * t.im)
        .sum::<f64>()
        / (t.re * t.re + t.im * t.im)
}
