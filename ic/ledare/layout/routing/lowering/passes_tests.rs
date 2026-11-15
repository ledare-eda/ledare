//! The passes' entries as far as the port goes, each answer the Python's
//! from a scratch run of the same request (scratch/step7a/probe.py's
//! `passes_cases`), its library made to stop where the Rust does: the
//! single-cut pass's realization, the keep-off that something asks for,
//! a room after its builds and the build with a failed pass's crossings.
//! A first request, the room of its failure and the room that it needs,
//! of the reading's request (`request_testing::rich`) without its order,
//! and of each of its edits: of the rows, in a stack and in frames side by
//! side, their latch-up limits' steps, their alignment and the shapes that
//! the rules between frames read, and each that the preamble, the reading
//! or the assembly refuses, or that gives no room, alone and two at once;
//! each failure the Python's, its words and its message's bytes, the first
//! that it meets, each that gets as far as the Rust goes "not yet", and
//! the events that its trace holds by then, by their bytes' digest, each
//! conflict's message cleared, as the Rust writes it.

use buffa::Message;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use sha2::{Digest, Sha256};
use trace_rust_proto::ledare::routing as trace;

#[path = "request_testing.rs"]
mod request_testing;

use request_testing::graph::segment::Direction::{RIGHT, UP};
use request_testing::{junction, object, one_frame, rect, request, rich, room, rows, segment};

use super::*;

/// How an entry's outcome reads, as the scratch run writes the Python's:
/// its result's kind, "not yet", or its failure, readable and as its
/// message's bytes in hex.
fn outcome(found: Result<Lowered, Stopped>) -> (String, String) {
    let failure = match found {
        Ok(Lowered::NoRoom) => return ("no_room".into(), String::new()),
        Ok(Lowered::Drawn(_)) => return ("drawn".into(), String::new()),
        Ok(Lowered::Decision(_)) => return ("decision".into(), String::new()),
        Ok(Lowered::Room(_)) => return ("room".into(), String::new()),
        Err(Stopped::NotYet) => return ("not yet".into(), String::new()),
        Err(Stopped::Failed(failure)) => failure,
    };
    let readable = match failure.as_ref() {
        Failure::Refused { kind, text } => format!(
            "refused {}: {text}",
            match kind {
                RefusedKind::Request => "REQUEST",
                RefusedKind::Geometry => "GEOMETRY",
                RefusedKind::Fault => "FAULT",
            }
        ),
        Failure::Invalid { kind, text } => format!(
            "invalid {}: {text}",
            match kind {
                InvalidKind::CellError => "CELL_ERROR",
                InvalidKind::TechError => "TECH_ERROR",
            }
        ),
        Failure::Constraint(_) => "conflict".into(),
        _ => "another failure".into(),
    };
    let bytes = messages::failure_message(&failure)
        .expect("a failure that its message holds")
        .encode_to_vec();
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    (readable, hex)
}

type Edit = fn(&mut lowering::Request);

/// An entry of the passes, run on a request, its events traced.
type Entry<'a> = &'a dyn Fn(&mut dyn traces::Events) -> Result<Lowered, Stopped>;

fn graph(m: &mut lowering::Request) -> &mut request_testing::graph::Graph {
    m.graph.get_or_insert_default()
}

fn native(m: &mut lowering::Request) -> &mut placed::Rows {
    m.placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default()
}

fn base(_m: &mut lowering::Request) {}

/// A trace's events as the scratch run writes the Python's: how many, and
/// the SHA-256 of their messages' bytes, one after another; none "".
fn events_text(events: &[trace::Event]) -> String {
    if events.is_empty() {
        return String::new();
    }
    let mut digest = Sha256::new();
    for event in events {
        digest.update(event.encode_to_vec());
    }
    let hex: String = digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("{} {hex}", events.len())
}

fn stale_pin(m: &mut lowering::Request) {
    let one = one_frame();
    let mut window = one.pins[0].shape.as_option().expect("a window").clone();
    *native(m) = one;
    window.rect.get_or_insert_default().y1 += 10;
    m.pins
        .push(request_testing::request_pin("upper.a.sd.0", window));
}

fn stale_object(m: &mut lowering::Request) {
    m.objects.get_or_insert_default().objects[0]
        .rect
        .get_or_insert_default()
        .y1 += 10;
    let mut own = object("row.upper", rect(-500, 100, 500, 900));
    own.row = "upper".into();
    own.role = buffa::EnumValue::from(placed::object::Role::BOUND);
    native(m).objects.push(own);
}

fn unheld_node(m: &mut lowering::Request) {
    graph(m)
        .nodes
        .push(junction("existing geometry", "m2", false))
}

fn unheld_segment(m: &mut lowering::Request) {
    graph(m).segments.push(segment(
        "existing geometry",
        "m2",
        "u",
        "k",
        RIGHT,
        0,
        false,
    ))
}

fn unheld_object(m: &mut lowering::Request) {
    m.objects
        .get_or_insert_default()
        .objects
        .push(object("existing geometry", rect(0, 0, 10, 10)))
}

fn tech_error(m: &mut lowering::Request) {
    m.rules = buffa::MessageField::some(pdk_rust_proto::ledare::Pdk {
        name: "toy".into(),
        family: "toy".into(),
        grid_nm: 5,
        ..Default::default()
    })
}

fn unalike(m: &mut lowering::Request) {
    use statements_rust_proto::ledare::{Alike, AlikeGap, Statement, statement};
    m.stated.push(Statement {
        kind: Some(statement::Kind::Alike(Box::new(Alike {
            gaps: vec![
                AlikeGap {
                    upper: "upper".into(),
                    lower: "tap".into(),
                    ..Default::default()
                },
                AlikeGap {
                    upper: "tap".into(),
                    lower: "upper".into(),
                    ..Default::default()
                },
            ],
            why: "upside down".into(),
            ..Default::default()
        }))),
        ..Default::default()
    })
}

