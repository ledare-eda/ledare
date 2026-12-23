// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Wiring taken out of real blocks' extractions on gf180mcuD
//! (`ledare.sim.WiringAblation`; decisions/netlists_and_simulation.md, "A
//! simulation's condition can leave out part of one extracted block's wiring,
//! ...").
//!
//! - **The cards.** The compile program's edit gives the cards that this file's
//!   own does ([`by_hand`]), which shares nothing with it: it reads each node's
//!   net off the node's name, where the program follows the resistors from the
//!   schematic's nets. Of the StrongARM with all of its wiring and as its
//!   target reduces it, of the mirror bank and of the CDAC: one class of
//!   capacitance, nets made one node each, both at once, and all of the wiring.
//!   And of the StrongARM placed twice, with one of the two ablated.
//! - **The figures,** by the simulator's two programs: the StrongARM's second
//!   decision without the capacitance between its outputs is that of the cards
//!   edited by hand, and sooner than with it. The CDAC without capacitance, whose
//!   `vss` then has no card left, is the ideal divider of its capacitors. The
//!   mirror bank's operating point without any wiring is that of the cards
//!   edited by hand.
//!
//! Its arguments (`spec_solved_testing`): `--stage=<specimen>=<path>`, the
//! simulations of each pool's first stage. It prints the figures.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use buffa::MessageField;
use circuit_rust_proto::ledare::cards::{Card, card::Element};
use circuit_rust_proto::ledare::{Cards, Module, Netlist, device, module, source_value};
use compile_rust_proto::ledare::sim::{Condition, Fixture, WiringAblation, wiring_ablation::Pair};
use protocol_rust_proto::ledare::measurements::{AnalysisResult, Named};
use sim_compile::ablation;
use sim_compile::adapt::{ExtractedFixture, extract_fixture};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_solved_testing::{arguments, compiled_and_solved, directory, of, result};
use waveforms_read::{Values, Waveforms};

/// The net of a node of an extraction, by its name: a tap is its net's name, a
/// dot, a letter and a number.
fn net(node: &str) -> &str {
    match node.rsplit_once('.') {
        Some((net, tap))
            if tap.len() > 1
                && tap.starts_with(|c: char| c.is_ascii_lowercase())
                && tap[1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            net
        }
        _ => node,
    }
}

/// What a case takes out: the capacitors between a net of one list and a net
/// of the other, and the nets that it makes one node each.
struct Case {
    capacitance: Vec<(Vec<String>, Vec<String>)>,
    resistance: Vec<String>,
}

impl Case {
    fn new(capacitance: &[(&[&str], &[&str])], resistance: &[&str]) -> Case {
        let owned = |nets: &[&str]| nets.iter().map(|net| net.to_string()).collect();
        Case {
            capacitance: (capacitance.iter())
                .map(|(a, b)| (owned(a), owned(b)))
                .collect(),
            resistance: owned(resistance),
        }
    }

    fn message(&self) -> WiringAblation {
        WiringAblation {
            instance: "DUT".to_string(),
            capacitance: (self.capacitance.iter())
                .map(|(a, b)| Pair {
                    a: a.clone(),
                    b: b.clone(),
                    ..Default::default()
                })
                .collect(),
            resistance: self.resistance.clone(),
            ..Default::default()
        }
    }
}

/// `cards` without what `case` takes out, edited by the names of their nodes.
/// Capacitors that become parallel stay apart.
fn by_hand(cards: &Cards, case: &Case) -> Cards {
    let mut edited = Vec::new();
    for card in &cards.cards {
        let mut card = card.clone();
        let nets = match card.element.as_mut().expect("an element") {
            Element::Device(device) => &mut device.nets,
            Element::Resistor(ideal) => &mut ideal.nets,
            Element::Capacitor(ideal) => {
                let (p, q) = (net(&ideal.nets[0]), net(&ideal.nets[1]));
                let has = |side: &[String], net: &str| side.iter().any(|found| found == net);
                if (case.capacitance.iter())
                    .any(|(a, b)| has(a, p) && has(b, q) || has(a, q) && has(b, p))
                {
                    continue;
                }
                &mut ideal.nets
            }
        };
        for node in nets.iter_mut() {
            let net = net(node).to_string();
            if case.resistance.contains(&net) {
                *node = net;
            }
        }
        if nets.len() == 2 && nets[0] == nets[1] {
            continue;
        }
        edited.push(card);
    }
    Cards {
        cards: edited,
        ..Default::default()
    }
}

