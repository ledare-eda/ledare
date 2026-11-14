//! The passes' entries as far as the port goes, each answer the Python's
//! from a scratch run of the same request (scratch/reading/probe.py's
//! `passes_cases`), its discovery made to stop it where it begins, after
//! the assembly: a first request, the room of its failure and the room
//! that it needs, of the reading's request (`request_testing::rich`) without
//! its order, and of each of its edits that the preamble, the reading or
//! the assembly refuses, or that gives no room, alone and two at once;
//! each failure the Python's, its words and its message's bytes, the first
//! that it meets, each that gets past the assembly "not yet", and the
//! events that its trace holds by then, the `assembled` event of those
//! that reach it, by their bytes' digest.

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

fn cases() -> Vec<(&'static str, Vec<Edit>)> {
    vec![
        ("base", vec![base]),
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
        "1 6aac0660881ccfe911643f1f40d690bab3e6515f016b9104b3122791c1b6dd78",
    ),
    (
        "base",
        "room_of",
        "not yet",
        "",
        "1 6aac0660881ccfe911643f1f40d690bab3e6515f016b9104b3122791c1b6dd78",
    ),
    (
        "base",
        "needed_room",
        "not yet",
        "",
        "1 6aac0660881ccfe911643f1f40d690bab3e6515f016b9104b3122791c1b6dd78",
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
        "1 6aac0660881ccfe911643f1f40d690bab3e6515f016b9104b3122791c1b6dd78",
    ),
    (
        "stale object",
        "needed_room",
        "not yet",
        "",
        "1 6aac0660881ccfe911643f1f40d690bab3e6515f016b9104b3122791c1b6dd78",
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
        "1 8a235dd080890edded3c73b0e151ab9b14b161eb0c6b88c8e7cbcc0f23563244",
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
        "1 6aac0660881ccfe911643f1f40d690bab3e6515f016b9104b3122791c1b6dd78",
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
        "1 addcca4a02ff4899eb2672741c90cb4eb88e5233b1465ded228bfa725b328309",
    ),
    ("no rows", "room_of", "no_room", "", ""),
    (
        "no rows",
        "needed_room",
        "not yet",
        "",
        "1 addcca4a02ff4899eb2672741c90cb4eb88e5233b1465ded228bfa725b328309",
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
fn each_entry_is_the_pythons_as_far_as_its_reading() {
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
