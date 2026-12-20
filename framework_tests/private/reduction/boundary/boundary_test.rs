// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! StrongARM decision brackets with opposite histories. The clock, load,
//! bias, integration method and corner come from its post-layout threshold
//! bench. As in strongarm_history_test.py, precede the input under test
//! with a resolved +10 or -10 mV cycle. Pack these pairs into one rising
//! scan to amortize model loading. Earlier cycles can still affect reset,
//! so these brackets are conditional on the complete sequence.
//! For a shorter run use --test_arg=--mode=planned to omit the tighter
//! maximum step, --test_arg=--only-pdk=sky130A to select one PDK, or both.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use circuit_rust_proto::ledare::{Pulse, device, module, piecewise_linear::Point, source_value};
use compile_rust_proto::ledare::sim::analysis;
use reduction_experiment::{Method, apply, methods};
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_solved_testing::{arguments, compiled_and_solved, directory, of, result};
use waveforms_read::{Values, Waveforms};

// Integer grid in units of the final step of decision_threshold.py.
const UV: f64 = 6.25;
const HISTORY: [i8; 2] = [1, -1];

type Args = BTreeMap<String, Vec<String>>;

fn threshold(plan: &StageSimulations, corner: &str, temp: f64, cm: f64) -> StageSimulations {
    let calls: Vec<_> = plan
        .simulations
        .iter()
        .filter(|call| {
            let c = call.condition.as_option().unwrap();
            call.invocation.starts_with("systematic_offset/")
                && c.sample == 0
                && c.corner == corner
                && c.temperature.value == Some(temp)
                && c.swept
                    .iter()
                    .any(|a| a.name == "common_mode" && a.quantity.value == Some(cm))
        })
        .collect();
    let [call] = calls.as_slice() else {
        panic!("one threshold call at {corner} {temp} C CM {cm}")
    };
    let mut call = (**call).clone();
    let fixture = plan.fixtures[call.fixture as usize].clone();
    call.fixture = 0;
    let sim = call.simulation.as_option().unwrap();
    assert!(
        fixture.annotated.iter().all(|m| m.pins.is_empty()),
        "placed pins require remapping"
    );
    assert!(
        sim.probes.is_empty()
            && sim.readings.is_empty()
            && sim.saves.is_empty()
            && sim.meters.is_empty()
            && sim.kept.is_empty()
            && sim.broken.is_empty()
    );
    assert_eq!(sim.drives.len(), 2);
    StageSimulations {
        fixtures: vec![fixture],
        simulations: vec![call],
        estimates: plan.estimates.clone(),
        ..Default::default()
    }
}

struct Bench {
    clock: Pulse,
    common: f64,
}

impl Bench {
    fn new(stage: &StageSimulations) -> Self {
        let package = stage.fixtures[0].testbench.as_option().unwrap();
        let top = package
            .modules
            .iter()
            .find(|m| m.name == package.top)
            .unwrap();
        let Some(module::Body::Netlist(netlist)) = &top.body else {
            panic!("a testbench")
        };
        let source = |name| {
            let device = netlist.devices.iter().find(|d| d.name == name).unwrap();
            let Some(device::Kind::VoltageSource(v)) = &device.kind else {
                panic!("a voltage")
            };
            v.value.as_option().unwrap()
        };
        let Some(source_value::Transient::Pulse(clock)) = &source("VCLK").transient else {
            panic!("a clock")
        };
        assert_eq!(clock.pulsed, source("VDD").dc);
        let common = source("VINP").dc;
        assert_eq!(common, source("VINN").dc);
        Self {
            clock: (**clock).clone(),
            common,
        }
    }

