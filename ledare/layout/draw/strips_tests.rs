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
    let first = axis("f.mirror_y(nets = {net(\"a\"): net(\"b\")})", 5);
    let second = axis("f.mirror_y(nets = {net(\"c\"): net(\"d\")})", 50);
    let heights = vec![
        (&first, vec![source("one", 100)]),
        (&second, vec![source("other", 140)]),
    ];
    let found = height("f", &heights).unwrap_err();
    assert_eq!(found.at, 50);
    assert_eq!(
        found.words,
        "the frame `f`'s statements ask for its fill mirrored top to bottom about two heights: \
         f.mirror_y(nets = {net(\"a\"): net(\"b\")}) about y = 50 nm, and f.mirror_y(nets = {net(\"c\"): net(\"d\")}) \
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

/// A drawing whose row of cells `row` places `cell`, of `own_axis`, at
/// `placement`'s transform.
fn placing(row: &str, own_axis: OwnAxis, x: i64, y: i64, rotation: i32, mirror: bool) -> Drawing {
    let mut drawing = Drawing::default();
    drawing
        .rows
        .row_cells
        .push(Object::RowCell(Box::new(RowCell {
            name: "Xs".to_string(),
            row: row.to_string(),
            shapes: Vec::new(),
            bbox: Rect::new(0, 0, 100, 100),
            fingers: Vec::new(),
            own_axis,
        })));
    drawing
        .cell
        .placements
        .push(cell_rust_proto::ledare::Placement {
            name: "Xs".to_string(),
            x,
            y,
            rotation,
            mirror,
            ..Default::default()
        });
    drawing
}

fn subcell(twice: Option<i64>, unsettled: &str) -> OwnAxis {
    OwnAxis::Subcell {
        twice_axis_y: twice,
        unsettled: unsettled.to_string(),
        off_grid: String::new(),
    }
}

fn relying(row: &str) -> AxisHeight {
    AxisHeight {
        statement: "core.mirror_y(axis = stage)".to_string(),
        cells: vec![row.to_string()],
        ..Default::default()
    }
}

/// A subcell's own axis, recorded in its own coordinates, stands where its
/// placement puts it: moved up with it, and, turned 180 or mirrored about x,
/// the other way up, a half nm kept.
#[test]
fn a_subcells_own_axis_is_moved_by_its_placement() {
    let axis = relying("stage");
    let upright = placing("stage", subcell(Some(2001), ""), 500, 1000, 0, false);
    assert_eq!(
        subcells(&axis, &upright),
        Ok(vec![source(
            "the subcell `Xs`'s own axis, in the row stage",
            2001 + 2000
        )])
    );
    // A mirror left to right, cell.proto's mirror with a turn of 180,
    // keeps it the right way up.
    let mirrored = placing("stage", subcell(Some(2001), ""), 500, 1000, 180, true);
    assert_eq!(subcells(&axis, &mirrored).unwrap()[0].twice, 2001 + 2000);
    let turned = placing("stage", subcell(Some(2001), ""), 500, 1000, 180, false);
    assert_eq!(subcells(&axis, &turned).unwrap()[0].twice, -2001 + 2000);
}

/// A quarter turn lays the subcell's axis across, a row that places a
/// block's cell or nothing relies on no subcell, and a subcell whose own
/// drawing recorded no height says why: each refused in the statement's
/// words.
#[test]
fn a_subcells_own_axis_that_gives_no_height_is_refused_saying_why() {
    let axis = relying("stage");
    let quarter = placing("stage", subcell(Some(2001), ""), 0, 0, 90, false);
    let words = subcells(&axis, &quarter).unwrap_err();
    assert!(
        words.starts_with(
            "core.mirror_y(axis = stage) relies on the row of cells stage's subcell's own axis, \
             but the row turns `Xs` by 90, which lays its axis across"
        ),
        "{words}"
    );
    let block = placing("stage", OwnAxis::Block, 0, 0, 0, false);
    assert_eq!(
        subcells(&axis, &block).unwrap_err(),
        "core.mirror_y(axis = stage) relies on the row of cells stage's subcell's own axis, but \
         the row places no subcell alone"
    );
    let elsewhere = placing("other", subcell(Some(2001), ""), 0, 0, 0, false);
    assert!(subcells(&axis, &elsewhere).is_err());
    let unsettled = placing("stage", subcell(None, "it gives 2 heights"), 0, 0, 0, false);
    assert_eq!(
        subcells(&axis, &unsettled).unwrap_err(),
        "core.mirror_y(axis = stage) relies on the row of cells stage's subcell's own axis, but \
         `Xs`'s own drawing records no height: it gives 2 heights"
    );
    let none = placing("stage", subcell(None, ""), 0, 0, 0, false);
    assert!(subcells(&axis, &none).unwrap_err().ends_with(
        "a diagram's `mirror_y` without `within` in its one frame, or a script's \
         `mirrored_fill(axis = ...)` (or `mirrored_fill()` with `images`), says it"
    ));
}

/// A subcell's own axis that disagrees with the frame's other sources is
/// refused as any two sources that disagree are, naming each.
#[test]
fn a_subcells_own_axis_that_disagrees_is_refused_naming_each() {
    let axis = AxisHeight {
        rails: vec!["tie".to_string()],
        ..relying("stage")
    };
    let heights = vec![(
        &axis,
        vec![
            source("the rail tie, its own image", 4000),
            source("the subcell `Xs`'s own axis, in the row stage", 4010),
        ],
    )];
    let found = height("core", &heights).unwrap_err();
    assert!(
        found.words.contains(
            "gives 2 heights: the rail tie, its own image at y = 2000 nm, the subcell `Xs`'s own \
             axis, in the row stage at y = 2005 nm"
        ),
        "{}",
        found.words
    );
    assert!(found.disagree);
}

/// Disagreeing sources inside a subcell's `own_axis` (such as an explicit
/// `axis` correspondence disagreeing with paired passive row `images`) are
/// refused before writing `twice_axis_y`, whereas a missing source keeps
/// recording `axis_unsettled`.
#[test]
fn own_axis_refuses_disagreement_before_writing_height() {
    let dir = std::env::temp_dir();
    let script = dir.join("own_axis_disagree.stk.star");
    std::fs::write(&script, "mirrored_fill(axis = \"off_axis\")\n").expect("write temp script");
    let said = Said {
        block: "test_block",
        name: "own_axis_disagree.stk.star",
        path: script.as_os_str(),
        script: true,
    };
    let placed_rows = rows();
    let mut drawing = Drawing::default();
    let disagreeing = Expanded {
        graph: MessageField::some(Graph {
            nodes: vec![pin("p", "upper.d")],
            correspondences: vec![Correspondence {
                name: "off_axis".to_string(),
                transform: EnumValue::from(Transform::MIRROR_Y),
                about: MessageField::some(pair("p", "p")),
                pairs: vec![pair("p", "p")],
                ..Default::default()
            }],
            ..Default::default()
        }),
        top_to_bottom_axes: vec![AxisHeight {
            statement: "`mirrored_fill`".to_string(),
            start: 0,
            end: 32,
            correspondence: "off_axis".to_string(),
            images: vec![RowPair {
                upper: "c1".to_string(),
                lower: "c2".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let Err(refusal) = own_axis_in(
        &mut drawing,
        "caps",
        &disagreeing,
        &Drawn::default(),
        &placed_rows,
        5,
        &said,
    ) else {
        panic!("disagreeing axis and images must be refused before writing twice_axis_y");
    };
    assert!(drawing.cell.twice_axis_y.is_none());
    let Failure::Refused(words) = refusal.failure else {
        panic!("expected Failure::Refused, got {:?}", refusal.failure);
    };
    assert!(
        words.contains("gives 2 heights")
            && words.contains("at y = 1230 nm")
            && words.contains("at y = 1000 nm"),
        "{words}"
    );
    // A statement with no sources still records `axis_unsettled` without
    // refusing the subcell's own draw.
    let no_source = Expanded {
        top_to_bottom_axes: vec![AxisHeight {
            statement: "`mirrored_fill`".to_string(),
            start: 0,
            end: 15,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut empty_drawing = Drawing::default();
    if let Err(refusal) = own_axis_in(
        &mut empty_drawing,
        "bare",
        &no_source,
        &Drawn::default(),
        &placed_rows,
        5,
        &said,
    ) {
        panic!(
            "no-source subcell records axis_unsettled instead of refusing: {:?}",
            refusal.failure
        );
    }
    assert!(empty_drawing.cell.twice_axis_y.is_none());
    assert!(
        empty_drawing
            .cell
            .axis_unsettled
            .contains("nothing establishes the height"),
        "{}",
        empty_drawing.cell.axis_unsettled
    );
    let _ = std::fs::remove_file(&script);
}

/// A subcell's height between two grid points is recorded with what puts it
/// there, and one on the grid with nothing.
#[test]
fn own_axis_records_what_puts_it_off_the_grid() {
    let said = Said {
        block: "test_block",
        name: "own_axis.stk",
        path: std::ffi::OsStr::new("own_axis.stk"),
        script: false,
    };
    let expanded = Expanded {
        top_to_bottom_axes: vec![AxisHeight {
            statement: "mirror_y()".to_string(),
            rails: vec!["tie".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let recorded = |top: i64| {
        let mut placed = rows();
        placed.rows[0].rail = MessageField::some(Contact {
            shape: MessageField::some(shape("vss", rect(0, 990, 900, top))),
            ..Default::default()
        });
        let mut drawing = Drawing::default();
        let drawn = Drawn::default();
        if own_axis_in(&mut drawing, "s", &expanded, &drawn, &placed, 5, &said).is_err() {
            panic!("a rail's height is recorded");
        }
        (drawing.cell.twice_axis_y, drawing.cell.axis_off_grid)
    };
    assert_eq!(recorded(1010), (Some(2000), String::new()));
    assert_eq!(
        recorded(1015),
        (
            Some(2005),
            "it is the middle of the rail `tie`, which is 25 nm tall, an odd number of grid \
             steps: give the rail a `width` of 30 nm"
                .to_string()
        )
    );
}
