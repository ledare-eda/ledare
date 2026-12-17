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

/// Reference batch-solve `resistances` (allocating the full `rows × terminal`
/// matrix) for parity verification against the single-RHS implementation.
fn batch_resistances(
    network: &Network,
    tech: &Tech,
    poly: f64,
    node: &Nodes,
    units: &[Nodes],
    whole: &[Nodes],
) -> Result<Vec<f64>, Failure> {
    let n = network.nodes;
    let rep = joined(n, whole);
    let g_all = conductances(network, tech, Resistances::Typical, Some(poly))?;
    let (mut a, mut b, mut g) = (Vec::new(), Vec::new(), Vec::new());
    for ((&from, &to), &conductance) in network.a.iter().zip(&network.b).zip(&g_all) {
        let (x, y) = (rep[from as usize], rep[to as usize]);
        if x != y {
            a.push(x);
            b.push(y);
            g.push(conductance);
        }
    }
    let node: Nodes = node.iter().map(|&k| rep[k]).collect();
    let units: Vec<Nodes> = (units.iter())
        .map(|unit| unit.iter().map(|&k| rep[k]).collect())
        .collect();
    let piece = pieces(n, &a, &b);
    let reached: HashSet<usize> = node.iter().map(|&k| piece[k]).collect();
    let reps: BTreeSet<usize> = rep.iter().copied().collect();
    let kept: Vec<usize> = (reps.into_iter())
        .filter(|k| !node.contains(k) && reached.contains(&piece[*k]))
        .collect();
    let row: HashMap<usize, usize> = kept.iter().enumerate().map(|(i, &k)| (k, i)).collect();
    let touches = |unit: &Nodes| unit.iter().any(|k| node.contains(k));
    let terminal: BTreeSet<usize> = (units.iter())
        .filter(|unit| !touches(unit))
        .flat_map(|unit| unit.iter().copied().filter(|k| row.contains_key(k)))
        .collect();
    let mut found: Vec<f64> = (units.iter())
        .map(|unit| if touches(unit) { 0.0 } else { f64::INFINITY })
        .collect();
    if terminal.is_empty() {
        return Ok(found);
    }
    let piece_nodes: Vec<usize> = kept.iter().chain(&node).copied().collect();
    let grounded: Vec<usize> = node.iter().copied().collect();
    let a64: Vec<i64> = a.iter().map(|&k| k as i64).collect();
    let b64: Vec<i64> = b.iter().map(|&k| k as i64).collect();
    let Some(factored) = solve::factor(n, &a64, &b64, &piece_nodes, &grounded, &g)? else {
        return Ok(found);
    };
    let column: HashMap<usize, usize> = terminal.iter().enumerate().map(|(j, &k)| (k, j)).collect();
    let rows = kept.len();
    let mut potentials = vec![0.0; rows * terminal.len()];
    for (&k, &j) in &column {
        potentials[j * rows + row[&k]] = 1.0;
    }
    factored.solve(&mut potentials, terminal.len())?;
    for (i, unit) in units.iter().enumerate() {
        if touches(unit) || !unit.iter().all(|k| row.contains_key(k)) {
            continue;
        }
        let m = unit.len();
        let mut block = Vec::with_capacity(m * m);
        for r in unit {
            for c in unit {
                block.push(potentials[column[c] * rows + row[r]]);
            }
        }
        found[i] = 1.0 / joined_conductance(block, m)?;
    }
    Ok(found)
}

/// Single-RHS solve matches batch solve bit for bit across single-node units,
/// multi-node units that share contacts with each other, partially unreached
/// units, and grounded units.
#[test]
fn single_rhs_solve_matches_batch_solve_with_shared_contacts() {
    let tech = gf180();
    // Ladder/mesh of 10 nodes (0 grounded, 9 disconnected), with units sharing
    // nodes {2, 3} and {3, 4}, a single-node unit {5}, a grounded unit {0, 1},
    // a partially unreached unit {6, 9}, and an empty unit.
    let net = poly_network(
        10,
        &[
            (0, 1, 1.0),
            (1, 2, 1.5),
            (2, 3, 2.0),
            (3, 4, 0.7),
            (4, 5, 1.3),
            (1, 6, 0.9),
            (6, 7, 1.1),
            (7, 3, 0.6),
            (2, 8, 1.2),
            (8, 5, 0.8),
        ],
    );
    let units = vec![
        nodes(&[2, 3]),
        nodes(&[3, 4]),
        nodes(&[2, 3, 4]),
        nodes(&[5]),
        nodes(&[0, 1]),
        nodes(&[6, 9]),
        nodes(&[9]),
        Nodes::new(),
    ];
    let got = resistances(&net, &tech, 7.0, &nodes(&[0]), &units, &[]).expect("single-rhs");
    let want = batch_resistances(&net, &tech, 7.0, &nodes(&[0]), &units, &[]).expect("batch");
    assert_eq!(
        got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        want.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    );
}

fn synthetic_wiring(
    tech: Tech,
    network: Network,
    inlets: Vec<Inlet>,
    held: HashSet<i64>,
) -> Wiring {
    let mut wiring = Wiring::new(
        em_network::Cell::default(),
        em_network::Rules::default(),
        tech,
        7.0,
        inlets,
        held,
    );
    wiring.insert_network(network);
    wiring
}

fn inlet(device: &str, terminal: &str, region: i64, x: i64) -> Inlet {
    Inlet {
        device: device.to_string(),
        terminal: terminal.to_string(),
        region,
        entry: rect(x, 0, x + 100, 100),
        body: false,
    }
}

fn contact_entries(ids: &[i64]) -> Vec<(i64, em_network::Amount)> {
    ids.iter()
        .map(|&k| (k, em_network::Amount::Int(1)))
        .collect()
}

fn pin_at(node: i64) -> [em_network::Exit; 3] {
    let exit = em_network::Exit {
        nodes: vec![node],
        name: "pin".to_string(),
    };
    [exit.clone(), exit.clone(), exit]
}

/// Multiple groups sharing a pinned net with dead-end single-entry plate
/// regions collapse all dead-end plates unconditionally, match uncontracted
/// `resistances(...)`, and factor the net only once across all groups.
#[test]
fn dead_end_single_entry_regions_collapse_and_reuse_one_factorization_on_pinned_net() {
    let tech = gf180();
    // Bus nodes 0..=5 (0 is the pin); 4 MIM-like dead-end single-entry plates
    // (regions 10, 20, 30, 40) each have 5 internal nodes attached to the bus
    // through a single boundary vertex.
    let mut edges: Vec<(i64, i64, f64)> = vec![
        (0, 1, 1.0),
        (1, 2, 1.2),
        (2, 3, 0.8),
        (3, 4, 1.5),
        (4, 5, 0.9),
    ];
    let mut contacts = Vec::new();
    let mut inlets = Vec::new();
    let devices = ["C0", "C1", "C2", "C3"];
    let bus_taps = [1i64, 2, 4, 5];
    let mut next_node = 6i64;
    let mut plate_nodes: Vec<Vec<i64>> = Vec::new();
    for (idx, (&dev, &tap)) in devices.iter().zip(&bus_taps).enumerate() {
        let base = next_node;
        next_node += 5;
        let ids: Vec<i64> = (base..base + 5).collect();
        // Attach only the middle node `base + 2` to the bus (not the minimum
        // node `base`, verifying articulation-vertex contraction).
        edges.push((tap, base + 2, 2.0 + idx as f64 * 0.3));
        // Internal mesh edges inside the plate.
        edges.push((base, base + 1, 3.0));
        edges.push((base + 1, base + 2, 3.0));
        edges.push((base + 2, base + 3, 3.0));
        edges.push((base + 3, base + 4, 3.0));
        edges.push((base, base + 4, 1.5));
        let region = (idx as i64 + 1) * 10;
        contacts.push((region, contact_entries(&ids)));
        inlets.push(inlet(dev, "a", region, idx as i64 * 1000));
        plate_nodes.push(ids);
    }
    let mut net = poly_network(next_node as usize, &edges);
    net.net = "top".to_string();
    net.pins = vec![pin_at(0)];
    net.contacts = contacts;

    let net_ref = net.clone();
    let mut wiring = synthetic_wiring(gf180(), net, inlets, HashSet::new());
    let named = HashMap::from([("top".to_string(), "top".to_string())]);
    let nets = vec![("top".to_string(), vec!["a".to_string(), "b".to_string()])];

    // Group 1: (C0, C1) and Group 2: (C2, C3) and Group 3: (C0, C3).
    let groups = [
        ("C0", "C1", 0usize, 1usize),
        ("C2", "C3", 2usize, 3usize),
        ("C0", "C3", 0usize, 3usize),
    ];
    for &(m0, m1, i0, i1) in &groups {
        let flat = vec![
            (m0.to_string(), m0.to_string()),
            (m1.to_string(), m1.to_string()),
        ];
        let members = vec![
            member(m0, &[("a", "top"), ("b", "b0")]),
            member(m1, &[("a", "top"), ("b", "b1")]),
        ];
        let (verdict, spreads) = same_wiring(
            Some(&mut wiring),
            &flat,
            &members,
            &nets,
            &named,
            None,
            "plate",
        )
        .expect("same_wiring");

        // Compare against uncontracted `resistances(...)` where ONLY the
        // current group's plates are in `whole`.
        let u0: Nodes = plate_nodes[i0].iter().map(|&k| k as usize).collect();
        let u1: Nodes = plate_nodes[i1].iter().map(|&k| k as usize).collect();
        let uncontracted = resistances(
            &net_ref,
            &tech,
            7.0,
            &nodes(&[0]),
            &[u0.clone(), u1.clone()],
            &[u0, u1],
        )
        .expect("uncontracted");
        let largest = uncontracted[0].max(uncontracted[1]);
        let expected_spread = (largest - uncontracted[0].min(uncontracted[1])) / largest * 100.0;
        assert!(
            (spreads[0].1 - expected_spread).abs() <= 1e-11 * expected_spread.max(1.0),
            "{m0}+{m1}: got {} vs expected {}",
            spreads[0].1,
            expected_spread
        );
        assert_eq!(verdict.value, Some(spreads[0].1));
    }
    // All three groups on pinned net "top" must share ONE factorization.
    assert_eq!(wiring.factor_count(), 1);
}

