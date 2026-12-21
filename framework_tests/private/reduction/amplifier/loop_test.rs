// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Try the sizing model on an internal loop measurement. Protect the
//! complete wire that the loop probe splits and verify the split again.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::Instant,
};

use compile_rust_proto::ledare::sim::analysis;
use reduction_experiment::{Method, apply_observed};
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_solved_testing::{arguments, compiled_and_solved, directory, of, result};
use waveforms_read::{Values, Waveforms};

fn select(plan: &StageSimulations, all: bool) -> StageSimulations {
    let mut stage = StageSimulations {
        estimates: plan.estimates.clone(),
        ..Default::default()
    };
    let calls: Vec<_> = plan
        .simulations
        .iter()
        .filter(|c| !c.simulation.broken.is_empty())
        .collect();
    // Five evenly spaced cases for the manual test. Keep the complete
    // corner grid available without changing either simulator setting.
    for (i, &call) in calls.iter().enumerate() {
        let sim = &call.simulation;
        assert!(
            sim.probes.is_empty()
                && sim.meters.is_empty()
                && sim.readings.is_empty()
                && sim.kept.is_empty()
                && sim.saves.is_empty()
        );
        assert_eq!(sim.broken.len(), 1);
        assert_eq!(sim.analyses.len(), 1);
        assert!(matches!(sim.analyses[0].kind, Some(analysis::Kind::Ac(_))));
        if !all && !(0..=4).any(|j| i == (calls.len() - 1) * j / 4) {
            continue;
        }
        let fixture = &plan.fixtures[call.fixture as usize];
        let mut call = call.clone();
        call.fixture = stage
            .fixtures
            .iter()
            .position(|f| f == fixture)
            .unwrap_or_else(|| {
                stage.fixtures.push(fixture.clone());
                stage.fixtures.len() - 1
            }) as u32;
        stage.simulations.push(call);
    }
    assert!(!stage.simulations.is_empty());
    stage
}

fn reduce(stage: &mut StageSimulations, protect: bool) {
    let before = observations::locate(stage, None);
    let mut copy = StageSimulations {
        fixtures: stage.fixtures.clone(),
        ..Default::default()
    };
    let empty = BTreeSet::new();
    let held = if protect { &before.nodes } else { &empty };
    let old = apply_observed(&mut copy, Method::Full, held);
    let new = apply_observed(&mut copy, Method::Automatic, held);
    assert!(new.cards < old.cards);
    stage.fixtures = copy.fixtures;
    let after = observations::locate(stage, None);
    println!(
        "protect={protect} {} held, {} -> {} nodes, {} -> {} cards, same placement {}",
        held.len(),
        old.nodes,
        new.nodes,
        old.cards,
        new.cards,
        before == after
    );
    if protect {
        assert_eq!(before, after);
    }
}
fn read(root: &Path, session: &str, file: &str, index: usize) -> Vec<f64> {
    let source = root.join("ordinary_results_0").join(session).join(file);
    // SAFETY: the solver has closed its private plot.
    let values = unsafe { Waveforms::open(&source) }.unwrap();
    assert_eq!(values.failed(), None);
    match values.vector(index).unwrap() {
        Values::Real(v) => v.to_vec(),
        Values::Complex { real, imaginary } => {
            assert!(imaginary.to_vec().iter().all(|i| *i == 0.));
            real.to_vec()
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Reading {
    hz: f64,
    phase: f64,
}
// Tian's return ratio is in the compiler's broken-loop result. Use
// the same falling crossing and phase convention as broken_loop_gain.py.
fn margin(freq: &[f64], re: &[f64], im: &[f64]) -> Reading {
    assert_eq!(freq.len(), re.len());
    assert_eq!(freq.len(), im.len());
    assert!(freq.iter().all(|v| v.is_finite()));
    assert!(freq[0] > 0. && freq.windows(2).all(|w| w[0] < w[1]));
    let phase = |i: usize| im[i].atan2(re[i]).to_degrees();
    let gain = |i: usize| 20. * re[i].hypot(im[i]).log10();
    let mut prior = phase(0);
    assert!(prior.abs() <= 5.);
    let mut falls = vec![];
    for i in 1..freq.len() {
        let delta = (phase(i) - prior + 180.).rem_euclid(360.) - 180.;
        let (a, b) = (gain(i - 1), gain(i));
        assert!(a.is_finite() && b.is_finite() && delta.is_finite());
        if a > 0. && b <= 0. {
            let u = a / (a - b);
            falls.push(Reading {
                hz: freq[i - 1] * (freq[i] / freq[i - 1]).powf(u),
                phase: 180. + prior + delta * u,
            });
        }
        prior += delta;
    }
    let [one] = falls.as_slice() else {
        panic!("unity crossings {falls:?}")
    };
    *one
}

fn evaluate(
    args: &BTreeMap<String, Vec<String>>,
    pdk: &str,
    stage: &StageSimulations,
    method: &str,
) -> Vec<Reading> {
    let root = directory(&format!("loop_{pdk}_{method}"));
    let start = Instant::now();
    let (stages, _, _) = compiled_and_solved(args, pdk, stage, &root);
    println!("solve {pdk} {method} {:.5}s", start.elapsed().as_secs_f64());
    (0..stage.simulations.len())
        .map(|i| {
            let got = result(&stages, i as u32);
            let [ac] = got.analyses.as_slice() else {
                panic!("one result")
            };
            let plot = ac.plot.as_option().unwrap();
            let hz = read(
                &root,
                &plot.session,
                &plot.file,
                ac.sweep.vector.unwrap() as usize,
            );
            let gain = ac.broken.as_option().unwrap();
            margin(&hz, &gain.real, &gain.imaginary)
        })
        .collect()
}

fn main() {
    let args = arguments();
    let all = match args.get("scope").map(Vec::as_slice) {
        None => false,
        Some([s]) if s == "all" => true,
        Some([s]) if s == "sample" => false,
        _ => panic!("expected --scope=sample or --scope=all"),
    };
    for pdk in args.get("only-pdk").unwrap_or(&args["pdk"]) {
        let file = of(&args, "stage", pdk);
        let plan: StageSimulations = build_decode::decode(&fs::read(file).unwrap()).unwrap();
        let stage = select(&plan, all);
        let mut protected = stage.clone();
        reduce(&mut protected, true);
        let mut unprotected = stage.clone();
        reduce(&mut unprotected, false);
        let full = evaluate(&args, pdk, &stage, "full");
        for (label, candidate) in [("protected", protected), ("ordinary", unprotected)] {
            let trial = evaluate(&args, pdk, &candidate, label);
            assert_eq!(full.len(), trial.len());
            for (i, (x, y)) in full.iter().zip(&trial).enumerate() {
                if label == "protected" {
                    // The block asks for 60 degrees of phase margin.
                    assert_eq!(x.phase >= 60., y.phase >= 60., "{pdk} {i} {x:?} {y:?}");
                    assert!((y.phase - x.phase).abs() <= 0.01, "{pdk} {i} {x:?} {y:?}");
                    assert!((y.hz / x.hz - 1.).abs() <= 1e-4, "{pdk} {i} {x:?} {y:?}");
                }
                println!(
                    "measurement {pdk} {i} {label} {} {} {} {} {} {}",
                    x.hz,
                    x.phase,
                    y.hz,
                    y.phase,
                    100. * (y.hz / x.hz - 1.),
                    y.phase - x.phase
                );
            }
        }
    }
}
