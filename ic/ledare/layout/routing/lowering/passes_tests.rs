//! The passes' entries as far as the port goes, each answer the Python's
//! from a scratch run of the same request (scratch/step7b/probe.py's
//! `passes_cases`), its library made to stop where the Rust does: a pass
//! that draws at its cuts (`contact_cuts`, step 8), after its fills and its
//! proof.
//! A first request, the room of its failure and the room that it needs,
//! of the reading's request (`request_testing::rich`) without its order,
//! and of each of its edits: of the rows, in a stack and in frames side by
//! side, their latch-up limits' steps, their alignment and the shapes that
//! the rules between frames read, and each that the preamble, the reading
//! or the assembly refuses, or that gives no room, alone and two at once;
//! each failure the Python's, its words and its message's bytes, the first
//! that it meets, each that gets as far as the Rust goes "not yet", and
//! the events that its trace holds by then, by their bytes' digest, each
//! conflict's message cleared, as the Rust writes it. And room_of_test.py's
//! cases, each request built through `Layout` as that test builds it, with
//! the Python's result and events, which room_cases.py writes in the build;
//! and the room's builds of a failed lowering's constraints, without a
//! solve; and the review's frames past 64 bits, and a wire and metal of
//! its net that face each other along more than 64 bits. And the curated
//! corpus's first and drawing requests and those of a few of the lowering's
//! tests, and requests edited from them or built by hand, first, drawing
//! and needed rooms, each the Python's outcome and events, which
//! decided_cases.py writes in the build, the one of a grid below 0, on
//! which the Python never returned before, within a guard. And the rules
//! refused where the descriptor's grid isn't positive. And a conflict whose
//! text can't be written, which ends a room's builds, and its entry with the
//! refusal in its words.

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