/// On a pinless net (`others` is ground, varying per group), regions
/// overlapping `grounded` are never contracted and each group's grounded set
/// re-factors accurately to match uncontracted `resistances(...)`.
#[test]
fn pinless_net_never_contracts_grounded_regions_and_matches_uncontracted() {
    let tech = gf180();
    // Bus 0-1-2-3 with 4 single-entry regions (each 3 nodes, attached at 1 vertex).
    let edges = vec![
        (0, 1, 1.0),
        (1, 2, 0.7),
        (2, 3, 1.4),
        // Region 1 (C0): nodes 4, 5, 6 attached to bus 0 via 4
        (0, 4, 2.0),
        (4, 5, 3.0),
        (5, 6, 3.0),
        // Region 2 (C1): nodes 7, 8, 9 attached to bus 1 via 7
        (1, 7, 2.0),
        (7, 8, 3.0),
        (8, 9, 3.0),
        // Region 3 (C2): nodes 10, 11, 12 attached to bus 2 via 10
        (2, 10, 2.0),
        (10, 11, 3.0),
        (11, 12, 3.0),
        // Region 4 (C3): nodes 13, 14, 15 attached to bus 3 via 13
        (3, 13, 2.0),
        (13, 14, 3.0),
        (14, 15, 3.0),
    ];
    let mut net = poly_network(16, &edges);
    net.net = "mid".to_string();
    net.contacts = vec![
        (1, contact_entries(&[4, 5, 6])),
        (2, contact_entries(&[7, 8, 9])),
        (3, contact_entries(&[10, 11, 12])),
        (4, contact_entries(&[13, 14, 15])),
    ];
    let inlets = vec![
        inlet("C0", "a", 1, 0),
        inlet("C1", "a", 2, 1000),
        inlet("C2", "a", 3, 2000),
        inlet("C3", "a", 4, 3000),
    ];
    let net_ref = net.clone();
    let mut wiring = synthetic_wiring(gf180(), net, inlets, HashSet::new());
    let named = HashMap::from([("mid".to_string(), "mid".to_string())]);
    let nets = vec![("mid".to_string(), vec!["a".to_string(), "b".to_string()])];

    // Group 1: (C0, C1) -> others = C2 U C3 = {10..=15}
    let (_, s1) = same_wiring(
        Some(&mut wiring),
        &[("C0".into(), "C0".into()), ("C1".into(), "C1".into())],
        &[
            member("C0", &[("a", "mid"), ("b", "x")]),
            member("C1", &[("a", "mid"), ("b", "y")]),
        ],
        &nets,
        &named,
        None,
        "plate",
    )
    .expect("group 1");
    let r1 = resistances(
        &net_ref,
        &tech,
        7.0,
        &nodes(&[10, 11, 12, 13, 14, 15]),
        &[nodes(&[4, 5, 6]), nodes(&[7, 8, 9])],
        &[nodes(&[4, 5, 6]), nodes(&[7, 8, 9])],
    )
    .expect("ref 1");
    let exp1 = (r1[0].max(r1[1]) - r1[0].min(r1[1])) / r1[0].max(r1[1]) * 100.0;
    assert!((s1[0].1 - exp1).abs() <= 1e-11 * exp1.max(1.0));

    // Group 2: (C2, C3) -> others = C0 U C1 = {4..=9} (different grounded set!)
    let (_, s2) = same_wiring(
        Some(&mut wiring),
        &[("C2".into(), "C2".into()), ("C3".into(), "C3".into())],
        &[
            member("C2", &[("a", "mid"), ("b", "x")]),
            member("C3", &[("a", "mid"), ("b", "y")]),
        ],
        &nets,
        &named,
        None,
        "plate",
    )
    .expect("group 2");
    let r2 = resistances(
        &net_ref,
        &tech,
        7.0,
        &nodes(&[4, 5, 6, 7, 8, 9]),
        &[nodes(&[10, 11, 12]), nodes(&[13, 14, 15])],
        &[nodes(&[10, 11, 12]), nodes(&[13, 14, 15])],
    )
    .expect("ref 2");
    let exp2 = (r2[0].max(r2[1]) - r2[0].min(r2[1])) / r2[0].max(r2[1]) * 100.0;
    assert!((s2[0].1 - exp2).abs() <= 1e-11 * exp2.max(1.0));
    assert_eq!(wiring.factor_count(), 2);
}

