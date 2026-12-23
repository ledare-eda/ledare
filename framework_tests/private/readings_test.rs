// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The voltage at a device's terminal on real blocks' fixtures, before
//! layout and after, compiled by `ngspice_compile`, solved by the kernel and
//! decoded by the runner's decoder (proposals/done/names_and_terminals.md, step
//! 5; decisions/netlists_and_simulation.md, "A voltage at a device's terminal
//! or an instance's port is a reading of weighted nodes, ..."):
//!
//! - **The StrongARM on sky130A,** its decisions' fixture of its pools' first
//!   rounds, through the first rising edge of the clock:
//!   - M0's gate, of four fingers on the clock, a port's net routed to them:
//!     before layout the testbench's `clk`, to the bit; after, the mean of
//!     its fingers' gate nodes, each a node of `clk`'s wiring of weight 1/4,
//!     which cross half the supply at different times, the mean among them,
//!     held against each finger's trace.
//!   - M0's source, on the fixture's ground: before layout 0 V, no vector;
//!     after, its fingers' source nodes, each of weight 1/4, a node on the
//!     ground's port 0 V with its weight.
//!   - MD9's drain and its source, on one net: before layout the net
//!     `M1.d`'s vector; after, both channel pins of each finger, one reading
//!     of the two, as a mean of both channel pins.
//! - **The OTA's `in_use` follower on each PDK,** its operating point: M3's
//!   gate and its drain, diode-connected on `x`, one net's vector before
//!   layout, to the bit; after, held apart, the gate's nodes and the drain's
//!   differing, of the voltage that the drain's current drops across its
//!   wiring.
//!
//! Its arguments (`spec_solved_testing`): `--schematic=<name>=<path>` and
//! `--postlayout=<name>=<path>`, the StrongARM's pools' first rounds' files
//! on sky130A, and `--first=<name>=<path>` and `--extracted=<name>=<path>`,
//! the OTA's on each PDK.

use std::collections::BTreeMap;
use std::path::Path;

use buffa::MessageField;
use compile_rust_proto::ledare::sim::{Analysis, Fixture, Simulation, Tran, analysis, tran};
use protocol_rust_proto::ledare::measurements::{AnalysisResult, CompileInputs};
use quantity_rust_proto::ledare::Quantity;
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use waveforms_read::{Values, Waveforms};

use spec_solved_testing::{arguments, compile_inputs, compiled_and_solved, directory, result};

/// A reading as the decoder gives it: each term's node, as its vector's
/// label names it, none of the testbench's ground, its weight and its
/// values; and their weighted sum, as `Result.v` reads it.
struct Read {
    terms: Vec<(Option<String>, f64, Vec<f64>)>,
    sum: Vec<f64>,
}

impl Read {
    /// Its nodes' names, of the vectors' labels, `clk.t3` of
    /// `v(DUT/clk.t3)`, `clk` of `v(clk)`, each once, sorted; none of the
    /// ground.
    fn nodes(&self) -> Vec<String> {
        let mut found: Vec<String> = self
            .terms
            .iter()
            .filter_map(|(node, _, _)| node.clone())
            .collect();
        found.sort();
        found.dedup();
        found
    }

    /// Its terms' weights.
    fn weights(&self) -> Vec<f64> {
        self.terms.iter().map(|(_, weight, _)| *weight).collect()
    }
}

/// The node that `label`, a voltage's, names: the last part of its path,
/// `clk.t3` of `v(DUT/clk.t3)`.
fn node_of(label: &str) -> String {
    let path = label
        .strip_prefix("v(")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("{label}: no voltage's label"));
    path.rsplit('/').next().expect("a part").to_string()
}