/// The left frame of two rows, upper and low below it, their gap's least 0
/// and none stated, which reads as pinned.
fn frame_of_two(m: &mut lowering::Request) {
    framed(m);
    let rows = native(m);
    let low = placed::Row {
        name: "low".into(),
        offset: -1200,
        frame: "left".into(),
        envelope: buffa::MessageField::some(rect(-500, -1500, 500, -900)),
        ..Default::default()
    };
    rows.rows.insert(1, low);
    rows.frames[0].rows = vec!["upper".into(), "low".into()];
    rows.least = vec![0];
    rows.stated.clear();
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
        ("frame of two rows, no gap stated", vec![frame_of_two]),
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
        "refused GEOMETRY: v: native metal rules out every room for its cuts: pa's native pin window holds no pad of x",
        "325f0802125b763a206e6174697665206d6574616c2072756c6573206f757420657665727920726f6f6d20666f722069747320637574733a2070612773206e61746976652070696e2077696e646f7720686f6c6473206e6f20706164206f662078",
        "10 ce5ac924634cd87c7dda6e74f4f00634e9d3503c4131a6639af2e5d58554664d",
    ),
    (
        "base",
        "room_of",
        "room",
        "",
        "3 9adcffade95b17f3f6b8e4738f7cc86dab8e36c7980f106a649abca05902cd86",
    ),
    (
        "base",
        "needed_room",
        "room",
        "",
        "10 7fbb5e905adf26752efd31c842d74a01df8878da328e6ac439010998b7237cf2",
    ),
    (
        "frames",
        "first",
        "refused GEOMETRY: v: native metal rules out every room for its cuts: pa's native pin window holds no pad of x",
        "325f0802125b763a206e6174697665206d6574616c2072756c6573206f757420657665727920726f6f6d20666f722069747320637574733a2070612773206e61746976652070696e2077696e646f7720686f6c6473206e6f20706164206f662078",
        "10 63db1fdbd9577571896d98d4cd255d9f853f2d75b4992afe078ad57eea17b417",
    ),
    (
        "frames",
        "room_of",
        "room",
        "",
        "8 94353994c40c279606ab7848360d44af69e81c95f620e0fb5213fa479f4e261d",
    ),
    (
        "frames",
        "needed_room",
        "room",
        "",
        "15 32c2bfdaca8f3239cea1362184490b15dff822f70190ee97484cfb4b408a89e7",
    ),
    (
        "frame of two rows, no gap stated",
        "first",
        "refused GEOMETRY: v: native metal rules out every room for its cuts: pa's native pin window holds no pad of x",
        "325f0802125b763a206e6174697665206d6574616c2072756c6573206f757420657665727920726f6f6d20666f722069747320637574733a2070612773206e61746976652070696e2077696e646f7720686f6c6473206e6f20706164206f662078",
        "11 33ed487a9338520e8dd879857c7246d0a78316af02a54b5202dbfe65f554556e",
    ),
    (
        "frame of two rows, no gap stated",
        "room_of",
        "room",
        "",
        "8 3b571fbcff39bd8aaedb3a63e36775a655de5b24dbc5d9f31bb138b3b1b7a6ce",
    ),
    (
        "frame of two rows, no gap stated",
        "needed_room",
        "room",
        "",
        "16 3dd7e64d035e2eb0db722607754331a31009247e4761d80ecf72e96e0bd4825d",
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
        "room",
        "",
        "8 94353994c40c279606ab7848360d44af69e81c95f620e0fb5213fa479f4e261d",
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
        "room",
        "",
        "8 94353994c40c279606ab7848360d44af69e81c95f620e0fb5213fa479f4e261d",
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
        "refused GEOMETRY: v: native metal rules out every room for its cuts: pa's native pin window holds no pad of x",
        "325f0802125b763a206e6174697665206d6574616c2072756c6573206f757420657665727920726f6f6d20666f722069747320637574733a2070612773206e61746976652070696e2077696e646f7720686f6c6473206e6f20706164206f662078",
        "10 63db1fdbd9577571896d98d4cd255d9f853f2d75b4992afe078ad57eea17b417",
    ),
    (
        "frames pinned",
        "room_of",
        "room",
        "",
        "8 94353994c40c279606ab7848360d44af69e81c95f620e0fb5213fa479f4e261d",
    ),
    (
        "frames pinned",
        "needed_room",
        "room",
        "",
        "15 2098d748bcbe078247bd6a1f6d82beba2e86d50f0b2d7b4e8a67adeb9ae178a3",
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
        "room",
        "",
        "8 94353994c40c279606ab7848360d44af69e81c95f620e0fb5213fa479f4e261d",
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
        "room",
        "",
        "8 94353994c40c279606ab7848360d44af69e81c95f620e0fb5213fa479f4e261d",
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
        "room",
        "",
        "8 94353994c40c279606ab7848360d44af69e81c95f620e0fb5213fa479f4e261d",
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
        "room",
        "",
        "8 94353994c40c279606ab7848360d44af69e81c95f620e0fb5213fa479f4e261d",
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
        "refused GEOMETRY: v: native metal rules out every room for its cuts: pa's native pin window holds no pad of x",
        "325f0802125b763a206e6174697665206d6574616c2072756c6573206f757420657665727920726f6f6d20666f722069747320637574733a2070612773206e61746976652070696e2077696e646f7720686f6c6473206e6f20706164206f662078",
        "11 63962085905eb82a1541cc2746649ea7984a6eebfd7b6a20195120ce23cbc7d7",
    ),
    (
        "stack stepped",
        "room_of",
        "room",
        "",
        "3 9adcffade95b17f3f6b8e4738f7cc86dab8e36c7980f106a649abca05902cd86",
    ),
    (
        "stack stepped",
        "needed_room",
        "room",
        "",
        "11 01a440b2618c004659f09252dcff3fb4255afb1c20e9242ef06e13ba3cdc8870",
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
        "room",
        "",
        "8 94353994c40c279606ab7848360d44af69e81c95f620e0fb5213fa479f4e261d",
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
        "refused GEOMETRY: v: native metal rules out every room for its cuts: pa's native pin window holds no pad of x",
        "325f0802125b763a206e6174697665206d6574616c2072756c6573206f757420657665727920726f6f6d20666f722069747320637574733a2070612773206e61746976652070696e2077696e646f7720686f6c6473206e6f20706164206f662078",
        "4 069ddc87789df74cbe89b670d029f6a90263deef6df09344ea1d1cd31cc5757a",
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
        "no_room",
        "",
        "4 8d6cfaa2c4c4f05117853c92b36327a7d490ff4ccf76da275ef6c90c06f01c62",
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
        "room",
        "",
        "2 f36c2bbb4db187587a32bc476800fb497da4c300ee4a506b76a5e99a3464aab4",
    ),
    (
        "orders contradict",
        "needed_room",
        "room",
        "",
        "3 2353b0dc4256545ae369f6d347d677eb1ab693b6955d2f6b2d442336f5aeb923",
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
        "room",
        "",
        "3 9adcffade95b17f3f6b8e4738f7cc86dab8e36c7980f106a649abca05902cd86",
    ),
    (
        "stale object",
        "needed_room",
        "room",
        "",
        "10 7fbb5e905adf26752efd31c842d74a01df8878da328e6ac439010998b7237cf2",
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
        "room",
        "",
        "10 af90a35a767e5209eea55667adc5f3281c2b0bb30ea9456e5005df5a36943717",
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
        "room",
        "",
        "10 7fbb5e905adf26752efd31c842d74a01df8878da328e6ac439010998b7237cf2",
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
        "refused GEOMETRY: v: native metal rules out every room for its cuts: pa's native pin window holds no pad of x",
        "325f0802125b763a206e6174697665206d6574616c2072756c6573206f757420657665727920726f6f6d20666f722069747320637574733a2070612773206e61746976652070696e2077696e646f7720686f6c6473206e6f20706164206f662078",
        "4 069ddc87789df74cbe89b670d029f6a90263deef6df09344ea1d1cd31cc5757a",
    ),
    ("no rows", "room_of", "no_room", "", ""),
    (
        "no rows",
        "needed_room",
        "no_room",
        "",
        "4 8d6cfaa2c4c4f05117853c92b36327a7d490ff4ccf76da275ef6c90c06f01c62",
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

/// A review's request on sky130A (past_64_bits_test.py's `_tall_request`):
/// a wire up m1 from pin p to pin q, `height` nm either side of the
/// origin, beside metal of its net drawn before the routing 100 nm to its
/// right, joined to both pins, whose common extent with the wire passes 64
/// bits where `height` passes 2^62; `transposed`, a wire to the right and
/// the metal above it.
fn tall(height: i64, transposed: bool) -> lowering::Request {
    use circuit_rust_proto::ledare::{Netlist, Port, module, port};
    use request_testing::graph::pin::NativeArea;
    use request_testing::graph::segment::Direction;
    let mut m = lowering::Request {
        completion: buffa::EnumValue::from(lowering::request::Completion::RULE),
        rules: buffa::MessageField::some(request_testing::descriptor("sky130A")),
        ..Default::default()
    };
    let circuit = m.circuit.get_or_insert_default();
    circuit.name = "review".into();
    let module = circuit.module.get_or_insert_default();
    module.name = "review".into();
    module.kind = buffa::EnumValue::from(module::Kind::MANUFACTURABLE);
    module.ports.push(Port {
        name: "x".into(),
        direction: buffa::EnumValue::from(port::Direction::INOUT),
        ..Default::default()
    });
    module.body = Some(module::Body::Netlist(Box::new(Netlist {
        nets: vec!["x".into()],
        ..Default::default()
    })));
    let at = |x0: i64, y0: i64, x1: i64, y1: i64| {
        if transposed {
            rect(y0, x0, y1, x1)
        } else {
            rect(x0, y0, x1, y1)
        }
    };
    let h = height;
    let placed = m.placed.get_or_insert_default();
    for (x0, y0, x1, y1) in [
        (240, -h, 380, h),
        (0, -h, 380, -h + 140),
        (0, h - 140, 380, h),
    ] {
        placed
            .shapes
            .push(request_testing::shape("m1", "x", at(x0, y0, x1, y1)));
    }
    placed.extent = buffa::MessageField::some(at(0, -h, 380, h));
    let g = m.graph.get_or_insert_default();
    for (name, y0, y1) in [("p", -h, -h + 140), ("q", h - 140, h)] {
        m.pins.push(request_testing::request_pin(
            name,
            request_testing::shape("m1", "x", at(0, y0, 140, y1)),
        ));
        g.nodes
            .push(request_testing::pin(name, name, NativeArea::OFF));
    }
    g.segments.push(segment(
        "wire",
        "m1",
        "p",
        "q",
        if transposed {
            Direction::RIGHT
        } else {
            Direction::UP
        },
        0,
        false,
    ));
    m.objects.get_or_insert_default();
    m
}

#[test]
fn a_gap_whose_extent_passes_64_bits_reaches_the_pythons_refusal() {
    // past_64_bits_test.py's `test_a_gap_whose_extent_passes_64_bits`, a
    // review's: a wire and the metal of its net beside it 100 nm away,
    // along y and along x, their common extent 2^63 - 8 nm long, within 64
    // bits, and 1000 nm longer, past them, which the proof takes exactly as
    // far as the decks' 32 bits, which a first request refuses and past
    // which a request's room finds none, as the Python's: the wire's
    // rectangle, (0, -h)-(140, h) or its transpose, in the words of
    // scratch/step7b/unreached.py's `tall`.
    let base = (1_i64 << 62) / 5 * 5;
    for height in [base, base + 500] {
        for transposed in [false, true] {
            let converted = request(&tall(height, transposed));
            let wire = if transposed {
                "(-4.61169e+15, 0)-(4.61169e+15, 0.14) um"
            } else {
                "(0, -4.61169e+15)-(0.14, 4.61169e+15) um"
            };
            let mut events: Vec<trace::Event> = Vec::new();
            let (readable, _) = outcome(first(&converted, &mut events));
            assert_eq!(
                readable,
                format!(
                    "refused REQUEST: m1 (x): {wire}, with the rules' 140 nm around it, past the \
                     32 bits in which the decks take a coordinate"
                ),
                "{height} {transposed}"
            );
            let mut events: Vec<trace::Event> = Vec::new();
            let (readable, _) = outcome(needed_room(&converted, &mut events));
            assert_eq!(readable, "no_room", "{height} {transposed}");
        }
    }
}

#[test]
fn the_hand_written_drawing_requests_outcome_is_the_pythons() {
    // The hand-written drawing request on sky130A: its draw pass refuses
    // an order of an unknown object's, the Python's words and bytes, before
    // any event (scratch/step7c/probe.py's `drawing_case`).
    let mut drawing = request_testing::drawing();
    drawing.first.get_or_insert_default().rules =
        buffa::MessageField::some(request_testing::descriptor("sky130A"));
    let request = messages::drawing_of_message(&drawing).expect("a drawing request");
    let mut events: Vec<trace::Event> = Vec::new();
    let (readable, hex) = outcome(super::drawing(&request, &mut events));
    assert_eq!(
        (
            readable.as_str(),
            hex.as_str(),
            events_text(&events).as_str()
        ),
        (
            "refused REQUEST: orders[0]: unknown or empty object row.lower",
            "32300801122c6f72646572735b305d3a20756e6b6e6f776e206f7220656d707479206f626a65637420726f772e6c6f776572",
            ""
        )
    );
}

/// What an entry gave as the program's result writes it, its bytes in hex,
/// as room_cases.py writes the Python's; "none" for no room of a build.
fn result_hex(found: Result<Lowered, Stopped>) -> String {
    use lowering_rust_proto::ledare::lowering::__buffa::oneof::result::Result as Given;
    let given = match found {
        Ok(Lowered::Room(room)) => Given::Room(Box::new(
            messages::room_message(&room).expect("a room that its message holds"),
        )),
        Ok(Lowered::NoRoom) => Given::NoRoom(true),
        Ok(Lowered::Drawn(_) | Lowered::Decision(_)) => panic!("a room's entry drew"),
        Err(Stopped::Failed(failure)) => Given::Failure(Box::new(
            messages::failure_message(&failure).expect("a failure that its message holds"),
        )),
        Err(Stopped::NotYet) => return "not yet".into(),
    };
    let bytes = lowering::Result {
        result: Some(given),
        ..Default::default()
    }
    .encode_to_vec();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
        .collect()
}

#[test]
fn the_rooms_of_room_of_test_and_of_pictures_are_the_pythons() {
    // room_of_test.py's cases, each request built through `Layout` as it
    // builds it and the Python's result and events, which room_cases.py
    // writes in the build: a failed lowering's room, the room that it
    // needs, the room of the layout's stated orders and of a stated order
    // that the completion holds, the rows built again with the completed
    // order, and a conflict of the rows' offsets alone, which finds no room;
    // then the rooms that the pictures' drawings ask for: frames side by
    // side, their room where a gap between them is too narrow and the room
    // that they need as placed, and rows each the image of its own whose
    // solve narrows its conflict.
    use lowering_rust_proto::ledare::lowering::__buffa::oneof::lowering_request::Request as Kind;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("ROOM_CASES").expect("the cases' rlocation path");
    let text = std::fs::read_to_string(runfiles.rlocation(&path).expect("the cases"))
        .expect("the cases' text");
    let mut seen = Vec::new();
    for line in text.lines() {
        let [name, kind, request_hex, expected, count, digest] =
            line.split(' ').collect::<Vec<_>>()[..]
        else {
            panic!("a case's line: {line}");
        };
        seen.push(name);
        let message =
            lowering::LoweringRequest::decode_from_slice(&unhex(request_hex)).expect("decodes");
        let mut events: Vec<trace::Event> = Vec::new();
        let found = match (kind, &message.request) {
            ("room", Some(Kind::Room(room))) => {
                let room = messages::room_request_of_message(room).expect("a room's request");
                room_of(&room, &mut events)
            }
            ("needed_room", Some(Kind::NeededRoom(needed))) => {
                needed_room(&request(needed), &mut events)
            }
            ("built", Some(Kind::First(first))) => {
                // The rows built again with the completed order, and their
                // least gaps (room_of_test.py's `_built` and `lowest_room`).
                let given = request(first);
                let tech = rules(&given).expect("the rules");
                let recorder = Recorder::new(metric::Native, &mut events);
                let made = built(
                    &given,
                    &given.graph,
                    &given.pins,
                    given.objects.as_ref(),
                    &[],
                    Some(&BTreeSet::new()),
                    &tech,
                    &recorder,
                )
                .expect("its build");
                let native = given.placed.native_rows.as_ref().expect("native rows");
                let found =
                    made.map(|made| least_gaps::lowest_room(&made.made(&tech), native, false, &[]));
                match found {
                    None => Ok(Lowered::NoRoom),
                    Some(found) => room_given(found),
                }
            }
            _ => panic!("{name}: a request of kind {kind}"),
        };
        assert_eq!(result_hex(found), expected, "{name} {kind}");
        if digest != "-" {
            let mut sha = Sha256::new();
            for event in &events {
                sha.update(event.encode_to_vec());
            }
            let hex: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(
                (events.len().to_string(), hex),
                (count.to_string(), digest.to_string()),
                "{name} {kind}"
            );
        }
    }
    assert_eq!(
        seen,
        [
            "narrow",
            "narrow",
            "stated",
            "held",
            "held_completed",
            "crossed_upper",
            "crossed_y",
            "frames.1",
            "frames_needed.0",
            "image_gaps.1"
        ]
    );
}

#[test]
fn each_decided_or_drawn_case_is_the_pythons() {
    // decided_cases.py's cases, which it writes in the build: the curated
    // corpus's first and drawing requests, its square request with an
    // order of two vias that the arrays' rule pairs held, its first
    // requests with an array's reach whose sums pass 64 bits, with a cut
    // whose via's pads or whose arrays' raster pass their bounds, its drawing
    // request with its decision's choices' members edited, its matched-band
    // first request with its gates edited where the keep-off refuses them
    // and where it takes them, those of a few of the lowering's tests, and
    // one's first request and the corpus's rows-pinned with each cut's
    // space edited, at a pitch of 0, below 0, where the Python never
    // returned, and above, its requests that draw with their exports, their
    // cell or two matched gates of 2^63 nm^2 edited, and a wire between two
    // pins, as drawn and over a gate whose area under m1 the drawn wire
    // takes past 128 bits and one that it doesn't, with a shielded net's m3
    // drawn before it past 64 bits, which no routing holds, with another
    // net's column between its m3 and its shield, of a name with a space
    // and without, and with its pin exported alone, in a cell finished and
    // not; descriptors edited
    // either side of where a via's pads, two cuts' region or a matched
    // head's square would be drawn empty, a via's pad past 64 bits, grids
    // of 0, below 0 and of 1 nm, a via whose rules' error comes before a
    // later pad left empty, its first request and the room that it needs,
    // the arrays' reach below 0 and above, and as far below 0 as its cuts'
    // size and a nm further, and m2's drawn space at the most in 64 bits and
    // past it, each the Python's outcome and events.
    use lowering_rust_proto::ledare::lowering::__buffa::oneof::lowering_request::Request as Kind;
    use lowering_rust_proto::ledare::lowering::__buffa::oneof::result::Result as Given;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("DECIDED_CASES").expect("the cases' rlocation path");
    let text = std::fs::read_to_string(runfiles.rlocation(&path).expect("the cases"))
        .expect("the cases' text");
    let mut seen = Vec::new();
    for line in text.lines() {
        let [name, kind, request_hex, expected, count, digest] =
            line.split(' ').collect::<Vec<_>>()[..]
        else {
            panic!("a case's line: {line}");
        };
        seen.push(name);
        let message =
            lowering::LoweringRequest::decode_from_slice(&unhex(request_hex)).expect("decodes");
        let mut events: Vec<trace::Event> = Vec::new();
        let found = match (kind, &message.request) {
            ("first", Some(Kind::First(first))) => super::first(&request(first), &mut events),
            ("drawing", Some(Kind::Drawing(drawing))) => super::drawing(
                &messages::drawing_of_message(drawing).expect("a drawing request"),
                &mut events,
            ),
            ("needed_room", Some(Kind::NeededRoom(needed))) => {
                needed_room(&request(needed), &mut events)
            }
            _ => panic!("{name}: a request of kind {kind}"),
        };
        let given = match found {
            Err(Stopped::NotYet) => None,
            Ok(Lowered::Decision(decision)) => Some(Given::Decision(Box::new(
                messages::decision_message(&decision),
            ))),
            Ok(Lowered::Drawn(drawn)) => {
                Some(Given::Drawn(Box::new(messages::drawn_message(&drawn))))
            }
            Ok(Lowered::Room(room)) => Some(Given::Room(Box::new(
                messages::room_message(&room).expect("a room that its message holds"),
            ))),
            Ok(Lowered::NoRoom) => Some(Given::NoRoom(true)),
            Err(Stopped::Failed(failure)) => Some(Given::Failure(Box::new(
                messages::failure_message(&failure).expect("a failure that its message holds"),
            ))),
        };
        let hex = given.map_or("not_yet".to_string(), |given| {
            let bytes = lowering::Result {
                result: Some(given),
                ..Default::default()
            }
            .encode_to_vec();
            bytes.iter().map(|b| format!("{b:02x}")).collect()
        });
        assert_eq!(hex, expected, "{name} {kind}");
        let mut sha = Sha256::new();
        for event in &events {
            sha.update(event.encode_to_vec());
        }
        let events_hex: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            (events.len().to_string(), events_hex),
            (count.to_string(), digest.to_string()),
            "{name} {kind}"
        );
    }
    assert_eq!(seen.len(), 109, "{seen:?}");
}

