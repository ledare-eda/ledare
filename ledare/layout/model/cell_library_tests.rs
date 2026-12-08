// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's encoding, against the old cell.py's (scratch/library_oracle.py,
//! run before the port): each cell's message, its fingerprint and a
//! library's bytes, as the Python wrote them; and its wire format's edges.

use super::*;

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

/// The old cell.py's `plain`: its message and its fingerprint.
#[test]
fn plain_is_the_pythons() {
    let shapes: Vec<Shape<'_>> = vec![];
    let placements: Vec<Placement<'_>> = vec![];
    let pins: Vec<Pin<'_>> = vec![];
    let message = cell("plain", &drawn(&shapes, &placements, &pins), &bytes(""));
    assert_eq!(message, bytes("0a05706c61696e1200"));
    assert_eq!(
        fingerprint(&message, &[]).unwrap(),
        "7ebb2b8dd9d8a740dd9cb289b0565626ea5863cb35f695f9afa31c4be9686d73"
    );
}

/// The old cell.py's `drawn`: its message and its fingerprint.
#[test]
fn drawn_is_the_pythons() {
    let shapes: Vec<Shape<'_>> = vec![
        Shape {
            layer: "met2",
            net: "n",
            rect: Rect {
                x0: -1099511627776,
                y0: -5,
                x1: 1099511627776,
                y1: 5,
            },
            source: 0,
            relaxed_strip: false,
            scope: "",
        },
        Shape {
            layer: "met2",
            net: "n",
            rect: Rect {
                x0: -1099511627776,
                y0: -5,
                x1: 1099511627776,
                y1: 5,
            },
            source: 0,
            relaxed_strip: true,
            scope: "",
        },
        Shape {
            layer: "métal",
            net: "net·ü",
            rect: Rect {
                x0: 1,
                y0: 2,
                x1: 3,
                y1: 4,
            },
            source: 1,
            relaxed_strip: false,
            scope: "XA/XB",
        },
        Shape {
            layer: "li",
            net: "",
            rect: Rect {
                x0: 0,
                y0: 0,
                x1: 1,
                y1: 1,
            },
            source: 7,
            relaxed_strip: false,
            scope: "",
        },
        Shape {
            layer: "li",
            net: "",
            rect: Rect {
                x0: 0,
                y0: 0,
                x1: 1,
                y1: 1,
            },
            source: -3,
            relaxed_strip: false,
            scope: "",
        },
    ];
    let placements: Vec<Placement<'_>> = vec![];
    let pins: Vec<Pin<'_>> = vec![
        Pin {
            net: "n",
            layer: "met2",
            rect: Rect {
                x0: -5,
                y0: -5,
                x1: 5,
                y1: 5,
            },
            scope: "XP",
        },
        Pin {
            net: "",
            layer: "",
            rect: Rect {
                x0: -1,
                y0: -1,
                x1: 0,
                y1: 0,
            },
            scope: "",
        },
    ];
    let message = cell("drawn", &drawn(&shapes, &placements, &pins), &bytes(""));
    assert_eq!(
        message,
        bytes(
            "0a05647261776e12ea010a2a0a046d65743212016e1a1f088080808080e0ffffff0110fbffffffffffffffff011880808080802020050a2c0a046d65743212016e1a1f088080808080e0ffffff0110fbffffffffffffffff0118808080808020200528010a240a066dc3a974616c12076e6574c2b7c3bc1a0808011002180320042001320558412f58420a0c0a026c691a041801200120070a150a026c691a041801200120fdffffffffffffffff011a290a016e12046d6574321a1a08fbffffffffffffffff0110fbffffffffffffffff0118052005220258501a181a1608ffffffffffffffffff0110ffffffffffffffffff01"
        )
    );
    assert_eq!(
        fingerprint(&message, &[]).unwrap(),
        "4a86436cd929d84c2f0753d2195a6f53deb5657e9594491ca631b6f377ec704f"
    );
}

