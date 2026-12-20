// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Wiring losses in a power switch. The switch's own post-layout fixtures
//! measure the on-state drop at a constant current and the gate energy in
//! a sleep cycle with a resistive load. Also time the domain's wake-up.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use circuit_rust_proto::ledare::{SourceValue, device, module, source_value};
use compile_rust_proto::ledare::sim::{Drive, Fixture, analysis};
use reduction_experiment::{Method, apply, methods};
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_solved_testing::{arguments, compiled_and_solved, directory, of, result};
use waveforms_read::{Values, Waveforms};

// Include both layouts' worst conditions for each measurement in the
// 2026-12-20 reports. The gate bench uses nominal supply.
fn selected(path: &Path, pdk: &str) -> StageSimulations {
    let mut stage: StageSimulations = build_decode::decode(&fs::read(path).unwrap()).unwrap();
    stage.simulations.retain(|call| {
        let c = &call.condition;
        assert_eq!(c.temperature.unit.as_deref(), Some("degC"));
        let at = (
            c.corner.as_str(),
            c.temperature.value.unwrap(),
            c.supply_scale.value.unwrap(),
        );
        let target = match call.invocation.split('/').next().unwrap() {
            "drop" => matches!(at, ("tt", 27., 1.) | ("ss", 125., 0.9) | ("fs", -40., 0.9)),
            "gate_energy" => matches!(at, ("ss", 125., 1.) | ("fs", -40., 1.) | ("fs", 125., 1.)),
            _ => false,
        };
        target && c.sample == 0 && c.gradient.as_option().is_none()
    });
    assert_eq!(stage.simulations.len(), 6);
    for call in &stage.simulations {
        let sim = &call.simulation;
        assert!(
            sim.probes.is_empty()
                && sim.readings.is_empty()
                && sim.meters.is_empty()
                && sim.saves.is_empty()
                && sim.kept.is_empty()
                && sim.drives.is_empty()
                && sim.broken.is_empty(),
            "expect only testbench nets and fixture sources"
        );
    }
    // At the worst drop condition vary just the load to see where the
    // predicted drop crosses the same 1% of supply. These extra operating
    // points are a stress experiment outside the block's specification.
    let corner = match pdk {
        "gf180mcuD" => "ss",
        "sky130A" => "fs",
        _ => panic!("choose the hard drop condition for {pdk}"),
    };
    let hard = stage
        .simulations
        .iter()
        .find(|call| call.invocation.starts_with("drop/") && call.condition.corner == corner)
        .unwrap()
        .clone();
    let load = source(&stage.fixtures[hard.fixture as usize], "LOAD");
    for (j, scale) in [1.10, 1.15, 1.20, 1.25].into_iter().enumerate() {
        let mut call = hard.clone();
        call.position = 1 + j as u32;
        let mut value = load.clone();
        value.dc *= scale;
        call.simulation.get_or_insert_default().drives.push(Drive {
            source: "LOAD".to_owned(),
            value: value.into(),
            ..Default::default()
        });
        stage.simulations.push(call);
    }
    stage
}

fn source<'a>(fixture: &'a Fixture, name: &str) -> &'a SourceValue {
    let package = &fixture.testbench;
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .unwrap();
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("testbench")
    };
    let driver = netlist.devices.iter().find(|d| d.name == name).unwrap();
    match &driver.kind {
        Some(device::Kind::VoltageSource(v)) if name != "LOAD" => v.value.as_option().unwrap(),
        Some(device::Kind::CurrentSource(i)) if name == "LOAD" => i.value.as_option().unwrap(),
        _ => panic!("voltage driver or current load"),
    }
}

// As in energy_per_cycle.py and analysis.integral: clip each trapezoid
// to the measurement window, interpolating at the ends. Ngspice's current
// flows into the source, so negate it to get the charge supplied.
fn charge(t: &[f64], i: &[f64], start: f64, end: f64) -> f64 {
    assert_eq!(t.len(), i.len());
    assert!(t[0] <= start && start < end && end <= *t.last().unwrap());
    assert!(t.windows(2).all(|p| p[0] < p[1]));
    t.windows(2)
        .zip(i.windows(2))
        .filter_map(|(x, y)| {
            let (a, b) = (x[0].max(start), x[1].min(end));
            if b <= a {
                return None;
            }
            let current = |z: f64| y[0] + (z - x[0]) / (x[1] - x[0]) * (y[1] - y[0]);
            Some(-0.5 * (b - a) * (current(a) + current(b)))
        })
        .sum()
}