/// Multi-boundary non-member regions (e.g. a plate with 2 separate cut arrays
/// or a poly bar bridging two bus nodes), regions overlapping a pin, regions
/// sharing nodes with another region, and regions with internal 0 S / NaN edges
/// are NEVER collapsed as dead-end regions.
#[test]
fn non_dead_end_regions_are_never_collapsed_for_non_members() {
    let tech = gf180();
    // Bus: pin at 0 -> 1 -> 2 -> 3 (unit steps of 7 ohms each).
    // Non-member region 99 (`C_BRIDGE`) has nodes {4, 5} with a high-resistance
    // internal edge (4, 5, g=0.01) and TWO boundary vertices: (1, 4, g=10.0)
    // and (3, 5, g=10.0). If region 99 were wrongly collapsed, it would short
    // bus node 1 to bus node 3!
    let edges = vec![
        (0, 1, 1.0),
        (1, 2, 1.0),
        (2, 3, 1.0),
        (1, 4, 10.0),
        (4, 5, 0.01),
        (5, 3, 10.0),
        // Member C0 at 1 (via 6), Member C1 at 3 (via 7)
        (1, 6, 10.0),
        (3, 7, 10.0),
    ];
    let mut net = poly_network(8, &edges);
    net.net = "bus".to_string();
    net.pins = vec![pin_at(0)];
    net.contacts = vec![
        (1, contact_entries(&[6])),
        (2, contact_entries(&[7])),
        (99, contact_entries(&[4, 5])),
    ];
    let g_all = conductances(&net, &tech, Resistances::Typical, Some(7.0)).expect("g");
    let inlets = vec![
        inlet("C0", "a", 1, 0),
        inlet("C1", "a", 2, 1000),
        inlet("C_BRIDGE", "a", 99, 2000),
    ];
    assert!(
        !find_dead_end_regions(&net, &g_all, &inlets).contains(&99),
        "multi-boundary region must not be dead-end"
    );

    let net_ref = net.clone();
    let mut wiring = synthetic_wiring(gf180(), net, inlets, HashSet::new());
    let named = HashMap::from([("bus".to_string(), "bus".to_string())]);
    let nets = vec![("bus".to_string(), vec!["a".to_string(), "b".to_string()])];
    let (_, spreads) = same_wiring(
        Some(&mut wiring),
        &[("C0".into(), "C0".into()), ("C1".into(), "C1".into())],
        &[
            member("C0", &[("a", "bus"), ("b", "x")]),
            member("C1", &[("a", "bus"), ("b", "y")]),
        ],
        &nets,
        &named,
        None,
        "plate",
    )
    .expect("same_wiring");
    let expected_r = resistances(
        &net_ref,
        &tech,
        7.0,
        &nodes(&[0]),
        &[nodes(&[6]), nodes(&[7])],
        &[nodes(&[6]), nodes(&[7])],
    )
    .expect("uncontracted");
    let expected_spread = (expected_r[1] - expected_r[0]) / expected_r[1] * 100.0;
    assert!((spreads[0].1 - expected_spread).abs() <= 1e-11 * expected_spread);
    // Confirm the spread would have been drastically smaller if 99 had shorted 1 to 3.
    let shorted_r = resistances(
        &net_ref,
        &tech,
        7.0,
        &nodes(&[0]),
        &[nodes(&[6]), nodes(&[7])],
        &[nodes(&[6]), nodes(&[7]), nodes(&[4, 5])],
    )
    .expect("shorted");
    let shorted_spread = (shorted_r[1] - shorted_r[0]) / shorted_r[1] * 100.0;
    assert!(
        (expected_spread - shorted_spread).abs() > 10.0,
        "test must distinguish contracted vs uncontracted: {expected_spread} vs {shorted_spread}"
    );

    // Region sharing a node with another region is rejected.
    let mut shared_net = poly_network(5, &[(0, 1, 1.0), (1, 2, 1.0), (2, 3, 1.0), (3, 4, 1.0)]);
    shared_net.contacts = vec![
        (10, contact_entries(&[2, 3])),
        (20, contact_entries(&[3, 4])),
    ];
    let g_shared = conductances(&shared_net, &tech, Resistances::Typical, Some(7.0)).expect("g");
    assert!(find_dead_end_regions(&shared_net, &g_shared, &[]).is_empty());

    // Region with a 0 S internal edge leaving an ungrounded island is NOT
    // collapsed, so `same_wiring` still reports the ungrounded error.
    let mut zero_net = poly_network(
        5,
        &[
            (0, 1, 1.0),
            (1, 2, 1.0),
            (1, 3, 1.0),
            (3, 4, 0.0), // 0 S edge inside region 50!
        ],
    );
    zero_net.net = "z".to_string();
    zero_net.pins = vec![pin_at(0)];
    zero_net.contacts = vec![
        (1, contact_entries(&[1])),
        (2, contact_entries(&[2])),
        (50, contact_entries(&[3, 4])),
    ];
    let g_zero = conductances(&zero_net, &tech, Resistances::Typical, Some(7.0)).expect("g");
    let z_inlets = vec![
        inlet("C0", "a", 1, 0),
        inlet("C1", "a", 2, 1000),
        inlet("C_ZERO", "a", 50, 2000),
    ];
    assert!(
        !find_dead_end_regions(&zero_net, &g_zero, &z_inlets).contains(&50),
        "region with internal 0 S island must not be dead-end"
    );
    let mut z_wiring = synthetic_wiring(gf180(), zero_net, z_inlets, HashSet::new());
    let z_err = same_wiring(
        Some(&mut z_wiring),
        &[("C0".into(), "C0".into()), ("C1".into(), "C1".into())],
        &[
            member("C0", &[("a", "z"), ("b", "x")]),
            member("C1", &[("a", "z"), ("b", "y")]),
        ],
        &[("z".to_string(), vec!["a".to_string(), "b".to_string()])],
        &HashMap::from([("z".to_string(), "z".to_string())]),
        None,
        "plate",
    );
    assert!(
        matches!(
            z_err,
            Err(Failure::Refused(Refused::Solve(solve::Error::Ungrounded(
                4
            ))))
        ),
        "expected Ungrounded(4), got {z_err:?}"
    );

    // Region with a NaN internal edge is NOT collapsed, so `same_wiring`
    // still refuses it as NotFinite rather than dropping the edge.
    let mut nan_net = poly_network(
        5,
        &[(0, 1, 1.0), (1, 2, 1.0), (1, 3, 1.0), (3, 4, f64::NAN)],
    );
    nan_net.net = "n".to_string();
    nan_net.pins = vec![pin_at(0)];
    nan_net.contacts = vec![
        (1, contact_entries(&[1])),
        (2, contact_entries(&[2])),
        (55, contact_entries(&[3, 4])),
    ];
    let n_inlets = vec![
        inlet("C0", "a", 1, 0),
        inlet("C1", "a", 2, 1000),
        inlet("C_NAN", "a", 55, 2000),
    ];
    let mut n_wiring = synthetic_wiring(gf180(), nan_net, n_inlets, HashSet::new());
    let n_err = same_wiring(
        Some(&mut n_wiring),
        &[("C0".into(), "C0".into()), ("C1".into(), "C1".into())],
        &[
            member("C0", &[("a", "n"), ("b", "x")]),
            member("C1", &[("a", "n"), ("b", "y")]),
        ],
        &[("n".to_string(), vec!["a".to_string(), "b".to_string()])],
        &HashMap::from([("n".to_string(), "n".to_string())]),
        None,
        "plate",
    );
    assert!(
        matches!(
            n_err,
            Err(Failure::Refused(Refused::Solve(solve::Error::NotFinite(_))))
        ),
        "expected NotFinite, got {n_err:?}"
    );

    // Region touching a pin: pin is at node 3, region 60 has {3, 4} attached
    // to bus 1 at node 4 (single boundary vertex 4, internally connected (3,4)
    // with g=0.1). Contracting region 60 for non-member group (C0, C1) would
    // ground node 4 at 0 V instead of through g=0.1, changing the spread!
    let mut pin_net = poly_network(5, &[(0, 1, 1.0), (1, 2, 2.0), (1, 4, 1.0), (4, 3, 0.1)]);
    pin_net.net = "p".to_string();
    pin_net.pins = vec![pin_at(3)];
    pin_net.contacts = vec![
        (1, contact_entries(&[0])),
        (2, contact_entries(&[2])),
        (60, contact_entries(&[3, 4])),
    ];
    let p_ref = pin_net.clone();
    let p_inlets = vec![
        inlet("C0", "a", 1, 0),
        inlet("C1", "a", 2, 1000),
        inlet("C_PIN", "a", 60, 2000),
    ];
    let mut p_wiring = synthetic_wiring(gf180(), pin_net, p_inlets, HashSet::new());
    let (_, p_spreads) = same_wiring(
        Some(&mut p_wiring),
        &[("C0".into(), "C0".into()), ("C1".into(), "C1".into())],
        &[
            member("C0", &[("a", "p"), ("b", "x")]),
            member("C1", &[("a", "p"), ("b", "y")]),
        ],
        &[("p".to_string(), vec!["a".to_string(), "b".to_string()])],
        &HashMap::from([("p".to_string(), "p".to_string())]),
        None,
        "plate",
    )
    .expect("pin-overlapping region");
    let p_uncontracted = resistances(
        &p_ref,
        &tech,
        7.0,
        &nodes(&[3]),
        &[nodes(&[0]), nodes(&[2])],
        &[nodes(&[0]), nodes(&[2])],
    )
    .expect("uncontracted pin");
    let p_exp = (p_uncontracted[0].max(p_uncontracted[1])
        - p_uncontracted[0].min(p_uncontracted[1]))
        / p_uncontracted[0].max(p_uncontracted[1])
        * 100.0;
    let p_wrong = resistances(
        &p_ref,
        &tech,
        7.0,
        &nodes(&[3]),
        &[nodes(&[0]), nodes(&[2])],
        &[nodes(&[0]), nodes(&[2]), nodes(&[3, 4])],
    )
    .expect("wrongly contracted pin");
    let p_wrong_spread = (p_wrong[0].max(p_wrong[1]) - p_wrong[0].min(p_wrong[1]))
        / p_wrong[0].max(p_wrong[1])
        * 100.0;
    assert!(
        (p_exp - p_wrong_spread).abs() > 10.0,
        "test must distinguish pin-region contraction: {p_exp} vs {p_wrong_spread}"
    );
    assert!((p_spreads[0].1 - p_exp).abs() <= 1e-11 * p_exp.max(1.0));
}

/// `solve_units` deduplicates identical contact sets (so 8 units sharing one
/// contact set allocate only 1 dense block) and batches distinct units within
/// the block memory budget, matching `batch_resistances` bit for bit.
#[test]
fn solve_units_deduplicates_identical_contact_sets_and_bounds_block_memory() {
    let tech = gf180();
    // 16-node mesh with node 0 grounded.
    let mut edges = Vec::new();
    for k in 0..15i64 {
        edges.push((k, k + 1, 1.0 + (k % 5) as f64 * 0.25));
    }
    for k in 1..12i64 {
        edges.push((k, k + 3, 0.5));
    }
    let net = poly_network(16, &edges);
    let g_all = conductances(&net, &tech, Resistances::Typical, Some(1.0)).expect("g");
    let rep: Vec<usize> = (0..16).collect();
    let grounded = nodes(&[0]);

    // Case 1: 8 units all sharing the exact same 8-node contact set.
    let shared_set = nodes(&[2, 4, 6, 8, 10, 12, 13, 15]);
    let shared_units: Vec<Nodes> = vec![shared_set; 8];
    let prepared = match prepare_system(&net, &g_all, &rep, &grounded, &shared_units).expect("prep")
    {
        Prepared::Solve(p) => p,
        Prepared::Done(_) => panic!("expected Solve"),
    };
    let factored = solve::factor(
        net.nodes,
        &prepared.a64,
        &prepared.b64,
        &prepared.piece_nodes,
        &prepared.grounded,
        &prepared.g,
    )
    .expect("factor")
    .expect("factored");
    let mut got = prepared.found;
    let stats = solve_units_with_budget(
        &factored,
        &prepared.row,
        &prepared.node,
        &prepared.units,
        &mut got,
        BLOCK_BUDGET_BYTES,
    )
    .expect("solve_units");
    let want = batch_resistances(&net, &tech, 1.0, &grounded, &shared_units, &[]).expect("batch");
    assert_eq!(stats.unique_units, 1);
    assert_eq!(stats.batches, 1);
    assert_eq!(stats.peak_block_bytes, 8 * 8 * std::mem::size_of::<f64>());
    assert_eq!(
        got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        want.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    );

    // Case 2: 6 distinct 4-node units (128 bytes each) with a 256-byte budget
    // -> 3 batches of 2 units, peak strictly bounded to 256 bytes.
    let distinct_units = vec![
        nodes(&[1, 2, 3, 4]),
        nodes(&[2, 3, 4, 5]),
        nodes(&[3, 4, 5, 6]),
        nodes(&[4, 5, 6, 7]),
        nodes(&[5, 6, 7, 8]),
        nodes(&[6, 7, 8, 9]),
    ];
    let mut got_batched = vec![f64::INFINITY; distinct_units.len()];
    let batched_stats = solve_units_with_budget(
        &factored,
        &prepared.row,
        &prepared.node,
        &distinct_units,
        &mut got_batched,
        256,
    )
    .expect("batched");
    let want_distinct =
        batch_resistances(&net, &tech, 1.0, &grounded, &distinct_units, &[]).expect("batch");
    assert_eq!(batched_stats.unique_units, 6);
    assert_eq!(batched_stats.batches, 3);
    assert_eq!(batched_stats.peak_block_bytes, 256);
    assert_eq!(
        got_batched.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        want_distinct
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );

    // Case 3: single unit exceeding the budget runs alone in a batch of 1.
    let mut got_solo = vec![f64::INFINITY; 2];
    let solo_units = vec![nodes(&[1, 2, 3, 4]), nodes(&[6, 7, 8, 9])];
    let solo_stats = solve_units_with_budget(
        &factored,
        &prepared.row,
        &prepared.node,
        &solo_units,
        &mut got_solo,
        64,
    )
    .expect("solo");
    assert_eq!(solo_stats.batches, 2);
    assert_eq!(
        solo_stats.peak_block_bytes,
        4 * 4 * std::mem::size_of::<f64>()
    );
    assert_eq!(got_solo[0].to_bits(), want_distinct[0].to_bits());
    assert_eq!(got_solo[1].to_bits(), want_distinct[5].to_bits());
}

