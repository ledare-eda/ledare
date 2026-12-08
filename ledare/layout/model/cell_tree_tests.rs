// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `cell_tree`: libraries made, walked and flattened as
// cell.py's `from_library`, `Cell.walk` and `Cell.flat` did, every refusal
// in their words, names.py's `flat_name`, the nets as cell.py's `Nets`
// named them and the walk's placements as a caller composed them, each of
// the values that cell.py gave, which cell_tree_test.py holds the tree to
// on the same libraries (`test_every_turn_and_mirror_is_walked_flattened_
// and_placed_as_cell_py_did`, `test_every_refusal_is_met_in_the_pythons_
// words`, `test_paths_that_two_cells_share_name_the_last_visited`); the two
// readers of every cells file of testdata/; and the count tests of a wide
// and a deep library.

use super::*;
use buffa::{EnumValue, Message, MessageField};
use cell_library::BodyRead;
use cell_rust_proto::ledare::{
    ExternalGds, G13Line, Pin, Placement, Rect as RectMessage, SubcellScope, TurnedDevice,
};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance as Joined, Module, Netlist, Package, module,
};

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> RectMessage {
    RectMessage {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn shape(x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape {
        layer: "m1".to_string(),
        rect: MessageField::some(rect(x0, y0, x1, y1)),
        ..Default::default()
    }
}

fn place(name: &str, cell: &str, x: i64, y: i64, rotation: i32, mirror: bool) -> Placement {
    Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        x,
        y,
        rotation,
        mirror,
        ..Default::default()
    }
}

/// A cell drawn here of `geometry`.
fn of(name: &str, geometry: Geometry) -> CellMessage {
    CellMessage {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(geometry))),
        ..Default::default()
    }
}

fn drawn(name: &str, shapes: Vec<Shape>, placements: Vec<Placement>) -> CellMessage {
    of(
        name,
        Geometry {
            shapes,
            placements,
            ..Default::default()
        },
    )
}

/// The bytes of the library of `cells` whose top is `top`.
fn library(cells: Vec<CellMessage>, top: &str) -> Vec<u8> {
    Library {
        cells,
        top: top.to_string(),
        ..Default::default()
    }
    .encode_to_vec()
}

fn read(cells: Vec<CellMessage>, top: &str) -> Result<Tree, Refusal> {
    Tree::read(library(cells, top))
}

/// The tree's walk at `path`, each cell's path and name.
fn walked(tree: &Tree, path: &str) -> Vec<(String, String)> {
    tree.walk(0, path)
        .map(|(path, at)| (path.to_string(), tree.name(at).to_string()))
        .collect()
}

/// The tree's shapes, each its path and its rectangle's edges, and its
/// overflow, where a shape had one.
fn flattened(tree: &Tree) -> (Vec<(String, [i64; 4])>, bool) {
    let mut found = Vec::new();
    for item in tree.flat(0) {
        match item {
            Ok(flat) => {
                let r = flat.rect;
                found.push((flat.path.to_string(), [r.x0, r.y0, r.x1, r.y1]));
            }
            Err(Overflow) => return (found, true),
        }
    }
    (found, false)
}

fn owned<T: Copy>(items: &[(&str, T)]) -> Vec<(String, T)> {
    items.iter().map(|(a, b)| (a.to_string(), *b)).collect()
}

/// A middle cell placed under every turn and mirror, which places a leaf
/// under an instance named "" and one named "a/b", which a path holds as it
/// is: the Python's walk names the first "X0/", and its shapes' path drops
/// the "" below "X0".
fn turns() -> Vec<CellMessage> {
    vec![
        drawn(
            "leaf",
            vec![shape(0, 0, 10, 20), shape(-3, -4, 5, 6)],
            vec![],
        ),
        drawn(
            "mid",
            vec![shape(1, 2, 3, 4)],
            vec![
                place("", "leaf", 5, 7, 90, true),
                place("a/b", "leaf", -11, 13, 270, false),
            ],
        ),
        drawn(
            "top",
            vec![shape(0, 0, 1, 1)],
            (0..8)
                .map(|i| {
                    place(
                        &format!("X{i}"),
                        "mid",
                        100 * i,
                        -50 * i,
                        90 * (i as i32 % 4),
                        i >= 4,
                    )
                })
                .collect(),
        ),
    ]
}

#[test]
fn a_hierarchy_of_every_turn_and_mirror_is_walked_as_the_python_walked_it() {
    let tree = read(turns(), "top").expect("made");
    // Each cell made once, the top first, then as the making met them.
    let names: Vec<&str> = (0..tree.cells().len()).map(|at| tree.name(at)).collect();
    assert_eq!(names, ["top", "mid", "leaf"]);
    let mut expected = vec![("", "top")];
    for i in 0..8 {
        expected.push((["X0", "X1", "X2", "X3", "X4", "X5", "X6", "X7"][i], "mid"));
        expected.push((
            ["X0/", "X1/", "X2/", "X3/", "X4/", "X5/", "X6/", "X7/"][i],
            "leaf",
        ));
        expected.push((
            [
                "X0/a/b", "X1/a/b", "X2/a/b", "X3/a/b", "X4/a/b", "X5/a/b", "X6/a/b", "X7/a/b",
            ][i],
            "leaf",
        ));
    }
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(path, name)| (path.to_string(), name.to_string()))
        .collect();
    assert_eq!(walked(&tree, ""), expected);
    let under: Vec<(String, String)> = expected
        .iter()
        .map(|(path, name)| {
            let path = if path.is_empty() {
                "P".to_string()
            } else {
                format!("P/{path}")
            };
            (path, name.clone())
        })
        .collect();
    assert_eq!(walked(&tree, "P"), under);
}

#[test]
fn a_hierarchy_of_every_turn_and_mirror_is_flattened_as_the_python_flattened_it() {
    let tree = read(turns(), "top").expect("made");
    let expected: &[(&str, [i64; 4])] = &[
        ("", [0, 0, 1, 1]),
        ("X0", [1, 2, 3, 4]),
        ("X0", [5, 7, 25, 17]),
        ("X0", [1, 4, 11, 12]),
        ("X0/a/b", [-11, 3, 9, 13]),
        ("X0/a/b", [-15, 8, -5, 16]),
        ("X1", [96, -49, 98, -47]),
        ("X1", [83, -45, 93, -25]),
        ("X1", [88, -49, 96, -39]),
        ("X1/a/b", [87, -61, 97, -41]),
        ("X1/a/b", [84, -65, 92, -55]),
        ("X2", [197, -104, 199, -102]),
        ("X2", [175, -117, 195, -107]),
        ("X2", [189, -112, 199, -104]),
        ("X2/a/b", [191, -113, 211, -103]),
        ("X2/a/b", [205, -116, 215, -108]),
        ("X3", [302, -153, 304, -151]),
        ("X3", [307, -175, 317, -155]),
        ("X3", [304, -161, 312, -151]),
        ("X3/a/b", [303, -159, 313, -139]),
        ("X3/a/b", [308, -145, 316, -135]),
        ("X4", [401, -204, 403, -202]),
        ("X4", [405, -217, 425, -207]),
        ("X4", [401, -212, 411, -204]),
        ("X4/a/b", [389, -213, 409, -203]),
        ("X4/a/b", [385, -216, 395, -208]),
        ("X5", [502, -249, 504, -247]),
        ("X5", [507, -245, 517, -225]),
        ("X5", [504, -249, 512, -239]),
        ("X5/a/b", [503, -261, 513, -241]),
        ("X5/a/b", [508, -265, 516, -255]),
        ("X6", [597, -298, 599, -296]),
        ("X6", [575, -293, 595, -283]),
        ("X6", [589, -296, 599, -288]),
        ("X6/a/b", [591, -297, 611, -287]),
        ("X6/a/b", [605, -292, 615, -284]),
        ("X7", [696, -353, 698, -351]),
        ("X7", [683, -375, 693, -355]),
        ("X7", [688, -361, 696, -351]),
        ("X7/a/b", [687, -359, 697, -339]),
        ("X7/a/b", [684, -345, 692, -335]),
    ];
    assert_eq!(flattened(&tree), (owned(expected), false));
    // Each shape's message is its cell's.
    let first = tree.flat(0).nth(2).expect("a shape").expect("placed");
    assert_eq!(tree.name(first.cell), "leaf");
    assert_eq!(
        first.message(&tree).rect.as_option(),
        Some(&rect(0, 0, 10, 20))
    );
}

