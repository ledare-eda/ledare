//! What the lowering program made of `frames_test.py`'s two `FreeGapsTest`
//! room cases (`stick_cases::stick_frames_rooms`): `frames/wide gaps=auto`
//! placed again by the rules at its widened heights (`placed::facing::clearance`
//! == 0 and `faces`), and its room holding two gaps of one frame equal
//! (`alike`).

use std::collections::HashMap;

use draw_lowering::request::ShapeKey;
use placed::facing;
use rows_cases::rect_of;
use stick_cases::frame_gaps;
use stick_cases::stick_frames_rooms::{frames_at_new_heights, room_holds_gaps_equal};

fn facing_frame<'a>(
    rows: &'a placed_rust_proto::ledare::rows::Rows,
    frame_name: &str,
) -> facing::Frame<'a> {
    let mut owners_by_key: HashMap<ShapeKey, &'a str> = HashMap::new();
    for owner in &rows.owners {
        if let Some(shape) = rows.shapes.get(owner.shape as usize) {
            owners_by_key.insert(ShapeKey::of(shape), &owner.row);
        }
    }
    let mut edges_by_key: HashMap<ShapeKey, placed::Edges> = HashMap::new();
    for edge in &rows.edges {
        if let Some(shape) = rows.shapes.get(edge.shape as usize) {
            let b = edge.bottom.as_option().expect("bottom edge");
            let t = edge.top.as_option().expect("top edge");
            edges_by_key.insert(
                ShapeKey::of(shape),
                ((b.row.clone(), b.above), (t.row.clone(), t.above)),
            );
        }
    }
    let placed_frame = rows
        .frames
        .iter()
        .find(|f| f.name == frame_name)
        .expect("frame");
    let frame_rows: Vec<facing::Row<'a>> = rows
        .rows
        .iter()
        .filter(|r| r.frame == frame_name)
        .map(|r| {
            let env = r.envelope.as_option().expect("row envelope");
            facing::Row {
                name: &r.name,
                offset: r.offset,
                envelope: geometry::Rect::new(env.x0, env.y0, env.x1, env.y1),
                clearance: r.clearance,
            }
        })
        .collect();
    let shapes: Vec<spacing::Shape<'a>> = placed_frame
        .shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: rect_of(s),
            net: &s.net,
        })
        .collect();
    let owners: Vec<Option<&'a str>> = placed_frame
        .shapes
        .iter()
        .map(|s| owners_by_key.get(&ShapeKey::of(s)).copied())
        .collect();
    let edges: Vec<Option<placed::Edges>> = placed_frame
        .shapes
        .iter()
        .map(|s| edges_by_key.get(&ShapeKey::of(s)).cloned())
        .collect();
    facing::Frame {
        rows: frame_rows,
        shapes,
        owners,
        edges,
    }
}

fn unique_row<'a>(
    rows: &'a [placed_rust_proto::ledare::rows::Row],
    name: &str,
) -> &'a placed_rust_proto::ledare::rows::Row {
    let matches: Vec<_> = rows.iter().filter(|r| r.name == name).collect();
    assert_eq!(matches.len(), 1, "expected exactly one row named {name}");
    matches[0]
}

fn faces(placed: &placement_rust_proto::ledare::rows::Placed) -> bool {
    let rows = &placed.rows.as_option().expect("rows").rows;
    let resistor = unique_row(rows, "rz");
    let lowest = unique_row(rows, "ground2");
    let rz_env = resistor.envelope.as_option().expect("rz envelope");
    let g2_env = lowest.envelope.as_option().expect("ground2 envelope");
    g2_env.y0 < rz_env.y1 + resistor.clearance
}

#[test]
fn frames_are_placed_again_by_the_rules_at_their_new_heights() {
    let mut recorded = Vec::new();
    let (prep, found, before, after) = frames_at_new_heights(&mut recorded);
    let before_gaps = frame_gaps(&before);
    let [_, before_gap] = before_gaps.as_slice() else {
        panic!("expected 2 frame gaps before, got {before_gaps:?}");
    };
    let after_gaps = frame_gaps(&after);
    let [_, after_gap] = after_gaps.as_slice() else {
        panic!("expected 2 frame gaps after, got {after_gaps:?}");
    };
    assert!(found.frames[1].least < *after_gap);
    assert!(before_gap < after_gap);

    let after_rows = after.rows.as_option().expect("after rows");
    let left = [
        facing_frame(after_rows, "first"),
        facing_frame(after_rows, "second"),
    ];
    let right = facing_frame(after_rows, "compensation");
    let clearance = facing::clearance(
        &prep.placed.inputs.tech,
        tech::LeastRows::default(),
        &left,
        &right,
    )
    .expect("facing clearance");
    assert_eq!(clearance, 0);
    assert!(!faces(&before));
    assert!(faces(&after));
}

#[test]
fn a_frames_room_holds_gaps_of_a_frame_equal() {
    let mut recorded = Vec::new();
    let (alone, held, i, j) = room_holds_gaps_equal(&mut recorded);
    let held_gaps = &held.gaps.as_option().expect("held gaps").gaps;
    assert_eq!(held_gaps[i].least, held_gaps[j].least);
    assert_eq!(held.frames.len(), alone.frames.len());
}