/// Regression: a dead-end region whose parallel internal conductances overflow
/// to infinity when summed (e.g. two 1e308 S edges between nodes 2 and 3) must
/// NOT be contracted, preserving the exact factorization refusal of the
/// uncontracted matrix. Likewise, a 0 S boundary edge into a dead-end region
/// must not be contracted.
#[test]
fn dead_end_contraction_preserves_overflowing_and_zero_boundary_refusals() {
    let tech = gf180();
    // Node 0 grounded, members 1 and 4 at 1 S to 0, passive region {2, 3}
    // attached via 1-2 at 1 S, with two parallel 1e308 S edges on 2-3.
    let mut ovf_net = poly_network(
        5,
        &[
            (0, 1, 1.0),
            (0, 4, 1.0),
            (1, 2, 1.0),
            (2, 3, 1e308),
            (2, 3, 1e308),
        ],
    );
    ovf_net.net = "ovf".to_string();
    ovf_net.pins = vec![pin_at(0)];
    ovf_net.contacts = vec![
        (10, contact_entries(&[1])),
        (20, contact_entries(&[4])),
        (30, contact_entries(&[2, 3])),
    ];
    let ovf_ref = ovf_net.clone();
    // Confirm the uncontracted network refuses (infinite diagonal/off-diagonal).
    let raw_err = resistances(
        &ovf_ref,
        &tech,
        1.0,
        &nodes(&[0]),
        &[nodes(&[1]), nodes(&[4])],
        &[],
    );
    assert!(
        matches!(
            raw_err,
            Err(Failure::Refused(Refused::Solve(solve::Error::Shape(_))))
        ),
        "expected uncontracted Shape(inf), got {raw_err:?}"
    );
    // `same_wiring` with poly=1.0 must refuse identically rather than dropping
    // the overflowing dead-end edges and passing.
    let ovf_inlets = vec![
        inlet("C0", "a", 10, 0),
        inlet("C1", "a", 20, 1000),
        inlet("C_DEAD", "a", 30, 2000),
    ];
    let mut wiring = Wiring::new(
        Cell::default(),
        Rules::default(),
        gf180(),
        1.0,
        ovf_inlets,
        HashSet::new(),
    );
    wiring.insert_network(ovf_net);
    let got_err = same_wiring(
        Some(&mut wiring),
        &[("C0".into(), "C0".into()), ("C1".into(), "C1".into())],
        &[
            member("C0", &[("a", "ovf"), ("b", "x")]),
            member("C1", &[("a", "ovf"), ("b", "y")]),
        ],
        &[("ovf".to_string(), vec!["a".to_string(), "b".to_string()])],
        &HashMap::from([("ovf".to_string(), "ovf".to_string())]),
        None,
        "plate",
    );
    assert!(
        matches!(
            got_err,
            Err(Failure::Refused(Refused::Solve(solve::Error::Shape(_))))
        ),
        "contracted wiring masked overflowing dead-end edges: {got_err:?}"
    );

    // Zero-conductance boundary edge (1-2 at 0.0 S) into {2, 3}: must not be
    // contracted and must preserve Ungrounded refusal.
    let mut zb_net = poly_network(5, &[(0, 1, 1.0), (0, 4, 1.0), (1, 2, 0.0), (2, 3, 1.0)]);
    zb_net.net = "zb".to_string();
    zb_net.pins = vec![pin_at(0)];
    zb_net.contacts = vec![
        (10, contact_entries(&[1])),
        (20, contact_entries(&[4])),
        (30, contact_entries(&[2, 3])),
    ];
    let mut zb_wiring = Wiring::new(
        Cell::default(),
        Rules::default(),
        gf180(),
        1.0,
        vec![
            inlet("C0", "a", 10, 0),
            inlet("C1", "a", 20, 1000),
            inlet("C_DEAD", "a", 30, 2000),
        ],
        HashSet::new(),
    );
    zb_wiring.insert_network(zb_net);
    let zb_err = same_wiring(
        Some(&mut zb_wiring),
        &[("C0".into(), "C0".into()), ("C1".into(), "C1".into())],
        &[
            member("C0", &[("a", "zb"), ("b", "x")]),
            member("C1", &[("a", "zb"), ("b", "y")]),
        ],
        &[("zb".to_string(), vec!["a".to_string(), "b".to_string()])],
        &HashMap::from([("zb".to_string(), "zb".to_string())]),
        None,
        "plate",
    );
    assert!(
        matches!(
            zb_err,
            Err(Failure::Refused(Refused::Solve(solve::Error::Ungrounded(
                _
            ))))
        ),
        "expected Ungrounded for 0 S boundary edge, got {zb_err:?}"
    );
}

/// The factor cache evicts a net's stale factor before rebuilding on key
/// change, evicts LRU factors across nets past `MAX_CACHED_FACTORS`, evicts
/// factors past the combined unknown-node budget before factoring a new net,
/// and still retains a single net larger than the multi-net budget for reuse.
#[test]
fn factor_cache_evicts_stale_and_bounds_across_nets() {
    let make_chain = |name: &str, len: usize| -> Network {
        let edges: Vec<(i64, i64, f64)> = (0..len as i64 - 1).map(|k| (k, k + 1, 1.0)).collect();
        let mut net = poly_network(len, &edges);
        net.net = name.to_string();
        net.pins = vec![pin_at(0)];
        net.contacts = vec![
            (1, contact_entries(&[1])),
            (2, contact_entries(&[len as i64 - 1])),
        ];
        net
    };
    let run_group = |wiring: &mut Wiring, net: &str| {
        same_wiring(
            Some(wiring),
            &[("C0".into(), "C0".into()), ("C1".into(), "C1".into())],
            &[
                member("C0", &[("a", net), ("b", "x")]),
                member("C1", &[("a", net), ("b", "y")]),
            ],
            &[(net.to_string(), vec!["a".to_string(), "b".to_string()])],
            &HashMap::from([(net.to_string(), net.to_string())]),
            None,
            "plate",
        )
        .expect("wired");
    };

    // 1. Slot cap (MAX_CACHED_FACTORS = 4) and LRU promotion across 6 nets.
    let inlets = vec![inlet("C0", "a", 1, 0), inlet("C1", "a", 2, 1000)];
    let mut wiring = Wiring::new(
        Cell::default(),
        Rules::default(),
        gf180(),
        1.0,
        inlets.clone(),
        HashSet::new(),
    );
    for name in ["n0", "n1", "n2", "n3", "n4", "n5"] {
        wiring.insert_network(make_chain(name, 5));
    }
    for name in ["n0", "n1", "n2", "n3"] {
        run_group(&mut wiring, name);
    }
    assert_eq!(wiring.cached_factor_nets(), vec!["n0", "n1", "n2", "n3"]);
    // Touch n0 -> promotes n0 to MRU, so n1 becomes LRU and gets evicted by n4.
    run_group(&mut wiring, "n0");
    assert_eq!(wiring.factor_count(), 4);
    assert_eq!(wiring.cached_factor_nets(), vec!["n1", "n2", "n3", "n0"]);
    run_group(&mut wiring, "n4");
    assert_eq!(wiring.factor_count(), 5);
    assert_eq!(wiring.cached_factor_nets(), vec!["n2", "n3", "n0", "n4"]);
    run_group(&mut wiring, "n5");
    assert_eq!(wiring.cached_factor_nets(), vec!["n3", "n0", "n4", "n5"]);
    assert_eq!(wiring.peak_cached_factors().0, MAX_CACHED_FACTORS);

    // 2. Node-budget eviction: with budget = 15 unknowns, two 10-unknown nets
    //    are never co-resident (evicts first before factoring second), and a
    //    20-unknown net evicts prior entries yet caches itself for reuse.
    let mut bounded = Wiring::new(
        Cell::default(),
        Rules::default(),
        gf180(),
        1.0,
        inlets,
        HashSet::new(),
    );
    bounded.set_max_factor_nodes(15);
    bounded.insert_network(make_chain("a", 11)); // 10 unknowns
    bounded.insert_network(make_chain("b", 11)); // 10 unknowns
    bounded.insert_network(make_chain("big", 21)); // 20 unknowns (> budget)
    run_group(&mut bounded, "a");
    assert_eq!(bounded.cached_factor_nets(), vec!["a"]);
    run_group(&mut bounded, "b");
    assert_eq!(bounded.cached_factor_nets(), vec!["b"]);
    assert_eq!(bounded.peak_cached_factors(), (1, 10));
    run_group(&mut bounded, "big");
    assert_eq!(bounded.cached_factor_nets(), vec!["big"]);
    assert_eq!(bounded.peak_cached_factors(), (1, 20));
    let before = bounded.factor_count();
    run_group(&mut bounded, "big");
    assert_eq!(
        bounded.factor_count(),
        before,
        "single large net must reuse"
    );

    // 3. Stale factor on the same net is dropped before building its replacement
    //    (pinless net switching grounded `others` across two groups).
    let mut pinless = poly_network(5, &[(0, 1, 1.0), (1, 2, 1.0), (2, 3, 1.0), (3, 4, 1.0)]);
    pinless.net = "u".to_string();
    pinless.contacts = vec![
        (1, contact_entries(&[0])),
        (2, contact_entries(&[1])),
        (3, contact_entries(&[3])),
        (4, contact_entries(&[4])),
    ];
    let mut stale = Wiring::new(
        Cell::default(),
        Rules::default(),
        gf180(),
        1.0,
        vec![
            inlet("A0", "a", 1, 0),
            inlet("A1", "a", 2, 1000),
            inlet("B0", "a", 3, 2000),
            inlet("B1", "a", 4, 3000),
        ],
        HashSet::new(),
    );
    stale.insert_network(pinless);
    same_wiring(
        Some(&mut stale),
        &[("A0".into(), "A0".into()), ("A1".into(), "A1".into())],
        &[
            member("A0", &[("a", "u"), ("b", "x0")]),
            member("A1", &[("a", "u"), ("b", "x1")]),
        ],
        &[("u".to_string(), vec!["a".to_string(), "b".to_string()])],
        &HashMap::from([("u".to_string(), "u".to_string())]),
        None,
        "plate",
    )
    .expect("group A");
    same_wiring(
        Some(&mut stale),
        &[("B0".into(), "B0".into()), ("B1".into(), "B1".into())],
        &[
            member("B0", &[("a", "u"), ("b", "y0")]),
            member("B1", &[("a", "u"), ("b", "y1")]),
        ],
        &[("u".to_string(), vec!["a".to_string(), "b".to_string()])],
        &HashMap::from([("u".to_string(), "u".to_string())]),
        None,
        "plate",
    )
    .expect("group B");
    assert_eq!(stale.factor_count(), 2);
    // Peak resident factors must stay 1 (stale factor released before rebuild).
    assert_eq!(stale.peak_cached_factors().0, 1);
    assert_eq!(stale.cached_factor_nets(), vec!["u"]);
}

