// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the heights of several frames' lines (heights.rs): that each of the
//! graph's constraints up and down holds between two frames, what stays as it
//! was, and what a contradiction says.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect, Shape};
use expansion_rust_proto::ledare::stick::{Expanded, FrameIndex, TrackIndex, WireIndex};
use graph_rust_proto::ledare::routing::{
    Boundary, Graph, NativeAccess, Node, Pin, Segment, SpatialOrder, Via, boundary, native_access,
    node, segment, spatial_order,
};
use placed_rust_proto::ledare::rows::{Contact, Frame, Row, Rows, contact};

use crate::logical::tests::{assert_from_the_top_down, script};
use crate::logical::{
    ChildFeatureInput, ChildPlacementInput, LogicalLayout, OrdersHeld, PromisedAxisCoincidence,
    place_with_children,
};

const WIDTH: i64 = 1000;
const HEIGHT: i64 = 1200;

/// A diagram of frames side by side, each its lines from the top down: a row
/// where the name starts with `row_`, and else a track with one via, by the
/// track's name.
#[derive(Default)]
struct Diagram {
    rows: Rows,
    graph: Graph,
    frames: Vec<FrameIndex>,
    children: Vec<ChildPlacementInput>,
}

fn is_row(line: &str) -> bool {
    line.starts_with("row_")
}

/// The item of an order that `line` is.
fn item(line: &str) -> String {
    if is_row(line) {
        format!("row.{line}")
    } else {
        line.to_owned()
    }
}

