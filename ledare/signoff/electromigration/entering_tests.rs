// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn shape(layer: &str, r: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        rect: r,
        net: net.into(),
    }
}

fn rules() -> pdk_rust_proto::ledare::LayoutRules {
    pdk_rust_proto::ledare::LayoutRules {
        resistors: vec![pdk_rust_proto::ledare::ResistorLayout {
            cell: "ppolyf_u".into(),
            head: "poly".into(),
            body: "resistor".into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The nearest of a net's taps, the first of those as near; none without
/// taps (entering_test.py's case, moved with `_nearest_tap`).
#[test]
fn the_tap_nearest_a_finger_or_strip() {
    let shapes = [
        shape("tap", rect(0, 0, 100, 100), "vss"),
        shape("tap", rect(1000, 0, 1100, 100), "vss"),
        shape("tap", rect(-1000, 0, -900, 100), "vss"),
    ];
    assert_eq!(
        nearest_tap(&rect(400, 0, 500, 100), &[0, 1, 2], &shapes),
        Some(0)
    );
    assert_eq!(
        nearest_tap(&rect(500, 0, 600, 100), &[1, 0], &shapes),
        Some(0)
    );
    assert_eq!(
        nearest_tap(&rect(900, 0, 950, 100), &[0, 1, 2], &shapes),
        Some(1)
    );
    assert_eq!(nearest_tap(&rect(0, 0, 100, 100), &[], &shapes), None);
}

/// A distance whose square passes 128 bits is the Python's, of the exact
/// int rounded to a float.
#[test]
fn a_distance_past_128_bits_squared() {
    let (a, b) = (
        rect(i64::MIN, i64::MIN, i64::MIN + 1, i64::MIN + 1),
        rect(i64::MAX - 1, i64::MAX - 1, i64::MAX, i64::MAX),
    );
    assert_eq!(a.distance(&b), None);
    let gap = (i128::from(i64::MAX - 1) - i128::from(i64::MIN + 1)) as f64;
    assert_eq!(distance(&a, &b), (2.0 * gap * gap).sqrt());
}

fn strips_top(shapes: &[Shape], rules: &LayoutRules) -> Result<Vec<Strip>, Raised> {
    let local_nets: Vec<Name> = shapes.iter().map(|s| s.net.clone()).collect();
    let paths: Vec<String> = vec![String::new(); shapes.len()];
    strips(shapes, &local_nets, &paths, rules)
}

/// Each strip with the two heads of its nets at its ends, the lower first;
/// a body without two heads fails, in the Python's words.
#[test]
fn a_resistor_s_strips() {
    let mut shapes = vec![
        shape("resistor", rect(0, 0, 1000, 5000), ""),
        shape("poly", rect(0, 5000, 1000, 6000), "a"),
        shape("poly", rect(0, -1000, 1000, 0), "b"),
    ];
    assert_eq!(
        strips_top(&shapes, &rules()),
        Ok(vec![Strip {
            first: 1,
            second: 2,
            body: 0,
            size: (1000, 5000),
        }])
    );
    shapes.remove(2);
    assert_eq!(
        strips_top(&shapes, &rules()),
        Err(Raised::Electromigration(
            "the resistor body at (0, 0)-(1, 5) um: heads on upper end, not on two opposite ends"
                .to_string()
        ))
    );
}

/// A head that reaches into its strip's body, past its end, is its head.
#[test]
fn a_head_that_overlaps_into_its_body() {
    let shapes = [
        shape("resistor", rect(0, 0, 1000, 5000), ""),
        shape("poly", rect(0, -1000, 1000, 200), "b"),
        shape("poly", rect(0, 4800, 1000, 6000), "a"),
    ];
    assert_eq!(
        strips_top(&shapes, &rules()),
        Ok(vec![Strip {
            first: 1,
            second: 2,
            body: 0,
            size: (1000, 5000),
        }])
    );
}

/// Shapes of one net on an end are its head together, the lowest of them
/// by index its head; heads of two nets on an end fail.
#[test]
fn several_heads_of_one_net_on_an_end() {
    let mut shapes = vec![
        shape("resistor", rect(0, 0, 1000, 5000), ""),
        shape("poly", rect(0, 5000, 1000, 6000), "a"),
        shape("poly", rect(500, -1000, 1000, 0), "b"),
        shape("poly", rect(0, -1000, 500, 0), "b"),
    ];
    assert_eq!(
        strips_top(&shapes, &rules()),
        Ok(vec![Strip {
            first: 1,
            second: 2,
            body: 0,
            size: (1000, 5000),
        }])
    );
    shapes[3] = shape("poly", rect(0, -1000, 500, 0), "c");
    assert_eq!(
        strips_top(&shapes, &rules()),
        Err(Raised::Electromigration(
            "the resistor body at (0, 0)-(1, 5) um: heads of b and c on its lower end".to_string()
        ))
    );
}

/// A resistor's edge with its head: the head's first nanometre from their
/// shared edge, along it.
#[test]
fn a_resistor_s_edge_with_its_head() {
    let body = rect(0, 0, 1000, 5000);
    assert_eq!(
        edge(&body, &rect(0, 5000, 1000, 6000)),
        rect(0, 5000, 1000, 5001)
    );
    assert_eq!(edge(&body, &rect(0, -1000, 1000, 0)), rect(0, -1, 1000, 0));
    let across = rect(0, 0, 5000, 1000);
    assert_eq!(
        edge(&across, &rect(5000, 0, 6000, 1000)),
        rect(5000, 0, 5001, 1000)
    );
    assert_eq!(
        edge(&across, &rect(-1000, 0, 0, 1000)),
        rect(-1, 0, 0, 1000)
    );
}

/// A gate's poly is the first by index of those over its channel, a shape
/// over more squares of the finest grid than it holds one in among them,
/// held in a coarser grid; and a channel over more squares than a grid
/// holds finds it too.
#[test]
fn the_first_poly_over_a_channel() {
    let shapes = [
        shape("poly", rect(-100, -100, 100, 100), "g"),
        shape(
            "poly",
            rect(-1_000_000, -1_000_000, 1_000_000, 1_000_000),
            "w",
        ),
        shape("poly", rect(0, 0, 50, 50), "g"),
        shape("poly", rect(5000, 5000, 5100, 5100), "g"),
    ];
    let mut gates = Gates::default();
    for (k, s) in shapes.iter().enumerate() {
        gates.add(k, &s.rect);
    }
    // The wide shape, 2 mm a side, in four squares of 1.024 mm, its grid
    // the fourth; the others in the finest.
    assert_eq!(gates.levels.len(), 4);
    assert_eq!(
        (gates.levels[3].values())
            .map(Vec::as_slice)
            .collect::<Vec<_>>(),
        vec![&[1][..]; gates.levels[3].len()]
    );
    assert!(gates.levels[3].len() <= 9);
    assert_eq!(gates.first_over(&rect(10, 10, 20, 20), &shapes), Some(0));
    assert_eq!(
        gates.first_over(&rect(5010, 5010, 5020, 5020), &shapes),
        Some(1)
    );
    let wide_channel = rect(4000, 4000, 400_000, 400_000);
    assert_eq!(gates.first_over(&wide_channel, &shapes), Some(1));
    let mut without = Gates::default();
    for k in [0, 2, 3] {
        without.add(k, &shapes[k].rect);
    }
    assert_eq!(without.first_over(&wide_channel, &shapes), Some(3));
    assert_eq!(without.first_over(&rect(200, 200, 300, 300), &shapes), None);
}

/// Wide shapes, each over more squares of the finest grid than it holds
/// one in, are each in a few squares of a coarser grid: a channel reads
/// those of its own squares, not every wide shape.
#[test]
fn wide_shapes_are_held_in_coarser_squares() {
    let shapes: Vec<Shape> = (0..2000)
        .map(|k| {
            let x = 100_000 * k as i64;
            shape("poly", rect(x, 0, x + 18_000, 16_000), "g")
        })
        .collect();
    let mut gates = Gates::default();
    for (k, s) in shapes.iter().enumerate() {
        gates.add(k, &s.rect);
    }
    assert_eq!(gates.levels.len(), 2);
    assert!(gates.levels[0].is_empty());
    let most = gates.levels[1].values().map(Vec::len).max();
    assert_eq!(most, Some(1));
    for k in [0, 777, 1999] {
        let x = 100_000 * k as i64;
        assert_eq!(
            gates.first_over(&rect(x + 10, 10, x + 20, 20), &shapes),
            Some(k)
        );
    }
}

#[test]
fn nearest_common_ancestor_and_net_in_ancestor() {
    use circuit_rust_proto::ledare::{Connection, Instance, Netlist};

    assert_eq!(nearest_common_ancestor("", ""), "");
    assert_eq!(nearest_common_ancestor("X1", ""), "");
    assert_eq!(nearest_common_ancestor("", "X1"), "");
    assert_eq!(nearest_common_ancestor("X1", "Y1"), "");
    assert_eq!(nearest_common_ancestor("X10/X2", "X1/X2"), "");
    assert_eq!(nearest_common_ancestor("X1/X2", "X1"), "X1");
    assert_eq!(nearest_common_ancestor("X1", "X1/X2"), "X1");
    assert_eq!(nearest_common_ancestor("X1/X2", "X1/X3"), "X1");
    assert_eq!(nearest_common_ancestor("X1/X2", "X1/X2"), "X1/X2");
    assert_eq!(nearest_common_ancestor("X1/X2/X3", "X1/X2/X4"), "X1/X2");

    let conn = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    // `mid` has duplicate instance X2 (last wins) and duplicate connection for
    // `w1` (last wins), matching `cell_tree::Nets`.
    let mid = Module {
        name: "mid".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: vec![
                Instance {
                    name: "X2".to_string(),
                    module: "leaf".to_string(),
                    connections: vec![conn("w1", "stale")],
                    ..Default::default()
                },
                Instance {
                    name: "X2".to_string(),
                    module: "leaf".to_string(),
                    connections: vec![
                        conn("w1", "wrong"),
                        conn("w1", "mw1"),
                        conn("w2", "mw2"),
                        conn("unconn", ""),
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let leaf = Module {
        name: "leaf".to_string(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };
    let by_path: HashMap<&str, &Module> = HashMap::from([("X1", &mid), ("X1/X2", &leaf)]);

    assert_eq!(
        net_in_ancestor("X1/X2", "", "X1", &by_path),
        Some(String::new())
    );
    assert_eq!(
        net_in_ancestor("X1", "mw1", "X1", &by_path),
        Some("mw1".to_string())
    );
    assert_eq!(
        net_in_ancestor("X1/X2", "w1", "X1", &by_path),
        Some("mw1".to_string())
    );
    assert_eq!(
        net_in_ancestor("X1/X2", "w2", "X1", &by_path),
        Some("mw2".to_string())
    );
    assert_eq!(
        net_in_ancestor("X1/X2", "unconn", "X1", &by_path),
        Some(String::new())
    );
    assert_eq!(
        net_in_ancestor("X1/X2", "internal", "X1", &by_path),
        Some("X2/internal".to_string())
    );
    assert_eq!(net_in_ancestor("X1/X3", "w1", "X1", &by_path), None);
    assert_eq!(net_in_ancestor("X1/X2", "w1", "", &by_path), None);
}