/// Distinct groups whose members enter 1-node contact regions (the default for
/// compact MOSFET contact arrays) share one cached factorization on a pinned
/// net instead of missing the cache on no-op `extra_whole` region keys.
#[test]
fn factor_cache_reuses_across_distinct_groups_with_single_node_regions() {
    let mut net = poly_network(5, &[(0, 1, 1.0), (1, 2, 1.0), (2, 3, 1.0), (3, 4, 1.0)]);
    net.net = "vdd".to_string();
    net.pins = vec![pin_at(0)];
    net.contacts = vec![
        (10, contact_entries(&[1])),
        (11, contact_entries(&[2])),
        (20, contact_entries(&[3])),
        (21, contact_entries(&[4])),
    ];
    let mut wiring = Wiring::new(
        Cell::default(),
        Rules::default(),
        gf180(),
        7.0,
        vec![
            inlet("M0", "s", 10, 0),
            inlet("M1", "s", 11, 1000),
            inlet("M2", "s", 20, 2000),
            inlet("M3", "s", 21, 3000),
        ],
        HashSet::new(),
    );
    wiring.insert_network(net.clone());

    let (v1, s1) = same_wiring(
        Some(&mut wiring),
        &[("M0".into(), "M0".into()), ("M1".into(), "M1".into())],
        &[
            member("M0", &[("s", "vdd"), ("d", "x0")]),
            member("M1", &[("s", "vdd"), ("d", "x1")]),
        ],
        &[("vdd".to_string(), vec!["s".to_string(), "d".to_string()])],
        &HashMap::from([("vdd".to_string(), "vdd".to_string())]),
        None,
        "finger",
    )
    .expect("group 1");
    let (v2, s2) = same_wiring(
        Some(&mut wiring),
        &[("M2".into(), "M2".into()), ("M3".into(), "M3".into())],
        &[
            member("M2", &[("s", "vdd"), ("d", "y0")]),
            member("M3", &[("s", "vdd"), ("d", "y1")]),
        ],
        &[("vdd".to_string(), vec!["s".to_string(), "d".to_string()])],
        &HashMap::from([("vdd".to_string(), "vdd".to_string())]),
        None,
        "finger",
    )
    .expect("group 2");
    assert_eq!(
        wiring.factor_count(),
        1,
        "distinct groups with 1-node regions must reuse one cached factorization"
    );
    assert!(!v1.passed && !v2.passed);
    let r1 = batch_resistances(
        &net,
        &gf180(),
        7.0,
        &nodes(&[0]),
        &[nodes(&[1]), nodes(&[2])],
        &[],
    )
    .expect("ref1");
    let r2 = batch_resistances(
        &net,
        &gf180(),
        7.0,
        &nodes(&[0]),
        &[nodes(&[3]), nodes(&[4])],
        &[],
    )
    .expect("ref2");
    assert!((s1[0].1 - 100.0 * (r1[1] - r1[0]) / r1[1]).abs() < 1e-12);
    assert!((s2[0].1 - 100.0 * (r2[1] - r2[0]) / r2[1]).abs() < 1e-12);
}

/// Numerically ill-conditioned dead-end regions (such as a 1e16 S internal
/// edge beside a 1.5 S boundary edge, or a 1e-15 S ground edge) are retained
/// uncontracted so contraction cannot alter a finite resistance or flip a
/// matching verdict beyond sparse-solve rounding.
#[test]
fn dead_end_contraction_retains_ill_conditioned_finite_systems() {
    let tech = gf180();
    // 0 --(1 S)-- 1 --(1.5 S)-- 2 --(1e16 S)-- 3, plus 0 --(1 S)-- 4.
    // Uncontracted Cholesky loses boundary precision on row 2 (giving ~0.58 Ω
    // at node 1 instead of exact 1.00 Ω), which would flip the 10% matching
    // verdict if {2, 3} were contracted.
    let mut stiff = poly_network(5, &[(0, 1, 1.0), (0, 4, 1.0), (1, 2, 1.5), (2, 3, 1e16)]);
    stiff.net = "stiff".to_string();
    stiff.pins = vec![pin_at(0)];
    stiff.contacts = vec![
        (10, contact_entries(&[1])),
        (20, contact_entries(&[4])),
        (30, contact_entries(&[2, 3])),
    ];
    let inlets = vec![
        inlet("C0", "a", 10, 0),
        inlet("C1", "a", 20, 1000),
        inlet("C_DEAD", "a", 30, 2000),
    ];
    let g_all = conductances(&stiff, &tech, Resistances::Typical, Some(1.0)).expect("g");
    assert!(
        find_dead_end_regions(&stiff, &g_all, &inlets).is_empty(),
        "1e16 S dead-end region must not be contracted"
    );
    let want_r = batch_resistances(
        &stiff,
        &tech,
        1.0,
        &nodes(&[0]),
        &[nodes(&[1]), nodes(&[4])],
        &[],
    )
    .expect("uncontracted batch");
    // Confirm the uncontracted system indeed returns a finite answer shifted
    // well away from 1.0 Ω (so contracting {2, 3} would have flipped matching).
    assert!(want_r[0].is_finite() && (want_r[0] - 1.0).abs() > 0.1);
    let mut wiring = Wiring::new(
        Cell::default(),
        Rules::default(),
        gf180(),
        1.0,
        inlets.clone(),
        HashSet::new(),
    );
    wiring.insert_network(stiff.clone());
    let got_r = wiring
        .resistances_for_net("stiff", &nodes(&[0]), &[nodes(&[1]), nodes(&[4])], &[])
        .expect("resistances_for_net");
    assert_eq!(
        got_r.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        want_r.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    );
    let (verdict, _) = same_wiring(
        Some(&mut wiring),
        &[("C0".into(), "C0".into()), ("C1".into(), "C1".into())],
        &[
            member("C0", &[("a", "stiff"), ("b", "x")]),
            member("C1", &[("a", "stiff"), ("b", "y")]),
        ],
        &[("stiff".to_string(), vec!["a".to_string(), "b".to_string()])],
        &HashMap::from([("stiff".to_string(), "stiff".to_string())]),
        None,
        "plate",
    )
    .expect("verdict");
    assert!(
        !verdict.passed,
        "uncontracted spread must be preserved, got {verdict:?}"
    );

    // Weakly grounded net (0 --(1e-15 S)-- 1 --(1 S)-- 2 --(1.3 S)-- 3):
    // also rejected by the global min-conductance guard and preserved bit for bit.
    let mut weak = poly_network(5, &[(0, 1, 1e-15), (0, 4, 1e-15), (1, 2, 1.0), (2, 3, 1.3)]);
    weak.net = "weak".to_string();
    weak.pins = vec![pin_at(0)];
    weak.contacts = stiff.contacts.clone();
    let g_weak = conductances(&weak, &tech, Resistances::Typical, Some(1.0)).expect("g_weak");
    assert!(
        find_dead_end_regions(&weak, &g_weak, &inlets).is_empty(),
        "dead-end on 1e-15 S grounded net must not be contracted"
    );

    // Locally unit-scale dead-end {2, 3} attached to a globally ill-conditioned
    // rest of the net (0 --(1 S)-- 4 --(1e16 S)-- 1 --(1.5 S)-- 2 --(1.3 S)-- 3):
    // whole-network conditioning guard retains the uncontracted system so
    // elimination order / rounding on the 1e16 S edge cannot flip verdicts or
    // refusals.
    let mut stiff_rest = poly_network(5, &[(0, 4, 1.0), (4, 1, 1e16), (1, 2, 1.5), (2, 3, 1.3)]);
    stiff_rest.net = "stiff_rest".to_string();
    stiff_rest.pins = vec![pin_at(0)];
    stiff_rest.contacts = stiff.contacts.clone();
    let g_rest = conductances(&stiff_rest, &tech, Resistances::Typical, Some(1.0)).expect("g_rest");
    assert!(
        find_dead_end_regions(&stiff_rest, &g_rest, &inlets).is_empty(),
        "dead-end on globally ill-conditioned net must not be contracted"
    );
    let want_rest = batch_resistances(
        &stiff_rest,
        &tech,
        1.0,
        &nodes(&[0]),
        &[nodes(&[1]), nodes(&[4])],
        &[],
    );
    let mut rest_wiring = Wiring::new(
        Cell::default(),
        Rules::default(),
        gf180(),
        1.0,
        inlets,
        HashSet::new(),
    );
    rest_wiring.insert_network(stiff_rest);
    let got_rest = rest_wiring.resistances_for_net(
        "stiff_rest",
        &nodes(&[0]),
        &[nodes(&[1]), nodes(&[4])],
        &[],
    );
    assert_eq!(format!("{got_rest:?}"), format!("{want_rest:?}"));
}