fn no_terminal(m: &mut lowering::Request) {
    if let Some(graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind::Pin(p)) =
        &mut graph(m).nodes[1].kind
    {
        p.source = "nope".into();
    }
}

fn run_cycle(m: &mut lowering::Request) {
    let g = graph(m);
    g.nodes.push(junction("p", "m2", false));
    g.nodes.push(junction("q", "m2", false));
    g.segments.push(segment("h", "m2", "u", "p", UP, 0, false));
    g.segments
        .push(segment("y1", "m2", "p", "q", RIGHT, 0, false));
    g.segments
        .push(segment("y2", "m2", "q", "p", RIGHT, 0, false));
}

fn times_past_64_bits(m: &mut lowering::Request) {
    graph(m).spacings[0].times = 1 << 62;
}

fn first_frame_empty(m: &mut lowering::Request) {
    let mut given = rows();
    given.least.truncate(1);
    given.stated.clear();
    given.rows[0].frame = "right".into();
    given.frames[0].rows = vec!["cc".into()];
    *native(m) = given;
    m.pins.truncate(2);
    let g = graph(m);
    g.nodes.truncate(4);
    g.segments.truncate(1);
    g.widths.clear();
    g.spacings.clear();
}

fn no_rows(m: &mut lowering::Request) {
    m.placed.get_or_insert_default().native_rows = buffa::MessageField::none();
    m.pins.truncate(2);
    let g = graph(m);
    g.nodes.truncate(4);
    g.segments.truncate(1);
}

/// A gap of the rows' message, pinned at `nm` or at least it.
fn gap(nm: i64, free: bool) -> placed::Gap {
    use placed::__buffa::oneof::gap::Gap;
    placed::Gap {
        gap: Some(if free { Gap::AtLeast(nm) } else { Gap::Nm(nm) }),
        ..Default::default()
    }
}

/// The hand-written rows, two frames side by side, the left one's row
/// "upper", the right one's "cc", aligned at them, the gap between the
/// frames free.
fn framed(m: &mut lowering::Request) {
    let mut given = rows();
    given.least.clear();
    given.stated.clear();
    given.frame_gaps = vec![gap(0, true)];
    *native(m) = given;
    m.pins.truncate(2);
    let g = graph(m);
    g.nodes.truncate(4);
    g.segments.truncate(1);
    g.widths.clear();
    g.spacings.clear();
}

/// The left frame's nwell, of no row, as far right as 64 bits reach.
fn frame_across(m: &mut lowering::Request) {
    framed(m);
    let rows = native(m);
    for at in [&mut rows.frames[0].shapes[0], &mut rows.shapes[1]] {
        let r = at.rect.get_or_insert_default();
        (r.x0, r.x1) = (i64::MAX - 2000, i64::MAX - 100);
    }
}

/// The left frame's nwell's top edge past 64 bits where its row stands.
fn frame_edge(m: &mut lowering::Request) {
    framed(m);
    native(m).edges[0].top.get_or_insert_default().above = i64::MAX - 100;
}

fn frames_pinned(m: &mut lowering::Request) {
    framed(m);
    native(m).frame_gaps = vec![gap(300, false)];
}