    /// The comparator library's stepped stimulus. Change a quarter period
    /// into reset over one clock edge, with the original input common mode.
    fn drive(&self, stage: &mut StageSimulations, grid: &[i32], refinement: f64) {
        let sim = stage.simulations[0].simulation.get_or_insert_default();
        let clk = &self.clock;
        let inputs: Vec<_> = grid
            .iter()
            .flat_map(|&x| {
                let v = f64::from(x) * UV * 1e-6;
                [0.010, v, -0.010, v]
            })
            .collect();
        for drive in &mut sim.drives {
            let sign = match drive.source.as_str() {
                "VINP" => 1.0,
                "VINN" => -1.0,
                _ => panic!("a differential input"),
            };
            let value = drive.value.get_or_insert_default();
            value.dc = self.common + sign * inputs[0] / 2.0;
            let Some(source_value::Transient::Pwl(pwl)) = &mut value.transient else {
                panic!("PWL drive")
            };
            pwl.points = vec![Point {
                value: value.dc,
                ..Default::default()
            }];
            for (i, pair) in inputs.windows(2).enumerate() {
                let change = (i + 1) as f64 * clk.period_s + clk.period_s / 4.0;
                for (time_s, input) in [(change, pair[0]), (change + clk.rise_s, pair[1])] {
                    pwl.points.push(Point {
                        time_s,
                        value: self.common + sign * input / 2.0,
                        ..Default::default()
                    });
                }
            }
        }
        let Some(analysis::Kind::Tran(tran)) = &mut sim.analyses[0].kind else {
            panic!("a transient")
        };
        tran.stop.get_or_insert_default().value = Some(clk.period_s * inputs.len() as f64);
        *tran
            .max_step
            .get_or_insert_default()
            .value
            .as_mut()
            .unwrap() /= refinement;
    }

