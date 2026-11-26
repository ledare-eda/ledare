//! The networks, their resistances and their potentials held to what
//! mirror.py's `_networks`, `_resistances` and `_potentials` give of the
//! same inputs: the figures within 1e-12 of the largest, as the Cholesky
//! factor sums in its own order; each error by its class and its words.

use std::collections::HashSet;

use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card as Message, Item, Netlist, item,
};

use super::*;

fn resistor(a: &str, b: &str, ohms: f64) -> Resistor {
    Resistor {
        a: a.to_string(),
        b: b.to_string(),
        ohms,
    }
}

/// Resistors of `ohms` from `n0` on, one after another.
fn chain(ohms: &[f64]) -> Vec<Resistor> {
    ohms.iter()
        .enumerate()
        .map(|(k, &ohms)| resistor(&format!("n{k}"), &format!("n{}", k + 1), ohms))
        .collect()
}

/// Whether `found` is `expected`, each figure within 1e-12 of the largest,
/// a NaN where it has one.
fn close(found: &[f64], expected: &[f64]) -> bool {
    let largest = expected
        .iter()
        .filter(|x| x.is_finite())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    found.len() == expected.len()
        && found.iter().zip(expected).all(|(f, e)| {
            (f.is_nan() && e.is_nan())
                || f == e
                || (f.is_finite() && (f - e).abs() <= 1e-12 * largest)
        })
}

fn flat(rows: Vec<Vec<f64>>) -> Vec<f64> {
    rows.into_iter().flatten().collect()
}

fn mirror_error(words: &str) -> Raised {
    Raised::new(MIRROR_ERROR, words)
}