#[test]
fn a_grid_that_isnt_positive_is_refused_as_the_rules_are_built() {
    // lower_test.py's `test_a_grid_that_isnt_positive_is_refused`, the
    // Python's words: a grid of 0 and of 5 nm below 0 refused, the rules'
    // error, before anything reads the rules; one of 1 nm, the least that
    // is positive, taken.
    let with_grid = |grid: i64| {
        let mut m = rich("gf180mcuD");
        m.rules.get_or_insert_default().grid_nm = grid;
        rules(&request(&m)).map(|tech| tech.grid())
    };
    for grid in [0, -5] {
        let Err(Stopped::Failed(failure)) = with_grid(grid) else {
            panic!("a grid of {grid} nm refused");
        };
        let Failure::Invalid { kind, text } = *failure else {
            panic!("the rules' error: {failure:?}");
        };
        assert_eq!(
            (kind, text),
            (
                InvalidKind::TechError,
                format!("gf180mcuD's descriptor gives a grid of {grid} nm, which isn't positive")
            )
        );
    }
    assert_eq!(with_grid(1), Ok(1));
}

#[test]
fn a_failure_or_a_decision_that_its_message_cant_hold_is_refused() {
    // messages.py's `_constraint_unheld` and passes.py's `_decision`, as
    // keep_off_test.py holds them: a crossing whose band, from its row,
    // passes the 64 bits in which a message holds it, and a conflict's row
    // whose bound passes them (the keep-off's `unheld`), refused where the
    // failure or the decision would hold them, in their order; within the
    // 64 bits, the failure as it is.
    let crossing = |y1: i128| Crossing {
        owner: "col".into(),
        layer: "m2".into(),
        band: results::Band {
            statement: "e".into(),
            row: "$row.r".into(),
            y0: 9_223_372_036_854_775_000,
            y1,
            frame: "$zero".into(),
        },
    };
    let (past, held) = (
        crossing(9_223_372_036_854_776_000),
        crossing(9_223_372_036_854_775_800),
    );
    let words = "e: the band that col (m2) crosses, 9223372036854775000 to \
                 9223372036854776000 nm from $row.r, past the 64 bits in which its \
                 message holds it";
    let constraint =
        |crossings: Option<BTreeSet<Crossing>>, unheld: Option<&str>| assembly::Error::Constraint {
            error: metric::Error::Constraint {
                held: Some(conflicts::Held::RunCycle),
                reason: String::new(),
                conflict: None,
            },
            orders: Vec::new(),
            crossings,
            unheld: unheld.map(String::from),
        };
    let refused = |text: &str| Failure::Refused {
        kind: RefusedKind::Request,
        text: text.into(),
    };
    let failure = |stopped: Stopped| match stopped {
        Stopped::Failed(failure) => *failure,
        Stopped::NotYet => panic!("a failure"),
    };
    assert_eq!(
        failure(failed(constraint(
            Some(BTreeSet::from([past.clone()])),
            None
        ))),
        refused(words)
    );
    assert_eq!(
        failure(failed(constraint(
            Some(BTreeSet::from([past.clone()])),
            Some("the row's bound")
        ))),
        refused("the row's bound")
    );
    assert!(matches!(
        failure(failed(constraint(
            Some(BTreeSet::from([held.clone()])),
            None
        ))),
        Failure::Constraint(_)
    ));
    // A band's bottom past 64 bits, below them.
    let mut low = held.clone();
    low.band.y0 = -9_223_372_036_854_775_809;
    assert_eq!(
        failure(failed(constraint(Some(BTreeSet::from([low])), None))),
        refused(
            "e: the band that col (m2) crosses, -9223372036854775809 to \
             9223372036854775800 nm from $row.r, past the 64 bits in which its message \
             holds it"
        )
    );
    let decided = |crossings: BTreeSet<Crossing>| assembly::Decided {
        chosen: Ordered::new(),
        offsets: Ordered::new(),
        gaps: Some(Vec::new()),
        orders: Vec::new(),
        apart: Vec::new(),
        clusters: Clusters::default(),
        crossings,
        found: Found::default(),
    };
    let found = Choices {
        nodes: Ordered::new(),
        targets: Ordered::new(),
        stated: BTreeSet::new(),
        choices: Vec::new(),
        found: Found::default(),
    };
    match decision(decided(BTreeSet::from([past])), &found) {
        Err(stopped) => assert_eq!(failure(stopped), refused(words)),
        Ok(_) => panic!("a decision refused"),
    }
    let taken = decision(decided(BTreeSet::from([held.clone()])), &found);
    assert_eq!(
        taken.ok().map(|d| d.crossings),
        Some(BTreeSet::from([held]))
    );
}

// These requests state their geometry here. Events below are only call
// counters for the promised zero-solve rebuild, never expected traces.
mod rooms {
    use super::*;
    use circuit_rust_proto::ledare::{
        Device, Intent, MatchGroup, Mosfet, Netlist, device, intent, match_group, module,
    };
    use request_testing::graph::{
        self as graph, pin::NativeArea, spatial_order::Direction::TOP_TO_BOTTOM,
    };
    use request_testing::{frames_request, pin, request_pin, shape, via};
    use statements_rust_proto::ledare::{
        Ordered as StatedOrder, Statement, ordered::Relation::BELOW, statement,
    };

    fn order(items: &[&str], own: bool) -> graph::SpatialOrder {
        graph::SpatialOrder {
            direction: buffa::EnumValue::from(TOP_TO_BOTTOM),
            items: items.iter().map(|n| n.to_string()).collect(),
            own,
            ..Default::default()
        }
    }