/// Batched single-RHS solves preserve the batch solver's exact sorted terminal
/// numbering in `NotFinite` diagnostics, report the lowest failing logical
/// column index across batches and partial units, and defer dense `Singular`
/// failures until every sparse terminal column has been checked.
#[test]
fn batched_solve_preserves_overflow_column_index_and_sparse_error_precedence() {
    let tech = gf180();
    // Node 0 = ground;
    // - 0--6 (0.1 S), 6--1 (1.5 S), 1--3 (1e16 S): G factors cleanly (row 1
    //   rounds 1e16 + 1.5 -> 1e16 + 2.0), while V[1,1] ~ 10 V has half-ulp
    //   8.9e-16 >> 1e-16, so V[3,3] == V[1,1] and unit {1, 3}'s 2x2 dense block
    //   is exactly singular;
    // - 0--2 (1e-310 S): solving column for node 2 overflows to +inf;
    // - 0--4 (1e-310 S): solving column for node 4 also overflows to +inf;
    // - node 5 is disconnected.
    let net = poly_network(
        7,
        &[
            (0, 6, 0.1),
            (6, 1, 1.5),
            (1, 3, 1e16),
            (0, 2, 1e-310),
            (0, 4, 1e-310),
        ],
    );
    let g_all = conductances(&net, &tech, Resistances::Typical, Some(1.0)).expect("g");
    let rep: Vec<usize> = (0..net.nodes).collect();
    let grounded = nodes(&[0]);

    let run_budgeted = |units: &[Nodes], budget: usize| -> Result<Vec<f64>, Failure> {
        let prepared = match prepare_system(&net, &g_all, &rep, &grounded, units)? {
            Prepared::Done(found) => return Ok(found),
            Prepared::Solve(p) => p,
        };
        let factored = solve::factor(
            net.nodes,
            &prepared.a64,
            &prepared.b64,
            &prepared.piece_nodes,
            &prepared.grounded,
            &prepared.g,
        )?
        .expect("factored");
        let mut found = prepared.found;
        solve_units_with_budget(
            &factored,
            &prepared.row,
            &prepared.node,
            &prepared.units,
            &mut found,
            budget,
        )?;
        Ok(found)
    };

    // Case 1: Batch 0 is singular unit {1, 3} (32 B); Batch 1 is overflowing
    // unit {2} (8 B). Sorted terminals are [1, 2, 3], so node 2 is column 1.
    // `NotFinite` at column 1 must take precedence over Batch 0's `Singular`.
    let units_1 = vec![nodes(&[1, 3]), nodes(&[2])];
    let want_1 = batch_resistances(&net, &tech, 1.0, &grounded, &units_1, &[]);
    let got_1 = run_budgeted(&units_1, 32);
    assert_eq!(format!("{got_1:?}"), format!("{want_1:?}"));
    assert!(matches!(
        got_1,
        Err(Failure::Refused(Refused::Solve(solve::Error::NotFinite(
            ref msg
        )))) if msg.starts_with("solution 1's value ")
    ));

    // Case 2: Multi-batch out-of-order `NotFinite`: Batch 0 has {4} (col 2,
    // overflows) and Batch 1 has {2} (col 1, also overflows), with {1} at col 0.
    // Must report col 1 (lowest failing column), matching batch solve.
    let units_2 = vec![nodes(&[1, 4]), nodes(&[2])];
    let want_2 = batch_resistances(&net, &tech, 1.0, &grounded, &units_2, &[]);
    let got_2 = run_budgeted(&units_2, 32);
    assert_eq!(format!("{got_2:?}"), format!("{want_2:?}"));
    assert!(matches!(
        got_2,
        Err(Failure::Refused(Refused::Solve(solve::Error::NotFinite(
            ref msg
        )))) if msg.starts_with("solution 1's value ")
    ));

    // Case 3: Partial unit {2, 5} (node 5 disconnected, node 2 is col 1)
    // paired with active unit {1} (col 0, finite): must still report col 1.
    let units_3 = vec![nodes(&[2, 5]), nodes(&[1])];
    let want_3 = batch_resistances(&net, &tech, 1.0, &grounded, &units_3, &[]);
    let got_3 = run_budgeted(&units_3, 32);
    assert_eq!(format!("{got_3:?}"), format!("{want_3:?}"));
    assert!(matches!(
        got_3,
        Err(Failure::Refused(Refused::Solve(solve::Error::NotFinite(
            ref msg
        )))) if msg.starts_with("solution 1's value ")
    ));

    // Case 4: When all sparse columns are finite (only {1, 3} and {1}), the
    // deferred dense `Singular` error is still returned across multiple batches.
    let units_4 = vec![nodes(&[1, 3]), nodes(&[1])];
    let want_4 = batch_resistances(&net, &tech, 1.0, &grounded, &units_4, &[]);
    let got_4 = run_budgeted(&units_4, 32);
    assert!(matches!(want_4, Err(Failure::Singular)));
    assert!(matches!(got_4, Err(Failure::Singular)));
}