impl Diagram {
    fn new(frames: &[(&str, &[&str])]) -> Self {
        let mut diagram = Self::default();
        for (f, &(frame, lines)) in frames.iter().enumerate() {
            let mut tracks = Vec::new();
            for (k, &line) in lines.iter().enumerate() {
                if is_row(line) {
                    let x0 = f as i64 * 2 * WIDTH;
                    let y0 = (lines.len() - k) as i64 * 2 * HEIGHT;
                    diagram.rows.rows.push(Row {
                        name: line.to_owned(),
                        frame: frame.to_owned(),
                        envelope: MessageField::some(Rect {
                            x0,
                            y0,
                            x1: x0 + WIDTH,
                            y1: y0 + HEIGHT,
                            ..Default::default()
                        }),
                        ..Default::default()
                    });
                    continue;
                }
                diagram.via(line);
                tracks.push(TrackIndex {
                    label: line.to_owned(),
                    wires: vec![WireIndex {
                        name: format!("{line}.w"),
                        net: line.to_owned(),
                        layer: "m2".to_owned(),
                        stops: vec![line.to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
            }
            diagram.frames.push(FrameIndex {
                name: frame.to_owned(),
                tracks,
                ..Default::default()
            });
            diagram.rows.frames.push(Frame {
                name: frame.to_owned(),
                rows: (lines.iter().filter(|l| is_row(l)))
                    .map(|&l| l.to_owned())
                    .collect(),
                ..Default::default()
            });
            // As the expansion orders a track against the row next to it.
            for two in lines.windows(2) {
                if is_row(two[0]) != is_row(two[1]) {
                    diagram.above(two[0], two[1]);
                }
            }
        }
        diagram
    }

    fn via(&mut self, name: &str) {
        self.graph.nodes.push(Node {
            kind: Some(node::Kind::Via(Box::new(Via {
                name: name.to_owned(),
                bottom: "m1".to_owned(),
                top: "m2".to_owned(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }

    /// Pin `name` in `row`, from `y0` to `y1` nm over its bottom.
    fn pin(&mut self, name: &str, row: &str, y0: i64, y1: i64) {
        let at = self.rows.rows.iter_mut().find(|r| r.name == row);
        let at = at.expect(row);
        let env = at.envelope.as_option().expect("an envelope").clone();
        at.contacts.push(Contact {
            name: format!("{name}.contact"),
            shape: MessageField::some(Shape {
                rect: MessageField::some(Rect {
                    y0: env.y0 + y0,
                    y1: env.y0 + y1,
                    ..env
                }),
                ..Default::default()
            }),
            ..Default::default()
        });
        self.pin_on(name, &format!("{name}.contact"));
    }

    /// Makes `row` of the kind of row that has contacts of `kind`.
    fn with_contact(&mut self, row: &str, kind: contact::Kind) {
        let at = self.rows.rows.iter_mut().find(|r| r.name == row);
        at.expect(row).contacts.push(Contact {
            name: format!("{row}.{kind:?}"),
            kind: EnumValue::from(kind),
            ..Default::default()
        });
    }

    fn above(&mut self, upper: &str, lower: &str) {
        self.graph.orders.push(SpatialOrder {
            name: format!("top_to_bottom({upper}, {lower})"),
            direction: EnumValue::from(spatial_order::Direction::TOP_TO_BOTTOM),
            items: vec![item(upper), item(lower)],
            ..Default::default()
        });
    }

    fn left_of(&mut self, left: &str, right: &str) {
        self.graph.orders.push(SpatialOrder {
            name: format!("left_to_right({left}, {right})"),
            direction: EnumValue::from(spatial_order::Direction::LEFT_TO_RIGHT),
            items: vec![left.to_owned(), right.to_owned()],
            ..Default::default()
        });
    }

    /// Runs the wire of track `track` to via `end`, which it adds, on the right.
    fn wire(&mut self, track: &str, end: &str) {
        self.via(end);
        self.stop(track, end);
        self.segment(track, end, segment::Direction::RIGHT);
    }

    /// Makes `node` a stop of the wire of track `track`.
    fn stop(&mut self, track: &str, node: &str) {
        let tracks = self.frames.iter_mut().flat_map(|f| &mut f.tracks);
        for t in tracks.filter(|t| t.label == track) {
            t.wires[0].stops.push(node.to_owned());
        }
    }

    /// Makes `row` a tap row, whose rail is contact `rail`.
    fn rail(&mut self, row: &str, rail: &str) {
        let at = self.rows.rows.iter_mut().find(|r| r.name == row);
        let at = at.expect(row);
        at.rail = MessageField::some(Contact {
            name: rail.to_owned(),
            shape: MessageField::some(Shape {
                rect: at.envelope.clone(),
                ..Default::default()
            }),
            ..Default::default()
        });
    }

    /// Pin `name` on contact `source`.
    fn pin_on(&mut self, name: &str, source: &str) {
        self.graph.nodes.push(Node {
            kind: Some(node::Kind::Pin(Box::new(Pin {
                name: name.to_owned(),
                source: source.to_owned(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }

    fn segment(&mut self, start: &str, end: &str, direction: segment::Direction) {
        self.graph.segments.push(Segment {
            name: format!("{start}-{end}"),
            start: start.to_owned(),
            end: end.to_owned(),
            layer: "m3".to_owned(),
            direction: EnumValue::from(direction),
            ..Default::default()
        });
    }

    fn place(&self) -> LogicalLayout {
        let expanded = Expanded {
            graph: MessageField::some(self.graph.clone()),
            frames: self.frames.clone(),
            ..Default::default()
        };
        place_with_children(&expanded, &self.rows, None, &self.children)
    }
}

/// A line's bottom and top, or a node's height twice.
fn band(out: &LogicalLayout, name: &str) -> (f64, f64) {
    match out.rows.get(name) {
        Some(row) => (row.y0, row.y1),
        None => (out.nodes[name].1, out.nodes[name].1),
    }
}

/// That each of `names` stands above the next.
fn assert_top_down(out: &LogicalLayout, names: &[&str]) {
    let bands: Vec<(f64, f64)> = names.iter().map(|n| band(out, n)).collect();
    assert!(
        bands.windows(2).all(|w| w[0].0 > w[1].1),
        "{names:?}: {bands:?}"
    );
}

fn assert_holds(out: &LogicalLayout) {
    assert_eq!(out.order_conflicts, [""; 0]);
    assert_eq!(out.heights.broken, 0);
    assert!(out.heights_between_frames.all > 0);
}

/// Two frames, each a row between two tracks.
const TWO: [(&str, &[&str]); 2] = [("a", &["a1", "row_a", "a2"]), ("b", &["b1", "row_b", "b2"])];

#[test]
fn an_order_between_two_frames_holds_either_way() {
    let mut diagram = Diagram::new(&TWO);
    assert_eq!(band(&diagram.place(), "a1"), band(&diagram.place(), "b1"));
    diagram.above("a2", "b1");
    let down = diagram.place();
    assert_holds(&down);
    assert_top_down(&down, &["a1", "row_a", "a2", "b1", "row_b", "b2"]);

    // The same, stated from the bottom up.
    let order = diagram.graph.orders.last_mut().expect("an order");
    order.direction = EnumValue::from(spatial_order::Direction::BOTTOM_TO_TOP);
    order.items.reverse();
    let up = diagram.place();
    assert_holds(&up);
    assert_eq!(up.nodes, down.nodes);

    // Against a row's edge.
    let mut diagram = Diagram::new(&TWO);
    diagram.above("row_a", "b1");
    diagram.above("b2", "a2");
    let out = diagram.place();
    assert_holds(&out);
    assert_top_down(&out, &["a1", "row_a", "b1", "row_b", "b2", "a2"]);
}

#[test]
fn a_columns_pieces_hold_between_two_frames() {
    for (start, end, direction) in [
        ("b2", "a1", segment::Direction::UP),
        ("a1", "b2", segment::Direction::DOWN),
        ("a2", "b1", segment::Direction::DOWN),
    ] {
        let mut diagram = Diagram::new(&TWO);
        diagram.segment(start, end, direction);
        let out = diagram.place();
        assert_holds(&out);
        let (upper, lower) = match direction {
            segment::Direction::UP => (end, start),
            _ => (start, end),
        };
        assert_top_down(&out, &[upper, lower]);
    }
}

#[test]
fn a_line_stands_between_two_lines_of_another_frame() {
    let mut diagram = Diagram::new(&[("a", &["a1", "a2", "a3", "a4"]), ("b", &["row_b"])]);
    let alone = diagram.place();
    diagram.above("a2", "row_b");
    diagram.above("row_b", "a3");
    let out = diagram.place();
    assert_holds(&out);
    assert_top_down(&out, &["a1", "a2", "row_b", "a3", "a4"]);
    // The gap that it stands in grows, and no other.
    for (upper, lower) in [("a1", "a2"), ("a3", "a4")] {
        assert_eq!(
            (out.nodes[upper].1 - out.nodes[lower].1).round(),
            (alone.nodes[upper].1 - alone.nodes[lower].1).round()
        );
    }
    // It stands in the middle of the gap.
    let (y0, y1) = band(&out, "row_b");
    let middle = f64::midpoint(out.nodes["a2"].1, out.nodes["a3"].1);
    assert!((f64::midpoint(y0, y1) - middle).abs() < 1e-6);
}

#[test]
fn frames_that_nothing_relates_and_orders_that_hold_leave_the_places_alone() {
    let mut frames = TWO.to_vec();
    frames.push(("c", &["c1", "c2", "row_c"]));
    let mut diagram = Diagram::new(&frames);
    let before = diagram.place();
    // The frames stand on one height, so that `a1` is above `b2` already.
    diagram.above("a1", "b2");
    assert_eq!(diagram.place().nodes, before.nodes);
    diagram.above("a2", "b1");
    let after = diagram.place();
    assert_holds(&after);
    assert_ne!(after.nodes["a1"], before.nodes["a1"]);
    for line in ["c1", "c2", "row_c"] {
        assert_eq!(band(&after, line), band(&before, line));
    }
}

#[test]
fn a_track_stands_by_the_pins_of_another_frames_row() {
    // Each pin where it stands in its row, not the row whole.
    let mut diagram = Diagram::new(&[("a", &["a1", "a2"]), ("b", &["row_b"])]);
    for (pin, y0) in [("low", 100), ("high", 1000)] {
        diagram.pin(pin, "row_b", y0, y0 + 100);
    }
    diagram.segment("a1", "high", segment::Direction::DOWN);
    diagram.segment("high", "a2", segment::Direction::DOWN);
    diagram.segment("low", "a2", segment::Direction::UP);
    let out = diagram.place();
    assert_holds(&out);
    assert_top_down(&out, &["a1", "high", "a2", "low"]);
    let (y0, y1) = band(&out, "row_b");
    assert!(y0 < out.nodes["a2"].1 && out.nodes["a2"].1 < y1);
}

#[test]
fn a_row_grows_where_the_pins_of_two_rows_ask_it() {
    // `b`'s pins, near each other, around `a`'s, far apart, as the two rows
    // could stand if they were drawn to one scale.
    let mut diagram = Diagram::new(&[("a", &["row_a"]), ("b", &["row_b"])]);
    for (pin, row, y0) in [
        ("a_low", "row_a", 100),
        ("a_high", "row_a", 1000),
        ("b_low", "row_b", 500),
        ("b_high", "row_b", 600),
    ] {
        diagram.pin(pin, row, y0, y0 + 40);
    }
    let alone = diagram.place();
    diagram.above("b_high", "a_high");
    diagram.above("a_low", "b_low");
    let out = diagram.place();
    assert_holds(&out);
    assert_top_down(&out, &["b_high", "a_high", "a_low", "b_low"]);
    let height = |out: &LogicalLayout, row: &str| {
        let (y0, y1) = band(out, row);
        y1 - y0
    };
    assert!(height(&out, "row_b") > height(&alone, "row_b") + 1.0);
    assert!((height(&out, "row_a") - height(&alone, "row_a")).abs() < 1e-6);
}

#[test]
fn a_run_across_stands_level_with_what_it_lands_on_in_another_frame() {
    // Track `a2` lands on `b`'s pin, and a strap joins the pins of two rows.
    let mut diagram = Diagram::new(&[
        ("a", &["a1", "a2", "row_a"]),
        ("b", &["row_b"]),
        ("c", &["row_c", "c1"]),
    ]);
    diagram.pin("on_b", "row_b", 200, 300);
    diagram.pin("on_a", "row_a", 500, 700);
    diagram.pin("on_c", "row_c", 100, 1100);
    diagram.segment("a2", "on_b", segment::Direction::RIGHT);
    diagram.segment("on_a", "on_c", segment::Direction::RIGHT);
    let out = diagram.place();
    assert_holds(&out);
    let pin = |row: &str, nm: f64| {
        let (y0, y1) = band(&out, row);
        y0 + nm / HEIGHT as f64 * (y1 - y0)
    };
    assert!((pin("row_b", 250.0) - out.nodes["a2"].1).abs() < 1e-6);
    assert!((pin("row_a", 600.0) - pin("row_c", 600.0)).abs() < 1e-6);

    // An order can ask for another place on the pin, and none off it.
    diagram.pin("a_top", "row_a", 1000, 1000);
    diagram.pin("c_top", "row_c", 1100, 1100);
    diagram.above("a_top", "c_top");
    let out = diagram.place();
    assert_holds(&out);
    assert_top_down(&out, &["a_top", "c_top"]);
}

/// Tracks `own` of a row under it, which escapes to it, and `m` of another
/// frame.
fn owned(frames: &[(&str, &[&str])]) -> Diagram {
    let mut diagram = Diagram::new(frames);
    diagram.graph.orders.clear();
    diagram.pin("contact", "row_a", 1000, 1200);
    diagram.graph.accesses.push(NativeAccess {
        name: "escape".to_owned(),
        pin: "contact".to_owned(),
        landing: "own".to_owned(),
        side: EnumValue::from(native_access::Side::UP),
        ..Default::default()
    });
    diagram
}

#[test]
fn a_rows_own_track_stays_next_to_it_where_it_can() {
    // Frame `b` stands within `a`, some gap of which has to grow for it: between
    // the row and `a2`, not between the row and its own track.
    let gap = |out: &LogicalLayout| out.nodes["own"].1 - out.rows["row_a"].y1;
    let under = |out: &LogicalLayout| out.rows["row_a"].y0 - out.nodes["a2"].1;
    let mut diagram = owned(&[
        ("a", &["own", "row_a", "a2"]),
        (
            "b",
            &[
                "m0", "m1", "m2", "m3", "m4", "m5", "m6", "m7", "m8", "m9", "m10", "m11",
            ],
        ),
    ]);
    diagram.above("row_a", "a2");
    let alone = diagram.place();
    diagram.above("own", "m0");
    diagram.above("m11", "a2");
    let out = diagram.place();
    assert_holds(&out);
    assert!((gap(&out) - gap(&alone)).abs() < 1e-6);
    assert!(under(&out) > under(&alone) + 50.0);
    // Only an order between the two parts them.
    diagram.above("m0", "row_a");
    let out = diagram.place();
    assert_holds(&out);
    assert_top_down(&out, &["own", "m0", "row_a"]);
    assert!(gap(&out) > gap(&alone) + 1.0);
}

#[test]
fn cells_that_abut_stay_next_to_each_other_where_they_can() {
    let mut diagram = Diagram::new(&[
        ("a", &["row_a", "row_b", "a1"]),
        (
            "b",
            &[
                "m0", "m1", "m2", "m3", "m4", "m5", "m6", "m7", "m8", "m9", "m10", "m11",
            ],
        ),
    ]);
    for row in ["row_a", "row_b"] {
        diagram.with_contact(row, contact::Kind::RAIL);
    }
    let gap = |out: &LogicalLayout| out.rows["row_a"].y0 - out.rows["row_b"].y1;
    let alone = gap(&diagram.place());
    diagram.pin("top", "row_a", 1100, 1200);
    diagram.above("top", "m0");
    diagram.above("m11", "a1");
    let out = diagram.place();
    assert_holds(&out);
    assert!((gap(&out) - alone).abs() < 1e-6, "{} {alone}", gap(&out));
}

#[test]
fn the_box_around_a_row_and_its_own_tracks_goes_with_them() {
    let mut diagram = owned(&[("a", &["a1", "own", "row_a"]), ("b", &["m1", "m2"])]);
    diagram.with_contact("row_a", contact::Kind::SD);
    // From the row's bottom to the box's, and from the track to the box's top.
    let around = |out: &LogicalLayout| {
        let [group] = &out.row_groups[..] else {
            panic!("{:?}", out.row_groups);
        };
        let [_, y0, _, y1] = group.l;
        (out.rows["row_a"].y0 - y0, y1 - out.nodes["own"].1)
    };
    let alone = diagram.place();
    diagram.above("own", "m1");
    diagram.above("m2", "row_a");
    let out = diagram.place();
    assert_holds(&out);
    let height = |out: &LogicalLayout| out.nodes["own"].1 - out.rows["row_a"].y0;
    assert!(height(&out) > height(&alone) + 1.0);
    let ((b0, t0), (b1, t1)) = (around(&alone), around(&out));
    assert!((b0 - b1).abs() < 1e-6 && (t0 - t1).abs() < 1e-6);
}

#[test]
fn a_frames_box_and_a_track_on_a_cells_pin_go_with_its_lines() {
    let mut diagram = Diagram::new(&[
        ("a", &["a1", "row_a"]),
        ("b", &["b1", "b2", "b3", "b4", "b5", "b6"]),
    ]);
    diagram.with_contact("row_a", contact::Kind::RAIL);
    diagram.pin("pin", "row_a", 500, 700);
    let mut held = diagram.frames[0].tracks[0].clone();
    held.label = "held".to_owned();
    held.wires[0].stops = vec!["pin".to_owned()];
    diagram.frames[0].tracks.push(held);
    // From the row's bottom to the frame's and to the track, and from the
    // topmost track to the frame's top.
    let around = |out: &LogicalLayout| {
        let frame = out.frames.iter().find(|f| f.name == "a").expect("a");
        let bottom = out.rows["row_a"].y0;
        [
            bottom - frame.y0,
            out.tracks["held"].y - bottom,
            frame.y1 - out.nodes["a1"].1,
        ]
    };
    let alone = diagram.place();
    diagram.above("row_a", "b4");
    let out = diagram.place();
    assert_holds(&out);
    assert!(out.rows["row_a"].y0 > alone.rows["row_a"].y0 + 1.0);
    for (now, was) in around(&out).into_iter().zip(around(&alone)) {
        assert!((now - was).abs() < 1e-6, "{now} {was}");
    }
}

#[test]
fn a_capacitors_frame_that_was_stretched_moves() {
    // A capacitor over a transistor row, which has no track of its own, as a
    // Miller OTA whose zero is a transistor has.
    let a: Vec<String> = (0..14).map(|k| format!("a{k}")).collect();
    let mut a: Vec<&str> = a.iter().map(String::as_str).collect();
    a.splice(7..7, ["row_a", "row_b", "row_c"]);
    let mut diagram = Diagram::new(&[("a", &a), ("b", &["row_cc", "row_mz"])]);
    diagram.with_contact("row_cc", contact::Kind::TERMINAL);
    diagram.with_contact("row_mz", contact::Kind::SD);
    let alone = diagram.place();
    let height = |out: &LogicalLayout, row: &str| {
        let (y0, y1) = band(out, row);
        y1 - y0
    };
    assert!(height(&alone, "row_cc") > 130.0, "not stretched");
    diagram.pin("plate", "row_cc", 1000, 1200);
    diagram.segment("a0", "plate", segment::Direction::RIGHT);
    diagram.above("row_mz", "a13");
    let out = diagram.place();
    assert_holds(&out);
    for row in ["row_cc", "row_mz"] {
        assert!((height(&out, row) - height(&alone, row)).abs() < 1e-6);
    }
}

#[test]
fn a_gap_that_nothing_needs_stays_as_the_frame_has_it() {
    // `b` has room above and below its order with `a`, and its lines stay
    // together; `a` stands around `b`, and its one gap grows for it.
    let mut diagram = Diagram::new(&[
        ("a", &["a1", "a2", "a3"]),
        ("b", &["b1", "b2", "b3", "b4"]),
        ("c", &["c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9"]),
    ]);
    let alone = diagram.place();
    diagram.above("a1", "b1");
    diagram.above("b4", "a2");
    diagram.above("c5", "b2");
    let out = diagram.place();
    assert_holds(&out);
    let gap =
        |out: &LogicalLayout, upper: &str, lower: &str| out.nodes[upper].1 - out.nodes[lower].1;
    for (upper, lower) in [
        ("a2", "a3"),
        ("b1", "b2"),
        ("b2", "b3"),
        ("b3", "b4"),
        ("c1", "c9"),
    ] {
        let grown = gap(&out, upper, lower) - gap(&alone, upper, lower);
        assert!(grown.abs() < 1e-6, "{upper} {lower}: {grown}");
    }
}

/// For each two tracks of `crossing`, a run of the first's wire to the right of
/// the second's via, so that the two pass each other where each crosses the
/// other.
fn crossing(diagram: &mut Diagram, crossing: &[(&str, &str)]) {
    for (k, (track, over)) in crossing.iter().enumerate() {
        let end = format!("{track}.end{k}");
        diagram.wire(track, &end);
        diagram.left_of(over, &end);
    }
}

/// That no wire of `a` lies on one of `b`, all of which pass each other.
fn assert_apart(out: &LogicalLayout, a: &[&str], b: &[&str]) {
    let across = |track: &str| (out.tracks[track].x0, out.tracks[track].x1);
    for one in a {
        for other in b {
            let (p, q) = (across(one), across(other));
            assert!(
                p.0.max(q.0) < p.1.min(q.1),
                "{one} and {other} don't pass: {p:?} {q:?}"
            );
            let apart = (out.nodes[*one].1 - out.nodes[*other].1).abs();
            assert!(apart >= 8.0 - 1e-6, "{one} and {other}: {apart}");
        }
    }
}

#[test]
fn two_runs_that_pass_each_other_dont_lie_on_each_other() {
    // `a2` and `b2` would stand at one height, as nothing says which is above.
    let mut diagram = Diagram::new(&[("a", &["a1", "a2", "a3"]), ("b", &["b1", "b2", "b3"])]);
    diagram.above("a1", "b2");
    diagram.above("a2", "b3");
    diagram.above("b1", "a2");
    diagram.above("b2", "a3");
    crossing(&mut diagram, &[("a2", "b2"), ("b2", "a2")]);
    let out = diagram.place();
    assert_holds(&out);
    assert_apart(&out, &["a2"], &["b2"]);
}

/// Two frames of tracks whose wires all pass each other.
fn all_crossing(a: &[&str], b: &[&str]) -> Diagram {
    let mut diagram = Diagram::new(&[("a", a), ("b", b)]);
    let all = a.iter().flat_map(|&a| b.iter().map(move |&b| (a, b)));
    crossing(
        &mut diagram,
        &all.flat_map(|(a, b)| [(a, b), (b, a)]).collect::<Vec<_>>(),
    );
    diagram
}

#[test]
fn frames_whose_runs_all_pass_each_other_take_the_height_that_they_need() {
    // Of two frames that nothing else relates, whose lines stand level.
    let (a, b) = (["a1", "a2"], ["b1", "b2"]);
    let mut diagram = all_crossing(&a, &b);
    let out = diagram.place();
    assert_eq!(out.order_conflicts, [""; 0]);
    assert_apart(&out, &a, &b);

    // And of frames whose orders contradict each other, but for these.
    diagram.above("a2", "a1");
    let out = diagram.place();
    assert_eq!(out.order_conflicts.len(), 1);
    assert_apart(&out, &a, &b);
}

#[test]
fn a_frames_runs_go_between_those_of_a_taller_one_that_they_pass() {
    // `b`'s wires leave room between them for `a`'s, so that the two frames need
    // no more height than `b` has.
    let (a, b) = (["a1", "a2"], ["b1", "b2", "b3", "b4"]);
    let height = |diagram: &Diagram| {
        let [_, y0, _, y1] = diagram.place().cell_box;
        y1 - y0
    };
    let mut diagram = all_crossing(&a, &b);
    assert_apart(&diagram.place(), &a, &b);
    let alone = Diagram::new(&[("a", &a), ("b", &b)]);
    assert!((height(&diagram) - height(&alone)).abs() < 1e-6);
    // With `a1` on top, `a2` still goes between two of `b`'s, and the frames grow
    // by one track.
    diagram.above("a1", "b1");
    let out = diagram.place();
    assert_holds(&out);
    assert_apart(&out, &a, &b);
    let nodes = alone.place().nodes;
    let track = nodes["b1"].1 - nodes["b2"].1;
    assert!((height(&diagram) - height(&alone) - track).abs() < 1e-6);
}

#[test]
fn runs_that_dont_pass_each_other_stay_level() {
    let mut diagram = Diagram::new(&[("a", &["a1", "a2"]), ("b", &["b1", "b2"])]);
    let alone = diagram.place();
    for (track, end) in [("a1", "a1.end"), ("b1", "b1.end")] {
        diagram.wire(track, end);
    }
    diagram.left_of("a1.end", "b1");
    let out = diagram.place();
    assert!(out.tracks["a1"].x1 < out.tracks["b1"].x0);
    for track in ["a1", "a2", "b1", "b2"] {
        assert_eq!(out.nodes[track].1, alone.nodes[track].1);
    }
}

#[test]
fn a_wire_to_the_cells_edge_doesnt_lie_on_a_wire_that_it_passes() {
    for side in [boundary::Side::LEFT, boundary::Side::RIGHT] {
        let mut diagram = Diagram::new(&[("a", &["a1", "a2"]), ("b", &["b1", "b2"])]);
        diagram.graph.nodes.push(Node {
            kind: Some(node::Kind::Boundary(Box::new(Boundary {
                name: "port".to_owned(),
                side: EnumValue::from(side),
                ..Default::default()
            }))),
            ..Default::default()
        });
        diagram.stop("a1", "port");
        diagram.wire("b1", "b1.end");
        // `b1`'s wire stands between `a1`'s via and the edge.
        if side == boundary::Side::RIGHT {
            diagram.segment("a1", "port", segment::Direction::RIGHT);
            diagram.left_of("a1", "b1");
        } else {
            diagram.segment("port", "a1", segment::Direction::RIGHT);
            diagram.left_of("b1.end", "a1");
        }
        let out = diagram.place();
        assert_eq!(out.order_conflicts, [""; 0]);
        let edge = if side == boundary::Side::RIGHT { 2 } else { 0 };
        assert_eq!(out.nodes["port"].0, out.cell_box[edge]);
        assert_apart(&out, &["a1"], &["b1"]);
    }
}

#[test]
fn a_strap_on_a_rail_of_each_frame_lies_on_both() {
    // The two rails stand level already, and `c` leaves room above them.
    let mut diagram = Diagram::new(&[
        ("a", &["row_a"]),
        ("b", &["row_b"]),
        ("c", &["c1", "c2", "row_c"]),
    ]);
    diagram.above("c1", "row_a");
    for (row, pin) in [("row_a", "on_a"), ("row_b", "on_b")] {
        let rail = format!("{row}.rail");
        diagram.rail(row, &rail);
        diagram.pin_on(pin, &rail);
    }
    let alone = diagram.place();
    diagram.segment("on_a", "on_b", segment::Direction::RIGHT);
    let out = diagram.place();
    assert_holds(&out);
    let (rail, strap) = (&out.rows["row_b"], out.nodes["on_b"]);
    assert!(rail.x0 + 1.0 < strap.0, "the strap ends at the rail's edge");
    for row in ["row_a", "row_b"] {
        assert_eq!(band(&out, row), band(&alone, row));
    }
}

#[test]
fn a_wire_doesnt_lie_on_a_rail_that_it_passes() {
    // `b2` has the rail's height, between `a1` and `a2`, which nothing orders
    // against the rail but by their frame.
    let mut diagram = Diagram::new(&[("a", &["a1", "row_rail", "a2"]), ("b", &["b1", "b2", "b3"])]);
    diagram.rail("row_rail", "rail");
    diagram.above("a1", "b2");
    diagram.above("b2", "a2");
    diagram.above("b1", "row_rail");
    diagram.above("row_rail", "b3");
    // The wire from `b2` runs to the left of the rail's middle.
    diagram.pin_on("on_rail", "rail");
    diagram.via("b2.end");
    diagram.stop("b2", "b2.end");
    diagram.segment("b2.end", "b2", segment::Direction::RIGHT);
    diagram.left_of("b2.end", "on_rail");
    diagram.left_of("on_rail", "b2");
    let out = diagram.place();
    assert_holds(&out);
    let (rail, wire) = (&out.rows["row_rail"], &out.tracks["b2"]);
    assert_eq!(rail.kind, crate::logical::RowKind::Taps);
    assert!(
        rail.x0.max(wire.x0) < rail.x1.min(wire.x1),
        "they don't pass"
    );
    let middle = f64::midpoint(rail.y0, rail.y1);
    assert!((middle - out.nodes["b2"].1).abs() >= 11.0);
}

#[test]
fn a_contradiction_names_its_orders_and_the_rest_hold() {
    let mut diagram = Diagram::new(&[
        ("a", &["a1", "a2"]),
        ("b", &["b1", "b2"]),
        ("c", &["c1", "c2"]),
    ]);
    diagram.above("c2", "a1");
    diagram.above("a2", "b1");
    diagram.above("b2", "a1");
    let out = diagram.place();
    assert_eq!(
        out.order_conflicts,
        [
            "these can't hold together: `a2` above `b1` (top_to_bottom(a2, b1)); `b2` above `a1` \
             (top_to_bottom(b2, a1)); frame `a` stands `a1` above `a2`; frame `b` stands `b1` \
             above `b2`"
        ]
    );
    assert_eq!(out.heights_between_frames, OrdersHeld { all: 3, broken: 1 });
    assert_top_down(&out, &["c1", "c2", "a1", "a2", "b1", "b2"]);

    // Within a frame too, whose text says otherwise.
    let mut diagram = Diagram::new(&[("a", &["a1", "a2"])]);
    let before = diagram.place();
    diagram.above("a2", "a1");
    let out = diagram.place();
    assert_eq!(out.nodes, before.nodes);
    assert_eq!(
        out.order_conflicts,
        [
            "these can't hold together: `a2` above `a1` (top_to_bottom(a2, a1)); the layout stands \
             `a1` above `a2`"
        ]
    );
}

#[test]
fn a_height_that_no_row_or_track_gives_holds_its_orders() {
    // A strap between two columns, `s0` to `s1`, on no line of a frame.
    let mut diagram = Diagram::new(&TWO);
    for end in ["s0", "s1"] {
        diagram.via(end);
    }
    diagram.segment("s0", "s1", segment::Direction::RIGHT);
    let free = diagram.place().nodes["s0"].1;
    diagram.segment("a1", "s0", segment::Direction::DOWN);
    assert_eq!(diagram.place().nodes["s0"].1, free);
    diagram.segment("s1", "b2", segment::Direction::DOWN);
    diagram.above("a2", "s1");
    let out = diagram.place();
    assert_holds(&out);
    assert_top_down(&out, &["a1", "row_a", "a2", "s1", "b2"]);
    assert_eq!(out.nodes["s0"].1, out.nodes["s1"].1);
}

#[test]
fn a_promised_height_holds_beside_the_orders() {
    // Two rows of cells whose middles a parent aligns.
    let c: Vec<String> = (0..24).map(|k| format!("c{k}")).collect();
    let c: Vec<&str> = c.iter().map(String::as_str).collect();
    let mut diagram = Diagram::new(&[
        ("a", &["a1", "row_a"]),
        ("b", &["row_b", "b1", "b2"]),
        ("c", &c),
    ]);
    let envs: Vec<[i64; 4]> = (diagram.rows.rows.iter())
        .map(|r| r.envelope.as_option().expect("an envelope"))
        .map(|e| [e.x0, e.y0, e.x1, e.y1])
        .collect();
    for (instance, row, env) in [("X1", "row_a", envs[0]), ("X2", "row_b", envs[1])] {
        let [x0, y0, x1, _] = env;
        diagram.children.push(ChildPlacementInput {
            instance: instance.to_owned(),
            row: row.to_owned(),
            outline_nm: env,
            features: vec![ChildFeatureInput {
                id: "mid".to_owned(),
                port: String::new(),
                pin_key: String::new(),
                landmark: "mid".to_owned(),
                rect_nm: [x0, y0 + HEIGHT / 2, x1, y0 + HEIGHT / 2],
                landmark_qnm: Some((y0 + HEIGHT / 2) * 4),
                is_vertical_landmark: false,
                is_horizontal_landmark: true,
                attached_contacts: Vec::new(),
                on_left: false,
                on_right: false,
                on_bottom: false,
                on_top: false,
                spans_x: true,
                spans_y: false,
            }],
            promised_axes: Vec::new(),
        });
    }
    diagram.children[0].promised_axes = vec![PromisedAxisCoincidence {
        axis: "horizontal",
        first: "child.X1:lm:mid".to_owned(),
        second: "child.X2:lm:mid".to_owned(),
        reason: "align_lines".to_owned(),
    }];
    // How far the rows' middles stand apart, not the landmarks, which are drawn
    // level within rows that stand near enough.
    let apart = |out: &LogicalLayout| {
        let middle = |row: &str| f64::midpoint(out.rows[row].y0, out.rows[row].y1);
        (middle("row_a") - middle("row_b")).abs()
    };
    assert!(apart(&diagram.place()) < 1e-6);
    // `c` leaves `row_a` room above and `row_b` room below, where each would
    // stand by itself.
    diagram.above("row_a", "c17");
    diagram.above("c2", "row_b");
    diagram.above("a1", "c18");
    let out = diagram.place();
    assert_holds(&out);
    assert!(apart(&out) < 1e-6);
    // An order that the promise can't hold with goes before it.
    diagram.above("b2", "row_a");
    let out = diagram.place();
    assert_holds(&out);
    assert!(apart(&out) > 1.0);
}

#[test]
fn a_track_that_a_piece_of_a_column_joins_to_a_row_under_it_stands_above_it() {
    // No order and no escape says so.
    let mut diagram = Diagram::new(&[("", &["t1", "row_a", "t2"])]);
    diagram.graph.orders.clear();
    diagram.pin("contact", "row_a", 500, 700);
    for (start, end, direction) in [
        ("contact", "t1", segment::Direction::UP),
        ("t1", "contact", segment::Direction::DOWN),
    ] {
        diagram.graph.segments.clear();
        diagram.segment(start, end, direction);
        let out = diagram.place();
        assert_eq!(out.order_conflicts, [""; 0]);
        assert_eq!((out.heights.all, out.heights.broken), (1, 0));
        assert_top_down(&out, &["t1", "row_a"]);
    }
}

#[test]
fn a_scripts_frames_hold_the_orders_between_them() {
    let rows = [
        ("a_top", "a", 0, 2000),
        ("a_bottom", "a", 0, 0),
        ("b_top", "b", 5000, 2000),
        ("b_bottom", "b", 5000, 0),
    ];
    let out = script(
        &rows,
        &["p", "q"],
        &[
            ["row.a_top", "p"],
            ["p", "row.a_bottom"],
            ["row.b_top", "q"],
            ["q", "row.b_bottom"],
            ["row.b_bottom", "p"],
        ],
        &[],
    );
    assert_holds(&out);
    assert_from_the_top_down(&out, &["b_top", "q", "b_bottom", "p", "a_bottom"]);
}

#[test]
fn a_scripts_stacks_can_hold_together() {
    // Nothing orders `p` and `q` of one frame, nor `u` and `v` of the other, but
    // `q` above `u` and `v` above `p`: with `p` over `q`, `v` has to stand over
    // `u`.
    let rows = [("a_row", "a", 0, 0), ("b_row", "b", 5000, 0)];
    let on = |lane: &'static str, row: &'static str| [lane, row];
    let mut orders = vec![
        on("p", "row.a_row"),
        on("q", "row.a_row"),
        on("u", "row.b_row"),
        on("v", "row.b_row"),
        ["q", "u"],
        ["v", "p"],
    ];
    let out = script(&rows, &["p", "q", "u", "v"], &orders, &[]);
    assert_holds(&out);
    assert_from_the_top_down(&out, &["q", "u"]);
    assert_from_the_top_down(&out, &["v", "p"]);
    // The other way round.
    orders.truncate(4);
    orders.extend([["p", "v"], ["u", "q"]]);
    let out = script(&rows, &["p", "q", "u", "v"], &orders, &[]);
    assert_holds(&out);
    assert_from_the_top_down(&out, &["p", "v"]);
    assert_from_the_top_down(&out, &["u", "q"]);
}

/// A seeded generator (splitmix64).
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

#[test]
fn a_conflict_is_reported_exactly_where_the_orders_make_a_cycle() {
    let mut random = Random(1);
    let (mut contradictory, mut sound) = (0, 0);
    for _ in 0..400 {
        let names: Vec<Vec<String>> = (0..3)
            .map(|f| (0..4).map(|k| format!("f{f}t{k}")).collect())
            .collect();
        let frames: Vec<Vec<&str>> = (names.iter())
            .map(|lines| lines.iter().map(String::as_str).collect())
            .collect();
        let frames: Vec<(&str, &[&str])> = (["f0", "f1", "f2"].iter())
            .zip(&frames)
            .map(|(&frame, lines)| (frame, &lines[..]))
            .collect();
        let mut diagram = Diagram::new(&frames);
        let mut below: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for (_, lines) in &frames {
            for two in lines.windows(2) {
                below.entry(two[0]).or_default().insert(two[1]);
            }
        }
        for _ in 0..random.below(7) + 1 {
            let f = random.below(3);
            let upper = frames[f].1[random.below(4)];
            let lower = frames[(f + 1 + random.below(2)) % 3].1[random.below(4)];
            diagram.above(upper, lower);
            below.entry(upper).or_default().insert(lower);
        }
        let reaches = |from: &str| {
            let mut seen: BTreeSet<&str> = BTreeSet::new();
            let mut next: Vec<&str> = below.get(from).into_iter().flatten().copied().collect();
            while let Some(line) = next.pop() {
                if seen.insert(line) {
                    next.extend(below.get(line).into_iter().flatten());
                }
            }
            seen.contains(from)
        };
        let cycle = below.keys().any(|line| reaches(line));
        let out = diagram.place();
        assert_eq!(out.order_conflicts.is_empty(), !cycle);
        assert_eq!(out.heights.broken == 0, !cycle);
        for (_, lines) in &frames {
            assert_top_down(&out, lines);
        }
        contradictory += usize::from(cycle);
        sound += usize::from(!cycle);
    }
    assert!(contradictory > 50 && sound > 50, "{contradictory} {sound}");
}
