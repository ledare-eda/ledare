// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of lowering_request.rs: the rows that a request carries as the
// Python's `NativeRows` read them and the lowering's messages wrote them
// again. draw_test.py holds each request to the Python's, byte for byte.

use super::*;
use buffa::{Enumeration, Message};
use placed_rust_proto::ledare::rows::{MatchedGroup, MatchedMember, PlacedChannels};
use placement_rust_proto::ledare::rows::{Metal, PlacedRow};

type Inline = MessageField<RectMessage, buffa::Inline<RectMessage>>;

fn rect(x0: i64, x1: i64) -> Inline {
    MessageField::some(RectMessage {
        x0,
        y0: 0,
        x1,
        y1: 10,
        ..Default::default()
    })
}

/// A shape of `layer` and `net` over x0 to x1, of `source`.
fn shape(
    layer: &str,
    net: &str,
    x0: i64,
    x1: i64,
    source: cell_rust_proto::ledare::shape::Source,
) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: rect(x0, x1),
        source: source.into(),
        ..Default::default()
    }
}

use cell_rust_proto::ledare::shape::Source;

fn placed(rows: Rows) -> Placed {
    Placed {
        rows: MessageField::some(rows),
        ..Default::default()
    }
}

fn owner(shape: i32, row: &str) -> Owner {
    Owner {
        shape,
        row: row.to_string(),
        ..Default::default()
    }
}

#[test]
fn a_duplicated_shape_is_owned_at_its_first_place() {
    // Shapes 0 and 2 alike in value, whatever their sources: owned by the
    // value of each, the later saying taking the first's place, as a dict
    // keyed by `Shape` holds them, and named by the first of its value.
    let a = shape("m1", "x", 0, 10, Source::GENERATED);
    let b = shape("m1", "y", 20, 30, Source::BLOCK);
    let again = shape("m1", "x", 0, 10, Source::BLOCK);
    let rows = Rows {
        shapes: vec![a, b, again],
        owners: vec![owner(2, "later"), owner(1, "r1"), owner(0, "first")],
        ..Default::default()
    };
    let found = request_rows(&placed(rows), &[], &[]);
    let owners: Vec<(i32, &str)> = found
        .owners
        .iter()
        .map(|o| (o.shape, o.row.as_str()))
        .collect();
    assert_eq!(owners, [(0, "first"), (1, "r1")]);
    // Each shape as `_shape` read it: no source, no relaxed strip.
    assert!(
        found
            .shapes
            .iter()
            .all(|s| s.source.to_i32() == 0 && !s.relaxed_strip)
    );
    assert_eq!(found.shapes.len(), 3);
}

#[test]
fn a_cells_shape_is_owned_where_none_of_its_value_is() {
    // The cells' shapes join the rows', each owned by its row where no
    // shape of its value is owned already, named by the first of its value
    // and its source: a cell's, of a source of its own, its own place.
    let rows = Rows {
        shapes: vec![
            shape("m1", "x", 0, 10, Source::UNKNOWN),
            shape("m2", "z", 0, 10, Source::UNKNOWN),
        ],
        owners: vec![owner(0, "taps")],
        ..Default::default()
    };
    let cells = vec![
        (shape("m1", "x", 0, 10, Source::BLOCK), "cells".to_string()),
        (shape("m2", "z", 0, 10, Source::BLOCK), "cells".to_string()),
    ];
    let found = request_rows(&placed(rows), &cells, &[]);
    let owners: Vec<(i32, &str)> = found
        .owners
        .iter()
        .map(|o| (o.shape, o.row.as_str()))
        .collect();
    assert_eq!(owners, [(0, "taps"), (3, "cells")]);
    assert_eq!(found.shapes.len(), 4);
    assert_eq!(found.shapes[3].source.to_i32(), Source::BLOCK.to_i32());
}

