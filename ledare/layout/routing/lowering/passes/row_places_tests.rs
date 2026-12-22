// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What moves with the native rows and the rows that the solve decides,
//! each answer derived from the hand-written rows: in two frames
//! side by side, a pin and two objects anchored, one of them outside every
//! row's envelope, others within one row's envelope or none; in one frame;
//! the first frame of two rows, whose bottom one stays; and the first frame
//! holding no row, refused where the solve decides the frames.

use lowering_rust_proto::ledare::lowering;

#[path = "../testing/request_testing.rs"]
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
fn frames_move_anchored_objects_and_shapes_with_their_rows() {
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
fn one_frame_moves_native_shapes_pins_and_objects_with_their_rows() {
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

// Derived from testdata/rows.txtpb: offsets are upper=120, cc=-40,
// left=-4000, right=2500. pc's exact window anchors to upper; pd differs
// by y0+10, so instead fits upper's [-500,500] x [100,900] envelope.
// row.upper and metal.upper.a match their native bounds; inside fits cc's
// [-3000,3000] x [-2000,50]. beside fails upper's x bounds; far matches
// an explicit upper anchor even outside all envelopes. R1.a is outside
// both. Mapping each owned row to its frame gives the frame fields in
// the same pin/object order. Ignoring explicit anchors loses far; using
// y containment alone incorrectly includes beside.
const EXPECTED_ANCHORED: &str = "rows_at $row.upper=120 $row.cc=-40 $frame.left=-4000 $frame.right=2500\npin_rows pc=$row.upper pd=$row.upper\nobject_rows row.upper=$row.upper metal.upper.a=$row.upper inside=$row.cc far=$row.upper\npin_frames pc=$frame.left pd=$frame.left\nobject_frames row.upper=$frame.left metal.upper.a=$frame.left inside=$frame.right far=$frame.left";
// Owners, not geometry, assign shapes[2] (m1 a) to upper/left and
// shapes[0] (m4 x) to cc/right, in the owners' order 2 then 0.
// The unowned nwell is absent; sorting by shape order would reverse them.
const EXPECTED_SHAPE_FRAMES: &str =
    "m1 a (-100, 300, 100, 600)=$frame.left; m4 x (-3000, -2000, 3000, 50)=$frame.right";
// Variables follow row order upper,cc then frame order left,right.
// With free gaps, first frame's bottom row (upper) and frame (left)
// stay fixed, leaving cc,right free. Without free gaps nothing is free.
const EXPECTED_FREE: [&str; 2] = [
    "$row.upper $row.cc $frame.left $frame.right / $row.cc $frame.right",
    "$row.upper $row.cc $frame.left $frame.right / ",
];
// With no frame records, variables are upper,cc; bottom cc is fixed,
// so only upper is free. No free gaps means no free variables.
const EXPECTED_ONE_FRAME_FREE: [&str; 2] =
    ["$row.upper $row.cc / $row.upper", "$row.upper $row.cc / "];
// The one-frame request has only the native upper bound among its
// objects: row.upper is anchored at 120, cc at -40. Original pa/pb
// windows [-800,1200] cross both envelopes and anchor nowhere, as does
// R1.a's y=[0,400]. Frames and their shape assignments are empty.
const EXPECTED_ONE_FRAME_ANCHORED: &str = "rows_at $row.upper=120 $row.cc=-40\npin_rows \nobject_rows row.upper=$row.upper\npin_frames \nobject_frames ";
const EXPECTED_TWO_IN_FIRST: [&str; 2] = [
    "$row.upper $row.cc $frame.left $frame.right / $row.upper $frame.right",
    "$row.upper $row.cc $frame.left $frame.right / ",
];
const EXPECTED_EMPTY_FRAME: [&str; 2] = [
    "refused: frame left holds no row, where the first frame's bottom row stays where it stands as the rows are placed again",
    "$row.upper $row.cc $frame.left $frame.right / ",
];

// ---------------------------------------------------------------------------
// The discovery's relations of the rows, their span in the solve and what
// joins it after the discovery (`discovered`, `rows_in_solve`, `later`),
// derived below: a stack, its gap free or pinned, in the single-cut
// pass and after it; three rows, their two gaps held alike; and frames side
// by side, their gap free or pinned. Each Constraints as text.

use constraints::{Chooses, Constraints};
use ledare_literals::quoted;

/// A Constraints as text: its pinned variables, its edges, its rows, its
/// choices and its variables.
fn constraints_lines<S: Solver + Clone>(c: &Constraints<S>) -> Vec<String> {
    let pinned: Vec<String> = c.pinned.iter().map(|(n, v)| format!("{n}={v}")).collect();
    let mut out = vec![format!("pinned {}", pinned.join(", "))];
    for e in &c.edges {
        out.push(format!(
            "edge {} -> {} {} {} [{}]",
            e.before,
            e.after,
            e.distance,
            quoted(&e.reason),
            e.names.join(", ")
        ));
    }
    for r in c.sums() {
        let terms: Vec<String> = r.terms.iter().map(|(n, k)| format!("{n}*{k}")).collect();
        let upper = r.upper.map_or("None".to_string(), |u| u.to_string());
        out.push(format!(
            "sum {} [{}, {upper}] {} [{}]",
            terms.join(" "),
            r.lower,
            quoted(&r.reason),
            r.names.join(", ")
        ));
    }
    for choice in &c.choices {
        for (option, binary) in &choice.options {
            let each: Vec<String> = option
                .iter()
                .map(|d| {
                    format!(
                        "{} -> {} {} {}",
                        d.before,
                        d.after,
                        d.distance,
                        quoted(&d.reason)
                    )
                })
                .collect();
            out.push(format!("choice {binary}: {}", each.join("; ")));
        }
    }
    let variables: Vec<&str> = c.variables.iter().map(String::as_str).collect();
    out.push(format!("variables {}", variables.join(", ")));
    out
}

/// The hand-written rows as one frame's stack: upper above cc, the gap
/// free.
fn stack_rows() -> placed_rust_proto::ledare::rows::Rows {
    let mut given = rows();
    given.frames.clear();
    given.frame_gaps.clear();
    given.align = buffa::MessageField::none();
    for r in &mut given.rows {
        r.frame.clear();
    }
    given.least.truncate(1);
    given.stated.truncate(1);
    given
}

fn gap(nm: i64, free: bool) -> placed_rust_proto::ledare::rows::Gap {
    use placed_rust_proto::ledare::rows::__buffa::oneof::gap::Gap;
    placed_rust_proto::ledare::rows::Gap {
        gap: Some(if free { Gap::AtLeast(nm) } else { Gap::Nm(nm) }),
        ..Default::default()
    }
}

/// The stack with a third row, low, below cc.
fn three_rows() -> placed_rust_proto::ledare::rows::Rows {
    let mut given = stack_rows();
    given.rows.push(placed_rust_proto::ledare::rows::Row {
        name: "low".into(),
        offset: -5000,
        envelope: buffa::MessageField::some(rect(-500, -6000, 500, -4000)),
        ..Default::default()
    });
    given.least.push(200);
    given.stated.push(gap(0, true));
    given
}

/// The three rows with a fourth, lowest, below low.
fn four_rows() -> placed_rust_proto::ledare::rows::Rows {
    let mut given = three_rows();
    given.rows.push(placed_rust_proto::ledare::rows::Row {
        name: "lowest".into(),
        offset: -9000,
        envelope: buffa::MessageField::some(rect(-500, -10000, 500, -8000)),
        ..Default::default()
    });
    given.least.push(100);
    given.stated.push(gap(0, true));
    given
}

/// The hand-written rows' two frames, their gap free, or pinned at `pinned`.
fn framed_rows(pinned: Option<i64>) -> placed_rust_proto::ledare::rows::Rows {
    let mut given = rows();
    given.least.clear();
    given.stated.clear();
    given.frame_gaps = vec![match pinned {
        None => gap(0, true),
        Some(nm) => gap(nm, false),
    }];
    given
}

fn pinned_stack() -> placed_rust_proto::ledare::rows::Rows {
    let mut given = stack_rows();
    given.stated = vec![gap(500, false)];
    given
}

/// The constraints of `given`'s rows that a pass states, the gaps that
/// `alike` holds equal, where it is `dry` the single-cut pass: their
/// discovery's, their span in the solve and what joins it after, with the
/// span's terms, or the refusal's words.
fn placed_constraints(
    given: placed_rust_proto::ledare::rows::Rows,
    alike: &[Vec<usize>],
    dry: bool,
) -> Result<(Constraints<metric::Native>, InSolve), String> {
    let placed = messages::rows_messages::rows_of_message(&given).expect("rows");
    let tech = Tech::new(request_testing::descriptor("sky130A")).expect("the rules");
    let (names, free) = free_rows(Some(&placed), true).expect("free rows");
    let mut at: Vec<(String, i64)> = placed
        .rows
        .iter()
        .map(|r| (format!("$row.{}", r.name), r.offset))
        .collect();
    at.extend(
        placed
            .frames
            .iter()
            .map(|f| (format!("$frame.{}", f.name), f.offset)),
    );
    let pinned: Vec<(&str, i64)> = at
        .iter()
        .filter(|(n, _)| !free.contains(n))
        .map(|(n, v)| (n.as_str(), *v))
        .collect();
    let mut c = Constraints::new(tech.grid(), &pinned, metric::Native);
    let found = discovered(&mut c, Some(&placed), &names, alike)
        .and_then(|()| rows_in_solve(&mut c, Some(&placed), &names))
        .and_then(|in_solve| {
            later(&mut c, &tech, Some(&placed), &names, 1_000_000, dry)?;
            Ok(in_solve)
        });
    match found {
        Ok(in_solve) => Ok((c, in_solve)),
        Err(error) => Err(format!("refused {error:?}")),
    }
}

/// The relations that the discovery, the rows' span and what joins the
/// solve after it state of `given`, its rows free, on sky130A's grid, the
/// rows' span's terms, ties and own variables after them.
fn placed_text(
    given: placed_rust_proto::ledare::rows::Rows,
    alike: &[Vec<usize>],
    dry: bool,
) -> String {
    let (c, in_solve) = match placed_constraints(given, alike, dry) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    let mut lines = constraints_lines(&c);
    let spans: Vec<String> = in_solve
        .spans
        .iter()
        .map(|(n, terms)| {
            let each: Vec<String> = terms
                .iter()
                .map(|(v, k)| format!("{}: {k}", quoted(v)))
                .collect();
            format!("({}, {{{}}})", quoted(n), each.join(", "))
        })
        .collect();
    lines.push(format!("spans [{}]", spans.join(", ")));
    let quoted = |names: &[String]| -> String {
        let each: Vec<String> = names.iter().map(|n| quoted(n)).collect();
        format!("[{}]", each.join(", "))
    };
    lines.push(format!("ties {}", quoted(&in_solve.ties)));
    lines.push(format!("own {}", quoted(&in_solve.own)));
    lines.join("\n")
}

#[test]
fn row_relations_hold_gaps_alignment_latchup_and_frame_clearance() {
    let cases: Vec<(
        &str,
        placed_rust_proto::ledare::rows::Rows,
        Vec<Vec<usize>>,
        bool,
    )> = vec![
        ("stack", stack_rows(), Vec::new(), true),
        ("stack placed", stack_rows(), Vec::new(), false),
        ("stack pinned", pinned_stack(), Vec::new(), false),
        ("three alike", three_rows(), vec![vec![0, 1]], true),
        ("four", four_rows(), Vec::new(), true),
        ("frames", framed_rows(None), Vec::new(), true),
        ("frames placed", framed_rows(None), Vec::new(), false),
        ("frames pinned", framed_rows(Some(300)), Vec::new(), false),
    ];
    let mut found = Vec::new();
    for (name, given, alike, dry) in cases {
        found.push(format!("-- {name}\n{}", placed_text(given, &alike, dry)));
    }
    assert_eq!(found.join("\n"), EXPECTED_IN_SOLVE);
}

#[test]
fn each_gaps_least_as_placed_holds_a_pinned_gap_and_every_sum_of_gaps() {
    // The three rows' leasts as the rows' placement gives them where a row
    // of cells keeps the rules from a row beyond its neighbour, each gap as
    // placed (rows/stacking.rs's `least_apart`), the top gap pinned, as a
    // meet pins it, and the one below free: the discovery and what joins
    // the solve after it hold together, and in the single-cut pass, which
    // frees every gap, each row stays at least as far above the bottom one
    // as placed, so that no sum of gaps that held a bound narrows. A least
    // with the bound folded into the pinned gap, more than it stands as
    // placed, conflicts with its pin (rows/stacking_tests.rs's
    // `bounds_beyond_neighbours_hold_where_the_lowering_moves_the_rows`).
    let mut given = three_rows();
    given.stated = vec![gap(0, false), gap(0, true)];
    let at: Vec<i64> = given.rows.iter().map(|r| r.offset).collect();
    let as_placed = vec![at[0] - at[1], at[1] - at[2]];
    given.least = as_placed.clone();
    let (mut c, _) = placed_constraints(given.clone(), &[], false).expect("the constraints");
    assert_eq!(c.check_differences(), Ok(()));
    let (mut dry, _) = placed_constraints(given.clone(), &[], true).expect("the constraints");
    // The bottom row stays where it stands, the origin's distance to each
    // row the least of its offset.
    assert_eq!(
        dry.distance("$zero", "$row.cc"),
        Ok(Some(i128::from(at[1])))
    );
    assert_eq!(
        dry.distance("$zero", "$row.upper"),
        Ok(Some(i128::from(at[0])))
    );
    let mut folded = given;
    folded.least = vec![as_placed[0] + 20, as_placed[1] - 20];
    let (mut c, _) = placed_constraints(folded, &[], false).expect("the constraints");
    let conflict = c
        .check_differences()
        .expect_err("the pin conflicts with the least");
    assert!(
        format!("{conflict:?}").contains("upper above cc as placed (50 nm, stated 0 nm), pinned"),
        "{conflict:?}"
    );
}

#[test]
fn an_abutting_seam_stays_as_placed_in_the_decision_while_a_free_gap_widens() {
    // Two rows of cells that abut, edge to edge across a gap pinned at 0,
    // the top gap here, their least as placed (rows/stacking.rs's
    // `least_apart`), and a free gap below them. The decision, whose
    // drawing places the rows again at its gaps, holds the pinned gap at
    // its place both ways, so that the seam stays closed in the drawing,
    // and leaves the free gap at least its least, unbounded, so that it
    // widens where the routing asks. The single-cut pass frees every
    // statement (`stated_gaps`' `dry`), the pin among them, but draws
    // nothing: it only finds the vias whose connections may be by one cut.
    let mut given = three_rows();
    given.stated = vec![gap(0, false), gap(0, true)];
    let at: Vec<i64> = given.rows.iter().map(|r| r.offset).collect();
    given.least = vec![at[0] - at[1], at[1] - at[2]];
    let (mut decision, _) = placed_constraints(given.clone(), &[], false).expect("constraints");
    let seam = i128::from(at[0] - at[1]);
    assert_eq!(
        decision.between("$row.cc", "$row.upper"),
        Ok((Some(seam), Some(seam)))
    );
    let free = decision.between("$zero", "$row.cc").expect("a bound");
    assert_eq!(free, (Some(i128::from(at[1])), None));
    let (mut dry, _) = placed_constraints(given, &[], true).expect("constraints");
    assert_eq!(
        dry.between("$row.cc", "$row.upper").expect("a bound").0,
        Some(seam)
    );
}

#[test]
fn the_span_is_held_of_one_stack_or_of_two_frames_or_more() {
    // Rows that the discovery's relations, the span and what joins the
    // solve after it all build (`placed_constraints`, as a room's
    // completion builds them, which never optimizes the span), each case's
    // build asserted apart from what `span_held` says of its span, which a
    // pass optimizes.
    //
    // - The stack (upper, cc, of no frame) and rows of one frame's name, f,
    //   with no frames: each two neighbours a gap, which `adjacent` pairs as
    //   the span's stack takes them; held. A check that refused any frame's
    //   name but '' where none stand would refuse f.
    // - Three rows, low of frame x below cc of none, one gap's least as
    //   `adjacent` pairs them (upper and cc): low isn't tied to cc, so the
    //   span, upper's offset with low's fixed, would move rows that no
    //   relation ties to the bottom one. Refused at cc and low, the first
    //   neighbours of two frames; a check of the first two rows alone, or
    //   one that passed over '', would hold it.
    // - The two frames side by side: held. Frame left alone, cc in it below
    //   upper: its width is its offset across, which stays where it stands
    //   and which only a relation between two frames names; refused.
    let mut named = stack_rows();
    for r in &mut named.rows {
        r.frame = "f".into();
    }
    let mut split = three_rows();
    split.rows[2].frame = "x".into();
    split.least.truncate(1);
    split.stated.truncate(1);
    let mut lone = framed_rows(None);
    lone.rows[1].frame = "left".into();
    lone.frames.truncate(1);
    lone.frames[0].rows = vec!["upper".into(), "cc".into()];
    lone.frame_gaps.clear();
    lone.least = vec![340];
    let why = "where no frames stand: the solve moves the rows as one stack, whose gaps pair \
               neighbours of one frame";
    for (name, given, said) in [
        ("stack", stack_rows(), None),
        ("one frame's name", named, None),
        (
            "two frames' names",
            split,
            Some(format!("rows cc and low are in frames '' and 'x', {why}")),
        ),
        ("frames", framed_rows(None), None),
        (
            "a lone frame",
            lone,
            Some(
                "frame left is the only frame, where frames side by side are two or more; one \
                 frame's rows are given with no frames"
                    .to_string(),
            ),
        ),
    ] {
        let placed = messages::rows_messages::rows_of_message(&given).expect("rows");
        assert!(
            placed_constraints(given, &[], true).is_ok(),
            "{name}: the build"
        );
        let found = match span_held(&placed) {
            Ok(()) => None,
            Err(Error::Metric(metric::Error::Refused(text))) => Some(text),
            Err(error) => panic!("{name}: not a refusal: {error:?}"),
        };
        assert_eq!(found, said, "{name}");
    }
}

#[test]
fn rows_or_frames_of_one_name_are_refused_where_the_solve_moves_them() {
    // The stack's rows both named upper, and the frames side by side both
    // named left, their rows of left: where the solve moves them (free
    // gaps), each row by its offset's variable, $row.<name>, and each frame
    // across by $frame.<name>, two of one name are one variable, which
    // can't stand in two places; refused, naming it. Where it moves none,
    // each is read where it stands, and taken. A check of the rows alone
    // would take the frames; one that came whatever the gaps would refuse
    // a drawing that moves no row.
    let mut rows = stack_rows();
    rows.rows[1].name = "upper".into();
    let mut frames = framed_rows(None);
    frames.frames[1].name = "left".into();
    frames.rows[1].frame = "left".into();
    frames.least = vec![340];
    for (given, free, fixed) in [
        (
            rows,
            "refused: row upper comes twice, where the solve moves each row by its name",
            "$row.upper $row.upper / ",
        ),
        (
            frames,
            "refused: frame left comes twice, where the solve moves each frame across by its \
             name",
            "$row.upper $row.cc $frame.left $frame.left / ",
        ),
    ] {
        let placed = messages::rows_messages::rows_of_message(&given).expect("rows");
        assert_eq!(free_text(free_rows(Some(&placed), true)), free);
        assert_eq!(free_text(free_rows(Some(&placed), false)), fixed);
    }
}

#[test]
fn a_frames_rows_apart_are_refused_where_the_solve_moves_them() {
    // The frames side by side, upper of left and cc of right, with a row
    // low, `low_in`'s, placed `low_at` in the rows' order. Low of left
    // below cc: frame left's rows upper and low stand apart, cc of frame
    // right between them, and the gaps pair only neighbours of one frame,
    // so none ties upper to low, its frame's bottom row; refused where the
    // solve moves the rows (free gaps), naming the frame, its rows apart
    // and the row between, and read where it moves none. Low of right
    // below cc: every frame's rows together, the first frame's bottom row,
    // upper, fixed, the rest free. Cc of right above upper and low of left:
    // together too, though frame right's row comes before frame left's, as
    // every reading of a frame's rows takes them by the rows' frames; the
    // first frame's bottom row is low. A check of the rows in the frames'
    // order would refuse the last; one of neighbours of two frames would
    // refuse all three.
    let given = |low_in: &str, low_at: usize| {
        let mut given = framed_rows(None);
        let mut low = given.rows[0].clone();
        low.name = "low".into();
        low.frame = low_in.into();
        given.rows.insert(low_at, low);
        messages::rows_messages::rows_of_message(&given).expect("rows")
    };
    let mut cc_first = given("left", 1);
    cc_first.rows.swap(0, 1);
    cc_first.rows.swap(0, 2);
    let every = "$row.upper $row.cc $row.low $frame.left $frame.right";
    for (name, placed, free, fixed) in [
        (
            "low of left below cc",
            given("left", 2),
            "refused: frame left's rows upper and low stand apart, row cc of frame right between \
             them, where the solve moves each frame's rows as a stack, whose gaps pair \
             neighbours of one frame"
                .to_string(),
            format!("{every} / "),
        ),
        (
            "low of right below cc",
            given("right", 2),
            format!("{every} / $row.cc $row.low $frame.right"),
            format!("{every} / "),
        ),
        (
            "cc above upper and low of left",
            cc_first,
            "$row.cc $row.upper $row.low $frame.left $frame.right / $row.cc $row.upper \
             $frame.right"
                .to_string(),
            "$row.cc $row.upper $row.low $frame.left $frame.right / ".to_string(),
        ),
    ] {
        assert_eq!(free_text(free_rows(Some(&placed), true)), free, "{name}");
        assert_eq!(free_text(free_rows(Some(&placed), false)), fixed, "{name}");
    }
}

#[test]
fn a_choice_of_the_rows_says_what_it_chooses() {
    // The frames whose gap the layout pins at 300 nm, in a pass that
    // decides (`framed_rows(Some(300))`): the rules between the frames'
    // shapes may ask more than the stated gap, so the pinned gap is the
    // larger of the two, a choice of the frames', stated first
    // (`frames_later`); and their upper row's latch-up limit steps at 15
    // and 20 um as the rows move apart, a choice of its step, stated after.
    // Each says what it chooses, a frame clearance and a latch-up step, which
    // a failure at a limit counts apart (failures.rs's `OpenChoices`), as
    // two tags swapped, or one tag for both, would not.
    let (c, _) = placed_constraints(framed_rows(Some(300)), &[], false).expect("the frames");
    let kinds: Vec<Chooses> = c.choices.iter().map(|c| c.chooses).collect();
    assert_eq!(kinds, [Chooses::FrameSide, Chooses::LatchUpStep]);
}

// Expected records, derived from the fixture and rules below.
// All eight cases below use the hand-written rows, not solved positions.
// Pinned values/edges are nm; sums/choice differences are in grid steps
// of 5 nm. An edge a->b d means b-a>=d. Substituting pinned c=-40
// turns U-C>=340 into U>=300 and C-U>=-15000 into -U>=-14960.
// Pinned stack: original U-C=160 stays, hence -U>=-120, even though
// the independent minimum 340 then contradicts it. These are constraints,
// not a claim that this deliberately inconsistent fixture solves.
// Three rows: C-L>=200 with L=-5000 gives C>=-4800. Four rows:
// L-lowest>=100 with lowest=-9000 gives L>=-8900; C-L>=200 remains.
// Equal gaps: U's bottom=U-20, C's top=C+90, C's bottom=C-1960,
// L's top=L+1000. U-C-110=C-L-2960; with L=-5000,
// U-2C=2150, i.e. 430 steps. The term -2 matters: -1 would differ.
// Latch-up fixture: U-C<=14000 or (U-C<=19000 and U-C>=1000).
// Divide by 5: 2800,3800,200. With C=-40 their constants are
// 2792,3792,192; with U=120 they are 2776,3776,176 on reversed edges.
// The limit values 15/20 um label these two fixture steps; their reach
// figures, not a PDK lookup, give the bounds. For each binary q and bound
// L, one_of emits lhs-200000q>=L-200000, as big=1000000 nm=200000
// steps. Thus e.g. -2792-200000=-202792 and 192-200000=-199808;
// apply the same subtraction to every displayed choice row. The choice
// sum >=1 requires at least one option, not all options.
// Frames: alignment preserves C-U=-160; with U=120, C=-40. Across,
// envelope separation gives right>=-4000+(500+4000)-(-3000-2500)
// =6000; cc's fixture clearance=1200 against the nwell ending at x=700
// strengthens it to -4000+(700+1200+3000)+(2500+4000)=7400.
// Their y-facing alternatives are impossible under the alignment, so
// only the across edge survives, with no free separation choice.
// Ceiling/floor follow envelopes: U+(900-120)=900, U-(120-100)=100,
// C+(50+40)=C+90, C-(-40+2000)=C-1960. Height objective is
// ceiling-floor, width objective right; the stack's is U alone. Ties are
// interior rows bottom-up (none, C, or L,C), or the later frame right;
// only frames introduce own variables ceiling,floor. Variable lists are
// the sorted names of precisely these edges, sums and binaries; names
// lists are empty because row relations have no routing-object names.
// Pinned frames: gap=300 between envelopes gives right<=6300 (1260
// steps), OR right<=7400 (1480 steps) while their shapes still face.
// The nwell top=950 and cc bottom=C-1960 face at clearance 1200 when
// C<950+1960+1200=4110, thus C<=4105 on grid, or -C>=-821 steps.
// The other facing inequality is always true: nwell bottom=C-60 is
// below cc top=C+90+1200. Its fixed row drops out. These alternatives
// produce the frames.pinned.1 binaries and the same big relaxation.
// Dry/placed free cases are equal: an at_least(0) statement strengthens
// no discovery edge. Exact reason strings come from the fixture's reach
// reasons, row/frame names, and the named gap/alignment/clearance rules.
const EXPECTED_IN_SOLVE: &str = r#"-- stack
pinned $row.cc=-40
edge $zero -> $row.upper 300 'upper above cc as far as the rules ask' []
edge $row.upper -> $zero -14960 'held' []
sum $zero*1 $row.upper*-1 $choice.limit.upper.0*-200000 [-202792, None] 'at 15 um' []
sum $zero*1 $row.upper*-1 $choice.limit.upper.1*-200000 [-203792, None] 'at 20 um' []
sum $row.upper*1 $zero*-1 $choice.limit.upper.1*-200000 [-199808, None] 'from the well' []
sum $choice.limit.upper.0*1 $choice.limit.upper.1*1 [1, None] 'rows upper at a step of their latch-up distance' []
choice $choice.limit.upper.0: $row.upper -> $zero -2792 'at 15 um'
choice $choice.limit.upper.1: $row.upper -> $zero -3792 'at 20 um'; $zero -> $row.upper 192 'from the well'
variables $choice.limit.upper.0, $choice.limit.upper.1, $row.upper, $zero
spans [('the rows\' span', {'$row.upper': 1})]
ties []
own []
-- stack placed
pinned $row.cc=-40
edge $zero -> $row.upper 300 'upper above cc as far as the rules ask' []
edge $row.upper -> $zero -14960 'held' []
sum $zero*1 $row.upper*-1 $choice.limit.upper.0*-200000 [-202792, None] 'at 15 um' []
sum $zero*1 $row.upper*-1 $choice.limit.upper.1*-200000 [-203792, None] 'at 20 um' []
sum $row.upper*1 $zero*-1 $choice.limit.upper.1*-200000 [-199808, None] 'from the well' []
sum $choice.limit.upper.0*1 $choice.limit.upper.1*1 [1, None] 'rows upper at a step of their latch-up distance' []
choice $choice.limit.upper.0: $row.upper -> $zero -2792 'at 15 um'
choice $choice.limit.upper.1: $row.upper -> $zero -3792 'at 20 um'; $zero -> $row.upper 192 'from the well'
variables $choice.limit.upper.0, $choice.limit.upper.1, $row.upper, $zero
spans [('the rows\' span', {'$row.upper': 1})]
ties []
own []
-- stack pinned
pinned $row.cc=-40
edge $zero -> $row.upper 300 'upper above cc as far as the rules ask' []
edge $row.upper -> $zero -120 'upper above cc as placed (50 nm, stated 500 nm), pinned' []
sum $zero*1 $row.upper*-1 $choice.limit.upper.0*-200000 [-202792, None] 'at 15 um' []
sum $zero*1 $row.upper*-1 $choice.limit.upper.1*-200000 [-203792, None] 'at 20 um' []
sum $row.upper*1 $zero*-1 $choice.limit.upper.1*-200000 [-199808, None] 'from the well' []
sum $choice.limit.upper.0*1 $choice.limit.upper.1*1 [1, None] 'rows upper at a step of their latch-up distance' []
choice $choice.limit.upper.0: $row.upper -> $zero -2792 'at 15 um'
choice $choice.limit.upper.1: $row.upper -> $zero -3792 'at 20 um'; $zero -> $row.upper 192 'from the well'
variables $choice.limit.upper.0, $choice.limit.upper.1, $row.upper, $zero
spans [('the rows\' span', {'$row.upper': 1})]
ties []
own []
-- three alike
pinned $row.low=-5000
edge $row.cc -> $row.upper 340 'upper above cc as far as the rules ask' []
edge $zero -> $row.cc -4800 'cc above low as far as the rules ask' []
edge $row.upper -> $row.cc -15000 'held' []
sum $row.upper*1 $row.cc*-2 [430, 430] 'the gap upper to cc as wide as cc to low, its image under the picture\'s symmetry' []
sum $row.cc*1 $row.upper*-1 $choice.limit.upper.0*-200000 [-202800, None] 'at 15 um' []
sum $row.cc*1 $row.upper*-1 $choice.limit.upper.1*-200000 [-203800, None] 'at 20 um' []
sum $row.upper*1 $row.cc*-1 $choice.limit.upper.1*-200000 [-199800, None] 'from the well' []
sum $choice.limit.upper.0*1 $choice.limit.upper.1*1 [1, None] 'rows upper at a step of their latch-up distance' []
choice $choice.limit.upper.0: $row.upper -> $row.cc -2800 'at 15 um'
choice $choice.limit.upper.1: $row.upper -> $row.cc -3800 'at 20 um'; $row.cc -> $row.upper 200 'from the well'
variables $choice.limit.upper.0, $choice.limit.upper.1, $row.cc, $row.upper, $zero
spans [('the rows\' span', {'$row.upper': 1})]
ties ['$row.cc']
own []
-- four
pinned $row.lowest=-9000
edge $row.cc -> $row.upper 340 'upper above cc as far as the rules ask' []
edge $row.low -> $row.cc 200 'cc above low as far as the rules ask' []
edge $zero -> $row.low -8900 'low above lowest as far as the rules ask' []
edge $row.upper -> $row.cc -15000 'held' []
sum $row.cc*1 $row.upper*-1 $choice.limit.upper.0*-200000 [-202800, None] 'at 15 um' []
sum $row.cc*1 $row.upper*-1 $choice.limit.upper.1*-200000 [-203800, None] 'at 20 um' []
sum $row.upper*1 $row.cc*-1 $choice.limit.upper.1*-200000 [-199800, None] 'from the well' []
sum $choice.limit.upper.0*1 $choice.limit.upper.1*1 [1, None] 'rows upper at a step of their latch-up distance' []
choice $choice.limit.upper.0: $row.upper -> $row.cc -2800 'at 15 um'
choice $choice.limit.upper.1: $row.upper -> $row.cc -3800 'at 20 um'; $row.cc -> $row.upper 200 'from the well'
variables $choice.limit.upper.0, $choice.limit.upper.1, $row.cc, $row.low, $row.upper, $zero
spans [('the rows\' span', {'$row.upper': 1})]
ties ['$row.low', '$row.cc']
own []
-- frames
pinned $frame.left=-4000, $row.upper=120
edge $zero -> $row.cc -40 'frame right\'s cc aligned with frame left\'s upper' []
edge $row.cc -> $zero 40 'frame right\'s cc aligned with frame left\'s upper' []
edge $zero -> $frame.right 7400 'frames left and right: their shapes apart by the rules between them' []
edge $zero -> $ceiling 900 'the frames\' span' []
edge $floor -> $zero -100 'the frames\' span' []
edge $row.cc -> $ceiling 90 'the frames\' span' []
edge $floor -> $row.cc 1960 'the frames\' span' []
sum $row.cc*1 $zero*-1 $choice.limit.upper.0*-200000 [-202776, None] 'at 15 um' []
sum $row.cc*1 $zero*-1 $choice.limit.upper.1*-200000 [-203776, None] 'at 20 um' []
sum $zero*1 $row.cc*-1 $choice.limit.upper.1*-200000 [-199824, None] 'from the well' []
sum $choice.limit.upper.0*1 $choice.limit.upper.1*1 [1, None] 'rows upper at a step of their latch-up distance' []
choice $choice.limit.upper.0: $zero -> $row.cc -2776 'at 15 um'
choice $choice.limit.upper.1: $zero -> $row.cc -3776 'at 20 um'; $row.cc -> $zero 176 'from the well'
variables $ceiling, $choice.limit.upper.0, $choice.limit.upper.1, $floor, $frame.right, $row.cc, $zero
spans [('the rows\' span', {'$ceiling': 1, '$floor': -1}), ('the frames\' width', {'$frame.right': 1})]
ties ['$frame.right']
own ['$ceiling', '$floor']
-- frames placed
pinned $frame.left=-4000, $row.upper=120
edge $zero -> $row.cc -40 'frame right\'s cc aligned with frame left\'s upper' []
edge $row.cc -> $zero 40 'frame right\'s cc aligned with frame left\'s upper' []
edge $zero -> $frame.right 7400 'frames left and right: their shapes apart by the rules between them' []
edge $zero -> $ceiling 900 'the frames\' span' []
edge $floor -> $zero -100 'the frames\' span' []
edge $row.cc -> $ceiling 90 'the frames\' span' []
edge $floor -> $row.cc 1960 'the frames\' span' []
sum $row.cc*1 $zero*-1 $choice.limit.upper.0*-200000 [-202776, None] 'at 15 um' []
sum $row.cc*1 $zero*-1 $choice.limit.upper.1*-200000 [-203776, None] 'at 20 um' []
sum $zero*1 $row.cc*-1 $choice.limit.upper.1*-200000 [-199824, None] 'from the well' []
sum $choice.limit.upper.0*1 $choice.limit.upper.1*1 [1, None] 'rows upper at a step of their latch-up distance' []
choice $choice.limit.upper.0: $zero -> $row.cc -2776 'at 15 um'
choice $choice.limit.upper.1: $zero -> $row.cc -3776 'at 20 um'; $row.cc -> $zero 176 'from the well'
variables $ceiling, $choice.limit.upper.0, $choice.limit.upper.1, $floor, $frame.right, $row.cc, $zero
spans [('the rows\' span', {'$ceiling': 1, '$floor': -1}), ('the frames\' width', {'$frame.right': 1})]
ties ['$frame.right']
own ['$ceiling', '$floor']
-- frames pinned
pinned $frame.left=-4000, $row.upper=120
edge $zero -> $row.cc -40 'frame right\'s cc aligned with frame left\'s upper' []
edge $row.cc -> $zero 40 'frame right\'s cc aligned with frame left\'s upper' []
edge $zero -> $frame.right 7400 'frames left and right: their shapes apart by the rules between them' []
edge $zero -> $ceiling 900 'the frames\' span' []
edge $floor -> $zero -100 'the frames\' span' []
edge $row.cc -> $ceiling 90 'the frames\' span' []
edge $floor -> $row.cc 1960 'the frames\' span' []
sum $zero*1 $frame.right*-1 $choice.frames.pinned.1.0*-200000 [-201260, None] 'frame right as stated (300 nm) from frame left, or as the rules between their shapes ask' [$gap.frame:left/right]
sum $zero*1 $frame.right*-1 $choice.frames.pinned.1.1*-200000 [-201480, None] 'frames left and right: their shapes apart by the rules between them' []
sum $zero*1 $row.cc*-1 $choice.frames.pinned.1.1*-200000 [-200821, None] 'frames left and right: their shapes apart by the rules between them' []
sum $choice.frames.pinned.1.0*1 $choice.frames.pinned.1.1*1 [1, None] 'frame right as stated (300 nm) from frame left, or as the rules between their shapes ask' [$gap.frame:left/right]
sum $row.cc*1 $zero*-1 $choice.limit.upper.0*-200000 [-202776, None] 'at 15 um' []
sum $row.cc*1 $zero*-1 $choice.limit.upper.1*-200000 [-203776, None] 'at 20 um' []
sum $zero*1 $row.cc*-1 $choice.limit.upper.1*-200000 [-199824, None] 'from the well' []
sum $choice.limit.upper.0*1 $choice.limit.upper.1*1 [1, None] 'rows upper at a step of their latch-up distance' []
choice $choice.frames.pinned.1.0: $frame.right -> $zero -1260 'frame right as stated (300 nm) from frame left, or as the rules between their shapes ask'
choice $choice.frames.pinned.1.1: $frame.right -> $zero -1480 'frames left and right: their shapes apart by the rules between them'; $row.cc -> $zero -821 'frames left and right: their shapes apart by the rules between them'
choice $choice.limit.upper.0: $zero -> $row.cc -2776 'at 15 um'
choice $choice.limit.upper.1: $zero -> $row.cc -3776 'at 20 um'; $row.cc -> $zero 176 'from the well'
variables $ceiling, $choice.frames.pinned.1.0, $choice.frames.pinned.1.1, $choice.limit.upper.0, $choice.limit.upper.1, $floor, $frame.right, $row.cc, $zero
spans [('the rows\' span', {'$ceiling': 1, '$floor': -1}), ('the frames\' width', {'$frame.right': 1})]
ties ['$frame.right']
own ['$ceiling', '$floor']"#;

const MOST: i64 = i64::MAX;
const LEAST: i64 = i64::MIN;
const WHY: &str = "frames left and right: their shapes apart by the rules between them";

/// `edit` of the two frames side by side that the review's requests start
/// from (`request_testing::frames_rows`), as the lowering reads them.
fn frames_placed(edit: impl FnOnce(&mut placed_rust_proto::ledare::rows::Rows)) -> Rows {
    let mut given = request_testing::frames_rows();
    edit(&mut given);
    messages::rows_messages::rows_of_message(&given).expect("rows")
}

/// The refusal's words, or None.
fn refusal(found: Result<(), Error>) -> Option<String> {
    match found {
        Ok(()) => None,
        Err(Error::Metric(metric::Error::Refused(text))) => Some(text),
        Err(error) => panic!("not a refusal: {error:?}"),
    }
}

/// The right frame's shape, unowned, its edges of the right row, `bottom`
/// and `top` above it.
fn unowned(given: &mut placed_rust_proto::ledare::rows::Rows, bottom: i64, top: i64) {
    use placed_rust_proto::ledare::rows::{Edge, Edges};
    given.owners.truncate(1);
    let edge = |row: &str, above: i64| {
        buffa::MessageField::some(Edge {
            row: row.into(),
            above,
            ..Default::default()
        })
    };
    given.edges.push(Edges {
        shape: 1,
        bottom: edge("right", bottom),
        top: edge("right", top),
        ..Default::default()
    });
}

#[test]
fn a_shape_that_its_row_owns_far_from_it_is_refused() {
    // The right row at LEAST + 101: its shape's top, 100, stands 2^63 - 1
    // above it; a nm lower and it passes.
    for (offset, said) in [
        (LEAST + 101, None),
        (
            LEAST + 100,
            Some(format!(
                "{WHY}: frame right's shape 0, on m1, has an edge {} nm above its row, past \
                 the 64 bits in which the rules take a coordinate",
                i128::from(MOST) + 1
            )),
        ),
    ] {
        let placed = frames_placed(|given| given.rows[1].offset = offset);
        assert_eq!(
            refusal(readable(&placed, &placed.frames[1], WHY)),
            said,
            "{offset}"
        );
    }
}

#[test]
fn a_shapes_edge_where_its_row_stands_is_refused() {
    for (above, said) in [
        (999, None),
        (
            1001,
            Some(format!(
                "{WHY}: frame right's shape 0, on m1, has an edge at {} nm where the rows \
                 stand, past the 64 bits in which the rules take a coordinate",
                i128::from(MOST) + 1
            )),
        ),
    ] {
        let placed = frames_placed(|given| {
            given.rows[1].offset = MOST - 1000;
            unowned(given, 900, above);
        });
        assert_eq!(
            refusal(readable(&placed, &placed.frames[1], WHY)),
            said,
            "{above}"
        );
    }
}

#[test]
fn the_envelope_of_a_row_that_keeps_a_clearance_is_refused() {
    for (offset, said) in [
        (LEAST + 101, None),
        (
            LEAST + 100,
            Some(format!(
                "{WHY}: frame right's row right's envelope has an edge {} nm above its offset, \
                 past the 64 bits in which the rules take a coordinate",
                i128::from(MOST) + 1
            )),
        ),
    ] {
        let placed = frames_placed(|given| {
            given.rows[1].offset = offset;
            given.rows[1].clearance = 100;
            // Its shape of no row, its edges of no row, at 0 and 100.
            unowned(given, 0, 100);
            let edges = given.edges.last_mut().expect("its edges");
            edges.bottom.get_or_insert_default().row.clear();
            edges.top.get_or_insert_default().row.clear();
        });
        assert_eq!(
            refusal(readable(&placed, &placed.frames[1], WHY)),
            said,
            "{offset}"
        );
    }
}

#[test]
fn the_sums_across_from_the_frames_extremes_are_refused() {
    type Edit = fn(&mut placed_rust_proto::ledare::rows::Rows);
    fn place(shape: &mut cell_rust_proto::ledare::Shape, x0: i64, x1: i64) {
        let r = shape.rect.get_or_insert_default();
        (r.x0, r.x1) = (x0, x1);
    }
    fn left_at(given: &mut placed_rust_proto::ledare::rows::Rows, x0: i64, x1: i64) {
        place(&mut given.frames[0].shapes[0], x0, x1);
        place(&mut given.shapes[0], x0, x1);
    }
    fn right_at(given: &mut placed_rust_proto::ledare::rows::Rows, x0: i64, x1: i64) {
        place(&mut given.frames[1].shapes[0], x0, x1);
        place(&mut given.shapes[1], x0, x1);
    }
    let tech = Tech::new(request_testing::descriptor("sky130A")).expect("the rules");
    let across = |value: i128| {
        Some(format!(
            "{WHY}: {value} nm across, as far as the rules between their shapes reach, past \
             the 64 bits in which the rules take a distance"
        ))
    };
    let most = i128::from(MOST);
    // sky130A's m1 keeps 140 nm, at its narrow width: the widest that
    // `facing` adds here, each shape 100 nm wide or narrower than 3 um.
    let cases: Vec<(&str, Edit, i64, Option<String>)> = vec![
        (
            "the earlier's right side",
            |m| left_at(m, MOST - 240, MOST - 140),
            0,
            None,
        ),
        (
            "the earlier's right side, a nm further",
            |m| left_at(m, MOST - 239, MOST - 139),
            0,
            across(most + 1),
        ),
        (
            "narrowed by a clearance below 0",
            |m| {
                left_at(m, LEAST, LEAST + 999);
                m.rows[0].clearance = -1000;
            },
            0,
            across(i128::from(LEAST) - 1),
        ),
        (
            "less the later's left side",
            |m| right_at(m, LEAST + 241, LEAST + 341),
            0,
            None,
        ),
        (
            "less the later's left side, a nm further",
            |m| right_at(m, LEAST + 240, LEAST + 340),
            0,
            across(most + 1),
        ),
        ("less nearer", |_| {}, LEAST + 241, None),
        (
            "less nearer, a nm further",
            |_| {},
            LEAST + 240,
            across(most + 1),
        ),
    ];
    for (name, edit, nearer, said) in cases {
        let placed = frames_placed(edit);
        let found = within_reach(
            &tech,
            &placed,
            &placed.frames[0],
            &placed.frames[1],
            nearer,
            WHY,
        );
        assert_eq!(refusal(found), said, "{name}");
    }
}

#[test]
fn a_frames_pair_of_one_way_is_its_differences_not_a_choice() {
    // The hand-written rows' two frames, aligned at their single rows,
    // their gap free: the rows held level leave the pair only across, which
    // the Constraints are given as its difference, never as a choice of one
    // option, whose differences would be the same.
    let placed = messages::rows_messages::rows_of_message(&framed_rows(None)).expect("rows");
    let tech = Tech::new(request_testing::descriptor("sky130A")).expect("the rules");
    let (names, free) = free_rows(Some(&placed), true).expect("free rows");
    let mut at: Vec<(String, i64)> = placed
        .rows
        .iter()
        .map(|r| (format!("$row.{}", r.name), r.offset))
        .collect();
    at.extend(
        placed
            .frames
            .iter()
            .map(|f| (format!("$frame.{}", f.name), f.offset)),
    );
    let pinned: Vec<(&str, i64)> = at
        .iter()
        .filter(|(n, _)| !free.contains(n))
        .map(|(n, v)| (n.as_str(), *v))
        .collect();
    let mut c = Constraints::new(tech.grid(), &pinned, metric::Native);
    discovered(&mut c, Some(&placed), &names, &[]).expect("the discovery's relations");
    rows_in_solve(&mut c, Some(&placed), &names).expect("the rows in the solve");
    later(&mut c, &tech, Some(&placed), &names, 1_000_000, true).expect("what joins after");
    let frames: Vec<&constraints::Added> = c
        .added()
        .iter()
        .filter(|a| match a {
            constraints::Added::Add { reason, .. } => reason == WHY,
            constraints::Added::OneOf { name, .. } => name.starts_with("frames."),
            _ => false,
        })
        .collect();
    assert_eq!(
        frames,
        [&constraints::Added::Add {
            before: "$frame.left".into(),
            after: "$frame.right".into(),
            distance: 11400,
            reason: WHY.into(),
            names: Vec::new(),
            source: String::new(),
        }]
    );
}

/// A refusal's words, or None, of whatever a call gives otherwise.
fn refused_text<T>(found: Result<T, Error>) -> Option<String> {
    match found {
        Ok(_) => None,
        Err(Error::Metric(metric::Error::Refused(text))) => Some(text),
        Err(error) => panic!("not a refusal: {error:?}"),
    }
}

#[test]
fn a_decisions_gap_past_64_bits_is_refused() {
    // Frames side by side, the right one moved so far that the gap between
    // them is 2^63 - 1 nm, or a nm more; and two rows in a stack alike:
    // past the 64 bits in which the decision's message holds a gap, refused
    // before it holds it (decisions/routing.md, "The lowering's
    // requests and its results, ...").
    let m: i64 = 1 << 62;
    let placed = frames_placed(|given| {
        given.frames[0].envelope = buffa::MessageField::some(rect(-m, 0, -m + 100, 100));
        given.frames[1].envelope = buffa::MessageField::some(rect(m, 0, m + 100, 100));
    });
    let right = placed.frames[1].offset;
    let mut stack = placed.clone();
    stack.rows = vec![placed.rows[1].clone(), placed.rows[0].clone()];
    stack.rows[0].envelope = Rect::new(0, m, 100, m + 100);
    stack.rows[1].envelope = Rect::new(0, -m, 100, -m + 100);
    let names = ["$row.right".to_string(), "$row.left".to_string()];
    let mut rows_at = Ordered::new();
    rows_at.insert("$row.right".to_string(), 0);
    rows_at.insert("$row.left".to_string(), 0);
    for (by, refused) in [(99_i128, false), (100, true)] {
        let gap = (1_i128 << 63) - 100 + by;
        let at: std::collections::HashMap<String, i128> =
            [("$frame.right".to_string(), i128::from(right) + by)].into();
        assert_eq!(
            refused_text(frame_gaps_at(&placed, &at)),
            refused.then(|| format!(
                "the gap frame left to frame right: {gap} nm, past the 64 bits in which its \
                 message holds it"
            )),
            "frames {by}"
        );
        let at: std::collections::HashMap<String, i128> = [("$row.right".to_string(), by)].into();
        assert_eq!(
            refused_text(gaps_at(&stack, &names, &rows_at, &at)),
            refused.then(|| format!(
                "the gap right to left: {gap} nm, past the 64 bits in which its message holds it"
            )),
            "rows {by}"
        );
    }
}

#[test]
fn a_pin_moved_again_past_64_bits_is_refused() {
    // The right frame placed again so far across that a pin on its row ends
    // at 2^63 - 1 nm, or a nm further, past the 64 bits in which a shape
    // holds its rectangle: refused where the drawing request moves it
    // (decisions/routing.md, "The lowering's requests and its
    // results, ...").
    let given = frames_placed(|_| {});
    let mut pins = Ordered::new();
    pins.insert(
        "p".to_string(),
        Shape::new("m1", Rect::new(1000, 0, 1100, 100), "right"),
    );
    for (by, refused) in [(i64::MAX - 1100, false), (i64::MAX - 1099, true)] {
        let again = frames_placed(|rows| rows.frames[1].offset += by);
        let mut frames = Ordered::new();
        frames.insert("right".to_string(), 1000 + by);
        let found = moved_again(
            &given,
            &again,
            (&Ordered::new(), &frames),
            &pins,
            &Ordered::new(),
            "probe",
        );
        let wide = |v: i64| i128::from(v) + i128::from(by);
        assert_eq!(
            refused_text(found),
            refused.then(|| format!(
                "pin p: moved with its row to ({}, 0)-({}, 0.1) um, past the 64 bits in which a \
                 shape holds its rectangle",
                um(wide(1000)),
                um(wide(1100))
            )),
            "{by}"
        );
    }
}

#[test]
fn a_stacks_gaps_are_where_one_row_moves_and_another_stands() {
    // A stack of two rows, the upper moved 50 nm up and the lower where it
    // stands: the gap between them where the solve put them.
    let placed = frames_placed(|_| {});
    let mut stack = placed.clone();
    stack.rows = vec![placed.rows[1].clone(), placed.rows[0].clone()];
    stack.rows[0].envelope = Rect::new(0, 1000, 100, 1100);
    stack.rows[1].envelope = Rect::new(0, 0, 100, 100);
    let names = ["$row.right".to_string(), "$row.left".to_string()];
    let mut rows_at = Ordered::new();
    rows_at.insert("$row.right".to_string(), 0);
    rows_at.insert("$row.left".to_string(), 0);
    let at: std::collections::HashMap<String, i128> =
        [("$row.right".to_string(), 50), ("$row.left".to_string(), 0)].into();
    assert_eq!(
        gaps_at(&stack, &names, &rows_at, &at).expect("gaps"),
        Some(vec![950])
    );
}

#[test]
fn a_frame_placed_again_elsewhere_than_the_solve_put_it_is_refused() {
    // The right frame placed again 200 nm right of where the decision put
    // it: refused (`strays`), as the rows placed again must stand where the
    // decision put them.
    let given = frames_placed(|_| {});
    let again = frames_placed(|rows| rows.frames[1].offset += 200);
    let mut frames = Ordered::new();
    frames.insert("right".to_string(), 1000);
    let found = moved_again(
        &given,
        &again,
        (&Ordered::new(), &frames),
        &Ordered::new(),
        &Ordered::new(),
        "probe",
    );
    assert_eq!(
        refused_text(found).as_deref(),
        Some(
            "probe: rows frame right placed again at the gaps that the solve chose stand \
             elsewhere than it put them, which placing them again moves as a whole"
        )
    );
}

#[test]
fn a_row_and_a_frame_of_one_name_are_each_held_to_its_own_offset() {
    // frames_rows' right row stands in its own frame, also named right: the
    // frame placed again 200 nm further across, at 1200, the row where it
    // stood, at 0 up. The decision gives the row's offset by the row's name
    // and the frame's by the frame's, so each is where the solve put it,
    // and a pin on the row moves 200 nm across with its frame. One mapping
    // of both by name would hold the row to 1200 or the frame to 0, and
    // refuse one of them as a stray.
    let given = frames_placed(|_| {});
    let again = frames_placed(|rows| rows.frames[1].offset += 200);
    assert_eq!((again.rows[1].offset, again.frames[1].offset), (0, 1200));
    let (mut rows, mut frames) = (Ordered::new(), Ordered::new());
    rows.insert("right".to_string(), 0);
    frames.insert("right".to_string(), 1200);
    let mut pins = Ordered::new();
    pins.insert(
        "p".to_string(),
        Shape::new("m1", Rect::new(1000, 0, 1100, 100), "right"),
    );
    // And an object on the row, as a row of cells' bound, which moves with
    // it.
    let mut objects = Ordered::new();
    objects.insert(
        "row.cells".to_string(),
        Object::of(Rect::new(1000, 0, 1100, 100)),
    );
    let (moved, moved_objects) =
        moved_again(&given, &again, (&rows, &frames), &pins, &objects, "probe")
            .unwrap_or_else(|error| panic!("each where the solve put it: {error:?}"));
    let p = moved.get(&"p".to_string()).expect("the pin");
    assert_eq!(p.rect, Rect::new(1200, 0, 1300, 100));
    let o = moved_objects
        .get(&"row.cells".to_string())
        .expect("the object");
    assert_eq!(o.rect, Rect::new(1200, 0, 1300, 100));
    // The row's offset read by its name: where the decision puts the row 1
    // nm up, at 1, and the frame where it stands, the row standing at 0 is
    // a stray, and the frame isn't. A reading that took the rows' offsets
    // by any other key would find no offset of the row, and none a stray.
    rows.insert("right".to_string(), 1);
    let found = moved_again(
        &given,
        &again,
        (&rows, &frames),
        &pins,
        &Ordered::new(),
        "probe",
    );
    assert_eq!(
        refused_text(found).as_deref(),
        Some(
            "probe: rows right placed again at the gaps that the solve chose stand elsewhere \
             than it put them, which placing them again moves as a whole"
        )
    );
}

/// A row's name, its frame ("" where one frame is placed) and its
/// envelope's (x0, y0, x1, y1).
type RowAt<'a> = (&'a str, &'a str, (i64, i64, i64, i64));

/// Rows of `rows`, each its name, its frame and its envelope
/// (`RowAt`), top to bottom frame by frame; of
/// `frames`, each its name, its rows and its envelope's (x0, x1), 0 to
/// 1000 nm high; and with the gaps that `stated` and `frame_gaps` state.
fn placed_rows(
    rows: &[RowAt<'_>],
    frames: &[(&str, &[&str], (i64, i64))],
    stated: Vec<placed_rust_proto::ledare::rows::Gap>,
    frame_gaps: Vec<placed_rust_proto::ledare::rows::Gap>,
) -> Rows {
    use placed_rust_proto::ledare::rows as view;
    let given = view::Rows {
        rows: rows
            .iter()
            .map(|&(name, frame, (x0, y0, x1, y1))| view::Row {
                name: name.into(),
                frame: frame.into(),
                envelope: buffa::MessageField::some(rect(x0, y0, x1, y1)),
                ..Default::default()
            })
            .collect(),
        frames: frames
            .iter()
            .map(|&(name, rows, (x0, x1))| view::Frame {
                name: name.into(),
                rows: rows.iter().map(|r| (*r).into()).collect(),
                envelope: buffa::MessageField::some(rect(x0, 0, x1, 1000)),
                extent: buffa::MessageField::some(rect(x0, 0, x1, 1000)),
                ..Default::default()
            })
            .collect(),
        stated,
        frame_gaps,
        ..Default::default()
    };
    messages::rows_messages::rows_of_message(&given).expect("rows")
}

/// A reported gap's fields, the frame's "" where it has none.
fn gap_taken(upper: &str, lower: &str, frame: &str, nm: i64, stated: Gap) -> GapTaken {
    GapTaken {
        upper: upper.into(),
        lower: lower.into(),
        frame: frame.into(),
        nm,
        stated,
    }
}

#[test]
fn a_drawings_gaps_are_where_it_stands_the_rows_as_the_first_request_states_them() {
    // Three rows, a above b above c, as the first request places them:
    // a's bottom 500 nm above b's top, at least 200 stated, and b's bottom
    // 500 nm above c's top, pinned at 500. The rows that the drawing stands
    // on, a moved 600 nm up, state both gaps pinned, as a caller's rows
    // placed again might. Each gap is the drawing's, from the lower row's
    // envelope's top to the upper's bottom, 2600 - 1500 = 1100 and
    // 500 - 0 = 500, with the first request's statement: at least 200,
    // which the solve widened, and 500. Read of the first request's rows,
    // the first would be 500; of the drawing's statements, pinned at 1100;
    // from the upper's top to the lower's bottom, 3600 - 500 = 3100.
    let stack = |a: i64| {
        [
            ("a", "", (-500, a, 500, a + 1000)),
            ("b", "", (-500, 500, 500, 1500)),
            ("c", "", (-500, -1000, 500, 0)),
        ]
    };
    let first = placed_rows(
        &stack(2000),
        &[],
        vec![gap(200, true), gap(500, false)],
        vec![],
    );
    let drawn_on = placed_rows(
        &stack(2600),
        &[],
        vec![gap(1100, false), gap(500, false)],
        vec![],
    );
    let (gaps, frame_gaps) = gaps_taken(&first, &drawn_on).expect("gaps held");
    assert_eq!(
        gaps,
        [
            gap_taken("a", "b", "", 1100, Gap::AtLeast(200)),
            gap_taken("b", "c", "", 500, Gap::Pinned(500)),
        ]
    );
    assert!(frame_gaps.is_empty());
    // Rows whose first request states no gap, which the lowering reads
    // each pinned where it stands: pinned at 500 there, where a reading of
    // none as `auto` would give at least 0.
    let first = placed_rows(&stack(2000), &[], vec![], vec![]);
    let (gaps, _) = gaps_taken(&first, &first).expect("gaps held");
    assert_eq!(
        gaps,
        [
            gap_taken("a", "b", "", 500, Gap::Pinned(500)),
            gap_taken("b", "c", "", 500, Gap::Pinned(500)),
        ]
    );
}

#[test]
fn a_drawings_gaps_are_each_frames_and_between_the_frames_left_to_right() {
    // Three frames side by side: f of two rows, r above s, g of t and h of
    // u. Between rows, the one gap of f's, s's top 400 to r's bottom 600,
    // 200, by its frame; t and u, each the last of a frame and the first
    // of the next, have none between them, where neighbours in the list
    // read alone would give s to t and t to u. Between frames, left to
    // right: f's envelope's right edge, 100, to g's left, 1000, 900; and
    // g's right, 2000, to h's left, 2500, 500, each with its own
    // statement, pinned at 900 and at least 300. Edge to edge the other
    // way round, f's left to g's right, would give 2000.
    let rows = placed_rows(
        &[
            ("r", "f", (0, 600, 100, 900)),
            ("s", "f", (0, 0, 100, 400)),
            ("t", "g", (1000, 0, 2000, 900)),
            ("u", "h", (2500, 0, 2600, 900)),
        ],
        &[
            ("f", &["r", "s"], (0, 100)),
            ("g", &["t"], (1000, 2000)),
            ("h", &["u"], (2500, 2600)),
        ],
        vec![gap(100, true)],
        vec![gap(900, false), gap(300, true)],
    );
    let (gaps, frame_gaps) = gaps_taken(&rows, &rows).expect("gaps held");
    assert_eq!(gaps, [gap_taken("r", "s", "f", 200, Gap::AtLeast(100))]);
    let between = |left: &str, right: &str, nm: i64, stated: Gap| FrameGapTaken {
        left: left.into(),
        right: right.into(),
        nm,
        stated,
    };
    assert_eq!(
        frame_gaps,
        [
            between("f", "g", 900, Gap::Pinned(900)),
            between("g", "h", 500, Gap::AtLeast(300)),
        ]
    );
}

#[test]
fn a_drawings_gap_is_held_to_64_bits_from_either_end() {
    // Two rows a above b, a's bottom at `bottom` and b's top at `top`: a
    // gap of bottom - top nm, held where it is i64's least or most, refused
    // one past either, in the decision's words of its own gaps, so that
    // neither end is refused with what is past it.
    let stack = |bottom: i64, top: i64| {
        placed_rows(
            &[
                ("a", "", (0, bottom, 100, bottom.saturating_add(100))),
                ("b", "", (0, top.saturating_sub(100), 100, top)),
            ],
            &[],
            vec![gap(0, true)],
            vec![],
        )
    };
    let reported = |rows: &Rows| -> i64 {
        let (gaps, _) = gaps_taken(rows, rows).expect("a gap held");
        gaps[0].nm
    };
    // i64::MAX - 1 - (-1) = i64::MAX; and i64::MIN - 0 = i64::MIN.
    assert_eq!(reported(&stack(i64::MAX - 1, -1)), i64::MAX);
    assert_eq!(reported(&stack(i64::MIN, 0)), i64::MIN);
    let past = |gap: i128| {
        format!("the gap a to b: {gap} nm, past the 64 bits in which its message holds it")
    };
    assert_eq!(
        refused_text(gaps_taken(
            &stack(i64::MAX - 1, -2),
            &stack(i64::MAX - 1, -2)
        )),
        Some(past(i128::from(i64::MAX) + 1))
    );
    assert_eq!(
        refused_text(gaps_taken(&stack(i64::MIN, 1), &stack(i64::MIN, 1))),
        Some(past(i128::from(i64::MIN) - 1))
    );
    // Frames f and g side by side, f's right edge at `right` and g's left
    // at `left`: alike, from left - right.
    let side_by_side = |right: i64, left: i64| {
        placed_rows(
            &[
                ("r", "f", (right - 10, 0, right, 900)),
                ("t", "g", (left, 0, left.saturating_add(10), 900)),
            ],
            &[
                ("f", &["r"], (right.saturating_sub(10), right)),
                ("g", &["t"], (left, left.saturating_add(10))),
            ],
            vec![],
            vec![gap(0, true)],
        )
    };
    let apart = |rows: &Rows| -> i64 {
        let (_, frame_gaps) = gaps_taken(rows, rows).expect("a gap held");
        frame_gaps[0].nm
    };
    assert_eq!(apart(&side_by_side(-1, i64::MAX - 1)), i64::MAX);
    assert_eq!(apart(&side_by_side(0, i64::MIN)), i64::MIN);
    let past = |gap: i128| {
        format!(
            "the gap frame f to frame g: {gap} nm, past the 64 bits in which its message holds \
             it"
        )
    };
    let far = side_by_side(-2, i64::MAX - 1);
    assert_eq!(
        refused_text(gaps_taken(&far, &far)),
        Some(past(i128::from(i64::MAX) + 1))
    );
    let far = side_by_side(1, i64::MIN);
    assert_eq!(
        refused_text(gaps_taken(&far, &far)),
        Some(past(i128::from(i64::MIN) - 1))
    );
}

#[test]
fn a_gaps_statement_is_its_first_requests_between_the_same_two_rows() {
    // The first request stands a, b and c in frame f, their two gaps stated
    // at least 7 and pinned at 300; the drawing stands a alone in f and b
    // above c in g, 100 nm apart. The drawing's one gap, b to c, takes the
    // first request's statement of its gap between b and c, pinned at 300,
    // where a statement read by its place among the drawing's gaps, the
    // first, would give at least 7, the gap between a and b.
    let row =
        |name: &'static str, frame: &'static str, top: i64| (name, frame, (0, top - 100, 100, top));
    let first = placed_rows(
        &[row("a", "f", 1000), row("b", "f", 600), row("c", "f", 200)],
        &[("f", &["a", "b", "c"], (0, 100)), ("g", &[], (500, 600))],
        vec![gap(7, true), gap(300, false)],
        vec![gap(0, true)],
    );
    let drawn_on = placed_rows(
        &[row("a", "f", 1000), row("b", "g", 600), row("c", "g", 400)],
        &[("f", &["a"], (0, 100)), ("g", &["b", "c"], (500, 600))],
        vec![gap(100, false)],
        vec![gap(0, true)],
    );
    let (gaps, _) = gaps_taken(&first, &drawn_on).expect("gaps held");
    assert_eq!(gaps, [gap_taken("b", "c", "g", 100, Gap::Pinned(300))]);
    // The first request stands a and b in f and c in g, its one gap, a to
    // b, at least 7; the drawing b above c in g. No statement of the
    // layout's is the gap between b and c, which the first request didn't
    // have: refused, where its place among the drawing's gaps would give
    // it a to b's statement.
    let first = placed_rows(
        &[row("a", "f", 1000), row("b", "f", 600), row("c", "g", 200)],
        &[("f", &["a", "b"], (0, 100)), ("g", &["c"], (500, 600))],
        vec![gap(7, true)],
        vec![gap(0, true)],
    );
    assert_eq!(
        refused_text(gaps_taken(&first, &drawn_on)).as_deref(),
        Some(
            "the gap b to c: the drawing stands them neighbours in frame g, where its first \
             request's rows, which state each gap that a drawing reports, don't"
        )
    );
}

/// Two passive rows, c1 over c2, each 1 um tall, and three rows between
/// them, ra 0.1 um, mid 1 um and rb 0.1 um, top to bottom, of one frame:
/// as the placement gives them where c2's bound beyond its neighbour asks
/// c1 at least 4 um above c2's top (5 um between their offsets), which the
/// leasts, each envelope gap at 0, don't hold (rows/stacking.rs's
/// `least_apart`). The gaps between the rows between are stated at least
/// 0.2 um, as the routing would need them; the placement folded the
/// bound's slack into the gap below c1, 2.4 um, where its stacking puts
/// it. Each row's offset is its envelope's bottom.
fn bounded_rows() -> placed_rust_proto::ledare::rows::Rows {
    let row = |name: &str, y0: i64, height: i64| placed_rust_proto::ledare::rows::Row {
        name: name.into(),
        offset: y0,
        envelope: buffa::MessageField::some(rect(-500, y0, 500, y0 + height)),
        ..Default::default()
    };
    placed_rust_proto::ledare::rows::Rows {
        rows: vec![
            row("c1", 5000, 1000),
            row("ra", 2500, 100),
            row("mid", 1300, 1000),
            row("rb", 1000, 100),
            row("c2", 0, 1000),
        ],
        least: vec![100, 1000, 100, 1000],
        stated: vec![gap(0, true), gap(200, true), gap(200, true), gap(0, true)],
        beyond: vec![placed_rust_proto::ledare::rows::Apart {
            lower: "c2".into(),
            upper: "c1".into(),
            least: 5000,
            reason: "the plates' space".into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The envelope gaps, top to bottom, at which the decision stands
/// `given`'s rows, each set of `alike` equal: the rows' span the least, then
/// the rows between a passive row's bound as near each other as they stand
/// (`InSolve::between`, unless `without_between`), then each row as low as
/// it can stand from the bottom up, as a decide pass breaks the ties after
/// its lengths.
fn bounded_gaps(
    given: placed_rust_proto::ledare::rows::Rows,
    alike: &[Vec<usize>],
    without_between: bool,
) -> Vec<i128> {
    weighed_gaps(given, alike, without_between, &[])
}

/// The envelope gaps at which the decision stands `given`'s rows as
/// [`bounded_gaps`] finds them, each of `wire`, a variable's name and its
/// coefficient, weighed in the objective after the levels, as a decide
/// pass's lengths weigh the wire that runs between rows.
fn weighed_gaps(
    given: placed_rust_proto::ledare::rows::Rows,
    alike: &[Vec<usize>],
    without_between: bool,
    wire: &[(&str, i64)],
) -> Vec<i128> {
    let (mut c, in_solve) = placed_constraints(given.clone(), alike, false).expect("constraints");
    for &(name, k) in wire {
        c.objective.insert(name.to_string(), k);
    }
    let mut levels = in_solve.spans.clone();
    if !without_between {
        levels.extend(in_solve.between.iter().cloned());
    }
    let solved: std::collections::HashMap<String, i128> = c
        .decide(&levels, &[], &in_solve.ties, false)
        .expect("a decision")
        .into_iter()
        .collect();
    given
        .rows
        .windows(2)
        .map(|w| {
            let height = |r: &placed_rust_proto::ledare::rows::Row| {
                i128::from(r.envelope.y1 - r.envelope.y0)
            };
            // The bottom row stays where it stands, no variable of the solve's.
            let at = |r: &placed_rust_proto::ledare::rows::Row| {
                solved
                    .get(&format!("$row.{}", r.name))
                    .copied()
                    .unwrap_or(i128::from(r.offset))
            };
            at(&w[0]) - at(&w[1]) - height(&w[1])
        })
        .collect()
}

#[test]
fn a_passive_rows_bound_is_the_lowerings_and_its_slack_stands_beside_the_passive_rows() {
    // The bound itself, between c1's and c2's offsets, with each gap at
    // least its least and its stated least, not as placed, which folded
    // the slack into one gap: the gaps may trade, and their sum holds the
    // bound, 2.8 um of envelope gaps among the four. The rows between stand
    // as near each other as the routing lets them, their stated 0.2 um, and
    // the passive rows' own gaps, the bound's edge gaps, take the rest.
    // Under a statement that holds the mirrored gaps equal (a frame's
    // mirror_y about mid), the slack splits evenly, 1.2 um each side, where
    // the gaps as placed would hold both at 2.4 um; with none, it stands in
    // the two edge gaps as the later levels divide it: the rows each as low
    // as they can stand put all of it below the upper passive row, where the
    // stacking folds it, and a wire weighed in the lengths may move it to
    // the other, the rows between at their floors either way.
    let given = bounded_rows();
    let placed = messages::rows_messages::rows_of_message(&given).expect("rows");
    assert_eq!(placed.bounded(), [true, true, true, true]);
    assert_eq!(placed.floors(), [100, 1200, 300, 1000]);
    // A gap pinned, or of no bound, stays at least as placed.
    let mut pinned = given.clone();
    pinned.stated[0] = gap(0, false);
    let pinned = messages::rows_messages::rows_of_message(&pinned).expect("rows");
    assert_eq!(pinned.floors()[0], 2500);
    let mut unbounded = given.clone();
    unbounded.beyond.clear();
    let unbounded = messages::rows_messages::rows_of_message(&unbounded).expect("rows");
    assert_eq!(unbounded.floors(), [2500, 1200, 300, 1000]);
    let alike = vec![vec![0, 3], vec![1, 2]];
    assert_eq!(
        bounded_gaps(given.clone(), &alike, false),
        [1200, 200, 200, 1200]
    );
    assert_eq!(bounded_gaps(given.clone(), &[], false), [2400, 200, 200, 0]);
    // A wire from c1 down to ra weighed: the slack stands below rb, beside
    // c2, the rows between at their floors still.
    let weighed = weighed_gaps(
        given.clone(),
        &[],
        false,
        &[("$row.c1", 1), ("$row.ra", -1)],
    );
    assert_eq!((weighed[1], weighed[2]), (200, 200), "{weighed:?}");
    assert_eq!(weighed[0] + weighed[3], 2400, "{weighed:?}");
    // The level is what keeps the slack there: the rows' span alone, then
    // each row as low as it can stand from the bottom up, would put the
    // mirrored slack between the rows between, mid 2.8 um further from its
    // neighbours.
    assert_eq!(
        bounded_gaps(given.clone(), &alike, true),
        [0, 1400, 1400, 0]
    );
    // The level's terms: the row below c1 less the row above c2.
    let (_, in_solve) = placed_constraints(given.clone(), &alike, false).expect("constraints");
    assert_eq!(
        in_solve.between,
        [(
            "the rows between c1 and c2, a passive row's bound".to_string(),
            vec![("$row.ra".to_string(), 1), ("$row.rb".to_string(), -1)]
        )]
    );
    // What a drawing reports of the level, where the rows stand as placed.
    assert_eq!(between_at(&placed, &placed), [2500 - 1000]);
    // A thin row alone between the two passive rows gives no term, and no
    // bound none.
    let mut thin = given.clone();
    thin.rows.drain(1..3);
    thin.least = vec![100, 1000];
    thin.stated = vec![gap(0, true), gap(0, true)];
    let (_, in_solve) = placed_constraints(thin, &[], false).expect("constraints");
    assert!(in_solve.between.is_empty());
    let mut none = given;
    none.beyond.clear();
    let (_, in_solve) = placed_constraints(none, &[], false).expect("constraints");
    assert!(in_solve.between.is_empty());
}

/// Five rows, r4 over r3 over r2 over r1 over r0, top to bottom, each 1 um
/// tall and its offset its envelope's bottom, as placed, each gap's least
/// its envelope gap at 0, the top gap pinned, the others free from the
/// stated least of each, top to bottom, `stated`; and two bounds, as the
/// review of the bound's first draft gave them: r4 at least 4 um above r1,
/// and r3 at least 4 um above r0.
fn crossed_rows(stated: [i64; 3]) -> placed_rust_proto::ledare::rows::Rows {
    let row = |name: &str, y0: i64| placed_rust_proto::ledare::rows::Row {
        name: name.into(),
        offset: y0,
        envelope: buffa::MessageField::some(rect(0, y0, 1000, y0 + 1000)),
        ..Default::default()
    };
    let apart = |lower: &str, upper: &str| placed_rust_proto::ledare::rows::Apart {
        lower: lower.into(),
        upper: upper.into(),
        least: 4000,
        reason: format!("{upper} at least 4 um above {lower}"),
        ..Default::default()
    };
    placed_rust_proto::ledare::rows::Rows {
        rows: vec![
            row("r4", 6500),
            row("r3", 5500),
            row("r2", 4500),
            row("r1", 2500),
            row("r0", 0),
        ],
        least: vec![1000; 4],
        stated: vec![
            gap(0, false),
            gap(stated[0], true),
            gap(stated[1], true),
            gap(stated[2], true),
        ],
        beyond: vec![apart("r1", "r4"), apart("r0", "r3")],
        ..Default::default()
    }
}

#[test]
fn a_bound_that_the_floors_hold_has_no_level_and_overlapping_ones_keep_their_slack_at_their_edges()
{
    // The bound of r0 and r3 held by the gap below r1, stated 1.5 um: the
    // floors hold it, so it gets no level, and r1 and r4's 1 um of slack
    // stands in its free edge gap, r1 to r2, its other edge pinned, not in
    // r2 to r3, its interior, where a level of the held bound would let the
    // rows' ties move it.
    let held = crossed_rows([0, 0, 1500]);
    let placed = messages::rows_messages::rows_of_message(&held).expect("rows");
    let needed: Vec<(&str, &str)> = placed
        .needed()
        .iter()
        .map(|a| (a.lower.as_str(), a.upper.as_str()))
        .collect();
    assert_eq!(needed, [("r1", "r4")]);
    assert_eq!(bounded_gaps(held.clone(), &[], false), [0, 0, 1000, 1500]);
    // The discovery, which holds the leasts alone and no stated gap, keeps
    // the held bound too: r3 at least 4 um above r0.
    let (mut dry, _) = placed_constraints(held, &[], true).expect("constraints");
    let (least, _) = dry.between("$row.r0", "$row.r3").expect("a bound");
    assert!(least.is_some_and(|l| l >= 4000), "{least:?}");
    // Both need slack, as far apart, crossing: the levels take the
    // outermost bound first, of two as far apart the one whose upper row
    // stands higher, r1 and r4's, its interior r2 to r3 at its floor, so its
    // slack stands in its free edge gap, r1 to r2, which holds r0 and r3's
    // too; the next, r0 and r3's, has its interior, r1 to r2, as near as the
    // first leaves it.
    let both = crossed_rows([0, 0, 0]);
    let placed = messages::rows_messages::rows_of_message(&both).expect("rows");
    assert_eq!(placed.needed().len(), 2);
    let (_, in_solve) = placed_constraints(both.clone(), &[], false).expect("constraints");
    let order: Vec<&str> = in_solve.between.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        order,
        [
            "the rows between r4 and r1, a passive row's bound",
            "the rows between r3 and r0, a passive row's bound",
        ]
    );
    assert_eq!(bounded_gaps(both, &[], false), [0, 0, 1000, 0]);
    // Nested: r4 at least 7 um above r0 and r3 at least 4 um above r1. The
    // outer bound's level holds its interior, r1 to r3, as near as the inner
    // bound lets it, the inner's slack within, and the outer's 1 um beyond
    // the inner's stands in its own edge gaps, beside r0 and r4.
    let mut nested = crossed_rows([0, 0, 0]);
    nested.beyond = vec![
        placed_rust_proto::ledare::rows::Apart {
            lower: "r0".into(),
            upper: "r4".into(),
            least: 7000,
            reason: "r4 at least 7 um above r0".into(),
            ..Default::default()
        },
        placed_rust_proto::ledare::rows::Apart {
            lower: "r1".into(),
            upper: "r3".into(),
            least: 4000,
            reason: "r3 at least 4 um above r1".into(),
            ..Default::default()
        },
    ];
    nested.stated[0] = gap(0, true);
    // The rows placed where both bounds hold, as the stacking places them.
    for (row, y0) in nested.rows.iter_mut().zip([7000, 5000, 2000, 1000, 0]) {
        row.offset = y0;
        row.envelope = buffa::MessageField::some(rect(0, y0, 1000, y0 + 1000));
    }
    let gaps = bounded_gaps(nested, &[], false);
    assert_eq!(gaps[1] + gaps[2], 2000, "{gaps:?}");
    assert_eq!(gaps[0] + gaps[3], 1000, "{gaps:?}");
}

#[test]
fn rows_as_placed_that_break_a_least_or_a_bound_given_with_them_are_refused() {
    // The placement gives a bound beyond a neighbour only where the rows as
    // placed hold every least, floor and bound that the lowering takes of
    // them: rows that don't are refused, a fault of Ledare's, not drawn
    // wider than placed.
    let mut short = bounded_rows();
    short.beyond[0].least = 6000;
    let found = placed_constraints(short, &[], false)
        .err()
        .expect("refused");
    assert!(found.contains("under their bound, 6000 nm"), "{found}");
    let mut narrow = bounded_rows();
    narrow.least[0] = 3000;
    let found = placed_constraints(narrow, &[], false)
        .err()
        .expect("refused");
    assert!(
        found.contains("rows c1 and ra stand 2500 nm apart as placed"),
        "{found}"
    );
    // Where no bound is given, as before.
    let mut before = bounded_rows();
    before.beyond.clear();
    before.least[0] = 3000;
    assert!(placed_constraints(before, &[], false).is_ok());
    // A gap beyond the bound's rows, a row x below c2, placed 100 nm under
    // its least, as a rule folded beyond a neighbour may leave a free gap
    // where a gap stated wider elsewhere holds it: held as it is where no
    // bound is given, not refused; the lowering widens it.
    let mut outside = bounded_rows();
    outside.rows.push(placed_rust_proto::ledare::rows::Row {
        name: "x".into(),
        offset: -1500,
        envelope: buffa::MessageField::some(rect(-500, -1500, 500, -500)),
        ..Default::default()
    });
    outside.least.push(1600);
    outside.stated.push(gap(0, true));
    let placed = messages::rows_messages::rows_of_message(&outside).expect("rows");
    assert_eq!(placed.bounded(), [true, true, true, true, false]);
    assert_eq!(placed.held_as_placed(), Ok(()));
    assert!(placed_constraints(outside, &[], false).is_ok());
}

#[test]
fn a_bound_in_one_frame_holds_nothing_of_another_frames_gaps() {
    // bounded_rows' five rows, c1 to c2 and their bound, in a frame `f`
    // beside a frame `g` of two rows, x over y, whose gap stands 100 nm
    // under its least as placed, as a well's space folded beyond a tie
    // leaves a free gap where a gap stated wider elsewhere holds it: the
    // bound in `f` holds `g` as it is where no bound is given, so the rows
    // aren't refused, and `g`'s gap stays free to widen.
    let mut given = bounded_rows();
    for r in &mut given.rows {
        r.frame = "f".into();
    }
    let row = |name: &str, y0: i64| placed_rust_proto::ledare::rows::Row {
        name: name.into(),
        offset: y0,
        envelope: buffa::MessageField::some(rect(2000, y0, 3000, y0 + 1000)),
        frame: "g".into(),
        ..Default::default()
    };
    given.rows.push(row("x", 1500));
    given.rows.push(row("y", 0));
    given.least.push(1600);
    given.stated.push(gap(0, true));
    let frame = |name: &str, rows: &[&str], x0: i64, x1: i64, y1: i64| {
        placed_rust_proto::ledare::rows::Frame {
            name: name.into(),
            rows: rows.iter().map(|r| r.to_string()).collect(),
            envelope: buffa::MessageField::some(rect(x0, 0, x1, y1)),
            extent: buffa::MessageField::some(rect(x0, 0, x1, y1)),
            ..Default::default()
        }
    };
    given.frames = vec![
        frame("f", &["c1", "ra", "mid", "rb", "c2"], -500, 500, 6000),
        frame("g", &["x", "y"], 2000, 3000, 2500),
    ];
    given.frame_gaps = vec![gap(0, true)];
    given.align = buffa::MessageField::some(placed_rust_proto::ledare::rows::Align {
        align: Some(
            placed_rust_proto::ledare::rows::__buffa::oneof::align::Align::Side(
                buffa::EnumValue::from(placed_rust_proto::ledare::rows::align::Side::BOTTOM),
            ),
        ),
        ..Default::default()
    });
    let placed = messages::rows_messages::rows_of_message(&given).expect("rows");
    assert_eq!(placed.bounded(), [true, true, true, true, false]);
    assert_eq!(placed.held_as_placed(), Ok(()));
    let (mut c, _) = placed_constraints(given, &[], false).expect("the constraints");
    assert_eq!(c.check_differences(), Ok(()));
    // x at least its least, 1.6 um, above y, wider than placed.
    let (least, _) = c.between("$row.y", "$row.x").expect("a bound");
    assert_eq!(least, Some(1600));
}

/// A row of [`banded_frames`]: its name, its frame's, its frame's offset
/// across, and its shapes, each a layer, a rectangle and its group.
type Drawn<'a> = (&'a str, &'a str, i64, Vec<(&'a str, Rect, Option<u32>)>);

/// Frames side by side on gf180mcuD: `f0` of two rows of cells, `r0` over
/// `r1`, each with a cell of one `exclude_fill` group, its fill marker and
/// stated area alike, a 5 um square in `r0` and a 40 um bar in `r1`, over
/// which the group's statement draws one box; and `f1` of one row, `r2`,
/// whose marker of no group stands high up, at `f1` across. Each row at
/// `rows` up, its shapes where it stands.
fn banded_frames(f1: i64, rows: [i64; 3]) -> Rows {
    let r = Rect::new;
    let (square, bar, high) = (
        r(0, 0, 5_000, 5_000),
        r(0, 0, 40_000, 5_000),
        r(0, 35_000, 5_000, 40_000),
    );
    let drawn: [Drawn<'_>; 3] = [
        (
            "r0",
            "f0",
            0,
            vec![("ndmy", square, Some(0)), ("pmndmy", square, Some(0))],
        ),
        (
            "r1",
            "f0",
            0,
            vec![("ndmy", bar, Some(0)), ("pmndmy", bar, Some(0))],
        ),
        ("r2", "f1", f1, vec![("ndmy", high, None)]),
    ];
    let mut placed = Rows {
        rows: Vec::new(),
        frames: Vec::new(),
        pins: Ordered::new(),
        objects: Ordered::new(),
        anchors: Ordered::new(),
        owners: Ordered::new(),
        edges: Ordered::new(),
        reaches: Vec::new(),
        stepped: Vec::new(),
        least: Vec::new(),
        beyond: Vec::new(),
        marker_bounds: Vec::new(),
        viewed: Ordered::default(),
        stated: Vec::new(),
        frame_gaps: vec![Gap::AtLeast(0)],
        align: Some(placed::Align::Bottom),
        shapes: Vec::new(),
        matched_groups: Vec::new(),
        placed_channels: Vec::new(),
        fingers: Vec::new(),
    };
    for (k, (name, frame, dx, shapes)) in drawn.iter().enumerate() {
        let moved: Vec<(Shape, Option<u32>)> = (shapes.iter())
            .map(|(layer, rect, group)| (Shape::new(layer, rect.moved(*dx, rows[k]), ""), *group))
            .collect();
        let envelope = Rect::bounding(moved.iter().map(|(s, _)| s.rect)).expect("a box");
        for (s, _) in &moved {
            placed.owners.insert(s.clone(), name.to_string());
        }
        placed.rows.push(lowered_rows::Row {
            name: name.to_string(),
            offset: rows[k],
            envelope,
            frame: frame.to_string(),
            rail: None,
            contacts: Vec::new(),
            clearance: 0,
            markers: Vec::new(),
        });
        let markers = (moved.iter()).filter_map(|(s, g)| g.map(|g| (s.layer.clone(), s.rect, g)));
        match placed.frames.iter_mut().find(|f| f.name == *frame) {
            Some(f) => {
                f.rows.push(name.to_string());
                f.cells.push(name.to_string());
                f.envelope = Rect::bounding([f.envelope, envelope]).expect("a box");
                f.extent = f.envelope;
                f.shapes.extend(moved.iter().map(|(s, _)| s.clone()));
                f.fill_markers.extend(markers);
            }
            None => placed.frames.push(lowered_rows::Frame {
                name: frame.to_string(),
                rows: vec![name.to_string()],
                offset: *dx,
                envelope,
                extent: envelope,
                shapes: moved.iter().map(|(s, _)| s.clone()).collect(),
                cells: vec![name.to_string()],
                fill_markers: markers.collect(),
                bridges: Vec::new(),
                device_class: String::new(),
            }),
        }
    }
    placed.least = vec![5_000];
    placed.stated = vec![Gap::AtLeast(5_000)];
    placed
}

/// Whether the solve of frames side by side takes `placed`'s frames and
/// rows where `at` pins them, each frame's offset and each row's, by name.
fn takes(placed: &Rows, at: &[(&str, i64)]) -> Result<(), String> {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let (names, _) = free_rows(Some(placed), true).expect("free rows");
    let mut c = Constraints::new(tech.grid(), at, metric::Native);
    later(&mut c, &tech, Some(placed), &names, 1_000_000, false)
        .map_err(|error| format!("{error:?}"))?;
    c.solve().map(|_| ()).map_err(|error| format!("{error:?}"))
}

#[test]
fn the_solve_keeps_a_band_of_a_groups_areas_in_two_rows_whatever_their_heights() {
    // The frames' facing keeps `f1`'s marker the fill exclusion's 20 um from
    // the band of `f0`'s group's areas across alone, whatever the rows'
    // heights, as the placement and its replay do: the placement's own
    // position, and `r0` raised 10 um, which grows the box that `finish`
    // draws up, are taken; `f1` 2.5 um from the bar's end is not, though
    // `f1`'s marker faces neither area where the rows stand, as a raised
    // `r0` would grow the box beside it (the review of step 7's third
    // round, whose solve took it where the box was held by `r1` alone).
    let placed = banded_frames(60_000, [10_000, 0, 0]);
    let at = |f1: i64, r0: i64| {
        [
            ("$frame.f0", 0),
            ("$frame.f1", f1),
            ("$row.r0", r0),
            ("$row.r1", 0),
            ("$row.r2", 0),
        ]
    };
    assert_eq!(takes(&placed, &at(60_000, 10_000)), Ok(()));
    assert_eq!(takes(&placed, &at(60_000, 20_000)), Ok(()));
    let near = takes(&placed, &at(42_500, 20_000)).expect_err("refused");
    assert!(near.contains("frames f0 and f1"), "{near}");
    let low = takes(&placed, &at(42_500, 10_000)).expect_err("refused");
    assert!(low.contains("frames f0 and f1"), "{low}");
}

/// gf180mcuD descriptor extended with `dualgate` (`thick_oxide`) and `core`
/// entries plus multi-marker classes (`class_a`, `class_ab`, `class_c`).
fn gf180_mos_classes_tech() -> Tech {
    use pdk_rust_proto::ledare::{
        GdsLayer, Layer, MarkerLayer, MarkerSpace, MosClassLayout, MosMarker, Rule,
    };
    let mut pdk = request_testing::descriptor("gf180mcuD");
    let template = pdk
        .device_classes
        .iter()
        .find(|d| d.name == "thick_oxide")
        .expect("thick_oxide class")
        .clone();
    for extra in ["class_a", "class_ab", "class_c"] {
        let mut dev = template.clone();
        dev.name = extra.to_string();
        pdk.device_classes.push(dev);
    }
    let layout = pdk.layout.get_or_insert_default();
    // The fixture states Dualgate's figures of its own, in place of the
    // shipped descriptor's.
    layout.layers.retain(|l| l.name != "dualgate");
    layout.mos_markers.clear();
    let add_layer = |layers: &mut Vec<Layer>, name: &str, gds: i32, space: i64| {
        layers.push(Layer {
            name: name.to_string(),
            gds: buffa::MessageField::some(GdsLayer {
                layer: gds,
                datatype: 0,
                ..Default::default()
            }),
            min_width_nm: 440,
            min_space_nm: space,
            ..Default::default()
        });
    };
    add_layer(&mut layout.layers, "dualgate", 55, 440);
    add_layer(&mut layout.layers, "mark_a", 201, 400);
    add_layer(&mut layout.layers, "mark_b", 202, 500);
    add_layer(&mut layout.layers, "mark_c", 203, 600);
    layout.mos_markers.push(MosMarker {
        layer: "dualgate".to_string(),
        diffusion_enclosure_nm: 320,
        poly_enclosure_nm: 220,
        own_wells: true,
        layers: vec![
            MarkerLayer {
                name: "nwell".to_string(),
                min_space_nm: 1700,
                ..Default::default()
            },
            MarkerLayer {
                name: "diff".to_string(),
                min_width_nm: 300,
                min_space_nm: 360,
                ..Default::default()
            },
        ],
        rules: vec![
            Rule {
                layer: "poly".to_string(),
                other: "diff".to_string(),
                space_nm: Some(300),
                ..Default::default()
            },
            Rule {
                layer: "nwell".to_string(),
                other: "diff".to_string(),
                space_nm: Some(600),
                ..Default::default()
            },
            Rule {
                layer: "nwell".to_string(),
                other: "tap".to_string(),
                space_nm: Some(160),
                ..Default::default()
            },
        ],
        outside: vec![
            MarkerSpace {
                layer: "diff".to_string(),
                space_nm: 240,
                ..Default::default()
            },
            MarkerSpace {
                layer: "poly".to_string(),
                space_nm: 240,
                ..Default::default()
            },
            MarkerSpace {
                layer: "nwell".to_string(),
                space_nm: 240,
                ..Default::default()
            },
        ],
        uncontacted_nm: 400,
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_a".to_string(),
        diffusion_enclosure_nm: 350,
        poly_enclosure_nm: 150,
        own_wells: true,
        outside: vec![
            MarkerSpace {
                layer: "diff".to_string(),
                space_nm: 250,
                ..Default::default()
            },
            MarkerSpace {
                layer: "poly".to_string(),
                space_nm: 250,
                ..Default::default()
            },
            MarkerSpace {
                layer: "nwell".to_string(),
                space_nm: 250,
                ..Default::default()
            },
            // Explicit outside space between mark_a and mark_c (above max(400, 600)).
            MarkerSpace {
                layer: "mark_c".to_string(),
                space_nm: 800,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_b".to_string(),
        diffusion_enclosure_nm: 200,
        poly_enclosure_nm: 300,
        own_wells: false,
        outside: vec![
            MarkerSpace {
                layer: "diff".to_string(),
                space_nm: 220,
                ..Default::default()
            },
            MarkerSpace {
                layer: "poly".to_string(),
                space_nm: 220,
                ..Default::default()
            },
            MarkerSpace {
                layer: "nwell".to_string(),
                space_nm: 220,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_c".to_string(),
        diffusion_enclosure_nm: 260,
        poly_enclosure_nm: 200,
        own_wells: true,
        outside: vec![
            MarkerSpace {
                layer: "diff".to_string(),
                space_nm: 200,
                ..Default::default()
            },
            MarkerSpace {
                layer: "poly".to_string(),
                space_nm: 200,
                ..Default::default()
            },
            MarkerSpace {
                layer: "nwell".to_string(),
                space_nm: 200,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    layout.mos_classes = vec![
        MosClassLayout {
            device_class: "core".to_string(),
            markers: vec![],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "thick_oxide".to_string(),
            markers: vec!["dualgate".to_string()],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "class_a".to_string(),
            markers: vec!["mark_a".to_string()],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "class_ab".to_string(),
            markers: vec!["mark_a".to_string(), "mark_b".to_string()],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "class_c".to_string(),
            markers: vec!["mark_c".to_string()],
            ..Default::default()
        },
    ];
    Tech::new(pdk).expect("valid gf180 mos_classes fixture")
}

/// Two placed frames side by side, each with one row and one facing shape on
/// `(left_layer, right_layer)`, with stored frame device classes.
fn two_shape_frames(
    left_class: &str,
    left_layer: &str,
    right_class: &str,
    right_layer: &str,
    gap: i64,
) -> Rows {
    let left_rect = Rect::new(0, 0, 1000, 1000);
    let right_rect = Rect::new(1000 + gap, 0, 2000 + gap, 1000);
    let left_shape = Shape::new(left_layer, left_rect, "");
    let right_shape = Shape::new(right_layer, right_rect, "");
    type ShapeEdges = Ordered<Shape, ((String, i64), (String, i64))>;
    let mut owners = Ordered::new();
    let mut edges: ShapeEdges = Ordered::new();
    // Marker bands and wells have edges (unowned); diff/tap/poly have row owners.
    let assign =
        |shape: &Shape, row: &str, owners: &mut Ordered<Shape, String>, edges: &mut ShapeEdges| {
            if matches!(
                shape.layer.as_str(),
                "dualgate" | "mark_a" | "mark_b" | "mark_c" | "nwell"
            ) {
                edges.insert(
                    shape.clone(),
                    ((row.to_string(), 0), (row.to_string(), 1000)),
                );
            } else {
                owners.insert(shape.clone(), row.to_string());
            }
        };
    assign(&left_shape, "r0", &mut owners, &mut edges);
    assign(&right_shape, "r1", &mut owners, &mut edges);
    Rows {
        rows: vec![
            lowered_rows::Row {
                name: "r0".into(),
                offset: 0,
                envelope: left_rect,
                frame: "f0".into(),
                rail: None,
                contacts: Vec::new(),
                clearance: 0,
                markers: Vec::new(),
            },
            lowered_rows::Row {
                name: "r1".into(),
                offset: 0,
                envelope: right_rect,
                frame: "f1".into(),
                rail: None,
                contacts: Vec::new(),
                clearance: 0,
                markers: Vec::new(),
            },
        ],
        frames: vec![
            lowered_rows::Frame {
                name: "f0".into(),
                rows: vec!["r0".into()],
                offset: 0,
                envelope: left_rect,
                extent: left_rect,
                shapes: vec![left_shape.clone()],
                cells: Vec::new(),
                fill_markers: Vec::new(),
                bridges: Vec::new(),
                device_class: left_class.into(),
            },
            lowered_rows::Frame {
                name: "f1".into(),
                rows: vec!["r1".into()],
                offset: 1000 + gap,
                envelope: right_rect,
                extent: right_rect,
                shapes: vec![right_shape.clone()],
                cells: Vec::new(),
                fill_markers: Vec::new(),
                bridges: Vec::new(),
                device_class: right_class.into(),
            },
        ],
        pins: Ordered::new(),
        objects: Ordered::new(),
        anchors: Ordered::new(),
        owners,
        edges,
        reaches: Vec::new(),
        stepped: Vec::new(),
        least: Vec::new(),
        beyond: Vec::new(),
        marker_bounds: Vec::new(),
        viewed: Ordered::default(),
        stated: Vec::new(),
        frame_gaps: vec![Gap::AtLeast(0)],
        align: Some(placed::Align::Bottom),
        shapes: vec![left_shape, right_shape],
        matched_groups: Vec::new(),
        placed_channels: Vec::new(),
        fingers: Vec::new(),
    }
}

/// Every least space of `docs/proposals/done/mosfet_classes.md`'s "Between frames"
/// table (plus multi-marker `mark_a`/`mark_b`/`mark_c` lookups), checked
/// directly through `facing`, lowering's `within_reach`, and a solve: exact at
/// `expected`, refused 1 grid step short.
#[test]
fn each_between_frames_lookup_holds_through_facing_within_reach_and_solve() {
    let tech = gf180_mos_classes_tech();
    let cases = [
        // (label, left_class, left_layer, right_class, right_layer, expected_space)
        (
            "two_bands",
            "thick_oxide",
            "dualgate",
            "thick_oxide",
            "dualgate",
            440,
        ),
        ("band_to_diff", "thick_oxide", "dualgate", "", "diff", 240),
        ("band_to_tap", "thick_oxide", "dualgate", "", "tap", 240),
        ("band_to_poly", "thick_oxide", "dualgate", "", "poly", 240),
        ("band_to_nwell", "thick_oxide", "dualgate", "", "nwell", 240),
        (
            "nwell_to_nwell_marked_base",
            "thick_oxide",
            "nwell",
            "",
            "nwell",
            1700,
        ),
        (
            "nwell_to_nwell_marked_marked",
            "thick_oxide",
            "nwell",
            "thick_oxide",
            "nwell",
            1700,
        ),
        (
            "nwell_to_diff_marked_base",
            "thick_oxide",
            "nwell",
            "",
            "diff",
            600,
        ),
        (
            "nwell_to_tap_marked_base",
            "thick_oxide",
            "nwell",
            "",
            "tap",
            160,
        ),
        ("base_nwell_to_nwell", "", "nwell", "", "nwell", 1400),
        (
            "mark_a_to_mark_c_explicit",
            "class_a",
            "mark_a",
            "class_c",
            "mark_c",
            800,
        ),
        (
            "mark_b_to_mark_c_max_min",
            "class_ab",
            "mark_b",
            "class_c",
            "mark_c",
            600,
        ),
    ];
    for (label, left_class, left_layer, right_class, right_layer, expected) in cases {
        // Place initially wide apart (3000 nm) so the frame solve frees $frame.f1.
        let placed = two_shape_frames(left_class, left_layer, right_class, right_layer, 3000);

        // 1. Direct `facing` lookup.
        let f0 = facing_frame(&placed, &placed.frames[0]);
        let f1 = facing_frame(&placed, &placed.frames[1]);
        let pairs = rows_facing::facing(&tech, LeastRows::default(), &[f0], &f1, -10_000)
            .unwrap_or_else(|e| panic!("{label}: facing failed: {e:?}"));
        assert_eq!(
            pairs.len(),
            1,
            "{label}: expected 1 facing pair, got {pairs:?}"
        );
        assert_eq!(pairs[0].space, expected, "{label}: facing space");

        // 2. Lowering's `within_reach` guard: passes when the two shapes stand
        // within reach and refuses past `expected` when moved far apart.
        let near_placed =
            two_shape_frames(left_class, left_layer, right_class, right_layer, expected);
        assert_eq!(
            within_reach(
                &tech,
                &near_placed,
                &near_placed.frames[0],
                &near_placed.frames[1],
                0,
                "test"
            ),
            Ok(()),
            "{label}: within_reach at exact {expected} nm must pass"
        );

        // 3. Lowering's `frames_apart` + solve: accepts `expected`, refuses `expected - 5`.
        let (names, _) = free_rows(Some(&placed), true).expect("free rows");
        let check_at = |gap: i64| -> Result<(), String> {
            let at = [
                ("$frame.f0", 0),
                ("$frame.f1", 1000 + gap),
                ("$row.r0", 0),
                ("$row.r1", 0),
            ];
            let mut c = Constraints::new(tech.grid(), &at, metric::Native);
            later(&mut c, &tech, Some(&placed), &names, 1_000_000, false)
                .map_err(|e| format!("{e:?}"))?;
            c.solve().map(|_| ()).map_err(|e| format!("{e:?}"))
        };
        assert_eq!(
            check_at(expected),
            Ok(()),
            "{label}: exact {expected} nm must pass"
        );
        assert!(
            check_at(expected - 5).is_err(),
            "{label}: {} nm (1 grid step short) must be refused",
            expected - 5
        );
    }
}

/// Hand-built lowering request where a free gap's ordinary floor (`least`) is
/// below `marker_bounds`'s bound and placed distance is at or above it:
/// - with `marker_bounds`, solving for the narrowest gap stops at the bound;
/// - with `marker_bounds` omitted, the same solve narrows past it to `least`.
///
/// Tested for both a single stack and frames side by side.
#[test]
fn lowering_holds_marker_bounds_in_single_stack_and_frames_side_by_side() {
    let tech = gf180_mos_classes_tech();
    let make_rows = |framed: bool, with_bound: bool| -> Rows {
        let r_top = Rect::new(0, 1800, 1000, 2200);
        let r_bot = Rect::new(0, 0, 1000, 400);
        let frame_name = if framed { "f0" } else { "" };
        let mut rows = vec![
            lowered_rows::Row {
                name: "top".into(),
                offset: 1800,
                envelope: r_top,
                frame: frame_name.into(),
                rail: None,
                contacts: Vec::new(),
                clearance: 0,
                markers: Vec::new(),
            },
            lowered_rows::Row {
                name: "bot".into(),
                offset: 0,
                envelope: r_bot,
                frame: frame_name.into(),
                rail: None,
                contacts: Vec::new(),
                clearance: 0,
                markers: Vec::new(),
            },
        ];
        let mut frames = Vec::new();
        let mut frame_gaps = Vec::new();
        let mut align = None;
        if framed {
            let r_side = Rect::new(4000, 0, 5000, 400);
            rows.push(lowered_rows::Row {
                name: "side".into(),
                offset: 0,
                envelope: r_side,
                frame: "f1".into(),
                rail: None,
                contacts: Vec::new(),
                clearance: 0,
                markers: Vec::new(),
            });
            frames.push(lowered_rows::Frame {
                name: "f0".into(),
                rows: vec!["top".into(), "bot".into()],
                offset: 0,
                envelope: Rect::new(0, 0, 1000, 2200),
                extent: Rect::new(0, 0, 1000, 2200),
                shapes: Vec::new(),
                cells: Vec::new(),
                fill_markers: Vec::new(),
                bridges: Vec::new(),
                device_class: "thick_oxide".into(),
            });
            frames.push(lowered_rows::Frame {
                name: "f1".into(),
                rows: vec!["side".into()],
                offset: 4000,
                envelope: r_side,
                extent: r_side,
                shapes: Vec::new(),
                cells: Vec::new(),
                fill_markers: Vec::new(),
                bridges: Vec::new(),
                device_class: String::new(),
            });
            frame_gaps.push(Gap::AtLeast(0));
            align = Some(placed::Align::Bottom);
        }
        let marker_bounds = if with_bound {
            vec![placed::Apart {
                lower: "bot".into(),
                upper: "top".into(),
                least: 1600,
                reason: "keep top's poly inside marker band's bottom edge".into(),
            }]
        } else {
            Vec::new()
        };
        Rows {
            rows,
            frames,
            pins: Ordered::new(),
            objects: Ordered::new(),
            anchors: Ordered::new(),
            owners: Ordered::new(),
            edges: Ordered::new(),
            reaches: Vec::new(),
            stepped: Vec::new(),
            // Ordinary floor is 1000 nm, below marker_bounds's 1600 nm.
            least: vec![1000],
            beyond: Vec::new(),
            marker_bounds,
            viewed: Ordered::default(),
            stated: vec![Gap::AtLeast(0)],
            frame_gaps,
            align,
            shapes: Vec::new(),
            matched_groups: Vec::new(),
            placed_channels: Vec::new(),
            fingers: Vec::new(),
        }
    };

    for framed in [false, true] {
        let solve_min_distance = |with_bound: bool| -> i64 {
            let placed = make_rows(framed, with_bound);
            let (names, free) = free_rows(Some(&placed), framed).expect("free rows");
            let mut fixed: Vec<(&str, i64)> = vec![("$row.bot", 0)];
            if framed {
                fixed.push(("$frame.f0", 0));
                fixed.push(("$row.side", 0));
            }
            let mut c = Constraints::new(tech.grid(), &fixed, metric::Native);
            gap_rows(&mut c, &placed, &names, &[]).expect("gap_rows");
            let _ = free;
            // Ask the solver for the tightest feasible offset of $row.top above $row.bot.
            c.objective.insert("$row.top".to_string(), 1);
            let solved: std::collections::HashMap<String, i128> =
                c.solve().expect("solve").into_iter().collect();
            (solved["$row.top"] - solved.get("$row.bot").copied().unwrap_or(0)) as i64
        };
        assert_eq!(
            solve_min_distance(true),
            1600,
            "framed={framed}: solve must stop at marker_bounds (1600 nm)"
        );
        assert_eq!(
            solve_min_distance(false),
            1000,
            "framed={framed}: without marker_bounds, solve narrows past it to ordinary floor (1000 nm)"
        );
    }
}

/// A mixed frame's thick, core and thick rows, t2 over core over t1, as
/// its request gives them (proposals/done/mosfet_classes.md, "Step 6 design"):
/// each row 100 nm tall, its offset its envelope's bottom; each gap's least
/// 200 nm between the offsets, the neighbours' own rules, whatever the gaps
/// stated; and the two bands' space, 450 nm between t1's and t2's offsets,
/// which those leasts don't hold, given whole in `beyond`. Placed `upper`
/// and `lower` apart between the offsets, each gap stated as `stated`.
fn mixed_rows(
    upper: i64,
    lower: i64,
    stated: [placed_rust_proto::ledare::rows::Gap; 2],
) -> placed_rust_proto::ledare::rows::Rows {
    let row = |name: &str, y0: i64| placed_rust_proto::ledare::rows::Row {
        name: name.into(),
        offset: y0,
        envelope: buffa::MessageField::some(rect(-500, y0, 500, y0 + 100)),
        ..Default::default()
    };
    placed_rust_proto::ledare::rows::Rows {
        rows: vec![row("t2", upper + lower), row("core", lower), row("t1", 0)],
        least: vec![200, 200],
        stated: stated.to_vec(),
        beyond: vec![placed_rust_proto::ledare::rows::Apart {
            lower: "t1".into(),
            upper: "t2".into(),
            least: 450,
            reason: "dualgate's bands' space".into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn a_mixed_frames_bound_beyond_a_neighbour_lets_its_gaps_trade() {
    let free = || [gap(0, true), gap(0, true)];
    // Free gaps across the bound are floored at their leasts, not as
    // placed, so that they trade; as placed, 250 and 200 between the
    // offsets, they hold the bound.
    let given = mixed_rows(250, 200, free());
    let placed = messages::rows_messages::rows_of_message(&given).expect("rows");
    assert_eq!(placed.bounded(), [true, true]);
    assert_eq!(placed.floors(), [200, 200]);
    // Gaps pinned at 250 and 200, or at 200 and 250, each hold the bound
    // and their leasts, and the lowering accepts either, the upper of the
    // second below what a least that folded the bound into it would be.
    for (upper, lower) in [(250, 200), (200, 250)] {
        let pinned = mixed_rows(
            upper,
            lower,
            [gap(upper - 100, false), gap(lower - 100, false)],
        );
        assert!(
            placed_constraints(pinned, &[], false).is_ok(),
            "pinned at {upper} and {lower}"
        );
    }
    // The gap below the core row stated at least 300 between the offsets
    // (200 nm between the envelopes), which holds the bound with the upper
    // gap at its least: the decision stands the upper gap at its least.
    assert_eq!(
        bounded_gaps(
            mixed_rows(200, 300, [gap(0, true), gap(200, true)]),
            &[],
            false
        ),
        [100, 200]
    );
    // Asked to narrow the lower gap, the solve trades it against the upper
    // one and stops where the bound holds: 450 between the thick rows.
    let narrowed = weighed_gaps(
        mixed_rows(200, 250, free()),
        &[],
        false,
        &[("$row.core", 1)],
    );
    assert_eq!(narrowed, [250 - 100, 200 - 100]);
    // Left out of the request, the bound holds nothing: the gaps stand as
    // placed, which no longer trade, and the relations hold no 450.
    let mut unbounded = mixed_rows(200, 250, free());
    unbounded.beyond.clear();
    assert_eq!(
        weighed_gaps(unbounded.clone(), &[], false, &[("$row.core", 1)]),
        [200 - 100, 250 - 100]
    );
    // (The relations' text quotes the reason, its apostrophes escaped.)
    assert!(placed_text(mixed_rows(200, 250, free()), &[], false).contains("dualgate"));
    assert!(!placed_text(unbounded, &[], false).contains("dualgate"));
}

/// Two frames side by side, each of rows of diffusion, every row of the
/// left one under `left_markers` and the right one's under mark_s, on
/// gf180mcuD with a marker `mark_s` whose diffusion's space, 200 nm, is
/// below the base's (proposals/done/mosfet_classes.md, "Step 6 design"), and
/// metal on the left frame's first row; the left frame's shapes end
/// `from_end` nm short of 64 bits.
fn marked_frames(left_markers: [&[&str]; 2], from_end: i64) -> (Tech, Rows) {
    use placed_rust_proto::ledare::rows as placed;
    let mut pdk = request_testing::descriptor("gf180mcuD");
    let mut class_s = pdk
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core")
        .clone();
    class_s.name = "class_s".into();
    pdk.device_classes.push(class_s);
    let layout = pdk.layout.get_or_insert_default();
    layout.layers.push(pdk_rust_proto::ledare::Layer {
        name: "mark_s".into(),
        gds: buffa::MessageField::some(pdk_rust_proto::ledare::GdsLayer {
            layer: 232,
            datatype: 0,
            ..Default::default()
        }),
        min_width_nm: 400,
        min_space_nm: 400,
        ..Default::default()
    });
    layout.mos_markers.push(pdk_rust_proto::ledare::MosMarker {
        layer: "mark_s".into(),
        diffusion_enclosure_nm: 200,
        poly_enclosure_nm: 200,
        layers: vec![pdk_rust_proto::ledare::MarkerLayer {
            name: "diff".into(),
            min_space_nm: 200,
            ..Default::default()
        }],
        outside: ["diff", "tap", "poly"]
            .iter()
            .map(|l| pdk_rust_proto::ledare::MarkerSpace {
                layer: (*l).into(),
                space_nm: 200,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    layout
        .mos_classes
        .push(pdk_rust_proto::ledare::MosClassLayout {
            device_class: "class_s".into(),
            markers: vec!["mark_s".into()],
            ..Default::default()
        });
    let tech = Tech::new(pdk).expect("the rules");
    let mut given = placed::Rows::default();
    let x1 = MOST - from_end;
    // Each frame: its name, its two rows by name and markers, and its
    // shapes' span across.
    type Frame<'a> = (&'a str, [(&'a str, &'a [&'a str]); 2], i64, i64);
    let frames: [Frame<'_>; 2] = [
        (
            "left",
            [("la", left_markers[0]), ("lb", left_markers[1])],
            x1 - 300,
            x1,
        ),
        (
            "right",
            [("ra", &["mark_s"]), ("rb", &["mark_s"])],
            1000,
            1300,
        ),
    ];
    for (frame, rows, x0, x1) in frames {
        let mut shapes = Vec::new();
        let mut names = Vec::new();
        for (k, (row, markers)) in rows.iter().enumerate() {
            let y0 = 1000 * i64::try_from(k).expect("two rows");
            let envelope = rect(x0, y0, x1, y0 + 500);
            given.rows.push(placed::Row {
                name: (*row).into(),
                frame: frame.into(),
                offset: y0,
                envelope: buffa::MessageField::some(envelope.clone()),
                markers: markers.iter().map(|m| (*m).to_string()).collect(),
                ..Default::default()
            });
            let s = cell_rust_proto::ledare::Shape {
                layer: "diff".into(),
                net: format!("{row}_d"),
                rect: buffa::MessageField::some(envelope),
                ..Default::default()
            };
            given.owners.push(placed::Owner {
                shape: i32::try_from(given.shapes.len()).expect("a few shapes"),
                row: (*row).into(),
                ..Default::default()
            });
            given.shapes.push(s.clone());
            shapes.push(s);
            // The left frame's first row's metal, which no marker's figure
            // changes, read by the base view.
            if frame == "left" && k == 0 {
                let metal = cell_rust_proto::ledare::Shape {
                    layer: "m1".into(),
                    net: format!("{row}_m"),
                    rect: buffa::MessageField::some(rect(x0 - 600, y0, x0 - 300, y0 + 230)),
                    ..Default::default()
                };
                given.owners.push(placed::Owner {
                    shape: i32::try_from(given.shapes.len()).expect("a few shapes"),
                    row: (*row).into(),
                    ..Default::default()
                });
                given.shapes.push(metal.clone());
                shapes.push(metal);
            }
            names.push((*row).to_string());
        }
        let envelope = rect(x0, 0, x1, 1500);
        given.frames.push(placed::Frame {
            name: frame.into(),
            rows: names,
            offset: x0,
            envelope: buffa::MessageField::some(envelope.clone()),
            extent: buffa::MessageField::some(envelope),
            shapes,
            ..Default::default()
        });
    }
    given.frame_gaps.push(gap(0, true));
    given.align.get_or_insert_default().align = Some(placed::__buffa::oneof::align::Align::Side(
        placed::align::Side::TOP.into(),
    ));
    let rows = messages::rows_messages::rows_of_message(&given).expect("rows");
    (tech, rows)
}

#[test]
fn the_guard_reaches_by_every_view_of_a_mixed_frames_shapes() {
    // The left frame's diffusion ends 270 nm short of 64 bits: mark_s's
    // 200 nm and the metal's own 255 nm stay within them, the base's 280 nm
    // for diffusion passes them. A frame of
    // mark_s's rows alone reaches by mark_s's figure and passes, its metal,
    // read by the base view, taking no diffusion's figure into the reach; a
    // mixed frame, a row of it under no marker, reaches by the base's too
    // and is refused, as `facing` would overflow on its core shape.
    let base = Tech::new(request_testing::descriptor("gf180mcuD"))
        .expect("the rules")
        .space("diff", None)
        .expect("diffusion's space");
    assert!(base > 270, "{base}");
    for (markers, refused) in [
        ([&["mark_s"][..], &["mark_s"][..]], false),
        ([&["mark_s"][..], &[][..]], true),
    ] {
        let (tech, placed) = marked_frames(markers, 270);
        let found = within_reach(&tech, &placed, &placed.frames[0], &placed.frames[1], 0, WHY);
        assert_eq!(refusal(found).is_some(), refused, "{markers:?}");
    }
}
