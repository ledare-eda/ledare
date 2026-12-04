// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
        rows: Vec::new(),
        why: "it's matched".into(),
    };
    assert_eq!(
        statement.to_string(),
        "exclude_fill(\"R1\", \"X2\", why='it\\'s matched')"
    );
    let with_rows = checks::Exclusion {
        members: vec!["X1".into()],
        rows: vec!["r0".into(), "r1".into()],
        why: "merged".into(),
    };
    assert_eq!(
        with_rows.to_string(),
        "exclude_fill(\"X1\", \"r0\", \"r1\", why='merged')"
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
    // limit (commit 3dfeab420).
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
    // (commit 3dfeab420, which indexed them).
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

#[test]
fn a_cells_box_is_found_as_cell_bbox_finds_it() {
    // Its shapes' and its children's boxes where they stand; a cell placed
    // past 64 bits refused; and a cell that draws nothing refused by its
    // own name, though another places it, as `CellError` refuses it.
    use cell_rust_proto::ledare::{Cell, Library};
    use records::{Boxless, cell_box};
    assert_eq!(cell_box(&chain(3, 0), 0), Ok(Rect::new(0, 0, 12, 10)));
    assert_eq!(
        cell_box(&chain(2, i64::MAX - 10), 0),
        Err(Boxless::Overflow)
    );
    let top = Cell {
        name: "a".into(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "X1".into(),
                cell: "b".into(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let empty = Cell {
        name: "b".into(),
        body: Some(cell::Body::Geometry(Box::default())),
        ..Default::default()
    };
    let library = Library {
        cells: vec![top, empty],
        top: "a".into(),
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("a tree");
    assert_eq!(cell_box(&tree, 0), Err(Boxless::Empty("b".into())));
}

#[test]
fn a_dummys_key_is_its_mosfet_but_its_fingers() {
    // As subcells.py's `_key`: two dummies of one size and nets, of other
    // fingers, one; of another width, two.
    use circuit_rust_proto::ledare::Mosfet;
    let dummy = |fingers: i32, w: i64| Device {
        name: "dummy1".into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "a".into(),
            fingers,
            finger_width_nm: w,
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(
        records::dummy_key(&dummy(2, 500)),
        records::dummy_key(&dummy(7, 500))
    );
    assert_ne!(
        records::dummy_key(&dummy(2, 500)),
        records::dummy_key(&dummy(2, 600))
    );
}

#[test]
fn a_row_instance_takes_its_placements_new_place_or_keeps_a_flattened_one() {
    // Four placements, the second a subcell's that the flatten took out:
    // an instance of the first keeps its place, of the fourth takes the
    // third, and of the second keeps its placement as it stood (Opus's
    // Commit ee14e3396).
    use draw_rows::Object;
    let placement = |name: &str| Placement {
        name: name.into(),
        ..Default::default()
    };
    let old = vec![
        placement("A"),
        placement("S"),
        placement("B"),
        placement("C"),
    ];
    let instances = vec![
        ("a".to_string(), Object::Instance(0)),
        ("s".to_string(), Object::Instance(1)),
        ("c".to_string(), Object::Instance(3)),
    ];
    let removed = HashSet::from([1]);
    let moved = records::instances_moved(&instances, &old, &removed);
    let read: Vec<(&str, String)> = moved
        .iter()
        .map(|(name, object)| {
            (
                name.as_str(),
                match object {
                    Object::Instance(at) => format!("at {at}"),
                    Object::Flattened(p) => format!("flattened {}", p.name),
                    _ => "other".to_string(),
                },
            )
        })
        .collect();
    assert_eq!(
        read,
        [
            ("a", "at 0".to_string()),
            ("s", "flattened S".to_string()),
            ("c", "at 2".to_string())
        ]
    );
}

#[test]
fn a_subcells_records_are_written_again_as_cell_py_writes_them() {
    // What the Python drops of a record it reads from a subcell's library
    // drops, and a statement's `why` of parameters.proto is written, "" where
    // it was left out; a scope's turn of none of the four refused (Opus's
    // Commit ee14e3396).
    use cell_rust_proto::ledare::{EndPadOutcome, G13Line, G13Outcome, Shape, SubcellScope, shape};
    use parameters_rust_proto::ledare::{NoMatchedEnclosures, SingleCuts};
    let scoped = Shape {
        layer: "m1".into(),
        net: "a".into(),
        scope: "X1".into(),
        source: buffa::EnumValue::from(shape::Source::GENERATED),
        ..Default::default()
    };
    let sub = Geometry {
        no_matched_enclosures: vec![NoMatchedEnclosures {
            devices: vec!["M1".into()],
            why: None,
            ..Default::default()
        }],
        single_cuts: vec![SingleCuts {
            nets: vec!["d".into()],
            why: None,
            ..Default::default()
        }],
        g13_lines: vec![G13Line {
            line: buffa::MessageField::some(scoped.clone()),
            ..Default::default()
        }],
        g13_outcomes: vec![G13Outcome {
            line: buffa::MessageField::some(scoped.clone()),
            ..Default::default()
        }],
        end_pad_outcomes: vec![EndPadOutcome {
            cut: buffa::MessageField::some(scoped.clone()),
            scope: "X1".into(),
            ..Default::default()
        }],
        subcells: vec![SubcellScope {
            single_cuts: vec![SingleCuts::default()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let again = records::as_python_writes(&sub).expect("written again");
    assert_eq!(again.no_matched_enclosures[0].why.as_deref(), Some(""));
    assert_eq!(again.single_cuts[0].why.as_deref(), Some(""));
    assert_eq!(again.subcells[0].single_cuts[0].why.as_deref(), Some(""));
    let line = again.g13_lines[0].line.as_option().expect("a line");
    assert_eq!((line.scope.as_str(), line.source.to_i32()), ("X1", 0));
    let outcome = again.g13_outcomes[0].line.as_option().expect("a line");
    assert_eq!((outcome.scope.as_str(), outcome.source.to_i32()), ("", 0));
    let cut = again.end_pad_outcomes[0].cut.as_option().expect("a cut");
    assert_eq!((cut.scope.as_str(), cut.source.to_i32()), ("", 0));
    assert_eq!(again.end_pad_outcomes[0].scope, "X1");
    let turned = Geometry {
        subcells: vec![SubcellScope {
            rotation: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        records::as_python_writes(&turned)
            .err()
            .map(|e| e.to_string()),
        Some("rotation must be a multiple of 90, not 1".to_string())
    );
}

#[test]
fn a_subcells_turns_stand_where_its_placement_turns_them() {
    // A quarter turn kept in any placer, a half turn only in a placer that
    // is a subcell itself, whose own placer composes it again; its plates
    // where the placement puts them; a turn of none of the four refused
    // (commit ee14e3396).
    use cell_rust_proto::ledare::TurnedDevice;
    let record = |device: &str, rotation: i32| TurnedDevice {
        device: device.into(),
        rotation,
        plates: vec![cell_rust_proto::ledare::Rect {
            x0: 0,
            y0: 0,
            x1: 10,
            y1: 20,
            ..Default::default()
        }],
        ..Default::default()
    };
    let t = Transform {
        x: 100,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let records = [record("C1", 90), record("C2", 180)];
    let kept = |subcell: bool| -> Vec<(String, i32)> {
        records::turned_moved(&records, &t, subcell)
            .expect("moved")
            .iter()
            .map(|r| (r.device.clone(), r.rotation))
            .collect()
    };
    assert_eq!(kept(false), [("C1".to_string(), 90)]);
    assert_eq!(
        kept(true),
        [("C1".to_string(), 90), ("C2".to_string(), 180)]
    );
    let moved = records::turned_moved(&records, &t, false).expect("moved");
    assert_eq!(moved[0].plates[0].x0, 100);
    assert_eq!(
        records::turned_moved(&[record("C3", 1)], &t, false),
        Err(records::Unmoved::Unturned(geometry::Unturned(1)))
    );
}

#[test]
fn two_tiles_units_at_one_composed_turn_are_one_record() {
    // Two tiles of C, one upright placed turned 90, one turned 90 placed
    // upright: both stand at 90 in the block, one record holding both
    // plates; a third tile's unit at 270 is a record of its own.
    use cell_rust_proto::ledare::{Rect as Plate, TurnedDevice};
    let record = |rotation: i32, x0: i64| TurnedDevice {
        device: "C".into(),
        rotation,
        plates: vec![Plate {
            x0,
            y0: 0,
            x1: x0 + 10,
            y1: 10,
            ..Default::default()
        }],
        ..Default::default()
    };
    let at = |x: i64, rotation: i32| Transform {
        x,
        y: 0,
        rotation,
        mirror: false,
    };
    let mut held: Vec<TurnedDevice> = Vec::new();
    for (own, t) in [
        (record(0, 0), at(0, 90)),
        (record(90, 0), at(100, 0)),
        (record(270, 0), at(200, 0)),
    ] {
        let moved = records::turned_moved(&[own], &t, false).expect("moved");
        records::united(&mut held, moved);
    }
    let found: Vec<(i32, usize)> = held.iter().map(|r| (r.rotation, r.plates.len())).collect();
    assert_eq!(found, [(90, 2), (270, 1)]);
}

#[test]
fn an_end_pads_direction_turns_with_a_quarter_turned_subcell() {
    // Its direction as the placer reads it, its cut where the placement
    // puts it, its scope the placer's name of it (`_end_pad_outcome`).
    use cell_rust_proto::ledare::{EndPadOutcome, Shape};
    let outcome = EndPadOutcome {
        cut: buffa::MessageField::some(Shape {
            layer: "via1".into(),
            rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                x0: 0,
                y0: 0,
                x1: 10,
                y1: 10,
                ..Default::default()
            }),
            ..Default::default()
        }),
        along: "x".into(),
        scope: "inner".into(),
        ..Default::default()
    };
    let turned = Transform {
        x: 0,
        y: 0,
        rotation: 90,
        mirror: false,
    };
    let moved = records::end_pad_moved(&outcome, &turned, "S1").expect("moved");
    assert_eq!(
        (moved.along.as_str(), moved.scope.as_str()),
        ("y", "S1/inner")
    );
    let upright = Transform {
        rotation: 180,
        ..turned
    };
    let moved = records::end_pad_moved(&outcome, &upright, "S1").expect("moved");
    assert_eq!(moved.along, "x");
}

#[test]
fn a_scopes_blocks_are_sorted_and_an_n_well_takes_its_taps_net() {
    // The blocks that a subcell places, by name, as Python sorts them; an
    // n-well on the net that its taps tie it to, none where none does,
    // whatever its drawing gave it, and another shape as drawn.
    assert_eq!(
        records::sorted_names(["XB", "XA", "Xa"].into_iter()),
        ["XA", "XB", "Xa"]
    );
    use cell_rust_proto::ledare::Shape;
    let shape = |layer: &str, x0: i64, net: &str| Shape {
        layer: layer.into(),
        net: net.into(),
        rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
            x0,
            y0: 0,
            x1: x0 + 10,
            y1: 10,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut shapes = vec![
        shape("nwell", 0, "drawn"),
        shape("nwell", 20, "drawn"),
        shape("m1", 0, "drawn"),
    ];
    records::wells_named(&mut shapes, &[(Rect::new(0, 0, 10, 10), "vdd".into())]);
    let nets: Vec<&str> = shapes.iter().map(|s| s.net.as_str()).collect();
    assert_eq!(nets, ["vdd", "", "drawn"]);
}

#[test]
fn a_subcells_partial_same_metal_takes_its_path() {
    // Of the subcell's own drawing, its path; of a subcell that it
    // flattened, both paths (commit ee14e3396).
    use cell_rust_proto::ledare::PartialSameMetal;
    let partial = |scope: &str| PartialSameMetal {
        members: vec!["M1".into()],
        scope: scope.into(),
        ..Default::default()
    };
    let moved = records::partials_moved(&[partial(""), partial("inner")], "S1");
    let scopes: Vec<&str> = moved.iter().map(|s| s.scope.as_str()).collect();
    assert_eq!(scopes, ["S1", "S1/inner"]);
}

#[test]
fn the_rows_dummies_are_named_by_the_numbers_that_no_device_has() {
    // `dummy1`, `dummy2`, ..., skipping the module's devices' and
    // instances' names (`_named_dummies`; commit ee14e3396).
    let taken = HashSet::from(["M1", "dummy2"]);
    assert_eq!(
        records::dummy_names(&taken, 3),
        ["dummy1", "dummy3", "dummy4"]
    );
    let taken = HashSet::from(["dummy1", "M1", "dummy3"]);
    assert_eq!(
        records::dummy_names(&taken, 3),
        ["dummy2", "dummy4", "dummy5"]
    );
    assert!(records::dummy_names(&taken, 0).is_empty());
}

#[test]
fn a_nested_scope_stands_where_its_transform_and_then_the_placement_put_it() {
    // A scope turned a quarter at (10, 0), in a subcell placed at (100, 0):
    // its transform followed by the placement's, at (110, 0), turned a
    // quarter; its path within the subcell's (commit ee14e3396).
    use cell_rust_proto::ledare::SubcellScope;
    let scope = SubcellScope {
        path: "inner".into(),
        x: 10,
        rotation: 90,
        ..Default::default()
    };
    let t = Transform {
        x: 100,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let moved = records::scopes_moved(&[scope], &t, "S1").expect("moved");
    assert_eq!(
        (
            moved[0].path.as_str(),
            moved[0].x,
            moved[0].y,
            moved[0].rotation
        ),
        ("S1/inner", 110, 0, 90)
    );
}

#[test]
fn a_cell_is_drawn_canonical_its_shapes_without_their_sources() {
    // The canonical form: its shapes sorted by layer, net, rectangle, strip
    // and scope, without their sources; its placements by name; a record by
    // its bytes; another field as it stands.
    use cell_rust_proto::ledare::{Cell, Shape, shape};
    let shape = |layer: &str, x0: i64, source: shape::Source| Shape {
        layer: layer.into(),
        rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
            x0,
            y0: 0,
            x1: x0 + 10,
            y1: 10,
            ..Default::default()
        }),
        source: buffa::EnumValue::from(source),
        ..Default::default()
    };
    let cell = Cell {
        name: "c".into(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                shape("m2", 0, shape::Source::GENERATED),
                shape("m1", 5, shape::Source::BLOCK),
                shape("m1", 0, shape::Source::GENERATED),
            ],
            placements: vec![
                Placement {
                    name: "X2".into(),
                    ..Default::default()
                },
                Placement {
                    name: "X1".into(),
                    ..Default::default()
                },
            ],
            top_to_bottom: true,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let found = files::canonical(cell);
    let Some(cell::Body::Geometry(g)) = &found.body else {
        panic!("a geometry");
    };
    let shapes: Vec<(&str, i64, i32)> = g
        .shapes
        .iter()
        .map(|s| {
            (
                s.layer.as_str(),
                s.rect.as_option().map_or(0, |r| r.x0),
                s.source.to_i32(),
            )
        })
        .collect();
    assert_eq!(shapes, [("m1", 0, 0), ("m1", 5, 0), ("m2", 0, 0)]);
    let names: Vec<&str> = g.placements.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["X1", "X2"]);
    assert!(g.top_to_bottom);
}

// The canonical form of a cell (`files::canonical`), which the golden
// tests hash: what was drawn in any order the same form, sorted; every
// field kept, one that a later version of cell.proto adds too, but what
// drew a shape; and a record's own order kept.

/// A rectangle's message.
fn rect_message(
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
) -> buffa::MessageField<cell_rust_proto::ledare::Rect, buffa::Inline<cell_rust_proto::ledare::Rect>>
{
    buffa::MessageField::some(cell_rust_proto::ledare::Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    })
}

/// A record of any message with something set: a field of a number that
/// no version of the message has (1000, a varint), which buffa keeps and
/// writes again, as it would a field that a later version adds.
fn unknown_record<M: Message + Default>() -> M {
    M::decode_from_slice(&[0xC0, 0x3E, 0x01]).expect("a record of a field unknown to it")
}

/// The cell "top" of `geometry`.
fn geometry_cell(geometry: Geometry) -> cell_rust_proto::ledare::Cell {
    cell_rust_proto::ledare::Cell {
        name: "top".into(),
        body: Some(cell::Body::Geometry(Box::new(geometry))),
        ..Default::default()
    }
}

/// The canonical form of `geometry`'s cell, its geometry.
fn canonical_geometry(geometry: Geometry) -> Geometry {
    match files::canonical(geometry_cell(geometry)).body {
        Some(cell::Body::Geometry(g)) => *g,
        other => panic!("a geometry, not {other:?}"),
    }
}

/// Shapes that differ from the first in one field each, each in another,
/// so that sorting them looks at every field of their key: layer, net,
/// rectangle, strip and scope.
fn drawn_shapes() -> Vec<cell_rust_proto::ledare::Shape> {
    let shape = |layer: &str, r: [i64; 4], net: &str| cell_rust_proto::ledare::Shape {
        layer: layer.into(),
        net: net.into(),
        rect: rect_message(r[0], r[1], r[2], r[3]),
        ..Default::default()
    };
    let mut shapes = vec![
        shape("m1", [0, 0, 100, 50], "a"),
        shape("m1", [5, 0, 100, 50], "a"),
        shape("m1", [0, 5, 100, 50], "a"),
        shape("m1", [0, 0, 105, 50], "a"),
        shape("m1", [0, 0, 100, 55], "a"),
        shape("m1", [0, 0, 100, 50], "b"),
        shape("m2", [0, 0, 100, 50], "a"),
        shape("nwell", [-50, -50, 200, 200], ""),
    ];
    let mut relaxed = shape("m1", [0, 0, 100, 50], "a");
    relaxed.relaxed_strip = true;
    let mut scoped = shape("m1", [0, 0, 100, 50], "a");
    scoped.scope = "s".into();
    shapes.extend([relaxed, scoped]);
    shapes
}

/// Pins that differ from the first in one field each: net, layer and
/// rectangle.
fn drawn_pins() -> Vec<cell_rust_proto::ledare::Pin> {
    let pin = |net: &str, layer: &str, r: [i64; 4]| cell_rust_proto::ledare::Pin {
        net: net.into(),
        layer: layer.into(),
        rect: rect_message(r[0], r[1], r[2], r[3]),
        ..Default::default()
    };
    vec![
        pin("a", "m1", [0, 0, 20, 50]),
        pin("a", "m1", [5, 0, 20, 50]),
        pin("a", "m1", [0, 5, 20, 50]),
        pin("a", "m1", [0, 0, 25, 50]),
        pin("a", "m1", [0, 0, 20, 55]),
        pin("a", "m2", [0, 0, 20, 50]),
        pin("b", "m1", [0, 0, 20, 50]),
    ]
}

fn drawn_placements() -> Vec<Placement> {
    [("X1", 0, 1000), ("X2", 500, 0), ("X3", 500, 1000)]
        .into_iter()
        .map(|(name, x, y)| Placement {
            name: name.into(),
            cell: "child".into(),
            x,
            y,
            ..Default::default()
        })
        .collect()
}

fn dummy(name: &str) -> Device {
    Device {
        name: name.into(),
        ..Default::default()
    }
}

/// `items` in each order that rotating them and reversing them gives.
fn orders<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    let mut found = Vec::new();
    for k in 0..items.len() {
        let mut rotated = items.to_vec();
        rotated.rotate_left(k);
        found.push(rotated.clone());
        rotated.reverse();
        found.push(rotated);
    }
    found
}

fn shape_key(s: &cell_rust_proto::ledare::Shape) -> (String, String, [i64; 4], bool, String) {
    let r = s.rect.as_option().expect("a rectangle");
    (
        s.layer.clone(),
        s.net.clone(),
        [r.x0, r.y0, r.x1, r.y1],
        s.relaxed_strip,
        s.scope.clone(),
    )
}

fn pin_key(p: &cell_rust_proto::ledare::Pin) -> (String, String, [i64; 4]) {
    let r = p.rect.as_option().expect("a rectangle");
    (p.net.clone(), p.layer.clone(), [r.x0, r.y0, r.x1, r.y1])
}

#[test]
fn what_is_drawn_in_any_order_is_one_canonical_form_sorted() {
    let drawn = |shapes, pins, placements, dummies| Geometry {
        shapes,
        pins,
        placements,
        dummies,
        ..Default::default()
    };
    let dummies = vec![dummy("dummy1"), dummy("dummy2"), dummy("dummy3")];
    let want = canonical_geometry(drawn(
        drawn_shapes(),
        drawn_pins(),
        drawn_placements(),
        dummies.clone(),
    ));
    let (shapes, pins) = (orders(&drawn_shapes()), orders(&drawn_pins()));
    let (placements, dummies) = (orders(&drawn_placements()), orders(&dummies));
    for k in 0..shapes.len() {
        let found = canonical_geometry(drawn(
            shapes[k].clone(),
            pins[k % pins.len()].clone(),
            placements[k % placements.len()].clone(),
            dummies[k % dummies.len()].clone(),
        ));
        assert_eq!(found, want, "order {k}");
    }
    // Each sorted by its key: the shapes by layer, net, rectangle, strip and
    // scope; the pins by net, layer and rectangle; the placements and the
    // dummies by name.
    let keys: Vec<_> = want.shapes.iter().map(shape_key).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    assert_eq!(keys.len(), drawn_shapes().len());
    let keys: Vec<_> = want.pins.iter().map(pin_key).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    let names = |items: &[String]| items.to_vec();
    assert_eq!(
        names(
            &want
                .placements
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
        ),
        ["X1", "X2", "X3"]
    );
    assert_eq!(
        names(
            &want
                .dummies
                .iter()
                .map(|d| d.name.clone())
                .collect::<Vec<_>>()
        ),
        ["dummy1", "dummy2", "dummy3"]
    );
    // A cell without dummies keeps none.
    assert!(
        canonical_geometry(drawn(drawn_shapes(), Vec::new(), Vec::new(), Vec::new()))
            .dummies
            .is_empty()
    );
}

#[test]
fn the_pins_of_a_cell_drawn_elsewhere_are_sorted() {
    let external = |pins: Vec<cell_rust_proto::ledare::Pin>| {
        files::canonical(cell_rust_proto::ledare::Cell {
            name: "child".into(),
            body: Some(cell::Body::ExternalGds(Box::new(
                cell_rust_proto::ledare::ExternalGds {
                    gds: b"GDS".to_vec(),
                    cell: "child".into(),
                    pins,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        })
    };
    let want = external(drawn_pins());
    for pins in orders(&drawn_pins()) {
        assert_eq!(external(pins), want);
    }
    let Some(cell::Body::ExternalGds(e)) = &want.body else {
        panic!("drawn elsewhere");
    };
    // Every pin it declares, sorted, and its GDS as it is.
    let mut every: Vec<_> = drawn_pins().iter().map(pin_key).collect();
    every.sort();
    let keys: Vec<_> = e.pins.iter().map(pin_key).collect();
    assert_eq!((keys, e.gds.as_slice()), (every, &b"GDS"[..]));
}

#[test]
fn each_record_whose_order_means_nothing_is_sorted_by_its_bytes() {
    // Two records of each, an empty one and one set, in either order: the
    // same form, and not the form without them.
    macro_rules! sorted {
        ($($field:ident),* $(,)?) => {$({
            let either = |first: bool| {
                let (set, empty) = (unknown_record(), Default::default());
                let mut g = Geometry::default();
                g.$field = if first { vec![set, empty] } else { vec![empty, set] };
                canonical_geometry(g)
            };
            assert_eq!(either(true), either(false), stringify!($field));
            assert_ne!(either(true), Geometry::default(), stringify!($field));
        })*};
    }
    sorted!(
        single_cuts,
        named_cuts,
        least_widths,
        no_end_pads,
        g13_lines,
        end_pad_outcomes,
        g13_outcomes,
        guard_rings,
        no_matched_enclosures,
        least_rows,
        tap_rows,
        transistor_rows,
        allow_unrelated_conductors,
        partial_same_metal,
        gaps_alike,
    );
    // A flattened subcell's scope, by its path, and its own records by
    // their bytes.
    macro_rules! scope_sorted {
        ($($field:ident),* $(,)?) => {$({
            let either = |first: bool| {
                let (set, empty) = (unknown_record(), Default::default());
                let mut scope = cell_rust_proto::ledare::SubcellScope {
                    path: "s".into(),
                    ..Default::default()
                };
                scope.$field = if first { vec![set, empty] } else { vec![empty, set] };
                canonical_geometry(Geometry {
                    subcells: vec![scope],
                    ..Default::default()
                })
            };
            assert_eq!(either(true), either(false), stringify!($field));
        })*};
    }
    scope_sorted!(
        transistor_rows,
        tap_rows,
        guard_rings,
        least_rows,
        gaps_alike,
        single_cuts,
        no_end_pads,
        least_widths,
        named_cuts,
        allow_unrelated_conductors,
    );
    let scoped = |paths: &[&str]| {
        let g = canonical_geometry(Geometry {
            subcells: paths
                .iter()
                .map(|path| cell_rust_proto::ledare::SubcellScope {
                    path: (*path).into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
        g.subcells
            .iter()
            .map(|s| s.path.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(scoped(&["b", "a"]), ["a", "b"]);
}

#[test]
fn a_records_own_order_is_kept() {
    // A transistor row's groups are left to right: the canonical form
    // sorts the rows, not what is in them.
    let row = |devices: [&str; 2]| {
        canonical_geometry(Geometry {
            transistor_rows: vec![cell_rust_proto::ledare::TransistorRow {
                groups: devices
                    .iter()
                    .map(|device| cell_rust_proto::ledare::RowGroup {
                        device: (*device).into(),
                        fingers: 2,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        })
    };
    assert_ne!(row(["M1", "M2"]), row(["M2", "M1"]));
}

#[test]
fn every_field_is_kept_but_what_drew_a_shape() {
    // A geometry of one of each record, so that sorting moves none, and of
    // its fields that aren't records: kept whole, each field as it stands.
    let mut whole = Geometry {
        shapes: drawn_shapes()[..1].to_vec(),
        pins: drawn_pins()[..1].to_vec(),
        placements: drawn_placements()[..1].to_vec(),
        dummies: vec![dummy("dummy1")],
        single_cuts: vec![unknown_record()],
        named_cuts: vec![unknown_record()],
        least_widths: vec![unknown_record()],
        no_end_pads: vec![unknown_record()],
        g13_lines: vec![unknown_record()],
        end_pad_outcomes: vec![unknown_record()],
        g13_outcomes: vec![unknown_record()],
        guard_rings: vec![unknown_record()],
        no_matched_enclosures: vec![unknown_record()],
        least_rows: vec![unknown_record()],
        tap_rows: vec![unknown_record()],
        transistor_rows: vec![unknown_record()],
        allow_unrelated_conductors: vec![unknown_record()],
        partial_same_metal: vec![unknown_record()],
        gaps_alike: vec![unknown_record()],
        subcells: vec![unknown_record()],
        turned: vec![unknown_record()],
        top_to_bottom: true,
        subcell: true,
        ..Default::default()
    };
    whole.abutting.push(buffa::EnumValue::from(port::Edge::TOP));
    assert_eq!(canonical_geometry(whole.clone()), whole);
    // A field that a later version of cell.proto adds, which this program
    // reads as unknown: kept, as it was read.
    let later: Geometry = unknown_record();
    assert_eq!(
        canonical_geometry(later.clone()).encode_to_vec(),
        later.encode_to_vec()
    );
    assert_ne!(later.encode_to_vec(), Geometry::default().encode_to_vec());
    // What drew a shape goes; that G13's relaxation added it as a strip,
    // which GDS writes merged with its net's metal, stays.
    let with = |source: cell_rust_proto::ledare::shape::Source, relaxed: bool| {
        let mut shapes = drawn_shapes()[..1].to_vec();
        shapes[0].source = buffa::EnumValue::from(source);
        shapes[0].relaxed_strip = relaxed;
        canonical_geometry(Geometry {
            shapes,
            ..Default::default()
        })
    };
    use cell_rust_proto::ledare::shape::Source;
    assert_eq!(with(Source::BLOCK, false), with(Source::GENERATED, false));
    assert_ne!(with(Source::BLOCK, false), with(Source::BLOCK, true));
}

/// cell.proto's descriptors (BUILD.bazel's `cell_descriptors`), by their
/// path in the test's runfiles.
fn cell_descriptors() -> Vec<u8> {
    let path = std::env::var("CELL_DESCRIPTORS").expect("CELL_DESCRIPTORS is set");
    std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The bytes of `field` set, as a message holding it alone writes them: a
/// number or a choice of 1, a text of "set", an empty message; one element
/// of a repeated field.
fn set_field(field: &buffa_descriptor::FieldDescriptor) -> Vec<u8> {
    use buffa_descriptor::{FieldKind, ScalarType, SingularKind};
    let kind = match field.kind() {
        FieldKind::Singular(kind) | FieldKind::List(kind) => kind,
        FieldKind::Map { .. } => panic!("{} is a map, which cell.proto has none of", field.name()),
    };
    // (wire type, value)
    let (wire, value): (u32, Vec<u8>) = match kind {
        SingularKind::Scalar(ScalarType::Double | ScalarType::Fixed64 | ScalarType::Sfixed64) => {
            (1, 1.5f64.to_bits().to_le_bytes().to_vec())
        }
        SingularKind::Scalar(ScalarType::Float | ScalarType::Fixed32 | ScalarType::Sfixed32) => {
            (5, 1.5f32.to_bits().to_le_bytes().to_vec())
        }
        SingularKind::Scalar(ScalarType::String | ScalarType::Bytes) => (2, b"\x03set".to_vec()),
        SingularKind::Message(_) => (2, vec![0]),
        SingularKind::Scalar(_) | SingularKind::Enum(_) => (0, vec![1]),
    };
    let mut tag = (field.number() << 3) | wire;
    let mut bytes = Vec::new();
    while tag >= 0x80 {
        bytes.push((tag & 0x7f) as u8 | 0x80);
        tag >>= 7;
    }
    bytes.push(tag as u8);
    bytes.extend(value);
    bytes
}

#[test]
fn every_field_of_a_geometry_that_its_descriptor_lists_is_kept() {
    // Each field of Geometry, as cell.proto's descriptors list them, so
    // also one that a later version adds, set alone: the canonical form
    // keeps it as it was, which golden_tests.rs's
    // `every_field_of_a_geometry_changes_the_whole_hash_and_its_parts`
    // holds the hashes to changing with.
    let pool = buffa_descriptor::DescriptorPool::decode(&cell_descriptors())
        .expect("cell.proto's descriptors decode");
    let geometry = pool
        .message_index("ledare.Geometry")
        .expect("cell.proto's descriptors hold ledare.Geometry");
    let fields = pool.message(geometry).fields();
    assert!(fields.len() > 20, "{}", fields.len());
    for field in fields {
        let set = Geometry::decode_from_slice(&set_field(field)).expect("a geometry");
        assert_ne!(set, Geometry::default(), "{}", field.name());
        assert_eq!(
            canonical_geometry(set.clone()).encode_to_vec(),
            set.encode_to_vec(),
            "{}",
            field.name()
        );
    }
}

/// A cell's message of `name`: a shape of m1 at each x0 of `shapes`, of
/// its source, and a placement of each (instance, cell) of `placed`.
fn cell_message(
    name: &str,
    shapes: &[(i64, cell_rust_proto::ledare::shape::Source)],
    placed: &[(&str, &str)],
    subcell: bool,
) -> Vec<u8> {
    use cell_rust_proto::ledare::{Cell, Shape};
    Cell {
        name: name.into(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: shapes
                .iter()
                .map(|&(x0, source)| Shape {
                    layer: "m1".into(),
                    rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                        x0,
                        y0: 0,
                        x1: x0 + 10,
                        y1: 10,
                        ..Default::default()
                    }),
                    source: buffa::EnumValue::from(source),
                    ..Default::default()
                })
                .collect(),
            placements: placed
                .iter()
                .map(|(instance, cell)| Placement {
                    name: (*instance).into(),
                    cell: (*cell).into(),
                    ..Default::default()
                })
                .collect(),
            subcell,
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec()
}

fn node(name: &str, message: Vec<u8>, placed: &[(&str, usize)]) -> files::Node {
    files::Node {
        name: name.into(),
        message,
        subcell: false,
        placed: placed.iter().map(|(i, k)| ((*i).to_string(), *k)).collect(),
    }
}

/// The sources of the shapes of the library's cell `name`.
fn library_sources(library: &[u8], name: &str) -> Vec<i32> {
    let library = cell_rust_proto::ledare::Library::decode_from_slice(library).expect("a library");
    let cell = library
        .cells
        .iter()
        .find(|c| c.name == name)
        .expect("the cell");
    match &cell.body {
        Some(cell::Body::Geometry(g)) => g.shapes.iter().map(|s| s.source.to_i32()).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn the_librarys_sources_merge_below_identical_parents_as_python_merges_them() {
    // Two children, each placing a copy of `shared` alike to the byte,
    // each placing a `terminal`, one of its shape GENERATED and one BLOCK:
    // the library merges the two `terminal`s by name, by object, and
    // writes the first again with the merged source (Sol's review of
    // Commit 36ab72377, where the program wrote GENERATED).
    use cell_rust_proto::ledare::shape::Source;
    let shared = cell_message("shared", &[], &[("T", "terminal")], false);
    let nodes = vec![
        node(
            "top",
            cell_message("top", &[], &[("A", "a"), ("B", "b")], false),
            &[("A", 1), ("B", 2)],
        ),
        node(
            "a",
            cell_message("a", &[], &[("S", "shared")], false),
            &[("S", 3)],
        ),
        node(
            "b",
            cell_message("b", &[], &[("S", "shared")], false),
            &[("S", 4)],
        ),
        node("shared", shared.clone(), &[("T", 5)]),
        node("shared", shared, &[("T", 6)]),
        node(
            "terminal",
            cell_message("terminal", &[(0, Source::GENERATED)], &[], false),
            &[],
        ),
        node(
            "terminal",
            cell_message("terminal", &[(0, Source::BLOCK)], &[], false),
            &[],
        ),
    ];
    let found = files::walked(&nodes).expect("walked");
    let names: Vec<&str> = found.iter().map(|&k| nodes[k].name.as_str()).collect();
    assert_eq!(names, ["top", "a", "shared", "terminal", "b"]);
    let library = files::library(&nodes, &found, "gf180mcuD").expect("a library");
    assert_eq!(
        library_sources(&library, "terminal"),
        [Source::BLOCK as i32]
    );
}

#[test]
fn two_copies_of_a_cell_in_another_order_of_its_shapes_are_one() {
    // Alike in their fingerprints, which sort the shapes: the first kept,
    // in its order, and no refusal (commit 36ab72377, where the
    // program refused them as not drawn yet).
    use cell_rust_proto::ledare::shape::Source;
    let g = Source::GENERATED;
    let nodes = vec![
        node(
            "top",
            cell_message("top", &[], &[("A", "shared"), ("B", "shared")], false),
            &[("A", 1), ("B", 2)],
        ),
        node(
            "shared",
            cell_message("shared", &[(0, g), (20, g)], &[], false),
            &[],
        ),
        node(
            "shared",
            cell_message("shared", &[(20, g), (0, g)], &[], false),
            &[],
        ),
    ];
    let found = files::walked(&nodes).expect("walked");
    assert_eq!(found, [0, 1]);
    let library = files::library(&nodes, &found, "gf180mcuD").expect("a library");
    let read = cell_rust_proto::ledare::Library::decode_from_slice(&library).expect("a library");
    let shared = read
        .cells
        .iter()
        .find(|c| c.name == "shared")
        .expect("shared");
    let Some(cell::Body::Geometry(geometry)) = &shared.body else {
        panic!("a geometry");
    };
    let xs: Vec<i64> = geometry
        .shapes
        .iter()
        .map(|s| s.rect.as_option().map_or(0, |r| r.x0))
        .collect();
    assert_eq!(xs, [0, 20]);
    // Two of one name that differ, refused.
    let different = vec![
        nodes[0].clone(),
        nodes[1].clone(),
        node(
            "shared",
            cell_message("shared", &[(40, g)], &[], false),
            &[],
        ),
    ];
    assert_eq!(
        files::walked(&different),
        Err(files::Unwritten::Different("shared".into()))
    );
}

#[test]
fn a_placed_subcell_is_named_by_its_path_and_a_deep_chain_is_fingerprinted() {
    // A subcell's cell placed below the drawn cell's, by its path
    // (`cell.walk()`), and two copies of a chain of 5,000 cells, each
    // fingerprinted once, children first, with no stack of the Rust's own
    // (commit 36ab72377).
    let mut nodes = vec![
        node(
            "top",
            cell_message("top", &[], &[("X1", "held")], false),
            &[("X1", 1)],
        ),
        node(
            "held",
            cell_message("held", &[], &[("shared", "shared")], false),
            &[("shared", 2)],
        ),
        node("shared", cell_message("shared", &[], &[], true), &[]),
    ];
    nodes[2].subcell = true;
    assert_eq!(files::placed_subcells(&nodes), ["X1/shared"]);
    let mut chain = vec![node("top", Vec::new(), &[("A", 1), ("B", 5_001)])];
    for copy in 0..2 {
        for k in 0..5_000 {
            let at = 1 + copy * 5_000 + k;
            let name = format!("c{k}");
            let placed: Vec<(&str, usize)> = if k + 1 < 5_000 {
                vec![("i", at + 1)]
            } else {
                Vec::new()
            };
            let next = format!("c{}", k + 1);
            let message = cell_message(
                &name,
                &[],
                &if k + 1 < 5_000 {
                    vec![("i", next.as_str())]
                } else {
                    Vec::new()
                },
                false,
            );
            chain.push(node(&name, message, &placed));
        }
    }
    chain[0].message = cell_message("top", &[], &[("A", "c0"), ("B", "c0")], false);
    let prints = files::fingerprints(&chain).expect("fingerprinted");
    assert_eq!(prints[1], prints[5_001]);
    assert_eq!(files::walked(&chain).expect("walked").len(), 5_001);
}

#[test]
fn a_cell_placed_past_64_bits_is_pythons_overflow_error() {
    // As `Shape.transformed` raised it, of its class apart, which a drawer
    // in a tool's process raises again, in the words that the program
    // prints (Sol's second re-check of commit d5eedcf6d).
    let Stop::Failed(failure) = overflow_in("b") else {
        panic!("no failure");
    };
    let Failure::Raised(raised) = &failure else {
        panic!("of no class: {failure:?}");
    };
    assert_eq!(raised.class, "OverflowError");
    assert_eq!(
        failure.said(),
        format!("b: OverflowError: {}", cell_tree::Overflow)
    );
}

#[test]
fn an_end_caps_strip_past_64_bits_is_pythons_overflow_error() {
    // The old relaxed_rules_test.py's `EndCapTest.test_a_cap_past_64_bits_names_its_edge`'s
    // words, which relaxed_caps_tests.rs's port leaves to the caller that
    // formats the failure: the room's failure of an edge past 64 bits is
    // OverflowError, of its class apart, naming its edge.
    let Stop::Failed(failure) =
        relaxed::room_stop("b", relaxed_room::Failure::Edge(i128::from(i64::MAX) + 25))
    else {
        panic!("no failure");
    };
    let Failure::Raised(raised) = &failure else {
        panic!("of no class: {failure:?}");
    };
    assert_eq!(raised.class, "OverflowError");
    assert_eq!(
        failure.said(),
        "b: OverflowError: 9223372036854775832: an edge past the 64 bits that a Rect holds"
    );
}

/// The pins' cover, each pin's group indexed once, finds what a scan of the
/// whole group in the cell's order finds (layout.py's
/// `test_the_pins_cover_reads_its_neighbours_as_its_whole_group`'s cells):
/// on seeded cells of two layers and two nets, shapes that overlap, touch,
/// cover a pin in parts or span many of the index's squares, and pins on
/// their metal, off it, or over another net's or layer's alone.
#[test]
fn the_pins_cover_reads_its_neighbours_as_its_whole_group() {
    use cell_rust_proto::ledare::{Pin, Rect as RectMessage, Shape as ShapeMessage};

    fn message(r: Rect) -> buffa::MessageField<RectMessage, buffa::Inline<RectMessage>> {
        buffa::MessageField::some(RectMessage {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        })
    }
    fn scanned(cell: &Geometry) -> Vec<String> {
        let mut problems = Vec::new();
        for pin in &cell.pins {
            let rect = cell_tree::rect(pin.rect.as_option());
            let over = cell.shapes.iter().filter_map(|s| {
                let r = cell_tree::rect(s.rect.as_option());
                (s.layer == pin.layer && s.net == pin.net && r.overlaps(&rect)).then_some(Ok::<
                    Rect,
                    (),
                >(
                    r
                ))
            });
            if !geometry::covered(&rect, over).unwrap() {
                problems.push(format!(
                    "pin {} at {} {rect} is not on a shape of its net",
                    pin.net, pin.layer
                ));
            }
        }
        problems
    }

    /// A seeded xorshift, which the test's cells are drawn of.
    struct Seeded(u64);
    impl Seeded {
        fn below(&mut self, n: i64) -> i64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as i64
        }
        fn rect(&mut self, span: i64) -> Rect {
            let (x, y) = (5 * self.below(4000), 5 * self.below(4000));
            let (w, h) = (5 + 5 * self.below(span / 5), 5 + 5 * self.below(span / 5));
            Rect::new(x, y, x + w, y + h)
        }
        fn name(&mut self, of: [&str; 2]) -> String {
            of[self.below(2) as usize].to_string()
        }
    }

    for seed in 1..=40u64 {
        let mut rng = Seeded(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut cell = Geometry::default();
        for _ in 0..1 + rng.below(300) {
            let r = rng.rect(3000);
            let (layer, net) = (rng.name(["m1", "m2"]), rng.name(["a", "b"]));
            cell.shapes.push(ShapeMessage {
                layer,
                net,
                rect: message(r),
                ..Default::default()
            });
        }
        for _ in 0..rng.below(3) {
            cell.shapes.push(ShapeMessage {
                layer: "m1".into(),
                net: "a".into(),
                rect: message(rng.rect(60_000)),
                ..Default::default()
            });
        }
        // Pins over shapes of their own net and layer, then anywhere.
        let mut pins: Vec<(String, String, Rect)> = cell
            .shapes
            .iter()
            .take(40)
            .map(|s| {
                (
                    s.net.clone(),
                    s.layer.clone(),
                    cell_tree::rect(s.rect.as_option()),
                )
            })
            .collect();
        for _ in 0..1 + rng.below(100) {
            let (net, layer) = (rng.name(["a", "b"]), rng.name(["m1", "m2"]));
            pins.push((net, layer, rng.rect(2000)));
        }
        for (net, layer, r) in pins {
            cell.pins.push(Pin {
                net,
                layer,
                rect: message(r),
                ..Default::default()
            });
        }
        let found = pins_off_metal(&cell);
        assert_eq!(found, scanned(&cell), "seed {seed}");
        assert!(found.len() < cell.pins.len(), "seed {seed}");
    }
}

/// A pin whose rectangle is inverted, in a group that enough pins read to
/// be indexed, reads its group whole, as the scan did: no square of the
/// index holds it (commit 2805c7bff's case, a pin (3000, 0, 0, 100) on metal
/// (-100, -100, 4000, 200)).
#[test]
fn an_inverted_pin_reads_its_group_whole() {
    use cell_rust_proto::ledare::{Pin, Rect as RectMessage, Shape as ShapeMessage};

    let message = |x0: i64, y0: i64, x1: i64, y1: i64| {
        buffa::MessageField::some(RectMessage {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        })
    };
    let mut cell = Geometry::default();
    cell.shapes.push(ShapeMessage {
        layer: "m1".into(),
        net: "a".into(),
        rect: message(-100, -100, 4000, 200),
        ..Default::default()
    });
    for _ in 0..INDEXED {
        cell.pins.push(Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: message(0, 0, 100, 100),
            ..Default::default()
        });
    }
    cell.pins.push(Pin {
        net: "a".into(),
        layer: "m1".into(),
        rect: message(3000, 0, 0, 100),
        ..Default::default()
    });
    assert_eq!(pins_off_metal(&cell), Vec::<String>::new());
}

/// A group that fewer than `INDEXED` pins read is scanned, its index never
/// built, as an index of a few vast shapes fills many squares for one lookup
/// (commit 2805c7bff: eight shapes ~500 um square and fewer than `INDEXED`
/// pins); at `INDEXED` pins the group builds its index once.
#[test]
fn a_group_that_few_pins_read_builds_no_index() {
    use cell_rust_proto::ledare::{Pin, Rect as RectMessage, Shape as ShapeMessage};

    let message = |x0: i64, y0: i64, x1: i64, y1: i64| {
        buffa::MessageField::some(RectMessage {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        })
    };
    let mut sparse = Geometry::default();
    for i in 0..8 {
        sparse.shapes.push(ShapeMessage {
            layer: "m1".into(),
            net: "a".into(),
            rect: message(i, 0, i + 499_995, 499_995),
            ..Default::default()
        });
    }
    for _ in 0..(INDEXED - 1) {
        sparse.pins.push(Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: message(0, 0, 100, 100),
            ..Default::default()
        });
    }
    let (problems, built) = pins_off_metal_counted(&sparse);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(built, 0, "fewer than INDEXED pins must not build an index");

    let mut dense = Geometry::default();
    dense.shapes.push(ShapeMessage {
        layer: "m1".into(),
        net: "a".into(),
        rect: message(0, 0, 200, 100),
        ..Default::default()
    });
    for _ in 0..INDEXED {
        dense.pins.push(Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: message(0, 0, 100, 100),
            ..Default::default()
        });
    }
    let (problems, built) = pins_off_metal_counted(&dense);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(built, 1, "INDEXED pins must build the group's index once");
}

/// The class that `stop`, a refusal of `finish`'s, names, and its words;
/// None of another stop.
fn raised_as(stop: Stop) -> Option<(&'static str, String)> {
    match stop {
        Stop::RaisedAs(class, words) => Some((class, words)),
        _ => None,
    }
}

#[test]
fn finishs_refusals_of_another_class_than_layout_errors_keep_it() {
    // Each family of `finish`'s refusals that the Python raised as another
    // class than LayoutError itself, said after the step's banner, of that
    // class, which the failure's record names (draw_failure.proto's
    // `refusal_class`), so that a caller names it as the Python's harness
    // did (Sol's re-check of commit 40db0c9a9): the rules' TechError; a rectangle's
    // and a bound's ValueError, the extension's; protobuf's ValueError of a
    // value past a field's range; mos.py's MosError and passives.py's
    // PassivesError; a techniques check's ValueError; and what the step
    // didn't catch, a traceback, of none.
    let empty = geometry::Empty(Rect::new(0, 0, 0, 0));
    let rules = || tech::Error::Rules("no rule x".to_string());
    assert_eq!(
        raised_as(checks::rules_stop("b", rules())),
        Some(("TechError", "no rule x".to_string()))
    );
    assert!(raised_as(checks::rules_stop("b", tech::Error::NoGrid)).is_none());
    assert_eq!(
        raised_as(checks::latchup_stop("b", latchup::Refusal::NoBound)),
        Some(("ValueError", "no rectangles to bound".to_string()))
    );
    assert_eq!(
        raised_as(checks::latchup_stop("b", latchup::Refusal::Emptied(empty))),
        Some(("ValueError", empty.to_string()))
    );
    assert!(
        raised_as(checks::latchup_stop(
            "b",
            latchup::Refusal::NoRow("r".into())
        ))
        .is_none()
    );
    assert_eq!(
        raised_as(relaxed::room_stop("b", relaxed_room::Failure::Empty(empty))),
        Some(("ValueError", empty.to_string()))
    );
    assert_eq!(
        raised_as(relaxed::room_stop(
            "b",
            relaxed_room::Failure::Tech(rules())
        )),
        Some(("TechError", "no rule x".to_string()))
    );
    assert_eq!(
        raised_as(records::out_of_range(1 << 40)),
        Some(("ValueError", format!("Value out of range: {}", 1i128 << 40)))
    );
    for (failure, class) in [
        (devices::Error::Mos("a row".to_string()), "MosError"),
        (
            devices::Error::Passives("a passive".to_string()),
            "PassivesError",
        ),
        (devices::Error::Value("a value".to_string()), "ValueError"),
        (devices::Error::Tech(rules()), "TechError"),
    ] {
        let found = raised_as(techniques_checks::devices_stop("b", failure));
        assert_eq!(found.map(|(c, _)| c), Some(class));
    }
    for refusal in [
        techniques::Refusal::Empty(empty),
        techniques::Refusal::Value("not a metal".to_string()),
        techniques::Refusal::Arithmetic(statements::Arithmetic::Empty),
    ] {
        let found = raised_as(techniques_checks::techniques_stop("b", refusal));
        assert_eq!(found.map(|(c, _)| c), Some("ValueError"));
    }
    assert!(
        raised_as(techniques_checks::techniques_stop(
            "b",
            techniques::Refusal::Index("list index out of range")
        ))
        .is_none()
    );
    // A walk's instance that its block lacks: `Block.instance`'s
    // SchematicError, in its words, its instances sorted, or "none" (Sol's
    // re-check of 6fee55c1d).
    let words = cells::no_instance("dac", "X9", ["XP", "XC", "XN"]);
    assert_eq!(
        words,
        "dac has no instance 'X9' (its instances: XC, XN, XP)"
    );
    assert_eq!(
        raised_as(checks::unwalked_stop(
            "dac",
            cells::Unwalked::NoInstance(words.clone())
        )),
        Some(("SchematicError", words))
    );
    assert_eq!(
        cells::no_instance("unit", "X1", []),
        "unit has no instance 'X1' (its instances: none)"
    );
    assert!(raised_as(checks::unwalked_stop("b", cells::Unwalked::Recursion)).is_none());
}