#[test]
fn the_networks_are_the_r_cards_by_their_first_node_s_net() {
    let read = Netlist {
        body: [
            "R1 a.n1 a.n2 5",
            "C1 a b 1f",
            "R2 b a.n1 1.5e+3",
            "XM1 a g b vss nfet",
            "R3 a.n2 a 2u",
        ]
        .iter()
        .map(|line| Item {
            item: Some(item::Item::Card(Box::new(Message {
                words: line.split(' ').map(String::from).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect(),
        ..Default::default()
    };
    let nets: HashSet<String> = ["a", "b"].iter().map(|n| n.to_string()).collect();
    let found = networks(&cards::cards(&read), &nets).unwrap();
    assert_eq!(
        found["a"],
        [
            resistor("a.n1", "a.n2", 5.0),
            resistor("a.n2", "a", 2.0 * 1e-6)
        ]
    );
    assert_eq!(found["b"], [resistor("b", "a.n1", 1500.0)]);
    assert_eq!(found.len(), 2);
    // A card of one node, and a value that isn't a number, refused as
    // Python refused them, the first first.
    let mut bad = read.clone();
    if let Some(item::Item::Card(card)) = &mut bad.body[2].item {
        card.words = vec!["R2".into(), "b".into(), "1".into()];
    }
    if let Some(item::Item::Card(card)) = &mut bad.body[4].item {
        card.words[3] = "x".into();
    }
    assert_eq!(
        networks(&cards::cards(&bad), &nets).unwrap_err(),
        Raised::new(
            "ValueError",
            "not enough values to unpack (expected 2, got 1)"
        )
    );
    bad.body.remove(2);
    assert_eq!(
        networks(&cards::cards(&bad), &nets).unwrap_err(),
        Raised::new(
            "ledare.circuit.external_spice.SpiceError",
            "'x' isn't a number"
        )
    );
}

#[test]
fn the_resistances_are_the_network_s_effective_resistances() {
    // A chain's are its sums.
    let found = resistances("net", &chain(&[1.0, 2.0]), &["n0", "n1", "n2"]).unwrap();
    assert!(close(
        &flat(found),
        &[0.0, 1.0, 3.0, 1.0, 0.0, 2.0, 3.0, 2.0, 0.0]
    ));
    // In parallel, a self-loop, which carries nothing, a repeated node, and
    // the ground's own row.
    let mut parallel = chain(&[1.0, 2.0]);
    parallel.push(resistor("n2", "n1", 2.0));
    parallel.push(resistor("n1", "n1", 3.0));
    let found = resistances("net", &parallel, &["n1", "n0", "n2", "n2"]).unwrap();
    assert!(close(
        &flat(found),
        &[
            0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 2.0, 2.0, 1.0, 2.0, 0.0, 0.0, 1.0, 2.0, 0.0, 0.0
        ]
    ));
    // A balanced bridge, its middle resistor carrying nothing.
    let bridge = [
        resistor("t", "l", 1.0),
        resistor("t", "r", 2.0),
        resistor("l", "b", 1.0),
        resistor("r", "b", 2.0),
        resistor("l", "r", 7.0),
    ];
    let found = resistances("net", &bridge, &["t", "b"]).unwrap();
    assert!(close(&flat(found), &[0.0, 4.0 / 3.0, 4.0 / 3.0, 0.0]));
    // The ground the network's only node, or no resistor's.
    assert_eq!(
        resistances("net", &[], &["a", "a"]).unwrap(),
        [[0.0, 0.0], [0.0, 0.0]]
    );
    assert_eq!(
        resistances("net", &[resistor("g", "g", 0.0)], &["g", "g"]).unwrap(),
        [[0.0, 0.0], [0.0, 0.0]]
    );
}

#[test]
fn nodes_apart_are_refused_as_mirror_py_refused_them() {
    let mut apart = chain(&[1.0, 2.0]);
    apart.push(resistor("x", "y", 3.0));
    assert_eq!(
        resistances("case", &apart, &["n0", "y", "x", "n2", "y"]).unwrap_err(),
        mirror_error("x, y and n0 aren't connected in the network of case")
    );
    assert_eq!(
        resistances("case", &[], &["a", "b"]).unwrap_err(),
        mirror_error("b and a aren't connected in the network of case")
    );
    assert_eq!(
        potentials("case", &[], "a", &[("b", 1.0)]).unwrap_err(),
        mirror_error("b and a aren't connected in the network of case")
    );
}

#[test]
fn a_resistor_of_no_ohms_is_refused_where_it_is_divided() {
    let refused = Raised::new("ZeroDivisionError", "float division by zero");
    assert_eq!(
        resistances("net", &chain(&[1.0, 0.0, 2.0]), &["n0", "n3"]).unwrap_err(),
        refused
    );
    assert_eq!(
        potentials("net", &chain(&[0.0]), "n0", &[("n1", 1.0)]).unwrap_err(),
        refused
    );
    // Not apart from the nodes, before or after them.
    let mut apart = chain(&[1.0]);
    apart.push(resistor("x", "y", 0.0));
    apart.insert(0, resistor("x", "z", 0.0));
    let found = resistances("net", &apart, &["n0", "n1"]).unwrap();
    assert!(close(&flat(found), &[0.0, 1.0, 1.0, 0.0]));
    // Nodes apart are refused first.
    apart.push(resistor("n1", "n2", 0.0));
    assert_eq!(
        resistances("net", &apart, &["n0", "n2", "z"]).unwrap_err(),
        mirror_error("z and n0 aren't connected in the network of net")
    );
}

#[test]
fn a_singular_network_is_refused_as_splu_refused_it() {
    let singular = Raised::new("RuntimeError", "Factor is exactly singular");
    // A conductance of 0, alone; in parallel, carried by the other.
    assert_eq!(
        resistances("net", &chain(&[1.0, f64::INFINITY]), &["n0", "n2"]).unwrap_err(),
        singular
    );
    let mut parallel = chain(&[1.0, f64::INFINITY]);
    parallel.push(resistor("n1", "n2", 4.0));
    let found = resistances("net", &parallel, &["n0", "n2"]).unwrap();
    assert!(close(&flat(found), &[0.0, 5.0, 5.0, 0.0]));
    // A conductance of NaN, or past a double, of ohms too few.
    for ohms in [f64::NAN, 5e-324] {
        assert_eq!(
            resistances("net", &chain(&[1.0, ohms]), &["n0", "n2"]).unwrap_err(),
            singular
        );
    }
    // 1e12 ohms to the ground beside 1e-12 on: the sum rounds the ground's
    // conductance away.
    assert_eq!(
        resistances("net", &chain(&[1e12, 1e-12]), &["n0", "n1", "n2"]).unwrap_err(),
        singular
    );
    // The other way round, solved.
    let found = resistances("net", &chain(&[1e-12, 1e12]), &["n0", "n2"]).unwrap();
    assert!(close(&flat(found), &[0.0, 1e12, 1e12, 0.0]));
}

#[test]
fn the_potentials_are_the_injected_currents_drops() {
    // 1 A into n3, out at n0: through 1, 2 and 3 ohms.
    let found = potentials(
        "net",
        &chain(&[1.0, 2.0, 3.0]),
        "n0",
        &[("n3", 1.0), ("n1", 0.0)],
    )
    .unwrap();
    assert!(close(&found, &[6.0, 1.0]));
    // Into n1 and out at n3, n2 between them, n0 beyond n1; the reference
    // among the currents, at 0 V.
    let found = potentials(
        "net",
        &chain(&[1.0, 2.0, 3.0]),
        "n3",
        &[("n1", 2.0), ("n0", 0.0), ("n3", 5.0), ("n2", 0.0)],
    )
    .unwrap();
    assert!(close(&found, &[10.0, 10.0, 0.0, 6.0]));
    // The reference the network's only node.
    assert_eq!(
        potentials("net", &chain(&[1.0]), "n0", &[("n0", 1.0)]).unwrap(),
        [0.0]
    );
    assert_eq!(potentials("net", &[], "a", &[("a", 1.0)]).unwrap(), [0.0]);
}

#[test]
fn a_current_that_isn_t_finite_leaves_nan_in_its_piece() {
    let network = chain(&[1.0, 2.0, 3.0]);
    for current in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let found = potentials("net", &network, "n0", &[("n1", current), ("n3", 1.0)]).unwrap();
        assert!(found.iter().all(|v| v.is_nan()), "{current}");
    }
    // The reference parts n0 and n1 from n3: n3's is its own.
    let found = potentials(
        "net",
        &network,
        "n2",
        &[("n0", f64::INFINITY), ("n2", f64::NAN), ("n3", 1.0)],
    )
    .unwrap();
    assert!(found[0].is_nan());
    assert_eq!(found[1], 0.0);
    assert!(close(&found[2..], &[3.0]));
}

#[test]
fn a_solution_past_a_double_is_infinite_where_it_is() {
    // 1e300 A through 2e120 ohms: 2e420 V.
    let found = potentials(
        "net",
        &chain(&[1e120, 1e120]),
        "n0",
        &[("n2", 1e300), ("n1", 0.0)],
    )
    .unwrap();
    assert_eq!(found, [f64::INFINITY, f64::INFINITY]);
    // The reference parts n0 and n1 from n3: n3's figure, within a double,
    // is its own bits, though n0's overflows.
    let network = chain(&[1e120, 1.0, 3.0]);
    let found = potentials("net", &network, "n2", &[("n0", 1e300), ("n3", 1.0 / 3.0)]).unwrap();
    let alone = potentials("net", &network, "n2", &[("n3", 1.0 / 3.0)]).unwrap();
    assert_eq!(found[0], f64::INFINITY);
    assert_eq!(found[1].to_bits(), alone[0].to_bits());
}

/// Whether each of `found`'s figures is within 1e-7 of the largest of the
/// exact ones, or no farther from its exact figure than mirror.py's, the
/// MR's tolerance (proposals/layout_in_rust.md, 16h-2).
fn within(found: &[f64], base: &[f64], exact: &[f64]) -> bool {
    let largest = exact.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    found.len() == exact.len()
        && found.iter().zip(base).zip(exact).all(|((f, b), e)| {
            f.is_finite() && ((f - e).abs() <= 1e-7 * largest || (f - e).abs() <= (b - e).abs())
        })
}

#[test]
fn ill_conditioned_networks_are_within_the_tolerance_of_the_exact_figures() {
    // 1e6 ohms to the ground and 0.001001 on: mirror.py's figures 1.5e-9 of
    // the largest from the exact ones; a Cholesky factor's were 2.3e-7.
    let decade = flat(resistances("net", &chain(&[1e6, 0.001001]), &["n0", "n1", "n2"]).unwrap());
    assert!(within(
        &decade,
        &[
            0.0,
            1000000.0015237574,
            1000000.0025247573,
            1000000.0015237574,
            0.0,
            0.0010009999386966228,
            1000000.0025247573,
            0.0010009999386966228,
            0.0
        ],
        &[
            0.0,
            1e6,
            1000000.001001,
            1e6,
            0.0,
            0.001001,
            1000000.001001,
            0.001001,
            0.0
        ],
    ));
    // 3.56671e12 ohms and 0.00146892, 15.4 decades, which rounding left a
    // Cholesky factor no pivot of: mirror.py's figures, 23 % from the exact.
    let breakdown = flat(
        resistances(
            "net",
            &chain(&[3.56671e12, 0.00146892]),
            &["n0", "n1", "n2"],
        )
        .unwrap(),
    );
    assert!(within(
        &breakdown,
        &[
            0.0,
            4398046511103.9985,
            4398046511104.0,
            4398046511103.9985,
            0.0,
            0.0009765625,
            4398046511104.0,
            0.0009765625,
            0.0
        ],
        &[
            0.0,
            3566710000000.0,
            3566710000000.0015,
            3566710000000.0,
            0.0,
            0.00146892,
            3566710000000.0015,
            0.00146892,
            0.0
        ],
    ));
    // Negative ohms, which the grammar never writes: indefinite, solved as
    // SciPy solved it.
    let indefinite = flat(resistances("net", &chain(&[1.0, -1.0, 1.0]), &["n0", "n3"]).unwrap());
    assert!(close(&indefinite, &[0.0, 1.0, 1.0, 0.0]));
}

#[test]
fn a_real_network_s_figures_are_mirror_py_s() {
    // sky130A miller_ota's vss, its condition about 7.88e7, against SciPy's
    // figures, within 1e-7 of their largest.
    let network: Vec<Resistor> = super::fixture::RESISTORS
        .iter()
        .map(|&(a, b, ohms)| resistor(a, b, f64::from_bits(ohms)))
        .collect();
    let found = flat(resistances("vss", &network, super::fixture::NODES).unwrap());
    let base: Vec<f64> = super::fixture::SCIPY
        .iter()
        .map(|&b| f64::from_bits(b))
        .collect();
    let largest = base.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    assert_eq!(found.len(), base.len());
    for (f, b) in found.iter().zip(&base) {
        assert!((f - b).abs() <= 1e-7 * largest, "{f} against {b}");
    }
}

#[test]
fn nodes_apart_are_refused_before_the_result_takes_room() {
    // 50,000 copies of a node, and one apart: mirror.py's MirrorError, before
    // a result of 2.5e9 figures is made.
    let mut nodes = vec!["n0"];
    nodes.extend(std::iter::repeat_n("n1", 50_000));
    nodes.push("x");
    assert_eq!(
        resistances("net", &chain(&[1.0]), &nodes).unwrap_err(),
        mirror_error("x and n0 aren't connected in the network of net")
    );
}

#[test]
fn the_departures_where_a_conductance_isn_t_finite() {
    // A lone resistor of 5e-324 ohms, whose conductance overflows, which the
    // grammar's values never give: refused as singular, where SciPy gave
    // figures of 0.
    assert_eq!(
        resistances("net", &chain(&[5e-324]), &["n0", "n1"]).unwrap_err(),
        Raised::new("RuntimeError", "Factor is exactly singular")
    );
}

#[test]
fn pieces_that_overflow_do_so_apart() {
    // Two branches of 1e120 ohms from the reference, 1e300 A into one and
    // 1e-200 into the other: the first past a double, the second its own.
    let network = [resistor("n0", "a", 1e120), resistor("n0", "b", 1e120)];
    let found = potentials("net", &network, "n0", &[("a", 1e300), ("b", 1e-200)]).unwrap();
    assert_eq!(found[0], f64::INFINITY);
    let alone = potentials("net", &network, "n0", &[("b", 1e-200)]).unwrap();
    assert_eq!(found[1].to_bits(), alone[0].to_bits());
    assert!((found[1] - 1e-80).abs() <= 1e-92);
}

#[test]
fn a_star_s_branches_overflow_apart_each_on_its_own() {
    // 2,000 branches of 1e120 and 2e120 ohms from the reference, every
    // other one fed 1e300 A, past a double, the rest 1e-200 A: each branch
    // a piece, factored and solved alone, on its own unknowns, the work the
    // network's once.
    let branches = 2000;
    let names: Vec<String> = (0..branches).map(|k| format!("b{k}")).collect();
    let network: Vec<Resistor> = names
        .iter()
        .enumerate()
        .map(|(k, name)| resistor("n0", name, if k % 3 == 0 { 2e120 } else { 1e120 }))
        .collect();
    let currents: Vec<(&str, f64)> = names
        .iter()
        .enumerate()
        .map(|(k, name)| (name.as_str(), if k % 2 == 0 { 1e300 } else { 1e-200 }))
        .collect();
    let found = potentials("net", &network, "n0", &currents).unwrap();
    for (k, volts) in found.iter().enumerate() {
        if k % 2 == 0 {
            assert_eq!(*volts, f64::INFINITY, "branch {k}");
        } else {
            let ohms = if k % 3 == 0 { 2e120 } else { 1e120 };
            assert!(
                (volts / (1e-200 * ohms) - 1.0).abs() < 1e-12,
                "branch {k}: {volts}"
            );
        }
    }
}
