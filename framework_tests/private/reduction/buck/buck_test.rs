// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Resistive drops and switching losses of both switches in a buck converter.
//! By default measure both drops at 15 conditions and run three transients.
//! --scope=dc runs all 90 DC points, --scope=switching just the three
//! transients, --scope=grid all 20 transients. --scope=both combines the
//! 90 points with the three. --refine=4 quarters the maximum transient step.
//! Limit a run with --only-pdk=sky130A and repeated --method=... arguments.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use circuit_rust_proto::ledare::source_value;
use compile_rust_proto::ledare::sim::{Fixture, analysis};
use reduction_experiment::{Method, Trace, apply, integral, methods, voltage};
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_solved_testing::{arguments, compiled_and_solved, directory, of, result};
use waveforms_read::{Values, Waveforms};

fn selected(path: &Path, scope: &str, refine: u32) -> StageSimulations {
    let mut stage: StageSimulations = build_decode::decode(&fs::read(path).unwrap()).unwrap();
    let mut counts = [0; 3];
    stage.simulations.retain_mut(|call| {
        let c = &call.condition;
        assert_eq!(c.temperature.unit.as_deref(), Some("degC"));
        let at = (c.corner.as_str(), c.temperature.value.unwrap());
        let index = match call.invocation.split('/').next().unwrap() {
            "high_side_drop" => 0,
            "low_side_drop" => 1,
            "switching" => 2,
            _ => return false,
        };
        // All three supplies at each of five corner/temperature pairs.
        // These include both PDKs' worst drops on the 2026-12-20 grids.
        let dc = matches!(at, ("tt", 27.) | ("ss" | "sf", 125.) | ("ff" | "fs", -40.));
        // Include hot slow switches, cold fast switches and a mixed
        // process corner. Use the actual upper supply in the plan
        // (1.95 V on sky130A). None is the pilot at tt, -40 C and 0.9x.
        let switching = matches!(
            (at, c.supply_scale.value.unwrap() > 1.),
            (("ff", -40.) | ("fs", 125.), true) | (("ss", 125.), false)
        );
        let included = match scope {
            "sample" if index < 2 => dc,
            "dc" => index < 2,
            "sample" | "switching" => index == 2 && switching,
            "grid" => index == 2,
            "both" => index < 2 || switching,
            _ => panic!("unknown scope {scope}"),
        };
        if !included {
            return false;
        }
        let sim = call.simulation.get_or_insert_default();
        assert!(
            c.sample == 0 && c.gradient.as_option().is_none() && sim.drives.is_empty(),
            "expect nominal devices and fixture sources"
        );
        assert_eq!(sim.analyses.len(), 1);
        match &mut sim.analyses[0].kind {
            Some(analysis::Kind::Tran(tran)) if index == 2 => {
                let step = tran.max_step.get_or_insert_default();
                assert_eq!(step.unit.as_deref(), Some("s"));
                *step.value.as_mut().unwrap() /= f64::from(refine);
            }
            Some(analysis::Kind::Op(_)) if index < 2 => (),
            _ => panic!("a drop or one converter transient"),
        }
        counts[index] += 1;
        true
    });
    let expected = match scope {
        "sample" => [15, 15, 3],
        "both" => [45, 45, 3],
        "dc" => [45, 45, 0],
        "switching" => [0, 0, 3],
        "grid" => [0, 0, 20],
        _ => unreachable!(),
    };
    assert_eq!(counts, expected);
    stage
}

