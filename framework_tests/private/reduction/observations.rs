// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve voltage probes and loop breaks on the actual extracted module.
//! Keep their entire resistive components, including all device contacts.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::{
    Cards, Module,
    cards::{Card, card::Element},
    module,
};
use compile_rust_proto::ledare::sim::Fixture;
use simulations_rust_proto::ledare::sim::StageSimulations;

fn extract(f: &Fixture) -> &Module {
    let mut list = f
        .testbench
        .modules
        .iter()
        .filter(|m| circuit_cards::body(m).is_some());
    let dut = list.next().expect("expected one extraction");
    assert!(list.next().is_none());
    dut
}

// The private DUT action precedes planning. To locate its measurements,
// take the named DUT instance from each schematic bench and bind it to
// this extraction. Neither the stimuli nor the schematic's own devices
// enter the circuit we simulate.
fn bind(bench: &Fixture, dut: &Fixture) -> Fixture {
    let package = &bench.testbench;
    let mut top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .unwrap()
        .clone();
    let Some(module::Body::Netlist(netlist)) = &mut top.body else {
        panic!("no testbench")
    };
    let mut list = netlist.instances.iter_mut().filter(|i| i.name == "DUT");
    let instance = list.next().unwrap();
    assert!(list.next().is_none());
    instance.module = extract(dut).name.clone();
    let mut f = dut.clone();
    let pkg = f.testbench.get_or_insert_default();
    assert!(!pkg.modules.iter().any(|m| m.name == top.name));
    pkg.top = top.name.clone();
    pkg.modules.push(top);
    f
}

fn bound_to(f: &Fixture) -> &Module {
    let source = extract(f);
    let package = &f.testbench;
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .unwrap();
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("no testbench")
    };
    let mut list = netlist.instances.iter().filter(|i| i.name == "DUT");
    assert_eq!(list.next().unwrap().module, source.name);
    assert!(list.next().is_none());
    source
}

fn voltage(f: &Fixture, path: &str) -> String {
    let p = sim_compile_probed::probed(&f.testbench, path).unwrap();
    assert_eq!(p.inside[0], "DUT");
    let cards: Vec<_> = p.inside[1..]
        .iter()
        .map(|name| sim_vectors::instance_card(name))
        .collect();
    sim_vectors::node(&cards, &p.net)
}

fn cut(f: &Fixture, path: &str) -> sim_compile_cut::Cut {
    assert!(path.starts_with("DUT/"));
    let pkg = &f.testbench;
    let terminal = sim_compile_terminal::terminal_with(pkg, path, |name| {
        f.annotated
            .iter()
            .find(|a| a.module == name)?
            .schematic
            .as_option()
    })
    .unwrap();
    let target = terminal.extracted.as_ref().unwrap();
    let m = pkg
        .modules
        .iter()
        .find(|m| m.name == target.module)
        .unwrap();
    let ann = f.annotated.iter().find(|a| a.module == m.name).unwrap();
    let places: Vec<_> = ann
        .places
        .places
        .iter()
        .map(|p| (p.instance.as_str(), p.device.as_str()))
        .collect();
    sim_compile_cut::cut(
        m,
        ann.schematic.as_option().unwrap(),
        Some(&places),
        &target.device,
        terminal.pin,
    )
    .unwrap()
}

// The cut indexes positions in this particular netlist. Compare
// terminal identities because cards on other wires can disappear.
fn moved(cards: &Cards, cut: &sim_compile_cut::Cut) -> BTreeSet<(String, usize)> {
    let ids: BTreeSet<_> = cut
        .moved
        .iter()
        .map(|&(i, pin)| {
            let card = &cards.cards[i];
            assert_eq!(circuit_cards::nets(card)[pin], cut.node);
            (card.name.clone(), pin)
        })
        .collect();
    assert_eq!(ids.len(), cut.moved.len());
    assert!(!ids.is_empty());
    ids
}

// Close over the whole wire. The names come from a cut in the original DUT.
fn whole_wires(cards: &Cards, mut names: BTreeSet<String>) -> BTreeSet<String> {
    let mut links = BTreeMap::<_, Vec<_>>::new();
    for card in &cards.cards {
        if let Some(Element::Resistor(rc)) = &card.element {
            let [a, b] = rc.nets.as_slice() else { panic!() };
            links.entry(a).or_default().push(b);
            links.entry(b).or_default().push(a);
        }
    }
    let mut queue = names.iter().cloned().collect::<Vec<_>>();
    while let Some(node) = queue.pop() {
        if let Some(others) = links.get(&node) {
            for &n in others {
                if names.insert(n.clone()) {
                    queue.push(n.clone());
                }
            }
        }
    }
    names
}

#[derive(Debug, PartialEq)]
struct Break {
    net: String,
    node: String,
    separated: Vec<String>,
    moved: BTreeSet<(String, usize)>,
}

#[derive(Debug, Default, PartialEq)]
struct Wire {
    probes: BTreeMap<String, String>,
    breaks: BTreeMap<String, Break>,
    passives: Vec<Card>,
    terminals: BTreeMap<(String, usize), String>,
}

