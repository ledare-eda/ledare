// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The same wiring's parts, as matching_wiring.py's tests held them: the
//! nets that the members share, the contacts that several terminals enter
//! by, a member's wiring per unit, regions joined, a unit's nodes joined by
//! the dense solve, and units' resistances on networks of known answers.

use super::*;

/// gf180mcuD's rules, of the descriptor in the test's runfiles.
fn gf180() -> Tech {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("the descriptor");
    Tech::new(pdk).expect("gf180mcuD's rules")
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn member(name: &str, terminals: &[(&str, &str)]) -> (String, Terminals) {
    let terminals = (terminals.iter())
        .map(|(t, net)| (t.to_string(), net.to_string()))
        .collect();
    (name.to_string(), terminals)
}

fn nodes(of: &[usize]) -> Nodes {
    of.iter().copied().collect()
}

/// The nets that the same wiring compares: every member's gate, as their
/// gates', a diode's drain on it being another terminal; and a net that
/// one of every member's source and drain is on; in the order of their
/// names; none of no member.
#[test]
fn the_nets_that_the_members_share() {
    let terminals = |nets: &[&str]| {
        vec!["g".to_string(), "s".to_string(), "d".to_string()]
            .into_iter()
            .zip(nets.iter().map(|n| n.to_string()))
            .collect::<Vec<_>>()
    };
    let ends = vec!["s".to_string(), "d".to_string()];
    assert_eq!(
        shared(&[
            ("M1".to_string(), terminals(&["x", "vss", "x"])),
            ("M2".to_string(), terminals(&["x", "vss", "out"])),
        ]),
        Some(vec![
            ("vss".to_string(), ends.clone()),
            ("x".to_string(), vec!["g".to_string()]),
        ])
    );
    assert_eq!(
        shared(&[
            ("M1".to_string(), terminals(&["inp", "tail", "outn"])),
            ("M2".to_string(), terminals(&["inn", "outp", "tail"])),
        ]),
        Some(vec![("tail".to_string(), ends)])
    );
    // A resistor's a and b, which have no gate.
    assert_eq!(
        shared(&[
            member("R1", &[("a", "n"), ("b", "m")]),
            member("R2", &[("a", "m"), ("b", "p")]),
        ]),
        Some(vec![(
            "m".to_string(),
            vec!["a".to_string(), "b".to_string()]
        )])
    );
    assert_eq!(shared(&[]), None);
}

/// A region that several terminals enter, its resistance their models',
/// is each's at its contacts nearest where it enters, a contact as near
/// two being both's; a region that one enters is its own, as is a region
/// whose contacts no cut places.
#[test]
fn contacts_that_several_terminals_enter_by() {
    let places: HashMap<i64, (f64, f64)> =
        HashMap::from([(1, (5.0, 5.0)), (2, (20.0, 5.0)), (3, (35.0, 5.0))]);
    let set = |of: &[i64]| of.iter().copied().collect::<BTreeSet<i64>>();
    assert_eq!(
        shares(
            &[1, 2, 3],
            &[rect(0, 0, 10, 10), rect(30, 0, 40, 10)],
            &places
        ),
        [set(&[1, 2]), set(&[2, 3])]
    );
    assert_eq!(
        shares(&[1, 2, 3], &[rect(0, 0, 10, 10)], &places),
        [set(&[1, 2, 3])]
    );
    assert_eq!(
        shares(&[1, 4], &[rect(0, 0, 10, 10), rect(30, 0, 40, 10)], &places),
        [set(&[1, 4]), set(&[1, 4])]
    );
    // A contact 10.5 nm from one entry and 9.5 from the other is both's,
    // within `TIE_NM`.
    let between: HashMap<i64, (f64, f64)> =
        HashMap::from([(1, (5.0, 5.0)), (2, (20.5, 5.0)), (3, (35.0, 5.0))]);
    assert_eq!(
        shares(
            &[1, 2, 3],
            &[rect(0, 0, 10, 10), rect(30, 0, 40, 10)],
            &between
        ),
        [set(&[1, 2]), set(&[2, 3])]
    );
    // A terminal nearest no contact of its own takes those nearest it.
    let far: HashMap<i64, (f64, f64)> = HashMap::from([(1, (0.0, 0.0)), (2, (2.0, 0.0))]);
    assert_eq!(
        shares(&[1, 2], &[rect(0, 0, 0, 0), rect(100, 0, 110, 0)], &far),
        [set(&[1, 2]), set(&[2])]
    );
}

/// A member's units are in parallel to the node: their harmonic mean, 0
/// where one is at the node.
#[test]
fn a_members_wiring_per_unit() {
    assert_eq!(per_unit(&[10.0]), 10.0);
    assert!((per_unit(&[1.0, 19.0]) - 1.9).abs() < 1e-12);
    assert_eq!(per_unit(&[0.0, 5.0]), 0.0);
}

/// Each region's contacts stand for one node, by the union that the Python
/// made, the first of each region's standing for the rest.
#[test]
fn regions_joined() {
    assert_eq!(joined(5, &[]), [0, 1, 2, 3, 4]);
    assert_eq!(joined(5, &[nodes(&[1, 3])]), [0, 1, 2, 1, 4]);
    assert_eq!(
        joined(6, &[nodes(&[4, 2]), nodes(&[5, 4])]),
        [0, 1, 2, 3, 2, 2]
    );
}

/// The sum of a block's inverse, as NumPy's `inv` gave it: 2/3 of
/// [[2, 1], [1, 2]], 1/2 of the identity's double; a block of no inverse
/// refused, as NumPy's LinAlgError.
#[test]
fn a_units_nodes_joined_by_the_dense_solve() {
    let found = joined_conductance(vec![2.0, 1.0, 1.0, 2.0], 2).expect("an inverse");
    assert!((found - 2.0 / 3.0).abs() < 1e-15, "{found}");
    let found = joined_conductance(vec![0.0, 1.0, 1.0, 0.0], 2).expect("a pivot");
    assert!((found - 2.0).abs() < 1e-15, "{found}");
    assert_eq!(joined_conductance(vec![4.0], 1).expect("one node"), 0.25);
    assert!(matches!(
        joined_conductance(vec![1.0, 1.0, 1.0, 1.0], 2),
        Err(Failure::Singular)
    ));
}

/// A network of poly faces alone, each a conductance of `factor` over poly's
/// sheet, from `a` to `b`.
fn poly_network(nodes: usize, edges: &[(i64, i64, f64)]) -> Network {
    Network {
        net: "n".to_string(),
        nodes,
        a: edges.iter().map(|e| e.0).collect(),
        b: edges.iter().map(|e| e.1).collect(),
        layers: vec!["poly".to_string()],
        face_layer: vec![0; edges.len()],
        face_factor: edges.iter().map(|e| e.2).collect(),
        ..Default::default()
    }
}

/// A chain of 7 ohm steps from the node, 0 to 1 to 2 to 3, and a node of
/// its own, 4: each unit's resistance to the node, 0 at it and infinite
/// where nothing joins it; a unit of two nodes joined, as far as the
/// nearer; a region joined whole, its far contact as near as its near one;
/// and two paths in parallel.
#[test]
fn units_resistances_on_networks_of_known_answers() {
    let tech = gf180();
    let chain = poly_network(5, &[(0, 1, 1.0), (1, 2, 1.0), (2, 3, 1.0)]);
    let near = |found: f64, expected: f64| (found - expected).abs() <= 1e-12 * expected;
    let found = resistances(
        &chain,
        &tech,
        7.0,
        &nodes(&[0]),
        &[
            nodes(&[3]),
            nodes(&[2]),
            nodes(&[0]),
            nodes(&[4]),
            nodes(&[2, 3]),
        ],
        &[],
    )
    .expect("the chain's resistances");
    assert!(near(found[0], 21.0), "{found:?}");
    assert!(near(found[1], 14.0), "{found:?}");
    assert_eq!(found[2], 0.0);
    assert_eq!(found[3], f64::INFINITY);
    assert!(near(found[4], 14.0), "{found:?}");
    let whole = resistances(
        &chain,
        &tech,
        7.0,
        &nodes(&[0]),
        &[nodes(&[3])],
        &[nodes(&[2, 3])],
    )
    .expect("the chain's resistances, a region joined");
    assert!(near(whole[0], 14.0), "{whole:?}");
    // 0 to 1 at 7 ohms, then 1 to 2 by two paths of 7 ohms each, 3.5.
    let parallel = poly_network(4, &[(0, 1, 1.0), (1, 2, 1.0), (1, 3, 1.0), (3, 2, 2.0)]);
    let found = resistances(&parallel, &tech, 7.0, &nodes(&[0]), &[nodes(&[2])], &[])
        .expect("the parallel paths' resistances");
    // 1 to 2: 7 ohms beside 7 + 3.5, 4.2; with 0 to 1's 7, 11.2.
    assert!(near(found[0], 11.2), "{found:?}");
}

/// Spreads tied, of which the first is named: equal, within 1e-6 of the
/// larger, or both within 1e-7 of nought; not a NaN, nor a spread beside
/// an infinite one.
#[test]
fn spreads_tied() {
    assert!(tied(0.17000204751491, 0.170002047514916));
    assert!(tied(f64::INFINITY, f64::INFINITY));
    assert!(tied(0.0, 1.3e-15));
    assert!(tied(5e-8, 9e-8));
    assert!(!tied(0.17, 0.1700002));
    assert!(!tied(0.0, 2e-7));
    assert!(!tied(f64::NAN, f64::NAN));
    assert!(!tied(0.17, f64::INFINITY));
}