/// The old cell.py's `placing`: its message and its fingerprint.
#[test]
fn placing_is_the_pythons() {
    let shapes: Vec<Shape<'_>> = vec![Shape {
        layer: "met1",
        net: "z",
        rect: Rect {
            x0: 0,
            y0: 0,
            x1: 1,
            y1: 1,
        },
        source: 0,
        relaxed_strip: false,
        scope: "",
    }];
    let placements: Vec<Placement<'_>> = vec![
        Placement {
            name: "X0",
            cell: "leaf",
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
        },
        Placement {
            name: "X1",
            cell: "leaf",
            x: -1000,
            y: 8589934592,
            rotation: 90,
            mirror: true,
        },
        Placement {
            name: "X2",
            cell: "leaf",
            x: 5,
            y: -7,
            rotation: 180,
            mirror: false,
        },
        Placement {
            name: "X3",
            cell: "leaf",
            x: -1,
            y: -1,
            rotation: 270,
            mirror: true,
        },
    ];
    let pins: Vec<Pin<'_>> = vec![];
    let message = cell("placing", &drawn(&shapes, &placements, &pins), &bytes(""));
    assert_eq!(
        message,
        bytes(
            "0a07706c6163696e671281010a0f0a046d65743112017a1a0418012001120a0a02583012046c656166121f0a02583112046c6561661898f8ffffffffffffff01208080808020285a3001121a0a02583212046c656166180520f9ffffffffffffffff0128b40112250a02583312046c65616618ffffffffffffffffff0120ffffffffffffffffff01288e023001"
        )
    );
    assert_eq!(
        fingerprint(
            &message,
            &[
                "386b125300a730b2181802c16fcb34f442ea9fd34bea78f65a13e4661c5940bd",
                "386b125300a730b2181802c16fcb34f442ea9fd34bea78f65a13e4661c5940bd",
                "386b125300a730b2181802c16fcb34f442ea9fd34bea78f65a13e4661c5940bd",
                "386b125300a730b2181802c16fcb34f442ea9fd34bea78f65a13e4661c5940bd"
            ]
        )
        .unwrap(),
        "14fd0b52abd7a44b9c3144da72dc7567bdf855181b48fdf9b946cd2199eb233f"
    );
}

/// The old cell.py's `recorded`: its message and its fingerprint, which
/// reads nothing of the records' field 15, the layers that a block left
/// open, reserved since that statement went, which the message still holds.
#[test]
fn recorded_is_the_pythons() {
    let shapes: Vec<Shape<'_>> = vec![
        Shape {
            layer: "met1",
            net: "b",
            rect: Rect {
                x0: 0,
                y0: 0,
                x1: 10,
                y1: 10,
            },
            source: 0,
            relaxed_strip: false,
            scope: "",
        },
        Shape {
            layer: "met1",
            net: "a",
            rect: Rect {
                x0: 0,
                y0: 0,
                x1: 5,
                y1: 5,
            },
            source: 0,
            relaxed_strip: false,
            scope: "",
        },
        Shape {
            layer: "met1",
            net: "a",
            rect: Rect {
                x0: 0,
                y0: 0,
                x1: 10,
                y1: 10,
            },
            source: 2,
            relaxed_strip: false,
            scope: "",
        },
    ];
    let placements: Vec<Placement<'_>> = vec![];
    let pins: Vec<Pin<'_>> = vec![];
    let message = cell(
        "recorded",
        &drawn(&shapes, &placements, &pins),
        &bytes(
            "22190a034d443252120a01641201671a01732201622a046e66657422190a034d443152120a01641201671a01732201622a046e666574720f0a016112046d6574311a04726f77737a110a046d6574330a046d65743112037768797a0f0a046d6574310a001205616761696e800101aa01020103b2010c0a024332105a220418012001b201090a024331108e021801c00101",
        ),
    );
    assert_eq!(
        message,
        bytes(
            "0a087265636f7264656412c6010a0f0a046d6574311201621a04180a200a0a0f0a046d6574311201611a04180520050a110a046d6574311201611a04180a200a200222190a034d443252120a01641201671a01732201622a046e66657422190a034d443152120a01641201671a01732201622a046e666574720f0a016112046d6574311a04726f77737a110a046d6574330a046d65743112037768797a0f0a046d6574310a001205616761696e800101aa01020103b2010c0a024332105a220418012001b201090a024331108e021801c00101"
        )
    );
    assert_eq!(
        fingerprint(&message, &[]).unwrap(),
        "46c74e4293e568a5a0a8fba804d3929ca8d38a34fca9b6b523dedb4abff4e18f"
    );
}