/// The readings of `analysis`, by their leaves, `M0.g`, read of its plot in
/// `root`'s results: each a probe's result of terms.
fn readings(root: &Path, analysis: &AnalysisResult) -> BTreeMap<String, Read> {
    let plot = analysis.plot.as_option().expect("a plot");
    let path = root
        .join("ordinary_results_0")
        .join(&plot.session)
        .join(&plot.file);
    // SAFETY: the test's own file, which nothing modifies while it reads it.
    let waveforms = unsafe { Waveforms::open(&path) }.expect("the plot");
    let values = |index: usize| -> Vec<f64> {
        match waveforms.vector(index).expect("its values") {
            Values::Real(real) => real.to_vec(),
            Values::Complex { .. } => panic!("a real plot"),
        }
    };
    let mut found = BTreeMap::new();
    for probe in &analysis.probes {
        if probe.terms.is_empty() {
            continue;
        }
        let mut terms = Vec::new();
        let mut sum: Option<Vec<f64>> = None;
        for term in &probe.terms {
            let Some(index) = term.values.as_option().and_then(|values| values.vector) else {
                terms.push((None, term.weight, Vec::new()));
                continue;
            };
            let index = index as usize;
            let read = values(index);
            let scaled: Vec<f64> = read.iter().map(|value| term.weight * value).collect();
            sum = Some(match sum {
                None => scaled,
                Some(mut sum) => {
                    for (to, from) in sum.iter_mut().zip(&scaled) {
                        *to += from;
                    }
                    sum
                }
            });
            terms.push((
                Some(node_of(&waveforms.vectors()[index].name)),
                term.weight,
                read,
            ));
        }
        let points = plot.points as usize;
        found.insert(
            probe.net.clone(),
            Read {
                terms,
                sum: sum.unwrap_or_else(|| vec![0.0; points]),
            },
        );
    }
    found
}

/// The values of the testbench's net `net` of `analysis`, read of its plot
/// in `root`'s results.
fn net(root: &Path, analysis: &AnalysisResult, net: &str) -> Vec<f64> {
    let plot = analysis.plot.as_option().expect("a plot");
    let path = root
        .join("ordinary_results_0")
        .join(&plot.session)
        .join(&plot.file);
    // SAFETY: the test's own file, which nothing modifies while it reads it.
    let waveforms = unsafe { Waveforms::open(&path) }.expect("the plot");
    let found = analysis
        .voltages
        .iter()
        .find(|found| found.name == net)
        .unwrap_or_else(|| panic!("no net {net}"));
    let index = found
        .values
        .as_option()
        .and_then(|values| values.vector)
        .expect("its vector") as usize;
    match waveforms.vector(index).expect("its values") {
        Values::Real(real) => real.to_vec(),
        Values::Complex { .. } => panic!("a real plot"),
    }
}

/// The time at which `values`, of `times`, first rises through `level`,
/// interpolated between its points.
fn crossing(times: &[f64], values: &[f64], level: f64) -> f64 {
    for at in 1..values.len() {
        let (before, after) = (values[at - 1], values[at]);
        if before < level && after >= level {
            let share = (level - before) / (after - before);
            return times[at - 1] + share * (times[at] - times[at - 1]);
        }
    }
    panic!("no crossing of {level} V");
}

/// The first call of `inputs` on sample 0, its fixture and the stage's
/// simulation of it, with no simulation yet.
fn first_call(inputs: &CompileInputs) -> (Fixture, StageSimulation) {
    let call = inputs
        .calls
        .iter()
        .find(|call| call.condition.as_option().is_some_and(|c| c.sample == 0))
        .expect("a call of sample 0");
    let fixture = inputs.fixtures[&call.fixture].clone();
    let planned = StageSimulation {
        invocation: call.id.clone(),
        position: 0,
        fixture: 0,
        condition: call.condition.clone(),
        ..Default::default()
    };
    (fixture, planned)
}

fn seconds(value: f64) -> MessageField<Quantity, buffa::Inline<Quantity>> {
    MessageField::some(Quantity {
        value: Some(value),
        unit: Some("s".to_string()),
        ..Default::default()
    })
}

/// The supply of `fixture`'s testbench, the DC value of its source `VDD`.
fn supply(fixture: &Fixture) -> f64 {
    use circuit_rust_proto::ledare::{device, module};
    let package = fixture.testbench.as_option().expect("a testbench");
    let top = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("its top");
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("a testbench of a netlist");
    };
    netlist
        .devices
        .iter()
        .find_map(|found| match &found.kind {
            Some(device::Kind::VoltageSource(source)) if found.name == "VDD" => {
                source.value.as_option().map(|value| value.dc)
            }
            _ => None,
        })
        .expect("VDD")
}

/// What a run of the StrongARM's decisions' fixture gives: its readings,
/// by their leaves, its transient's time, the testbench's `clk` and the
/// supply.
struct Run {
    readings: BTreeMap<String, Read>,
    times: Vec<f64>,
    clk: Vec<f64>,
    vdd: f64,
}

