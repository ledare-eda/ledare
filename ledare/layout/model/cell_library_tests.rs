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

/// The old cell.py's `recorded`: its message and its fingerprint.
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
        "9ec3a87271f3a673e8ffb3e478f0debed78273ea68a06f8d5c78f259f3a038fa"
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

/// Bytes that end within a field, or a field of a wire type that
/// cell.proto has none of, aren't a message.
#[test]
fn malformed_bytes_are_refused() {
    assert_eq!(canonical(&[0x12, 0x05, 0x0a]), Err(Malformed));
    assert_eq!(canonical(&[0x0b]), Err(Malformed));
    assert_eq!(canonical(&[0x80]), Err(Malformed));
    assert_eq!(fingerprint(&[0x12, 0x02, 0x0a, 0x09], &[]), Err(Malformed));
}