/// The old cell.py's `external`: its message and its fingerprint.
#[test]
fn external_is_the_pythons() {
    let shapes: Vec<Shape<'_>> = vec![];
    let placements: Vec<Placement<'_>> = vec![];
    let pins: Vec<Pin<'_>> = vec![];
    assert!(shapes.is_empty() && placements.is_empty());
    let message = external("external", &bytes("0001474453"), "external", &pins);
    assert_eq!(
        message,
        bytes("0a0865787465726e616c1a110a050001474453120865787465726e616c")
    );
    assert_eq!(
        fingerprint(&message, &[]).unwrap(),
        "0586905ecf1a7219161b44a2f5229660b96d88e04380967b346e7c9c424ce3b3"
    );
}

/// The old cell.py's `external_pinned`: its message and its fingerprint.
#[test]
fn external_pinned_is_the_pythons() {
    let shapes: Vec<Shape<'_>> = vec![];
    let placements: Vec<Placement<'_>> = vec![];
    let pins: Vec<Pin<'_>> = vec![Pin {
        net: "p",
        layer: "met1",
        rect: Rect {
            x0: 0,
            y0: 0,
            x1: 1,
            y1: 1,
        },
        scope: "",
    }];
    assert!(shapes.is_empty() && placements.is_empty());
    let message = external("external_pinned", &bytes("6279746573"), "other", &pins);
    assert_eq!(
        message,
        bytes(
            "0a0f65787465726e616c5f70696e6e65641a1f0a05627974657312056f746865721a0f0a017012046d6574311a0418012001"
        )
    );
    assert_eq!(
        fingerprint(&message, &[]).unwrap(),
        "2c60fe9b3ae948d8ea64967f4b6fe42f1c7adf2b5074742d93a55b09f809f0bf"
    );
}

/// The old cell.py's `unnamed`: its message and its fingerprint.
#[test]
fn unnamed_is_the_pythons() {
    let shapes: Vec<Shape<'_>> = vec![];
    let placements: Vec<Placement<'_>> = vec![];
    let pins: Vec<Pin<'_>> = vec![];
    let message = cell("", &drawn(&shapes, &placements, &pins), &bytes(""));
    assert_eq!(message, bytes("1200"));
    assert_eq!(
        fingerprint(&message, &[]).unwrap(),
        "08da7c45cb204377e7e42249cda5713fa865116ddbb4cb5a1949b2e5b438a6ab"
    );
}

