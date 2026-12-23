// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Count cards and nodes on each block's full extraction.
//! Check the circuit from its cards, independently of any reduction map.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::cards::{Card, card::Element};
use circuit_rust_proto::ledare::{Module, Package, module};
use dut_rust_proto::ledare::dut::BlockUnderTest;
use reduction_experiment::{Method, Stats, apply, methods};
use simulations_rust_proto::ledare::sim::StageSimulations;

const DEFAULTS: &[Method] = &[
    Method::Bounded,
    Method::Guarded,
    Method::Terminals,
    Method::Mean,
    Method::Bands,
    Method::Ladder,
    Method::Matched,
    Method::Interior,
    Method::Automatic,
];

fn dut(stage: &StageSimulations) -> &Module {
    stage.fixtures[0]
        .testbench
        .modules
        .iter()
        .find(|m| circuit_cards::body(m).is_some())
        .unwrap()
}

// Each child's ports are bound to nets already counted in its parent.
// Only its local nets introduce names, e.g. XX1.mid inside X1.
fn schematic_names(source: &Package) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut todo = vec![(&source.top, String::new())];
    while let Some((name, prefix)) = todo.pop() {
        let m = source.modules.iter().find(|m| &m.name == name).unwrap();
        let Some(module::Body::Netlist(b)) = &m.body else {
            panic!("expected schematic of {name}");
        };
        for net in &b.nets {
            if prefix.is_empty() || !m.ports.iter().any(|port| port.name == *net) {
                names.insert(format!("{prefix}{net}"));
            }
        }
        for child in &b.instances {
            todo.push((&child.module, format!("{prefix}X{}.", child.name)));
        }
    }
    names
}

struct Circuit<'a> {
    net: BTreeMap<&'a str, &'a str>,
    devices: Vec<Card>,
    coupling: BTreeMap<(&'a str, &'a str), f64>,
}

fn read<'a>(module: &'a Module, names: &BTreeSet<String>) -> Circuit<'a> {
    let cards = &circuit_cards::body(module).unwrap().cards;
    let mut edges = BTreeMap::<&str, Vec<&str>>::new();
    for port in &module.ports {
        edges.entry(&port.name).or_default();
    }
    let mut seen = BTreeSet::new();
    for card in cards {
        assert!(
            seen.insert(card.name.to_ascii_lowercase()),
            "duplicate {}",
            card.name
        );
        for node in circuit_cards::nets(card) {
            edges.entry(node).or_default();
        }
        if let Some(Element::Resistor(r)) = &card.element {
            let ohms = circuit_cards::number(&r.value, 0).unwrap();
            assert!(ohms.is_finite() && ohms >= magic_netlist::LEAST_OHMS);
            let [a, b] = r.nets.as_slice() else {
                panic!("resistor terminals")
            };
            edges.entry(a).or_default().push(b);
            edges.entry(b).or_default().push(a);
        }
    }

    // Enumerate all connected components, including isolated nodes.
    // Each must carry exactly one schematic name, in both circuits.
    let mut net = BTreeMap::new();
    while let Some(&start) = edges.keys().next() {
        let mut todo = vec![start];
        let mut group = vec![];
        while let Some(node) = todo.pop() {
            if let Some(others) = edges.remove(node) {
                group.push(node);
                todo.extend(others);
            }
        }
        let mut roots = group.iter().copied().filter(|n| names.contains(*n));
        let root = roots
            .next()
            .unwrap_or_else(|| panic!("no schematic net for {start}"));
        assert!(roots.next().is_none(), "multiple schematic nets on {start}");
        net.extend(group.into_iter().map(|n| (n, root)));
    }
    for name in names {
        assert!(net.contains_key(name.as_str()), "missing net {name}");
    }

    // Keep the entire device card in order, replacing only the names
    // at its terminals with the names of the nets they connect to.
    let mut devices = vec![];
    let mut coupling = BTreeMap::new();
    for card in cards {
        match card.element.as_ref().unwrap() {
            Element::Device(_) => {
                let mut copy = card.clone();
                let Some(Element::Device(device)) = &mut copy.element else {
                    unreachable!()
                };
                for n in &mut device.nets {
                    *n = net[n.as_str()].to_owned();
                }
                devices.push(copy);
            }
            Element::Capacitor(c) => {
                let farads = circuit_cards::number(&c.value, 0).unwrap();
                assert!(farads.is_finite() && farads >= 0.);
                let [i, j] = c.nets.as_slice() else {
                    panic!("capacitor terminals")
                };
                let (a, b) = (net[i.as_str()], net[j.as_str()]);
                // A capacitor within a wire can lose both ends to the
                // same node. Only cross-net totals are conserved.
                if a != b && farads > 0. {
                    *coupling.entry((a.min(b), a.max(b))).or_default() += farads;
                }
            }
            Element::Resistor(_) => {}
        }
    }
    Circuit {
        net,
        devices,
        coupling,
    }
}