/// A circuit's cards, but for their order and for how parallel capacitors are
/// written: its devices, its resistors, and the capacitance between each two
/// nodes, in farads.
#[derive(Debug, PartialEq)]
struct Circuit {
    devices: Vec<Card>,
    resistors: BTreeSet<(String, [String; 2], String)>,
    capacitance: BTreeMap<[String; 2], f64>,
}

impl Circuit {
    fn of(cards: &Cards) -> Circuit {
        let mut found = Circuit {
            devices: Vec::new(),
            resistors: BTreeSet::new(),
            capacitance: BTreeMap::new(),
        };
        let ends = |nets: &[String]| {
            let mut ends = [nets[0].clone(), nets[1].clone()];
            ends.sort();
            ends
        };
        for card in &cards.cards {
            match card.element.as_ref().expect("an element") {
                Element::Device(_) => found.devices.push(card.clone()),
                Element::Resistor(r) => {
                    let new = (card.name.clone(), ends(&r.nets), r.value.clone());
                    assert!(found.resistors.insert(new), "{} twice", card.name);
                }
                Element::Capacitor(c) => {
                    let farads = circuit_cards::number(&c.value, 0).expect("a value");
                    *found.capacitance.entry(ends(&c.nets)).or_insert(0.0) += farads;
                }
            }
        }
        found
    }

    /// Holds it to `expected`, each capacitance within the rounding of a sum.
    fn assert_is(&self, expected: &Circuit, what: &str) {
        assert_eq!(self.devices, expected.devices, "{what}: devices");
        assert_eq!(self.resistors, expected.resistors, "{what}: resistors");
        let pairs = |circuit: &Circuit| circuit.capacitance.keys().cloned().collect::<Vec<_>>();
        assert_eq!(pairs(self), pairs(expected), "{what}: capacitors");
        for (pair, farads) in &self.capacitance {
            let by_hand = expected.capacitance[pair];
            assert!(
                (farads - by_hand).abs() <= 1e-12 * by_hand,
                "{what}: {pair:?} {farads} F, {by_hand} F by hand"
            );
        }
    }
}

fn netlist(module: &Module) -> &Netlist {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => netlist,
        _ => panic!("{} has no netlist", module.name),
    }
}

fn cards(module: &Module) -> &Cards {
    match &module.body {
        Some(module::Body::Cards(cards)) => cards,
        _ => panic!("{} has no cards", module.name),
    }
}

/// The module that the testbench of `fixture` places as `instance`.
fn placed<'a>(fixture: &'a ExtractedFixture, instance: &str) -> &'a Module {
    let package = &fixture.testbench;
    let named = |name: &str| {
        (package.modules.iter())
            .find(|module| module.name == name)
            .expect("a module")
    };
    let found = (netlist(named(&package.top)).instances.iter())
        .find(|found| found.name == instance)
        .expect("an instance");
    named(&found.module)
}

/// `fixture` as the compile program ablates it by `case`.
fn ablated(fixture: &ExtractedFixture, case: &Case) -> ExtractedFixture {
    let ablation = ablation::WiringAblation::from_proto(&case.message()).expect("an ablation");
    ablation::ablated(fixture, Some(&ablation))
        .expect("ablated")
        .into_owned()
}