/// Physical location of all the supported measurements on one plan.
#[derive(Debug, Default, PartialEq)]
pub struct Observations {
    /// Union of the protected wires' nodes across fixtures.
    pub nodes: BTreeSet<String>,
    fixtures: BTreeMap<usize, Wire>,
}

/// Read a solved or planned testbench directly, or bind its observations
/// to the supplied flat extraction before planning.
pub fn locate(plan: &StageSimulations, dut: Option<&Fixture>) -> Observations {
    let mut requests: BTreeMap<usize, (BTreeSet<&str>, BTreeSet<&str>)> = BTreeMap::new();
    for call in &plan.simulations {
        let sim = &call.simulation;
        assert!(
            sim.readings.is_empty()
                && sim.saves.is_empty()
                && sim.meters.is_empty()
                && sim.kept.is_empty(),
            "unsupported observation for {}",
            call.invocation
        );
        if sim.probes.is_empty() && sim.broken.is_empty() {
            continue;
        }
        let (probes, breaks) = requests.entry(call.fixture as usize).or_default();
        probes.extend(sim.probes.iter().map(String::as_str));
        breaks.extend(sim.broken.iter().map(String::as_str));
    }
    let mut held = Observations::default();
    for (i, (probes, breaks)) in requests {
        let bench = &plan.fixtures[i];
        let bound = dut.map(|d| bind(bench, d));
        let f = bound.as_ref().unwrap_or(bench);
        let source = bound_to(f);
        let cards = circuit_cards::body(source).unwrap();
        let mut wire = Wire::default();
        let mut names = BTreeSet::new();
        for path in probes {
            let tap = voltage(f, path);
            names.insert(tap.clone());
            wire.probes.insert(path.to_owned(), tap);
        }
        for path in breaks {
            let split = cut(f, path);
            let contacts = moved(cards, &split);
            names.insert(split.net.clone());
            names.insert(split.node.clone());
            wire.breaks.insert(
                path.to_owned(),
                Break {
                    net: split.net,
                    node: split.node,
                    separated: split.device_side,
                    moved: contacts,
                },
            );
        }
        let nodes = whole_wires(cards, names);
        let present = circuit_cards::nodes(source, cards);
        assert!(nodes.iter().all(|n| present.contains(n)));
        for card in &cards.cards {
            match card.element.as_ref().unwrap() {
                Element::Resistor(r) if nodes.contains(&r.nets[0]) => {
                    wire.passives.push(card.clone())
                }
                Element::Capacitor(c)
                    if nodes.contains(&c.nets[0]) && nodes.contains(&c.nets[1]) =>
                {
                    wire.passives.push(card.clone())
                }
                Element::Device(d) => {
                    for (pin, n) in d.nets.iter().enumerate() {
                        if nodes.contains(n) {
                            assert!(
                                wire.terminals
                                    .insert((card.name.clone(), pin), n.clone())
                                    .is_none()
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        held.nodes.extend(nodes);
        held.fixtures.insert(i, wire);
    }
    assert!(
        !held.nodes.is_empty(),
        "no probes or loop breaks to protect"
    );
    held
}

#[cfg(test)]
mod tests {
    use super::*;
    use circuit_cards_testing::cards;
    use circuit_rust_proto::ledare::{Instance, Netlist};
    use simulations_rust_proto::ledare::sim::StageSimulation;

    fn bench() -> StageSimulations {
        let mut f = Fixture::default();
        let pkg = f.testbench.get_or_insert_default();
        pkg.top = "testbench".to_string();
        pkg.modules.push(Module {
            name: pkg.top.clone(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![Instance {
                    name: "DUT".to_string(),
                    module: "schematic".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        });
        let mut call = StageSimulation::default();
        call.simulation
            .get_or_insert_default()
            .probes
            .push("DUT/X1/mid".to_string());
        StageSimulations {
            fixtures: vec![f],
            simulations: vec![call],
            ..Default::default()
        }
    }

    fn extraction(ohms: u32, gate: &str, other: u32) -> Fixture {
        let mut f = Fixture::default();
        let pkg = f.testbench.get_or_insert_default();
        pkg.top = "extracted".to_string();
        let deck = cards(&format!(
            "X0 d {gate} s b nfet W=1 L=1\nR0 a XX1.mid {ohms}\nR1 g a 1\nC1 g d 1f\nR2 d out {other}\n"
        ));
        pkg.modules.push(Module {
            name: pkg.top.clone(),
            body: Some(module::Body::Cards(Box::new(deck))),
            ..Default::default()
        });
        f
    }

    #[test]
    fn resolve_before_and_after_planning() {
        let mut plan = bench();
        let dut = extraction(2, "g", 4);
        let held = locate(&plan, Some(&dut));
        assert_eq!(
            held.nodes,
            BTreeSet::from(["XX1.mid", "a", "g"].map(String::from))
        );
        // The probe holds all gate wiring and the device's gate contact.
        // The drain on the far side of the capacitor stays free.
        assert_eq!(held, locate(&plan, Some(&extraction(2, "g", 3))));
        assert_ne!(held, locate(&plan, Some(&extraction(3, "g", 4))));
        assert_ne!(held, locate(&plan, Some(&extraction(2, "a", 4))));
        plan.fixtures[0] = bind(&plan.fixtures[0], &dut);
        assert_eq!(held, locate(&plan, None));
        plan.fixtures.push(plan.fixtures[0].clone());
        let mut second = plan.simulations[0].clone();
        second.fixture = 1;
        second.simulation.get_or_insert_default().probes[0] = "DUT/d".to_string();
        plan.simulations.push(second);
        let mut all = held.nodes;
        all.extend(["d", "out"].map(String::from));
        assert_eq!(locate(&plan, None).nodes, all);
    }

    fn two_fingers(extra: &str) -> Fixture {
        use circuit_rust_proto::ledare::{Device, Mosfet, Port, device, port};
        use compile_rust_proto::ledare::sim::{Annotated, Place};
        let mut f = Fixture::default();
        let package = f.testbench.get_or_insert_default();
        package.top = "extracted".into();
        let ports: Vec<_> = ["d", "g", "vss"]
            .into_iter()
            .map(|name| Port {
                name: name.into(),
                role: if name == "vss" {
                    port::Role::GROUND
                } else {
                    port::Role::SIGNAL
                }
                .into(),
                ..Default::default()
            })
            .collect();
        let deck = cards(&format!(
            "X1 d g.t1 vss vss nfet W=1 L=1\nX2 d g.t2 vss vss nfet W=1 L=1\n\
             R1 g.t1 g.n1 3\nR2 g.n1 g.t2 5\nR3 g.n1 g 2\n{extra}\n"
        ));
        package.modules.push(Module {
            name: package.top.clone(),
            ports: ports.clone(),
            body: Some(module::Body::Cards(Box::new(deck))),
            ..Default::default()
        });
        let mut ann = Annotated {
            module: package.top.clone(),
            ..Default::default()
        };
        let schematic = ann.schematic.get_or_insert_default();
        schematic.top = "block".into();
        let m = Mosfet {
            d: "d".into(),
            g: "g".into(),
            s: "vss".into(),
            b: "vss".into(),
            cell: "nfet".into(),
            ..Default::default()
        };
        schematic.modules.push(Module {
            name: schematic.top.clone(),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["d", "g", "vss"].map(String::from).to_vec(),
                devices: vec![Device {
                    name: "M1".into(),
                    kind: Some(device::Kind::Mosfet(Box::new(m))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        });
        ann.places.get_or_insert_default().places = ["X1", "X2"]
            .into_iter()
            .map(|instance| Place {
                instance: instance.into(),
                device: "M1".into(),
                ..Default::default()
            })
            .collect();
        f.annotated.push(ann);
        f
    }

    #[test]
    fn loop_break_tracks_both_gate_arms_and_their_capacitance() {
        let mut plan = bench();
        let sim = plan.simulations[0].simulation.get_or_insert_default();
        sim.probes.clear();
        let path = "DUT/M1.g";
        sim.broken.push(path.into());
        let original = two_fingers("C1 g.t1 g.t2 1f");
        let held = locate(&plan, Some(&original));
        let split = &held.fixtures[&0].breaks[path];
        assert_eq!(split.net, "g");
        assert_eq!(split.node, "g.n1");
        assert_eq!(split.separated, ["g.t1", "g.t2"]);
        assert_eq!(
            split.moved,
            BTreeSet::from([("R1".into(), 1), ("R2".into(), 0)])
        );
        // Changing the value changes neither the DC graph nor the cut.
        let changed = locate(&plan, Some(&two_fingers("C1 g.t1 g.t2 2f")));
        assert_eq!(changed.fixtures[&0].breaks[path], *split);
        assert_ne!(changed, held);
        // An AC bypass around g.n1 moves the break back to the port.
        let bypass = locate(&plan, Some(&two_fingers("C1 g.t1 g 1f")));
        assert_eq!(bypass.fixtures[&0].breaks[path].node, "g");
        plan.fixtures[0] = bind(&plan.fixtures[0], &original);
        assert_eq!(locate(&plan, None), held);
    }

    #[test]
    #[should_panic(expected = "unsupported observation")]
    fn refuse_extra_meter() {
        let mut plan = bench();
        plan.simulations[0]
            .simulation
            .get_or_insert_default()
            .meters
            .push("DUT/M1.g".into());
        locate(&plan, Some(&extraction(2, "g", 4)));
    }

    #[test]
    #[should_panic]
    fn refuse_non_dut_break() {
        let mut plan = bench();
        plan.simulations[0]
            .simulation
            .get_or_insert_default()
            .broken
            .push("OTHER/M1.g".into());
        locate(&plan, Some(&extraction(2, "g", 4)));
    }

    #[test]
    #[should_panic(expected = "no probes or loop breaks")]
    fn refuse_unused_protection() {
        let mut plan = bench();
        plan.simulations[0]
            .simulation
            .get_or_insert_default()
            .probes
            .clear();
        locate(&plan, Some(&extraction(2, "g", 4)));
    }
}