#[test]
fn a_frames_shapes_are_its_rows_own_then_its_rows_of_cells_cells() {
    // Two frames side by side: the left of a tap row and a row of cells,
    // the right of a row of cells alone, which draws no shape of its own.
    // Each frame's shapes are its rows' own, as placement gives them, then
    // its rows of cells' cells', each owned by its row, as `shapes` holds
    // them, which the frames' facing keeps apart.
    let row = |name: &str, frame: &str| Row {
        name: name.to_string(),
        frame: frame.to_string(),
        ..Default::default()
    };
    let frame = |name: &str, rows: &[&str], shapes: Vec<Shape>| Frame {
        name: name.to_string(),
        rows: rows.iter().map(|r| r.to_string()).collect(),
        shapes,
        ..Default::default()
    };
    let tap = shape("m1", "vss", 0, 10, Source::UNKNOWN);
    let rows = Rows {
        rows: vec![
            row("ground", "left"),
            row("stages", "left"),
            row("arrays", "right"),
        ],
        frames: vec![
            Frame {
                cells: vec!["stages".to_string()],
                ..frame("left", &["ground", "stages"], vec![tap.clone()])
            },
            Frame {
                cells: vec!["arrays".to_string()],
                ..frame("right", &["arrays"], Vec::new())
            },
        ],
        shapes: vec![tap.clone()],
        owners: vec![owner(0, "ground")],
        ..Default::default()
    };
    let left_cell = shape("m2", "a", 0, 10, Source::BLOCK);
    let right_cell = shape("m2", "b", 50, 60, Source::BLOCK);
    let cells = vec![
        (right_cell.clone(), "arrays".to_string()),
        (left_cell.clone(), "stages".to_string()),
    ];
    let found = request_rows(&placed(rows), &cells, &[]);
    let shapes: Vec<Vec<(String, i64, i32)>> = (found.frames.iter())
        .map(|f| {
            (f.shapes.iter())
                .map(|s| {
                    let rect = s.rect.as_option().unwrap();
                    (s.net.clone(), rect.x0, s.source.to_i32())
                })
                .collect()
        })
        .collect();
    let block = Source::BLOCK.to_i32();
    assert_eq!(
        shapes,
        [
            vec![("vss".to_string(), 0, 0), ("a".to_string(), 0, block)],
            vec![("b".to_string(), 50, block)],
        ]
    );
    // Its rows of cells, as the placement names them, which the facing
    // reads as such.
    let cells: Vec<&[String]> = found.frames.iter().map(|f| f.cells.as_slice()).collect();
    assert_eq!(cells, [["stages".to_string()], ["arrays".to_string()]]);
    // Each is one of `shapes`, owned by its row, as the facing finds it.
    let owned: Vec<(&Shape, &str)> = (found.owners.iter())
        .map(|o| (&found.shapes[o.shape as usize], o.row.as_str()))
        .collect();
    for (k, f) in found.frames.iter().enumerate() {
        for s in &f.shapes {
            assert!(
                owned
                    .iter()
                    .any(|(owned, row)| *owned == s && f.rows.iter().any(|r| r == row)),
                "frame {k}'s shape {s:?} is owned by a row of its own"
            );
        }
    }
}

