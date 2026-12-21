// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compare two amplifiers' post-layout measurements. --precision=fine
//! doubles the points per decade and halves the maximum transient step.
//! --only-pdk=... and repeated --method=... select shorter runs.
//! Report the maximum complex transfer error normalized to max(1, |H_full|),
//! over the whole sweep and through the full extraction's unity gain.
//! For the single-ended OTA, include both open-loop and loop gain.

use std::collections::BTreeMap;
use std::fs;
use std::time::Instant;

use circuit_rust_proto::ledare::{PiecewiseLinear, piecewise_linear, source_value};
use compile_rust_proto::ledare::sim::{Drive, Tran, analysis, tran};
use reduction_experiment::{Method, Trace, apply, methods, voltage};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_solved_testing::{arguments, compiled_and_solved, directory, of, result};
use waveforms_read::{Values, Waveforms};

/// The low-offset OTA has no transient spec. Apply a diagnostic 10 mV
/// step to its actual closed-loop, loaded follower at the AC bias point.
fn follower_step(mut call: StageSimulation, bias: f64) -> StageSimulation {
    call.invocation = "diagnostic/follower".into();
    let sim = call.simulation.get_or_insert_default();
    let mut tran = Tran {
        method: tran::Method::TRAPEZOIDAL.into(),
        ..Default::default()
    };
    for (quantity, seconds) in [
        (&mut tran.step, 1e-9),
        (&mut tran.max_step, 1e-9),
        (&mut tran.stop, 1.52e-6),
    ] {
        let q = quantity.get_or_insert_default();
        q.value = Some(seconds);
        q.unit = Some("s".into());
    }
    sim.analyses[0].kind = Some(analysis::Kind::Tran(Box::new(tran)));
    let mut drive = Drive {
        source: "VIN".into(),
        ..Default::default()
    };
    let value = drive.value.get_or_insert_default();
    value.dc = bias;
    let mut pwl = PiecewiseLinear::default();
    for (time_s, value) in [(0., bias), (20e-9, bias), (22e-9, bias + 0.01)] {
        pwl.points.push(piecewise_linear::Point {
            time_s,
            value,
            ..Default::default()
        });
    }
    value.transient = Some(source_value::Transient::Pwl(Box::new(pwl)));
    sim.drives.push(drive);
    call
}

/// Ordered as offset, open loop, optional follower AC, step. Keep each
/// bench's own supply and passive corner for a given process and temperature.
fn select(
    plan: &StageSimulations,
    fd: bool,
    pdk: &str,
    hard: bool,
    fine: bool,
) -> StageSimulations {
    let (corner, temp, supply, passive) = match (hard, pdk) {
        (false, _) => ("tt", 27., 1., "tt"),
        (true, "gf180mcuD") => ("ss", 125., 0.9, "hh"),
        (true, "sky130A") => ("fs", -40., 0.9, "hl"),
        _ => panic!("unknown PDK"),
    };
    let mut stage = StageSimulations {
        estimates: plan.estimates.clone(),
        ..Default::default()
    };
    let tests = if fd {
        ["offset", "open_loop", "up"]
    } else {
        ["offset", "dc_gain", "loop"]
    };
    for test in tests {
        let (group, scale, rc) = match test {
            "offset" => ("operating_point", supply, "tt"),
            "up" => ("slewing", supply, passive),
            _ if fd => ("frequency_response", supply, passive),
            _ => ("frequency_response", 1., "tt"),
        };
        let prefix = format!("{group}/");
        let suffix = format!("/{test}/0");
        let mut calls = plan.simulations.iter().filter(|c| {
            let at = &c.condition;
            c.invocation.starts_with(&prefix)
                && c.invocation.ends_with(&suffix)
                && at.sample == 0
                && at.gradient.as_option().is_none()
                && at.corner == corner
                && at.temperature.value == Some(temp)
                && at.supply_scale.value == Some(scale)
                && at.passive_corner == rc
        });
        let mut call = calls.next().expect("a planned measurement").clone();
        assert!(
            calls.next().is_none(),
            "multiple {test} at {corner}, {temp} C"
        );
        let fixture = &plan.fixtures[call.fixture as usize];
        call.fixture = stage
            .fixtures
            .iter()
            .position(|f| f == fixture)
            .unwrap_or_else(|| {
                stage.fixtures.push(fixture.clone());
                stage.fixtures.len() - 1
            }) as u32;
        let sim = &call.simulation;
        assert_eq!(sim.analyses.len(), 1);
        if group == "frequency_response" {
            assert!(sim.drives.is_empty());
            let ac = voltage(fixture, if fd { "VAC" } else { "VIN" });
            assert_eq!((ac.ac_magnitude, ac.ac_phase_degrees), (1., 0.));
        }
        println!(
            "{} {corner} {temp} C {scale} VDD passive {rc}",
            call.invocation
        );
        stage.simulations.push(call);
        if test == "loop" {
            stage.simulations.push(follower_step(
                stage.simulations[2].clone(),
                voltage(fixture, "VIN").dc,
            ));
            println!("diagnostic follower step at the loop condition");
        }
    }
    if fine {
        for call in &mut stage.simulations {
            match &mut call.simulation.get_or_insert_default().analyses[0].kind {
                Some(analysis::Kind::Ac(ac)) => ac.points_per_decade *= 2,
                Some(analysis::Kind::Tran(t)) => {
                    *t.max_step.get_or_insert_default().value.as_mut().unwrap() /= 2.
                }
                _ => {}
            }
        }
    }
    stage
}

