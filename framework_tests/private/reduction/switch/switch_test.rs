// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Wiring losses in a power switch. The switch's own post-layout fixtures
//! measure the on-state drop at a constant current and the gate energy in
//! a sleep cycle with a resistive load. Also time the domain's wake-up.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::Instant;

use circuit_rust_proto::ledare::{VoltageSource, device, module, source_value};
use compile_rust_proto::ledare::sim::{Drive, analysis};
use reduction_experiment::{Method, Trace, apply, current, integral, methods, voltage};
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
        assert!(sim.drives.is_empty(), "expect fixture sources");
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
    let load = current(&stage.fixtures[hard.fixture as usize], "LOAD");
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

// At a voltage drop of 1% of the supply, measure the load current
// directly. One operating point per condition gives the continuous
// decision boundary, including the distance to the design load.
fn clamped(path: &Path) -> StageSimulations {
    let mut stage: StageSimulations = build_decode::decode(&fs::read(path).unwrap()).unwrap();
    stage
        .simulations
        .retain(|call| call.invocation.starts_with("drop/"));
    assert_eq!(stage.simulations.len(), 45);
    let mut used = BTreeSet::new();
    for call in &stage.simulations {
        assert!(call.simulation.drives.is_empty());
        assert_eq!(call.simulation.analyses.len(), 1);
        assert!(matches!(
            call.simulation.analyses[0].kind,
            Some(analysis::Kind::Op(_))
        ));
        if used.insert(call.fixture) {
            let fixture = &mut stage.fixtures[call.fixture as usize];
            let mut value = voltage(fixture, "VDD").clone();
            value.dc *= 0.99;
            let pkg = fixture.testbench.get_or_insert_default();
            let top = pkg.modules.iter_mut().find(|m| m.name == pkg.top).unwrap();
            let Some(module::Body::Netlist(net)) = &mut top.body else {
                panic!("expected fixture");
            };
            let load = net.devices.iter_mut().find(|d| d.name == "LOAD").unwrap();
            let Some(device::Kind::CurrentSource(old)) = &load.kind else {
                panic!("expected load current");
            };
            assert_eq!(old.p, "vvdd");
            assert_eq!(old.n, "gnd");
            load.kind = Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                p: old.p.clone(),
                n: old.n.clone(),
                value: value.into(),
                ..Default::default()
            })));
        }
    }
    stage
}

#[derive(Default)]
struct Readings {
    fraction: Vec<f64>,
    limits: Vec<f64>,
    energy: Vec<f64>,
    wake: Vec<f64>,
    traces: Vec<Trace>,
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
    if !base.limits.is_empty() {
        let peak = maximum(&base.limits, &sample.limits, true) * 1e4;
        let lowest = |limits: &[f64]| limits.iter().copied().fold(f64::INFINITY, f64::min);
        let change = (lowest(&sample.limits) / lowest(&base.limits) - 1.) * 1e6;
        println!(
            "  {method:?} load at 1% drop, largest change {peak:.4} ppm, minimum changed {change:+.4} ppm"
        );
        if method == Method::Automatic {
            // Empirical limit on these two switches only.
            assert!(peak < 100.);
        }
        return;
    }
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
        .map(|(a, b)| a.peak(b, None))
        .fold(0., f64::max)
        * 1e3;
    println!(
        "  {method:?} maxima vs full, drop {drop:.6}%, {flips} changes at 1%, energy {energy:.6}%, half-supply {delay:.4} ps, waveform {mv:.4} mV"
    );
    // Empirical regression limits for these two switches. The negative
    // controls must be free to cross the 1% supply-drop budget.
    if matches!(method, Method::Ladder | Method::Matched | Method::Automatic) {
        assert_eq!(flips, 0);
        assert!(drop < 0.1 && energy < 0.1 && delay < 1.);
    }
}

