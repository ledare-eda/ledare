// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Prepare a private copy of a post-layout experiment. The DUT is flat.
//! Preserve the testbench, placement, mismatch, stress and all stimuli.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::{SourceValue, device, module};
use compile_rust_proto::ledare::sim::Fixture;
use rc_reduction::{Policy, wiring};
use simulations_rust_proto::ledare::sim::StageSimulations;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    Full,
    Shorted,
    Threshold,
    Bounded,
    Guarded,
    Interior,
    Automatic,
    Logic,
    Aggressive,
    Terminals,
    Matched,
    Mean,
    Bands,
    Ladder,
}

/// Always measure the full extraction first. Pass one or more
/// --method=... arguments to run a subset of the experiment.
pub fn methods(args: &BTreeMap<String, Vec<String>>, defaults: &[Method]) -> Vec<Method> {
    let mut result = vec![Method::Full];
    if let Some(selected) = args.get("method") {
        for name in selected {
            let method = match name.as_str() {
                "full" => Method::Full,
                "shorted" => Method::Shorted,
                "threshold" => Method::Threshold,
                "bounded" => Method::Bounded,
                "guarded" => Method::Guarded,
                "interior" => Method::Interior,
                "automatic" => Method::Automatic,
                "logic" => Method::Logic,
                "aggressive" => Method::Aggressive,
                "terminals" => Method::Terminals,
                "matched" => Method::Matched,
                "mean" => Method::Mean,
                "bands" => Method::Bands,
                "ladder" => Method::Ladder,
                _ => panic!("unknown method {name}"),
            };
            if !result.contains(&method) {
                result.push(method);
            }
        }
    } else {
        result.extend_from_slice(defaults);
    }
    result
}

#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub nodes: usize,
    pub cards: usize,
}

/// The same annotated extraction occurs in each fixture. Compute its
/// replacement once and check this assumption before using it again.
pub fn apply(stage: &mut StageSimulations, method: Method) -> Stats {
    apply_observed(stage, method, &BTreeSet::new())
}

/// Hold additional extracted nodes when a caller has separately resolved
/// the observations. The replacement alone cannot certify a loop break.
pub fn apply_observed(
    stage: &mut StageSimulations,
    method: Method,
    held: &BTreeSet<String>,
) -> Stats {
    // These comparisons read the testbench. A probe inside the DUT
    // needs its own node resolution and breaking a terminal needs its
    // wiring checked again after reduction.
    for call in &stage.simulations {
        let sim = &call.simulation;
        assert!(
            sim.probes.is_empty()
                && sim.readings.is_empty()
                && sim.saves.is_empty()
                && sim.meters.is_empty()
                && sim.kept.is_empty()
                && sim.broken.is_empty(),
            "only testbench observations supported for {}",
            call.invocation
        );
    }
    let mut cache = None;
    for fixture in &mut stage.fixtures {
        let package = fixture.testbench.get_or_insert_default();
        let mut blocks = package
            .modules
            .iter_mut()
            .filter(|m| matches!(m.body, Some(module::Body::Cards(_))));
        let dut = blocks.next().expect("an extracted block");
        assert!(blocks.next().is_none());
        let Some(module::Body::Cards(cards)) = &dut.body else {
            unreachable!()
        };
        let annotated = fixture
            .annotated
            .iter()
            .find(|m| m.module == dut.name)
            .unwrap();
        let (original, metadata, model, _) = cache.get_or_insert_with(|| {
            let fingers: BTreeMap<_, _> = annotated
                .places
                .places
                .iter()
                .map(|p| (p.instance.clone(), p.device.clone()))
                .collect();
            assert_eq!(fingers.len(), annotated.places.places.len());
            let observed = annotated
                .pins
                .iter()
                .flat_map(|p| &p.points)
                .flat_map(|p| &p.nodes)
                .map(|p| p.node.clone())
                .chain(held.iter().cloned())
                .collect();
            let source = wiring::Source {
                schematic: annotated.schematic.as_option().unwrap(),
                fingers: &fingers,
                observed: &observed,
            };
            let run = |m, guard| source.model(dut, m, guard).unwrap();
            use wiring::{
                Guard::{Matched, None as Plain},
                Method as M,
            };
            let candidate = match method {
                Method::Full => (**cards).clone(),
                Method::Shorted => run(M::Contract(Policy::Threshold(f64::MAX)), Plain),
                Method::Threshold => run(M::Contract(Policy::Threshold(10.)), Plain),
                Method::Bounded => run(M::Contract(Policy::Bounded(10.)), Plain),
                Method::Guarded => run(M::Contract(Policy::Bounded(10.)), Matched),
                Method::Interior => run(M::Interior, Plain),
                Method::Logic => {
                    assert!(held.is_empty(), "logic trial needs boundary measurements");
                    source.sizing_with_logic(dut).unwrap().cards
                }
                Method::Aggressive => {
                    let preserve = if held.is_empty() {
                        wiring::Preserve::Taps
                    } else {
                        wiring::Preserve::Wires
                    };
                    source.aggressive(dut, preserve).unwrap().cards
                }
                Method::Automatic => source.sizing(dut).unwrap().cards,
                Method::Terminals => run(M::Terminals, Plain),
                Method::Mean => run(M::Mean, Plain),
                Method::Bands => run(M::Bands, Plain),
                Method::Ladder => run(M::Ladder, Plain),
                Method::Matched => run(M::Ladder, Matched),
            };
            let stats = Stats {
                nodes: circuit_cards::nodes(dut, &candidate).len(),
                cards: candidate.cards.len(),
            };
            (dut.clone(), annotated.clone(), candidate, stats)
        });
        assert_eq!(dut, original);
        assert_eq!(annotated, metadata);
        dut.body = Some(module::Body::Cards(Box::new(model.clone())));
    }
    cache.unwrap().3
}