type Response = Vec<(f64, f64)>;

fn response(values: Values, follower: bool) -> Response {
    let Values::Complex { real, imaginary } = values else {
        panic!("an AC response")
    };
    real.to_vec()
        .into_iter()
        .zip(imaginary.to_vec())
        .map(|(r, i)| {
            // loop_gain.py, T/(1-T) of the follower's closed-loop transfer T.
            let z = if follower {
                let d = (1. - r).powi(2) + i * i;
                ((r * (1. - r) - i * i) / d, i / d)
            } else {
                (r, i)
            };
            assert!(z.0.is_finite() && z.1.is_finite());
            z
        })
        .collect()
}

fn db((r, i): (f64, f64)) -> f64 {
    20. * r.hypot(i).log10()
}

/// As in gain.py, use the first falling unity crossing, interpolating
/// magnitude in dB and unwrapped phase against log frequency.
fn unity(f: &[f64], gain: &Response) -> (f64, f64) {
    assert_eq!(f.len(), gain.len());
    assert!(f[0] > 0. && f.windows(2).all(|p| p[0] < p[1]));
    let angle = |(r, i): (f64, f64)| i.atan2(r).to_degrees();
    let mut phase = angle(gain[0]);
    for j in 1..f.len() {
        let delta = (angle(gain[j]) - phase + 180.).rem_euclid(360.) - 180.;
        let (a, b) = (db(gain[j - 1]), db(gain[j]));
        if a > 0. && b <= 0. {
            let x = a / (a - b);
            return (
                f[j - 1] * (f[j] / f[j - 1]).powf(x),
                180. + phase + x * delta,
            );
        }
        phase += delta;
    }
    panic!("no falling unity crossing");
}