/// Matching `same_wiring` accuracy, exact symmetry, isolated discretization
/// anchor-shift sweep on a fixed wide bus, and physical asymmetric-tail check
/// against a `size = 0.25` fine reference mesh.
#[test]
fn matching_symmetry_anchor_shift_and_asymmetric_tail() {
    let tech = gf180();
    let mut rules = Rules {
        wires: tech.wires().into_iter().map(String::from).collect(),
        node_layers: tech::NODE_LAYERS.iter().map(|l| l.to_string()).collect(),
        cuts: HashMap::new(),
        min_width_nm: HashMap::new(),
    };
    if !rules.wires.iter().any(|w| w == "poly") {
        rules.wires.push("poly".to_string());
    }
    for w in &rules.wires {
        rules
            .min_width_nm
            .insert(w.clone(), tech.layer(w).expect("wire").min_width_nm);
    }
    for c in ["contact", "via1"] {
        let cut = tech.cut(c).expect("cut");
        rules.cuts.insert(
            c.to_string(),
            em_network::CutRule {
                below: cut.below.clone(),
                above: cut.above.clone(),
                space_nm: cut.space_nm,
                array_space_nm: cut.array_space_nm,
            },
        );
    }

    // Build a symmetric matched pair sharing a 6 um x 16 um wide m1 bus with a
    // centered supply pin and mirrored diffusion taps at y = 2000 and y = 14000.
    let build_pair = |extra_tail: Option<Rect>, rot90: bool| -> (Cell, Vec<Inlet>) {
        let xform = |r: Rect| -> Rect {
            if rot90 {
                Rect {
                    x0: -r.y1,
                    y0: r.x0,
                    x1: -r.y0,
                    y1: r.x1,
                }
            } else {
                r
            }
        };
        let mut shapes = vec![
            em_network::Shape {
                layer: "m1".into(),
                rect: xform(rect(0, 0, 6_000, 16_000)),
                net: "vss".into(),
            },
            // Device M1 diffusion + nplus + contact (region index 1).
            em_network::Shape {
                layer: "diff".into(),
                rect: xform(rect(2_700, 1_700, 3_300, 2_300)),
                net: "vss".into(),
            },
            em_network::Shape {
                layer: "nplus".into(),
                rect: xform(rect(2_500, 1_500, 3_500, 2_500)),
                net: "".into(),
            },
            em_network::Shape {
                layer: "contact".into(),
                rect: xform(rect(2_890, 1_890, 3_110, 2_110)),
                net: "vss".into(),
            },
            // Device M2 diffusion + nplus + contact (region index 4).
            em_network::Shape {
                layer: "diff".into(),
                rect: xform(rect(2_700, 13_700, 3_300, 14_300)),
                net: "vss".into(),
            },
            em_network::Shape {
                layer: "nplus".into(),
                rect: xform(rect(2_500, 13_500, 3_500, 14_500)),
                net: "".into(),
            },
            em_network::Shape {
                layer: "contact".into(),
                rect: xform(rect(2_890, 13_890, 3_110, 14_110)),
                net: "vss".into(),
            },
        ];
        if let Some(tail) = extra_tail {
            shapes.push(em_network::Shape {
                layer: "m1".into(),
                rect: xform(tail),
                net: "vss".into(),
            });
        }
        let cell = Cell {
            shapes,
            pins: vec![em_network::Pin {
                net: "vss".into(),
                layer: "m1".into(),
                rect: xform(rect(2_700, 7_700, 3_300, 8_300)),
            }],
            faces: Vec::new(),
        };
        let inlets = vec![
            Inlet {
                device: "M1".into(),
                terminal: "s".into(),
                region: 1,
                entry: xform(rect(2_700, 1_700, 3_300, 2_300)),
                body: false,
            },
            Inlet {
                device: "M2".into(),
                terminal: "s".into(),
                region: 4,
                entry: xform(rect(2_700, 13_700, 3_300, 14_300)),
                body: false,
            },
        ];
        (cell, inlets)
    };

    let members = vec![member("M1", &[("s", "vss")]), member("M2", &[("s", "vss")])];
    let flat = vec![
        ("M1".to_string(), "M1".to_string()),
        ("M2".to_string(), "M2".to_string()),
    ];
    let nets_arg = vec![("vss".to_string(), vec!["s".to_string()])];
    let named = HashMap::from([("vss".to_string(), "vss".to_string())]);
    let measure_spread_pct = |cell: Cell,
                              inlets: Vec<Inlet>,
                              size: em_network::MeshSize,
                              anchor: Option<em_network::RootAnchorOverride>|
     -> f64 {
        let mut wiring = Wiring::new(cell, rules.clone(), gf180(), 7.0, inlets, HashSet::new());
        wiring.set_mesh_size(size);
        wiring.set_anchor(anchor);
        let (_, spreads) = same_wiring(
            Some(&mut wiring),
            &flat,
            &members,
            &nets_arg,
            &named,
            None,
            "finger",
        )
        .expect("same_wiring");
        spreads[0].1
    };

    // 1. Pure symmetry: mirrored and 90-degree rotated pairs measure 0.000% spread.
    let (sym_cell, sym_inlets) = build_pair(None, false);
    let spread_0 = measure_spread_pct(
        sym_cell.clone(),
        sym_inlets.clone(),
        em_network::MeshSize::UNIT,
        None,
    );
    assert!(
        spread_0 < 1e-10,
        "mirrored pair must have 0.000% spread: spread={spread_0}%"
    );
    let (rot_cell, rot_inlets) = build_pair(None, true);
    let spread_90 = measure_spread_pct(rot_cell, rot_inlets, em_network::MeshSize::UNIT, None);
    assert!(
        spread_90 < 1e-10,
        "90-degree rotated pair must have 0.000% spread: spread={spread_90}%"
    );

    // 2. Isolated numerical discretization anchor-shift sweep across the full
    // 32 x 32 quarter-nm lattice covering `[0, h_coarse)^2` in `h_fine / 4`
    // increments with an offset-padded root: mismatch must stay < 0.5%.
    let h_fine_nm = rules.min_width_nm["m1"];
    let mut max_anchor_spread_pct = 0.0f64;
    let mut evaluated = 0usize;
    for ix in 0..32i64 {
        let sx_qnm = ix * h_fine_nm;
        for iy in 0..32i64 {
            let sy_qnm = iy * h_fine_nm;
            let spread_pct = measure_spread_pct(
                sym_cell.clone(),
                sym_inlets.clone(),
                em_network::MeshSize::UNIT,
                Some(em_network::RootAnchorOverride {
                    shift_x_qnm: sx_qnm,
                    shift_y_qnm: sy_qnm,
                    pad_coarse: true,
                }),
            );
            max_anchor_spread_pct = max_anchor_spread_pct.max(spread_pct);
            evaluated += 1;
        }
    }
    assert_eq!(evaluated, 1_024);
    assert!(
        max_anchor_spread_pct < 0.5,
        "discretization anchor-shift mismatch {max_anchor_spread_pct:.4}% exceeded 0.5% bound"
    );

    // 3. Physical asymmetric-tail test: asymmetric m1 extension on one end of the
    // shared bus agrees with a `size = 1/4` fine reference mesh within < 0.5%.
    let (tail_cell, tail_inlets) = build_pair(Some(rect(0, 16_000, 6_000, 22_000)), false);
    let spread_def = measure_spread_pct(
        tail_cell.clone(),
        tail_inlets.clone(),
        em_network::MeshSize::UNIT,
        None,
    );
    let spread_fine = measure_spread_pct(
        tail_cell,
        tail_inlets,
        em_network::MeshSize::inv_pow2(2),
        None,
    );
    assert!(
        (spread_def - spread_fine).abs() < 0.5,
        "asymmetric-tail spread {spread_def:.4}% differed from size=0.25 fine reference {spread_fine:.4}% by >= 0.5%"
    );
}

/// A net without a pin, `n`, a bar of poly from bus node 0 to 4 in 7 ohm
/// steps, each of `hung`'s terminals, a device's, its terminal's and its
/// bus node, entering by a region of its own (10, 20, ...), one contact
/// node (5, 6, ...) hung 7 ohms off its bus node.
fn pinless_bus(hung: &[(&str, &str, i64)]) -> (Network, Vec<Inlet>) {
    let mut edges = vec![(0, 1, 1.0), (1, 2, 1.0), (2, 3, 1.0), (3, 4, 1.0)];
    let mut contacts = Vec::new();
    let mut inlets = Vec::new();
    for (k, &(device, terminal, bus)) in hung.iter().enumerate() {
        let node = 5 + k as i64;
        let region = 10 * (k as i64 + 1);
        edges.push((bus, node, 1.0));
        contacts.push((region, contact_entries(&[node])));
        inlets.push(inlet(device, terminal, region, 1000 * k as i64));
    }
    let mut network = poly_network(5 + hung.len(), &edges);
    network.contacts = contacts;
    (network, inlets)
}

/// A group's flat names and members.
type Plates = (Vec<(String, String)>, Vec<(String, Terminals)>);

/// Capacitors `names` of a module placed where its devices' flat names
/// begin with `prefix`, each's `a` on its port `top` and its `b` on a net
/// of its own: their flat names and members.
fn plates(prefix: &str, names: &[&str]) -> Plates {
    let flat = (names.iter())
        .map(|n| (format!("{prefix}{n}"), n.to_string()))
        .collect();
    let members = (names.iter())
        .map(|n| member(n, &[("a", "top"), ("b", &format!("b_{n}"))]))
        .collect();
    (flat, members)
}

/// The spread, in percent, of two members' units' resistances to `node`.
fn spread_of(network: &Network, node: &[usize], units: &[Nodes], whole: &[Nodes]) -> f64 {
    let found = resistances(network, &gf180(), 7.0, &nodes(node), units, whole)
        .expect("the uncontracted resistances");
    let largest = found[0].max(found[1]);
    (largest - found[0].min(found[1])) / largest * 100.0
}

fn close(found: f64, expected: f64) -> bool {
    (found - expected).abs() <= 1e-11 * expected.max(1.0)
}

/// On a placed cell's port whose net has no pin, as a parent's internal
/// net, the node is the terminals outside the cell, where the parent joins
/// the port: a filler (`CS`) and a second group (`C2+CD`) inside the cell
/// are no node, of either group. At the top, or on the cell's internal net,
/// the node is every other terminal, as before.
#[test]
fn a_placed_ports_net_without_a_pin_is_measured_to_terminals_outside_the_cell() {
    let (network, inlets) = pinless_bus(&[
        ("XXCMP.M1", "g", 0),
        ("XX1.C0", "a", 1),
        ("XX1.C1", "a", 3),
        ("XX1.CS", "a", 4),
        ("XX1.C2", "a", 2),
        ("XX1.CD", "a", 4),
    ]);
    let (m1, c0, c1, cs, c2, cd) = (5, 6, 7, 8, 9, 10);
    let mut wiring = synthetic_wiring(gf180(), network.clone(), inlets, HashSet::new());
    let named = HashMap::from([("top".to_string(), "n".to_string())]);
    let nets = vec![("top".to_string(), vec!["a".to_string(), "b".to_string()])];
    let ports = vec!["top".to_string(), "vss".to_string()];
    let placed = Placed {
        prefix: "XX1.",
        ports: &ports,
    };
    let mut spread = |group: &[&str], placed: Option<&Placed<'_>>| {
        let (flat, members) = plates("XX1.", group);
        same_wiring(
            Some(&mut wiring),
            &flat,
            &members,
            &nets,
            &named,
            placed,
            "plate",
        )
        .expect("same_wiring")
    };

    let (verdict, spreads) = spread(&["C0", "C1"], Some(&placed));
    let outside = spread_of(&network, &[m1], &[nodes(&[c0]), nodes(&[c1])], &[]);
    // C0 21 ohms from M1's gate, C1 35: 40 % apart.
    assert!(close(outside, 40.0), "{outside}");
    assert!(close(spreads[0].1, outside), "{spreads:?} vs {outside}");
    assert_eq!(verdict.value, Some(spreads[0].1));
    assert!(
        verdict.detail.contains("to its other terminals"),
        "{verdict:?}"
    );

    // Every other terminal, the filler's and the second group's too, at the
    // top or on a net that isn't the cell's port.
    let every = spread_of(
        &network,
        &[m1, cs, c2, cd],
        &[nodes(&[c0]), nodes(&[c1])],
        &[],
    );
    assert!((every - outside).abs() > 10.0, "{every} vs {outside}");
    let (_, unplaced) = spread(&["C0", "C1"], None);
    assert!(close(unplaced[0].1, every), "{unplaced:?} vs {every}");
    let internal = vec!["vss".to_string()];
    let (_, own) = spread(
        &["C0", "C1"],
        Some(&Placed {
            prefix: "XX1.",
            ports: &internal,
        }),
    );
    assert!(close(own[0].1, every), "{own:?} vs {every}");

    // The second group's node is the same terminal outside, not the first's
    // plates.
    let (_, second) = spread(&["C2", "CD"], Some(&placed));
    let expected = spread_of(&network, &[m1], &[nodes(&[c2]), nodes(&[cd])], &[]);
    assert!(close(second[0].1, expected), "{second:?} vs {expected}");
}

