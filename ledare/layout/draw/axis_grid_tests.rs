// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What sets a subcell's own axis (axis_grid.rs), on rows made by hand: what
//! the lowering's request asks of a gap that it chooses, and the words for
//! an axis that nothing it chooses can move onto the grid.

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect as RectMessage, Shape};
use expansion_rust_proto::ledare::stick::RowPair;
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::{Correspondence, Graph, Node, Pair, Pin};
use placed_rust_proto::ledare::rows::{Anchor, Contact, Gap, Owner, Pin as RowsPin, Row};
use statements_rust_proto::ledare::{Alike, AlikeGap, Statement};

use super::*;

const GRID: i64 = 5;
const STATEMENT: &str = "mirror_y(nets = schematic())";

fn shape(y0: i64, y1: i64) -> Shape {
    Shape {
        layer: "m1".to_string(),
        net: "a".to_string(),
        rect: MessageField::some(RectMessage {
            x0: 0,
            y0,
            x1: 100,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn pinned_gap(nm: i64) -> Gap {
    Gap {
        gap: Some(gap::Gap::Nm(nm)),
        ..Default::default()
    }
}

fn at_least(nm: i64) -> Gap {
    Gap {
        gap: Some(gap::Gap::AtLeast(nm)),
        ..Default::default()
    }
}

/// Rows of the names and spans (y0, y1) of `spans`, top to bottom, each at
/// an offset of its bottom, with `gaps` between them as stated: each owns a
/// shape of a net over its span and a pin `<row>.d` in its middle 20 nm, or,
/// of a name that starts with "tie", is a rail of the span alone.
fn rows(spans: &[(&str, i64, i64)], gaps: Vec<Gap>) -> Rows {
    let mut rows = Rows {
        stated: gaps,
        ..Default::default()
    };
    for (k, &(name, y0, y1)) in spans.iter().enumerate() {
        let contact = Contact {
            name: format!("{name}.d"),
            shape: MessageField::some(shape(y0, y1)),
            ..Default::default()
        };
        let mut row = Row {
            name: name.to_string(),
            offset: y0,
            envelope: MessageField::some(RectMessage {
                x0: 0,
                y0,
                x1: 100,
                y1,
                ..Default::default()
            }),
            ..Default::default()
        };
        if name.starts_with("tie") {
            row.rail = MessageField::some(contact);
        } else {
            row.contacts.push(contact);
        }
        rows.rows.push(row);
        rows.shapes.push(shape(y0, y1));
        rows.owners.push(Owner {
            shape: i32::try_from(k).expect("few rows"),
            row: name.to_string(),
            ..Default::default()
        });
        let middle = i64::midpoint(y0, y1);
        rows.pins.push(RowsPin {
            name: format!("{name}.d"),
            shape: MessageField::some(shape(middle - 10, middle + 10)),
            ..Default::default()
        });
        rows.anchors.push(Anchor {
            name: format!("{name}.d"),
            row: name.to_string(),
            ..Default::default()
        });
    }
    rows
}

/// The expansion of a `mirror_y` centred between the pins of the rows
/// `first` and `second`, or free of them.
fn mirrored(first: &str, second: &str, free: bool) -> Expanded {
    let node = |row: &str| Node {
        kind: Some(Kind::Pin(Box::new(Pin {
            name: row.to_string(),
            source: format!("{row}.d"),
            ..Default::default()
        }))),
        ..Default::default()
    };
    Expanded {
        graph: MessageField::some(Graph {
            nodes: vec![node(first), node(second)],
            correspondences: vec![Correspondence {
                name: STATEMENT.to_string(),
                about: MessageField::some(Pair {
                    first: first.to_string(),
                    second: second.to_string(),
                    ..Default::default()
                }),
                transform: EnumValue::from(Transform::MIRROR_Y),
                free: if free {
                    vec![EnumValue::from(Axis::Y)]
                } else {
                    Vec::new()
                },
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `expanded` with the gaps below the rows of each of `sets` held equal.
fn held_alike(mut expanded: Expanded, sets: &[&[(&str, &str)]]) -> Expanded {
    for gaps in sets {
        expanded.statements.push(Statement {
            kind: Some(statement::Kind::Alike(Box::new(Alike {
                gaps: (gaps.iter())
                    .map(|&(upper, lower)| AlikeGap {
                        upper: upper.to_string(),
                        lower: lower.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    expanded
}

/// What the request asks: the axis's name and its pairs of rows.
fn asked(axes: &[AxisHeight], expanded: &Expanded, rows: &Rows) -> Option<Asked> {
    let axis = request(axes, expanded, rows, GRID)?;
    let pairs = (axis.midway.iter())
        .map(|pair| (pair.upper.clone(), pair.lower.clone(), pair.twice_nm))
        .collect();
    Some((axis.name.clone(), pairs))
}

type Asked = (String, Vec<(String, String, i64)>);

/// A statement whose sources are the pairs of rows `images`.
fn imaged(images: &[(&str, &str)]) -> AxisHeight {
    AxisHeight {
        statement: "`mirrored_fill`".to_string(),
        images: (images.iter())
            .map(|&(upper, lower)| RowPair {
                upper: upper.to_string(),
                lower: lower.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The statement as mirrored about its correspondence.
fn stated() -> AxisHeight {
    AxisHeight {
        statement: STATEMENT.to_string(),
        correspondence: STATEMENT.to_string(),
        ..Default::default()
    }
}

fn why(axis: AxisHeight, expanded: &Expanded, rows: &Rows, drawing: &Drawing) -> String {
    off_grid(&[axis], expanded, rows, drawing, GRID)
}

/// An axis midway between two rows either side of a gap that the lowering
/// chooses is asked onto the grid, by the rows that its centre is between and
/// a constant that holds wherever they stand.
#[test]
fn a_gap_that_the_lowering_chooses_is_asked_to_stand_the_axis_on_the_grid() {
    let expanded = held_alike(mirrored("a", "d", false), &[&[("a", "b"), ("c", "d")]]);
    // The gap between b and c is 45: the axis stands at 1002.5.
    let spans = [
        ("a", 1300, 1400),
        ("b", 1025, 1125),
        ("c", 880, 980),
        ("d", 605, 705),
    ];
    let gaps = || vec![pinned_gap(175), at_least(0), pinned_gap(175)];
    // Twice each pin's middle, 1350 and 655, less the rows' offsets.
    let twice = 1350 + 655 - 1300 - 605;
    let wanted = Some((
        STATEMENT.to_string(),
        vec![("a".to_string(), "d".to_string(), twice)],
    ));
    assert_eq!(asked(&[stated()], &expanded, &rows(&spans, gaps())), wanted);
    // The same of the rows a step farther apart, as the lowering stands them.
    let mut wider = spans;
    for (_, y0, y1) in &mut wider[..2] {
        *y0 += 5;
        *y1 += 5;
    }
    assert_eq!(asked(&[stated()], &expanded, &rows(&wider, gaps())), wanted);
}

/// Pairs of rows that no statement holds at equal gaps, as a script's
/// `images` hold none, are all asked of, in either order, so that the gap that
/// the lowering widens can't stand them about two heights.
#[test]
fn pairs_of_rows_are_all_held_to_the_one_axis() {
    // The gaps are 200, 205 and 200: both pairs' middles stand at 1002.5.
    let spans = [
        ("a", 1405, 1505),
        ("b", 1105, 1205),
        ("c", 800, 900),
        ("d", 500, 600),
    ];
    let placed = rows(&spans, vec![at_least(200), at_least(205), at_least(200)]);
    let none = Expanded::default();
    let pair = |upper: &str, lower: &str, twice: i64| (upper.to_string(), lower.to_string(), twice);
    let (outer, inner) = (pair("a", "d", 100), pair("b", "c", 100));
    let name = "`mirrored_fill`".to_string();
    assert_eq!(
        asked(&[imaged(&[("a", "d"), ("b", "c")])], &none, &placed),
        Some((name.clone(), vec![outer.clone(), inner.clone()]))
    );
    assert_eq!(
        asked(&[imaged(&[("b", "c"), ("a", "d")])], &none, &placed),
        Some((name, vec![inner, outer]))
    );
    // Gaps that a statement holds equal, but that the rows are placed at apart,
    // stand the pairs about two heights until the lowering widens the narrower:
    // the innermost is asked of, whose middle the others' then is.
    let mut uneven = spans;
    uneven[0].1 += 10;
    uneven[0].2 += 10;
    let placed = rows(&uneven, vec![at_least(210), at_least(205), at_least(200)]);
    let equal = held_alike(Expanded::default(), &[&[("a", "b"), ("c", "d")]]);
    assert_eq!(
        asked(&[imaged(&[("a", "d"), ("b", "c")])], &equal, &placed),
        Some(("`mirrored_fill`".to_string(), vec![pair("b", "c", 100)]))
    );
}

/// A row between two others that are each other's images stands on their axis
/// only where the gaps either side of it are equal: held so, the axis is the
/// row's; not held so, either gap moves it.
#[test]
fn a_row_between_a_pair_is_on_its_axis_only_where_the_gaps_are_held_equal() {
    let spans = [("a", 1305, 1405), ("tie", 1000, 1100), ("b", 700, 800)];
    let free = || rows(&spans, vec![at_least(200), at_least(200)]);
    let pair = imaged(&[("a", "b")]);
    assert!(asked(std::slice::from_ref(&pair), &Expanded::default(), &free()).is_some());
    let equal = held_alike(Expanded::default(), &[&[("a", "tie"), ("tie", "b")]]);
    assert_eq!(asked(std::slice::from_ref(&pair), &equal, &free()), None);
    // One of the two pinned leaves the other to move it, but not held equal.
    let half = rows(&spans, vec![pinned_gap(205), at_least(200)]);
    assert!(asked(std::slice::from_ref(&pair), &Expanded::default(), &half).is_some());
    assert_eq!(asked(std::slice::from_ref(&pair), &equal, &half), None);
    // Both pinned, unequal, the gaps are to blame, not the rail between them.
    let both = rows(&spans, vec![pinned_gap(205), pinned_gap(200)]);
    assert_eq!(
        asked(std::slice::from_ref(&pair), &Expanded::default(), &both),
        None
    );
    assert_eq!(
        why(pair, &Expanded::default(), &both, &Drawing::default()),
        "it is midway between two rows whose gaps `exact_gap(a, tie, 205)` and `exact_gap(tie, \
         b, 200)` pin in its layout: make the gap from `a` to `tie` 210 nm, or the gap from `tie` \
         to `b` 205 nm"
    );
}

/// Gaps that move together are said together. Two pairs about one axis hold
/// the gaps outside the inner one equal, so that a gap that is pinned there
/// pins the middle one, where a statement holds that equal to its image.
#[test]
fn gaps_that_move_together_are_said_together() {
    let spans = [
        ("a", 915, 1015),
        ("b", 610, 710),
        ("c", 305, 405),
        ("d", 0, 100),
    ];
    let pairs = || imaged(&[("a", "d"), ("b", "c")]);
    let upper = held_alike(Expanded::default(), &[&[("a", "b"), ("b", "c")]]);
    let placed = rows(&spans, vec![at_least(0), at_least(0), pinned_gap(205)]);
    assert_eq!(asked(&[pairs()], &upper, &placed), None);
    assert_eq!(
        why(pairs(), &upper, &placed, &Drawing::default()),
        "it moves with gaps that its layout holds equal and `exact_gap(c, d, 205)` pins: make \
         that gap 210 nm"
    );
    let all = held_alike(
        Expanded::default(),
        &[&[("a", "b"), ("b", "c"), ("c", "d")]],
    );
    let placed = rows(&spans, vec![pinned_gap(205), at_least(0), pinned_gap(205)]);
    assert_eq!(asked(&[pairs()], &all, &placed), None);
    assert_eq!(
        why(pairs(), &all, &placed, &Drawing::default()),
        "it moves with gaps that its layout holds equal and `exact_gap(a, b, 205)` and \
         `exact_gap(c, d, 205)` pin: make each of those gaps 210 nm"
    );
    // One of them pinned beside the gap that the axis halves isn't that gap.
    let placed = rows(&spans, vec![pinned_gap(205), at_least(0), at_least(0)]);
    let one = || imaged(&[("a", "d")]);
    assert_eq!(asked(&[one()], &all, &placed), None);
    assert_eq!(
        why(one(), &all, &placed, &Drawing::default()),
        "it moves with gaps that its layout holds equal and `exact_gap(a, b, 205)` pins: make \
         that gap 210 nm"
    );
    // Without the statement the middle gap moves alone.
    let placed = rows(&spans, vec![at_least(0), at_least(0), pinned_gap(205)]);
    assert!(asked(&[pairs()], &Expanded::default(), &placed).is_some());
}

/// Nothing is asked of an axis that stands on the grid whatever the gaps, or
/// that no gap of the lowering's choosing moves: a request that it couldn't
/// meet would refuse a subcell that draws.
#[test]
fn nothing_is_asked_where_no_gap_of_the_lowerings_sets_the_axis() {
    let two = |gap: Gap| rows(&[("a", 1000, 1100), ("b", 855, 955)], vec![gap]);
    let centred = mirrored("a", "b", false);
    let none = |axes: &[AxisHeight], expanded: &Expanded, rows: &Rows| {
        assert_eq!(asked(axes, expanded, rows), None);
    };
    assert!(asked(&[stated()], &centred, &two(at_least(0))).is_some());
    none(&[], &centred, &two(at_least(0)));
    // A gap that the layout pins, and a centre that is the lowering's own.
    none(&[stated()], &centred, &two(pinned_gap(45)));
    none(&[stated()], &mirrored("a", "b", true), &two(at_least(0)));
    // A row that is its own image, and a rail that the statement names.
    let three = rows(
        &[("a", 1200, 1300), ("tie", 1000, 1105), ("b", 805, 905)],
        vec![at_least(0), at_least(0)],
    );
    none(&[imaged(&[("a", "b"), ("tie", "tie")])], &centred, &three);
    let named = AxisHeight {
        rails: vec!["tie".to_string()],
        ..stated()
    };
    none(&[named], &centred, &three);
    // One statement about a gap and another that relies on a subcell.
    let relying = AxisHeight {
        cells: vec!["stage".to_string()],
        ..Default::default()
    };
    none(&[stated(), relying], &centred, &two(at_least(0)));
    // An axis that is off by less than half a step, which no gap mends.
    let mut quarter = two(at_least(0));
    quarter.pins[0].shape = MessageField::some(shape(1040, 1065));
    none(&[stated()], &centred, &quarter);
}

/// An axis is off the grid where twice its height is an odd number of steps,
/// below zero too.
#[test]
fn an_axis_between_two_grid_points_is_off_the_grid() {
    for (twice, off) in [
        (0, false),
        (10, false),
        (2005, true),
        (-10, false),
        (-5, true),
    ] {
        assert_eq!(is_off(twice, GRID), off, "{twice}");
    }
}

/// A pinned gap is said as the statement that pins it, with the gaps a step
/// either way, or the wider alone where there is none nearer; and one that
/// the rules hold wider than it is stated, by what it stands at.
#[test]
fn a_pinned_gap_is_said_with_what_to_write() {
    let centred = mirrored("a", "b", false);
    let said = |stated_nm: i64, placed: i64| {
        let rows = rows(
            &[("a", 1000, 1100), ("b", 900 - placed, 1000 - placed)],
            vec![pinned_gap(stated_nm)],
        );
        why(stated(), &centred, &rows, &Drawing::default())
    };
    assert_eq!(
        said(45, 45),
        "it halves the gap that `exact_gap(a, b, 45)` pins in its layout: make that gap 50 nm or, \
         where the rules allow it, 40 nm"
    );
    assert_eq!(
        said(0, 0),
        "it halves the gap that `exact_gap(a, b, 0)` pins in its layout: make that gap 5 nm"
    );
    assert_eq!(
        said(5, 245),
        "it halves the gap between its rows `a` and `b`, which the rules hold at 245 nm where its \
         layout's `exact_gap(a, b, 5)` asks for less: make that gap 250 nm"
    );
}

/// What stands on the axis is said by its name, with what would move it: a
/// rail, a row of devices, and a subcell, with what its own cell says.
#[test]
fn what_stands_on_the_axis_is_said_by_name() {
    let centred = |middle: &str| {
        held_alike(
            mirrored("a", "b", false),
            &[&[("a", middle), (middle, "b")]],
        )
    };
    let three = |middle: &str| {
        rows(
            &[("a", 1200, 1300), (middle, 1000, 1105), ("b", 805, 905)],
            vec![at_least(0), at_least(0)],
        )
    };
    let none = Drawing::default();
    assert_eq!(
        why(stated(), &centred("tie"), &three("tie"), &none),
        "it is the middle of the rail `tie`, which is 105 nm tall, an odd number of grid steps: \
         give the rail a `width` of 110 nm"
    );
    let row = "it is the middle of the row `m`, whose height is set by what the row holds, so no \
               gap moves it: make that a grid step taller or shorter (a device's width, or a cell \
               that the row places), or align the frames at another line";
    assert_eq!(why(stated(), &centred("m"), &three("m"), &none), row);
    // Centred on contacts of one row, wherever in it they stand.
    assert_eq!(
        why(stated(), &mirrored("m", "m", false), &three("m"), &none),
        "it is centred on contacts of its row `m`, which move together, so no gap moves it: make \
         what the row holds a grid step taller or shorter (a device's width, or a cell that the \
         row places), or align the frames at another line"
    );
    // A row that is its own image, as of a capacitor, says it of itself.
    let itself = imaged(&[("m", "m")]);
    assert_eq!(why(itself, &Expanded::default(), &three("m"), &none), row);

    let relying = || AxisHeight {
        cells: vec!["stage".to_string()],
        ..Default::default()
    };
    let mut drawing = Drawing::default();
    drawing
        .rows
        .row_cells
        .push(Object::RowCell(Box::new(RowCell {
            name: "Xs".to_string(),
            row: "stage".to_string(),
            shapes: Vec::new(),
            bbox: Rect::new(0, 0, 100, 100),
            fingers: Vec::new(),
            own_axis: OwnAxis::Subcell {
                twice_axis_y: Some(2005),
                unsettled: String::new(),
                off_grid: "it halves the gap that `exact_gap(a, b, 45)` pins".to_string(),
            },
        })));
    assert_eq!(
        why(relying(), &Expanded::default(), &Rows::default(), &drawing),
        "it is the axis of its own subcell `Xs`, where it halves the gap that `exact_gap(a, b, \
         45)` pins"
    );
}