/// The old cell.py's library of three cells of one name, drawn along
/// different paths, whose shapes' sources it merges: generated below
/// unknown below a block's.
#[test]
fn a_librarys_sources_are_merged_as_the_pythons() {
    let mut sources = Sources::default();
    let shapes_0: Vec<Shape<'_>> = vec![];
    let placements_0: Vec<Placement<'_>> = vec![
        Placement {
            name: "XA",
            cell: "leaf",
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
        },
        Placement {
            name: "XB",
            cell: "leaf",
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
        },
        Placement {
            name: "XC",
            cell: "leaf",
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
        },
    ];
    let pins_0: Vec<Pin<'_>> = vec![];
    sources.add("top", &shapes_0).unwrap();
    let shapes_1: Vec<Shape<'_>> = vec![
        Shape {
            layer: "met1",
            net: "a",
            rect: Rect {
                x0: 0,
                y0: 0,
                x1: 100,
                y1: 50,
            },
            source: 1,
            relaxed_strip: false,
            scope: "",
        },
        Shape {
            layer: "poly",
            net: "",
            rect: Rect {
                x0: -200,
                y0: -10,
                x1: -50,
                y1: 40,
            },
            source: 1,
            relaxed_strip: false,
            scope: "",
        },
        Shape {
            layer: "diff",
            net: "s",
            rect: Rect {
                x0: 10,
                y0: 10,
                x1: 20,
                y1: 20,
            },
            source: 2,
            relaxed_strip: false,
            scope: "X1",
        },
    ];
    let placements_1: Vec<Placement<'_>> = vec![];
    let pins_1: Vec<Pin<'_>> = vec![Pin {
        net: "a",
        layer: "met1",
        rect: Rect {
            x0: 0,
            y0: 0,
            x1: 20,
            y1: 50,
        },
        scope: "",
    }];
    sources.add("leaf", &shapes_1).unwrap();
    let shapes_2: Vec<Shape<'_>> = vec![
        Shape {
            layer: "met1",
            net: "a",
            rect: Rect {
                x0: 0,
                y0: 0,
                x1: 100,
                y1: 50,
            },
            source: 0,
            relaxed_strip: false,
            scope: "",
        },
        Shape {
            layer: "poly",
            net: "",
            rect: Rect {
                x0: -200,
                y0: -10,
                x1: -50,
                y1: 40,
            },
            source: 1,
            relaxed_strip: false,
            scope: "",
        },
        Shape {
            layer: "diff",
            net: "s",
            rect: Rect {
                x0: 10,
                y0: 10,
                x1: 20,
                y1: 20,
            },
            source: 2,
            relaxed_strip: false,
            scope: "X1",
        },
    ];
    sources.add("leaf", &shapes_2).unwrap();
    let shapes_3: Vec<Shape<'_>> = vec![
        Shape {
            layer: "met1",
            net: "a",
            rect: Rect {
                x0: 0,
                y0: 0,
                x1: 100,
                y1: 50,
            },
            source: 2,
            relaxed_strip: false,
            scope: "",
        },
        Shape {
            layer: "poly",
            net: "",
            rect: Rect {
                x0: -200,
                y0: -10,
                x1: -50,
                y1: 40,
            },
            source: 1,
            relaxed_strip: false,
            scope: "",
        },
        Shape {
            layer: "diff",
            net: "s",
            rect: Rect {
                x0: 10,
                y0: 10,
                x1: 20,
                y1: 20,
            },
            source: 2,
            relaxed_strip: false,
            scope: "X1",
        },
    ];
    sources.add("leaf", &shapes_3).unwrap();
    // The library's cells, by name, the first of each name met, each
    // shape's source the merged one.
    let merged_1: Vec<Shape<'_>> = shapes_1
        .iter()
        .map(|s| Shape {
            source: sources.merged("leaf", s).unwrap(),
            ..*s
        })
        .collect();
    let merged_0: Vec<Shape<'_>> = shapes_0
        .iter()
        .map(|s| Shape {
            source: sources.merged("top", s).unwrap(),
            ..*s
        })
        .collect();
    let found = library(
        &[
            cell(
                "leaf",
                &drawn(&merged_1, &placements_1, &pins_1),
                &bytes(""),
            ),
            cell("top", &drawn(&merged_0, &placements_0, &pins_0), &bytes("")),
        ],
        "top",
        "gf180mcuD",
    );
    assert_eq!(
        found,
        bytes(
            "0a760a046c656166126e0a110a046d6574311201611a041864203220020a2d0a04706f6c791a2308b8feffffffffffffff0110f6ffffffffffffffff0118ceffffffffffffffff01202820010a190a04646966661201731a08080a100a181420142002320258311a0f0a016112046d6574311a04181420320a2b0a03746f701224120a0a02584112046c656166120a0a02584212046c656166120a0a02584312046c6561661203746f701a0967663138306d637544"
        )
    );
}