fn measure(
    args: &BTreeMap<String, Vec<String>>,
    pdk: &str,
    original: &StageSimulations,
    method: Method,
    clamp: bool,
) -> Readings {
    let mut stage = original.clone();
    let start = Instant::now();
    let stats = apply(&mut stage, method);
    let (cards, nodes) = (stats.cards, stats.nodes);
    let label = if clamp {
        format!("clamp_{method:?}")
    } else {
        format!("{method:?}")
    };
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
        assert_eq!(waves.failed(), None, "failed analysis");
        let values = |index: u32| {
            let Values::Real(v) = waves.vector(index as usize).unwrap() else {
                panic!("a real vector")
            };
            let samples = v.to_vec();
            assert!(samples.iter().all(|x| x.is_finite()));
            samples
        };
        let source_current = |name: &str| {
            values(
                a.currents
                    .iter()
                    .find(|i| i.name == name)
                    .unwrap()
                    .values
                    .vector
                    .unwrap(),
            )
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
        let supply = voltage(fixture, "VDD").dc;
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
                if clamp {
                    assert!((v / supply - 0.99).abs() < 1e-10);
                    let load = source_current("LOAD");
                    assert_eq!(load.len(), 1);
                    assert!(load[0] > 0.);
                    readings.limits.push(load[0]);
                    println!("  load at 1% drop {:.9} mA", load[0] * 1e3);
                    continue;
                }
                let drop = supply - v;
                assert!(drop > 0.);
                readings.fraction.push(drop / supply);
                let nominal = current(fixture, "LOAD").dc;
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
            Some(analysis::Kind::Tran(tran)) => {
                assert!(call.invocation.starts_with("gate_energy/"));
                let Some(source_value::Transient::Pulse(pulse)) =
                    &voltage(fixture, "VSLEEP").transient
                else {
                    panic!("sleep pulse")
                };
                assert_eq!(pulse.initial, 0.);
                assert_eq!(pulse.pulsed, supply);
                let rise = pulse.delay_s;
                let fall = rise + pulse.rise_s + pulse.width_s;
                let t = values(a.sweep.vector.unwrap());
                let stop = tran.stop.value.unwrap();
                assert!(
                    (t.last().unwrap() - stop).abs() < stop * 1e-10,
                    "truncated gate cycle"
                );
                let i = source_current("VSLEEP");
                // Ngspice measures current into the gate driver.
                let energy = -supply * integral(&t, &i, rise, fall);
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

                println!(
                    "  {} samples gate energy {:.7} pJ, vvdd half-supply {:.4} ps after sleep starts falling",
                    t.len(),
                    energy * 1e12,
                    (wake - fall) * 1e12
                );
                readings.traces.push(Trace::new(t, vvdd));
            }
            _ => panic!("DC or transient"),
        }
    }
    if clamp {
        assert_eq!(readings.limits.len(), 45);
    } else {
        assert_eq!(readings.fraction.len(), 7);
        assert_eq!(readings.energy.len(), 3);
    }
    readings
}

fn main() {
    let args = arguments();
    let clamp = args.contains_key("scope");
    if clamp {
        assert_eq!(args["scope"], ["limit"], "expected --scope=limit");
    }
    let defaults: &[Method] = if clamp {
        &[Method::Matched, Method::Automatic]
    } else {
        &[
            Method::Threshold,
            Method::Bounded,
            Method::Shorted,
            Method::Terminals,
            Method::Mean,
            Method::Bands,
            Method::Ladder,
            Method::Automatic,
        ]
    };
    for pdk in args.get("only-pdk").unwrap_or(&args["pdk"]) {
        let path = of(&args, "stage", pdk);
        let mut stage = if clamp {
            clamped(&path)
        } else {
            selected(&path, pdk)
        };
        if let Some(refine) = args.get("refine") {
            assert!(!clamp, "the current limit needs only operating points");
            assert_eq!(refine.len(), 1);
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
        for method in methods(&args, defaults) {
            let result = measure(&args, pdk, &stage, method, clamp);
            if method == Method::Full {
                reference = Some(result);
            } else {
                check(method, reference.as_ref().unwrap(), &result);
            }
        }
    }
}