    /// A 1000 nm m3 track between two row bounds, initially 400 nm apart.
    /// Its broad pin windows are outside the rows and do not move with them.
    fn track_request() -> lowering::Request {
        let mut native = placed::Rows::default();
        for (name, y) in [("upper", 500), ("lower", 0)] {
            let envelope = rect(-3000, y, 5000, y + 100);
            native.rows.push(placed::Row {
                name: name.into(),
                offset: y,
                envelope: buffa::MessageField::some(envelope.clone()),
                ..Default::default()
            });
            native.objects.push(placed::Object {
                name: format!("row.{name}"),
                row: name.into(),
                rect: buffa::MessageField::some(envelope),
                layers: vec!["m3".into()],
                role: buffa::EnumValue::from(placed::object::Role::BOUND),
                ..Default::default()
            });
        }
        native.least = vec![500];
        native.stated.push(gap(400, false));
        let mut m = frames_request(native.clone());
        m.objects.get_or_insert_default().objects = native.objects;
        m.circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .body = Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["x".into(), "y".into()],
            ..Default::default()
        })));
        let g = m.graph.get_or_insert_default();
        g.nodes.extend([
            pin("wide0", "wide0", NativeArea::OFF),
            pin("wide1", "wide1", NativeArea::OFF),
        ]);
        g.segments
            .push(segment("wide", "m3", "wide0", "wide1", RIGHT, 1000, false));
        g.orders
            .push(order(&["row.upper", "wide", "row.lower"], false));
        for (name, x) in [("wide0", -12000), ("wide1", 10000)] {
            m.pins.push(request_pin(
                name,
                shape("m3", "x", rect(x, -8000, x + 2000, 12000)),
            ));
        }
        m
    }

    /// w's run is below v, but its far end's large native pad overlaps v
    /// in y and lies entirely to its right. Only an own-scoped order fits.
    fn held_request() -> lowering::Request {
        let mut m = track_request();
        for (name, layer, net, r) in [
            ("a", "m2", "x", rect(-2500, -10080, -1500, -9920)),
            ("n0", "m2", "x", rect(3500, -10500, 4500, -9500)),
            ("v0", "m2", "y", rect(-160, -9860, 160, -9540)),
        ] {
            m.pins.push(request_pin(name, shape(layer, net, r)));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(pin(name, name, NativeArea::OFF));
        }
        let g = m.graph.get_or_insert_default();
        g.nodes.extend([
            via("n", "m1", "m2", Some("n0"), None),
            via("v", "m1", "m2", Some("v0"), None),
        ]);
        g.segments
            .push(segment("w", "m2", "a", "n", RIGHT, 0, false));
        m.stated.push(Statement {
            kind: Some(statement::Kind::Ordered(Box::new(StatedOrder {
                first: "w".into(),
                second: "v".into(),
                relation: buffa::EnumValue::from(BELOW),
                layers: vec!["m2".into()],
                ..Default::default()
            }))),
            ..Default::default()
        });
        let mut single = Statement {
            kind: Some(statement::Kind::SingleCuts(Box::default())),
            ..Default::default()
        };
        if let Some(statement::Kind::SingleCuts(s)) = &mut single.kind {
            s.nets = vec!["x".into(), "y".into()];
            s.why = Some("one cut leaves the order and room as the only choices".into());
        }
        m.stated.push(single);
        m
    }

    fn failed_request(m: &lowering::Request) -> RoomRequest {
        let req = request(m);
        let mut events = Vec::new();
        let Err(Stopped::Failed(failure)) = first(&req, &mut events) else {
            panic!("pinned rows refuse the track");
        };
        let Failure::Constraint(failure) = *failure else {
            panic!("a constraint failure: {failure:?}");
        };
        RoomRequest {
            request: req,
            conflict: failure.conflict.expect("located conflict"),
            orders: failure.orders,
            crossings: failure.crossings.expect("discovery completed"),
        }
    }

    fn room_of_request(room: &RoomRequest) -> Room {
        match room_of(room, &mut traces::Untraced).expect("room request") {
            Lowered::Room(room) => *room,
            found => panic!("a room: {found:?}"),
        }
    }

    fn least(room: &Room) -> Vec<i64> {
        assert!(
            room.conflict.is_none() && room.undetermined.is_none(),
            "{room:?}"
        );
        room.gaps
            .as_ref()
            .expect("recommended gaps")
            .iter()
            .map(|g| g.least)
            .collect()
    }

    fn track_room(req: &Request) -> i64 {
        // Between the facing row edges the track needs its 1000 nm width
        // and m3's clearance on each side. No other shape limits this gap.
        let tech = rules(req).expect("rules");
        1000 + 2 * tech.space("m3", None).expect("m3 space")
    }

    fn call_counts(events: &[trace::Event]) -> (usize, usize) {
        use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;
        events
            .iter()
            .fold((0, 0), |(metric, native), e| match e.kind {
                Some(
                    Kind::Model(_)
                    | Kind::Solve(_)
                    | Kind::Minimum(_)
                    | Kind::Anchored(_)
                    | Kind::Conflict(_),
                ) => (metric + 1, native),
                Some(Kind::Native(_)) => (metric, native + 1),
                _ => (metric, native),
            })
    }

    #[test]
    fn a_rooms_constraints_are_built_again_without_a_solve() {
        for frames in [false, true] {
            let mut m = held_request();
            move_upper(&mut m, 1800 - 400);
            // wide0's own mirror in y about the two broad pin windows
            // fixes its y to (-8000+12000)/2=2000. The straight track
            // shares that y. Its reflected sum survives every build,
            // so Constraints::solve cannot take the untraced
            // from_variable fast path. At the placed 1800 nm gap, the
            // differences alone are feasible (900<=wide.y<=1100);
            // only the sum makes the request fail, after metric entry.
            m.graph
                .get_or_insert_default()
                .correspondences
                .push(graph::Correspondence {
                    name: "track height".into(),
                    pairs: vec![graph::Pair {
                        first: "wide0".into(),
                        second: "wide0".into(),
                        ..Default::default()
                    }],
                    about: buffa::MessageField::some(graph::Pair {
                        first: "wide0".into(),
                        second: "wide1".into(),
                        ..Default::default()
                    }),
                    transform: buffa::EnumValue::from(graph::correspondence::Transform::MIRROR_Y),
                    ..Default::default()
                });
            if frames {
                framed(&mut m);
            }
            let room = failed_request(&m);
            // In frames this reaches room_made's second build, with
            // the failed pass's carried completed orders in its graph.
            assert!(!room.orders.is_empty());
            let req = &room.request;
            let tech = rules(req).expect("rules");
            let objects = req.objects.clone().unwrap_or_default();
            let (stated, _) = open_orders::stated_orders(req, &req.graph, &objects);
            let mut events = Vec::new();
            {
                let recorder = Recorder::new(metric::Native, &mut events);
                let mut made = room_made(
                    req,
                    &stated,
                    &req.pins,
                    req.objects.as_ref(),
                    &room.orders,
                    &room.crossings,
                    &[],
                    &tech,
                    &recorder,
                )
                .expect("reconstruction")
                .expect("constraints");
                assert!(made.added > 0);
                assert!(!made.constraints.sums().is_empty());
                made.constraints
                    .check_differences()
                    .expect("no early cycle refusal");
            }
            // Metric construction/queries and every native solve,
            // minimize and narrow call are counted. No event schedule
            // or payload is an expectation; the fixture rules out the
            // two untraced exits before metric entry, above.
            assert_eq!(call_counts(&events), (0, 0), "frames={frames}");
            let found = room_of_request(&room);
            // Track top=2000+500; upper's facing edge must clear it by
            // m3 space. Subtract the lower row's 100 nm envelope top.
            assert_eq!(
                least(&found),
                [2400 + tech.space("m3", None).expect("space")]
            );
            assert_eq!(found.framed, frames);
            // Positive control: an actual solve on this request enters
            // both the metric and native counters, even though it fails.
            let mut events = Vec::new();
            let _ = first(req, &mut events);
            let (metric, native) = call_counts(&events);
            assert!(metric > 0 && native > 0);
        }
    }

    fn move_upper(m: &mut lowering::Request, by: i64) {
        let native = native(m);
        native.rows[0].offset += by;
        let envelope = native.rows[0].envelope.get_or_insert_default();
        envelope.y0 += by;
        envelope.y1 += by;
        let r = native.objects[0].rect.get_or_insert_default();
        r.y0 += by;
        r.y1 += by;
        m.objects.get_or_insert_default().objects = native.objects.clone();
    }

    #[test]
    fn held_and_completed_own_orders_give_the_same_room_at_its_rebuilt_gaps() {
        let mut m = held_request();
        let failed = failed_request(&m);
        let expected = track_room(&failed.request);
        assert_eq!(least(&room_of_request(&failed)), [expected]);
        move_upper(&mut m, expected - 400);
        let req = request(&m);
        let Lowered::Drawn(drawn) = first(&req, &mut traces::Untraced).expect("draws at its room")
        else {
            panic!("pinned drawing");
        };
        let completed: Vec<_> = drawn
            .orders
            .iter()
            .filter(|o| {
                o.items.iter().map(String::as_str).collect::<BTreeSet<_>>()
                    == BTreeSet::from(["w", "v"])
            })
            .cloned()
            .collect();
        // w's source window lies below v's window, while n0 reaches
        // -9500 and overlaps v's [-9860,-9540] window in y. The completion
        // must exclude w's end pad from this below-order; that pad stands
        // far to v's right and is separated from it horizontally.
        assert_eq!(completed.len(), 1);
        assert!(completed[0].own);
        assert_eq!(completed[0].items, ["w", "v"]);
        assert_eq!(
            completed[0].direction.as_known(),
            Some(graph::spatial_order::Direction::BOTTOM_TO_TOP)
        );
        assert_eq!(completed[0].layers, ["m2"]);
        m.graph.get_or_insert_default().orders.extend(completed);
        // Rebuild from the original 400 nm gap, now free. Keeping the
        // placement at expected with a pinned declaration would impose
        // the claimed minimum even if rebuilding lost the track's space.
        move_upper(&mut m, 400 - expected);
        native(&mut m).stated[0].gap = Some(placed::__buffa::oneof::gap::Gap::AtLeast(400));
        // Build the completed graph through the public entry that holds
        // it as the draw pass does, deriving the room again from below.
        let Lowered::Room(room) =
            needed_room(&request(&m), &mut traces::Untraced).expect("completed graph's room")
        else {
            panic!("native room");
        };
        assert_eq!(least(&room), [expected]);
        assert_eq!(room.gaps.as_ref().expect("gap")[0].placed, 400);
    }

    /// The same two rows, now with two 1000 x 200 nm matched channels in
    /// the upper row, and no m3 row obstacle to obscure the gate keep-off.
    fn gate_request() -> lowering::Request {
        let mut m = track_request();
        let native = native(&mut m);
        native.rows[0].envelope.get_or_insert_default().y1 = 1500;
        native.objects[0].rect.get_or_insert_default().y1 = 1500;
        for o in &mut native.objects {
            o.layers = vec!["m2".into()];
        }
        m.objects.get_or_insert_default().objects = native.objects.clone();
        // A wide m2 track supplies a decide-pass failure at the pinned
        // gap. All gate tests can also remove it to isolate discovery.
        m.graph.get_or_insert_default().segments[0].layer = "m2".into();
        for p in &mut m.pins {
            p.shape.get_or_insert_default().layer = "m2".into();
        }
        let Some(module::Body::Netlist(netlist)) = &mut m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .body
        else {
            unreachable!("netlist");
        };
        for (name, x, d) in [("M1", -1500, "d1"), ("M2", 500, "d2")] {
            netlist.devices.push(Device {
                name: name.into(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    d: d.into(),
                    g: "g".into(),
                    s: "s".into(),
                    b: "b".into(),
                    fingers: 1,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            });
            for s in [
                shape("diff", "", rect(x, 800, x + 1000, 1000)),
                shape("poly", "g", rect(x, 700, x + 1000, 1100)),
                shape("diff", "s", rect(x - 200, 800, x, 1000)),
                shape("diff", d, rect(x + 1000, 800, x + 1200, 1000)),
            ] {
                let native = m
                    .placed
                    .get_or_insert_default()
                    .native_rows
                    .get_or_insert_default();
                native.owners.push(placed::Owner {
                    shape: i32::try_from(native.shapes.len()).expect("few shapes"),
                    row: "upper".into(),
                    ..Default::default()
                });
                native.shapes.push(s.clone());
                m.placed.get_or_insert_default().shapes.push(s);
            }
        }
        let Some(module::Body::Netlist(netlist)) = &mut m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .body
        else {
            unreachable!("netlist");
        };
        netlist.intents.push(Intent {
            kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                members: vec!["M1".into(), "M2".into()],
                geometry: vec![buffa::EnumValue::from(
                    match_group::Geometry::EQUAL_METAL_COVERAGE,
                )],
                ..Default::default()
            }))),
            ..Default::default()
        });
        m.graph
            .get_or_insert_default()
            .same_metals
            .push(graph::SameMetal {
                name: "equal".into(),
                members: vec!["M1".into(), "M2".into()],
                coverage: buffa::EnumValue::from(graph::same_metal::Coverage::EQUAL),
                ..Default::default()
            });
        m
    }

    fn absolute_column(m: &mut lowering::Request, name: &str, x: i64) {
        for (suffix, y) in [("p", 200), ("q", 1600)] {
            let n = format!("{name}{suffix}");
            m.pins.push(request_pin(
                &n,
                shape("m3", "x", rect(x, y, x + 400, y + 400)),
            ));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(pin(&n, &n, NativeArea::OFF));
        }
        m.graph.get_or_insert_default().segments.push(segment(
            name,
            "m3",
            &format!("{name}p"),
            &format!("{name}q"),
            UP,
            0,
            false,
        ));
    }

    fn without_track(m: &mut lowering::Request) {
        m.graph.get_or_insert_default().segments.remove(0);
        m.graph.get_or_insert_default().orders.clear();
        m.graph.get_or_insert_default().nodes.drain(..2);
        m.pins.drain(..2);
    }

    /// Put the pair in the left frame, beside one inert 100 nm row.
    /// Bottom alignment leaves upper free to move, as in the plain stack.
    fn framed(m: &mut lowering::Request) {
        let rows = native(m);
        let top = rows.rows.iter().map(|r| r.envelope.y1).max().expect("rows");
        for r in &mut rows.rows {
            r.frame = "left".into();
        }
        rows.rows.push(placed::Row {
            name: "other".into(),
            frame: "right".into(),
            envelope: buffa::MessageField::some(rect(10000, 0, 10100, 100)),
            ..Default::default()
        });
        for (name, offset, names, envelope) in [
            (
                "left",
                0,
                vec!["upper".into(), "lower".into()],
                rect(-3000, 0, 5000, top),
            ),
            (
                "right",
                10000,
                vec!["other".into()],
                rect(10000, 0, 10100, 100),
            ),
        ] {
            rows.frames.push(placed::Frame {
                name: name.into(),
                rows: names,
                offset,
                envelope: buffa::MessageField::some(envelope.clone()),
                extent: buffa::MessageField::some(envelope),
                ..Default::default()
            });
        }
        rows.frame_gaps.push(gap(5000, true));
        rows.align = buffa::MessageField::some(placed::Align {
            align: Some(placed::__buffa::oneof::align::Align::Side(
                buffa::EnumValue::from(placed::align::Side::BOTTOM),
            )),
            ..Default::default()
        });
    }

    #[test]
    fn a_crossing_proved_only_on_pinned_rows_is_kept_off_in_the_room() {
        let mut m = gate_request();
        without_track(&mut m);
        absolute_column(&mut m, "a", -1400);
        let failed = failed_request(&m);
        assert!(failed.crossings.is_empty());
        let room = room_of_request(&failed);
        // A pinned column spans the gates, but freeing upper lets that
        // band move past its absolute ends, so it is not a crossing.
        // At x inside M1 only, horizontal keep-off is impossible. Its
        // top end must be at least 1600+width/2, so its top cap reaches
        // 1600+width; upper's gate bottom is U+300. Hence U>=1300+width
        // and the envelope gap is U-100 >= 1200+width.
        let width = rules(&failed.request)
            .expect("rules")
            .width("m3")
            .expect("width");
        assert_eq!(least(&room), [1200 + width]);
    }

    #[test]
    fn a_failed_room_carries_only_the_track_anchored_across_the_gate_band() {
        let mut m = gate_request();
        without_track(&mut m);
        absolute_column(&mut m, "a", -1400);
        for (name, x) in [("cp", -2200), ("cq", 1800)] {
            m.pins.push(request_pin(
                name,
                shape("m3", "x", rect(x, 700, x + 400, 1100)),
            ));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(pin(name, name, NativeArea::OFF));
        }
        m.graph
            .get_or_insert_default()
            .segments
            .push(segment("c", "m3", "cp", "cq", RIGHT, 0, false));
        for frames in [false, true] {
            let mut m = m.clone();
            if frames {
                framed(&mut m);
            }
            let room = failed_request(&m);
            // c's ends move with upper and stand beyond both gates in x.
            // a's ends do not move, so only c crosses at every placement.
            assert_eq!(
                room.crossings,
                BTreeSet::from([Crossing {
                    owner: "c".into(),
                    layer: "m3".into(),
                    band: results::Band {
                        statement: "equal".into(),
                        row: "$row.upper".into(),
                        y0: 300,
                        y1: 500,
                        frame: if frames {
                            "$frame.left".into()
                        } else {
                            "$zero".into()
                        },
                    },
                }])
            );
            // c covers both 1000 x 200 nm gates alike; a must stay off.
            // The plain room's cap/band equation gives 1500 nm.
            // Rediscovering on pinned rows would classify a as crossing
            // too, although moving the rows invalidates that crossing.
            if frames {
                // In frames the room also holds the forced completed order
                // c above a. c's highest permitted centre is U+450, so its
                // bottom is at most U+300. Above a's cap at 1900 with 300
                // nm of m3 space requires U>=1900: the gap is 1800 nm.
                assert_eq!(room.orders.len(), 1);
                let held = &room.orders[0];
                assert_eq!(held.items, ["a", "c"]);
                assert_eq!(
                    held.direction.as_known(),
                    Some(graph::spatial_order::Direction::BOTTOM_TO_TOP)
                );
                assert_eq!(held.layers, ["m3"]);
                assert!(held.own);
            }
            let found = room_of_request(&room);
            assert_eq!(least(&found), [if frames { 1800 } else { 1500 }]);
            assert_eq!(found.framed, frames);
            if frames {
                assert_eq!(found.frames[0].least, 5000);
            }
        }
    }

    #[test]
    fn a_failed_decide_carries_its_empty_crossings_into_the_single_cut_room() {
        let mut m = gate_request();
        m.rules = buffa::MessageField::some(request_testing::descriptor("gf180mcuD"));
        for (name, layer, r) in [
            ("p", "m2", rect(-2000, 850, 2000, 1130)),
            ("q", "m3", rect(5000, -8000, 5600, 12000)),
        ] {
            m.pins.push(request_pin(name, shape(layer, "x", r)));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(pin(name, name, NativeArea::OFF));
        }
        let g = m.graph.get_or_insert_default();
        g.nodes.push(via("v", "m2", "m3", Some("p"), None));
        g.segments
            .push(segment("out", "m3", "v", "q", RIGHT, 0, false));
        let req = request(&m);
        let tech = rules(&req).expect("rules");
        let how = How {
            dry: true,
            build_only: true,
            free_gaps: true,
            ..How::default()
        };
        let assembly::Lowered::Built(single) = assembly::lower(
            &req,
            &req.graph,
            &req.pins,
            req.objects.as_ref(),
            &how,
            &tech,
            metric::Native,
            &|_| {},
        )
        .expect("one-cut build") else {
            panic!("built");
        };
        // At one cut, gf180's m2 pad (260+2*10=280 nm) is fixed in p's
        // 280 nm height, while its x end enclosure widens the pad to 380.
        // Its bottom is 850, overlapping the gates by 150 nm.
        // Across all cut rooms the pads' ends can move, so that overlap
        // is no longer fixed. The horizontal out wire's free left end
        // fixes no x overlap with the gates either.
        assert!(
            single.crossed.iter().any(|c| c.owner == "v"),
            "{:?}",
            single.crossed
        );
        let failed = failed_request(&m);
        assert!(failed.crossings.is_empty(), "{:?}", failed.crossings);
        let mut untraced = traces::Untraced;
        let rebuilt = single_room(
            &failed.request,
            &failed.request.graph,
            &failed.request.pins,
            failed.request.objects.as_ref(),
            &[],
            &failed.crossings,
            &tech,
            &Recorder::new(metric::Native, &mut untraced),
        )
        .expect("single-cut reconstruction")
        .expect("rebuilt constraints");
        // The one-cut discovery above found v. Reconstruction must use
        // the decide pass's supplied empty set instead of rediscovering
        // that one-cut crossing; both policies permit the same room.
        assert_eq!(rebuilt.crossed, failed.crossings);
        let found = room_of_request(&failed);
        // Keeping v and out right of both gates is possible, so the only
        // extra room is for wide: 1000 nm plus m2 clearance either side.
        let expected = 1000 + 2 * tech.space("m2", None).expect("space");
        assert_eq!(least(&found), [expected]);
        // With that gap free, the public needed-room entry discovers the
        // same all-room crossing set and must give the same minimum.
        native(&mut m).stated[0].gap = Some(placed::__buffa::oneof::gap::Gap::AtLeast(400));
        let Lowered::Room(needed) =
            needed_room(&request(&m), &mut traces::Untraced).expect("needed room")
        else {
            panic!("native room");
        };
        assert_eq!(least(&needed), [expected]);
    }
}

