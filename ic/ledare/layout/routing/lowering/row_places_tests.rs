//! What moves with the native rows and the rows that the solve decides, as
//! row_places.py gives them, each answer the Python's from a scratch run
//! on the hand-written rows: in two frames side by side, a pin and two
//! objects anchored, one of them outside every row's envelope, others
//! within one row's envelope or none; in one frame; the first frame of two
//! rows, whose bottom one stays; and the first frame holding no row,
//! refused where the solve decides the frames.

use lowering_rust_proto::ledare::lowering;

#[path = "request_testing.rs"]
mod request_testing;

use request_testing::graph::pin::NativeArea;
use request_testing::{first, object, one_frame, pin, rect, request, request_pin, rows};

use super::*;

fn pairs(map: &Ordered<String, impl std::fmt::Display>) -> String {
    map.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn shape_text(s: &Shape) -> String {
    let r = &s.rect;
    format!(
        "{} {} ({}, {}, {}, {})",
        s.layer, s.net, r.x0, r.y0, r.x1, r.y1
    )
}

fn anchored_text(found: &Anchored) -> String {
    [
        format!("rows_at {}", pairs(&found.rows_at)),
        format!("pin_rows {}", pairs(&found.pin_rows)),
        format!("object_rows {}", pairs(&found.object_rows)),
        format!("pin_frames {}", pairs(&found.pin_frames)),
        format!("object_frames {}", pairs(&found.object_frames)),
    ]
    .join("\n")
}

fn free_text(found: Result<(Vec<String>, Vec<String>), String>) -> String {
    match found {
        Ok((names, free)) => format!("{} / {}", names.join(" "), free.join(" ")),
        Err(refused) => format!("refused: {refused}"),
    }
}

/// The hand-written request on `rows`.
fn on(rows: placed_rust_proto::ledare::rows::Rows) -> lowering::Request {
    let mut m = first("sky130A");
    *m.placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default() = rows;
    m
}

#[test]
fn what_moves_with_frames_side_by_side_is_the_pythons() {
    let mut given = rows();
    given.least.clear();
    given.stated.clear();
    let window = given.pins[0].shape.as_option().expect("a window").clone();
    let mut m = on(given.clone());
    m.pins.push(request_pin("upper.a.sd.0", window.clone()));
    let mut moved = window;
    moved.rect.get_or_insert_default().y0 += 10;
    m.pins.push(request_pin("moved", moved));
    let g = m.graph.get_or_insert_default();
    g.nodes.push(pin("pc", "upper.a.sd.0", NativeArea::OFF));
    g.nodes.push(pin("pd", "moved", NativeArea::OFF));
    let objects = &mut m.objects.get_or_insert_default().objects;
    objects.push(object(
        "metal.upper.a",
        given.objects[2].rect.as_option().expect("a rect").clone(),
    ));
    objects.push(object("inside", rect(-2000, -1500, -1000, -1000)));
    // An object within a row's height but beside it, which a frame's
    // envelope leaves out, and one that the rows anchor, outside every
    // row's envelope.
    objects.push(object("beside", rect(600, 200, 700, 300)));
    objects.push(object("far", rect(5000, 5000, 5100, 5100)));
    let rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    rows.objects
        .push(object("far", rect(5000, 5000, 5100, 5100)));
    rows.anchors.push(placed_rust_proto::ledare::rows::Anchor {
        name: "far".into(),
        row: "upper".into(),
        ..Default::default()
    });
    let req = request(&m);
    let placed = req.placed.native_rows.as_ref();
    let objects = req.objects.clone().unwrap_or_default();
    assert_eq!(
        anchored_text(&anchored(placed, &req.graph, &req.pins, &objects)),
        EXPECTED_ANCHORED
    );
    let frames: Vec<String> = shape_frames(placed)
        .iter()
        .map(|(s, f)| format!("{}={f}", shape_text(s)))
        .collect();
    assert_eq!(frames.join("; "), EXPECTED_SHAPE_FRAMES);
    assert_eq!(free_text(free_rows(placed, true)), EXPECTED_FREE[0]);
    assert_eq!(free_text(free_rows(placed, false)), EXPECTED_FREE[1]);
}

#[test]
fn what_moves_with_rows_in_one_frame_is_the_pythons() {
    let req = request(&on(one_frame()));
    let placed = req.placed.native_rows.as_ref();
    assert_eq!(
        free_text(free_rows(placed, true)),
        EXPECTED_ONE_FRAME_FREE[0]
    );
    assert_eq!(
        free_text(free_rows(placed, false)),
        EXPECTED_ONE_FRAME_FREE[1]
    );
    let objects = req.objects.clone().unwrap_or_default();
    assert_eq!(
        anchored_text(&anchored(placed, &req.graph, &req.pins, &objects)),
        EXPECTED_ONE_FRAME_ANCHORED
    );
    assert!(shape_frames(placed).is_empty());
    // No rows, or one: none of them free.
    assert_eq!(free_text(free_rows(None, true)), " / ");
}

#[test]
fn the_first_frames_bottom_row_stays_where_it_stands() {
    // Both rows in the first frame: the lower, cc, stays.
    let mut given = rows();
    given.least.truncate(1);
    given.stated.clear();
    given.rows[1].frame = "left".into();
    given.frames[0].rows = vec!["upper".into(), "cc".into()];
    given.frames[1].rows.clear();
    let req = request(&on(given));
    let placed = req.placed.native_rows.as_ref();
    assert_eq!(free_text(free_rows(placed, true)), EXPECTED_TWO_IN_FIRST[0]);
    assert_eq!(
        free_text(free_rows(placed, false)),
        EXPECTED_TWO_IN_FIRST[1]
    );
}

#[test]
fn a_first_frame_of_no_row_is_refused_where_the_frames_are_free() {
    let mut given = rows();
    given.least.truncate(1);
    given.stated.clear();
    given.rows[0].frame = "right".into();
    given.frames[0].rows = vec!["cc".into()];
    let req = request(&on(given));
    let placed = req.placed.native_rows.as_ref();
    assert_eq!(free_text(free_rows(placed, true)), EXPECTED_EMPTY_FRAME[0]);
    assert_eq!(free_text(free_rows(placed, false)), EXPECTED_EMPTY_FRAME[1]);
}

// The Python's answers.
const EXPECTED_ANCHORED: &str = "rows_at $row.upper=120 $row.cc=-40 $frame.left=-4000 $frame.right=2500\npin_rows pc=$row.upper pd=$row.upper\nobject_rows row.upper=$row.upper metal.upper.a=$row.upper inside=$row.cc far=$row.upper\npin_frames pc=$frame.left pd=$frame.left\nobject_frames row.upper=$frame.left metal.upper.a=$frame.left inside=$frame.right far=$frame.left";
const EXPECTED_SHAPE_FRAMES: &str =
    "m1 a (-100, 300, 100, 600)=$frame.left; m4 x (-3000, -2000, 3000, 50)=$frame.right";
const EXPECTED_FREE: [&str; 2] = [
    "$row.upper $row.cc $frame.left $frame.right / $row.cc $frame.right",
    "$row.upper $row.cc $frame.left $frame.right / ",
];
const EXPECTED_ONE_FRAME_FREE: [&str; 2] =
    ["$row.upper $row.cc / $row.upper", "$row.upper $row.cc / "];
const EXPECTED_ONE_FRAME_ANCHORED: &str = "rows_at $row.upper=120 $row.cc=-40\npin_rows \nobject_rows row.upper=$row.upper\npin_frames \nobject_frames ";
const EXPECTED_TWO_IN_FIRST: [&str; 2] = [
    "$row.upper $row.cc $frame.left $frame.right / $row.upper $frame.right",
    "$row.upper $row.cc $frame.left $frame.right / ",
];
const EXPECTED_EMPTY_FRAME: [&str; 2] = [
    "refused: frame left holds no row, where the first frame's bottom row stays where it stands as the rows are placed again",
    "$row.upper $row.cc $frame.left $frame.right / ",
];
