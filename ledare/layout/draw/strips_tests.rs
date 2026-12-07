// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The strips' axis heights (strips.rs), on rows, graphs and drawings made
//! by hand (the seams' tests are draw_rows/strip_edges_tests.rs): a height
//! that the sources agree on, refused with each source named where they
//! don't or where there is none, or where two statements stand about two
//! heights; and each source read where the rows finally stand or the
//! lowering drew.

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect as RectMessage, Shape};
use expansion_rust_proto::ledare::stick::{AxisHeight, Expanded, RowPair};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::correspondence::{Axis, Transform};
use graph_rust_proto::ledare::routing::{Boundary, Correspondence, Graph, Node, Pair, Pin};
use lowering_rust_proto::ledare::lowering::{Drawn, DrawnPoint};
use placed_rust_proto::ledare::rows::{Contact, Owner, Pin as RowsPin, Row, Rows};

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> RectMessage {
    RectMessage {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn shape(net: &str, r: RectMessage) -> Shape {
    Shape {
        layer: "m1".to_string(),
        net: net.to_string(),
        rect: MessageField::some(r),
        ..Default::default()
    }
}

fn source(what: &str, twice: i128) -> Source {
    Source {
        what: what.to_string(),
        twice,
    }
}

fn axis(statement: &str, start: u32) -> AxisHeight {
    AxisHeight {
        statement: statement.to_string(),
        start,
        ..Default::default()
    }
}

/// A height that every source of every statement gives is the frame's.
#[test]
fn sources_that_agree_give_the_height() {
    let first = axis("core.mirror_y(...)", 10);
    let second = axis("core.mirror_y(nets = ...)", 40);
    let heights = vec![
        (
            &first,
            vec![
                source("the rail tie, its own image", 1005),
                source("rows", 1005),
            ],
        ),
        (&second, vec![source("the rail tie, its own image", 1005)]),
    ];
    assert_eq!(height("core", &heights), Ok(1005));
}

/// A statement with no source is refused at its place, naming the frame.
#[test]
fn a_statement_with_no_source_is_refused() {
    let alone = axis("logic.mirror_y(nets = schematic())", 17);
    let found = height("logic", &[(&alone, Vec::new())]).unwrap_err();
    assert_eq!(found.at, 17);
    assert!(
        found.words.starts_with(
            "logic.mirror_y(nets = schematic()) asks for the frame `logic`'s fill mirrored top \
             to bottom, but nothing establishes the height about which"
        ),
        "{}",
        found.words
    );
}

/// Sources of one statement that give two heights are refused, each named
/// with its height, halved, a half nm among them.
#[test]
fn sources_that_disagree_are_refused_naming_each() {
    let caps = axis("caps.mirror_y(nets = schematic())", 3);
    let heights = vec![(
        &caps,
        vec![
            source("the rail tie, its own image", 2000),
            source(
                "the midpoint of the rows c1 and c2, each other's images",
                2205,
            ),
        ],
    )];
    let found = height("caps", &heights).unwrap_err();
    assert_eq!(found.at, 3);
    assert!(
        found.words.contains(
            "gives 2 heights: the rail tie, its own image at y = 1000 nm, the midpoint of the \
             rows c1 and c2, each other's images at y = 1102.5 nm"
        ),
        "{}",
        found.words
    );
}

/// Two statements of one frame that stand about two heights are refused at
/// the second, naming both.
#[test]
fn two_statements_about_two_heights_are_refused() {
    let first = axis("f.mirror_y(nets = {\"a\": \"b\"})", 5);
    let second = axis("f.mirror_y(nets = {\"c\": \"d\"})", 50);
    let heights = vec![
        (&first, vec![source("one", 100)]),
        (&second, vec![source("other", 140)]),
    ];
    let found = height("f", &heights).unwrap_err();
    assert_eq!(found.at, 50);
    assert_eq!(
        found.words,
        "the frame `f`'s statements ask for its fill mirrored top to bottom about two heights: \
         f.mirror_y(nets = {\"a\": \"b\"}) about y = 50 nm, and f.mirror_y(nets = {\"c\": \"d\"}) \
         about y = 70 nm; a frame's fill is mirrored about one"
    );
}

#[test]
fn halves_are_written_exactly() {
    assert_eq!(halved(4), "2");
    assert_eq!(halved(5), "2.5");
    assert_eq!(halved(-5), "-2.5");
    assert_eq!(halved(0), "0");
}

/// The rows as a frame stands them: a rail `tie` at 990..1010, a row `c1`
/// above it whose netted shapes span 1100..1500 and a marker beyond them,
/// and a row `c2` below it spanning 500..900; and two pins.
fn rows() -> Rows {
    Rows {
        rows: vec![
            Row {
                name: "tie".to_string(),
                rail: MessageField::some(Contact {
                    name: "tie.rail".to_string(),
                    shape: MessageField::some(shape("vss", rect(0, 990, 900, 1010))),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Row {
                name: "c1".to_string(),
                ..Default::default()
            },
            Row {
                name: "c2".to_string(),
                ..Default::default()
            },
        ],
        shapes: vec![
            shape("outn", rect(0, 1100, 400, 1500)),
            shape("", rect(0, 1000, 400, 1600)),
            shape("outp", rect(0, 500, 400, 900)),
        ],
        owners: vec![
            Owner {
                shape: 0,
                row: "c1".to_string(),
                ..Default::default()
            },
            Owner {
                shape: 1,
                row: "c1".to_string(),
                ..Default::default()
            },
            Owner {
                shape: 2,
                row: "c2".to_string(),
                ..Default::default()
            },
        ],
        pins: vec![
            RowsPin {
                name: "upper.d".to_string(),
                shape: MessageField::some(shape("a", rect(0, 1200, 10, 1260))),
                ..Default::default()
            },
            RowsPin {
                name: "lower.d".to_string(),
                shape: MessageField::some(shape("b", rect(0, 740, 10, 800))),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn pin(name: &str, source: &str) -> Node {
    Node {
        kind: Some(Kind::Pin(Box::new(Pin {
            name: name.to_string(),
            source: source.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn pair(first: &str, second: &str) -> Pair {
    Pair {
        first: first.to_string(),
        second: second.to_string(),
        ..Default::default()
    }
}

/// A rail's source is its window's centre; a pair of rows', the midpoint
/// of their netted shapes, a marker aside; a correspondence's, the
/// midpoint of its `about` pins' windows where the rows place them.
#[test]
fn each_source_is_read_where_the_rows_stand() {
    let expanded = Expanded {
        graph: MessageField::some(Graph {
            nodes: vec![pin("p", "upper.d"), pin("q", "lower.d")],
            correspondences: vec![Correspondence {
                name: "caps.mirror_y(...)".to_string(),
                pairs: vec![pair("p", "q")],
                about: MessageField::some(pair("p", "q")),
                transform: EnumValue::from(Transform::MIRROR_Y),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let axis = AxisHeight {
        statement: "caps.mirror_y(...)".to_string(),
        correspondence: "caps.mirror_y(...)".to_string(),
        rails: vec!["tie".to_string()],
        images: vec![RowPair {
            upper: "c1".to_string(),
            lower: "c2".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = sources(&axis, &expanded, &Drawn::default(), &rows()).unwrap();
    assert_eq!(
        found,
        vec![
            source(
                "the correspondence caps.mirror_y(...)'s centre, between the pins p and q",
                2000
            ),
            source(
                "the midpoint of the rows c1 and c2, each other's images",
                2000
            ),
            source("the rail tie, its own image", 2000),
        ]
    );
}

/// A boundary node at the cell's edge on `side`.
fn edge(name: &str, side: Side) -> Node {
    Node {
        kind: Some(Kind::Boundary(Box::new(Boundary {
            name: name.to_string(),
            side: EnumValue::from(side),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A correspondence whose centre is free across the lines gives the height
/// about which the lowering drew each of its pairs, each height once: a pair
/// with a boundary at the top or bottom edge aside, whose height is the
/// edge's, but not one at the left or right edge, which the lowering holds
/// about the centre in height, as the pair of a right-edge boundary with
/// itself here.
#[test]
fn a_free_centre_is_read_of_the_lowerings_points() {
    let expanded = Expanded {
        graph: MessageField::some(Graph {
            nodes: vec![
                edge("top", Side::TOP),
                edge("bottom", Side::BOTTOM),
                edge("right", Side::RIGHT),
            ],
            correspondences: vec![Correspondence {
                name: "x.mirror_y(...)".to_string(),
                pairs: vec![
                    pair("a", "b"),
                    pair("c", "c"),
                    pair("top", "bottom"),
                    pair("right", "right"),
                ],
                about: MessageField::some(pair("p", "q")),
                transform: EnumValue::from(Transform::MIRROR_Y),
                free: vec![EnumValue::from(Axis::Y)],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let point = |name: &str, y: i64| DrawnPoint {
        name: name.to_string(),
        x: 0,
        y,
        ..Default::default()
    };
    let drawn = Drawn {
        points: vec![
            point("a", 300),
            point("b", 705),
            point("c", 502),
            point("right", 490),
        ],
        ..Default::default()
    };
    let axis = AxisHeight {
        correspondence: "x.mirror_y(...)".to_string(),
        ..Default::default()
    };
    let found = sources(&axis, &expanded, &drawn, &Rows::default()).unwrap();
    assert_eq!(
        found,
        vec![
            source(
                "the correspondence x.mirror_y(...)'s free centre, of a and b",
                1005
            ),
            source(
                "the correspondence x.mirror_y(...)'s free centre, of c and c",
                1004
            ),
            source(
                "the correspondence x.mirror_y(...)'s free centre, of right and right",
                980
            ),
        ]
    );
}

/// A free centre whose only pair is a right-edge boundary with itself gives
/// its height, as the lowering holds it: the boundary's own image across
/// the axis, its height the centre's.
#[test]
fn a_free_centre_of_a_side_boundary_alone_is_its_height() {
    let expanded = Expanded {
        graph: MessageField::some(Graph {
            nodes: vec![edge("vss.right", Side::RIGHT)],
            correspondences: vec![Correspondence {
                name: "edge_axis".to_string(),
                pairs: vec![pair("vss.right", "vss.right")],
                transform: EnumValue::from(Transform::MIRROR_Y),
                free: vec![EnumValue::from(Axis::Y)],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let drawn = Drawn {
        points: vec![DrawnPoint {
            name: "vss.right".to_string(),
            x: 9000,
            y: 2870,
            ..Default::default()
        }],
        ..Default::default()
    };
    let axis = AxisHeight {
        correspondence: "edge_axis".to_string(),
        ..Default::default()
    };
    let found = sources(&axis, &expanded, &drawn, &Rows::default()).unwrap();
    assert_eq!(
        found,
        vec![source(
            "the correspondence edge_axis's free centre, of vss.right and vss.right",
            5740
        )]
    );
}

/// A rail that the rows don't place is Ledare's fault, said as such.
#[test]
fn a_rail_that_the_rows_lack_is_unread() {
    let axis = AxisHeight {
        rails: vec!["nowhere".to_string()],
        ..Default::default()
    };
    match sources(&axis, &Expanded::default(), &Drawn::default(), &rows()) {
        Err(Failure::Unread(words)) => assert_eq!(words, "the rows place no rail nowhere"),
        other => panic!("{other:?}"),
    }
}