#[derive(Default)]
struct Readings {
    fraction: Vec<f64>,
    energy: Vec<f64>,
    wake: Vec<f64>,
    traces: Vec<Vec<(f64, f64)>>,
}

// Piecewise-linear interpolation. The peak absolute difference is at
// a sample of one trace or the other, so try both directions below.
fn peak(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    let mut i = 0;
    let mut worst = 0_f64;
    for &(t, value) in a {
        if t < b[0].0 || t > b.last().unwrap().0 {
            continue;
        }
        while b[i + 1].0 < t {
            i += 1;
        }
        let (x, v) = b[i];
        let (y, w) = b[i + 1];
        worst = worst.max((value - (v + (w - v) * (t - x) / (y - x))).abs());
    }
    worst
}

fn check(method: Method, base: &Readings, sample: &Readings) {
    let maximum = |a: &[f64], b: &[f64], relative: bool| {
        assert_eq!(a.len(), b.len());
        a.iter()
            .zip(b)
            .map(|(&x, &y)| {
                if relative {
                    100. * (y / x - 1.).abs()
                } else {
                    (y - x).abs()
                }
            })
            .fold(0., f64::max)
    };
    let drop = maximum(&base.fraction, &sample.fraction, true);
    let flips = base
        .fraction
        .iter()
        .zip(&sample.fraction)
        .filter(|&(&x, &y)| (x <= 0.01) != (y <= 0.01))
        .count();
    let energy = maximum(&base.energy, &sample.energy, true);
    let delay = maximum(&base.wake, &sample.wake, false) * 1e12;
    let mv = base
        .traces
        .iter()
        .zip(&sample.traces)
        .map(|(a, b)| peak(a, b).max(peak(b, a)))
        .fold(0., f64::max)
        * 1e3;
    println!(
        "  {method:?} maxima vs full, drop {drop:.6}%, {flips} changes at 1%, energy {energy:.6}%, half-supply {delay:.4} ps, waveform {mv:.4} mV"
    );
    // Empirical regression limits for these two switches. The negative
    // controls must be free to cross the 1% supply-drop budget.
    if matches!(method, Method::Ladder | Method::Matched) {
        assert_eq!(flips, 0);
        assert!(drop < 0.1 && energy < 0.1 && delay < 1.);
    }
}