#[test]
fn a_drawings_single_cuts_are_held_to_the_single_cut_pass() {
    // `_drew` on proofs_tests.rs's hand-made drawing on sky130A, via v's one
    // cut joining a's m1 and m2: where the single-cut pass's targets count
    // v, it is drawn as it is; where they don't, the Python's fault of
    // `check_single_cuts` (scratch/step7b/probe.py's `single_cuts_cases`),
    // which the drawing raises before what statements of cuts name.
    let mut m = request_testing::first("sky130A");
    m.placed.get_or_insert_default().shapes.clear();
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("the rules");
    let shape = |layer: &str, r: (i64, i64, i64, i64)| {
        Shape::new(layer, geometry::Rect::new(r.0, r.1, r.2, r.3), "a")
    };
    let mut nodes: Ordered<String, Node> = Ordered::new();
    nodes.insert(
        "v".into(),
        request_testing::via("v", "m1", "m2", None, None),
    );
    let drawn = Drawn {
        points: Vec::new(),
        shapes: vec![
            ("v".into(), shape("m1", (0, 0, 400, 400))),
            ("v".into(), shape("m2", (0, 0, 400, 400))),
            ("v".into(), shape("via1", (100, 100, 250, 250))),
        ],
        constraints: 0,
        runs: Vec::new(),
        access_bounds: Vec::new(),
        orders: Vec::new(),
        pins: Vec::new(),
        to_edges: Vec::new(),
        meeting: Vec::new(),
        kept: Vec::new(),
        cuts_kept: Vec::new(),
        cuts_chosen: Vec::new(),
        orders_chosen: Vec::new(),
        vias_found: BTreeSet::new(),
        named_cuts: Vec::new(),
        orders_found: Vec::new(),
        discovery: Discovery::default(),
    };
    let counted: Ordered<String, BTreeSet<String>> = {
        let mut found = Ordered::new();
        found.insert("v".to_string(), BTreeSet::from(["via1".to_string()]));
        found
    };
    let held = drew_checked(
        &req,
        &req.graph,
        &drawn,
        &nodes,
        &counted,
        &BTreeSet::new(),
        &tech,
    )
    .expect("held");
    assert_eq!(held.shapes, drawn.shapes);
    assert_eq!(
        drew_checked(
            &req,
            &req.graph,
            &drawn,
            &nodes,
            &Ordered::new(),
            &BTreeSet::new(),
            &tech,
        )
        .map(|_| ()),
        Err(Stopped::Failed(Box::new(Failure::Refused {
            kind: RefusedKind::Fault,
            text: "pair: the connections by one cut that the lowering drew aren't those that its \
                   solve counted, a fault of the lowering: v (via1), which the single-cut pass \
                   didn't give"
                .into(),
        })))
    );
}

#[test]
fn a_conflict_whose_text_cant_be_written_ends_the_rooms_builds_and_is_the_refusal() {
    // Where a room's build meets it (`room_failed`: `_build`,
    // `_single_room`; `crossings_failed`: `_discovery_crossings`, whose
    // single-cut pass solves), or the room's search (`room_stopped`,
    // least_gaps_tests.rs's chain), it ends the entry: the refusal in its
    // words, of kind REQUEST, where any other refusal gives none, as
    // room_of_test.py's `UnwritableTest` and lower_test.py hold the
    // Python's.
    let said = "a conflict's factors add up to an excess past a float's range in um, in which \
                its text says it";
    let refused = || refused(said.into());
    let unwritable = || assembly::Error::from(metric::Error::Unwritable(said.into()));
    assert!(matches!(
        unwritable(),
        assembly::Error::Metric(metric::Error::Unwritable(_))
    ));
    assert_eq!(room_failed(unwritable()), Err(refused()));
    assert_eq!(crossings_failed(unwritable()), Err(refused()));
    assert_eq!(
        room_stopped(least_gaps::Failed::Metric(metric::Error::Unwritable(
            said.into()
        ))),
        refused()
    );
    assert_eq!(failed(unwritable()), refused());
    // Any other refusal, a LayoutError, gives none there.
    let other = || assembly::Error::from(metric::Error::Refused(said.into()));
    assert_eq!(room_failed(other()), Ok(()));
    assert_eq!(crossings_failed(other()), Ok(None));
}

#[test]
fn the_first_unrepresentable_choice_bound_is_a_request_refusal() {
    for apart in [1_i128 << 63, (1_i128 << 63) - 1] {
        // A chosen b-a >= -apart appears as b-a-binary >= -apart-1
        // in its diagnostic conflict. The adjacent values are thus
        // -2^63-1 (unwritable) and -2^63 (an ordinary conflict).
        let exact = -apart - 1;
        let row = metric::Row::new(
            &[("b", 1), ("a", -1), ("$choice.0.0", -1)],
            i64::try_from(exact).unwrap_or(i64::MIN),
            None,
            "b well below a",
        );
        let conflict = metric::Conflict {
            rows: vec![row],
            grid: 1,
            factors: None,
            of: 1,
            stopped: String::new(),
            off_grid: false,
            chooses: true,
        };
        let words = format!(
            "b well below a: a bound of {exact} grid steps, past the 64 bits in which a conflict's message holds it"
        );
        // KeptOff carries the exact-bound refusal separately because
        // its Conflict rows themselves have int64 bounds.
        let unheld = i64::try_from(exact).is_err().then_some(words.clone());
        let stopped = failed(assembly::Error::Constraint {
            error: metric::Error::Constraint {
                held: None,
                reason: String::new(),
                conflict: Some(Box::new(conflict.clone())),
            },
            orders: Vec::new(),
            crossings: Some(BTreeSet::new()),
            unheld,
        });
        let Stopped::Failed(failure) = stopped else {
            panic!("a completed failure")
        };
        let message = messages::failure_message(&failure).expect("an encodable failure");
        use lowering::failure::Failure as Kind;
        match message.failure {
            Some(Kind::Refused(refused)) if exact < i128::from(i64::MIN) => {
                assert_eq!(
                    refused.kind.as_known(),
                    Some(lowering::refused::Kind::REQUEST)
                );
                assert_eq!(refused.text, words);
            }
            Some(Kind::Conflict(held)) if exact == i128::from(i64::MIN) => {
                // The representable neighbor keeps its bound and reason
                // through the pass and protobuf, and stays a conflict.
                let held = held.conflict.as_option().unwrap();
                assert_eq!(held.rows.len(), 1);
                assert_eq!(held.rows[0].lower, i64::MIN);
                assert_eq!(held.rows[0].reason, "b well below a");
                assert_eq!(messages::conflict_of_message(held).unwrap(), conflict);
            }
            other => panic!("wrong failure kind: {other:?}"),
        }
    }
}

/// Small requests whose geometry and refusal rules are written beside the
/// assertions. Discovery is returned data; trace events are not an oracle.
mod program_wiring {
    use super::*;
    use request_testing::graph::{self, pin::NativeArea, spatial_order::Direction};
    use request_testing::{boundary, descriptor, pin, request_pin, shape, via};

