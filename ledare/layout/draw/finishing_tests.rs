use super::*;

#[test]
fn a_device_draws_its_fingers_times_its_multiplier_or_one() {
    let mosfet = Device {
        name: "m1".into(),
        kind: Some(device::Kind::Mosfet(Box::new(
            circuit_rust_proto::ledare::Mosfet {
                fingers: 3,
                multiplier: 2,
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    assert_eq!(fingers_of(&mosfet), 6);
    let none = Device {
        name: "x".into(),
        ..Default::default()
    };
    assert_eq!(fingers_of(&none), 1);
}

#[test]
fn a_length_in_um_is_written_as_python_writes_it() {
    assert_eq!(um(1500), "1.5");
    assert_eq!(um(-250), "-0.25");
    assert_eq!(um(0), "0");
}

#[test]
fn an_exclusion_is_written_as_fill_exclusion_py_writes_it() {
    let statement = checks::Exclusion {
        members: vec!["R1".into(), "X2".into()],
        why: "it's matched".into(),
    };
    assert_eq!(
        statement.to_string(),
        "exclude_fill(\"R1\", \"X2\", why=\"it's matched\")"
    );
}

#[test]
fn a_space_past_32_bits_is_refused_as_klayout_refuses_it() {
    assert_eq!(checks::klayout_distance(20_000), Ok(20_000));
    assert_eq!(
        checks::klayout_distance(1 << 32),
        Err(
            "Value out of range: 4294967296, max value is 4294967295 for argument #1 ('d') in \
             Region.space_check"
                .to_string()
        )
    );
    // A negative space, its low 64 bits, as KLayout's mask reads it.
    assert!(checks::klayout_distance(-1).is_err());
}

#[test]
fn an_edge_is_measured_along_its_side() {
    use geometry::Side;
    let r = Rect::new(1, 2, 3, 4);
    assert_eq!(techniques_checks::along(&r, Side::Top), (1, 3));
    assert_eq!(techniques_checks::along(&r, Side::Left), (2, 4));
    assert_eq!(techniques_checks::um_wide(1500), "1.5");
    assert_eq!(
        techniques_checks::um_wide(i128::from(i64::MAX) + 1),
        python_format::format_g((i128::from(i64::MAX) + 1) as f64 / 1000.0)
    );
}

#[test]
fn a_rows_declared_values_are_read_as_its_python_held_them() {
    use rows::text::Value;
    assert_eq!(techniques_checks::int_of(&Value::Int(2)), 2);
    assert_eq!(techniques_checks::int_of(&Value::None), 0);
    assert!(techniques_checks::bool_of(&Value::Bool(true)));
    assert!(!techniques_checks::bool_of(&Value::None));
}

#[test]
fn shapes_are_ordered_as_relaxed_rules_py_orders_them() {
    // By layer, rectangle and net, a drawn shape before a relaxed strip,
    // then by source, the order of drawing kept among equals
    // (`_in_order`).
    let shape = |layer: &str, x0: i64, net: &str, strip: bool, source: i32| Flat {
        layer: layer.into(),
        rect: Rect::new(x0, 0, x0 + 10, 10),
        net: net.into(),
        source,
        relaxed_strip: strip,
        scope: String::new(),
    };
    let given = vec![
        shape("m2", 0, "a", false, 0),
        shape("m1", 5, "a", false, 1),
        shape("m1", 0, "b", true, 1),
        shape("m1", 0, "b", false, 1),
        shape("m1", 0, "a", false, 1),
    ];
    let sorted = relaxed::in_order(&given);
    let keys: Vec<(&str, i64, &str, bool)> = sorted
        .iter()
        .map(|s| (s.layer.as_str(), s.rect.x0, s.net.as_str(), s.relaxed_strip))
        .collect();
    assert_eq!(
        keys,
        [
            ("m1", 0, "a", false),
            ("m1", 0, "b", false),
            ("m1", 0, "b", true),
            ("m1", 5, "a", false),
            ("m2", 0, "a", false),
        ]
    );
}

#[test]
fn a_matched_members_nets_are_its_channels_and_a_resistors_ends() {
    use circuit_rust_proto::ledare::{Mosfet, PdkResistor};
    let mosfet = Device {
        name: "M1".into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "d".into(),
            g: "g".into(),
            s: "s".into(),
            b: "b".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(relaxed::matched_nets_of(&mosfet), ["d", "g", "s"]);
    let resistor = Device {
        name: "R1".into(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: "a".into(),
            b: "b".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(relaxed::matched_nets_of(&resistor), ["a", "b"]);
}

/// A chain of `levels` subcells' own drawings, each placing the next one
/// nm to the right as `i<k>`, but the fourth as "", each with one shape
/// of m1 at `x0`, of scope "s" at an odd level: the tree of the first.
fn instance_name(k: usize) -> String {
    if k == 4 {
        String::new()
    } else {
        format!("i{k}")
    }
}

fn chain(levels: usize, x0: i64) -> Tree {
    use cell_rust_proto::ledare::{Cell, Library, Shape};
    let name = |k: usize| format!("c{k:04}");
    let cells = (0..levels)
        .map(|k| Cell {
            name: name(k),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                subcell: true,
                shapes: vec![Shape {
                    layer: "m1".into(),
                    rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                        x0,
                        y0: 0,
                        x1: x0 + 10,
                        y1: 10,
                        ..Default::default()
                    }),
                    scope: if k % 2 == 1 {
                        "s".into()
                    } else {
                        String::new()
                    },
                    ..Default::default()
                }],
                placements: (k + 1 < levels)
                    .then(|| Placement {
                        name: instance_name(k + 1),
                        cell: name(k + 1),
                        x: 1,
                        ..Default::default()
                    })
                    .into_iter()
                    .collect(),
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect();
    let library = Library {
        cells,
        top: name(0),
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("a tree")
}

#[test]
fn a_deep_chain_of_subcells_is_walked_by_instance_as_python_recurses() {
    // 899 levels, the deepest that the walk takes (`LEVELS`, as Python's
    // recursion bounds it): each shape's path within the cell and its
    // place, in the order of the walk; one more level, the recursion's
    // limit (Sol's review of !1317).
    let part = Part::default();
    let block = Module::default();
    let blocks = HashMap::new();
    let walked = |tree: &Tree, x: i64| {
        let placed = [Placed {
            name: "p".into(),
            transform: Transform {
                x,
                y: 0,
                rotation: 0,
                mirror: false,
            },
            tree,
            part: Some(&part),
        }];
        cells::flat_by_instance(&Geometry::default(), &placed, &block, &blocks)
    };
    let tree = chain(899, 0);
    let found = walked(&tree, 1000).expect("walked");
    assert_eq!(found.len(), 899);
    for (k, (path, shape)) in found.iter().enumerate() {
        // `within` of each name in turn, from the innermost, as each
        // recursion wrote it.
        let scope = if k % 2 == 1 { "s" } else { "" };
        let expected = (1..=k).rev().fold(scope.to_string(), |held, level| {
            cells::within(&instance_name(level), &held)
        });
        assert_eq!(path, &cells::within("p", &expected), "level {k}");
        let x0 = 1000 + k as i64;
        assert_eq!(shape.rect, Rect::new(x0, 0, x0 + 10, 10));
    }
    assert_eq!(
        walked(&chain(900, 0), 0).err(),
        Some(cells::Unwalked::Recursion)
    );
    // Each subcell moved in turn, as each recursion moved it: one past 64
    // bits on the way, though placed back by the next, is refused.
    let edge = chain(2, i64::MAX - 10);
    assert_eq!(walked(&edge, -5).err(), Some(cells::Unwalked::Overflow));
}

#[test]
fn a_cut_recorded_again_keeps_its_place_and_takes_the_last_value() {
    // As a dict of the Python's holds them, by layer, net and rectangle
    // (Sol's review of !1317, which indexed them).
    let cut = |net: &str, x0: i64, scope: &str| Flat {
        layer: "via1".into(),
        rect: Rect::new(x0, 0, x0 + 260, 260),
        net: net.into(),
        source: 0,
        relaxed_strip: false,
        scope: scope.into(),
    };
    let mut recorded = relaxed::Recorded::default();
    recorded.put(&cut("a", 0, "first"));
    recorded.put(&cut("b", 0, ""));
    recorded.put(&cut("a", 500, ""));
    recorded.put(&cut("a", 0, "again"));
    assert!(recorded.holds(&cut("b", 0, "other")));
    assert!(!recorded.holds(&cut("b", 500, "")));
    let held: Vec<(&str, i64, &str)> = recorded
        .cuts
        .iter()
        .map(|c| (c.net.as_str(), c.rect.x0, c.scope.as_str()))
        .collect();
    assert_eq!(held, [("a", 0, "again"), ("b", 0, ""), ("a", 500, "")]);
}
