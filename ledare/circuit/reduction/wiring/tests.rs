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
    assert!(fit::fit(5, &edges, &groups, Method::Mean, None).is_none());
    assert!(
        fit::fit(
            3,
            &[(0, 1, 0.0002), (1, 2, 0.0003)],
            &[vec![(2, 1)]],
            Method::Mean,
            None
        )
        .is_none()
    );
}

#[test]
fn a_ladder_matches_the_mean_at_each_tap() {
    let edges: Vec<_> = (0..8).map(|i| (i, i + 1, 1.)).collect();
    let contacts = (1..=8).map(|i| (i, 1)).collect();
    let fit = fit::fit(9, &edges, &[contacts], Method::Ladder, None).unwrap();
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

fn matched_pair() -> Package {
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
    package
}

#[test]
fn protect_common_matched_wiring_in_a_placed_block() {
    let mut package = matched_pair();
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
        fit::fit(7, &edges, &contacts, Method::Bands, None).unwrap()
    };
    assert_eq!(fit(1., 10.).resistors.len(), 2);
    let fallback = fit(0.001, 0.012);
    assert_eq!(fallback.resistors.len(), 1);
    close(fallback.resistors[0].2, 0.013 / 12.);
    // The second ladder segment would be 0.4 milliohm.
    let edges = [(0, 1, 0.002), (0, 2, 0.0024), (0, 3, 1.)];
    let single = fit::fit(4, &edges, &[vec![(1, 1), (2, 1)]], Method::Ladder, None).unwrap();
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

#[test]
fn keep_individual_contacts_and_back_substitute_a_bridge() {
    // All four arms are 2 ohms. The cross link between the two middle
    // nodes is idle on a through drive. With equal endpoints both middle
    // nodes follow them exactly, irrespective of elimination order.
    let edges = [(0, 1, 2.), (1, 3, 2.), (0, 2, 2.), (2, 3, 2.), (1, 2, 1.)];
    let fixed = [true, false, false, true];
    let fit = interior::fit(&edges, &fixed, vec![0., 2e-15, 2e-15, 0.]).unwrap();
    assert!(fit.terminals.is_empty());
    assert_eq!(fit.resistors.len(), 1);
    let (a, b, r) = fit.resistors[0];
    assert_eq!((a, b), (0, 3));
    close(r, 2.);
    for row in &fit.weights[1..3] {
        assert_eq!(row.len(), 2);
        for (&(i, w), j) in row.iter().zip([0, 3]) {
            assert_eq!(i, j);
            close(w, 0.5);
        }
    }

    // Fix one middle node. Inject a distinct current at each retained
    // terminal and compare the old and new Kirchhoff solutions there.
    let fixed = [true, true, false, true];
    let fit = interior::fit(&edges, &fixed, vec![0.; 4]).unwrap();
    assert_eq!(fit.resistors.len(), 3);
    let reindexed: Vec<_> = fit
        .resistors
        .iter()
        .map(|&(i, j, r)| (i.min(2), j.min(2), r))
        .collect();
    for terminal in [1, 3] {
        let v = solve::Factor::new(4, &edges)
            .unwrap()
            .solve(&vec![(terminal, 1)])
            .unwrap();
        let u = solve::Factor::new(3, &reindexed)
            .unwrap()
            .solve(&vec![(terminal.min(2), 1)])
            .unwrap();
        for (i, &old) in v.iter().enumerate() {
            close(
                old,
                fit.weights[i].iter().map(|&(k, w)| w * u[k.min(2)]).sum(),
            );
        }
    }
}

#[test]
fn eliminate_from_the_root_on_both_gate_branches() {
    // Each pivot would cost 80 fs in isolation, but after one elimination
    // the other would reach 240 fs. Reverse the interior names on one arm.
    let edges = [
        (0, 1, 10.),
        (1, 2, 10.),
        (2, 3, 10.),
        (0, 5, 10.),
        (5, 4, 10.),
        (4, 6, 10.),
    ];
    let fixed = [true, false, false, true, false, false, true];
    let mut load = vec![0., 16e-15, 16e-15, 0., 16e-15, 16e-15, 0.];
    let fit = interior::fit(&edges, &fixed, load.clone()).unwrap();
    assert_eq!(
        fit.resistors,
        [(0, 2, 20.), (0, 4, 20.), (2, 3, 10.), (4, 6, 10.)]
    );
    assert_eq!(fit.weights[1], [(0, 0.5), (2, 0.5)]);
    assert_eq!(fit.weights[5], [(0, 0.5), (4, 0.5)]);

    // A real extra load is still allowed to stop the second branch.
    load[5] = 24e-15;
    let changed = interior::fit(&edges, &fixed, load).unwrap();
    assert_eq!(changed.weights[1], fit.weights[1]);
    assert_eq!(changed.weights[5], [(5, 1.)]);
    assert_eq!(changed.weights[4], [(5, 0.5), (6, 0.5)]);
}

#[test]
fn leave_loops_stubs_and_junctions_in_the_degree_queue() {
    let edges = [
        (0, 1, 1.),
        (1, 2, 1.),
        (2, 0, 1.),
        (0, 3, 1.),
        (3, 4, 1.),
        (0, 5, 1.),
        (5, 6, 1.),
        (6, 7, 1.),
        (6, 8, 1.),
        (0, 9, 1.),
        (9, 7, 1.),
    ];
    let fixed = [
        true, false, false, false, false, false, false, true, true, false,
    ];
    let mut mesh = solve::Mesh::new(fixed.len(), &edges, |i| !fixed[i]);
    assert_eq!(mesh.take_branches(&fixed), [9]);
    let rest = std::iter::from_fn(|| mesh.pop()).collect::<Vec<_>>();
    assert_eq!(rest, [(1, 4), (2, 1), (2, 2), (2, 3), (2, 5), (3, 6)]);
}

#[test]
fn stop_at_slow_nodes_and_excessive_fill() {
    // Each of the two original pivots is under 0.1 ps. At the second
    // pivot, the extra charge and resistance give 0.08 ps, and the
    // first pivot already used 0.04 ps of the path budget.
    let edges = [(0, 1, 1.), (1, 2, 1.), (2, 3, 1.)];
    let fixed = [true, false, false, true];
    let fit = interior::fit(&edges, &fixed, vec![0., 80e-15, 80e-15, 0.]).unwrap();
    assert_eq!(fit.resistors, [(0, 2, 2.), (2, 3, 1.)]);
    assert!(interior::fit(&edges, &fixed, vec![1e-12; 4]).is_none());
    assert!(interior::fit(&edges, &[true; 4], vec![0.; 4]).is_none());
    // A degree-four pivot would replace four edges with six. The
    // saving elsewhere in the module cannot pay for that growth.
    let arms = [(0, 4, 1.), (1, 4, 1.), (2, 4, 1.), (3, 4, 1.)];
    let fixed = [true, true, true, true, false];
    assert!(interior::fit(&arms, &fixed, vec![0.; 5]).is_none());
    // Parallel edges can pay for the same final six resistors.
    let paid = [arms.as_slice(), &arms[..2]].concat();
    assert_eq!(
        interior::fit(&paid, &fixed, vec![0.; 5])
            .unwrap()
            .resistors
            .len(),
        6
    );

    // Enough parallel arms for 78 final edges, but too many neighbors.
    let arms: Vec<_> = (0..78).map(|i| (i % 13, 13, 1.)).collect();
    let mut fixed = [true; 14];
    fixed[13] = false;
    assert!(interior::fit(&arms, &fixed, vec![0.; 14]).is_none());
    assert!(
        interior::fit(
            &[(0, 1, 0.0002), (1, 2, 0.0003)],
            &[true, false, true],
            vec![0.; 3]
        )
        .is_none()
    );
}

#[test]
fn discard_a_model_that_loses_an_anchor() {
    let source = Source {
        schematic: &schematic(vec![]),
        fingers: &BTreeMap::new(),
        observed: &BTreeSet::new(),
    };
    let module = extraction("R1 n a 1\nR2 a x 1\nR3 m y 1\nX1 x cell");
    let result = source
        .model(&module, Method::Interior, Guard::None)
        .unwrap();
    assert_eq!(&result, circuit_cards::body(&module).unwrap());
}

#[test]
fn refuse_excessive_or_unprintable_capacitor_products() {
    let unchanged = |text: &str| {
        let module = extraction(text);
        let reduced = Source {
            schematic: &schematic(vec![]),
            fingers: &BTreeMap::new(),
            observed: &BTreeSet::new(),
        }
        .model(&module, Method::Interior, Guard::None)
        .unwrap();
        assert_eq!(&reduced, circuit_cards::body(&module).unwrap());
    };
    // Sharing a 1e-99 F capacitor between two nodes would write 5e-100 F.
    unchanged("R1 n a 1\nR2 a b 1\nR3 b c 1\nR4 c x 1\nC1 b m 1e-99\nX1 x m cell");

    // Two ten-arm stars. Only 100 distinct capacitor pairs, but each of
    // the 400 parallel capacitors contributes to every one of them.
    let mut deck = String::from("R0 n a 1\nR1 m b 1\n");
    for i in 1..10 {
        deck.push_str(&format!(
            "Ra{i} a x{i} 1\nRb{i} b y{i} 1\nX{i} x{i} y{i} cell\n"
        ));
    }
    // Enough parallel resistors to keep each 45-edge mesh within
    // its original resistor count. Only the product limit should fire.
    for i in 0..35 {
        deck.push_str(&format!("Rs{i} n a 1\nRt{i} m b 1\n"));
    }
    for i in 0..400 {
        deck.push_str(&format!("C{i} a b 1e-18\n"));
    }
    unchanged(&deck);
}

#[test]
fn automatic_choice_requires_all_three_savings() {
    assert!(worth_using(500, 1000, 400, 900));
    assert!(!worth_using(499, 1000, 400, 900));
    assert!(!worth_using(501, 1000, 401, 900));
    assert!(!worth_using(500, 1000, 400, 901));

    let line = |count: usize| {
        let mut text = String::new();
        let mut last = String::from("n");
        for i in 0..=count {
            let node = format!("p{i}");
            text.push_str(&format!("R{i} {last} {node} 1\n"));
            last = node;
        }
        extraction(&format!("{text}X1 {last} m cell"))
    };
    let source = Source {
        schematic: &schematic(vec![]),
        fingers: &BTreeMap::new(),
        observed: &BTreeSet::new(),
    };
    let small = line(99);
    let kept = source.sizing(&small).unwrap();
    assert_eq!(kept.selection, Selection::Full);
    assert_eq!(&kept.cards, circuit_cards::body(&small).unwrap());
    let large = line(100);
    let fit = source.sizing(&large).unwrap();
    assert_eq!(fit.selection, Selection::Matched);
    assert_eq!(
        fit.cards,
        source
            .model(&large, Method::Ladder, Guard::Matched)
            .unwrap()
    );
    let missing = Source {
        observed: &BTreeSet::from(["absent".into()]),
        ..source
    };
    assert!(missing.sizing(&small).is_err());
}

#[test]
fn automatic_fallback_keeps_the_matched_terminals() {
    let package = matched_pair();
    let text: String = (0..110)
        .map(|i| format!("R{i} a{i} a{} 1\n", i + 1))
        .collect();
    let original =
        format!("Rstart tail a0 2\n{text}X1 n g1 a108 b fet\nX2 n g2 a110 b fet\nC1 a55 g1 0.1f");
    let source = Source {
        schematic: &package,
        fingers: &BTreeMap::from([("X1".into(), "M1".into()), ("X2".into(), "M2".into())]),
        observed: &BTreeSet::from(["a70".into()]),
    };
    let module = extraction(&original);
    let kept = source
        .model(&module, Method::Ladder, Guard::Matched)
        .unwrap();
    assert_eq!(&kept, circuit_cards::body(&module).unwrap());
    let chosen = source.sizing(&module).unwrap();
    assert_eq!(chosen.selection, Selection::Hybrid);
    assert_eq!(chosen.cards.cards[..2], kept.cards[111..113]);
    let names = circuit_cards::nodes(&module, &chosen.cards);
    for name in ["tail", "a70", "a108", "a110"] {
        assert!(names.contains(name));
    }
    assert_eq!(
        chosen.cards,
        source
            .model(&module, Method::Interior, Guard::None)
            .unwrap()
    );
    let observed: BTreeSet<_> = (0..111).map(|i| format!("a{i}")).collect();
    assert_eq!(
        Source {
            observed: &observed,
            ..source
        }
        .sizing(&module)
        .unwrap()
        .selection,
        Selection::Full
    );
}

#[test]
fn transport_a_coupling_across_both_stages() {
    // M1 has two gate contacts behind a common trunk. Under equal load
    // they see 3 + (6 || 6) ohms. The tail has matched contacts after
    // 100 and 101 ohms. A capacitor spans the two electrical midpoints.
    let package = matched_pair();
    let text: String = (0..100)
        .map(|i| format!("R{i} a{i} a{} 1\n", i + 1))
        .collect();
    let module = extraction(&format!(
        "Rstart tail a0 1\n{text}\
         Rg1 g1 mid 3\nRg2 mid u 2\nRg3 u v 2\nRg4 v gl 2\n\
         Rg5 mid w 2\nRg6 w y 2\nRg7 y gr 2\n\
         X1 n gl a99 b fet\nX2 n gr a99 b fet\nX3 n g2 a100 b fet\n\
         C1 a49 mid 0.1f"
    ));
    let source = Source {
        schematic: &package,
        fingers: &BTreeMap::from([
            ("X1".into(), "M1".into()),
            ("X2".into(), "M1".into()),
            ("X3".into(), "M2".into()),
        ]),
        observed: &BTreeSet::new(),
    };
    let interior = source
        .model(&module, Method::Interior, Guard::Matched)
        .unwrap();
    let first = source
        .model(&module, Method::Ladder, Guard::Matched)
        .unwrap();
    for partial in [&interior, &first] {
        let nodes = circuit_cards::nodes(&module, partial);
        assert!(nodes.contains("a49") && !nodes.contains("mid"));
    }
    assert!(circuit_cards::nodes(&module, &interior).contains("gr"));
    assert!(!circuit_cards::nodes(&module, &first).contains("gr"));

    let chosen = source.sizing(&module).unwrap();
    assert_eq!(chosen.selection, Selection::Hybrid);
    let result = &chosen.cards.cards;
    assert_eq!(result.len(), 10);
    assert_eq!(
        result[..3],
        cards("X1 n gl a99 b fet\nX2 n gl a99 b fet\nX3 n g2 a100 b fet").cards
    );
    let mut resistors = BTreeMap::new();
    let mut caps = BTreeMap::new();
    for card in &result[3..] {
        let (values, element, scale) = match &card.element {
            Some(Element::Capacitor(c)) => (&mut caps, c, -15),
            Some(Element::Resistor(r)) => (&mut resistors, r, 0),
            _ => panic!(),
        };
        let a = element.nets[0].as_str();
        let b = element.nets[1].as_str();
        values.insert(
            (a.min(b), a.max(b)),
            circuit_cards::number(&element.value, scale).unwrap(),
        );
    }
    close(resistors[&("g1", "gl")], 6.);
    close(resistors[&("a99", "tail")], 100.);
    close(resistors[&("a100", "a99")], 1.);
    for pair in [("a99", "g1"), ("a99", "gl"), ("g1", "tail"), ("gl", "tail")] {
        close(caps[&pair], 0.025);
    }
}

#[test]
fn shared_channels_obey_match_and_observation_guards() {
    let mut deck = String::from("R0 n hub 1.5\nR1 hub a 0.6\nR2 hub c 1.3\n");
    let mut fingers = BTreeMap::new();
    for (arm, owner) in [("a", 1), ("c", 2)] {
        for j in 0..96 {
            let r = 10 + j * 7 % 96;
            deck.push_str(&format!(
                "R{arm}{j} {arm} {arm}{j} {r}\nX{arm}{j} {arm}{j} g{owner} tail b fet\n"
            ));
            fingers.insert(format!("X{arm}{j}"), format!("M{owner}"));
        }
    }
    let module = extraction(deck.trim());
    let original = circuit_cards::body(&module).unwrap();
    let plain = schematic(vec![mos("M1", "g1", "tail"), mos("M2", "g2", "tail")]);
    let matched = matched_pair();
    let source = Source {
        schematic: &plain,
        fingers: &fingers,
        observed: &BTreeSet::new(),
    };
    let raw = source
        .model(&module, Method::Distributed, Guard::Matched)
        .unwrap();
    let taps = |cards: &Cards| {
        cards
            .cards
            .iter()
            .filter_map(|card| match &card.element {
                Some(Element::Device(device)) => Some(device.nets[0].clone()),
                _ => None,
            })
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(taps(&raw).len(), 16);
    assert_eq!(source.sizing(&module).unwrap().cards, raw);
    let source = Source {
        schematic: &matched,
        ..source
    };
    assert_eq!(
        source
            .model(&module, Method::Distributed, Guard::None)
            .unwrap(),
        raw
    );
    assert_eq!(&source.sizing(&module).unwrap().cards, original);
    // An individually observed contact creates a separate group and
    // disqualifies this wire from the two-channel approximation.
    let source = Source {
        observed: &BTreeSet::from(["a5".into()]),
        ..source
    };
    let kept = source
        .model(&module, Method::Distributed, Guard::None)
        .unwrap();
    assert!(taps(&kept).contains("a5"));
    assert_eq!(
        kept,
        source.model(&module, Method::Ladder, Guard::None).unwrap()
    );
}

#[test]
fn use_geometry_only_with_complete_contact_data() {
    let mut deck = String::new();
    let mut fingers = BTreeMap::new();
    for j in 0..128 {
        let r = 5 + j * 7 % 47;
        let sa = 1 + j % 11;
        deck.push_str(&format!(
            "R{j} n p{j} {r}\nX{j} p{j} g s b fet sa={sa}u sb=6u l=200n\n"
        ));
        fingers.insert(format!("X{j}"), "M".into());
    }
    let schematic = schematic(vec![mos("M", "g", "s")]);
    let source = Source {
        schematic: &schematic,
        fingers: &fingers,
        observed: &BTreeSet::new(),
    };
    let run = |text: &str, geometry| {
        let module = extraction(text.trim());
        let ordinary = source
            .model(&module, Method::Ladder, Guard::Matched)
            .unwrap();
        let detailed = source
            .model(&module, Method::Distributed, Guard::Matched)
            .unwrap();
        assert_eq!(detailed != ordinary, geometry);
        assert_eq!(source.sizing(&module).unwrap().cards, detailed);
        detailed
            .cards
            .iter()
            .filter_map(|c| match &c.element {
                Some(Element::Device(d)) => Some((c.name.clone(), d.nets.clone())),
                _ => None,
            })
            .collect::<BTreeMap<_, _>>()
    };
    let normal = run(&deck, true);
    let reversed = deck.lines().rev().collect::<Vec<_>>().join("\n");
    assert_eq!(normal, run(&reversed, true));
    assert_eq!(normal.len(), 128);
    run(&deck.replacen(" sb=6u", "", 1), false);
}

#[test]
fn tap_the_body_only_on_an_eligible_paired_switch() {
    // M1 ties its body to n on the far side of the channel. M2 makes
    // tail a shared channel with at least 24 contacts on each device.
    let mut schematic = matched_pair();
    let Some(module::Body::Netlist(netlist)) = &mut schematic.modules[0].body else {
        panic!()
    };
    let Some(device::Kind::Mosfet(fet)) = &mut netlist.devices[0].kind else {
        panic!()
    };
    fet.b = "n".into();
    let mut deck = String::from("R0 n hub 1\nR1 hub far 0.25\n");
    let mut fingers = BTreeMap::new();
    for j in 0..28 {
        let start = if j % 2 == 0 { "hub" } else { "far" };
        let last = if j == 0 {
            "far".to_string()
        } else {
            format!("b{:02}", j - 1)
        };
        let r = j % 7 + 1;
        let sa = j + 1;
        deck.push_str(&format!("Ra{j} {start} p{j:02} {r}\nRb{j} {last} b{j:02} 6\nRc{j} tail x{j} {sa}\nXa{j} p{j:02} g1 x{j} b{j:02} fet sa={sa}u sb=6u l=200n\nC{j} b{j:02} g1 1f\n"));
        fingers.insert(format!("Xa{j}"), "M1".into());
    }
    let trial =
        |text: &str, devices: &BTreeMap<String, String>, guard, observed: &BTreeSet<String>| {
            let module = extraction(text.trim());
            let source = Source {
                schematic: &schematic,
                fingers: devices,
                observed,
            };
            let result = source.model(&module, Method::Distributed, guard).unwrap();
            let mut channel = BTreeSet::new();
            let mut body = BTreeSet::new();
            let mut cap = 0.;
            let mut wired = BTreeSet::new();
            let mut coupled = BTreeSet::new();
            for card in &result.cards {
                match card.element.as_ref().unwrap() {
                    Element::Device(d) if card.name.starts_with("Xa") => {
                        channel.insert(d.nets[0].clone());
                        body.insert(d.nets[3].clone());
                    }
                    Element::Resistor(r) => wired.extend(r.nets.iter().cloned()),
                    Element::Capacitor(c) => {
                        assert!(c.nets.iter().any(|n| n == "g1"));
                        coupled.extend(c.nets.iter().filter(|n| *n != "g1").cloned());
                        cap += circuit_cards::number(&c.value, 0).unwrap();
                    }
                    _ => {}
                }
            }
            close(cap * 1e15, 28.);
            assert!(coupled.is_subset(&wired));
            assert!(channel.is_subset(&wired) && body.is_subset(&wired));
            let extra: Vec<_> = wired
                .iter()
                .filter(|n| {
                    (n.starts_with('p') || n.starts_with('b'))
                        && !channel.contains(*n)
                        && !body.contains(*n)
                })
                .collect();
            (channel, body, extra.len(), result)
        };
    let empty = BTreeSet::new();
    let solo = trial(&deck, &fingers, Guard::None, &empty);
    assert_eq!((solo.0.len(), solo.1.len(), solo.2), (1, 1, 0));
    for j in 0..100 {
        let r = j + 1;
        deck.push_str(&format!("Rd{j} tail y{j} {r}\nXd{j} n g2 y{j} b fet\n"));
        fingers.insert(format!("Xd{j}"), "M2".into());
    }
    let (a, b, extra, paired) = trial(&deck, &fingers, Guard::None, &empty);
    assert!(a.len() >= 4 && b.len() >= 4);
    assert_eq!(extra, 1);
    let mut unguarded = schematic.clone();
    let Some(module::Body::Netlist(netlist)) = &mut unguarded.modules[0].body else {
        panic!()
    };
    netlist.intents.clear();
    let source = Source {
        schematic: &unguarded,
        fingers: &fingers,
        observed: &empty,
    };
    assert_eq!(
        source.sizing(&extraction(deck.trim())).unwrap().cards,
        paired
    );
    let held = trial(&deck, &fingers, Guard::Matched, &empty);
    assert_eq!((held.0.len(), held.1.len(), held.2), (28, 28, 0));
    let observed = BTreeSet::from(["p05".to_string()]);
    let kept = trial(&deck, &fingers, Guard::None, &observed);
    assert!(kept.0.contains("p05"));
    assert_eq!(kept.2, 0);
}

#[test]
fn share_the_tap_budget_across_the_two_branches() {
    // Even a long independent bank only gets two taps when 22 other
    // contacts use the rest. With 23, only its mean fits.
    for (singles, expected) in [(22, 2), (23, 1)] {
        let mut edges = (1..=24).map(|i| (i - 1, i, 1.)).collect::<Vec<_>>();
        let mut groups = vec![(1..=24).map(|i| (i, 1)).collect()];
        for i in 25..25 + singles {
            edges.push((0, i, 1.));
            groups.push(vec![(i, 1)]);
        }
        let answer = fit::fit(25 + singles, &edges, &groups, Method::Ladder, Some(0)).unwrap();
        let taps: BTreeSet<_> = answer
            .terminals
            .iter()
            .filter(|(i, _)| *i <= 24)
            .map(|(_, j)| j)
            .collect();
        assert_eq!(taps.len(), expected);
        assert_eq!(answer.resistors.len(), taps.len() + singles);
    }
}

#[test]
fn keep_the_spread_on_an_independent_gate_branch() {
    // A gate bank on a series path, driven by two single contacts
    // through the net root. A joint four-band fit of this path would
    // require a negative resistance between non-adjacent bands.
    let mut deck = String::from(
        "R0 m p0 1\nR1 m feed 1\nRf feed drive 1\nR2 m sink 3\nXon n u drive b fet\nXoff n v sink b fet\n",
    );
    let mut fingers =
        BTreeMap::from([("Xon".into(), "Mon".into()), ("Xoff".into(), "Moff".into())]);
    for i in 0..120 {
        if i > 0 {
            deck.push_str(&format!("Rw{i} p{} p{i} 1\n", i - 1));
        }
        deck.push_str(&format!("X{i} n p{i} s b fet\n"));
        fingers.insert(format!("X{i}"), "M".into());
    }
    deck.push_str("C0 p10 drive 2f\nC1 p93 b 4f\nC2 feed b 6f\n");
    let module = extraction(deck.trim());
    let schematic = schematic(vec![
        mos("M", "m", "s"),
        mos("Mon", "u", "m"),
        mos("Moff", "v", "m"),
    ]);
    let source = Source {
        schematic: &schematic,
        fingers: &fingers,
        observed: &BTreeSet::new(),
    };
    let run = |method| source.model(&module, method, Guard::Matched).unwrap();
    let mean = run(Method::Ladder);
    let revised = run(Method::Distributed);
    let gates = |cards: &Cards| {
        cards
            .cards
            .iter()
            .filter_map(|c| match &c.element {
                Some(Element::Device(d)) if d.nets[2] == "s" => Some(d.nets[1].clone()),
                _ => None,
            })
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(gates(&mean).len(), 1);
    assert_eq!(gates(&revised).len(), 8);
    assert_eq!(source.sizing(&module).unwrap().cards, revised);
    for pin in ["drive", "sink"] {
        let wire = revised
            .cards
            .iter()
            .find_map(|c| match &c.element {
                Some(Element::Resistor(r)) if r.nets.iter().any(|n| n == pin) => Some(r),
                _ => None,
            })
            .unwrap();
        assert!(wire.nets.iter().any(|n| n == "m"));
        close(
            circuit_cards::number(&wire.value, 0).unwrap(),
            if pin == "drive" { 2. } else { 3. },
        );
    }
    // The cross-branch capacitor still touches the drive contact.
    // The capacitor halfway up the drive branch splits equally.
    let taps = gates(&revised);
    let mut link = 0.;
    let mut plate = 0.;
    let mut middle = [0.; 2];
    for c in &revised.cards {
        let Some(Element::Capacitor(cap)) = &c.element else {
            continue;
        };
        let value = circuit_cards::number(&cap.value, 0).unwrap() * 1e15;
        let mut ends = [cap.nets[0].as_str(), cap.nets[1].as_str()];
        ends.sort_unstable();
        match ends {
            ["drive", p] if taps.contains(p) => link += value,
            ["b", p] if taps.contains(p) => plate += value,
            ["b", "drive"] => middle[0] += value,
            ["b", "m"] => middle[1] += value,
            _ => panic!("unexpected capacitor {ends:?}"),
        }
    }
    close(link, 2.);
    close(plate, 4.);
    close(middle[0], 3.);
    close(middle[1], 3.);
    // The branch no longer separates when it also carries a probe.
    let observed = BTreeSet::from(["p38".into()]);
    let protected = Source {
        observed: &observed,
        ..source
    };
    assert_eq!(
        protected
            .model(&module, Method::Distributed, Guard::Matched)
            .unwrap(),
        protected
            .model(&module, Method::Ladder, Guard::Matched)
            .unwrap()
    );
}

#[test]
fn keep_the_resistor_budget_after_the_other_branch_expands() {
    // The star with seven contacts and a root grows from eight
    // resistors to 28. Only four of the original 32 are left.
    let mut edges = (1..=24).map(|i| (i - 1, i, 1.)).collect::<Vec<_>>();
    let mut groups = vec![(1..=24).map(|i| (i, 1)).collect()];
    edges.push((0, 25, 1.));
    for i in 26..=32 {
        edges.push((25, i, 1.));
        groups.push(vec![(i, 1)]);
    }
    let net = fit::fit(33, &edges, &groups, Method::Ladder, Some(0)).unwrap();
    assert_eq!(net.resistors.len(), edges.len());
    assert_eq!(
        net.resistors
            .iter()
            .filter(|&&(i, j, _)| i <= 24 && j <= 24)
            .count(),
        4
    );
}

#[test]
fn a_voltage_that_underflows_does_not_separate_the_branches() {
    // A long attenuator makes the far end read zero even though a
    // resistive path bypasses the root. Keep the ordinary fallback.
    let mut edges = (1..=24).map(|i| (i - 1, i, 1.)).collect::<Vec<_>>();
    let bank = (1..=24).map(|i| (i, 1)).collect();
    for i in 25..=374 {
        edges.extend([(i - 1, i, 10.), (0, i, 1.)]);
    }
    let drive = solve::Factor::new(375, &edges)
        .unwrap()
        .solve(&bank)
        .unwrap();
    assert_eq!(drive[374], 0.);
    let groups = [bank, vec![(374, 1)]];
    let regular = fit::fit(375, &edges, &groups, Method::Ladder, None).unwrap();
    let extra = fit::fit(375, &edges, &groups, Method::Ladder, Some(0)).unwrap();
    assert_eq!(regular.resistors, extra.resistors);
    assert_eq!(regular.terminals, extra.terminals);
}

#[test]
fn match_the_loaded_switch_from_the_extracted_finger_pairs() {
    // The 64 fingers come in sets of eight. Each set has increasing
    // drain resistance and decreasing source resistance. Matching
    // just the two voltage spreads misses this anti-correlation.
    let mut second = mos("M2", "g2", "tail");
    let Some(device::Kind::Mosfet(fet)) = &mut second.kind else {
        panic!()
    };
    fet.d = "m".into();
    let schematic = schematic(vec![mos("M1", "g1", "tail"), second]);
    let build = |control: bool| {
        let mut deck = String::from("R0 n hub 0.25\nR1 tail tap 0.25\nR2 tail other 0.5\n");
        let mut fingers = BTreeMap::new();
        for j in 0..64 {
            let a = j + 10;
            let b = (j ^ 7) + 10;
            deck.push_str(&format!("Ra{j} hub a{j} {a}\nRb{j} tap b{j} {b}\nRc{j} other c{j} {a}\nXa{j} a{j} g1 b{j} b fet\nXc{j} m g2 c{j} b fet\n"));
            fingers.insert(format!("Xa{j}"), "M1".into());
            fingers.insert(format!("Xc{j}"), "M2".into());
        }
        if control {
            // A channel between the roots leaves the individual fits
            // untouched but prevents calibration across these wires.
            deck.push_str("Xroot n g1 tail b fet\n");
            fingers.insert("Xroot".into(), "M1".into());
        }
        let source = Source {
            schematic: &schematic,
            fingers: &fingers,
            observed: &BTreeSet::new(),
        };
        let report = source.sizing(&extraction(deck.trim())).unwrap();
        assert_eq!(report.selection, Selection::Matched);
        // Replace the 64 M1 fingers by an equal test resistance, then
        // solve the actual emitted cards. The control's Xroot is open.
        let mut ids = BTreeMap::from([("n", 0), ("tail", 1)]);
        let mut index = |name| {
            let next = ids.len();
            *ids.entry(name).or_insert(next)
        };
        // Each arm has 0.25 ohms in common and mean 41.5
        // ohms per finger. The probe adds half the two arms' sum.
        let load = 0.25 * 64. + 41.5;
        let mut edges = Vec::new();
        for card in &report.cards.cards {
            match card.element.as_ref().unwrap() {
                Element::Resistor(r) => edges.push((
                    index(&r.nets[0]),
                    index(&r.nets[1]),
                    circuit_cards::number(&r.value, 0).unwrap(),
                )),
                Element::Device(d) if card.name.starts_with("Xa") => {
                    edges.push((index(&d.nets[0]), index(&d.nets[2]), load))
                }
                _ => {}
            }
        }
        // Reversing the low three bits makes a+b exactly 27+16*k
        // throughout the k-th set, in parallel across all 64 paths.
        let expected = 0.5
            + 1. / (0..8)
                .map(|k| 8. / (load + f64::from(27 + 16 * k)))
                .sum::<f64>();
        let r = solve::Factor::new(ids.len(), &edges)
            .unwrap()
            .solve(&vec![(1, 1)])
            .unwrap()[1];
        (r / expected - 1.).abs()
    };
    let before = build(true);
    let after = build(false);
    assert!(before > 5e-6 && after < 1e-8, "{before} {after}");
}

#[test]
fn keep_symmetric_gates_only_when_the_interior_savings_pay_for_them() {
    let mut plain = matched_pair();
    let Some(module::Body::Netlist(netlist)) = &mut plain.modules[0].body else {
        unreachable!()
    };
    netlist.nets = ["g1", "g2", "tail", "n", "b"].map(String::from).to_vec();
    let mut symmetric = plain.clone();
    let Some(module::Body::Netlist(netlist)) = &mut symmetric.modules[0].body else {
        unreachable!()
    };
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::from(
            circuit_rust_proto::ledare::SymmetryPair {
                a: "M1".into(),
                b: "M2".into(),
                ..Default::default()
            },
        )),
        ..Default::default()
    });
    let images =
        circuit::symmetry::partial(&circuit::modules::Modules::of(&symmetric), "top").unwrap();
    assert_eq!(images["g1"], "g2");
    assert_eq!(images["tail"], "tail");

    let mirror = Intent {
        kind: Some(intent::Kind::from(
            circuit_rust_proto::ledare::MirroredPair {
                a: "M1".into(),
                b: "M2".into(),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    let mut ambiguous = symmetric.clone();
    let Some(module::Body::Netlist(netlist)) = &mut ambiguous.modules[0].body else {
        unreachable!()
    };
    netlist.intents.push(mirror);
    assert!(circuit::symmetry::partial(&circuit::modules::Modules::of(&ambiguous), "top").is_err());

    // The distributed fit saves 63 contacts per gate. Matching protects
    // both source contacts. Only the interior pass can reduce the tail.
    let mut fingers = BTreeMap::new();
    let mut gates = BTreeSet::new();
    let mut text = String::new();
    for (device, source) in [(1, "tail"), (2, "far")] {
        for j in 0..64 {
            let gate = format!("p{device}_{j}");
            let x = format!("X{device}_{j}");
            text += &format!("R{device}_{j} g{device} {gate} 8\n{x} n {gate} {source} b fet\n");
            fingers.insert(x, format!("M{device}"));
            gates.insert(gate);
        }
    }
    let source = Source {
        schematic: &symmetric,
        fingers: &fingers,
        observed: &BTreeSet::new(),
    };
    for (count, coupled) in [
        (1, false),
        (125, false),
        (126, false),
        (140, false),
        (140, true),
    ] {
        // With a coupling on each finger the extra cards, independently
        // of node count, can make retaining both gate banks too costly.
        let mut extra = String::new();
        if coupled {
            for j in 0..64 {
                extra += &format!("C{j} p1_{j} p2_{j} 0.1f\n");
            }
        }
        let mut line = "Rstart tail t0 1\n".to_string();
        for j in 1..count {
            line += &format!("Rt{j} t{} t{j} 1\n", j - 1);
        }
        let module = extraction(&format!("{text}{extra}{line}Rend t{} far 1", count - 1));
        let base = source
            .model(&module, Method::Distributed, Guard::Matched)
            .unwrap();
        let fallback = Source {
            schematic: &plain,
            ..source
        }
        .sizing(&module)
        .unwrap();
        assert_eq!(fallback.selection, Selection::Matched);
        assert_eq!(fallback.cards, base);
        let chosen = source.sizing(&module).unwrap();
        let invalid = Source {
            schematic: &ambiguous,
            ..source
        }
        .sizing(&module)
        .unwrap();
        assert_eq!(invalid.selection, fallback.selection);
        assert_eq!(invalid.cards, fallback.cards);
        if coupled {
            let alternative = source
                .model(&module, Method::Interior, Guard::None)
                .unwrap();
            assert!(
                circuit_cards::nodes(&module, &alternative).len()
                    < circuit_cards::nodes(&module, &base).len()
            );
            assert!(alternative.cards.len() > base.cards.len());
        }
        if count < 126 || coupled {
            assert_eq!(chosen.selection, Selection::Matched);
            assert_eq!(chosen.cards, base);
        } else {
            assert_eq!(chosen.selection, Selection::Hybrid);
            let held = circuit_cards::nodes(&module, &chosen.cards);
            assert!(held.contains("tail") && held.contains("far") && !held.contains("t0"));
            assert!(gates.iter().all(|n| held.contains(n.as_str())));
            assert!(held.len() <= circuit_cards::nodes(&module, &base).len());
            assert!(chosen.cards.cards.len() <= base.cards.len());
        }
    }
}

#[test]
fn an_untouched_pair_does_not_change_unrelated_wiring() {
    let mut paired = matched_pair();
    let Some(module::Body::Netlist(netlist)) = &mut paired.modules[0].body else {
        unreachable!()
    };
    netlist.nets = ["g1", "g2", "g3", "tail", "n", "b"]
        .map(String::from)
        .to_vec();
    netlist.devices.push(mos("M3", "g3", "tail"));
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::from(
            circuit_rust_proto::ledare::SymmetryPair {
                a: "M1".into(),
                b: "M2".into(),
                ..Default::default()
            },
        )),
        ..Default::default()
    });
    let images =
        circuit::symmetry::partial(&circuit::modules::Modules::of(&paired), "top").unwrap();
    assert_eq!(images["g1"], "g2");
    // All the gate savings come from M3. The paired gates already
    // have only one contact apiece. An interior pass would shrink the
    // tail, but would preserve no additional paired contacts.
    let mut text = String::from("X1 n g1 tail b fet\nX2 n g2 far b fet\nR1 tail t0 1\n");
    let mut fingers = BTreeMap::from([("X1".into(), "M1".into()), ("X2".into(), "M2".into())]);
    for j in 0..128 {
        text += &format!(
            "Rg{j} g3 p{j} 8\nX3_{j} n p{j} tail b fet\nRt{j} t{j} t{} 1\n",
            j + 1
        );
        fingers.insert(format!("X3_{j}"), "M3".into());
    }
    let module = extraction(&format!("{text}Rend t128 far 1"));
    let source = Source {
        schematic: &paired,
        fingers: &fingers,
        observed: &BTreeSet::new(),
    };
    let plan = source.plan(&module, Guard::Matched).unwrap();
    let base = plan.fit(Method::Distributed).unwrap();
    let extra = plan.interior(&base, Guard::None).unwrap();
    assert!(extra.cards.len() < base.cards.len());
    let chosen = source.sizing(&module).unwrap();
    assert_eq!(chosen.selection, Selection::Matched);
    assert_eq!(chosen.cards, base);
}

#[test]
fn keep_the_mapped_gates_of_a_partially_mirrored_pair() {
    let mut mirrored = matched_pair();
    let Some(module::Body::Netlist(netlist)) = &mut mirrored.modules[0].body else {
        unreachable!()
    };
    // Only the left branch drives the third gate. There is no exact
    // symmetry, but the input gates still have a mirror image.
    netlist.nets = ["g1", "g2", "tail", "n", "out", "b"]
        .map(String::from)
        .to_vec();
    let Some(device::Kind::Mosfet(right)) = &mut netlist.devices[1].kind else {
        unreachable!()
    };
    right.d = "out".into();
    netlist.devices.push(mos("M3", "n", "tail"));
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::from(
            circuit_rust_proto::ledare::MirroredPair {
                a: "M1".into(),
                b: "M2".into(),
                ..Default::default()
            },
        )),
        ..Default::default()
    });
    let images =
        circuit::symmetry::partial(&circuit::modules::Modules::of(&mirrored), "top").unwrap();
    assert_eq!(images["g1"], "g2");

    let mut text = String::from("X3 n n tail b fet\nRstart tail t0 1\n");
    let mut fingers = BTreeMap::from([("X3".into(), "M3".into())]);
    for j in 0..128 {
        text += &format!("Rt{j} t{j} t{} 1\n", j + 1);
    }
    for (device, drain, source) in [(1, "n", "tail"), (2, "out", "far")] {
        for j in 0..64 {
            let gate = format!("p{device}_{j}");
            let x = format!("X{device}_{j}");
            text +=
                &format!("R{device}_{j} g{device} {gate} 8\n{x} {drain} {gate} {source} b fet\n");
            fingers.insert(x, format!("M{device}"));
        }
    }
    let module = extraction(&format!("{text}Rend t128 far 1"));
    let source = Source {
        schematic: &mirrored,
        fingers: &fingers,
        observed: &BTreeSet::new(),
    };
    let base = source
        .model(&module, Method::Distributed, Guard::Matched)
        .unwrap();
    let chosen = source.sizing(&module).unwrap();
    assert_eq!(chosen.selection, Selection::Hybrid);
    assert_ne!(chosen.cards, base);
    let held = circuit_cards::nodes(&module, &chosen.cards);
    assert!(!held.contains("t0"));
    for j in 0..64 {
        for device in [1, 2] {
            assert!(held.contains(&format!("p{device}_{j}")));
        }
    }
}