    /// Two 800 nm m1 pin windows, centred at (-1000, 0) and (1000, 0),
    /// joined through m2 by two vias. No prior metal or native placement
    /// obscures the input. Tests add just the field whose rule they check.
    fn wire() -> lowering::Request {
        use circuit_rust_proto::ledare::{Netlist, Port, module, port};
        let mut m = lowering::Request {
            rules: buffa::MessageField::some(descriptor("sky130A")),
            completion: lowering::request::Completion::RULE.into(),
            ..Default::default()
        };
        let circuit = m.circuit.get_or_insert_default();
        circuit.name = "wire".into();
        let module = circuit.module.get_or_insert_default();
        module.name = "wire".into();
        module.kind = module::Kind::MANUFACTURABLE.into();
        module.ports.push(Port {
            name: "x".into(),
            direction: port::Direction::INOUT.into(),
            ..Default::default()
        });
        module.body = Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["x".into()],
            ..Default::default()
        })));
        for (name, x) in [("p", -1000), ("q", 1000)] {
            m.pins.push(request_pin(
                name,
                shape("m1", "x", rect(x - 400, -400, x + 400, 400)),
            ));
        }
        let g = graph(&mut m);
        g.nodes = vec![
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            via("vp", "m1", "m2", Some("p"), None),
            via("vq", "m1", "m2", Some("q"), None),
        ];
        g.segments
            .push(segment("wire", "m2", "vp", "vq", RIGHT, 0, false));
        m.placed.get_or_insert_default();
        m.objects.get_or_insert_default();
        m
    }

    fn order(direction: Direction, items: &[&str]) -> graph::SpatialOrder {
        graph::SpatialOrder {
            direction: direction.into(),
            items: items.iter().map(|s| (*s).into()).collect(),
            ..Default::default()
        }
    }

    fn first_of(m: &lowering::Request) -> Result<Lowered, Stopped> {
        first(&request(m), &mut Vec::new())
    }

    fn drawn(m: &lowering::Request) -> lowering::Drawn {
        let Ok(Lowered::Drawn(found)) = first_of(m) else {
            panic!("a drawing: {:?}", first_of(m));
        };
        messages::drawn_message(&found)
    }

    fn refused(found: Result<Lowered, Stopped>, text: &str) {
        let Err(Stopped::Failed(f)) = found else {
            panic!("a refusal: {found:?}");
        };
        let encoded = messages::failure_message(&f).expect("encodable failure");
        let Some(lowering::__buffa::oneof::failure::Failure::Refused(r)) = encoded.failure else {
            panic!("a refusal: {f:?}");
        };
        assert_eq!(
            (r.kind.as_known(), r.text.as_str()),
            (Some(lowering::refused::Kind::REQUEST), text)
        );
    }

    fn box_of(d: &lowering::Drawn, owner: &str, layer: &str) -> (i64, i64, i64, i64) {
        let s = d
            .shapes
            .iter()
            .find(|s| s.owner == owner && s.shape.layer == layer)
            .expect("named shape");
        let r = &s.shape.rect;
        (r.x0, r.y0, r.x1, r.y1)
    }

    #[test]
    fn two_pins_and_one_via_draw_pads_and_a_run_from_the_rules() {
        let mut m = wire();
        graph(&mut m).nodes.pop();
        graph(&mut m).segments[0].end = "q".into();
        m.pins[1].shape.get_or_insert_default().layer = "m2".into();
        let d = drawn(&m);
        // via1 is 150 nm square at pitch 150+170=320. The
        // chosen two-cut axis gives a 470x150 or 150x470 cut bound.
        // m1 encloses by 55 on x, 85 on y; m2 by 85 on x, 55 on y.
        // The wire is 140 nm wide with 70 nm caps.
        let p = d.points.iter().find(|p| p.name == "vp").expect("vp");
        let q = d.points.iter().find(|p| p.name == "q").expect("q");
        let wire_box = box_of(&d, "wire", "m2");
        assert_eq!((wire_box.0, wire_box.2), (p.x - 70, q.x + 70));
        assert_eq!((wire_box.1, wire_box.3), (p.y - 70, p.y + 70));
        assert_eq!(p.y, q.y);
        for (name, x, y) in [("vp", p.x, p.y)] {
            let chosen = d
                .cuts_chosen
                .iter()
                .find(|c| c.via == name)
                .expect("chosen cut axis")
                .way
                .as_known()
                .expect("axis");
            assert!(matches!(
                chosen,
                lowering::cut_choice::Way::X | lowering::cut_choice::Way::Y
            ));
            let horizontal = chosen == lowering::cut_choice::Way::X;
            let (dx, dy) = if horizontal { (160, 0) } else { (0, 160) };
            let cuts: Vec<_> = d
                .shapes
                .iter()
                .filter(|s| s.owner == name && s.shape.layer == "via1")
                .map(|s| &*s.shape.rect)
                .collect();
            assert_eq!(cuts.len(), 2);
            for (cut, sign) in cuts.iter().zip([-1, 1]) {
                let (cx, cy) = (x + sign * dx, y + sign * dy);
                assert_eq!(**cut, rect(cx - 75, cy - 75, cx + 75, cy + 75));
            }
            // Every cut lies inside both landing pads by the descriptor's
            // minimum side enclosure, 55 nm on both landing metals.
            for (layer, enclosure) in [("m1", 55), ("m2", 55)] {
                let pad = box_of(&d, name, layer);
                let (cw, ch) = if horizontal { (470, 150) } else { (150, 470) };
                let (ex, ey) = if layer == "m1" { (55, 85) } else { (85, 55) };
                let (hx, hy) = (cw / 2 + ex, ch / 2 + ey);
                assert_eq!(pad, (x - hx, y - hy, x + hx, y + hy));
                for cut in &cuts {
                    assert!(pad.0 <= cut.x0 - enclosure && pad.1 <= cut.y0 - enclosure);
                    assert!(pad.2 >= cut.x1 + enclosure && pad.3 >= cut.y1 + enclosure);
                }
            }
        }
    }

    #[test]
    fn missing_access_landings_and_pins_and_reserved_names_are_request_failures() {
        for (name, pin_name, landing, wanted) in [
            (
                "acc",
                "p",
                "gone",
                "acc: access needs a native pin, via and vertical side",
            ),
            (
                "acc",
                "gone",
                "vp",
                "acc: access needs a native pin, via and vertical side",
            ),
            ("$acc", "p", "vp", "native accesses need unique names"),
        ] {
            let mut m = wire();
            graph(&mut m).accesses.push(graph::NativeAccess {
                name: name.into(),
                pin: pin_name.into(),
                landing: landing.into(),
                side: graph::native_access::Side::UP.into(),
                ..Default::default()
            });
            // An access needs both ends and an unreserved caller name.
            refused(first_of(&m), wanted);
        }
    }

    #[test]
    fn missing_order_items_empty_correspondences_and_lone_pins_are_refused() {
        let mut m = wire();
        graph(&mut m)
            .orders
            .push(order(Direction::LEFT_TO_RIGHT, &["gone", "wire"]));
        refused(first_of(&m), "orders[0]: unknown or empty object gone");
        let mut m = wire();
        graph(&mut m).correspondences.push(graph::Correspondence {
            name: "mirror".into(),
            transform: graph::correspondence::Transform::MIRROR_X.into(),
            about: buffa::MessageField::some(graph::Pair {
                first: "p".into(),
                second: "q".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        refused(
            first_of(&m),
            "mirror: correspondence needs pairs and a supported transform",
        );
        let mut m = wire();
        graph(&mut m).nodes.push(pin("lone", "p", NativeArea::OFF));
        refused(
            first_of(&m),
            "lone: terminal has no incident segment or via on its layer",
        );
    }

    #[test]
    fn existing_geometry_is_reserved_for_nodes_segments_and_objects_in_that_order() {
        let reserved = "the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise";
        for kind in ["node", "segment", "object"] {
            let mut m = wire();
            match kind {
                "node" => graph(&mut m)
                    .nodes
                    .push(junction("existing geometry", "m2", false)),
                "segment" => graph(&mut m).segments[0].name = "existing geometry".into(),
                _ => m
                    .objects
                    .get_or_insert_default()
                    .objects
                    .push(object("existing geometry", rect(0, 0, 10, 10))),
            }
            refused(
                first_of(&m),
                &format!("{kind} 'existing geometry': {reserved}"),
            );
        }
        let mut m = wire();
        graph(&mut m).segments[0].name = "existing geometry".into();
        m.objects
            .get_or_insert_default()
            .objects
            .push(object("existing geometry", rect(0, 0, 10, 10)));
        // Preamble reads graph items before objects, irrespective of names.
        refused(
            first_of(&m),
            &format!("segment 'existing geometry': {reserved}"),
        );
    }

    #[test]
    fn both_always_held_and_impossible_wide_orders_are_refused_before_dropping_them() {
        for items in [["A", "B"], ["B", "A"]] {
            let mut m = wire();
            m.objects.get_or_insert_default().objects.extend([
                object("A", rect(i64::MIN + 1000, 0, i64::MIN + 2000, 100)),
                object("B", rect(i64::MAX - 1999, 0, i64::MAX - 999, 100)),
            ]);
            graph(&mut m)
                .orders
                .push(order(Direction::LEFT_TO_RIGHT, &items));
            let (right, left) = if items[0] == "A" {
                (i128::from(i64::MIN) + 2000, i128::from(i64::MAX) - 1999)
            } else {
                (i128::from(i64::MAX) - 999, i128::from(i64::MIN) + 1000)
            };
            // This graph's largest footprint space is m2's 140 nm. Substitute both
            // pinned positions, then round the resulting difference UP.
            // Both signs pass i64, including the otherwise redundant order.
            let distance = (right + 140 - left + 4).div_euclid(5) * 5;
            refused(
                first_of(&m),
                &format!(
                    "orders[0]: {} left of {}: $zero - $zero >= {distance} nm, past the 64 bits in which the solve holds a difference",
                    items[0], items[1]
                ),
            );
        }
    }

    fn replay(m: &lowering::Request) -> lowering::Drawing {
        let mut m = m.clone();
        // Drawing requests carry native rows even when no row moves.
        m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default()
            .rows
            .push(placed::Row {
                name: "base".into(),
                envelope: buffa::MessageField::some(rect(-2000, -2000, 2000, -1000)),
                ..Default::default()
            });
        lowering::Drawing {
            native_rows: m.placed.native_rows.clone(),
            shapes: m.placed.shapes.clone(),
            decision: buffa::MessageField::some(lowering::Decision {
                clusters: buffa::MessageField::some(lowering::Clusters::default()),
                targets: ["vp", "vq"]
                    .into_iter()
                    .map(|via| lowering::Target {
                        via: via.into(),
                        cuts: vec!["via1".into()],
                        ..Default::default()
                    })
                    .collect(),
                discovery: buffa::MessageField::some(lowering::Discovery::default()),
                ..Default::default()
            }),
            first: buffa::MessageField::some(m),
            ..Default::default()
        }
    }

    fn drawing_of(m: &lowering::Drawing) -> Result<Lowered, Stopped> {
        super::drawing(
            &messages::drawing_of_message(m).expect("valid drawing request"),
            &mut Vec::new(),
        )
    }

    #[test]
    fn a_decisions_first_non_via_member_is_named() {
        for member in ["missing", "p", "wire"] {
            let mut m = replay(&wire());
            m.decision
                .get_or_insert_default()
                .choices
                .push(lowering::CutChoice {
                    name: "choice".into(),
                    members: vec![
                        lowering::Member {
                            via: member.into(),
                            ..Default::default()
                        },
                        lowering::Member {
                            via: "later".into(),
                            ..Default::default()
                        },
                    ],
                    options: vec![lowering::CutOption {
                        ways: vec![lowering::CutWay {
                            cut: "via1".into(),
                            way: lowering::cut_choice::Way::ONE_CUT.into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
            m.decision
                .get_or_insert_default()
                .chosen
                .push(lowering::Chosen {
                    choice: "choice".into(),
                    option: 2,
                    ..Default::default()
                });
            // Membership is by graph kind, not mere presence of the name.
            refused(
                drawing_of(&m),
                &format!(
                    "wire: the decision's choice 'choice' has member '{member}', which names no via of the graph"
                ),
            );
        }
    }

    #[test]
    fn duplicate_shared_empty_and_unmentioned_via_members_keep_the_drawing() {
        for kind in ["duplicate", "shared", "empty", "other"] {
            let mut m = replay(&wire());
            let member = |via: &str| lowering::Member {
                via: via.into(),
                cuts: vec!["via1".into()],
                ..Default::default()
            };
            let choice = |name: &str, members| lowering::CutChoice {
                name: name.into(),
                members,
                options: vec![lowering::CutOption {
                    ways: vec![lowering::CutWay {
                        cut: "via1".into(),
                        way: lowering::cut_choice::Way::ONE_CUT.into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            };
            let decision = m.decision.get_or_insert_default();
            decision.choices.push(choice(
                "one",
                match kind {
                    "duplicate" => vec![member("vp"), member("vp")],
                    "empty" => vec![],
                    "other" => vec![member("vq")],
                    _ => vec![member("vp")],
                },
            ));
            // every_way restores X,Y,ONE; option 2 pins one cut.
            decision.chosen.push(lowering::Chosen {
                choice: "one".into(),
                option: 2,
                ..Default::default()
            });
            if kind == "shared" {
                decision.choices.push(choice("two", vec![member("vp")]));
                decision.chosen.push(lowering::Chosen {
                    choice: "two".into(),
                    option: 2,
                    ..Default::default()
                });
            }
            let Ok(Lowered::Drawn(d)) = drawing_of(&m) else {
                panic!("legal {kind}: {:?}", drawing_of(&m));
            };
            // Duplicate membership is legal; empty/other membership cannot
            // erase either via. Each requested stack still draws one cut.
            let d = messages::drawn_message(&d);
            assert_eq!(
                d.shapes
                    .iter()
                    .filter(|s| s.shape.layer == "via1")
                    .map(|s| s.owner.as_str())
                    .collect::<Vec<_>>(),
                ["vp", "vq"]
            );
            // Each cut is the 150 nm square at its via's returned point;
            // preserving only its owner would miss a malformed rectangle.
            let points =
                ["vp", "vq"].map(|name| d.points.iter().find(|p| p.name == name).expect("via"));
            for p in &points {
                assert_eq!(
                    box_of(&d, &p.name, "via1"),
                    (p.x - 75, p.y - 75, p.x + 75, p.y + 75)
                );
            }
            assert_eq!(points[0].y, points[1].y);
            assert_eq!(
                box_of(&d, "wire", "m2"),
                (
                    points[0].x - 70,
                    points[0].y - 70,
                    points[1].x + 70,
                    points[0].y + 70
                )
            );
        }
    }

    #[test]
    fn exports_copy_the_selected_segment_or_native_pin_and_check_port_net_and_finish() {
        for run in [false, true] {
            let mut m = wire();
            // The 140 nm middle window fixes mid=(0,0), between the
            // disjoint end windows. Both collinear segments have positive
            // length, so exporting one and exporting the run differ.
            m.pins
                .push(request_pin("mid", shape("m2", "x", rect(-70, -70, 70, 70))));
            graph(&mut m).nodes.push(pin("mid", "mid", NativeArea::OFF));
            graph(&mut m).segments[0].end = "mid".into();
            graph(&mut m)
                .segments
                .push(segment("tail", "m2", "mid", "vq", RIGHT, 0, false));
            graph(&mut m).exports.push(graph::Export {
                net: "x".into(),
                segment: "wire".into(),
                run,
                ..Default::default()
            });
            let d = drawn(&m);
            let p = d.points.iter().find(|p| p.name == "vp").expect("vp");
            let q = d.points.iter().find(|p| p.name == "vq").expect("vq");
            // A wire's 70 nm caps extend beyond its endpoints; the run
            // goes from vp to vq, while the selected segment ends at mid.
            let selected = rect(p.x - 70, -70, 70, 70);
            let whole = rect(p.x - 70, -70, q.x + 70, 70);
            assert_eq!(
                d.runs,
                [lowering::Run {
                    name: "wire".into(),
                    segments: vec!["wire".into(), "tail".into()],
                    ..Default::default()
                }]
            );
            assert_eq!(
                d.pins
                    .iter()
                    .map(|p| (
                        p.net.as_str(),
                        p.shape.layer.as_str(),
                        p.shape.net.as_str(),
                        &*p.shape.rect
                    ))
                    .collect::<Vec<_>>(),
                [("x", "m2", "x", if run { &whole } else { &selected })]
            );
        }
        let mut m = wire();
        graph(&mut m).exports.push(graph::Export {
            net: "absent".into(),
            segment: "wire".into(),
            ..Default::default()
        });
        refused(
            first_of(&m),
            "export Export(net='absent', segment='wire', run=False): needs a selected segment or pin and module port",
        );
        let mut m = wire();
        m.circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .ports[0]
            .name = "other".into();
        graph(&mut m).exports.push(graph::Export {
            net: "other".into(),
            segment: "wire".into(),
            ..Default::default()
        });
        refused(
            first_of(&m),
            "export Export(net='other', segment='wire', run=False): wire is on x",
        );
        let mut m = wire();
        // Dropping an export removes only its port, not the conductor.
        graph(&mut m).exports.push(graph::Export {
            net: "x".into(),
            segment: "wire".into(),
            ..Default::default()
        });
        let exported = drawn(&m);
        graph(&mut m).exports.clear();
        let dropped = drawn(&m);
        assert!(dropped.pins.is_empty());
        assert_eq!(dropped.shapes, exported.shapes);
        let conductor = box_of(&dropped, "wire", "m2");
        assert_eq!(conductor.3 - conductor.1, 140);
        m.placed.get_or_insert_default().frozen = true;
        let Err(Stopped::Failed(f)) = first_of(&m) else {
            panic!("drawing in a finished cell is refused");
        };
        assert_eq!(
            *f,
            Failure::Invalid {
                kind: InvalidKind::CellError,
                text: "wire is finished and can't change".into()
            }
        );
        for frozen in [false, true] {
            let mut m = wire();
            graph(&mut m).nodes.truncate(1);
            graph(&mut m).segments.clear();
            graph(&mut m).exports.push(graph::Export {
                net: "x".into(),
                segment: "p".into(),
                ..Default::default()
            });
            m.placed.get_or_insert_default().frozen = frozen;
            if frozen {
                let Err(Stopped::Failed(f)) = first_of(&m) else {
                    panic!("finished cell refuses a new port");
                };
                assert_eq!(
                    *f,
                    Failure::Invalid {
                        kind: InvalidKind::CellError,
                        text: "wire is finished and can't change".into()
                    }
                );
            } else {
                let d = drawn(&m);
                // Native export is precisely its supplied window, no wire.
                assert_eq!(
                    d.pins,
                    [lowering::NetShape {
                        net: "x".into(),
                        shape: m.pins[0].shape.clone(),
                        ..Default::default()
                    }]
                );
                assert!(d.shapes.is_empty());
                graph(&mut m).exports[0].run = true;
                refused(
                    first_of(&m),
                    "export Export(net='x', segment='p', run=True): a run's export names one of its segments",
                );
            }
        }
    }

    #[test]
    fn negative_grid_terminates_with_a_tech_error_within_twenty_seconds() {
        let mut m = wire();
        m.rules.get_or_insert_default().grid_nm = -5;
        let (sent, answered) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sent.send(first_of(&m));
        });
        // A backstop for the formerly unbounded least-length loop on a
        // wire. This is not a time policy on the metric solver.
        let found = answered
            .recv_timeout(std::time::Duration::from_secs(20))
            .expect("negative-grid refusal within 20 s");
        let Err(Stopped::Failed(f)) = found else {
            panic!("rules refuse the grid");
        };
        assert_eq!(
            *f,
            Failure::Invalid {
                kind: InvalidKind::TechError,
                text: "sky130A's descriptor gives a grid of -5 nm, which isn't positive".into()
            }
        );
    }
    #[test]
    fn four_boundary_wires_end_at_the_cell_edges_with_their_half_width_inside() {
        use circuit_rust_proto::ledare::port::Edge;
        use graph::{boundary::Side, segment::Direction as Along};
        for (side, along, edge, bounds, point) in [
            (
                Side::RIGHT,
                Along::RIGHT,
                Edge::RIGHT,
                (-70, -70, 1300, 70),
                (1230, 0),
            ),
            (
                Side::LEFT,
                Along::LEFT,
                Edge::LEFT,
                (-1100, -70, 70, 70),
                (-1030, 0),
            ),
            (
                Side::TOP,
                Along::UP,
                Edge::TOP,
                (-70, -70, 70, 1900),
                (0, 1830),
            ),
            (
                Side::BOTTOM,
                Along::DOWN,
                Edge::BOTTOM,
                (-70, -1700, 70, 70),
                (0, -1630),
            ),
        ] {
            let mut m = wire();
            m.pins.truncate(1);
            m.pins[0].shape = buffa::MessageField::some(shape("m1", "x", rect(-70, -70, 70, 70)));
            let g = graph(&mut m);
            g.nodes.truncate(1);
            g.nodes.push(boundary("edge", "m1", side));
            g.segments = vec![segment("wire", "m1", "p", "edge", along, 0, false)];
            g.exports.push(graph::Export {
                net: "x".into(),
                segment: "wire".into(),
                ..Default::default()
            });
            m.placed.get_or_insert_default().extent =
                buffa::MessageField::some(rect(-1100, -1700, 1300, 1900));
            let d = drawn(&m);
            let r = box_of(&d, "wire", "m1");
            let endpoint = d
                .points
                .iter()
                .find(|p| p.name == "edge")
                .expect("boundary point");
            // The unequal cell bounds exceed minimum area in each
            // direction. Each endpoint is 70 nm inside its own edge;
            // the 140 nm pin window fixes the other endpoint at (0,0).
            // Distinct x/y bounds expose using the other axis's edge.
            assert_eq!(r, bounds);
            assert_eq!((endpoint.x, endpoint.y), point);
            let wire = &d
                .shapes
                .iter()
                .find(|s| s.owner == "wire")
                .expect("wire")
                .shape;
            assert_eq!((wire.layer.as_str(), wire.net.as_str()), ("m1", "x"));
            assert_eq!(
                d.to_edges,
                [lowering::ToEdge {
                    segment: "wire".into(),
                    side: edge.into(),
                    shape: wire.clone(),
                    ..Default::default()
                }]
            );
            assert_eq!(
                d.meeting,
                [lowering::Meeting {
                    side: edge.into(),
                    shape: wire.clone(),
                    ..Default::default()
                }]
            );
        }
    }

    #[test]
    fn an_own_completed_order_replays_once_and_a_stated_order_is_reported_once() {
        let mut m = replay(&wire());
        let row_box = rect(-2000, -1000, 2000, -200);
        m.native_rows.get_or_insert_default().rows[0].envelope =
            buffa::MessageField::some(row_box.clone());
        m.first
            .get_or_insert_default()
            .placed
            .get_or_insert_default()
            .native_rows = m.native_rows.clone();
        let mut row = object("block", row_box);
        row.row = "base".into();
        row.role = placed::object::Role::BOUND.into();
        m.first
            .get_or_insert_default()
            .objects
            .get_or_insert_default()
            .objects
            .push(row);
        let mut own = order(Direction::BOTTOM_TO_TOP, &["block", "wire"]);
        own.own = true;
        own.name = "completed: block below wire".into();
        own.layers = vec!["m2".into()];
        m.decision.get_or_insert_default().orders.push(own.clone());
        let Ok(Lowered::Drawn(d)) = drawing_of(&m) else {
            panic!("completed order replay: {:?}", drawing_of(&m));
        };
        let d = messages::drawn_message(&d);
        assert_eq!(d.orders, [own]);
        // The native row ends at -200. Its layerless bound asks the
        // graph's largest space (140), then the track's half width (70):
        // track.y >= -200+140+70=10. Lowest coordinates attain it.
        assert_eq!(box_of(&d, "wire", "m2").1, -200 + 140);
        assert_eq!(
            d.points
                .iter()
                .find(|p| p.name == "vp")
                .expect("track start")
                .y,
            10
        );
        let mut m = wire();
        m.objects
            .get_or_insert_default()
            .objects
            .push(object("block", rect(-2000, -1000, 2000, -200)));
        m.stated.push(statements_rust_proto::ledare::Statement {
            kind: Some(statements_rust_proto::ledare::statement::Kind::Ordered(
                Box::new(statements_rust_proto::ledare::Ordered {
                    first: "block".into(),
                    second: "wire".into(),
                    relation: statements_rust_proto::ledare::ordered::Relation::BELOW.into(),
                    ..Default::default()
                }),
            )),
            ..Default::default()
        });
        let d = drawn(&m);
        assert_eq!(d.orders_found, m.stated);
        assert_eq!(d.orders_chosen, d.orders_found);
        // The pins alone permit wire.bottom=-310 (one cut's m1 pad
        // reaches 160 nm in y, then the wire reaches another 70).
        // block.top=-200 instead requires wire.bottom >= -200+140=-60.
        // This is stronger than the pin bound; unlike the own order above,
        // a stated order also separates the endpoint pads and may put the
        // wire higher still.
        assert!(box_of(&d, "wire", "m2").1 >= -200 + 140);
    }

    #[test]
    fn a_failed_single_cut_pass_returns_its_conflict_and_empty_carried_orders_and_crossings() {
        let mut m = wire();
        // Make the two pin bounds unequal: replaying one twice must not
        // give the returned conflict's other bound.
        let q = m.pins[1]
            .shape
            .get_or_insert_default()
            .rect
            .get_or_insert_default();
        q.x0 += 300;
        q.x1 += 300;
        // Its pin windows force vp.x < vq.x; the opposite order
        // requires vp.x >= vq.x plus both pads and their spacing.
        graph(&mut m)
            .orders
            .push(order(Direction::LEFT_TO_RIGHT, &["vq", "vp"]));
        let Err(Stopped::Failed(f)) = first_of(&m) else {
            panic!("positive cycle");
        };
        let encoded = messages::failure_message(&f).expect("failure message");
        let Some(lowering::__buffa::oneof::failure::Failure::Conflict(c)) = encoded.failure else {
            panic!("conflict: {f:?}");
        };
        // One-cut m1 pads reach 75+55=130 nm in x, so the pin windows
        // give q.x >= 900+130=1030 and p.x <= -600-130=-730.
        // The attachments equate vq=q and vp=p. The reversed order's
        // m2 pads reach 75+85=160, hence vp.x-vq.x >= 2*160+140=460.
        // These five rows add to 0 >= 1030+460+730=2220 nm. Check their
        // actual terms and bounds: any nonempty conflict is insufficient.
        assert_eq!(c.conflict.grid, 5);
        assert_eq!(
            c.conflict
                .rows
                .iter()
                .map(|r| (
                    r.terms
                        .iter()
                        .map(|t| (t.variable.as_str(), t.coefficient))
                        .collect::<Vec<_>>(),
                    r.lower,
                    r.upper
                ))
                .collect::<Vec<_>>(),
            [
                (vec![("q.x", 1)], 1030 / 5, None),
                (vec![("vq.x", 1), ("q.x", -1)], 0, Some(0)),
                (vec![("vp.x", 1), ("vq.x", -1)], 460 / 5, None),
                (vec![("p.x", 1), ("vp.x", -1)], 0, Some(0)),
                (vec![("p.x", -1)], 730 / 5, None),
            ]
        );
        assert!(c.orders.is_empty());
        assert!(
            c.crossings
                .as_option()
                .expect("computed crossings, rather than unset")
                .crossings
                .is_empty()
        );
    }

    #[test]
    fn a_missing_width_precedes_a_later_empty_pad_for_first_and_needed_room() {
        for missing_width in [false, true] {
            let mut m = wire();
            graph(&mut m).nodes.truncate(3);
            graph(&mut m).segments.clear();
            if let Some(graph::node::Kind::Via(v)) = &mut graph(&mut m).nodes[2].kind {
                v.top = "m3".into();
            }
            let layout = m
                .rules
                .get_or_insert_default()
                .layout
                .get_or_insert_default();
            for r in &mut layout.rules {
                if r.layer == "m3" && r.other == "via2" {
                    r.enclosure_nm = Some(-100);
                    r.end_enclosure_nm = Some(-100);
                }
            }
            if missing_width {
                layout
                    .layers
                    .iter_mut()
                    .find(|l| l.name == "m2")
                    .expect("m2")
                    .min_width_nm = 0;
            }
            let first = first_of(&m);
            let needed = needed_room(&request(&m), &mut Vec::new());
            // Via1's m2 pad reads its width before via2's m3 pad is
            // checked. The latter has 200+2*(-100)=0 nm on a side.
            if missing_width {
                for result in [first, needed] {
                    let Err(Stopped::Failed(f)) = result else {
                        panic!("rules error");
                    };
                    assert_eq!(
                        *f,
                        Failure::Invalid {
                            kind: InvalidKind::TechError,
                            text: "sky130A's layout rules don't give the m2 width".into()
                        }
                    );
                }
            } else {
                refused(
                    first,
                    "vp: its m3 pad around its via2 cuts, enclosing them by -100 nm on their sides and -100 nm on their ends, empty",
                );
                assert!(matches!(needed, Ok(Lowered::NoRoom)));
            }
        }
    }

    #[test]
    fn reversing_overflowing_vias_names_the_first_pad_that_cannot_be_drawn() {
        for reverse in [false, true] {
            let mut m = wire();
            let x = (i64::MAX / 5) * 5 - 75;
            for (p, y) in m.pins.iter_mut().zip([0, 1000]) {
                p.shape = buffa::MessageField::some(shape(
                    "m1",
                    "x",
                    rect(x - 75, y - 75, x + 75, y + 75),
                ));
            }
            let layout = m
                .rules
                .get_or_insert_default()
                .layout
                .get_or_insert_default();
            for r in &mut layout.rules {
                if r.other == "via1" && (r.layer == "m1" || r.layer == "m2") {
                    let e = if r.layer == "m1" { 0 } else { 85 };
                    r.enclosure_nm = Some(e);
                    r.end_enclosure_nm = Some(e);
                }
            }
            graph(&mut m).segments[0].direction = UP.into();
            if reverse {
                graph(&mut m).nodes.swap(2, 3);
            }
            // A 150 nm window fixes each via's centre. m2 encloses
            // its cut by 85, so its right edge is x+75+85, beyond i64.
            let edge = i128::from(x) + 75 + 85;
            let via = if reverse { "vq" } else { "vp" };
            refused(
                first_of(&m),
                &format!(
                    "m2 (x) of {via}: its right edge at {edge} nm, past the 64 bits in which a shape holds its rectangle"
                ),
            );
        }
    }
    #[test]
    fn discovery_reports_candidates_in_found_order_and_preserves_dotted_net_identity() {
        let mut m = wire();
        // Graph order vq,vp opposes lexical order vp,vq, so sorting the
        // returned groups cannot accidentally preserve the expectation.
        graph(&mut m).nodes.swap(2, 3);
        // A legal witness uses y=-310: the wire's upper edge is -240,
        // 140 nm below the obstacle. A two-cut X pad reaches 160 nm in
        // y on m1, so these windows contain it at that height.
        for p in &mut m.pins {
            p.shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default()
                .y0 = -600;
            p.shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default()
                .y1 = 600;
        }
        let obstacle = shape("m2", "other.net", rect(-100, -100, 100, 100));
        m.placed
            .get_or_insert_default()
            .shapes
            .push(obstacle.clone());
        let mut holder = object("metal.other.net", rect(-100, -100, 100, 100));
        holder.net = "other.net".into();
        holder.layers = vec!["m2".into()];
        m.objects.get_or_insert_default().objects.push(holder);
        let d = drawn(&m);
        let discovery = d.discovery.as_option().expect("discovery");
        // Unrelated vias at opposite pins make separate groups, in graph
        // order. The obstacle lies between the wire's x-constrained ends,
        // so only below/above can satisfy the final solve.
        assert_eq!(
            discovery
                .groups
                .iter()
                .map(|g| g.vias.clone())
                .collect::<Vec<_>>(),
            [vec!["vq"], vec!["vp"]]
        );
        assert_eq!(discovery.passes.len(), 2);
        for found in &discovery.passes {
            let candidates = found.candidates.as_option().expect("completion ran");
            assert!(candidates.forced.is_empty());
            assert_eq!(candidates.pairs.len(), 1);
            let relations = &candidates.pairs[0].relations;
            // The rule offers all four relations before the solve bars
            // the horizontal ones. Earlier graph item wire goes above
            // the holder first, then below, left and right.
            assert_eq!(
                relations
                    .iter()
                    .map(|r| (
                        r.direction.as_known(),
                        r.items.clone(),
                        r.layers.clone(),
                        r.own
                    ))
                    .collect::<Vec<_>>(),
                [
                    (
                        Some(Direction::BOTTOM_TO_TOP),
                        vec!["metal.other.net".into(), "wire".into()],
                        vec!["m2".into()],
                        true
                    ),
                    (
                        Some(Direction::BOTTOM_TO_TOP),
                        vec!["wire".into(), "metal.other.net".into()],
                        vec!["m2".into()],
                        true
                    ),
                    (
                        Some(Direction::LEFT_TO_RIGHT),
                        vec!["wire".into(), "metal.other.net".into()],
                        vec!["m2".into()],
                        true
                    ),
                    (
                        Some(Direction::LEFT_TO_RIGHT),
                        vec!["metal.other.net".into(), "wire".into()],
                        vec!["m2".into()],
                        true
                    )
                ]
            );
        }
        assert!(discovery.passes[0].clusters.as_option().is_none());
        assert!(discovery.passes[1].clusters.as_option().is_some());
        // There are no arrays under these rules, hence an explicit empty
        // selection. A dotted net remains whole in the returned order.
        assert!(discovery.passes[1].clusters.pairs.is_empty());
        // Both vertical separations have the same wire length; graph
        // order prefers wire above holder, so its bottom is at least
        // holder.top+140. Check the whole relation, not just one member.
        assert_eq!(
            d.orders
                .iter()
                .map(|o| (
                    o.direction.as_known(),
                    o.items.clone(),
                    o.layers.clone(),
                    o.own
                ))
                .collect::<Vec<_>>(),
            [(
                Some(Direction::BOTTOM_TO_TOP),
                vec!["metal.other.net".into(), "wire".into()],
                vec!["m2".into()],
                true
            )]
        );
        let r = box_of(&d, "wire", "m2");
        assert!(r.1 >= 100 + 140);
        // Without a completed order the proof's public failure must
        // carry the entire dotted net, as well as the holder's name.
        let bare = replay(&m);
        let Err(Stopped::Failed(f)) = drawing_of(&bare) else {
            panic!("missing order lacks a proof");
        };
        let Failure::Unproven(f) = *f else {
            panic!("unproven separation");
        };
        let failures::Lacking::Unseparated(pair) = f.lacking else {
            panic!("unseparated pair");
        };
        assert_eq!(
            (
                pair.first.as_str(),
                pair.first_net.as_str(),
                pair.second.as_str(),
                pair.second_net.as_str()
            ),
            ("wire", "x", "metal.other.net", "other.net")
        );
        let mut replay = replay(&m);
        replay.decision.get_or_insert_default().orders = d.orders.clone();
        replay.decision.get_or_insert_default().discovery = d.discovery.clone();
        let Ok(Lowered::Drawn(again)) = drawing_of(&replay) else {
            panic!("discovery replay");
        };
        assert_eq!(messages::drawn_message(&again).discovery, d.discovery);
    }
}