#[test]
fn a_shape_past_64_bits_is_refused_where_the_pythons_move_of_it_passed() {
    // At the middle level, though both moves together would fit the top;
    // the shape after it isn't given.
    let between = read(
        vec![
            drawn(
                "leaf",
                vec![
                    shape(0, 0, 1, 1),
                    shape(i64::MAX - 9, 0, i64::MAX, 1),
                    shape(5, 0, 6, 1),
                ],
                vec![],
            ),
            drawn("mid", vec![], vec![place("X1", "leaf", 100, 0, 0, false)]),
            drawn("top", vec![], vec![place("X2", "mid", -1000, 0, 0, false)]),
        ],
        "top",
    )
    .expect("made");
    assert_eq!(
        flattened(&between),
        (owned(&[("X2/X1", [-900, 0, -899, 1])]), true)
    );
    // At the top's level alone.
    let at_top = read(
        vec![
            drawn(
                "leaf",
                vec![shape(0, 0, 5, 5), shape(30, 0, 40, 5), shape(0, 0, 1, 1)],
                vec![],
            ),
            drawn("mid", vec![], vec![place("X1", "leaf", -20, 0, 0, false)]),
            drawn(
                "top",
                vec![],
                vec![place("X2", "mid", i64::MAX - 10, 0, 0, false)],
            ),
        ],
        "top",
    )
    .expect("made");
    assert_eq!(
        flattened(&at_top),
        (
            owned(&[("X2/X1", [9223372036854775777, 0, 9223372036854775782, 5])]),
            true
        )
    );
    assert_eq!(
        Overflow.to_string(),
        "a coordinate past the 64 bits that a Rect or a Transform holds"
    );
}

#[test]
fn the_last_cell_of_a_name_is_made_once_however_often_it_is_placed() {
    let tree = read(
        vec![
            drawn("leaf", vec![shape(0, 0, 1, 1)], vec![]),
            drawn(
                "top",
                vec![],
                vec![
                    place("X1", "leaf", 10, 0, 0, false),
                    place("X2", "leaf", 20, 0, 180, false),
                ],
            ),
            drawn("leaf", vec![shape(2, 3, 4, 5)], vec![]),
        ],
        "top",
    )
    .expect("made");
    assert_eq!(tree.cells().len(), 2);
    assert_eq!(tree.cells()[1].message, 2);
    assert_eq!(
        flattened(&tree),
        (
            owned(&[("X1", [12, 3, 14, 5]), ("X2", [16, -5, 18, -3])]),
            false
        )
    );
}