/// A source outside `Shape.Source`'s three, which cell.py's priority of
/// sources doesn't have: its KeyError, `KeyError(9)`.
#[test]
fn a_source_outside_the_three_is_refused() {
    let rect = Rect {
        x0: 0,
        y0: 0,
        x1: 1,
        y1: 1,
    };
    let found = Shape {
        layer: "met1",
        net: "",
        rect,
        source: 9,
        relaxed_strip: false,
        scope: "",
    };
    assert_eq!(
        Sources::default().add("unknown", &[found]),
        Err(UnknownSource(9))
    );
}

/// A negative int is its 64-bit two's complement, ten bytes, an int32's
/// sign-extended, as protobuf writes them; zero and false are left out.
#[test]
fn negative_ints_are_ten_bytes_and_defaults_are_left_out() {
    let mut out = Vec::new();
    int64_field(&mut out, 1, -1);
    assert_eq!(out, [8, 255, 255, 255, 255, 255, 255, 255, 255, 255, 1]);
    let mut out = Vec::new();
    int32_field(&mut out, 5, -90);
    assert_eq!(out.len(), 11);
    let mut out = Vec::new();
    int64_field(&mut out, 1, 0);
    bool_field(&mut out, 2, false);
    text_field(&mut out, 3, b"");
    assert!(out.is_empty());
}

/// A shape's identity is its message without its source, whatever else
/// it holds.
#[test]
fn a_shapes_identity_leaves_out_its_source() {
    let rect = Rect {
        x0: -1,
        y0: 0,
        x1: 1,
        y1: 2,
    };
    let with = Shape {
        layer: "met1",
        net: "n",
        rect,
        source: 2,
        relaxed_strip: true,
        scope: "X",
    };
    let without = Shape { source: 0, ..with };
    assert_eq!(
        shape_identity(&shape(&with, true)).unwrap(),
        shape(&without, true)
    );
    assert_eq!(
        shape_identity(&shape(&with, true)).unwrap(),
        shape(&with, false)
    );
}

/// A cell's strips (`Geometry.strips`, field 27) stand in its canonical
/// form after its turned devices (22), as protobuf writes its fields in
/// their numbers' order, each as it is and in its order, their frames' left
/// to right: so the same strips in another order are another fingerprint,
/// and a cell without them another again.
#[test]
fn strips_are_kept_in_their_order_after_the_turned_devices() {
    // FillStrip { frame: "a" } and { frame: "b" }, each as field 27, and a
    // TurnedDevice { device: "C" } as field 22.
    let a = [0xda, 0x01, 0x03, 0x0a, 0x01, 0x61];
    let b = [0xda, 0x01, 0x03, 0x0a, 0x01, 0x62];
    let turned = [0xb2, 0x01, 0x03, 0x0a, 0x01, 0x43];
    let records = [&a[..], &turned, &b].concat();
    let message = cell("framed", &[], &records);
    assert_eq!(
        canonical(&message).unwrap(),
        cell("framed", &[], &[&turned[..], &a, &b].concat())
    );
    let swapped = cell("framed", &[], &[&b[..], &turned, &a].concat());
    let none = cell("framed", &[], &turned);
    let found = fingerprint(&message, &[]).unwrap();
    assert_ne!(found, fingerprint(&swapped, &[]).unwrap());
    assert_ne!(found, fingerprint(&none, &[]).unwrap());
}