fn check(full: &Circuit, reduced: &Circuit, names: &std::collections::HashSet<String>) {
    for (node, net) in &reduced.net {
        if let Some(root) = full.net.get(node) {
            assert_eq!(root, net, "surviving node {node}");
        } else {
            // A whole group of equivalent contacts may have a fresh tap.
            let (root, slot) = node.rsplit_once(".z").expect("unexpected new node");
            assert_eq!(root, *net, "new tap on the wrong wire");
            assert!(!slot.is_empty() && slot.bytes().all(|b| b.is_ascii_digit()));
            assert_eq!(net_names::net(node, names), *net);
        }
    }
    assert_eq!(full.devices.len(), reduced.devices.len());
    for (a, b) in full.devices.iter().zip(&reduced.devices) {
        assert_eq!(a, b);
    }
    assert_eq!(full.coupling.len(), reduced.coupling.len());
    for (pair, &before) in &full.coupling {
        let after = reduced.coupling[pair];
        assert!(
            (after - before).abs() <= 1e-12 * before,
            "{pair:?} {before:e} to {after:e}"
        );
    }
}

// Reverse the lexical order of internal nodes, even on different nets.
// This involution keeps the set of occupied names and the schematic roots.
// Flip every passive too. Its orientation and identifier are immaterial.
fn reflect(cards: &mut [Card], aliases: &BTreeMap<&str, &str>) {
    for card in cards {
        let nets = match card.element.as_mut().unwrap() {
            Element::Device(d) => &mut d.nets,
            Element::Resistor(rc) | Element::Capacitor(rc) => {
                rc.nets.reverse();
                &mut rc.nets
            }
        };
        for node in nets {
            if let Some(&other) = aliases.get(node.as_str()) {
                *node = other.to_owned();
            }
        }
    }
}

fn wiring(dut: &Module, aliases: &BTreeMap<&str, &str>) -> Vec<Card> {
    let mut cards = circuit_cards::body(dut).unwrap().cards.clone();
    reflect(&mut cards, aliases);
    // Compare the ordered device list and the multiset of passive edges.
    // Sort parallel values by their literal spelling. Require exact agreement.
    for card in &mut cards {
        if let Element::Resistor(rc) | Element::Capacitor(rc) = card.element.as_mut().unwrap() {
            card.name.clear();
            rc.nets.sort();
        }
    }
    fn passive(card: &Card) -> Option<(bool, &[String], &str)> {
        let resistor = matches!(card.element, Some(Element::Resistor(_)));
        Some((
            resistor,
            circuit_cards::nets(card),
            circuit_cards::value(card)?,
        ))
    }
    cards.sort_by(|a, b| passive(a).cmp(&passive(b)));
    cards
}

fn relabel(stage: &StageSimulations, method: Method, full: &Circuit, reduced: &Module) {
    let interior: Vec<_> = full
        .net
        .iter()
        .filter_map(|(&n, &root)| (n != root).then_some(n))
        .collect();
    let aliases: BTreeMap<_, _> = interior
        .iter()
        .copied()
        .zip(interior.iter().copied().rev())
        .collect();
    let mut copy = stage.clone();
    let fixture = &mut copy.fixtures[0];
    let name = &dut(stage).name;
    let input = fixture
        .testbench
        .get_or_insert_default()
        .modules
        .iter_mut()
        .find(|m| m.name == *name)
        .unwrap();
    let Some(module::Body::Cards(cards)) = &mut input.body else {
        unreachable!()
    };
    reflect(&mut cards.cards, &aliases);
    let meta = fixture
        .annotated
        .iter_mut()
        .find(|a| a.module == *name)
        .unwrap();
    for pin in meta
        .pins
        .iter_mut()
        .flat_map(|p| &mut p.points)
        .flat_map(|p| &mut p.nodes)
    {
        if let Some(&other) = aliases.get(pin.node.as_str()) {
            pin.node = other.to_owned();
        }
    }
    apply(&mut copy, method);
    let original = wiring(reduced, &BTreeMap::new());
    let renamed = wiring(dut(&copy), &aliases);
    assert_eq!(
        original.len(),
        renamed.len(),
        "{method:?} changed size on {name}"
    );
    for (a, b) in original.iter().zip(renamed) {
        assert_eq!(*a, b, "{method:?} changed after relabeling {name}");
    }
}