    /// Evaluate at the bench's deadline, one edge before the clock falls.
    /// Never assign a polarity to an unresolved output.
    fn read(&self, args: &Args, pdk: &str, stage: &StageSimulations, count: usize) -> Vec<[i8; 2]> {
        let root = directory(&format!("boundary_{pdk}"));
        let (stages, _, sessions) = compiled_and_solved(args, pdk, stage, &root);
        assert_eq!(sessions.len(), 1);
        let found = result(&stages, 0);
        let [analysis] = found.analyses.as_slice() else {
            panic!("one transient")
        };
        let plot = analysis.plot.as_option().unwrap();
        let path = root
            .join("ordinary_results_0")
            .join(&plot.session)
            .join(&plot.file);
        // SAFETY: this serial test reads its own closed plot. All maps
        // are dropped before the next solve reuses this directory.
        let waves = unsafe { Waveforms::open(&path) }.unwrap();
        let values = |index: u32| match waves.vector(index as usize).unwrap() {
            Values::Real(real) => real.to_vec(),
            Values::Complex { .. } => panic!("a real transient"),
        };
        let net = |name: &str| {
            let v = analysis.voltages.iter().find(|v| v.name == name).unwrap();
            values(v.values.vector.unwrap())
        };
        let t = values(analysis.sweep.vector.unwrap());
        assert!(t.windows(2).all(|p| p[0] < p[1]));
        let p = net("outp");
        let n = net("outn");
        let clk = &self.clock;
        let decision = |k: usize| {
            let end = clk.delay_s + k as f64 * clk.period_s + clk.width_s;
            let i = t.partition_point(|&time| time < end);
            let u = (end - t[i - 1]) / (t[i] - t[i - 1]);
            let diff = |j: usize| p[j] - n[j];
            let d = diff(i - 1) + u * (diff(i) - diff(i - 1));
            assert!(d.is_finite());
            if d.abs() < clk.pulsed / 2.0 {
                0
            } else {
                d.signum() as i8
            }
        };
        (0..count)
            .map(|i| {
                std::array::from_fn(|h| {
                    let k = 4 * i + 2 * h;
                    assert_eq!(
                        decision(k),
                        HISTORY[h],
                        "history did not resolve at cycle {k}"
                    );
                    decision(k + 1)
                })
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug)]
struct Bracket {
    lo: i32,
    hi: i32,
}

impl Bracket {
    fn midpoint(self) -> f64 {
        f64::from(self.lo + self.hi) * UV / 2.0
    }
}

fn bracket(grid: &[i32], decisions: &[[i8; 2]], h: usize, step: i32) -> Bracket {
    assert!(
        decisions.windows(2).all(|p| p[0][h] <= p[1][h]),
        "nonmonotone response {decisions:?}"
    );
    let a = decisions
        .iter()
        .rposition(|d| d[h] == -1)
        .expect("a negative decision");
    let b = decisions
        .iter()
        .position(|d| d[h] == 1)
        .expect("a positive decision");
    assert_eq!(grid[a + 1] - grid[a], step, "unresolved negative edge");
    assert_eq!(grid[b] - grid[b - 1], step, "unresolved positive edge");
    Bracket {
        lo: grid[a],
        hi: grid[b],
    }
}

/// Across every reduction, history and numerical setting, refine both
/// edges of the transition. A single union keeps each entire history
/// identical, even where an edge has shifted beyond another's bracket.
fn scan(args: &Args, pdk: &str, base: &StageSimulations, factors: &[f64]) {
    let bench = Bench::new(base);
    let policies = methods(
        args,
        &[
            Method::Threshold,
            Method::Bounded,
            Method::Guarded,
            Method::Ladder,
            Method::Matched,
        ],
    );
    let variants: Vec<_> = policies
        .iter()
        .map(|&method| {
            let mut stage = base.clone();
            let stats = apply(&mut stage, method);
            println!("{method:?} {} cards {} nodes", stats.cards, stats.nodes);
            stage
        })
        .collect();
    // Cover the spec's ±1.5 mV offset guard with a ±2 mV scan. Then
    // divide each edge interval into eighths twice, adding a guard
    // sample at either side in case the new preceding cycles matter.
    let mut grid: Vec<_> = (-5..=5).map(|i| i * 64).collect();
    for step in [64, 8, 1] {
        let mut next = BTreeSet::new();
        println!(
            "scan step {} uV, grid in ticks of {UV} uV {grid:?}",
            f64::from(step) * UV
        );
        for &factor in factors {
            let mut scans: Vec<Vec<[i8; 2]>> = Vec::new();
            let mut reference = None;
            for (index, name) in policies.iter().enumerate() {
                let decisions =
                    if let Some(i) = variants[..index].iter().position(|v| v == &variants[index]) {
                        println!("{name:?} has the same circuit as {:?}", policies[i]);
                        scans[i].clone()
                    } else {
                        let mut stage = variants[index].clone();
                        bench.drive(&mut stage, &grid, factor);
                        bench.read(args, pdk, &stage, grid.len())
                    };
                let pair = [0, 1].map(|h| bracket(&grid, &decisions, h, step));
                if step != 1 {
                    let finer = step / 8;
                    for edge in pair {
                        for start in [edge.lo, edge.hi - step] {
                            for i in -1..=9 {
                                next.insert(start + i * finer);
                            }
                        }
                    }
                }
                let baseline = reference.get_or_insert(pair);
                let changes = scans.first().map_or(0, |baseline| {
                    decisions
                        .iter()
                        .flatten()
                        .zip(baseline.iter().flatten())
                        .filter(|(a, b)| a != b)
                        .count()
                });
                println!(
                    "max step /{factor} {name:?} changed {changes} of {} probes",
                    2 * grid.len()
                );
                for (h, edge) in pair.iter().enumerate() {
                    let mid = edge.midpoint();
                    let lo = f64::from(edge.lo) * UV;
                    let hi = f64::from(edge.hi) * UV;
                    let shift = mid - baseline[h].midpoint();
                    // Regression budget on these fixtures only. A narrow
                    // midpoint agreement can hide a wider undecided region.
                    if step == 1 && matches!(name, Method::Ladder | Method::Matched) {
                        assert!(edge.lo.abs_diff(baseline[h].lo) <= 2);
                        assert!(edge.hi.abs_diff(baseline[h].hi) <= 2);
                    }
                    println!(
                        "  after {:+} mV [{lo:+}, {hi:+}] uV midpoint {mid:+} uV shift {shift:+} uV",
                        HISTORY[h] * 10
                    );
                }
                scans.push(decisions);
            }
        }
        grid = next.into_iter().collect();
    }
}

fn main() {
    let args = arguments();
    let factors: &[f64] = match args.get("mode").map(Vec::as_slice) {
        None => &[1.0, 4.0],
        Some([mode]) if mode == "planned" => &[1.0],
        _ => panic!("expected --mode=planned or no mode"),
    };
    let pdks = args.get("only-pdk").unwrap_or(&args["pdk"]);
    for pdk in pdks {
        assert!(args["pdk"].contains(pdk), "unknown PDK {pdk}");
        let plan = build_decode::decode(&fs::read(of(&args, "stage", pdk)).unwrap()).unwrap();
        for (corner, temp, cm) in [("tt", 27., 0.5), ("ss", -40., 0.8)] {
            println!("{pdk} {corner} {temp} C common mode {cm} VDD");
            scan(&args, pdk, &threshold(&plan, corner, temp, cm), factors);
        }
    }
}