fn figures(step: &Trace, stage: &StageSimulations, fd: bool) -> (f64, f64) {
    let sim = &stage.simulations.last().unwrap().simulation;
    let [drive] = sim.drives.as_slice() else {
        panic!("one step")
    };
    let Some(source_value::Transient::Pwl(pwl)) = &drive.value.transient else {
        panic!("a PWL drive")
    };
    let Some(analysis::Kind::Tran(tran)) = &sim.analyses[0].kind else {
        panic!("a transient")
    };
    let stop = tran.stop.value.unwrap();
    assert!(
        (step.time.last().unwrap() - stop).abs() < stop * 1e-10,
        "truncated step"
    );
    let start = pwl.points[1].time_s;
    // The 8-bit FD stage uses equal sampling and feedback capacitors.
    // VSTEP starts at full scale / 4 and its settling band is 1/4 LSB.
    // The diagnostic follower uses 0.1% of its 10 mV input step.
    let (end, tol) = if fd {
        assert_eq!(drive.source, "VSTEP");
        (pwl.points[3].time_s, drive.value.dc / 256.)
    } else {
        (*step.time.last().unwrap(), 10e-6)
    };
    assert!(start < end && end <= *step.time.last().unwrap() && tol > 0.);
    let high = step.at(end);
    let last = (0..step.time.len()).rfind(|&i| {
        step.time[i] >= start && step.time[i] <= end && (step.output[i] - high).abs() > tol
    });
    let settle = last.map_or(start, |i| {
        assert!(
            i + 1 < step.time.len() && step.time[i + 1] <= end,
            "unresolved step"
        );
        step.time[i + 1]
    });
    (high, settle - start)
}

struct Reading {
    offset: f64,
    supply: f64,
    frequency: Vec<f64>,
    open: Response,
    gain: Response,
    step: Trace,
    high: f64,
    settling: f64,
}

impl Reading {
    fn report(&self, method: Method, full: &Self) {
        assert_eq!(self.frequency, full.frequency);
        let (ugf, pm) = unity(&self.frequency, &self.gain);
        let (f0, m0) = unity(&full.frequency, &full.gain);
        let gain = db(self.open[0]);
        // Both the open-loop and the in-use loop response. Normalization
        // floors at unity to avoid amplifying errors in the stop band.
        let error =
            |(r, i): (f64, f64), (x, y): (f64, f64)| (r - x).hypot(i - y) / x.hypot(y).max(1.);
        let mut peak_ac = (0., 0.);
        let mut band: f64 = 0.;
        for (index, &hz) in self.frequency.iter().enumerate() {
            let worst = error(self.open[index], full.open[index])
                .max(error(self.gain[index], full.gain[index]));
            if worst > peak_ac.0 {
                peak_ac = (worst, hz);
            }
            if hz <= f0 {
                band = band.max(worst);
            }
        }
        let peak = self.step.peak(&full.step, None);
        println!(
            "offset_uV={:.6} supply_uA={:.6} open_dB={gain:.6} ugf_MHz={:.6} pm_deg={pm:.6} high_V={:.9} settle_ns={:.6}",
            1e6 * self.offset,
            1e6 * self.supply,
            1e-6 * ugf,
            self.high,
            1e9 * self.settling
        );
        println!(
            "delta offset_uV={:.6} supply_pct={:.6} open_dB={:.6} ugf_pct={:.6} pm_deg={:.6} complex_pct={:.6} peak_Hz={:.5e} through_ugf_pct={:.6} high_uV={:.6} settle_ns={:.6} peak_uV={:.6}",
            1e6 * (self.offset - full.offset),
            100. * (self.supply / full.supply - 1.),
            gain - db(full.open[0]),
            100. * (ugf / f0 - 1.),
            pm - m0,
            100. * peak_ac.0,
            peak_ac.1,
            100. * band,
            1e6 * (self.high - full.high),
            1e9 * (self.settling - full.settling),
            1e6 * peak
        );
        // Empirical regression limits for these two amplifiers. Check
        // in-band and out-of-band behavior separately. A settling time
        // from saved samples can move by a step on an unchanged edge.
        if matches!(method, Method::Ladder | Method::Matched | Method::Automatic) {
            assert!((self.offset - full.offset).abs() <= 1e-6);
            assert!((self.supply / full.supply - 1.).abs() <= 1e-4);
            assert!((gain - db(full.open[0])).abs() <= 1e-3);
            assert!((ugf / f0 - 1.).abs() <= 1e-4);
            assert!((pm - m0).abs() <= 0.01);
            assert!(band <= 5e-4 && peak_ac.0 <= 0.01);
            assert!((self.high - full.high).abs() <= 2e-6);
            assert!(peak <= 20e-6);
            assert!((self.settling - full.settling).abs() <= 1.01e-9);
        }
    }
}

