// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use circuit_cards_testing::cards;
use circuit_rust_proto::ledare::{Device, Instance, Intent, MatchGroup, Mosfet, Netlist};

use super::*;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-12 * b.abs().max(1.), "{a} vs {b}");
}

#[test]
fn same_factor_solves_a_bridge_and_a_different_load() {
    // The pair of 2 ohm contacts on the right conducts in parallel.
    // The bridge is inactive for the first drive and active for the second.
    let edges = [(0, 1, 1.), (0, 2, 1.), (1, 3, 2.), (2, 3, 2.), (1, 2, 4.)];
    let factor = solve::Factor::new(4, &edges).unwrap();
    let v = factor.solve(&vec![(3, 1)]).unwrap();
    for (&x, y) in v.iter().zip([0., 0.5, 0.5, 1.5]) {
        close(x, y);
    }
    let v = factor.solve(&vec![(1, 1)]).unwrap();
    for (&x, y) in v.iter().zip([0., 0.75, 0.25, 0.5]) {
        close(x, y);
    }
    assert!(solve::Factor::new(5, &edges).is_none());
    assert!(solve::inverse(&[vec![1., 2.], vec![2., 4.]]).is_none());
}

#[test]
fn a_positive_definite_response_can_require_a_negative_resistor() {
    // Group one straddles the two branches. The other two groups cannot
    // see one another under current drive, despite both seeing group one.
    // Inverting Z gives positive mutual admittance between them.
    let edges = [(0, 1, 1.), (0, 2, 1.), (1, 3, 1.), (2, 4, 1.)];
    let groups = [vec![(1, 1), (2, 1)], vec![(3, 1)], vec![(4, 1)]];
    assert!(fit::fit(5, &edges, &groups, Method::Mean).is_none());
    assert!(
        fit::fit(
            3,
            &[(0, 1, 0.0002), (1, 2, 0.0003)],
            &[vec![(2, 1)]],
            Method::Mean
        )
        .is_none()
    );
}

#[test]
fn a_ladder_matches_the_mean_at_each_tap() {
    let edges: Vec<_> = (0..8).map(|i| (i, i + 1, 1.)).collect();
    let contacts = (1..=8).map(|i| (i, 1)).collect();
    let fit = fit::fit(9, &edges, &[contacts], Method::Ladder).unwrap();
    assert_eq!(fit.resistors.len(), 4);
    let mut previous = 0;
    let mut v = 0.;
    let mut remaining = 8;
    for (a, b, r) in fit.resistors {
        assert_eq!(a, previous);
        previous = b;
        v += r * f64::from(remaining) / 8.;
        let mut count = 0;
        let mut sum = 0.;
        for &(i, j) in &fit.terminals {
            if j == b {
                count += 1;
                // The kth one-ohm segment carries (9-k)/8 A.
                sum += (1..=i).map(|k| (9 - k) as f64 / 8.).sum::<f64>();
            }
        }
        remaining -= count;
        close(v, sum / f64::from(count));
    }
    assert_eq!(remaining, 0);
    for weights in &fit.weights {
        assert!(weights.iter().all(|&(_, w)| w > 0.));
        close(weights.iter().map(|&(_, w)| w).sum(), 1.);
    }
}