/// The StrongARM's readings on sky130A, before layout and after.
fn strongarm(arguments: &BTreeMap<String, Vec<String>>) {
    let pdk = "sky130A";
    let tran = Analysis {
        kind: Some(analysis::Kind::Tran(Box::new(Tran {
            step: seconds(1e-12),
            stop: seconds(2.5e-9),
            max_step: seconds(1e-12),
            method: tran::Method::TRAPEZOIDAL.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let simulation = Simulation {
        analyses: vec![tran],
        readings: ["DUT/M0.g", "DUT/M0.s", "DUT/MD9.d", "DUT/MD9.s"]
            .map(String::from)
            .to_vec(),
        ..Default::default()
    };
    let mut read: BTreeMap<&str, Run> = BTreeMap::new();
    for key in ["schematic", "postlayout"] {
        let inputs = compile_inputs(
            arguments,
            key,
            pdk,
            "comparator_cycles_compile_inputs.binpb",
        );
        let (fixture, planned) = first_call(&inputs);
        let vdd = supply(&fixture);
        let simulations = StageSimulations {
            fixtures: vec![fixture],
            simulations: vec![StageSimulation {
                simulation: MessageField::some(simulation.clone()),
                ..planned
            }],
            ..Default::default()
        };
        let root = directory(&format!("readings_strongarm_{key}"));
        let (stages, _, _) = compiled_and_solved(arguments, pdk, &simulations, &root);
        let found = result(&stages, 0);
        let [analysis] = found.analyses.as_slice() else {
            panic!("{key}: one analysis");
        };
        let times = analysis
            .sweep
            .as_option()
            .and_then(|sweep| sweep.vector)
            .map(|index| {
                let plot = analysis.plot.as_option().expect("a plot");
                let path = root
                    .join("ordinary_results_0")
                    .join(&plot.session)
                    .join(&plot.file);
                // SAFETY: the test's own file.
                let waveforms = unsafe { Waveforms::open(&path) }.expect("the plot");
                match waveforms.vector(index as usize).expect("time") {
                    Values::Real(real) => real.to_vec(),
                    Values::Complex { .. } => panic!("a real time"),
                }
            })
            .expect("the transient's time");
        let clk = net(&root, analysis, "clk");
        read.insert(
            key,
            Run {
                readings: readings(&root, analysis),
                times,
                clk,
                vdd,
            },
        );
    }

    // Before layout: each the net that it is on, to the bit, of the
    // testbench's own net through the block's port, or 0 V on its ground.
    let Run {
        readings: before,
        clk,
        ..
    } = &read["schematic"];
    assert_eq!(before["M0.g"].nodes(), ["clk"]);
    assert_eq!(before["M0.g"].weights(), [1.0]);
    assert_eq!(&before["M0.g"].sum, clk, "M0's gate is clk before layout");
    assert_eq!(before["M0.s"].terms.len(), 1);
    assert!(
        before["M0.s"].terms[0].0.is_none(),
        "M0's source on the ground"
    );
    assert!(before["M0.s"].sum.iter().all(|value| *value == 0.0));
    assert_eq!(before["MD9.d"].nodes(), ["M1.d"]);
    assert_eq!(before["MD9.d"].sum, before["MD9.s"].sum);

    // After layout: M0's gate is the mean of its four fingers' gate nodes,
    // each a node of clk's wiring, which cross half the supply at different
    // times, the mean among them.
    let Run {
        readings: after,
        times,
        vdd,
        ..
    } = &read["postlayout"];
    let gate = &after["M0.g"];
    assert_eq!(gate.weights(), [0.25; 4], "M0's four fingers");
    for node in gate.nodes() {
        assert!(
            node == "clk" || node.starts_with("clk."),
            "M0's gate's node {node} isn't of clk's wiring"
        );
    }
    let traces: Vec<&Vec<f64>> = gate.terms.iter().map(|(_, _, values)| values).collect();
    let mean: Vec<f64> = (0..times.len())
        .map(|at| traces.iter().map(|trace| trace[at]).sum::<f64>() / traces.len() as f64)
        .collect();
    let off = gate
        .sum
        .iter()
        .zip(&mean)
        .map(|(read, mean)| (read - mean).abs())
        .fold(0.0f64, f64::max);
    assert!(
        off < 1e-12,
        "M0's gate within {off:e} V of its fingers' mean"
    );
    let half = vdd / 2.0;
    let crossings: Vec<f64> = traces
        .iter()
        .map(|trace| crossing(times, trace, half))
        .collect();
    let (earliest, latest) = crossings
        .iter()
        .fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(*at), high.max(*at))
        });
    let read_crossing = crossing(times, &gate.sum, half);
    println!(
        "M0's gate after layout: its fingers {:?} cross half the supply from {earliest:.4e} s \
         to {latest:.4e} s, their mean at {read_crossing:.4e} s",
        gate.nodes()
    );
    assert!(
        latest > earliest,
        "M0's fingers' gates cross at {crossings:?}, at one time"
    );
    assert!(
        (earliest..=latest).contains(&read_crossing),
        "M0's gate crosses at {read_crossing:e}, outside its fingers' {crossings:?}"
    );

    // M0's source: its fingers', each of weight 1/4, a node on the
    // ground's port 0 V with its weight.
    let source = &after["M0.s"];
    assert_eq!(source.weights(), [0.25; 4], "M0's four fingers' sources");
    for (node, _, values) in &source.terms {
        if node.is_none() {
            assert!(values.is_empty());
        }
    }

    // MD9's drain and source, on one net: one reading of both channel pins
    // of each finger, its nodes of M1.d's wiring.
    let (drain, source) = (&after["MD9.d"], &after["MD9.s"]);
    assert_eq!(drain.nodes(), source.nodes());
    assert_eq!(drain.weights(), source.weights());
    assert_eq!(drain.sum, source.sum);
    let count = drain.terms.len();
    assert!(count >= 2 && count % 2 == 0, "MD9: {count} terms");
    for node in drain.nodes() {
        assert!(
            node == "M1.d" || node.starts_with("M1.d."),
            "MD9's drain's node {node} isn't of M1.d's wiring"
        );
    }
}

/// The OTA's `in_use` follower on `pdk`: M3's gate and drain, one net
/// before layout, apart after it.
fn ota(arguments: &BTreeMap<String, Vec<String>>, pdk: &str) {
    let op = Analysis {
        kind: Some(analysis::Kind::Op(Box::default())),
        ..Default::default()
    };
    let simulation = Simulation {
        analyses: vec![op],
        readings: ["DUT/M3.g", "DUT/M3.d"].map(String::from).to_vec(),
        ..Default::default()
    };
    let mut read = BTreeMap::new();
    for key in ["first", "extracted"] {
        // The `in_use` follower, which the OTA's `loop` measures on alone.
        let inputs = compile_inputs(arguments, key, pdk, "loop_gain_compile_inputs.binpb");
        assert_eq!(inputs.fixtures.len(), 1, "{pdk}: the loop's fixtures");
        let (fixture, planned) = first_call(&inputs);
        let simulations = StageSimulations {
            fixtures: vec![fixture],
            simulations: vec![StageSimulation {
                simulation: MessageField::some(simulation.clone()),
                ..planned
            }],
            ..Default::default()
        };
        let root = directory(&format!("readings_ota_{pdk}_{key}"));
        let (stages, _, _) = compiled_and_solved(arguments, pdk, &simulations, &root);
        let found = result(&stages, 0);
        let [analysis] = found.analyses.as_slice() else {
            panic!("{pdk} {key}: one analysis");
        };
        read.insert(key, readings(&root, analysis));
    }
    let before = &read["first"];
    assert_eq!(before["M3.g"].nodes(), ["x"], "{pdk}");
    assert_eq!(before["M3.g"].sum, before["M3.d"].sum, "{pdk}: one net");
    let after = &read["extracted"];
    let (gate, drain) = (&after["M3.g"], &after["M3.d"]);
    println!(
        "{pdk}: M3's gate {:?} at {:.9} V, its drain {:?} at {:.9} V after layout",
        gate.nodes(),
        gate.sum[0],
        drain.nodes(),
        drain.sum[0]
    );
    assert_ne!(
        gate.nodes(),
        drain.nodes(),
        "{pdk}: M3's gate and drain apart"
    );
    assert_ne!(gate.sum, drain.sum, "{pdk}: M3's gate and drain apart");
    for node in gate.nodes().iter().chain(&drain.nodes()) {
        assert!(
            node == "x" || node.starts_with("x."),
            "{pdk}: M3's node {node} isn't of x's wiring"
        );
    }
}

fn main() {
    let arguments = arguments();
    strongarm(&arguments);
    for pdk in &arguments["pdk"] {
        ota(&arguments, pdk);
    }
}