fn measure(
    args: &BTreeMap<String, Vec<String>>,
    pdk: &str,
    fd: bool,
    stage: &StageSimulations,
    name: &str,
) -> Reading {
    let root = directory(name);
    let (out, held) = if fd { ("diff", "inn") } else { ("out", "out") };
    let start = Instant::now();
    let (stages, _, _) = compiled_and_solved(args, pdk, stage, &root);
    println!("compile_solve_s={:.4}", start.elapsed().as_secs_f64());
    let read = |index: u32, key: &str| {
        let found = result(&stages, index);
        let [analysis] = found.analyses.as_slice() else {
            panic!("one analysis")
        };
        let plot = analysis.plot.as_option().expect("a plot");
        let path = root
            .join("ordinary_results_0")
            .join(&plot.session)
            .join(&plot.file);
        // SAFETY: the solver has closed this test's private plot.
        let waves = unsafe { Waveforms::open(&path) }.unwrap();
        assert_eq!(waves.failed(), None, "failed analysis");
        let index = if key.is_empty() {
            analysis.sweep.vector
        } else {
            analysis
                .voltages
                .iter()
                .chain(&analysis.currents)
                .find(|v| v.name == key)
                .unwrap()
                .values
                .vector
        };
        waves.vector(index.unwrap() as usize).unwrap()
    };
    let real = |index, key| match read(index, key) {
        Values::Real(real) => real.to_vec(),
        Values::Complex { real, imaginary } => {
            assert!(imaginary.to_vec().iter().all(|&x| x == 0.));
            real.to_vec()
        }
    };
    let op = |key| {
        let values = real(0, key);
        assert_eq!(values.len(), 1, "one operating point for {key}");
        values[0]
    };
    let offset = op("inp") - op(held);
    let supply = -op("VDD");
    assert!(offset.is_finite() && supply > 0. && supply.is_finite());
    let frequency = real(1, "");
    let open = response(read(1, out), false);
    assert_eq!(open.len(), frequency.len());
    let gain = if fd {
        open.clone()
    } else {
        assert_eq!(frequency, real(2, ""));
        response(read(2, out), true)
    };
    let tran = if fd { 2 } else { 3 };
    let step = Trace::new(real(tran, ""), real(tran, out));
    let (high, settling) = figures(&step, stage, fd);
    Reading {
        offset,
        supply,
        frequency,
        open,
        gain,
        step,
        high,
        settling,
    }
}

fn main() {
    let args = arguments();
    let methods = methods(&args, &[Method::Bounded, Method::Ladder, Method::Matched]);
    let precision = args.get("precision").map_or("planned", |v| {
        assert_eq!(v.len(), 1);
        v[0].as_str()
    });
    assert!(matches!(precision, "planned" | "fine"));
    for pdk in args.get("only-pdk").unwrap_or(&args["pdk"]) {
        let plan: StageSimulations =
            build_decode::decode(&fs::read(of(&args, "stage", pdk)).unwrap()).unwrap();
        let fd = plan
            .simulations
            .iter()
            .any(|c| c.invocation.starts_with("slewing/"));
        let label = if fd { "fd_ota" } else { "ota_low_offset" };
        for hard in [false, true] {
            let name = format!(
                "{label}_{pdk}_{precision}_{}",
                if hard { "hard" } else { "nominal" }
            );
            println!("{name}");
            let original = select(&plan, fd, pdk, hard, precision == "fine");
            let mut reference = None;
            for &method in &methods {
                let mut stage = original.clone();
                let stats = apply(&mut stage, method);
                print!("{method:?} {} nodes {} cards ", stats.nodes, stats.cards);
                let reading = measure(&args, pdk, fd, &stage, &format!("{name}_{method:?}"));
                reading.report(method, reference.as_ref().unwrap_or(&reading));
                if method == Method::Full {
                    reference = Some(reading);
                }
            }
        }
    }
}