#[test]
fn a_cell_drawn_elsewhere_is_placed_and_gives_no_shapes() {
    let external = CellMessage {
        name: "ext".to_string(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            gds: b"gds".to_vec(),
            cell: "inside".to_string(),
            pins: vec![Pin {
                net: "a".to_string(),
                layer: "m1".to_string(),
                rect: MessageField::some(rect(0, 0, 1, 1)),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = read(
        vec![
            drawn(
                "top",
                vec![shape(0, 0, 1, 1)],
                vec![place("X1", "ext", 10, 0, 0, false)],
            ),
            external,
        ],
        "top",
    )
    .expect("made");
    let expected = [("", "top"), ("X1", "ext")];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(path, name)| (path.to_string(), name.to_string()))
        .collect();
    assert_eq!(walked(&tree, ""), expected);
    assert_eq!(flattened(&tree), (owned(&[("", [0, 0, 1, 1])]), false));
    assert_eq!(tree.geometry(1), Geometry::default_instance());
}

/// The cell "top" drawn of `geometry`'s records alone.
fn recorded(geometry: Geometry) -> Vec<CellMessage> {
    vec![of("top", geometry)]
}

#[test]
fn every_refusal_is_the_pythons_in_its_words_and_order() {
    let leaf = || drawn("leaf", vec![shape(0, 0, 1, 1)], vec![]);
    let unit = || MessageField::some(rect(0, 0, 1, 1));
    let cases: Vec<(&str, Vec<CellMessage>, &str, &str)> = vec![
        (
            "top_missing",
            vec![leaf()],
            "CellError",
            "the library has no cell top",
        ),
        (
            "placed_missing",
            vec![drawn(
                "top",
                vec![],
                vec![place("X1", "none", 0, 0, 0, false)],
            )],
            "CellError",
            "the library has no cell none",
        ),
        (
            "pin_before_shape",
            recorded(Geometry {
                shapes: vec![Shape {
                    rect: MessageField::some(rect(1, 1, 1, 2)),
                    ..Default::default()
                }],
                pins: vec![Pin {
                    rect: MessageField::some(rect(2, 2, 3, 2)),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            "ValueError",
            "empty rectangle (0.002, 0.002)-(0.003, 0.002) um",
        ),
        (
            "unset_rect",
            recorded(Geometry {
                shapes: vec![Shape::default()],
                ..Default::default()
            }),
            "ValueError",
            "empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            "twice_before_unturned",
            vec![
                leaf(),
                drawn(
                    "top",
                    vec![],
                    vec![
                        place("X1", "leaf", 0, 0, 0, false),
                        place("X1", "leaf", 0, 0, 45, false),
                    ],
                ),
            ],
            "CellError",
            "top already has an instance X1",
        ),
        (
            "unturned",
            vec![
                leaf(),
                drawn("top", vec![], vec![place("X1", "leaf", 0, 0, -90, false)]),
            ],
            "ValueError",
            "rotation must be a multiple of 90, not -90",
        ),
        (
            "cycle",
            vec![
                drawn("top", vec![], vec![place("X1", "mid", 0, 0, 0, false)]),
                drawn("mid", vec![], vec![place("X1", "top", 0, 0, 0, false)]),
            ],
            "RecursionError",
            "maximum recursion depth exceeded",
        ),
        (
            "self",
            vec![drawn(
                "top",
                vec![],
                vec![place("X1", "top", 0, 0, 0, false)],
            )],
            "RecursionError",
            "maximum recursion depth exceeded",
        ),
        (
            "not_mosfet",
            recorded(Geometry {
                dummies: vec![
                    Device {
                        name: "M1".to_string(),
                        kind: Some(device::Kind::Mosfet(Box::default())),
                        ..Default::default()
                    },
                    Device {
                        name: "R1".to_string(),
                        kind: Some(device::Kind::PdkResistor(Box::default())),
                        ..Default::default()
                    },
                ],
                turned: vec![TurnedDevice {
                    plates: vec![RectMessage::default()],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            "CellError",
            "dummy R1 of top is not a MOSFET",
        ),
        (
            "plate",
            recorded(Geometry {
                turned: vec![TurnedDevice {
                    plates: vec![rect(0, 0, 1, 1), RectMessage::default()],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            "ValueError",
            "empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            "no_edge",
            recorded(Geometry {
                abutting: [1, 4, 0, 7].into_iter().map(EnumValue::from).collect(),
                ..Default::default()
            }),
            "CellError",
            "top records that it abuts at no edge (0)",
        ),
        (
            "child_records_first",
            vec![
                of(
                    "leaf",
                    Geometry {
                        abutting: vec![EnumValue::from(9)],
                        ..Default::default()
                    },
                ),
                drawn(
                    "top",
                    vec![],
                    vec![
                        place("X", "leaf", 0, 0, 0, false),
                        place("X", "leaf", 0, 0, 0, false),
                    ],
                ),
            ],
            "CellError",
            "leaf records that it abuts at no edge (9)",
        ),
        (
            "subcell_turn",
            recorded(Geometry {
                subcells: vec![SubcellScope {
                    rotation: 30,
                    ..Default::default()
                }],
                ..Default::default()
            }),
            "ValueError",
            "rotation must be a multiple of 90, not 30",
        ),
        (
            "subcell_box",
            recorded(Geometry {
                subcells: vec![SubcellScope {
                    rotation: 90,
                    ..Default::default()
                }],
                ..Default::default()
            }),
            "ValueError",
            "empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            "subcell_ring",
            recorded(Geometry {
                subcells: vec![SubcellScope {
                    r#box: unit(),
                    guard_rings: vec![GuardRing {
                        top: unit(),
                        bottom: MessageField::some(rect(0, 0, 1, 2)),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            "ValueError",
            "empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            "g13_line",
            recorded(Geometry {
                g13_lines: vec![G13Line::default()],
                named_cuts: vec![NamedCut::default()],
                ..Default::default()
            }),
            "ValueError",
            "empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            "external_pin",
            vec![CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                    pins: vec![Pin {
                        rect: MessageField::some(rect(4, 4, 4, 9)),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            "ValueError",
            "empty rectangle (0.004, 0.004)-(0.004, 0.009) um",
        ),
    ];
    for (case, cells, kind, words) in cases {
        let refusal = read(cells, "top")
            .err()
            .unwrap_or_else(|| panic!("{case} is made"));
        assert_eq!(
            (refusal.kind(), refusal.to_string().as_str()),
            (kind, words),
            "{case}"
        );
    }
    // A MOSFET's dummy alone is made.
    let mosfet = Geometry {
        dummies: vec![Device {
            name: "M1".to_string(),
            kind: Some(device::Kind::Mosfet(Box::default())),
            ..Default::default()
        }],
        abutting: [1, 2, 3, 4].into_iter().map(EnumValue::from).collect(),
        ..Default::default()
    };
    assert!(read(recorded(mosfet), "top").is_ok());
    // Bytes that aren't a library, as protobuf's DecodeError.
    let refusal = Tree::read(b"\xff".to_vec()).err().expect("refused");
    assert_eq!(
        (refusal.kind(), refusal.to_string().as_str()),
        (
            "DecodeError",
            "Error parsing message with type 'ledare.Library'"
        )
    );
}

#[test]
fn a_placed_blocks_nets_are_named_as_names_py_named_them() {
    for (path, name, expected) in [
        ("", "m", "m"),
        ("X1", "m", "XX1.m"),
        ("X1/X3", "M1.d", "XX1.XX3.M1.d"),
        ("/", "", "X.X."),
        ("a//b", "n", "Xa.X.Xb.n"),
        ("X1/", "q", "XX1.X.q"),
    ] {
        assert_eq!(flat_name(path, name), expected, "{path:?} {name:?}");
    }
}

/// The cells files of testdata/, each its name and bytes.
fn cells_files() -> Vec<(String, Vec<u8>)> {
    let files = runfiles::Runfiles::create().expect("the test's runfiles");
    let paths = std::env::var("CELLS").expect("the cells files' rlocation paths");
    paths
        .split_whitespace()
        .map(|path| {
            let file = files
                .rlocation(path)
                .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
            (
                path.to_string(),
                std::fs::read(file).expect("the file's bytes"),
            )
        })
        .collect()
}

fn same_rect(
    read: &cell_library::Rect,
    message: &MessageField<RectMessage, buffa::Inline<RectMessage>>,
) {
    let message = message.as_option().cloned().unwrap_or_default();
    assert_eq!(
        (read.x0, read.y0, read.x1, read.y1),
        (message.x0, message.y0, message.x1, message.y1)
    );
}

fn same_pins(read: &[cell_library::Pin<'_>], pins: &[Pin]) {
    assert_eq!(read.len(), pins.len());
    for (read, pin) in read.iter().zip(pins) {
        assert_eq!(
            (read.net, read.layer, read.scope),
            (pin.net.as_str(), pin.layer.as_str(), pin.scope.as_str())
        );
        same_rect(&read.rect, &pin.rect);
    }
}

#[test]
fn every_cells_file_is_read_alike_by_both_readers() {
    // The library's own reader, the extension's for `from_library`, and
    // buffa's: the same cells, names, shapes, placements and pins; and the
    // tree made of each places each instance as the placement that the
    // library's reader read of its cell.
    let files = cells_files();
    assert!(files.len() >= 18, "{}", files.len());
    let (mut shapes, mut placements, mut pins, mut instances) = (0, 0, 0, 0);
    for (name, bytes) in &files {
        let mut bodies = Vec::new();
        let read = cell_library::read_library(bytes, &mut bodies).expect(name);
        let tree = Tree::read(bytes.to_vec()).expect(name);
        let library = tree.library();
        assert_eq!(
            (read.top, read.pdk),
            (library.top.as_str(), library.pdk.as_str()),
            "{name}"
        );
        assert_eq!(read.cells.len(), library.cells.len(), "{name}");
        for (cell, message) in read.cells.iter().zip(&library.cells) {
            assert_eq!(cell.name, message.name, "{name}");
            match (&cell.body, &message.body) {
                (
                    BodyRead::Drawn {
                        shapes: read_shapes,
                        placements: read_placements,
                        pins: read_pins,
                    },
                    Some(cell::Body::Geometry(geometry)),
                ) => {
                    assert_eq!(read_shapes.len(), geometry.shapes.len(), "{name}");
                    for (read, shape) in read_shapes.iter().zip(&geometry.shapes) {
                        assert_eq!(
                            (
                                read.layer,
                                read.net,
                                read.source,
                                read.relaxed_strip,
                                read.scope
                            ),
                            (
                                shape.layer.as_str(),
                                shape.net.as_str(),
                                shape.source.to_i32(),
                                shape.relaxed_strip,
                                shape.scope.as_str()
                            ),
                            "{name}"
                        );
                        same_rect(&read.rect, &shape.rect);
                    }
                    assert_eq!(read_placements.len(), geometry.placements.len(), "{name}");
                    for (read, placement) in read_placements.iter().zip(&geometry.placements) {
                        assert_eq!(
                            (
                                read.name,
                                read.cell,
                                read.x,
                                read.y,
                                read.rotation,
                                read.mirror
                            ),
                            (
                                placement.name.as_str(),
                                placement.cell.as_str(),
                                placement.x,
                                placement.y,
                                placement.rotation,
                                placement.mirror
                            ),
                            "{name}"
                        );
                    }
                    same_pins(read_pins, &geometry.pins);
                    shapes += read_shapes.len();
                    placements += read_placements.len();
                    pins += read_pins.len();
                }
                (
                    BodyRead::Elsewhere {
                        gds,
                        in_gds,
                        pins: read_pins,
                    },
                    Some(cell::Body::ExternalGds(external)),
                ) => {
                    assert_eq!(
                        (*gds, *in_gds),
                        (external.gds.as_slice(), external.cell.as_str()),
                        "{name}"
                    );
                    same_pins(read_pins, &external.pins);
                }
                (
                    BodyRead::Drawn {
                        shapes,
                        placements,
                        pins,
                    },
                    None,
                ) => assert!(shapes.is_empty() && placements.is_empty() && pins.is_empty()),
                _ => panic!("{name}: the readers read {} as of two bodies", cell.name),
            }
        }
        for made in tree.cells() {
            let BodyRead::Drawn {
                placements: read_placements,
                ..
            } = &read.cells[made.message].body
            else {
                assert!(made.instances.is_empty());
                continue;
            };
            assert_eq!(made.instances.len(), read_placements.len(), "{name}");
            for (instance, read) in made.instances.iter().zip(read_placements) {
                let t = instance.transform;
                assert_eq!(
                    (
                        instance.name.as_str(),
                        tree.name(instance.cell),
                        t.x,
                        t.y,
                        t.rotation,
                        t.mirror
                    ),
                    (
                        read.name,
                        read.cell,
                        read.x,
                        read.y,
                        read.rotation,
                        read.mirror
                    ),
                    "{name}"
                );
                instances += 1;
            }
        }
    }
    // The comparison compares: the files hold all three, and hierarchies.
    assert!(
        shapes > 5_000 && placements > 20 && pins > 100 && instances > 20,
        "{shapes} {placements} {pins} {instances}"
    );
}

/// The comparisons of names that the making has made on this thread.
fn compared() -> usize {
    COMPARED.with(|compared| compared.replace(0))
}

/// A top of `n` instances of one leaf, and of `n` cells each placed once.
fn wide(n: usize) -> Vec<u8> {
    let mut cells = vec![drawn("leaf", vec![shape(0, 0, 1, 1)], vec![])];
    let mut placements = Vec::new();
    for at in 0..n {
        placements.push(place(&format!("X{at}"), "leaf", at as i64, 0, 0, false));
    }
    for at in 0..n {
        cells.push(drawn(&format!("c{at}"), vec![shape(0, 0, 1, 1)], vec![]));
        placements.push(place(
            &format!("Y{at}"),
            &format!("c{at}"),
            0,
            at as i64,
            90,
            false,
        ));
    }
    cells.push(drawn("top", vec![], placements));
    library(cells, "top")
}

#[test]
fn a_wide_librarys_cells_and_names_are_found_by_their_hash() {
    // 100,000 placements in one cell, of the leaf and of 50,000 cells: a few
    // comparisons each, where reading every instance before each, as
    // `Cell.place` did, or every cell for each name would compare billions.
    const N: usize = 50_000;
    let bytes = wide(N);
    compared();
    let tree = Tree::read(bytes.clone()).expect("made");
    let found = compared();
    assert_eq!(tree.cells().len(), N + 2);
    assert_eq!(tree.cells()[0].instances.len(), 2 * N);
    // Each placement finds its cell made: the count counts.
    assert!(found >= 2 * N, "{found}");
    assert!(found < 8 * N, "{found}");
    assert_eq!(tree.walk(0, "").count(), 2 * N + 1);
    assert_eq!(tree.flat(0).count(), 2 * N);
}

#[test]
fn a_deep_library_is_made_walked_and_flattened_on_a_small_stack() {
    // A chain of 100,000 cells, each placing the next under the name "",
    // the last drawing a shape: made, walked and flattened on a thread of
    // 256 KiB, which a recursion of that depth would overflow, with a few
    // comparisons a cell, and paths of "" as the Python made them.
    const N: usize = 100_000;
    let mut cells: Vec<CellMessage> = (0..N - 1)
        .map(|at| {
            drawn(
                &format!("c{at}"),
                vec![],
                vec![place("", &format!("c{}", at + 1), 1, 0, 0, false)],
            )
        })
        .collect();
    cells.push(drawn(
        &format!("c{}", N - 1),
        vec![shape(0, 0, 1, 1)],
        vec![],
    ));
    let bytes = library(cells, "c0");
    let found = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            compared();
            let tree = Tree::read(bytes.clone()).expect("made");
            let found = compared();
            let walk: Vec<(Rc<str>, usize)> = tree.walk(0, "").collect();
            let flat: Vec<(String, Rect)> = tree
                .flat(0)
                .map(|item| {
                    item.map(|flat| (flat.path.to_string(), flat.rect))
                        .expect("placed")
                })
                .collect();
            (
                found,
                tree.cells().len(),
                walk.len(),
                walk.iter().all(|(path, _)| path.is_empty()),
                flat,
            )
        })
        .expect("the thread")
        .join()
        .expect("no overflow");
    let (found, made, walk, empty, flat) = found;
    assert_eq!((made, walk, empty), (N, N, true));
    assert!(found >= N, "{found}");
    assert!(found < 8 * N, "{found}");
    assert_eq!(
        flat,
        [(String::new(), Rect::new(N as i64 - 1, 0, N as i64, 1))]
    );
}

#[test]
fn a_deep_chains_paths_of_empty_names_are_made_a_step_a_shape() {
    // A chain of 100,000 cells, each placing the next under "" and each
    // drawing a shape: every shape's path is "", and the paths read no
    // frame, where reading every frame down to each shape's would read
    // 5,000,000,000; a chain under "X" reads each path's own names, as many
    // as the path has.
    let chain = |n: usize, name: &str| {
        let mut cells: Vec<CellMessage> = (0..n - 1)
            .map(|at| {
                drawn(
                    &format!("c{at}"),
                    vec![shape(0, 0, 1, 1)],
                    vec![place(name, &format!("c{}", at + 1), 1, 0, 0, false)],
                )
            })
            .collect();
        cells.push(drawn(
            &format!("c{}", n - 1),
            vec![shape(0, 0, 1, 1)],
            vec![],
        ));
        library(cells, "c0")
    };
    let frames = || FRAMES.with(|read| read.replace(0));
    let tree = Tree::read(chain(100_000, "")).expect("made");
    frames();
    let mut count = 0;
    for item in tree.flat(0) {
        let flat = item.expect("placed");
        assert!(flat.path.is_empty());
        count += 1;
    }
    assert_eq!((count, frames()), (100_000, 0));
    let tree = Tree::read(chain(1_000, "X")).expect("made");
    let paths: Vec<Rc<str>> = tree
        .flat(0)
        .map(|item| item.expect("placed").path)
        .collect();
    let read = frames();
    assert_eq!(&*paths[3], "X/X/X");
    assert_eq!(read, (0..1_000).sum::<usize>());
}

/// A field's key on the wire: its number and its wire type.
fn key(number: u64, wire: u64) -> Vec<u8> {
    let mut value = number << 3 | wire;
    let mut found = Vec::new();
    while value >= 0x80 {
        found.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    found.push(value as u8);
    found
}

/// A length-delimited field: its key, its length and `data`.
fn delimited(number: u64, data: &[u8]) -> Vec<u8> {
    let mut found = key(number, 2);
    let mut length = data.len() as u64;
    while length >= 0x80 {
        found.push((length as u8 & 0x7f) | 0x80);
        length >>= 7;
    }
    found.push(length as u8);
    found.extend_from_slice(data);
    found
}

#[test]
fn the_deepest_groups_that_buffa_reads_are_read_on_a_small_stack() {
    // A row group, six messages down (the library, a cell, its geometry, a
    // subcell's scope, a transistor row, the group), holding groups of no
    // field's number, each in the one before: buffa reads them to the
    // depth of 100, as protobuf does (cell_tree_test.py), recursing for
    // each, about 1.3 KiB a level in a fastbuild, so that the deepest that
    // it reads, 95 groups, overflows a thread of 160 KiB and fits one of
    // 192 KiB; on a thread of 256 KiB, 95 are read and 96 refused.
    let library = |depth: usize| {
        let mut groups = Vec::new();
        for _ in 0..depth {
            let mut group = key(1001, 3);
            group.extend(groups);
            group.extend(key(1001, 4));
            groups = group;
        }
        let unit = rect(0, 0, 1, 1).encode_to_vec();
        let mut row_group = delimited(1, b"M1");
        row_group.extend(groups);
        let mut row = delimited(1, &unit);
        row.extend(delimited(2, &row_group));
        let mut scope = delimited(6, &unit);
        scope.extend(delimited(7, &row));
        let geometry = delimited(23, &scope);
        let mut cell = delimited(1, b"top");
        cell.extend(delimited(2, &geometry));
        let mut library = delimited(1, &cell);
        library.extend(delimited(2, b"top"));
        library
    };
    let (deepest, past) = (library(95), library(96));
    let read = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            (
                Tree::read(deepest.clone()).map(|tree| tree.cells().len()),
                Tree::read(past.clone()).err(),
            )
        })
        .expect("the thread")
        .join()
        .expect("no overflow");
    assert_eq!(read, (Ok(1), Some(Refusal::Decode)));
}

/// The shared paths' hierarchy of cell_tree_test.py: a leaf placed under
/// "", whose path is the top's, an instance named "a/b" beside "a", which
/// places "b", and a cell placed twice; each module's netlist joining each
/// instance's port "n" to "<module>.<instance>" and its "m" to "n".
fn shared() -> (Vec<CellMessage>, Package) {
    let netted = |name: &str, placements: Vec<Placement>| {
        let mut cell = drawn(name, vec![shape(0, 0, 1, 1)], placements);
        if let Some(cell::Body::Geometry(geometry)) = &mut cell.body {
            geometry.shapes[0].net = "n".to_string();
        }
        cell
    };
    let cells = vec![
        netted("leaf", vec![]),
        netted(
            "mid",
            vec![
                place("b", "leaf", 0, 0, 0, false),
                place("", "leaf", 0, 0, 0, false),
            ],
        ),
        netted(
            "top",
            vec![
                place("", "leaf", 0, 0, 0, false),
                place("a", "mid", 0, 0, 0, false),
                place("a/b", "leaf", 0, 0, 0, false),
                place("c", "mid", 0, 0, 0, false),
            ],
        ),
    ];
    let modules = [
        ("top", vec!["", "a", "a/b", "c"]),
        ("mid", vec!["b", ""]),
        ("leaf", vec![]),
    ]
    .into_iter()
    .map(|(name, instances)| Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: instances
                .into_iter()
                .map(|instance| Joined {
                    name: instance.to_string(),
                    connections: vec![
                        connection("n", &format!("{name}.{instance}")),
                        connection("m", "n"),
                    ],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    })
    .collect();
    let package = Package {
        modules,
        top: "top".to_string(),
        ..Default::default()
    };
    (cells, package)
}

fn connection(port: &str, net: &str) -> Connection {
    Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    }
}

#[test]
fn nets_are_named_as_cell_pys_nets_named_them() {
    // The last visited of a path names its nets: "" the leaf placed under
    // "", whose port "n" the top's netlist joins to "top."; "a/b" the
    // top's own "a/b", not "a"'s "b"; a path of no cell by itself.
    let (cells, package) = shared();
    let tree = read(cells, "top").expect("made");
    let nets = Nets::new(&tree, 0, &package);
    let expected: [(&str, [&str; 4]); 9] = [
        ("", ["top.", "n", "", "/o"]),
        ("a", ["top.a", "n", "", "a/o"]),
        ("a/b", ["top.a/b", "n", "", "a/b/o"]),
        ("a/", ["a/mid.", "top.a", "", "a//o"]),
        ("c", ["top.c", "n", "", "c/o"]),
        ("c/b", ["c/mid.b", "top.c", "", "c/b/o"]),
        ("c/", ["c/mid.", "top.c", "", "c//o"]),
        ("nowhere", ["nowhere/n", "nowhere/m", "", "nowhere/o"]),
        ("a//b", ["a//b/n", "a//b/m", "", "a//b/o"]),
    ];
    for (path, names) in expected {
        let at = nets.at(path);
        for (net, name) in ["n", "m", "", "o"].into_iter().zip(names) {
            assert_eq!(at.net(net), name, "{path:?} {net:?}");
            assert_eq!(nets.net(path, net), name, "{path:?} {net:?}");
        }
    }
    // A cell whose module the circuit hasn't, or whose module has no
    // netlist, isn't visited below: its cells' nets are named by path.
    let (cells, mut package) = shared();
    package.modules.retain(|module| module.name != "mid");
    let tree = read(cells, "top").expect("made");
    let nets = Nets::new(&tree, 0, &package);
    assert_eq!(nets.net("c/b", "n"), "c/b/n");
    assert_eq!(nets.net("c", "n"), "top.c");
    // The last module of a name, as the Python's dict kept it.
    let (cells, mut package) = shared();
    let mut empty = package.modules[0].clone();
    empty.body = Some(module::Body::Netlist(Box::default()));
    package.modules.push(empty);
    let tree = read(cells, "top").expect("made");
    assert_eq!(Nets::new(&tree, 0, &package).net("a", "n"), "a/n");
}

#[test]
fn at_segments_distinguishes_slashed_names_from_nested_placements() {
    let (cells, package) = shared();
    let tree = read(cells, "top").expect("made");
    let nets = Nets::new(&tree, 0, &package);

    // Top cell itself vs unnamed leaf placed under "".
    assert_eq!(nets.at_segments(&[], "").net("n"), "n");
    assert_eq!(nets.at_segments(&[], "").net("o"), "o");
    assert_eq!(nets.at_segments(&[""], "").net("n"), "top.");
    assert_eq!(nets.at_segments(&[""], "").net("o"), "/o");

    // Nested "a" -> "b" vs literal level-1 "a/b": both join to "a/b", yet
    // structural segment lookup resolves each to its own port bindings.
    assert_eq!(nets.at_segments(&["a", "b"], "a/b").net("n"), "a/mid.b");
    assert_eq!(nets.at_segments(&["a", "b"], "a/b").net("m"), "top.a");
    assert_eq!(nets.at_segments(&["a/b"], "a/b").net("n"), "top.a/b");
    assert_eq!(nets.at_segments(&["a/b"], "a/b").net("m"), "n");

    // Unvisited segment falls back to prefixing with `path`.
    assert_eq!(
        nets.at_segments(&["nowhere"], "nowhere").net("n"),
        "nowhere/n"
    );

    // `Shapes::current_segments` keeps every placement segment (including
    // trailing `""`) while preserving legacy `Flat::path`.
    let mut walk = tree.flat(0);
    let mut visited: Vec<(Vec<String>, String)> = Vec::new();
    while let Some(item) = walk.next() {
        let item = item.expect("flat");
        let segs = walk
            .current_segments()
            .into_iter()
            .map(str::to_string)
            .collect();
        visited.push((segs, item.path.to_string()));
    }
    assert_eq!(
        visited,
        vec![
            (vec![], "".to_string()),
            (vec!["".to_string()], "".to_string()),
            (vec!["a".to_string()], "a".to_string()),
            (vec!["a".to_string(), "b".to_string()], "a/b".to_string()),
            (vec!["a".to_string(), "".to_string()], "a".to_string()),
            (vec!["a/b".to_string()], "a/b".to_string()),
            (vec!["c".to_string()], "c".to_string()),
            (vec!["c".to_string(), "b".to_string()], "c/b".to_string()),
            (vec!["c".to_string(), "".to_string()], "c".to_string()),
        ]
    );

    // `At::resolve` reports ambiguous rendered prefixes for internal nets on
    // colliding placements (`a -> b` vs literal `a/b`), while port nets routed
    // out to unique parent/top nodes and non-colliding unnamed placements stay
    // unambiguous.
    let (n_ab_nested, o_ab_nested, amb_ab_nested) =
        nets.at_segments(&["a", "b"], "a/b").resolve("o");
    let (n_ab_lit, o_ab_lit, amb_ab_lit) = nets.at_segments(&["a/b"], "a/b").resolve("o");
    assert_eq!(n_ab_nested, "a/b/o");
    assert_eq!(n_ab_lit, "a/b/o");
    assert_ne!(o_ab_nested, o_ab_lit);
    assert!(amb_ab_nested);
    assert!(amb_ab_lit);

    let (p_ab_nested, _, amb_p_nested) = nets.at_segments(&["a", "b"], "a/b").resolve("n");
    let (p_ab_lit, _, amb_p_lit) = nets.at_segments(&["a/b"], "a/b").resolve("n");
    assert_eq!(p_ab_nested, "a/mid.b");
    assert_eq!(p_ab_lit, "top.a/b");
    assert!(!amb_p_nested);
    assert!(!amb_p_lit);

    let (u_direct, _, amb_u_direct) = nets.at_segments(&[""], "").resolve("n");
    let (u_nested, _, amb_u_nested) = nets.at_segments(&["a", ""], "a").resolve("n");
    let (u_nested_o, _, amb_u_nested_o) = nets.at_segments(&["a", ""], "a").resolve("o");
    assert_eq!(u_direct, "top.");
    assert_eq!(u_nested, "a/mid.");
    assert_eq!(u_nested_o, "a//o");
    assert!(!amb_u_direct);
    assert!(!amb_u_nested);
    assert!(!amb_u_nested_o);
}

#[test]
fn the_walk_places_each_cell_as_a_caller_composed_its_transforms() {
    let tree = read(turns(), "top").expect("made");
    let expected: &[(&str, i64, i64, i32, bool)] = &[
        ("", 0, 0, 0, false),
        ("X0", 0, 0, 0, false),
        ("X0/", 5, 7, 90, true),
        ("X0/a/b", -11, 13, 270, false),
        ("X1", 100, -50, 90, false),
        ("X1/", 93, -45, 180, true),
        ("X1/a/b", 87, -61, 0, false),
        ("X2", 200, -100, 180, false),
        ("X2/", 195, -107, 270, true),
        ("X2/a/b", 211, -113, 90, false),
        ("X3", 300, -150, 270, false),
        ("X3/", 307, -155, 0, true),
        ("X3/a/b", 313, -139, 180, false),
        ("X4", 400, -200, 0, true),
        ("X4/", 405, -207, 270, false),
        ("X4/a/b", 389, -213, 90, true),
        ("X5", 500, -250, 90, true),
        ("X5/", 507, -245, 0, false),
        ("X5/a/b", 513, -261, 180, true),
        ("X6", 600, -300, 180, true),
        ("X6/", 595, -293, 90, false),
        ("X6/a/b", 611, -287, 270, true),
        ("X7", 700, -350, 270, true),
        ("X7/", 693, -355, 180, false),
        ("X7/a/b", 687, -339, 0, true),
    ];
    let found: Vec<(String, i64, i64, i32, bool)> = tree
        .placed(0, "")
        .map(|item| {
            let (path, _, t) = item.expect("placed");
            (path.to_string(), t.x, t.y, t.rotation, t.mirror)
        })
        .collect();
    let expected: Vec<(String, i64, i64, i32, bool)> = expected
        .iter()
        .map(|(path, x, y, r, m)| (path.to_string(), *x, *y, *r, *m))
        .collect();
    assert_eq!(found, expected);
    // The walk's cells and paths are `walk`'s.
    let cells: Vec<(Rc<str>, usize)> = tree
        .placed(0, "P")
        .map(|item| {
            let (path, at, _) = item.expect("placed");
            (path, at)
        })
        .collect();
    assert_eq!(cells, tree.walk(0, "P").collect::<Vec<_>>());
    // A composition past 64 bits ends the walk there.
    let past = read(
        vec![
            drawn("leaf", vec![shape(0, 0, 1, 1)], vec![]),
            drawn(
                "mid",
                vec![],
                vec![
                    place("X1", "leaf", 5, 0, 0, false),
                    place("X2", "leaf", 1 << 62, 0, 0, false),
                ],
            ),
            drawn("top", vec![], vec![place("M", "mid", 1 << 62, 0, 0, true)]),
        ],
        "top",
    )
    .expect("made");
    let found: Vec<Result<String, Overflow>> = past
        .placed(0, "")
        .map(|item| item.map(|(path, _, _)| path.to_string()))
        .collect();
    assert_eq!(
        found,
        [
            Ok(String::new()),
            Ok("M".to_string()),
            Ok("M/X1".to_string()),
            Err(Overflow)
        ]
    );
}

#[test]
fn a_cell_drawn_elsewhere_and_a_records_rectangle_are_read_as_cell_py_read_them() {
    let external = CellMessage {
        name: "ext".to_string(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            gds: b"gds".to_vec(),
            cell: "inside".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = read(
        vec![
            drawn(
                "top",
                vec![shape(1, 2, 3, 4)],
                vec![place("X1", "ext", 0, 0, 0, false)],
            ),
            external,
        ],
        "top",
    )
    .expect("made");
    assert_eq!(tree.external(0), None);
    assert_eq!(tree.external(1), Some((&b"gds"[..], "inside")));
    let shape = &tree.geometry(0).shapes[0];
    assert_eq!(crate::rect(shape.rect.as_option()), Rect::new(1, 2, 3, 4));
    assert_eq!(crate::rect(None), Rect::new(0, 0, 0, 0));
}

/// The comparisons of names and the bytes of paths that `Nets` has made
/// and read on this thread.
fn counted() -> (usize, usize) {
    (compared(), nets::READ.with(|read| read.replace(0)))
}

#[test]
fn a_wide_librarys_nets_are_found_by_their_hash() {
    // A top of 50,000 instances, each of whose two ports its netlist joins:
    // each instance's netlist entry and each path found by its hash, a few
    // comparisons and bytes each, where reading the netlist for each
    // instance, or every path for each, would compare billions.
    const N: usize = 50_000;
    let placements = (0..N)
        .map(|at| place(&format!("X{at}"), "leaf", 0, 0, 0, false))
        .collect();
    let cells = vec![
        drawn("leaf", vec![shape(0, 0, 1, 1)], vec![]),
        drawn("top", vec![], placements),
    ];
    let instances = (0..N)
        .map(|at| Joined {
            name: format!("X{at}"),
            connections: vec![connection("a", &format!("n{at}")), connection("b", "vss")],
            ..Default::default()
        })
        .collect();
    let package = Package {
        modules: vec![Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let tree = read(cells, "top").expect("made");
    counted();
    let nets = Nets::new(&tree, 0, &package);
    for at in 0..N {
        let path = format!("X{at}");
        assert_eq!(nets.net(&path, "a"), format!("n{at}"));
        assert_eq!(nets.net(&path, "b"), "vss");
    }
    let (names, bytes) = counted();
    // Each instance's entry found, each path's bytes read: the counts count.
    assert!(names >= N, "{names}");
    assert!(names < 8 * N, "{names}");
    assert!(bytes >= 4 * N, "{bytes}");
    assert!(bytes < 40 * N, "{bytes}");
}

#[test]
fn a_deep_librarys_nets_are_named_on_a_small_stack_with_no_paths_made() {
    // A chain of 100,000 cells, each placing the next under "X", each
    // netlist joining its instance's "p" to its own "p": made into nets on
    // a thread of 256 KiB, past Python's recursion (RecursionError), each
    // path hashed of its own name, where making each path's text would read
    // 10,000,000,000 bytes; the deepest's "p" is the top's, and its other
    // nets are named by its path of 200,000 bytes.
    const N: usize = 100_000;
    let mut cells: Vec<CellMessage> = (0..N - 1)
        .map(|at| {
            drawn(
                &format!("c{at}"),
                vec![],
                vec![place("X", &format!("c{}", at + 1), 0, 0, 0, false)],
            )
        })
        .collect();
    cells.push(drawn(
        &format!("c{}", N - 1),
        vec![shape(0, 0, 1, 1)],
        vec![],
    ));
    let modules = (0..N)
        .map(|at| Module {
            name: format!("c{at}"),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![Joined {
                    name: "X".to_string(),
                    connections: vec![connection("p", "p")],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect();
    let package = Package {
        modules,
        ..Default::default()
    };
    let bytes = library(cells, "c0");
    let found = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let tree = Tree::read(bytes.clone()).expect("made");
            counted();
            let nets = Nets::new(&tree, 0, &package);
            let made = counted();
            let deepest = vec!["X"; N - 1].join("/");
            let at = nets.at(&deepest);
            let named = (at.net("p"), at.net("q").len());
            (made, named, counted())
        })
        .expect("the thread")
        .join()
        .expect("no overflow");
    let ((names, bytes), (p, q), (_, asked)) = found;
    assert_eq!((p.as_str(), q), ("p", 2 * (N - 1) + 1));
    assert!((N - 1..8 * N).contains(&names), "{names}");
    assert!((N - 1..8 * N).contains(&bytes), "{bytes}");
    // The deepest's path hashed and compared once, its prefix made once.
    assert!(asked < 8 * N, "{asked}");
}

#[test]
fn nets_and_walks_start_from_a_placed_cell_as_cell_pys_of_that_cell() {
    // From the middle cell of `shared`, made third (the top, then the leaf
    // that the top places first, then the middle cell), as matching's
    // `Nets(child)` starts: its own ports by their own names, its "b"'s "n"
    // the "mid.b" of its netlist, and its "" the leaf under "", whose port
    // "n" is "mid."; its walk, its shapes and its placements its own.
    // cell_tree_test.py holds these to cell.py's of each placed cell.
    let (cells, package) = shared();
    let tree = read(cells, "top").expect("made");
    let names: Vec<&str> = (0..tree.cells().len()).map(|at| tree.name(at)).collect();
    assert_eq!(names, ["top", "leaf", "mid"]);
    let nets = Nets::new(&tree, 2, &package);
    assert_eq!(nets.net("b", "n"), "mid.b");
    assert_eq!(nets.net("b", "m"), "n");
    assert_eq!(nets.net("", "n"), "mid.");
    assert_eq!(nets.net("x", "q"), "x/q");
    let walked: Vec<(String, usize)> = tree
        .walk(2, "")
        .map(|(path, at)| (path.to_string(), at))
        .collect();
    assert_eq!(
        walked,
        [(String::new(), 2), ("b".to_string(), 1), (String::new(), 1)]
    );
    let placed: Vec<String> = tree
        .placed(2, "M")
        .map(|item| item.expect("placed").0.to_string())
        .collect();
    assert_eq!(placed, ["M", "M/b", "M/"]);
    assert_eq!(tree.flat(2).count(), 3);
    // A leaf's nets, which places nothing, are its own by path.
    assert_eq!(Nets::new(&tree, 1, &package).net("", "n"), "n");
}

#[test]
fn a_cell_placed_many_times_reads_its_modules_netlist_once() {
    // A top of 20,000 instances of "big", whose module's netlist has 20,000
    // instances: where "big" places nothing, its netlist is never read;
    // where it places one cell, it is read once, by its place among the
    // cells made, where the Python read it at each of its 20,000 visits,
    // 400,000,000 instances.
    const N: usize = 20_000;
    let netlist = |name: &str, instances: Vec<Joined>| Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let joined = |name: String| Joined {
        name,
        connections: vec![connection("p", "q")],
        ..Default::default()
    };
    for places in [false, true] {
        let inner = if places {
            vec![place("Y", "leaf", 0, 0, 0, false)]
        } else {
            vec![]
        };
        let cells = vec![
            drawn("leaf", vec![shape(0, 0, 1, 1)], vec![]),
            drawn("big", vec![shape(0, 0, 1, 1)], inner),
            drawn(
                "top",
                vec![],
                (0..N)
                    .map(|at| place(&format!("X{at}"), "big", 0, 0, 0, false))
                    .collect(),
            ),
        ];
        let package = Package {
            modules: vec![
                netlist("top", (0..N).map(|at| joined(format!("X{at}"))).collect()),
                netlist("big", (0..N).map(|at| joined(format!("Z{at}"))).collect()),
                netlist("leaf", vec![]),
            ],
            ..Default::default()
        };
        let tree = read(cells, "top").expect("made");
        nets::MAPPED.with(|read| read.set(0));
        let nets = Nets::new(&tree, 0, &package);
        let mapped = nets::MAPPED.with(|read| read.replace(0));
        assert_eq!(mapped, if places { 2 * N } else { N }, "{places}");
        assert_eq!(nets.net("X7", "p"), "q");
    }
}

#[test]
fn each_cells_message_is_kept_as_the_bytes_that_the_library_held() {
    // Of every cells file: each made cell's bytes are a range of the file's,
    // and decode to its message.
    for (name, bytes) in cells_files() {
        let tree = Tree::read(bytes.clone()).expect(&name);
        for at in 0..tree.cells().len() {
            let held = tree.bytes(at);
            let start = held.as_ptr() as usize - tree.bytes.as_ptr() as usize;
            assert_eq!(&bytes[start..start + held.len()], held, "{name}");
            assert_eq!(
                &CellMessage::decode_from_slice(held).expect(&name),
                tree.message(at)
            );
        }
    }
    // A cell's unknown field, which buffa would write again where it keeps
    // it, is kept as it was, in its place among the cell's fields; a group
    // of the library's own, before the cells, is skipped; and the last
    // cell of a name, the one made, is the one whose bytes are given.
    let leaf = drawn("leaf", vec![shape(0, 0, 1, 1)], vec![]).encode_to_vec();
    let mut unknown = key(900, 0);
    unknown.push(5);
    let cell: Vec<u8> = [unknown.clone(), leaf.clone()].concat();
    let other = drawn("leaf", vec![shape(0, 0, 2, 2)], vec![]).encode_to_vec();
    let mut group = key(901, 3);
    group.extend(key(1, 0));
    group.push(1);
    group.extend(key(901, 4));
    let library = [
        group,
        delimited(1, &other),
        delimited(1, &cell),
        delimited(2, b"leaf"),
    ]
    .concat();
    let tree = Tree::read(library.clone()).expect("made");
    assert_eq!(tree.bytes(0), cell.as_slice());
    assert_eq!(tree.cells()[0].message, 1);
}

/// Straightforward reference implementation of `Nets`: walks from `at`
/// building `HashMap<path, (ports, prefix)>` with a full scan of
/// `package.modules`, with no leaf fast-path and no shared module map.
fn reference_nets_map(
    tree: &Tree,
    at: usize,
    package: &Package,
) -> HashMap<String, (HashMap<String, String>, String)> {
    let mut modules: HashMap<&str, &Module> = HashMap::new();
    for m in &package.modules {
        modules.insert(m.name.as_str(), m);
    }
    let mut table: HashMap<String, (HashMap<String, String>, String)> = HashMap::new();
    let mut stack: Vec<(usize, String, HashMap<String, String>, String)> =
        vec![(at, String::new(), HashMap::new(), String::new())];
    while let Some((cell, path, ports, prefix)) = stack.pop() {
        table.insert(path.clone(), (ports.clone(), prefix.clone()));
        let Some(module) = modules.get(tree.name(cell)) else {
            continue;
        };
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            continue;
        };
        let mut by_inst: HashMap<&str, &Joined> = HashMap::new();
        for inst in &netlist.instances {
            by_inst.insert(inst.name.as_str(), inst);
        }
        for inst in tree.cells()[cell].instances.iter().rev() {
            let child_path = if path.is_empty() {
                inst.name.clone()
            } else {
                format!("{path}/{}", inst.name)
            };
            let child_prefix = format!("{prefix}{}/", inst.name);
            let mut child_ports: HashMap<String, String> = HashMap::new();
            if let Some(placed) = by_inst.get(inst.name.as_str()) {
                for conn in &placed.connections {
                    let mapped = if conn.net.is_empty() {
                        String::new()
                    } else if let Some(outer) = ports.get(&conn.net) {
                        outer.clone()
                    } else {
                        format!("{prefix}{}", conn.net)
                    };
                    child_ports.insert(conn.port.clone(), mapped);
                }
            }
            stack.push((inst.cell, child_path, child_ports, child_prefix));
        }
    }
    table
}

fn reference_net(
    table: &HashMap<String, (HashMap<String, String>, String)>,
    path: &str,
    net: &str,
) -> String {
    if net.is_empty() {
        return String::new();
    }
    match table.get(path) {
        Some((ports, prefix)) => match ports.get(net) {
            Some(mapped) => mapped.clone(),
            None => format!("{prefix}{net}"),
        },
        None if path.is_empty() => net.to_string(),
        None => format!("{path}/{net}"),
    }
}

#[test]
fn nets_with_modules_matches_reference_walker_on_seeded_hierarchies() {
    let mut state = 0x5eed_cafe_1234_5678u64;
    let mut next = || -> usize {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    let inst_names = ["X0", "X1", "", "a/b", "a", "b"];
    let net_names = ["", "a", "b", "c", "vdd", "mid"];
    for seed in 0..80usize {
        let n_leaves = 1 + (next() % 4);
        let n_mids = next() % 4;
        let mut cells: Vec<CellMessage> = Vec::new();
        let mut modules: Vec<Module> = Vec::new();
        // Add decoy duplicate modules first on half the seeds to catch
        // first-wins bugs.
        let dup_first = seed % 2 == 0;
        for i in 0..n_leaves {
            let name = format!("leaf_{i}");
            cells.push(drawn(&name, vec![shape(0, 0, 1, 1)], vec![]));
            if next() % 5 != 0 {
                modules.push(Module {
                    name,
                    body: (next() % 4 != 0).then(|| module::Body::Netlist(Box::default())),
                    ..Default::default()
                });
            }
        }
        for i in 0..n_mids {
            let name = format!("mid_{i}");
            let k = next() % 4;
            let mut placements = Vec::new();
            let mut used = HashSet::new();
            let mut joined = Vec::new();
            for _ in 0..k {
                let iname = inst_names[next() % inst_names.len()];
                if !used.insert(iname) {
                    continue;
                }
                let target = format!("leaf_{}", next() % n_leaves);
                placements.push(place(iname, &target, 0, 0, 0, false));
                if next() % 4 != 0 {
                    joined.push(Joined {
                        name: iname.to_string(),
                        connections: vec![
                            connection("a", net_names[next() % net_names.len()]),
                            connection("b", net_names[next() % net_names.len()]),
                        ],
                        ..Default::default()
                    });
                }
            }
            cells.push(drawn(&name, vec![shape(0, 0, 1, 1)], placements));
            if dup_first {
                modules.push(Module {
                    name: name.clone(),
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        instances: vec![Joined {
                            name: "X0".to_string(),
                            connections: vec![connection("a", "DECOY")],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
            }
            if next() % 5 != 0 {
                modules.push(Module {
                    name,
                    body: (next() % 5 != 0).then(|| {
                        module::Body::Netlist(Box::new(Netlist {
                            instances: joined,
                            ..Default::default()
                        }))
                    }),
                    ..Default::default()
                });
            }
        }
        let mut top_placements = Vec::new();
        let mut top_used = HashSet::new();
        let mut top_joined = Vec::new();
        for _ in 0..(1 + next() % 5) {
            let iname = inst_names[next() % inst_names.len()];
            if !top_used.insert(iname) {
                continue;
            }
            let target = if n_mids > 0 && next() % 2 == 0 {
                format!("mid_{}", next() % n_mids)
            } else {
                format!("leaf_{}", next() % n_leaves)
            };
            top_placements.push(place(iname, &target, 0, 0, 0, false));
            if next() % 4 != 0 {
                top_joined.push(Joined {
                    name: iname.to_string(),
                    connections: vec![
                        connection("a", net_names[next() % net_names.len()]),
                        connection("b", net_names[next() % net_names.len()]),
                    ],
                    ..Default::default()
                });
            }
        }
        cells.push(drawn("top", vec![shape(0, 0, 1, 1)], top_placements));
        modules.push(Module {
            name: "top".to_string(),
            body: (next() % 6 != 0).then(|| {
                module::Body::Netlist(Box::new(Netlist {
                    instances: top_joined,
                    ..Default::default()
                }))
            }),
            ..Default::default()
        });
        let package = Package {
            modules,
            top: "top".to_string(),
            ..Default::default()
        };
        let by_name: HashMap<&str, &Module> = package
            .modules
            .iter()
            .map(|m| (m.name.as_str(), m))
            .collect();
        let tree = read(cells, "top").expect("made");
        for at in 0..tree.cells().len() {
            let expected = reference_nets_map(&tree, at, &package);
            let actual_new = Nets::new(&tree, at, &package);
            let actual_shared = Nets::with_modules(&tree, at, &by_name);
            let mut paths: Vec<String> = tree.walk(at, "").map(|(p, _)| p.to_string()).collect();
            paths.extend(["nowhere".to_string(), "a/b".to_string(), "a/".to_string()]);
            for p in &paths {
                for &n in &net_names {
                    let want = reference_net(&expected, p, n);
                    assert_eq!(
                        actual_new.net(p, n),
                        want,
                        "seed {seed} at {at} {p:?} {n:?}"
                    );
                    assert_eq!(
                        actual_shared.net(p, n),
                        want,
                        "seed {seed} at {at} {p:?} {n:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn nets_with_modules_on_each_child_of_a_wide_parent_visits_only_its_subtree() {
    // 10,000 distinct 2-level siblings placed in one parent: reading each
    // sibling's nets in the parent tree via `with_modules` maps only that
    // sibling's own netlist (1 instance each), never the parent's 10,000
    // instances or the other siblings' cells.
    const N: usize = 10_000;
    let mut cells = Vec::with_capacity(2 * N + 1);
    let mut modules = Vec::with_capacity(2 * N + 1);
    let mut top_placements = Vec::with_capacity(N);
    let mut top_instances = Vec::with_capacity(N);
    for k in 0..N {
        let leaf = format!("l_{k}");
        let mid = format!("m_{k}");
        cells.push(drawn(&leaf, vec![shape(0, 0, 1, 1)], vec![]));
        cells.push(drawn(&mid, vec![], vec![place("U", &leaf, 0, 0, 0, false)]));
        modules.push(Module {
            name: leaf,
            body: Some(module::Body::Netlist(Box::default())),
            ..Default::default()
        });
        modules.push(Module {
            name: mid.clone(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![Joined {
                    name: "U".to_string(),
                    connections: vec![connection("p", &format!("n_{k}"))],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        });
        top_placements.push(place(&format!("X{k}"), &mid, 0, 0, 0, false));
        top_instances.push(Joined {
            name: format!("X{k}"),
            ..Default::default()
        });
    }
    cells.push(drawn("top", vec![], top_placements));
    modules.push(Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: top_instances,
            ..Default::default()
        }))),
        ..Default::default()
    });
    let package = Package {
        modules,
        top: "top".to_string(),
        ..Default::default()
    };
    let by_name: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let tree = read(cells, "top").expect("made");
    nets::MAPPED.with(|read| read.set(0));
    for (k, inst) in tree.cells()[0].instances.iter().enumerate() {
        let child_nets = Nets::with_modules(&tree, inst.cell, &by_name);
        assert_eq!(child_nets.net("U", "p"), format!("n_{k}"));
    }
    let mapped = nets::MAPPED.with(|read| read.replace(0));
    assert_eq!(mapped, N);
}