/// Bytes that end within a field, or a field of a wire type that
/// cell.proto has none of, aren't a message.
#[test]
fn malformed_bytes_are_refused() {
    assert_eq!(canonical(&[0x12, 0x05, 0x0a]), Err(Malformed));
    assert_eq!(canonical(&[0x0b]), Err(Malformed));
    assert_eq!(canonical(&[0x80]), Err(Malformed));
    assert_eq!(fingerprint(&[0x12, 0x02, 0x0a, 0x09], &[]), Err(Malformed));
}

/// A library that the crate writes reads back as it was written: each
/// cell's name and body, its drawing field by field, its records left to
/// cell.py, and the GDS of one drawn elsewhere.
#[test]
fn a_library_reads_back_as_it_was_written() {
    let rect = Rect {
        x0: -(1 << 40),
        y0: -5,
        x1: 1 << 40,
        y1: 5,
    };
    let shapes = [
        Shape {
            layer: "met2",
            net: "n·ü",
            rect,
            source: 2,
            relaxed_strip: true,
            scope: "XA/XB",
        },
        Shape {
            layer: "li",
            net: "",
            rect,
            source: -3,
            relaxed_strip: false,
            scope: "",
        },
    ];
    let placements = [Placement {
        name: "X1",
        cell: "leaf",
        x: -7,
        y: 1 << 33,
        rotation: 270,
        mirror: true,
    }];
    let pins = [Pin {
        net: "a",
        layer: "met1",
        rect,
        scope: "",
    }];
    // `top_to_bottom`, field 16, true: a record.
    let records = [0x80, 0x01, 0x01];
    let written = library(
        &[
            cell("top", &drawn(&shapes, &placements, &pins), &records),
            external("leaf", b"GDS", "other", &pins),
            cell("", &[], &[]),
        ],
        "top",
        "gf180mcuD",
    );
    let mut bodies = Vec::new();
    let read = read_library(&written, &mut bodies).unwrap();
    assert_eq!((read.top, read.pdk), ("top", "gf180mcuD"));
    assert_eq!(read.cells.len(), 3);
    assert_eq!(read.cells[0].name, "top");
    let BodyRead::Drawn {
        shapes: read_shapes,
        placements: read_placements,
        pins: read_pins,
    } = &read.cells[0].body
    else {
        panic!("a drawn cell");
    };
    assert_eq!(read_shapes, &shapes);
    assert_eq!(read_placements, &placements);
    assert_eq!(read_pins, &pins);
    let BodyRead::Elsewhere {
        gds,
        in_gds,
        pins: elsewhere,
    } = &read.cells[1].body
    else {
        panic!("a cell drawn elsewhere");
    };
    assert_eq!((*gds, *in_gds), (&b"GDS"[..], "other"));
    assert_eq!(elsewhere, &pins);
    let BodyRead::Drawn { shapes, .. } = &read.cells[2].body else {
        panic!("an empty cell drawn here");
    };
    assert!(shapes.is_empty());
}

/// Of a cell's body, a oneof, the member set last is read, and a message
/// field met twice is the two merged, as protobuf reads them.
#[test]
fn a_oneofs_last_member_is_read_and_a_message_met_twice_merges() {
    let mut message = Vec::new();
    delimited(&mut message, CELL_GEOMETRY, &[]);
    delimited(&mut message, CELL_EXTERNAL, &[0x12, 0x01, b'a']);
    let written = library(&[message], "", "");
    let mut bodies = Vec::new();
    let read = read_library(&written, &mut bodies).unwrap();
    assert!(matches!(
        read.cells[0].body,
        BodyRead::Elsewhere { in_gds: "a", .. }
    ));
    // A shape whose rect comes in two pieces, x0 and then x1, reads as one.
    let mut shape = Vec::new();
    delimited(&mut shape, 3, &[0x08, 0x02]);
    delimited(&mut shape, 3, &[0x18, 0x07]);
    let mut geometry = Vec::new();
    delimited(&mut geometry, GEOMETRY_SHAPES, &shape);
    let written = library(&[cell("c", &geometry, &[])], "c", "");
    let read = read_library(&written, &mut bodies).unwrap();
    let BodyRead::Drawn { shapes, .. } = &read.cells[0].body else {
        panic!("a drawn cell");
    };
    assert_eq!(
        shapes[0].rect,
        Rect {
            x0: 2,
            y0: 0,
            x1: 7,
            y1: 0
        }
    );
}