fn measure(
    args: &BTreeMap<String, Vec<String>>,
    pdk: &str,
    original: &StageSimulations,
    method: Method,
) -> Readings {
    let mut stage = original.clone();
    let start = Instant::now();
    let stats = apply(&mut stage, method);
    let (cards, nodes) = (stats.cards, stats.nodes);
    let label = format!("{method:?}");
    let elapsed = start.elapsed();
    let root = directory(&format!("switch_{pdk}_{label}"));
    let start = Instant::now();
    let (stages, _, sessions) = compiled_and_solved(args, pdk, &stage, &root);
    println!(
        "{pdk} {label} {cards} cards {nodes} nodes, transform {elapsed:.3?}, {} sessions, compile and solve {:.3?}",
        sessions.len(),
        start.elapsed()
    );
    let mut readings = Readings::default();
    for (n, call) in stage.simulations.iter().enumerate() {
        let found = result(&stages, n as u32);
        let [a] = found.analyses.as_slice() else {
            panic!("one analysis")
        };
        let plot = a.plot.as_option().unwrap();
        let path = root
            .join("ordinary_results_0")
            .join(&plot.session)
            .join(&plot.file);
        // SAFETY: the solver closed this test's private plot before opening it.
        // No other solve writes into this directory.
        let waves = unsafe { Waveforms::open(&path) }.expect("a plot");
        let values = |index: u32| {
            let Values::Real(v) = waves.vector(index as usize).unwrap() else {
                panic!("a real vector")
            };
            let samples = v.to_vec();
            assert!(samples.iter().all(|x| x.is_finite()));
            samples
        };
        let vvdd = values(
            a.voltages
                .iter()
                .find(|v| v.name == "vvdd")
                .unwrap()
                .values
                .vector
                .unwrap(),
        );
        let fixture = &stage.fixtures[call.fixture as usize];
        let supply = source(fixture, "VDD").dc;
        let c = &call.condition;
        print!(
            "  {} {:+} C {supply:.3} V",
            c.corner,
            c.temperature.value.unwrap()
        );
        match &call.simulation.analyses[0].kind {
            Some(analysis::Kind::Op(_)) => {
                assert!(call.invocation.starts_with("drop/"));
                let [v] = vvdd.as_slice() else {
                    panic!("one operating point")
                };
                let drop = supply - v;
                assert!(drop > 0.);
                readings.fraction.push(drop / supply);
                let nominal = source(fixture, "LOAD").dc;
                let load = call
                    .simulation
                    .drives
                    .first()
                    .map_or(nominal, |d| d.value.dc);
                println!(
                    "  load {:.2}x  drop {:.7} mV, {:.7}% of supply",
                    load / nominal,
                    drop * 1e3,
                    100. * drop / supply
                );
            }
            Some(analysis::Kind::Tran(_)) => {
                assert!(call.invocation.starts_with("gate_energy/"));
                let Some(source_value::Transient::Pulse(pulse)) =
                    &source(fixture, "VSLEEP").transient
                else {
                    panic!("sleep pulse")
                };
                assert_eq!(pulse.initial, 0.);
                assert_eq!(pulse.pulsed, supply);
                let rise = pulse.delay_s;
                let fall = rise + pulse.rise_s + pulse.width_s;
                let t = values(a.sweep.vector.unwrap());
                let i = values(
                    a.currents
                        .iter()
                        .find(|i| i.name == "VSLEEP")
                        .unwrap()
                        .values
                        .vector
                        .unwrap(),
                );
                let energy = supply * charge(&t, &i, rise, fall);
                assert_eq!(t.len(), vvdd.len());
                let half = supply / 2.;
                let wake = t
                    .windows(2)
                    .zip(vvdd.windows(2))
                    .find(|(x, v)| x[0] >= fall && v[0] < half && v[1] >= half)
                    .map(|(x, v)| x[0] + (x[1] - x[0]) * (half - v[0]) / (v[1] - v[0]))
                    .expect("domain rises through half-supply");
                assert!(energy > 0.);
                readings.energy.push(energy);
                readings.wake.push(wake - fall);
                readings.traces.push(t.iter().copied().zip(vvdd).collect());
                println!(
                    "  {} samples gate energy {:.7} pJ, vvdd half-supply {:.4} ps after sleep starts falling",
                    t.len(),
                    energy * 1e12,
                    (wake - fall) * 1e12
                );
            }
            _ => panic!("DC or transient"),
        }
    }
    assert_eq!(readings.fraction.len(), 7);
    assert_eq!(readings.energy.len(), 3);
    readings
}

fn main() {
    let args = arguments();
    for pdk in args.get("only-pdk").unwrap_or(&args["pdk"]) {
        let mut stage = selected(&of(&args, "stage", pdk), pdk);
        if let Some(refine) = args.get("refine") {
            let factor = refine[0].parse::<f64>().unwrap();
            assert!(factor >= 1. && factor.is_finite());
            for call in &mut stage.simulations {
                for a in &mut call.simulation.get_or_insert_default().analyses {
                    if let Some(analysis::Kind::Tran(tran)) = &mut a.kind {
                        *tran
                            .max_step
                            .get_or_insert_default()
                            .value
                            .as_mut()
                            .unwrap() /= factor;
                    }
                }
            }
        }
        let mut reference = None;
        for method in methods(
            &args,
            &[
                Method::Threshold,
                Method::Bounded,
                Method::Shorted,
                Method::Terminals,
                Method::Mean,
                Method::Bands,
                Method::Ladder,
            ],
        ) {
            let result = measure(&args, pdk, &stage, method);
            if method == Method::Full {
                reference = Some(result);
            } else {
                check(method, reference.as_ref().unwrap(), &result);
            }
        }
    }
}