/// Every net of `cards`.
fn every_net(cards: &Cards) -> Vec<String> {
    (cards.cards.iter())
        .flat_map(circuit_cards::nets)
        .map(|node| net(node).to_string())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Every capacitor of `cards`, and with `resistance` every resistor too.
fn everything(cards: &Cards, resistance: bool) -> Case {
    let every = every_net(cards);
    Case {
        capacitance: vec![(every.clone(), every.clone())],
        resistance: if resistance { every } else { Vec::new() },
    }
}

/// Holds the compile program's edit of `fixture`'s DUT to this file's own, of
/// the capacitance `class`, of the nets `joined` made one node each, of both,
/// and of all of the wiring.
fn holds_the_cards(name: &str, fixture: &Fixture, class: (&[&str], &[&str]), joined: &[&str]) {
    let fixture = extract_fixture(fixture).expect("a fixture");
    let original = cards(placed(&fixture, "DUT"));
    let cases = [
        ("a class", Case::new(&[class], &[])),
        ("one node each", Case::new(&[], joined)),
        ("both", Case::new(&[class], joined)),
        ("all", everything(original, true)),
    ];
    for (what, case) in &cases {
        let what = format!("{name}, {what}");
        let expected = by_hand(original, case);
        let before = original.cards.len();
        println!("{what}: {before} cards, {} left", expected.cards.len());
        assert!(expected.cards.len() < before, "{what} takes nothing out");
        let found = ablated(&fixture, case);
        Circuit::of(cards(placed(&found, "DUT"))).assert_is(&Circuit::of(&expected), &what);
    }
    let nothing_left = Circuit::of(&by_hand(original, &cases[3].1));
    assert!(nothing_left.resistors.is_empty() && nothing_left.capacitance.is_empty());
}

/// `fixture` with its DUT's module placed again as `AGAIN`, on the same nets.
fn placed_twice(fixture: &Fixture) -> Fixture {
    let mut fixture = fixture.clone();
    let package = fixture.testbench.get_or_insert_default();
    for module in &mut package.modules {
        if module.name == package.top
            && let Some(module::Body::Netlist(netlist)) = &mut module.body
        {
            let mut again = netlist.instances[0].clone();
            assert_eq!(again.name, "DUT");
            again.name = "AGAIN".to_string();
            netlist.instances.push(again);
        }
    }
    fixture
}

/// The ablation of one of two placements leaves the other's module, and all
/// that the fixture carries of it, as they were.
fn holds_the_other_placement(fixture: &Fixture) {
    let fixture = extract_fixture(&placed_twice(fixture)).expect("a fixture");
    let original = placed(&fixture, "DUT");
    let case = Case::new(&[(&["outn", "outp"], &["outn", "outp"])], &["outn", "outp"]);
    let found = ablated(&fixture, &case);
    assert_eq!(placed(&found, "AGAIN"), original);
    let copy = placed(&found, "DUT");
    let expected = Circuit::of(&by_hand(cards(original), &case));
    Circuit::of(cards(copy)).assert_is(&expected, "placed twice");
    let places = |fixture: &ExtractedFixture, module: &Module| {
        (fixture.places.iter())
            .find(|(name, _)| *name == module.name)
            .map(|(_, places)| places.clone())
            .expect("its places")
    };
    for module in [original, copy] {
        assert_eq!(places(&found, module), places(&fixture, original));
        assert_eq!(
            found.units.get(&module.name),
            fixture.units.get(&original.name)
        );
        assert_eq!(
            found.stress_scales[&module.name],
            fixture.stress_scales[&original.name]
        );
        assert_eq!(
            found.schematics[&module.name],
            fixture.schematics[&original.name]
        );
    }
}

/// `condition` with `case` taken out.
fn without(condition: &Condition, case: &Case) -> Condition {
    Condition {
        wiring_ablation: MessageField::some(case.message()),
        ..condition.clone()
    }
}

/// `fixture` with its DUT's cards edited by hand.
fn edited(fixture: &Fixture, case: &Case) -> Fixture {
    let mut fixture = fixture.clone();
    let mut edits = 0;
    for module in &mut fixture.testbench.get_or_insert_default().modules {
        if let Some(module::Body::Cards(cards)) = &mut module.body {
            **cards = by_hand(cards, case);
            edits += 1;
        }
    }
    assert_eq!(edits, 1, "one extracted block");
    fixture
}

/// The one simulation of `stage` of the test `test` at `corner` and
/// `temperature_c` at the nominal supply without mismatch, whose own axes `at`
/// holds, and its fixture.
fn planned(
    stage: &StageSimulations,
    test: &str,
    corner: &str,
    temperature_c: f64,
    at: impl Fn(&Condition) -> bool,
) -> (StageSimulation, Fixture) {
    let found: Vec<&StageSimulation> = (stage.simulations.iter())
        .filter(|call| {
            let condition = &call.condition;
            call.invocation.starts_with(&format!("{test}/"))
                && condition.sample == 0
                && condition.corner == corner
                && condition.temperature.value == Some(temperature_c)
                && condition.supply_scale.value == Some(1.0)
                && at(condition)
        })
        .collect();
    let [call] = found.as_slice() else {
        let ids: Vec<&str> = (found.iter()).map(|c| c.invocation.as_str()).collect();
        panic!("one simulation of {test}, not {ids:?}");
    };
    (
        (*call).clone(),
        stage.fixtures[call.fixture as usize].clone(),
    )
}

/// The simulated vectors of one analysis: its sweep and each named net's or
/// source's, real or complex.
struct Read<'a> {
    analysis: AnalysisResult,
    root: &'a Path,
}