/// A placed cell's port that nothing outside the cell joins, on a net
/// without a pin, has nothing but the members on it, however many other
/// devices of the cell are: the rule compares nothing there, as on an
/// unconnected port, rather than measure the members to the cell's filler.
#[test]
fn a_placed_port_joined_by_nothing_outside_the_cell_is_the_members_alone() {
    let (network, inlets) =
        pinless_bus(&[("XX1.C0", "a", 1), ("XX1.C1", "a", 3), ("XX1.CS", "a", 4)]);
    let mut wiring = synthetic_wiring(gf180(), network, inlets, HashSet::new());
    let named = HashMap::from([("top".to_string(), "n".to_string())]);
    let nets = vec![("top".to_string(), vec!["a".to_string(), "b".to_string()])];
    let ports = vec!["top".to_string()];
    let placed = Placed {
        prefix: "XX1.",
        ports: &ports,
    };
    let (flat, members) = plates("XX1.", &["C0", "C1"]);
    let (verdict, spreads) = same_wiring(
        Some(&mut wiring),
        &flat,
        &members,
        &nets,
        &named,
        Some(&placed),
        "plate",
    )
    .expect("same_wiring");
    assert_eq!(
        verdict,
        Verdict {
            value: None,
            passed: true,
            detail: "nothing but the members on n".to_string(),
        }
    );
    assert!(spreads.is_empty(), "{spreads:?}");
    // Unplaced, the filler is the node.
    let (verdict, _) = same_wiring(
        Some(&mut wiring),
        &flat,
        &members,
        &nets,
        &named,
        None,
        "plate",
    )
    .expect("same_wiring");
    assert!(verdict.value.is_some_and(f64::is_finite), "{verdict:?}");
}

/// A region that a member and a device inside the placed cell both enter
/// is shared between them as before, and a head that its model holds is
/// one node, whoever's: the device's share is only no node.
#[test]
fn a_placed_ports_shared_regions_keep_their_shares_and_whole_heads() {
    // M1's gate at bus 0 by node 5, C0 at bus 3 by node 6; C1 and the
    // filler CS both enter region 30, whose contacts 7 and 8 hang off bus
    // nodes 1 and 4, and which no cut places, so that each takes both: held
    // whole, the region is a way from C0 to M1 beside the bus.
    let mut network = poly_network(
        9,
        &[
            (1, 7, 1.0),
            (4, 8, 1.0),
            (0, 1, 1.0),
            (1, 2, 1.0),
            (2, 3, 1.0),
            (3, 4, 1.0),
            (0, 5, 1.0),
            (3, 6, 1.0),
        ],
    );
    network.contacts = vec![
        (10, contact_entries(&[5])),
        (20, contact_entries(&[6])),
        (30, contact_entries(&[7, 8])),
    ];
    let inlets = vec![
        inlet("XXCMP.M1", "g", 10, 0),
        inlet("XX1.C0", "a", 20, 1000),
        inlet("XX1.C1", "a", 30, 2000),
        inlet("XX1.CS", "a", 30, 2400),
    ];
    let named = HashMap::from([("top".to_string(), "n".to_string())]);
    let nets = vec![("top".to_string(), vec!["a".to_string(), "b".to_string()])];
    let ports = vec!["top".to_string()];
    let placed = Placed {
        prefix: "XX1.",
        ports: &ports,
    };
    let (flat, members) = plates("XX1.", &["C0", "C1"]);
    for held in [HashSet::new(), HashSet::from([30])] {
        let whole: Vec<Nodes> = if held.is_empty() {
            vec![nodes(&[6])]
        } else {
            vec![nodes(&[6]), nodes(&[7, 8])]
        };
        let mut wiring = synthetic_wiring(gf180(), network.clone(), inlets.clone(), held.clone());
        let (_, spreads) = same_wiring(
            Some(&mut wiring),
            &flat,
            &members,
            &nets,
            &named,
            Some(&placed),
            "plate",
        )
        .expect("same_wiring");
        let expected = spread_of(&network, &[5], &[nodes(&[6]), nodes(&[7, 8])], &whole);
        assert!(
            close(spreads[0].1, expected),
            "held {held:?}: {spreads:?} vs {expected}"
        );
        // Unplaced, the filler's share, the whole region, is the node, at
        // which C1 is: 100 % apart.
        let (_, unplaced) = same_wiring(
            Some(&mut wiring),
            &flat,
            &members,
            &nets,
            &named,
            None,
            "plate",
        )
        .expect("same_wiring");
        assert_eq!(unplaced[0].1, 100.0, "held {held:?}");
    }
    let held = spread_of(
        &network,
        &[5],
        &[nodes(&[6]), nodes(&[7, 8])],
        &[nodes(&[7, 8])],
    );
    let apart = spread_of(&network, &[5], &[nodes(&[6]), nodes(&[7, 8])], &[]);
    assert!((held - apart).abs() > 1.0, "{held} vs {apart}");

    // Give the first two edges cut positions. Only 7 belongs to C1.
    // The filler takes 8 even though it cannot ground the port.
    network.cuts = [2050.0, 2450.0]
        .into_iter()
        .map(|x_nm| em_network::Cut {
            layer: "contact".into(),
            below: "poly".into(),
            implant: String::new(),
            x_nm,
            y_nm: 50.0,
            shapes: vec![0],
        })
        .collect();
    network.face_layer.truncate(6);
    network.face_factor.truncate(6);
    let mut wiring = synthetic_wiring(gf180(), network.clone(), inlets, HashSet::new());
    let (_, spreads) = same_wiring(
        Some(&mut wiring),
        &flat,
        &members,
        &nets,
        &named,
        Some(&placed),
        "plate",
    )
    .expect("same_wiring with located cuts");
    let split = spread_of(&network, &[5], &[nodes(&[6]), nodes(&[7])], &[]);
    let both = spread_of(&network, &[5], &[nodes(&[6]), nodes(&[7, 8])], &[]);
    assert!(!close(split, both));
    assert!(close(spreads[0].1, split), "{spreads:?} vs {split}");
}

/// The cell is the one at the group's path, by the flat names' prefix with
/// its dot: a device of the cell above it and of a sibling whose name
/// begins with the same letters are outside it, and a member's own other
/// terminal on the net, a diode's drain, is inside.
#[test]
fn a_placed_cell_is_its_paths_devices_alone() {
    let (network, inlets) = pinless_bus(&[
        ("XX1.XX3.M0", "g", 1),
        ("XX1.XX3.M1", "g", 3),
        ("XX1.XX3.M0", "d", 4),
        ("XX1.M5", "d", 0),
        ("XX1.XX30.M7", "g", 2),
    ]);
    let (g0, g1, d0, m5, m7) = (5, 6, 7, 8, 9);
    let mut wiring = synthetic_wiring(gf180(), network.clone(), inlets, HashSet::new());
    let named = HashMap::from([("top".to_string(), "n".to_string())]);
    let nets = vec![("top".to_string(), vec!["g".to_string()])];
    let flat = vec![
        ("XX1.XX3.M0".to_string(), "M0".to_string()),
        ("XX1.XX3.M1".to_string(), "M1".to_string()),
    ];
    let members = vec![
        member("M0", &[("g", "top"), ("s", "vss"), ("d", "top")]),
        member("M1", &[("g", "top"), ("s", "vss"), ("d", "o")]),
    ];
    let ports = vec!["top".to_string()];
    let placed = Placed {
        prefix: "XX1.XX3.",
        ports: &ports,
    };
    let (_, spreads) = same_wiring(
        Some(&mut wiring),
        &flat,
        &members,
        &nets,
        &named,
        Some(&placed),
        "finger",
    )
    .expect("same_wiring");
    let expected = spread_of(&network, &[m5, m7], &[nodes(&[g0]), nodes(&[g1])], &[]);
    assert!(close(spreads[0].1, expected), "{spreads:?} vs {expected}");
    let with_drain = spread_of(&network, &[m5, m7, d0], &[nodes(&[g0]), nodes(&[g1])], &[]);
    assert!(
        (with_drain - expected).abs() > 1.0,
        "{with_drain} vs {expected}"
    );
}
