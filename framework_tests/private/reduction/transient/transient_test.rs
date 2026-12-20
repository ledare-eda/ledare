// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! One four-cycle StrongARM decision transient per PDK. Each candidate
//! starts from the same post-layout plan, including the measurement's input
//! drives. A second pass tightens just the transient's maximum step. The
//! modified fixture lives only in this test's solve directory.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use circuit_rust_proto::ledare::{Pulse, device, module, source_value};
use compile_rust_proto::ledare::sim::analysis;
use rc_reduction::{Policy, reduce};
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_solved_testing::{arguments, compiled_and_solved, directory, of, result};
use waveforms_read::{Values, Waveforms};

/// Take one ordinary session from the spec's first stage. Match on the
/// electrical condition so reordering the tests won't change the stimulus.
fn decisions(path: &Path) -> StageSimulations {
    let mut stage: StageSimulations = build_decode::decode(&fs::read(path).unwrap()).unwrap();
    stage.simulations.retain(|call| {
        let at = call.condition.as_option().expect("a planned condition");
        call.invocation.starts_with("decisions/")
            && at.sample == 0
            && at.corner == "tt"
            && at.temperature.value == Some(-40.0)
            && at
                .swept
                .iter()
                .any(|axis| axis.name == "common_mode" && axis.quantity.value == Some(0.5))
    });
    let [call] = stage.simulations.as_mut_slice() else {
        panic!("expected one StrongARM decision transient at tt, -40 C and VDD/2");
    };
    let sim = call.simulation.as_option().expect("a simulation");
    assert_eq!(sim.drives.len(), 2, "stepped differential input");
    assert!(
        sim.probes.is_empty()
            && sim.readings.is_empty()
            && sim.meters.is_empty()
            && sim.saves.is_empty()
            && sim.kept.is_empty()
            && sim.broken.is_empty(),
        "only testbench nets are supported"
    );
    let fixture = stage.fixtures.swap_remove(call.fixture as usize);
    assert!(
        fixture.annotated.iter().all(|m| m.pins.is_empty()),
        "placed child pins require remapping their node weights"
    );
    stage.fixtures = vec![fixture];
    call.fixture = 0;
    stage
}

/// Transform only the extracted module. The PDK device names and the
/// fixture's annotations of those devices survive the contraction.
fn candidate(stage: &mut StageSimulations, policy: Policy) -> usize {
    let package = stage.fixtures[0].testbench.get_or_insert_default();
    assert_eq!(package.modules.len(), 2, "one DUT and its testbench");
    let dut = package
        .modules
        .iter_mut()
        .find(|m| m.name != package.top)
        .expect("one DUT");
    let Some(module::Body::Cards(cards)) = &mut dut.body else {
        panic!("expected extracted cards");
    };
    let ports: Vec<_> = dut.ports.iter().map(|p| p.name.clone()).collect();
    **cards = reduce(cards, &ports, policy)
        .expect("a reduced circuit")
        .cards;
    cards.cards.len()
}

fn clock(stage: &StageSimulations) -> &Pulse {
    let package = stage.fixtures[0].testbench.as_option().unwrap();
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .unwrap();
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("expected the clocked testbench");
    };
    let source = |name: &str| {
        let device = netlist.devices.iter().find(|d| d.name == name).unwrap();
        let Some(device::Kind::VoltageSource(source)) = &device.kind else {
            panic!("{name} must drive a voltage");
        };
        source.value.as_option().expect("a source value")
    };
    let Some(source_value::Transient::Pulse(pulse)) = &source("VCLK").transient else {
        panic!("VCLK must pulse from zero to the supply");
    };
    assert_eq!(pulse.initial, 0.0);
    assert_eq!(pulse.pulsed, source("VDD").dc);
    pulse
}