#[test]
fn a_contacts_shape_is_its_pins_and_a_pin_given_again_keeps_its_place() {
    let pin = |name: &str, x0: i64| Pin {
        name: name.to_string(),
        shape: MessageField::some(shape("m1", "x", x0, x0 + 10, Source::GENERATED)),
        ..Default::default()
    };
    let rows = Rows {
        rows: vec![Row {
            name: "r".to_string(),
            contacts: vec![Contact {
                name: "c".to_string(),
                shape: MessageField::some(shape("m9", "other", 0, 1, Source::BLOCK)),
                scope: "inner".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        pins: vec![pin("c", 0), pin("d", 50), pin("c", 100)],
        ..Default::default()
    };
    let found = request_rows(&placed(rows), &[], &[]);
    let pins: Vec<(&str, i64)> = found
        .pins
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                p.shape.as_option().unwrap().rect.as_option().unwrap().x0,
            )
        })
        .collect();
    assert_eq!(pins, [("c", 100), ("d", 50)]);
    let contact = &found.rows[0].contacts[0];
    let shape = contact.shape.as_option().unwrap();
    assert_eq!(
        (shape.layer.as_str(), shape.rect.as_option().unwrap().x0),
        ("m1", 100)
    );
    assert_eq!(shape.source.to_i32(), 0);
    assert!(contact.scope.is_empty());
}

#[test]
fn the_objects_are_the_rows_sayings_of_them() {
    // A row's bound, its rail, its contacts' supports and its metal, the
    // later saying replacing one before, each its anchor's row; an object
    // given again keeping its place and taking its last rect.
    let object = |name: &str, x0: i64| Object {
        name: name.to_string(),
        rect: rect(x0, x0 + 10),
        role: object::Role::METAL.into(),
        net: "said".to_string(),
        ..Default::default()
    };
    let rows = Rows {
        rows: vec![Row {
            name: "r".to_string(),
            contacts: vec![Contact {
                name: "c".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        pins: vec![Pin {
            name: "c".to_string(),
            shape: MessageField::some(shape("m1", "vdd", 0, 10, Source::GENERATED)),
            ..Default::default()
        }],
        objects: vec![
            object("row.r", 0),
            object("native.c", 0),
            object("m", 0),
            object("row.r", 7),
        ],
        anchors: vec![Anchor {
            name: "native.c".to_string(),
            row: "r".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut found = placed(rows);
    found.placed_rows = vec![PlacedRow {
        metal: vec![Metal {
            object: "m".to_string(),
            net: "gnd".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }];
    let objects = objects_of(&found);
    let said: Vec<(&str, i64, i32, &str, &str)> = objects
        .iter()
        .map(|o| {
            (
                o.name.as_str(),
                o.rect.as_option().unwrap().x0,
                o.role.to_i32(),
                o.net.as_str(),
                o.row.as_str(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            ("row.r", 7, object::Role::BOUND.to_i32(), "", ""),
            ("native.c", 0, object::Role::SUPPORT.to_i32(), "vdd", "r"),
            ("m", 0, object::Role::METAL.to_i32(), "gnd", ""),
        ]
    );
}

/// A channel of `x0` to `x1` over 0 to 10.
fn channel(x0: i64, x1: i64) -> RectMessage {
    RectMessage {
        x0,
        y0: 0,
        x1,
        y1: 10,
        ..Default::default()
    }
}

/// Records of the matched placement's kinds, as host's are named
/// (rows/matched_tests.rs places host's): three groups, each of two
/// MOSFETs with their nets, cells, rows and gates, and three cells'
/// channels.
fn matched_records() -> (Vec<MatchedGroup>, Vec<PlacedChannels>) {
    let blocks = [
        ("XA/XP", "XA", "r2"),
        ("XP", "XP", "r1"),
        ("XS", "XS", "r3"),
    ];
    let groups = blocks
        .iter()
        .enumerate()
        .map(|(i, &(path, instance, row))| {
            let at = 1000 * i64::try_from(i).expect("an index");
            let members = [format!("{path}/M1"), format!("{path}/M2")];
            MatchedGroup {
                group: format!("{path}/M1+M2"),
                members: members.to_vec(),
                no_unrelated_conductors: i != 1,
                equal_metal_coverage: i == 2,
                held: members
                    .iter()
                    .enumerate()
                    .map(|(j, member)| {
                        let x = at + 300 * i64::try_from(j).expect("an index");
                        MatchedMember {
                            member: member.clone(),
                            nets: vec![format!("{path}/tail"), "in".into(), "vss".into()],
                            instance: instance.into(),
                            row: row.into(),
                            channels: vec![channel(x, x + 100), channel(x + 150, x + 250)],
                            ..Default::default()
                        }
                    })
                    .collect(),
                ..Default::default()
            }
        })
        .collect();
    let channels = blocks
        .iter()
        .enumerate()
        .map(|(i, &(_, instance, row))| {
            let at = 1000 * i64::try_from(i).expect("an index");
            PlacedChannels {
                instance: instance.into(),
                row: row.into(),
                channels: vec![channel(at, at + 100), channel(at + 300, at + 400)],
                ..Default::default()
            }
        })
        .collect();
    (groups, channels)
}

/// The placed blocks' records (rows/matched.rs) reach the request's rows
/// whole, every group and every cell's channels in their order, and come
/// back from the request's message as the placement gave them (the deleted
/// requests_test.py's `RecordsTest`, through `lowered.rows_of`).
#[test]
fn a_requests_rows_carry_the_placed_blocks_records_whole() {
    let (groups, channels) = matched_records();
    let given = Rows {
        matched_groups: groups.clone(),
        placed_channels: channels.clone(),
        ..Default::default()
    };
    let rows = request_rows(&placed(given), &[], &[]);
    assert_eq!(rows.matched_groups, groups);
    assert_eq!(rows.placed_channels, channels);
    let back = Rows::decode_from_slice(&rows.encode_to_vec()).expect("the request's rows decode");
    assert_eq!(back.matched_groups, groups);
    assert_eq!(back.placed_channels, channels);
}

/// The rows' own fingers reach the request's rows as the placement gave
/// them, a dummy's of no name among them, and then its subcells', where they
/// stand.
#[test]
fn a_requests_rows_carry_the_rows_fingers_and_then_the_subcells() {
    let finger = |device: &str, x: i64| DeviceRect {
        device: device.to_string(),
        rect: MessageField::some(RectMessage {
            x0: x,
            y0: 0,
            x1: x + 150,
            y1: 1000,
            ..Default::default()
        }),
        ..Default::default()
    };
    let own = vec![finger("M1", 0), finger("", 400), finger("M2", 800)];
    let subcells = vec![finger("M3", 5000)];
    let given = Placed {
        finger_units: own.clone(),
        ..placed(Rows::default())
    };
    let rows = request_rows(&given, &[], &subcells);
    assert_eq!(rows.fingers, [own, subcells].concat());
}

#[test]
fn checked_site_contact_preserves_exact_site_region_and_metadata() {
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let l_region = CanonicalRegion {
        slabs: vec![
            RegionSlab {
                x0: 0,
                x1: 100,
                y_intervals: vec![YInterval {
                    y0: 0,
                    y1: 300,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RegionSlab {
                x0: 100,
                x1: 400,
                y_intervals: vec![YInterval {
                    y0: 0,
                    y1: 100,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let rows = Rows {
        rows: vec![Row {
            name: "cells".to_string(),
            contacts: vec![Contact {
                name: "cells.X1.in.left".to_string(),
                device: "X1".to_string(),
                terminal: "in".to_string(),
                site_key: "left".to_string(),
                checked_site: true,
                site_region: MessageField::some(l_region.clone()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        pins: vec![Pin {
            name: "cells.X1.in.left".to_string(),
            shape: MessageField::some(shape("m1", "in", 0, 400, Source::BLOCK)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = request_rows(&placed(rows), &[], &[]);
    let c = &found.rows[0].contacts[0];
    assert!(c.checked_site);
    assert_eq!(c.device, "X1");
    assert_eq!(c.terminal, "in");
    assert_eq!(c.site_key, "left");
    assert_eq!(c.site_region.as_option(), Some(&l_region));
}