/// A field that protobuf keeps unknown is skipped, as protobuf skips it: of
/// a number that the message has no field of, of another wire type than its
/// field's, or a group, with groups in it, at the library, the cell and its
/// geometry, whose records it leaves to cell.py.
#[test]
fn unknown_fields_are_skipped_as_protobuf_skips_them() {
    let record = [0x80, 0x01, 0x01];
    let mut geometry = vec![0x0d, 1, 2, 3, 4, 0x10, 0x05];
    geometry.extend_from_slice(&record);
    let mut message = Vec::new();
    text_field(&mut message, CELL_NAME, b"c");
    // The body, as a varint, which isn't a body; then the geometry.
    message.extend_from_slice(&[0x10, 0x01]);
    delimited(&mut message, CELL_GEOMETRY, &geometry);
    let mut written = library(&[message], "", "");
    // The top's name as a varint, the PDK's as a fixed32, and a group of
    // field 9 holding a varint and a group of field 10.
    written.extend_from_slice(&[0x10, 0x01, 0x1d, 1, 2, 3, 4]);
    written.extend_from_slice(&[0x4b, 0x08, 0x01, 0x53, 0x54, 0x4c]);
    text_field(&mut written, LIBRARY_TOP, b"c");
    let mut bodies = Vec::new();
    let read = read_library(&written, &mut bodies).unwrap();
    assert_eq!((read.top, read.pdk), ("c", ""));
    assert_eq!(read.cells.len(), 1);
    assert_eq!(read.cells[0].name, "c");
    let BodyRead::Drawn {
        shapes,
        placements,
        pins,
    } = &read.cells[0].body
    else {
        panic!("a drawn cell");
    };
    assert!(shapes.is_empty() && placements.is_empty() && pins.is_empty());
}

/// A name that counts the comparisons that find it equal to another,
/// as a scan of the instances before it would make one per instance.
struct Counted<'a>(u64, &'a std::cell::Cell<usize>);

impl PartialEq for Counted<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.1.set(self.1.get() + 1);
        self.0 == other.0
    }
}

impl Eq for Counted<'_> {}

impl std::hash::Hash for Counted<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

/// A cell placing 100,000 instances compares fewer names than it places,
/// those whose hashes look alike, where `Cell.place`'s reading of the
/// instances before it would compare about five billion; a name placed
/// again is found.
#[test]
fn a_wide_cells_names_are_found_by_their_hash() {
    let compared = std::cell::Cell::new(0);
    let mut names = Names::default();
    for name in 0..100_000 {
        assert!(names.place(Counted(name, &compared)));
    }
    assert!(compared.get() < 100_000, "{} comparisons", compared.get());
    assert!(!names.place(Counted(99_999, &compared)));
    assert!(!names.place(Counted(0, &compared)));
}

/// A str that isn't UTF-8, a length past the message's end, the end of a
/// group never begun, or a wire type that there isn't, isn't a library
/// that protobuf wrote.
#[test]
fn a_library_that_protobuf_wouldnt_write_is_refused() {
    let mut bodies = Vec::new();
    for malformed in [
        &[0x12, 0x01, 0xff][..],
        &[0x12, 0x05, b'a'],
        &[0x14],
        &[0x4b, 0x08, 0x01],
        &[0x4b, 0x5c, 0x4c],
        &[0x0f, 0x00],
    ] {
        assert_eq!(read_library(malformed, &mut bodies).unwrap_err(), Malformed);
    }
}