/// As in comparator.py, interpolate the first half-supply separation in
/// each evaluation window, relative to the clock's rising midpoint. Report
/// the polarity at the end of the window as well as a missed crossing.
fn report(clock: &Pulse, times: &[f64], outp: &[f64], outn: &[f64]) {
    let half = clock.pulsed / 2.0;
    let diff: Vec<_> = outp.iter().zip(outn).map(|(p, n)| p - n).collect();
    assert_eq!(times.len(), diff.len());
    assert!(diff.iter().all(|v| v.is_finite()));
    assert!(times.windows(2).all(|t| t[0] < t[1]));
    for cycle in 0..4 {
        let start = clock.delay_s + cycle as f64 * clock.period_s;
        let end = start + clock.width_s;
        let first = times.partition_point(|&t| t < start);
        let after = times.partition_point(|&t| t <= end);
        assert!(first + 1 < after && after < times.len(), "short transient");
        let delay = (first + 1..after).find_map(|i| {
            let (a, b) = (diff[i - 1].abs(), diff[i].abs());
            (a < half && b >= half).then(|| {
                let crossing = times[i - 1] + (half - a) / (b - a) * (times[i] - times[i - 1]);
                (crossing - start - clock.rise_s / 2.0) * 1e12
            })
        });
        let share = (end - times[after - 1]) / (times[after] - times[after - 1]);
        let final_v = diff[after - 1] + share * (diff[after] - diff[after - 1]);
        let sign = if final_v.abs() < half {
            "?"
        } else if final_v > 0.0 {
            "+"
        } else {
            "-"
        };
        match delay {
            Some(ps) => print!(" ({sign}, {ps:.4})"),
            None => print!(" ({sign}, unresolved)"),
        }
    }
    println!();
}

fn compare(
    args: &BTreeMap<String, Vec<String>>,
    pdk: &str,
    pass: &str,
    original: &StageSimulations,
) {
    let clock = clock(original);
    println!(
        "{pdk} {} at tt, -40 C, common mode VDD/2, VDD={} V, {pass}",
        original.simulations[0].invocation, clock.pulsed
    );
    for (label, policy) in [
        ("identity", Policy::Identity),
        ("threshold", Policy::Threshold(10.0)),
        ("bounded", Policy::Bounded(10.0)),
    ] {
        let mut stage = original.clone();
        let count = candidate(&mut stage, policy);
        let root = directory(&format!("strongarm_{pdk}_{pass}_{label}"));
        let start = Instant::now();
        let (stages, _, sessions) = compiled_and_solved(args, pdk, &stage, &root);
        let elapsed = start.elapsed();
        assert_eq!(sessions.len(), 1);
        let found = result(&stages, 0);
        let [analysis] = found.analyses.as_slice() else {
            panic!("expected one transient");
        };
        let plot = analysis.plot.as_option().expect("a transient plot");
        let path = root
            .join("ordinary_results_0")
            .join(&plot.session)
            .join(&plot.file);
        // SAFETY: the solver has closed this test's private plot. No
        // other run writes to this candidate's directory.
        let waves = unsafe { Waveforms::open(&path) }.expect("a plot");
        let values = |index: u32| match waves.vector(index as usize).unwrap() {
            Values::Real(real) => real.to_vec(),
            Values::Complex { .. } => panic!("a real transient"),
        };
        let net = |name: &str| {
            let v = analysis.voltages.iter().find(|v| v.name == name).unwrap();
            values(v.values.vector.unwrap())
        };
        let times = values(analysis.sweep.vector.unwrap());
        print!(
            "{policy:?} {count} cards, compile and solve {elapsed:.3?}, polarity and delay (ps)"
        );
        report(clock, &times, &net("outp"), &net("outn"));
    }
}

fn main() {
    let args = arguments();
    for pdk in &args["pdk"] {
        let mut stage = decisions(&of(&args, "stage", pdk));
        compare(&args, pdk, "planned", &stage);

        let sim = stage.simulations[0].simulation.get_or_insert_default();
        let Some(analysis::Kind::Tran(tran)) = &mut sim.analyses[0].kind else {
            panic!("expected a transient");
        };
        let step = tran.max_step.get_or_insert_default();
        *step.value.as_mut().expect("a planned maximum step") /= 4.0;
        compare(&args, pdk, "quarter_step", &stage);
    }
}