impl Read<'_> {
    fn values(&self, vector: u32) -> Vec<[f64; 2]> {
        let plot = self.analysis.plot.as_option().expect("a plot");
        let path = (self.root)
            .join("ordinary_results_0")
            .join(&plot.session)
            .join(&plot.file);
        // SAFETY: the test's own file, which nothing modifies while it reads it.
        let waveforms = unsafe { Waveforms::open(&path) }.expect("the plot");
        match waveforms.vector(vector as usize).expect("its values") {
            Values::Real(real) => real.to_vec().into_iter().map(|x| [x, 0.0]).collect(),
            Values::Complex { real, imaginary } => (real.to_vec().into_iter())
                .zip(imaginary.to_vec())
                .map(|(x, y)| [x, y])
                .collect(),
        }
    }

    fn named(&self, among: &[Named], name: &str) -> Vec<[f64; 2]> {
        let found = (among.iter())
            .find(|found| found.name == name)
            .unwrap_or_else(|| panic!("no vector of {name}"));
        self.values(found.values.vector.expect("a vector"))
    }

    fn sweep(&self) -> Vec<f64> {
        let sweep = self.values(self.analysis.sweep.vector.expect("a vector"));
        sweep.into_iter().map(|[x, _]| x).collect()
    }

    fn voltage(&self, net: &str) -> Vec<f64> {
        let found = self.named(&self.analysis.voltages, net);
        found.into_iter().map(|[x, _]| x).collect()
    }

    /// The first point of a source's current.
    fn current(&self, source: &str) -> [f64; 2] {
        self.named(&self.analysis.currents, source)[0]
    }
}

/// The source `name` of `fixture`'s testbench.
fn source<'a>(fixture: &'a Fixture, name: &str) -> &'a circuit_rust_proto::ledare::SourceValue {
    let package = fixture.testbench.as_option().expect("a testbench");
    let top = (package.modules.iter())
        .find(|module| module.name == package.top)
        .expect("its top");
    let found = (netlist(top).devices.iter())
        .find(|found| found.name == name)
        .expect("a source");
    match &found.kind {
        Some(device::Kind::VoltageSource(source)) => source.value.as_option(),
        Some(device::Kind::CurrentSource(source)) => source.value.as_option(),
        _ => None,
    }
    .expect("its value")
}

/// The time of the StrongARM's second decision, in seconds, from the middle of
/// the clock's edge to when its outputs are half the supply apart, as
/// ComparatorCycles reads it.
fn decision_time(fixture: &Fixture, read: &Read) -> f64 {
    let Some(source_value::Transient::Pulse(clock)) = &source(fixture, "VCLK").transient else {
        panic!("VCLK pulses");
    };
    let half = clock.pulsed / 2.0;
    let start = clock.delay_s + clock.period_s;
    let times = read.sweep();
    let apart: Vec<f64> = (read.voltage("outp").iter().zip(read.voltage("outn")))
        .map(|(p, n)| (p - n).abs())
        .collect();
    let first = times.partition_point(|&t| t < start);
    let at = (first + 1..times.len())
        .find(|&i| apart[i - 1] < half && apart[i] >= half)
        .expect("a decision");
    let share = (half - apart[at - 1]) / (apart[at] - apart[at - 1]);
    let crossing = times[at - 1] + share * (times[at] - times[at - 1]);
    assert!(crossing < start + clock.width_s, "decided within the cycle");
    crossing - start - clock.rise_s / 2.0
}

/// The share of its top plate's current that each of the CDAC's bottom plates
/// carries, its bits' from the least and then the dummy's: their weights, as
/// CapacitorWeights reads them.
fn weights(read: &Read) -> [f64; 6] {
    let [x, y] = read.current("VTOP").map(|part| -part);
    ["VB0", "VB1", "VB2", "VB3", "VB4", "VBD"].map(|plate| {
        let [a, b] = read.current(plate);
        (a * x + b * y) / (x * x + y * y)
    })
}