fn mos(name: &str, gate: &str, source: &str) -> Device {
    Device {
        name: name.into(),
        kind: Some(device::Kind::from(Mosfet {
            d: "n".into(),
            g: gate.into(),
            s: source.into(),
            b: "b".into(),
            cell: "fet".into(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn schematic(devices: Vec<Device>) -> Package {
    Package {
        top: "top".into(),
        modules: vec![Module {
            name: "top".into(),
            body: Some(module::Body::from(Netlist {
                devices,
                nets: vec!["n".into(), "m".into()],
                ..Default::default()
            })),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn extraction(text: &str) -> Module {
    Module {
        body: Some(module::Body::from(cards(text))),
        ..Default::default()
    }
}

#[test]
fn weight_shared_diffusions_and_accept_reversed_channels() {
    let module =
        extraction("R1 n n1 2\nR2 n n2 8\nX1 n1 g s b fet w=2u\nX2 s g n2 b fet\nX3 n2 g s b fet");
    let fingers: BTreeMap<_, _> = (1..=3).map(|i| (format!("X{i}"), "M".into())).collect();
    let schematic = schematic(vec![mos("M", "g", "s")]);
    let source = Source {
        schematic: &schematic,
        fingers: &fingers,
        observed: &BTreeSet::new(),
    };
    let original = circuit_cards::body(&module).unwrap();
    let result = source.model(&module, Method::Mean, Guard::None).unwrap();
    assert_eq!(result.cards.len(), 4);
    assert_eq!(result.cards[0], original.cards[2]);
    assert_eq!(circuit_cards::nets(&result.cards[1]), ["s", "g", "n1", "b"]);
    assert_eq!(circuit_cards::nets(&result.cards[2]), ["n1", "g", "s", "b"]);
    let Some(Element::Resistor(r)) = &result.cards[3].element else {
        panic!()
    };
    assert_eq!(r.nets, ["n1", "n"]);
    // 1/3 A through 2 ohms and 2/3 A through 8 ohms.
    close(circuit_cards::number(&r.value, 0).unwrap(), 34. / 9.);
    let unchanged = |input: Source<'_>| {
        assert_eq!(
            input.model(&module, Method::Mean, Guard::None).unwrap(),
            *original
        );
    };
    unchanged(Source {
        observed: &BTreeSet::from(["n2".into()]),
        ..source
    });
    unchanged(Source {
        fingers: &BTreeMap::new(),
        ..source
    });
    let bad = schematic_with_wrong_gate();
    assert!(
        Source {
            schematic: &bad,
            ..source
        }
        .model(&module, Method::Mean, Guard::None)
        .is_err()
    );
}

fn schematic_with_wrong_gate() -> Package {
    let mut result = schematic(vec![mos("M", "q", "s")]);
    let Some(module::Body::Netlist(netlist)) = &mut result.modules[0].body else {
        panic!()
    };
    netlist.nets.push("g".into());
    result
}

#[test]
fn transport_both_ends_of_a_coupling_and_keep_unclassified_terminals() {
    let text =
        "R1 n a 1\nR2 a x 3\nR3 y c 1\nR4 c m 1\nC1 a c 4f\nC2 c a 4f\nC3 x y 1f\nX1 x y cell";
    let source = Source {
        schematic: &schematic(vec![]),
        fingers: &BTreeMap::new(),
        observed: &BTreeSet::new(),
    };
    let out = source
        .model(&extraction(text), Method::Terminals, Guard::None)
        .unwrap();
    assert_eq!(out.cards.len(), 7);
    assert_eq!(out.cards[0], cards("X1 x y cell").cards[0]);
    let mut caps = BTreeMap::new();
    for card in &out.cards {
        if let Some(Element::Capacitor(c)) = &card.element {
            caps.insert(
                (&*c.nets[0], &*c.nets[1]),
                circuit_cards::number(&c.value, -15).unwrap(),
            );
        }
    }
    assert_eq!(caps.len(), 4);
    for (pair, femto) in [
        (("m", "n"), 3.),
        (("n", "y"), 3.),
        (("m", "x"), 1.),
        (("x", "y"), 2.),
    ] {
        close(caps[&pair], femto);
    }
    let reverse = text.lines().rev().collect::<Vec<_>>().join("\n");
    assert_eq!(
        source
            .model(&extraction(&reverse), Method::Mean, Guard::None)
            .unwrap(),
        out
    );
}

#[test]
fn protect_common_matched_wiring_in_a_placed_block() {
    let mut package = schematic(vec![mos("M1", "g1", "tail"), mos("M2", "g2", "tail")]);
    let Some(module::Body::Netlist(netlist)) = &mut package.modules[0].body else {
        panic!()
    };
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::from(MatchGroup {
            members: vec!["M1".into(), "M2".into()],
            electrical: vec![match_group::Electrical::WIRING_DROP_MATCH.into()],
            ..Default::default()
        })),
        ..Default::default()
    });
    package.modules.push(Module {
        name: "parent".into(),
        body: Some(module::Body::from(Netlist {
            instances: vec![Instance {
                name: "U".into(),
                module: "top".into(),
                ..Default::default()
            }],
            ..Default::default()
        })),
        ..Default::default()
    });
    package.top = "parent".into();
    let source = Source {
        schematic: &package,
        fingers: &BTreeMap::new(),
        observed: &BTreeSet::new(),
    };
    let module = extraction("R1 XU.tail p 1\nR2 p q 1\nR3 XU.g1 g 1\nR4 XU.b h 1\nX1 p q g h cell");
    let method = Method::Contract(Policy::Bounded(10.));
    assert_eq!(
        source.model(&module, method, Guard::Matched).unwrap(),
        cards("R1 XU.tail p 1\nR2 p q 1\nX1 p q XU.g1 XU.b cell")
    );
    assert_eq!(
        source.model(&module, method, Guard::None).unwrap(),
        cards("X1 XU.tail XU.tail XU.g1 XU.b cell")
    );
}

#[test]
fn require_unambiguous_names_and_resolved_observations() {
    let source = Source {
        schematic: &schematic(vec![]),
        fingers: &BTreeMap::new(),
        observed: &BTreeSet::new(),
    };
    for text in ["R1 n a 1\nR2 a m 1", "R1 unknown a 1", "R1 n a 0"] {
        assert!(
            source
                .model(&extraction(text), Method::Mean, Guard::None)
                .is_err()
        );
    }
    assert!(
        Source {
            observed: &BTreeSet::from(["absent".into()]),
            ..source
        }
        .model(&extraction("R1 n a 1"), Method::Mean, Guard::None)
        .is_err()
    );
}

#[test]
fn cancel_common_motion_before_distributing_a_wire_capacitor() {
    // At a and b the voltage is a quarter of the voltage at x, relative
    // to n. C1 is silent. C2 contributes 16 fF times (1 - 1/4) squared.
    let module =
        extraction("R1 n a 1\nR2 a x 3\nR3 n b 1\nR4 b x 3\nC1 a b 8f\nC2 a x 16f\nX1 x m cell");
    let result = Source {
        schematic: &schematic(vec![]),
        fingers: &BTreeMap::new(),
        observed: &BTreeSet::new(),
    }
    .model(&module, Method::Terminals, Guard::None)
    .unwrap();
    let caps: Vec<_> = result
        .cards
        .iter()
        .filter_map(|c| match &c.element {
            Some(Element::Capacitor(cap)) => Some(cap),
            _ => None,
        })
        .collect();
    assert_eq!(caps.len(), 1);
    assert_eq!(caps[0].nets, ["n", "x"]);
    close(circuit_cards::number(&caps[0].value, -15).unwrap(), 9.);
}

#[test]
fn coarsen_a_split_if_a_resistor_would_be_too_small() {
    // Two bands of three contacts each, all six directly on the root.
    let contacts = [(1..=6).map(|i| (i, 1)).collect()];
    let fit = |low, high| {
        let edges: Vec<_> = (1..=6)
            .map(|i| (0, i, if i <= 3 { low } else { high }))
            .collect();
        fit::fit(7, &edges, &contacts, Method::Bands).unwrap()
    };
    assert_eq!(fit(1., 10.).resistors.len(), 2);
    let fallback = fit(0.001, 0.012);
    assert_eq!(fallback.resistors.len(), 1);
    close(fallback.resistors[0].2, 0.013 / 12.);
    // The second ladder segment would be 0.4 milliohm.
    let edges = [(0, 1, 0.002), (0, 2, 0.0024), (0, 3, 1.)];
    let single = fit::fit(4, &edges, &[vec![(1, 1), (2, 1)]], Method::Ladder).unwrap();
    assert_eq!(single.resistors.len(), 1);
    close(single.resistors[0].2, 0.0011);
}

#[test]
fn protect_common_plate_of_matched_instances_and_keep_local_names() {
    use circuit_rust_proto::ledare::{Connection, PdkCapacitor, Port};
    let mut package = schematic(vec![]);
    let Some(module::Body::Netlist(parent)) = &mut package.modules[0].body else {
        panic!()
    };
    for name in ["A", "B"] {
        parent.instances.push(Instance {
            name: name.into(),
            module: "leaf".into(),
            connections: vec![Connection {
                port: "plate".into(),
                net: "n".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    parent.intents.push(Intent {
        kind: Some(intent::Kind::from(MatchGroup {
            members: vec!["A".into(), "B".into()],
            electrical: vec![match_group::Electrical::WIRING_DROP_MATCH.into()],
            ..Default::default()
        })),
        ..Default::default()
    });
    package.modules.push(Module {
        name: "leaf".into(),
        ports: vec![Port {
            name: "plate".into(),
            ..Default::default()
        }],
        body: Some(module::Body::from(Netlist {
            nets: vec!["plate".into(), "bottom".into(), "shield".into()],
            devices: vec![Device {
                name: "C".into(),
                kind: Some(device::Kind::from(PdkCapacitor {
                    cell: "cap".into(),
                    a: "plate".into(),
                    b: "bottom".into(),
                    ..Default::default()
                })),
                ..Default::default()
            }],
            ..Default::default()
        })),
        ..Default::default()
    });
    let module = extraction(
        "R1 n a 1\nR2 n b 1\nR3 XA.bottom q 1\nX1 a q cap\nX2 b XB.bottom cap\nC1 XA.shield n 1f",
    );
    let result = Source {
        schematic: &package,
        fingers: &BTreeMap::new(),
        observed: &BTreeSet::new(),
    }
    .model(
        &module,
        Method::Contract(Policy::Bounded(10.)),
        Guard::Matched,
    )
    .unwrap();
    assert_eq!(
        result,
        cards("R1 n a 1\nR2 n b 1\nX1 a XA.bottom cap\nX2 b XB.bottom cap\nC1 XA.shield n 1f")
    );
}