fn named(rows: &[&str]) -> placed::Align {
    use placed::__buffa::oneof::align::Align;
    placed::Align {
        align: Some(Align::Rows(Box::new(placed::align::Named {
            rows: rows.iter().map(|r| r.to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn align_short(m: &mut lowering::Request) {
    framed(m);
    native(m).align = buffa::MessageField::some(named(&["upper"]));
}

fn align_other(m: &mut lowering::Request) {
    framed(m);
    native(m).align = buffa::MessageField::some(named(&["cc", "upper"]));
}

fn align_none(m: &mut lowering::Request) {
    framed(m);
    native(m).align = buffa::MessageField::none();
}

fn frame_empty(m: &mut lowering::Request) {
    use placed::__buffa::oneof::align::Align;
    framed(m);
    let rows = native(m);
    let envelope = rect(-100, 0, 100, 100);
    rows.frames.push(placed::Frame {
        name: "empty".into(),
        offset: 9000,
        envelope: buffa::MessageField::some(envelope.clone()),
        extent: buffa::MessageField::some(envelope),
        ..Default::default()
    });
    rows.frame_gaps.push(gap(0, true));
    rows.align = buffa::MessageField::some(placed::Align {
        align: Some(Align::Side(buffa::EnumValue::from(
            placed::align::Side::TOP,
        ))),
        ..Default::default()
    });
}

fn stepped_twice(m: &mut lowering::Request) {
    framed(m);
    let rows = native(m);
    let reach = rows.stepped[0].steps[1].reach.get_or_insert_default();
    reach.lower = "upper".into();
    reach.upper = "cc".into();
    // Stated again with no step: of the same row, and held by more than
    // one pair of rows, it shares the first's choice.
    rows.stepped.push(placed::Stepped {
        row: "upper".into(),
        ..Default::default()
    });
}

fn owned_elsewhere(m: &mut lowering::Request) {
    framed(m);
    for o in &mut native(m).owners {
        if o.shape == 0 {
            o.row = "upper".into();
        }
    }
}

fn edges_empty(m: &mut lowering::Request) {
    framed(m);
    native(m).edges[0].top.get_or_insert_default().above = -200;
}

fn edges_flat(m: &mut lowering::Request) {
    framed(m);
    native(m).edges[0].top.get_or_insert_default().above = -60 - 120;
}

fn no_row_of_rows(m: &mut lowering::Request) {
    let rows = native(m);
    rows.rows.clear();
    rows.least.clear();
    rows.stated.clear();
    rows.reaches.clear();
    rows.stepped.clear();
    rows.anchors.clear();
    rows.owners.clear();
    rows.edges.clear();
    rows.pins.clear();
    rows.objects.clear();
    m.pins.truncate(2);
    let g = graph(m);
    g.nodes.truncate(4);
    g.segments.truncate(1);
}

fn orders_contradict(m: &mut lowering::Request) {
    // u right of v by their pins, and ordered left of it: the solve's
    // differences hold a positive cycle.
    use request_testing::graph::spatial_order::Direction;
    graph(m).orders.push(request_testing::graph::SpatialOrder {
        direction: buffa::EnumValue::from(Direction::LEFT_TO_RIGHT),
        items: vec!["u".into(), "v".into()],
        ..Default::default()
    });
}

fn no_edges(m: &mut lowering::Request) {
    framed(m);
    native(m).edges.clear();
}

fn stack_stepped(m: &mut lowering::Request) {
    let mut steps = Vec::new();
    for (limit, most) in [(15000, 14000), (20000, 19000)] {
        steps.push(placed::StepReach {
            limit,
            reach: buffa::MessageField::some(placed::Reach {
                lower: "tap".into(),
                upper: "upper".into(),
                most,
                reason: format!("at {} um", limit / 1000),
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    steps[1].apart.push(placed::Apart {
        lower: "tap".into(),
        upper: "upper".into(),
        least: 1000,
        reason: "from the well".into(),
        ..Default::default()
    });
    native(m).stepped.push(placed::Stepped {
        row: "upper".into(),
        steps,
        ..Default::default()
    });
}

fn cases() -> Vec<(&'static str, Vec<Edit>)> {
    vec![
        ("base", vec![base]),
        ("frames", vec![framed]),
        ("frame across past 64 bits", vec![frame_across]),
        ("frame edge past 64 bits", vec![frame_edge]),
        ("frames pinned", vec![frames_pinned]),
        ("frames align short", vec![align_short]),
        ("frames align other", vec![align_other]),
        ("frames align none", vec![align_none]),
        ("frame empty", vec![frame_empty]),
        ("stepped twice", vec![stepped_twice]),
        ("owned elsewhere", vec![owned_elsewhere]),
        ("edges empty", vec![edges_empty]),
        ("no edges", vec![no_edges]),
        ("stack stepped", vec![stack_stepped]),
        ("edges flat", vec![edges_flat]),
        ("no row of the rows", vec![no_row_of_rows]),
        ("orders contradict", vec![orders_contradict]),
        // The reading's request as it is, its order naming an object that
        // it doesn't hold.
        ("unknown order item", vec![base]),
        ("stale pin", vec![stale_pin]),
        ("stale object", vec![stale_object]),
        ("unheld node", vec![unheld_node]),
        ("unheld segment", vec![unheld_segment]),
        ("unheld object", vec![unheld_object]),
        ("tech error", vec![tech_error]),
        ("unalike", vec![unalike]),
        ("no terminal", vec![no_terminal]),
        ("run cycle", vec![run_cycle]),
        ("times 2**62", vec![times_past_64_bits]),
        ("first frame empty", vec![first_frame_empty]),
        ("no rows", vec![no_rows]),
        // Two refusals at once: the first that the Python meets.
        ("stale pin and unheld node", vec![stale_pin, unheld_node]),
        ("tech error and unalike", vec![tech_error, unalike]),
        ("unalike and no terminal", vec![unalike, no_terminal]),
        ("unheld segment and unalike", vec![unheld_segment, unalike]),
        (
            "unheld object and segment",
            vec![unheld_object, unheld_segment],
        ),
    ]
}

/// The Python's answers: by case and entry, its outcome, readable, its
/// failure's message's bytes, and its trace's events.
const EXPECTED: &[(&str, &str, &str, &str, &str)] = &[
    (
        "base",
        "first",
        "not yet",
        "",
        "8 07b1c77747c9b24c059faf502ff71a45a659e5c976477f11f9f903aead7b2943",
    ),
    (
        "base",
        "room_of",
        "not yet",
        "",
        "3 9adcffade95b17f3f6b8e4738f7cc86dab8e36c7980f106a649abca05902cd86",
    ),
    (
        "base",
        "needed_room",
        "not yet",
        "",
        "8 c51a5d3e84d60d68b77fea8f9a4576d5ba04f875c918578de4d33bedbb507090",
    ),
    (
        "frames",
        "first",
        "not yet",
        "",
        "8 7da6120442287115dfbca907da61cf3f1eda1a4daa32bd8055c4f19177e0edcf",
    ),
    (
        "frames",
        "room_of",
        "not yet",
        "",
        "3 7e299e129528b5787f996366ffcf7e2e3edcaeecad8a4fa49c7a63364fd71b1a",
    ),
    (
        "frames",
        "needed_room",
        "not yet",
        "",
        "8 014597ebd1602613dff5bcf6f31b594e84c325425c8ea9a011021c24e5c0274b",
    ),
    (
        "frame across past 64 bits",
        "first",
        "refused REQUEST: frames left and right: their shapes apart by the rules between them: 9223372036854776977 nm across, as far as the rules between their shapes reach, past the 64 bits in which the rules take a distance",
        "32cc01080112c7016672616d6573206c65667420616e642072696768743a20746865697220736861706573206170617274206279207468652072756c6573206265747765656e207468656d3a2039323233333732303336383534373736393737206e6d206163726f73732c20617320666172206173207468652072756c6573206265747765656e207468656972207368617065732072656163682c207061737420746865203634206269747320696e207768696368207468652072756c65732074616b6520612064697374616e6365",
        "2 59d58d15b4405ebeb98f12053bd1c24bcb2cbef6fbdafff5a23713a01286fd1d",
    ),
    (
        "frame across past 64 bits",
        "room_of",
        "not yet",
        "",
        "3 7e299e129528b5787f996366ffcf7e2e3edcaeecad8a4fa49c7a63364fd71b1a",
    ),
    (
        "frame across past 64 bits",
        "needed_room",
        "no_room",
        "",
        "2 93353bd744ca48b839f4b518ad5c662a27e47541ef8ed0fece91366a610f2b7c",
    ),
    (
        "frame edge past 64 bits",
        "first",
        "refused REQUEST: frames left and right: their shapes apart by the rules between them: frame left's shape 0, on nwell, has an edge at 9223372036854775827 nm where the rows stand, past the 64 bits in which the rules take a coordinate",
        "32db01080112d6016672616d6573206c65667420616e642072696768743a20746865697220736861706573206170617274206279207468652072756c6573206265747765656e207468656d3a206672616d65206c656674277320736861706520302c206f6e206e77656c6c2c2068617320616e20656467652061742039323233333732303336383534373735383237206e6d2077686572652074686520726f7773207374616e642c207061737420746865203634206269747320696e207768696368207468652072756c65732074616b65206120636f6f7264696e617465",
        "2 59d58d15b4405ebeb98f12053bd1c24bcb2cbef6fbdafff5a23713a01286fd1d",
    ),
    (
        "frame edge past 64 bits",
        "room_of",
        "not yet",
        "",
        "3 7e299e129528b5787f996366ffcf7e2e3edcaeecad8a4fa49c7a63364fd71b1a",
    ),
    (
        "frame edge past 64 bits",
        "needed_room",
        "no_room",
        "",
        "2 93353bd744ca48b839f4b518ad5c662a27e47541ef8ed0fece91366a610f2b7c",
    ),
    (
        "frames pinned",
        "first",
        "not yet",
        "",
        "8 7da6120442287115dfbca907da61cf3f1eda1a4daa32bd8055c4f19177e0edcf",
    ),
    (
        "frames pinned",
        "room_of",
        "not yet",
        "",
        "3 7e299e129528b5787f996366ffcf7e2e3edcaeecad8a4fa49c7a63364fd71b1a",
    ),
    (
        "frames pinned",
        "needed_room",
        "not yet",
        "",
        "8 014597ebd1602613dff5bcf6f31b594e84c325425c8ea9a011021c24e5c0274b",
    ),
    (
        "frames align short",
        "first",
        "refused REQUEST: frame right: the frames' alignment names no row of it, where each frame's rows are aligned with the first frame's",
        "3275080112716672616d652072696768743a20746865206672616d65732720616c69676e6d656e74206e616d6573206e6f20726f77206f662069742c2077686572652065616368206672616d65277320726f77732061726520616c69676e6564207769746820746865206669727374206672616d652773",
        "1 d35891cbf34ae5bb81fd3735de0c464980dc1485b5b5c5d9827b90356a91a53f",
    ),
    (
        "frames align short",
        "room_of",
        "no_room",
        "",
        "2 db677eb96dde06416f9a76719396fa35f00c61b475a1e0917ed28e557aad2b5e",
    ),
    (
        "frames align short",
        "needed_room",
        "no_room",
        "",
        "1 d35891cbf34ae5bb81fd3735de0c464980dc1485b5b5c5d9827b90356a91a53f",
    ),
    (
        "frames align other",
        "first",
        "refused REQUEST: frame left: the frames' alignment names cc, which is no row of it, where each frame's rows are aligned with the first frame's",
        "3281010801127d6672616d65206c6566743a20746865206672616d65732720616c69676e6d656e74206e616d65732063632c207768696368206973206e6f20726f77206f662069742c2077686572652065616368206672616d65277320726f77732061726520616c69676e6564207769746820746865206669727374206672616d652773",
        "1 d35891cbf34ae5bb81fd3735de0c464980dc1485b5b5c5d9827b90356a91a53f",
    ),
    (
        "frames align other",
        "room_of",
        "no_room",
        "",
        "2 db677eb96dde06416f9a76719396fa35f00c61b475a1e0917ed28e557aad2b5e",
    ),
    (
        "frames align other",
        "needed_room",
        "no_room",
        "",
        "1 d35891cbf34ae5bb81fd3735de0c464980dc1485b5b5c5d9827b90356a91a53f",
    ),
    (
        "frames align none",
        "first",
        "refused REQUEST: frame left: the frames' alignment names no row of it, where each frame's rows are aligned with the first frame's",
        "3274080112706672616d65206c6566743a20746865206672616d65732720616c69676e6d656e74206e616d6573206e6f20726f77206f662069742c2077686572652065616368206672616d65277320726f77732061726520616c69676e6564207769746820746865206669727374206672616d652773",
        "1 d35891cbf34ae5bb81fd3735de0c464980dc1485b5b5c5d9827b90356a91a53f",
    ),
    (
        "frames align none",
        "room_of",
        "no_room",
        "",
        "2 db677eb96dde06416f9a76719396fa35f00c61b475a1e0917ed28e557aad2b5e",
    ),
    (
        "frames align none",
        "needed_room",
        "no_room",
        "",
        "1 d35891cbf34ae5bb81fd3735de0c464980dc1485b5b5c5d9827b90356a91a53f",
    ),
    (
        "frame empty",
        "first",
        "refused REQUEST: frame empty holds no row, where each frame's rows are aligned with the first frame's",
        "3258080112546672616d6520656d70747920686f6c6473206e6f20726f772c2077686572652065616368206672616d65277320726f77732061726520616c69676e6564207769746820746865206669727374206672616d652773",
        "1 d35891cbf34ae5bb81fd3735de0c464980dc1485b5b5c5d9827b90356a91a53f",
    ),
    (
        "frame empty",
        "room_of",
        "no_room",
        "",
        "2 db677eb96dde06416f9a76719396fa35f00c61b475a1e0917ed28e557aad2b5e",
    ),
    (
        "frame empty",
        "needed_room",
        "no_room",
        "",
        "1 d35891cbf34ae5bb81fd3735de0c464980dc1485b5b5c5d9827b90356a91a53f",
    ),
    (
        "stepped twice",
        "first",
        "refused REQUEST: rows upper, upper at a step of their latch-up distance: row upper's limit is stated with 2 steps and with 0, which one choice of a step can't hold",
        "3297010801129201726f77732075707065722c20757070657220617420612073746570206f66207468656972206c617463682d75702064697374616e63653a20726f772075707065722773206c696d6974206973207374617465642077697468203220737465707320616e64207769746820302c207768696368206f6e652063686f696365206f66206120737465702063616e277420686f6c64",
        "2 59d58d15b4405ebeb98f12053bd1c24bcb2cbef6fbdafff5a23713a01286fd1d",
    ),
    (
        "stepped twice",
        "room_of",
        "not yet",
        "",
        "3 7e299e129528b5787f996366ffcf7e2e3edcaeecad8a4fa49c7a63364fd71b1a",
    ),
    (
        "stepped twice",
        "needed_room",
        "no_room",
        "",
        "2 93353bd744ca48b839f4b518ad5c662a27e47541ef8ed0fece91366a610f2b7c",
    ),
    (
        "owned elsewhere",
        "first",
        "refused REQUEST: frames left and right: their shapes apart by the rules between them: frame right's shape 0, on m4, is of row upper, which isn't the frame's",
        "3290010801128b016672616d6573206c65667420616e642072696768743a20746865697220736861706573206170617274206279207468652072756c6573206265747765656e207468656d3a206672616d65207269676874277320736861706520302c206f6e206d342c206973206f6620726f772075707065722c2077686963682069736e277420746865206672616d652773",
        "2 59d58d15b4405ebeb98f12053bd1c24bcb2cbef6fbdafff5a23713a01286fd1d",
    ),
    (
        "owned elsewhere",
        "room_of",
        "not yet",
        "",
        "3 7e299e129528b5787f996366ffcf7e2e3edcaeecad8a4fa49c7a63364fd71b1a",
    ),
    (
        "owned elsewhere",
        "needed_room",
        "no_room",
        "",
        "2 93353bd744ca48b839f4b518ad5c662a27e47541ef8ed0fece91366a610f2b7c",
    ),
    (
        "edges empty",
        "first",
        "refused REQUEST: frames left and right: their shapes apart by the rules between them: frame left's shape 0, on nwell, is empty between its edges where the rows stand",
        "32990108011294016672616d6573206c65667420616e642072696768743a20746865697220736861706573206170617274206279207468652072756c6573206265747765656e207468656d3a206672616d65206c656674277320736861706520302c206f6e206e77656c6c2c20697320656d707479206265747765656e206974732065646765732077686572652074686520726f7773207374616e64",
        "2 59d58d15b4405ebeb98f12053bd1c24bcb2cbef6fbdafff5a23713a01286fd1d",
    ),
    (
        "edges empty",
        "room_of",
        "not yet",
        "",
        "3 7e299e129528b5787f996366ffcf7e2e3edcaeecad8a4fa49c7a63364fd71b1a",
    ),
    (
        "edges empty",
        "needed_room",
        "no_room",
        "",
        "2 93353bd744ca48b839f4b518ad5c662a27e47541ef8ed0fece91366a610f2b7c",
    ),
    (
        "no edges",
        "first",
        "refused REQUEST: frames left and right: their shapes apart by the rules between them: frame left's shape 0, on nwell, is of no row and has no edges",
        "32870108011282016672616d6573206c65667420616e642072696768743a20746865697220736861706573206170617274206279207468652072756c6573206265747765656e207468656d3a206672616d65206c656674277320736861706520302c206f6e206e77656c6c2c206973206f66206e6f20726f7720616e6420686173206e6f206564676573",
        "2 59d58d15b4405ebeb98f12053bd1c24bcb2cbef6fbdafff5a23713a01286fd1d",
    ),
    (
        "no edges",
        "room_of",
        "not yet",
        "",
        "3 7e299e129528b5787f996366ffcf7e2e3edcaeecad8a4fa49c7a63364fd71b1a",
    ),
    (
        "no edges",
        "needed_room",
        "no_room",
        "",
        "2 93353bd744ca48b839f4b518ad5c662a27e47541ef8ed0fece91366a610f2b7c",
    ),
    (
        "stack stepped",
        "first",
        "not yet",
        "",
        "9 a041b4ac833327e8b55b055d3a49df0d7820e5b8eeca3d3b5d5b0e5a1b503972",
    ),
    (
        "stack stepped",
        "room_of",
        "not yet",
        "",
        "3 9adcffade95b17f3f6b8e4738f7cc86dab8e36c7980f106a649abca05902cd86",
    ),
    (
        "stack stepped",
        "needed_room",
        "not yet",
        "",
        "9 cae89c49205bdd573c7f8a26ba494f1ffd2ac5e9e67fc52a0307842c33b7e9b4",
    ),
    (
        "edges flat",
        "first",
        "refused REQUEST: frames left and right: their shapes apart by the rules between them: frame left's shape 0, on nwell, is empty between its edges where the rows stand",
        "32990108011294016672616d6573206c65667420616e642072696768743a20746865697220736861706573206170617274206279207468652072756c6573206265747765656e207468656d3a206672616d65206c656674277320736861706520302c206f6e206e77656c6c2c20697320656d707479206265747765656e206974732065646765732077686572652074686520726f7773207374616e64",
        "2 59d58d15b4405ebeb98f12053bd1c24bcb2cbef6fbdafff5a23713a01286fd1d",
    ),
    (
        "edges flat",
        "room_of",
        "not yet",
        "",
        "3 7e299e129528b5787f996366ffcf7e2e3edcaeecad8a4fa49c7a63364fd71b1a",
    ),
    (
        "edges flat",
        "needed_room",
        "no_room",
        "",
        "2 93353bd744ca48b839f4b518ad5c662a27e47541ef8ed0fece91366a610f2b7c",
    ),
    (
        "no row of the rows",
        "first",
        "not yet",
        "",
        "2 1ac7e91093db8915691d6a2aec87fdda44bb78bc91fa1992618c78021c4443f2",
    ),
    (
        "no row of the rows",
        "room_of",
        "no_room",
        "",
        "3 4f40fed0ee88b84000ffa43685fc9531684201c8d3f86c05b5880842c8136aaf",
    ),
    (
        "no row of the rows",
        "needed_room",
        "not yet",
        "",
        "2 e7759d782ea73538a606796dd77a61faad189256c53f1f207782d73add4d6b5b",
    ),
    (
        "orders contradict",
        "first",
        "conflict",
        "0ab50312ae030a390a080a0470622e78100110ba01222070623a206e6174697665206d312070696e2077696e646f77206c6f77657220782a0270624201024a01010a360a070a03752e7810010a110a0470622e7810ffffffffffffffffff0118002207752061742070622a01752a027062420202024a0201010aa7010a070a03762e7810010a100a03752e7810ffffffffffffffffff01106c227a6f72646572735b305d3a2075206c656674206f6620762c20752061742074686520656e64206f662061207769726520302e3420756d207769646520627920776964746820776964652c20762061742074686520656e64206f662061207769726520302e3420756d207769646520627920776964746820776964652a01752a0176420202024a0201010a360a080a0470612e7810010a100a03762e7810ffffffffffffffffff0118002207762061742070612a01762a027061420202024a0201010a420a110a0470612e7810ffffffffffffffffff0110ba01222070613a206e6174697665206d312070696e2077696e646f7720757070657220782a0270614201024a010110051a0f0a01310a01310a01310a01310a0131203220013a00",
        "1 da9a035034055ee1380d83c409d28b82da3a40a065c40334b7b8d369e98dbd57",
    ),
    (
        "orders contradict",
        "room_of",
        "not yet",
        "",
        "2 f36c2bbb4db187587a32bc476800fb497da4c300ee4a506b76a5e99a3464aab4",
    ),
    (
        "orders contradict",
        "needed_room",
        "not yet",
        "",
        "2 5e1a8e4c5ddb879a7967d4f885341778e1aa13d73b457b31baa4f772a7977f2c",
    ),
    (
        "unknown order item",
        "first",
        "refused REQUEST: orders[0]: unknown or empty object row.lower",
        "32300801122c6f72646572735b305d3a20756e6b6e6f776e206f7220656d707479206f626a65637420726f772e6c6f776572",
        "",
    ),
    ("unknown order item", "room_of", "no_room", "", ""),
    ("unknown order item", "needed_room", "no_room", "", ""),
    (
        "stale pin",
        "first",
        "refused REQUEST: pair: upper.a.sd.0 is where a native row stood before a lowering placed the rows again, wider: take the pins and objects from layout.native_rows, as the rows stand now",
        "32ac01080112a701706169723a2075707065722e612e73642e302069732077686572652061206e617469766520726f772073746f6f64206265666f72652061206c6f776572696e6720706c616365642074686520726f777320616761696e2c2077696465723a2074616b65207468652070696e7320616e64206f626a656374732066726f6d206c61796f75742e6e61746976655f726f77732c2061732074686520726f7773207374616e64206e6f77",
        "",
    ),
    ("stale pin", "room_of", "no_room", "", ""),
    ("stale pin", "needed_room", "no_room", "", ""),
    (
        "stale object",
        "first",
        "refused REQUEST: pair: row.upper is where a native row stood before a lowering placed the rows again, wider: take the pins and objects from layout.native_rows, as the rows stand now",
        "32a901080112a401706169723a20726f772e75707065722069732077686572652061206e617469766520726f772073746f6f64206265666f72652061206c6f776572696e6720706c616365642074686520726f777320616761696e2c2077696465723a2074616b65207468652070696e7320616e64206f626a656374732066726f6d206c61796f75742e6e61746976655f726f77732c2061732074686520726f7773207374616e64206e6f77",
        "",
    ),
    (
        "stale object",
        "room_of",
        "not yet",
        "",
        "3 9adcffade95b17f3f6b8e4738f7cc86dab8e36c7980f106a649abca05902cd86",
    ),
    (
        "stale object",
        "needed_room",
        "not yet",
        "",
        "8 c51a5d3e84d60d68b77fea8f9a4576d5ba04f875c918578de4d33bedbb507090",
    ),
    (
        "unheld node",
        "first",
        "refused REQUEST: node 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "328e0108011289016e6f646520276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    (
        "unheld node",
        "room_of",
        "refused REQUEST: node 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "328e0108011289016e6f646520276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    ("unheld node", "needed_room", "no_room", "", ""),
    (
        "unheld segment",
        "first",
        "refused REQUEST: segment 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "3291010801128c017365676d656e7420276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    (
        "unheld segment",
        "room_of",
        "refused REQUEST: segment 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "3291010801128c017365676d656e7420276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    (
        "unheld segment",
        "needed_room",
        "not yet",
        "",
        "8 4963ac4fbb6c63896b0e041f46242ff6449b5b7366de60667f4cf7831718edde",
    ),
    (
        "unheld object",
        "first",
        "refused REQUEST: object 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "3290010801128b016f626a65637420276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    (
        "unheld object",
        "room_of",
        "refused REQUEST: object 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "3290010801128b016f626a65637420276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    (
        "unheld object",
        "needed_room",
        "not yet",
        "",
        "8 c51a5d3e84d60d68b77fea8f9a4576d5ba04f875c918578de4d33bedbb507090",
    ),
    (
        "tech error",
        "first",
        "invalid TECH_ERROR: toy's descriptor has no layout rules",
        "3a2808021224746f7927732064657363726970746f7220686173206e6f206c61796f75742072756c6573",
        "",
    ),
    (
        "tech error",
        "room_of",
        "invalid TECH_ERROR: toy's descriptor has no layout rules",
        "3a2808021224746f7927732064657363726970746f7220686173206e6f206c61796f75742072756c6573",
        "",
    ),
    (
        "tech error",
        "needed_room",
        "invalid TECH_ERROR: toy's descriptor has no layout rules",
        "3a2808021224746f7927732064657363726970746f7220686173206e6f206c61796f75742072756c6573",
        "",
    ),
    (
        "unalike",
        "first",
        "refused REQUEST: alike(('upper', 'tap'), ('tap', 'upper'), why='upside down'): tap and upper aren't two adjacent rows of one frame, the first above the second",
        "3292010801128d01616c696b652828277570706572272c202774617027292c202827746170272c2027757070657227292c207768793d2775707369646520646f776e27293a2074617020616e64207570706572206172656e27742074776f2061646a6163656e7420726f7773206f66206f6e65206672616d652c207468652066697273742061626f766520746865207365636f6e64",
        "",
    ),
    (
        "unalike",
        "room_of",
        "refused REQUEST: alike(('upper', 'tap'), ('tap', 'upper'), why='upside down'): tap and upper aren't two adjacent rows of one frame, the first above the second",
        "3292010801128d01616c696b652828277570706572272c202774617027292c202827746170272c2027757070657227292c207768793d2775707369646520646f776e27293a2074617020616e64207570706572206172656e27742074776f2061646a6163656e7420726f7773206f66206f6e65206672616d652c207468652066697273742061626f766520746865207365636f6e64",
        "",
    ),
    (
        "unalike",
        "needed_room",
        "refused REQUEST: alike(('upper', 'tap'), ('tap', 'upper'), why='upside down'): tap and upper aren't two adjacent rows of one frame, the first above the second",
        "3292010801128d01616c696b652828277570706572272c202774617027292c202827746170272c2027757070657227292c207768793d2775707369646520646f776e27293a2074617020616e64207570706572206172656e27742074776f2061646a6163656e7420726f7773206f66206f6e65206672616d652c207468652066697273742061626f766520746865207365636f6e64",
        "",
    ),
    (
        "no terminal",
        "first",
        "refused REQUEST: pb: unknown terminal nope",
        "321d0801121970623a20756e6b6e6f776e207465726d696e616c206e6f7065",
        "",
    ),
    ("no terminal", "room_of", "no_room", "", ""),
    ("no terminal", "needed_room", "no_room", "", ""),
    ("run cycle", "first", "conflict", "0a0408062001", ""),
    ("run cycle", "room_of", "no_room", "", ""),
    ("run cycle", "needed_room", "no_room", "", ""),
    (
        "times 2**62",
        "first",
        "refused REQUEST: spacing apart: times=4611686018427387904 times m2's least spacing, 0.14 um, is past the 64 bits of a layout's lengths",
        "32790801127573706163696e672061706172743a2074696d65733d343631313638363031383432373338373930342074696d6573206d322773206c656173742073706163696e672c20302e313420756d2c2069732070617374207468652036342062697473206f662061206c61796f75742773206c656e67746873",
        "",
    ),
    ("times 2**62", "room_of", "no_room", "", ""),
    ("times 2**62", "needed_room", "no_room", "", ""),
    (
        "first frame empty",
        "first",
        "refused REQUEST: frame left holds no row, where the first frame's bottom row stays where it stands as the rows are placed again",
        "32720801126e6672616d65206c65667420686f6c6473206e6f20726f772c20776865726520746865206669727374206672616d65277320626f74746f6d20726f77207374617973207768657265206974207374616e64732061732074686520726f77732061726520706c6163656420616761696e",
        "",
    ),
    ("first frame empty", "room_of", "no_room", "", ""),
    ("first frame empty", "needed_room", "no_room", "", ""),
    (
        "no rows",
        "first",
        "not yet",
        "",
        "2 1ac7e91093db8915691d6a2aec87fdda44bb78bc91fa1992618c78021c4443f2",
    ),
    ("no rows", "room_of", "no_room", "", ""),
    (
        "no rows",
        "needed_room",
        "not yet",
        "",
        "2 e7759d782ea73538a606796dd77a61faad189256c53f1f207782d73add4d6b5b",
    ),
    (
        "stale pin and unheld node",
        "first",
        "refused REQUEST: pair: upper.a.sd.0 is where a native row stood before a lowering placed the rows again, wider: take the pins and objects from layout.native_rows, as the rows stand now",
        "32ac01080112a701706169723a2075707065722e612e73642e302069732077686572652061206e617469766520726f772073746f6f64206265666f72652061206c6f776572696e6720706c616365642074686520726f777320616761696e2c2077696465723a2074616b65207468652070696e7320616e64206f626a656374732066726f6d206c61796f75742e6e61746976655f726f77732c2061732074686520726f7773207374616e64206e6f77",
        "",
    ),
    (
        "stale pin and unheld node",
        "room_of",
        "refused REQUEST: node 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "328e0108011289016e6f646520276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    (
        "stale pin and unheld node",
        "needed_room",
        "no_room",
        "",
        "",
    ),
    (
        "tech error and unalike",
        "first",
        "invalid TECH_ERROR: toy's descriptor has no layout rules",
        "3a2808021224746f7927732064657363726970746f7220686173206e6f206c61796f75742072756c6573",
        "",
    ),
    (
        "tech error and unalike",
        "room_of",
        "invalid TECH_ERROR: toy's descriptor has no layout rules",
        "3a2808021224746f7927732064657363726970746f7220686173206e6f206c61796f75742072756c6573",
        "",
    ),
    (
        "tech error and unalike",
        "needed_room",
        "invalid TECH_ERROR: toy's descriptor has no layout rules",
        "3a2808021224746f7927732064657363726970746f7220686173206e6f206c61796f75742072756c6573",
        "",
    ),
    (
        "unalike and no terminal",
        "first",
        "refused REQUEST: alike(('upper', 'tap'), ('tap', 'upper'), why='upside down'): tap and upper aren't two adjacent rows of one frame, the first above the second",
        "3292010801128d01616c696b652828277570706572272c202774617027292c202827746170272c2027757070657227292c207768793d2775707369646520646f776e27293a2074617020616e64207570706572206172656e27742074776f2061646a6163656e7420726f7773206f66206f6e65206672616d652c207468652066697273742061626f766520746865207365636f6e64",
        "",
    ),
    (
        "unalike and no terminal",
        "room_of",
        "refused REQUEST: alike(('upper', 'tap'), ('tap', 'upper'), why='upside down'): tap and upper aren't two adjacent rows of one frame, the first above the second",
        "3292010801128d01616c696b652828277570706572272c202774617027292c202827746170272c2027757070657227292c207768793d2775707369646520646f776e27293a2074617020616e64207570706572206172656e27742074776f2061646a6163656e7420726f7773206f66206f6e65206672616d652c207468652066697273742061626f766520746865207365636f6e64",
        "",
    ),
    (
        "unalike and no terminal",
        "needed_room",
        "refused REQUEST: alike(('upper', 'tap'), ('tap', 'upper'), why='upside down'): tap and upper aren't two adjacent rows of one frame, the first above the second",
        "3292010801128d01616c696b652828277570706572272c202774617027292c202827746170272c2027757070657227292c207768793d2775707369646520646f776e27293a2074617020616e64207570706572206172656e27742074776f2061646a6163656e7420726f7773206f66206f6e65206672616d652c207468652066697273742061626f766520746865207365636f6e64",
        "",
    ),
    (
        "unheld segment and unalike",
        "first",
        "refused REQUEST: segment 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "3291010801128c017365676d656e7420276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    (
        "unheld segment and unalike",
        "room_of",
        "refused REQUEST: segment 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "3291010801128c017365676d656e7420276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    (
        "unheld segment and unalike",
        "needed_room",
        "refused REQUEST: alike(('upper', 'tap'), ('tap', 'upper'), why='upside down'): tap and upper aren't two adjacent rows of one frame, the first above the second",
        "3292010801128d01616c696b652828277570706572272c202774617027292c202827746170272c2027757070657227292c207768793d2775707369646520646f776e27293a2074617020616e64207570706572206172656e27742074776f2061646a6163656e7420726f7773206f66206f6e65206672616d652c207468652066697273742061626f766520746865207365636f6e64",
        "",
    ),
    (
        "unheld object and segment",
        "first",
        "refused REQUEST: segment 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "3291010801128c017365676d656e7420276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    (
        "unheld object and segment",
        "room_of",
        "refused REQUEST: segment 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
        "3291010801128c017365676d656e7420276578697374696e672067656f6d65747279273a20746865206e616d6520697320746865206c6f776572696e672773206f776e2c20666f72207468652073686170657320647261776e206265666f72652074686520726f7574696e672074686174206e6f206f626a65637420686f6c64733b206e616d65206974206f7468657277697365",
        "",
    ),
    (
        "unheld object and segment",
        "needed_room",
        "no_room",
        "",
        "",
    ),
];

#[test]
fn each_entry_is_the_pythons_as_far_as_the_port_goes() {
    let mut found = Vec::new();
    for (name, edits) in cases() {
        let mut m = rich("sky130A");
        if name != "unknown order item" {
            graph(&mut m).orders.clear();
        }
        for edit in edits {
            edit(&mut m);
        }
        let converted = request(&m);
        let room_request = messages::room_request_of_message(&room(&m)).expect("a room's request");
        let entries: [(&str, Entry<'_>); 3] = [
            ("first", &|events| first(&converted, events)),
            ("room_of", &|events| room_of(&room_request, events)),
            ("needed_room", &|events| needed_room(&converted, events)),
        ];
        for (entry, run) in entries {
            let mut events: Vec<trace::Event> = Vec::new();
            let (readable, hex) = outcome(run(&mut events));
            found.push((name, entry, readable, hex, events_text(&events)));
        }
    }
    assert_eq!(found.len(), EXPECTED.len());
    for ((name, entry, readable, hex, events), expected) in found.iter().zip(EXPECTED) {
        assert_eq!(
            (
                *name,
                *entry,
                readable.as_str(),
                hex.as_str(),
                events.as_str()
            ),
            *expected,
            "{name}, {entry}"
        );
    }
}

#[test]
fn the_reviews_frames_past_64_bits_are_refused() {
    // past_64_bits_test.py's `test_the_reviews_requests_are_refused`: the
    // left frame's shape as far right as 64 bits reach, and the right
    // frame's, of no row, its edges past 64 bits where its row stands.
    let why = "frames left and right: their shapes apart by the rules between them";
    let most = i128::from(i64::MAX);
    let mut across = request_testing::frames_rows();
    for at in [&mut across.frames[0].shapes[0], &mut across.shapes[0]] {
        at.rect = buffa::MessageField::some(rect(i64::MAX - 200, 0, i64::MAX - 100, 100));
    }
    let mut edge = request_testing::frames_rows();
    let envelope = rect(1000, i64::MAX - 1002, 1100, i64::MAX - 902);
    edge.rows[1].offset = i64::MAX - 1002;
    edge.rows[1].envelope = buffa::MessageField::some(envelope.clone());
    edge.frames[1].envelope = buffa::MessageField::some(envelope.clone());
    edge.frames[1].extent = buffa::MessageField::some(envelope);
    edge.owners.truncate(1);
    let at = |above: i64| {
        buffa::MessageField::some(placed::Edge {
            row: "right".into(),
            above,
            ..Default::default()
        })
    };
    edge.edges.push(placed::Edges {
        shape: 1,
        bottom: at(2000),
        top: at(2100),
        ..Default::default()
    });
    for (rows, said) in [
        (
            across,
            format!(
                "{why}: {} nm across, as far as the rules between their shapes reach, past the \
                 64 bits in which the rules take a distance",
                most + 40
            ),
        ),
        (
            edge,
            format!(
                "{why}: frame right's shape 0, on m1, has an edge at {} nm where the rows stand, \
                 past the 64 bits in which the rules take a coordinate",
                most - 1002 + 2000
            ),
        ),
    ] {
        let converted = request(&request_testing::frames_request(rows));
        let mut events: Vec<trace::Event> = Vec::new();
        let (readable, _) = outcome(first(&converted, &mut events));
        assert_eq!(readable, format!("refused REQUEST: {said}"));
    }
}

#[test]
fn a_drawing_request_isnt_ported_yet() {
    let mut drawing = request_testing::drawing();
    drawing.first.get_or_insert_default().rules =
        buffa::MessageField::some(request_testing::descriptor("sky130A"));
    let drawing = messages::drawing_of_message(&drawing).expect("a drawing request");
    assert_eq!(passes_drawing(&drawing), Err(Stopped::NotYet));
}

fn passes_drawing(request: &request::Drawing) -> Result<(), Stopped> {
    drawing(request).map(drop)
}