fn main() {
    let arguments = arguments();
    let stage = |name: &str| -> StageSimulations {
        build_decode::decode(&fs::read(of(&arguments, "stage", name)).expect("a stage"))
            .expect("a stage")
    };
    let common_mode = |condition: &Condition| {
        (condition.swept.iter())
            .any(|axis| axis.name == "common_mode" && axis.quantity.value == Some(0.8))
    };
    let decisions = |name: &str| planned(&stage(name), "decisions", "ss", 125.0, common_mode);
    let (decision, strongarm) = decisions("strongarm");
    let (linearity, cdac) = planned(&stage("cdac"), "linearity", "tt", 27.0, |_| true);
    let (ratios, bank) = planned(&stage("mirror_bank"), "ratios", "tt", 27.0, |_| true);

    let dut = |fixture: &Fixture| {
        let fixture = extract_fixture(fixture).expect("a fixture");
        cards(placed(&fixture, "DUT")).clone()
    };
    let outputs: (&[&str], &[&str]) = (&["outn", "outp"], &["outn", "outp"]);
    holds_the_cards("the StrongARM", &strongarm, outputs, &["outn", "outp"]);
    let (_, reduced) = decisions("strongarm_reduced");
    assert!(dut(&reduced).cards.len() < dut(&strongarm).cards.len());
    holds_the_cards(
        "the reduced StrongARM",
        &reduced,
        outputs,
        &["outn", "outp"],
    );
    holds_the_cards("the mirror bank", &bank, (&["outa"], &["vss"]), &["vss"]);
    holds_the_cards("the CDAC", &cdac, (&["top"], &["vss"]), &["top"]);
    holds_the_other_placement(&strongarm);

    // Every simulation in one stage, by its position.
    let coupling = Case::new(&[outputs], &[]);
    let capacitance = everything(&dut(&cdac), false);
    let left = by_hand(&dut(&cdac), &capacitance);
    assert!(!every_net(&left).contains(&"vss".to_string()));
    let wiring = everything(&dut(&bank), true);
    let fixtures = vec![
        strongarm.clone(),
        edited(&strongarm, &coupling),
        cdac.clone(),
        bank.clone(),
        edited(&bank, &wiring),
    ];
    let simulations = [
        (&decision, 0, None),
        (&decision, 0, Some(&coupling)),
        (&decision, 1, None),
        (&linearity, 2, None),
        (&linearity, 2, Some(&capacitance)),
        (&ratios, 3, None),
        (&ratios, 3, Some(&wiring)),
        (&ratios, 4, None),
    ];
    let simulations = (0u32..)
        .zip(simulations)
        .map(|(position, (call, fixture, case))| StageSimulation {
            invocation: "ablated".to_string(),
            position,
            fixture,
            condition: MessageField::some(match case {
                Some(case) => without(&call.condition, case),
                None => (*call.condition).clone(),
            }),
            simulation: call.simulation.clone(),
            ..Default::default()
        })
        .collect();
    let stage = StageSimulations {
        fixtures,
        simulations,
        ..Default::default()
    };
    let root = directory("wiring_ablation");
    let (stages, _, _) = compiled_and_solved(&arguments, "gf180mcuD", &stage, &root);
    let read = |position| Read {
        analysis: result(&stages, position).analyses.remove(0),
        root: &root,
    };

    let [all, ablated, by_hand] =
        [0, 1, 2].map(|position| 1e12 * decision_time(&strongarm, &read(position)));
    println!(
        "the StrongARM's second decision: {all:.1} ps, {ablated:.1} ps without the capacitance \
         between its outputs, {by_hand:.1} ps by hand"
    );
    assert!((ablated - by_hand).abs() < 1e-3);
    assert!(ablated < 0.95 * all);

    let [all, ablated] = [3, 4].map(|position| weights(&read(position)));
    let gain = |weights: [f64; 6]| weights.iter().sum::<f64>();
    println!(
        "the CDAC's gain: {:.6}, {:.6} without capacitance",
        gain(all),
        gain(ablated)
    );
    for (weight, units) in ablated.into_iter().zip([1.0, 2.0, 4.0, 8.0, 16.0, 1.0]) {
        assert!((weight - units / 32.0).abs() < 1e-9, "{ablated:?}");
    }
    assert!(gain(all) < 0.99);

    let reference = source(&bank, "IBIAS").dc;
    let [all, ablated, by_hand] = [5, 6, 7].map(|position| {
        let ratio = read(position).current("AA")[0] / reference;
        1e6 * (ratio / ratio.round() - 1.0)
    });
    println!(
        "the mirror bank's outa: {all:.1} ppm off, {ablated:.1} ppm without wiring, \
         {by_hand:.1} ppm by hand"
    );
    assert!((ablated - by_hand).abs() < 1e-3);
    assert!((ablated - all).abs() > 1.0);
}