fn counts(s: Stats) -> String {
    format!("{}/{}", s.nodes, s.cards)
}

fn main() {
    let mut files = BTreeSet::new();
    let mut options = BTreeMap::<String, Vec<String>>::new();
    for arg in std::env::args().skip(1) {
        if let Some(method) = arg.strip_prefix("--method=") {
            options
                .entry("method".to_owned())
                .or_default()
                .push(method.to_owned());
        } else {
            assert!(files.insert(arg));
        }
    }
    assert!(!files.is_empty());
    let methods = methods(&options, DEFAULTS);
    let mut totals = vec![Stats { nodes: 0, cards: 0 }; methods.len()];
    let runfiles = runfiles::Runfiles::create().unwrap();
    print!("{:<46}", "Specimen (nodes/cards)");
    for method in &methods {
        print!(" {:>12}", format!("{method:?}"));
    }
    println!();
    for file in &files {
        let (stem, _) = file.rsplit_once('/').unwrap();
        let name = stem
            .rsplit('/')
            .next()
            .unwrap()
            .strip_suffix("_postlayout_simulations")
            .unwrap();
        print!("{name:<46}");
        let bytes = std::fs::read(runfiles.rlocation(file).unwrap()).unwrap();
        let block: BlockUnderTest = build_decode::decode(&bytes).unwrap();
        let stage = StageSimulations {
            fixtures: vec![block.dut.as_option().unwrap().clone()],
            ..Default::default()
        };
        let original = dut(&stage);
        let meta = stage.fixtures[0]
            .annotated
            .iter()
            .find(|a| a.module == original.name)
            .unwrap();
        let names = schematic_names(meta.schematic.as_option().unwrap());
        let full = read(original, &names);
        let anchors = names.iter().cloned().collect();
        for (&method, total) in methods.iter().zip(&mut totals) {
            let mut candidate = stage.clone();
            let stats = apply(&mut candidate, method);
            let module = dut(&candidate);
            assert_eq!(module.ports, original.ports);
            let reduced = read(module, &names);
            for pin in meta
                .pins
                .iter()
                .flat_map(|p| &p.points)
                .flat_map(|p| &p.nodes)
            {
                assert!(
                    reduced.net.contains_key(pin.node.as_str()),
                    "missing pin node {}",
                    pin.node
                );
            }
            check(&full, &reduced, &anchors);
            if matches!(
                method,
                Method::Interior | Method::Automatic | Method::Logic | Method::Aggressive
            ) {
                relabel(&stage, method, &full, module);
            }
            let cards = circuit_cards::body(module).unwrap();
            let input = circuit_cards::body(original).unwrap();
            if method == Method::Interior {
                let devices = |c: &circuit_rust_proto::ledare::Cards| {
                    c.cards
                        .iter()
                        .filter(|x| matches!(x.element, Some(Element::Device(_))))
                        .cloned()
                        .collect::<Vec<_>>()
                };
                assert_eq!(devices(cards), devices(input));
            }
            if method == Method::Automatic && cards != input {
                assert!(stats.nodes + 100 <= full.net.len());
                assert!(5 * stats.nodes <= 4 * full.net.len());
                assert!(10 * stats.cards <= 9 * input.cards.len());
            }
            assert_eq!(stats.nodes, reduced.net.len());
            assert_eq!(
                stats.cards,
                circuit_cards::body(module).unwrap().cards.len()
            );
            print!(" {:>12}", counts(stats));
            total.nodes += stats.nodes;
            total.cards += stats.cards;
        }
        println!();
    }
    print!("{:<46}", format!("Total ({} specimens)", files.len()));
    for total in totals {
        print!(" {:>12}", counts(total));
    }
    println!();
}