fn driver<'a>(fixture: &'a Fixture, name: &str) -> &'a device::Kind {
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
    driver.kind.as_ref().unwrap()
}

/// The fixture's original voltage source, before simulation overrides.
pub fn voltage<'a>(fixture: &'a Fixture, name: &str) -> &'a SourceValue {
    let device::Kind::VoltageSource(v) = driver(fixture, name) else {
        panic!("expected voltage source {name}")
    };
    v.value.as_option().unwrap()
}

/// The fixture's original current source, before simulation overrides.
pub fn current<'a>(fixture: &'a Fixture, name: &str) -> &'a SourceValue {
    let device::Kind::CurrentSource(i) = driver(fixture, name) else {
        panic!("expected current source {name}")
    };
    i.value.as_option().unwrap()
}

/// As in analysis.integral, clip each trapezoid to the measurement window.
pub fn integral(t: &[f64], y: &[f64], start: f64, end: f64) -> f64 {
    assert_eq!(t.len(), y.len());
    assert!(t[0] <= start && start < end && end <= *t.last().unwrap());
    assert!(t.windows(2).all(|p| p[0] < p[1]));
    t.windows(2)
        .zip(y.windows(2))
        .filter_map(|(x, y)| {
            let (a, b) = (x[0].max(start), x[1].min(end));
            if b <= a {
                return None;
            }
            let at = |z: f64| y[0] + (z - x[0]) / (x[1] - x[0]) * (y[1] - y[0]);
            Some(0.5 * (b - a) * (at(a) + at(b)))
        })
        .sum()
}

/// A saved waveform, linear between samples.
pub struct Trace {
    pub time: Vec<f64>,
    pub output: Vec<f64>,
}

impl Trace {
    pub fn new(time: Vec<f64>, output: Vec<f64>) -> Self {
        assert_eq!(time.len(), output.len());
        assert!(time.len() >= 2 && time.windows(2).all(|p| p[0] < p[1]));
        assert!(output.iter().all(|v| v.is_finite()));
        Self { time, output }
    }

    pub fn at(&self, t: f64) -> f64 {
        assert!(self.time[0] <= t && t <= *self.time.last().unwrap());
        let i = self.time.partition_point(|&x| x < t);
        if self.time[i] == t {
            return self.output[i];
        }
        let x = (t - self.time[i - 1]) / (self.time[i] - self.time[i - 1]);
        self.output[i - 1] + x * (self.output[i] - self.output[i - 1])
    }

    /// Maximum absolute difference over the common domain, optionally
    /// restricted to the final period. Include both ends as well as both
    /// sets of knots so a coarse time grid cannot hide the other's peak.
    pub fn peak(&self, other: &Self, since: Option<f64>) -> f64 {
        let start = since.unwrap_or_else(|| self.time[0].max(other.time[0]));
        let end = self.time.last().unwrap().min(*other.time.last().unwrap());
        assert!(start < end);
        self.time
            .iter()
            .chain(&other.time)
            .copied()
            .filter(|&t| start < t && t < end)
            .chain([start, end])
            .map(|t| (self.at(t) - other.at(t)).abs())
            .fold(0., f64::max)
    }
}