#[derive(Default)]
struct Readings {
    scalars: Vec<(&'static str, f64)>,
    traces: Vec<(f64, Trace, Trace)>,
}
// blocks/buck_stage/measurements/converter_period.py, ConverterPeriod.extract.
// Source current flows into the driver. VL's positive current is the current
// delivered by the stage to the inductor. Charge a gate from VDD only while
// driving it high. MP's gate is high across the period boundary.
fn period(
    readings: &mut Readings,
    fixture: &Fixture,
    t: &[f64],
    lx: &[f64],
    out: Vec<f64>,
    current: impl Fn(&str) -> Vec<f64>,
) {
    let supply = voltage(fixture, "VDD").dc;
    let pulse = |name| {
        let Some(source_value::Transient::Pulse(pulse)) = &voltage(fixture, name).transient else {
            panic!("gate pulse")
        };
        pulse
    };
    let (pg, ng) = (pulse("VPG"), pulse("VNG"));
    assert_eq!(
        (pg.initial, pg.pulsed, ng.initial, ng.pulsed),
        (supply, 0., 0., supply)
    );
    let dt = pg.period_s;
    let (start, stop) = (11. * dt, 12. * dt);
    assert_eq!(ng.period_s, dt);
    assert_eq!(t.last(), Some(&stop), "all twelve periods");
    assert_eq!(t.len(), lx.len());
    assert!(t.windows(2).all(|p| p[0] < p[1]));
    let pg_falls = start + pg.delay_s;
    let pg_rises = start + (pg.delay_s + (pg.rise_s + pg.width_s));
    let ng_rises = start + ng.delay_s;
    let ng_falls = start + (ng.delay_s + (ng.rise_s + ng.width_s));
    assert!(pg_rises <= ng_rises && ng_falls <= stop);
    let ipg = current("VPG");
    let drivers = -supply
        * (integral(t, &ipg, start, pg_falls)
            + integral(t, &ipg, pg_rises, stop)
            + integral(t, &current("VNG"), ng_rises, ng_falls));
    let given = -supply * integral(t, &current("VDD"), start, stop);
    let il = current("VL");
    let power: Vec<_> = lx.iter().zip(&il).map(|(v, i)| v * i).collect();
    let energy = given + drivers - integral(t, &power, start, stop);
    let avg = integral(t, &il, start, stop) / dt;
    let before = integral(t, &il, start - dt, start) / dt;
    let drift = (avg - before).abs() / avg.abs();
    let minimum = |values: &[f64]| {
        t.iter()
            .zip(values)
            .filter(|(x, _)| (start..=stop).contains(x))
            .map(|(_, v)| *v)
            .reduce(f64::min)
            .unwrap()
    };
    readings.traces.push((
        start,
        Trace::new(t.to_vec(), lx.to_vec()),
        Trace::new(t.to_vec(), out),
    ));
    readings.scalars.extend([
        ("energy_pJ", energy * 1e12),
        ("undershoot_mV", -minimum(lx) * 1e3),
        ("average_mA", avg * 1e3),
        ("minimum_mA", minimum(&il) * 1e3),
        ("drift_ppm", drift * 1e6),
    ]);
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
    let elapsed = start.elapsed();
    let root = directory(&format!("buck_{pdk}_{method:?}"));
    let start = Instant::now();
    let (stages, _, sessions) = compiled_and_solved(args, pdk, &stage, &root);
    println!(
        "{pdk} {method:?} {} nodes, {} cards, transform {elapsed:.3?}, {} sessions, compile and solve {:.3?}",
        stats.nodes,
        stats.cards,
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
        // SAFETY: the solver closed this test's private plot. No other solve
        // writes into this directory.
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
        let lx = values(
            a.voltages
                .iter()
                .find(|v| v.name == "lx")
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
        let first = readings.scalars.len();
        if call.invocation.starts_with("switching/") {
            let t = values(a.sweep.vector.unwrap());
            let out = a.voltages.iter().find(|v| v.name == "out").unwrap();
            period(
                &mut readings,
                fixture,
                &t,
                &lx,
                values(out.values.vector.unwrap()),
                |name| {
                    let i = a.currents.iter().find(|i| i.name == name).unwrap();
                    values(i.values.vector.unwrap())
                },
            );
        } else {
            let [v] = lx.as_slice() else {
                panic!("one operating point")
            };
            let high = call.invocation.starts_with("high_side_drop/");
            let gate = if high { 0. } else { supply };
            assert_eq!(voltage(fixture, "VPG").dc, gate);
            assert_eq!(voltage(fixture, "VNG").dc, gate);
            readings.scalars.push(if high {
                ("high_mV", (supply - v) * 1e3)
            } else {
                ("low_mV", -v * 1e3)
            });
        }
        for &(name, value) in &readings.scalars[first..] {
            assert!(
                value.is_finite() && (value > 0. || name == "drift_ppm" && value == 0.),
                "{name}={value}"
            );
            print!(" {name}={value:.8}");
        }
        println!();
    }
    readings
}

fn compare(method: Method, full: &Readings, candidate: &Readings) {
    assert_eq!(full.scalars.len(), candidate.scalars.len());
    assert_eq!(full.traces.len(), candidate.traces.len());
    let mut peaks = BTreeMap::<_, f64>::new();
    for (&(name, reference), &(other, value)) in full.scalars.iter().zip(&candidate.scalars) {
        assert_eq!(name, other);
        let delta = (value - reference).abs();
        let err = match name {
            "undershoot_mV" | "drift_ppm" => delta,
            _ => 100. * delta / reference,
        };
        let peak = peaks.entry(name).or_default();
        *peak = peak.max(err);
    }
    print!("  peak absolute errors");
    for (&name, value) in &peaks {
        match name {
            "undershoot_mV" | "drift_ppm" => print!(" {name}={value:.6}"),
            _ => print!(" {}={value:.6}%", name.rsplit_once('_').unwrap().0),
        }
    }
    if !full.traces.is_empty() {
        let mut lx_mv = 0_f64;
        let mut out_uv = 0_f64;
        for ((start, lx, out), (other, node, filtered)) in full.traces.iter().zip(&candidate.traces)
        {
            assert_eq!(start, other);
            lx_mv = lx_mv.max(lx.peak(node, Some(*start)) * 1e3);
            out_uv = out_uv.max(out.peak(filtered, Some(*start)) * 1e6);
        }
        print!(" waveform_lx_mV={lx_mv:.6} waveform_out_uV={out_uv:.6}");
    }
    println!();
    // Empirical regression checks for these buck measurements. They give no
    // error bound for new inputs. Report sampled undershoot separately since
    // the full model itself moved by about 8 mV under max-step refinement.
    if matches!(method, Method::Ladder | Method::Matched | Method::Automatic) {
        for (name, error) in peaks {
            let limit = match name {
                "high_mV" | "low_mV" | "energy_pJ" => 1., // percent
                "average_mA" | "minimum_mA" => 0.2,       // percent
                "drift_ppm" => 100.,
                "undershoot_mV" => continue,
                _ => unreachable!(),
            };
            let (metric, unit) = name.rsplit_once('_').unwrap();
            let suffix = if unit == "ppm" { " ppm" } else { "%" };
            assert!(
                error <= limit,
                "{method:?} {metric} error {error}{suffix} > {limit}{suffix}"
            );
        }
    }
}

fn main() {
    let args = arguments();
    let one = |flag: &str| {
        args.get(flag).map(|v| {
            assert_eq!(v.len(), 1, "one --{flag}");
            v[0].as_str()
        })
    };
    let scope = one("scope").unwrap_or("sample");
    let refine = one("refine").map_or(1, |v| v.parse().unwrap());
    assert!(refine > 0);
    let methods = methods(
        &args,
        &[Method::Bounded, Method::Mean, Method::Bands, Method::Ladder],
    );
    for pdk in args.get("only-pdk").unwrap_or(&args["pdk"]) {
        println!("{pdk} {scope}, max step divided by {refine}");
        let stage = selected(&of(&args, "stage", pdk), scope, refine);
        let full = measure(&args, pdk, &stage, methods[0]);
        for &method in &methods[1..] {
            compare(method, &full, &measure(&args, pdk, &stage, method));
        }
    }
}
