// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use circuit_cards_testing::cards;
use circuit_rust_proto::ledare::{Device, Netlist, Package, PdkCapacitor, Port, module};

use super::*;

struct Line {
    schematic: Package,
    dut: Module,
    units: BTreeMap<String, String>,
    classes: BTreeMap<String, Class>,
    observed: BTreeSet<String>,
}

impl Line {
    // All the charge goes to the last tap. Both units remain separate.
    // The total metal resistance on the line should be 240 ohms.
    fn new() -> Self {
        let ports: Vec<_> = ["a", "b"]
            .into_iter()
            .map(|name| Port {
                name: name.into(),
                ..Default::default()
            })
            .collect();
        let schematic = Package {
            top: "line".into(),
            modules: vec![Module {
                name: "line".into(),
                ports: ports.clone(),
                body: Some(module::Body::from(Netlist {
                    devices: vec![Device {
                        name: "plates".into(),
                        kind: Some(device::Kind::from(PdkCapacitor {
                            a: "a".into(),
                            b: "b".into(),
                            width_nm: 2000,
                            length_nm: 3000,
                            multiplier: 2,
                            cell: "mim".into(),
                            device_class: "plate".into(),
                            ..Default::default()
                        })),
                        ..Default::default()
                    }],
                    ..Default::default()
                })),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut deck = String::from("R0 a u1 1\n");
        for i in 1..240 {
            deck.push_str(&format!("R{i} u{i} u{} 1\n", i + 1));
        }
        deck.push_str("X1 u240 b metal w=2u l=3u\nX2 u240 b metal w=2u l=3u\nC1 u240 b 2f");
        let dut = Module {
            ports,
            body: Some(module::Body::from(cards(&deck))),
            ..Default::default()
        };
        Self {
            schematic,
            dut,
            observed: BTreeSet::new(),
            units: BTreeMap::from([
                ("X1".into(), "plates".into()),
                ("X2".into(), "plates".into()),
            ]),
            classes: BTreeMap::from([(
                "plate".into(),
                Class {
                    cell: "mim".into(),
                    extracted_cell: "metal".into(),
                    density: 0.002,
                },
            )]),
        }
    }

    fn reduce(&self) -> Result<Option<Model>, String> {
        Source {
            schematic: &self.schematic,
            observed: &self.observed,
            fingers: &BTreeMap::new(),
        }
        .plates(&self.dut, &self.units, &self.classes)
    }
}

#[test]
fn keep_the_devices_and_the_line_drop() {
    let line = Line::new();
    let candidate = line.reduce().unwrap().unwrap();
    assert!(candidate.loss < 1e-12 && candidate.seconds < 1e-23);
    let count = circuit_cards::nodes(&line.dut, &candidate.cards).len();
    assert!(count <= 26);
    let original = circuit_cards::body(&line.dut).unwrap();
    let mut resistance = 0.;
    let mut capacitance = 0.;
    for card in &candidate.cards.cards {
        match card.element.as_ref().unwrap() {
            Element::Resistor(r) => resistance += circuit_cards::number(&r.value, 0).unwrap(),
            Element::Capacitor(c) => capacitance += circuit_cards::number(&c.value, -15).unwrap(),
            Element::Device(_) => (),
        }
    }
    assert!((resistance - 240.).abs() < 1e-10);
    assert!((capacitance - 2.).abs() < 1e-12);
    for (i, card) in candidate.cards.cards.iter().take(2).enumerate() {
        let mut before = original.cards[240 + i].clone();
        let Some(Element::Device(d)) = &mut before.element else {
            panic!()
        };
        d.nets[0] = circuit_cards::nets(card)[0].to_owned();
        assert_ne!(d.nets[0], "a");
        assert_eq!(&before, card);
    }

    let mut reversed = line;
    let Some(module::Body::Cards(body)) = &mut reversed.dut.body else {
        panic!()
    };
    body.cards[..240].reverse();
    for card in &mut body.cards[..240] {
        let Some(Element::Resistor(r)) = &mut card.element else {
            panic!()
        };
        r.nets.reverse();
    }
    assert_eq!(candidate.cards, reversed.reduce().unwrap().unwrap().cards);
}

#[test]
fn require_consistent_plate_units_and_no_internal_observations() {
    let mut line = Line::new();
    line.observed.insert("u1".into());
    assert!(line.reduce().unwrap().is_none());
    line.observed.clear();
    line.observed.insert("a".into());
    assert!(line.reduce().unwrap().is_some());
    line.units.remove("X1");
    assert!(line.reduce().is_err());
    line.units.insert("X1".into(), "unknown".into());
    assert!(line.reduce().is_err());
    let mut line = Line::new();
    let class = line.classes.get_mut("plate").unwrap();
    class.density = f64::NAN;
    assert!(line.reduce().is_err());
    let mut line = Line::new();
    line.classes
        .get_mut("plate")
        .unwrap()
        .extracted_cell
        .clear();
    assert!(line.reduce().is_err());
    let mut line = Line::new();
    let Some(module::Body::Cards(body)) = &mut line.dut.body else {
        panic!()
    };
    let Some(Element::Device(d)) = &mut body.cards[240].element else {
        panic!()
    };
    d.nets.reverse();
    assert!(line.reduce().is_err());
}

// An independent moment check on the cards that a simulator will see.
// Wire a is a line with taps in increasing numerical order. b and c
// are equipotential returns. Under each ramp the current in one
// segment is the sum of all the loads beyond it. Units are fF and Ω.
fn moments(cards: &Cards) -> [[f64; 3]; 3] {
    let index = |name: &str| {
        if name == "a" {
            0
        } else {
            name.strip_prefix('u').unwrap().parse::<usize>().unwrap()
        }
    };
    let mut loads = [[0.; 2]; 241];
    let mut r = [0.; 241];
    for card in &cards.cards {
        let (nets, c) = match card.element.as_ref().unwrap() {
            Element::Resistor(rc) => {
                let a = index(&rc.nets[0]);
                let b = index(&rc.nets[1]);
                assert_eq!(r[a.max(b)], 0.);
                r[a.max(b)] = circuit_cards::number(&rc.value, 0).unwrap();
                continue;
            }
            Element::Capacitor(rc) => (&rc.nets, circuit_cards::number(&rc.value, -15).unwrap()),
            Element::Device(d) => (&d.nets, 12.),
        };
        let (tap, plate) = if nets[0] == "b" || nets[0] == "c" {
            (&nets[1], &nets[0])
        } else {
            (&nets[0], &nets[1])
        };
        let j = match plate.as_str() {
            "b" => 0,
            "c" => 1,
            _ => panic!(),
        };
        loads[index(tap)][j] += c;
    }
    let mut m = [[0.; 3]; 3];
    let mut q = [0.; 3];
    for (r, [b, c]) in r.into_iter().zip(loads).rev() {
        q[0] += b + c;
        q[1] -= b;
        q[2] -= c;
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += r * q[i] * q[j];
            }
        }
    }
    m
}

#[test]
fn emitted_loss_matrix_with_two_distinct_returns() {
    let mut line = Line::new();
    line.dut.ports.push(Port {
        name: "c".into(),
        ..Default::default()
    });
    line.schematic.modules[0].ports = line.dut.ports.clone();
    let Some(module::Body::Cards(input)) = &mut line.dut.body else {
        panic!()
    };
    for i in 1..=240 {
        input
            .cards
            .extend(cards(&format!("Cz{i} u{i} c 0.02f")).cards);
    }
    // With just this distributed load the small cross terms fail
    // the fit. Protecting more edges leaves too little to save.
    assert!(line.reduce().unwrap().is_none());
    let Some(module::Body::Cards(input)) = &mut line.dut.body else {
        panic!()
    };
    input.cards.extend(cards("Cz u240 c 24f").cards);
    let full = moments(input);
    // The total nominal load on the line is 50 fF at its tip and
    // 4.8 fF distributed along it.
    assert!((full[1][1] - 240. * 26. * 26.).abs() < 1e-8);
    let model = line.reduce().unwrap().unwrap();
    let trial = moments(&model.cards);
    let mut normalized = 0_f64;
    let mut seconds = 0_f64;
    for i in 0..3 {
        for j in 0..3 {
            let error = (trial[i][j] - full[i][j]).abs();
            normalized = normalized.max(error / (full[i][i] * full[j][j]).sqrt());
            seconds = seconds.max(1e-15 * error / [54.8, 26., 28.8][j]);
        }
    }
    assert!(normalized > 1e-8 && normalized <= 0.005);
    assert!((model.loss - normalized).abs() < 1e-11);
    assert!((model.seconds - seconds).abs() < 1e-22);
}

#[test]
fn require_an_unambiguous_order_on_every_plate() {
    // Both terminals have their own port. The same two extracted units
    // and their total load now occupy the ends of two equal branches.
    let mut line = Line::new();
    let mut deck = String::new();
    for (node, x) in [("u", 1), ("v", 2)] {
        deck.push_str(&format!("R{node}0 a {node}1 1\n"));
        for i in 1..120 {
            deck.push_str(&format!("R{node}{i} {node}{i} {node}{} 1\n", i + 1));
        }
        deck.push_str(&format!(
            "X{x} {node}120 b metal w=2u l=3u\nC{x} {node}120 b 1f\n"
        ));
    }
    line.dut.body = Some(module::Body::from(cards(&deck)));
    let src = Source {
        schematic: &line.schematic,
        observed: &line.observed,
        fingers: &BTreeMap::new(),
    };
    let plan = src.plan(&line.dut, Guard::None).unwrap();
    assert!(plan.order.families.contains_key("a"));
    assert!(line.reduce().unwrap().is_none());
}

#[test]
fn keep_matching_plate_networks_together() {
    // Two arrays sharing a return. Distinguish the repeated networks
    // by their input resistors only. A 1% difference is resolvable.
    for (r, matched) in [("2.02", false), ("2.00001", true), ("2", true)] {
        let mut line = Line::new();
        let other = Port {
            name: "c".into(),
            ..Default::default()
        };
        line.dut.ports.push(other.clone());
        let schema = &mut line.schematic.modules[0];
        schema.ports.push(other);
        let Some(module::Body::Netlist(net)) = &mut schema.body else {
            panic!()
        };
        let mut cap = net.devices[0].clone();
        cap.name = "other".into();
        let Some(device::Kind::PdkCapacitor(ref mut p)) = cap.kind else {
            panic!()
        };
        p.a = "c".into();
        net.devices.push(cap);
        let mut deck = String::new();
        for (root, wire, first, x) in [("a", "u", "2", 1), ("c", "v", r, 3)] {
            deck.push_str(&format!("R{wire}0 {root} {wire}1 {first}\n"));
            for i in 1..120 {
                deck.push_str(&format!("R{wire}{i} {wire}{i} {wire}{} 1\n", i + 1));
            }
            for index in x..x + 2 {
                deck.push_str(&format!("X{index} {wire}120 b metal w=2u l=3u\n"));
            }
            deck.push_str(&format!("C{x} {wire}120 b 2f\n"));
        }
        line.dut.body = Some(module::Body::from(cards(&deck)));
        for i in 3..=4 {
            line.units.insert(format!("X{i}"), "other".into());
        }
        let src = Source {
            schematic: &line.schematic,
            observed: &line.observed,
            fingers: &BTreeMap::new(),
        };
        let plan = src.plan(&line.dut, Guard::None).unwrap();
        assert!(plan.order.families.is_empty());
        assert_eq!(plan.order.between.contains("c"), matched);
        assert_eq!(!plan.order.peers.is_empty(), r == "2.00001");
        assert_eq!(line.reduce().unwrap().is_none(), matched, "{r}");
    }
}
