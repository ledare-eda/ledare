//! The first request's, the drawing request's, the native rows', the room's
//! request's, the room's, the drawing's result's and the failure's decoding,
//! held to the Python's on the same messages (message_cases.proto):
//! testdata/drawing.txtpb's drawing request, its first request alone and
//! whole, testdata/rows.txtpb's rows, and room_request.txtpb's, room.txtpb's,
//! drawn.txtpb's and failure.txtpb's messages, as written and as each edit of
//! message_edits.py leaves them, each refused in the words of the Python's
//! refusal, or taken where it takes it, and then giving what it gives,
//! described as message_cases.py describes it. It goes with the Python
//! decoders at the swap (proposals/lowering_in_rust.md, step 10);
//! messages_tests.rs, the decoders' own cases, stays.

use std::fmt::Display;

use buffa::Message;
use lowered_rows::{Contact, Kind, Role};
use message_cases_rust_proto::ledare::lowering::MessageCases;
use placed::{Apart, Reach};
use results::BoundSide;
use sha2::{Digest, Sha256};

use super::*;

/// message_cases.binpb, which message_cases.py writes in the build.
fn cases() -> MessageCases {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("MESSAGE_CASES").expect("an rlocation path");
    let file = runfiles.rlocation(&path).expect("the cases");
    let bytes = std::fs::read(file).expect("the cases' bytes");
    MessageCases::decode_from_slice(&bytes).expect("the cases decode")
}

/// What the Rust's decoding says of a message, as its case records the
/// Python's: its refusal, or "" and what it gives, described.
fn outcome<T>(
    decoded: Result<T, String>,
    describe: impl Fn(&T) -> Vec<String>,
) -> (String, String) {
    match decoded {
        Err(refused) => (refused, String::new()),
        Ok(value) => (
            String::new(),
            describe(&value)
                .iter()
                .map(|line| format!("{line}\n"))
                .collect(),
        ),
    }
}

/// Each case whose Rust outcome isn't the Python's, by its index and name.
fn wrong(
    found: (String, String),
    python: (&String, &String),
    i: usize,
    name: &str,
) -> Option<String> {
    (found != (python.0.clone(), python.1.clone()))
        .then(|| format!("{i}, {name}:\n  Python: {python:?}\n  Rust:   {found:?}"))
}

#[test]
fn each_first_request_is_decoded_as_the_python_decodes_it() {
    let cases = cases();
    let wrong: Vec<String> = cases
        .drawings
        .iter()
        .enumerate()
        .filter_map(|(i, case)| {
            let found = outcome(request_of_message(&case.drawing.first), describe_request);
            wrong(
                found,
                (&case.request_refused, &case.request_described),
                i,
                &case.name,
            )
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn each_drawing_request_is_decoded_as_the_python_decodes_it() {
    let cases = cases();
    let wrong: Vec<String> = cases
        .drawings
        .iter()
        .enumerate()
        .filter_map(|(i, case)| {
            let found = outcome(drawing_of_message(&case.drawing), describe_drawing);
            wrong(found, (&case.refused, &case.described), i, &case.name)
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn each_rows_message_is_decoded_as_the_python_decodes_it() {
    let cases = cases();
    let wrong: Vec<String> = cases
        .rows
        .iter()
        .enumerate()
        .filter_map(|(i, case)| {
            let found = outcome(rows_messages::rows_of_message(&case.rows), describe_rows);
            wrong(found, (&case.refused, &case.described), i, &case.name)
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn each_room_request_room_and_drawn_is_decoded_as_the_python_decodes_it() {
    let cases = cases();
    let mut found: Vec<String> = Vec::new();
    for (i, c) in cases.room_requests.iter().enumerate() {
        let got = outcome(
            room_request_of_message(&c.room_request),
            describe_room_request,
        );
        found.extend(wrong(got, (&c.refused, &c.described), i, &c.name));
    }
    for (i, c) in cases.rooms.iter().enumerate() {
        let got = outcome(room_of_message(&c.room), describe_room);
        found.extend(wrong(got, (&c.refused, &c.described), i, &c.name));
    }
    for (i, c) in cases.drawns.iter().enumerate() {
        let got = outcome(drawn_of_message(&c.drawn), describe_drawn);
        found.extend(wrong(got, (&c.refused, &c.described), i, &c.name));
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
    // That the tables reached the cases, refused and taken.
    let refused = |r: &[&String]| r.iter().filter(|r| !r.is_empty()).count();
    let requests: Vec<&String> = cases.room_requests.iter().map(|c| &c.refused).collect();
    let rooms: Vec<&String> = cases.rooms.iter().map(|c| &c.refused).collect();
    let drawns: Vec<&String> = cases.drawns.iter().map(|c| &c.refused).collect();
    assert!(refused(&requests) >= 20 && requests.len() - refused(&requests) >= 5);
    assert!(refused(&rooms) >= 2 && rooms.len() - refused(&rooms) >= 5);
    assert!(refused(&drawns) >= 25 && drawns.len() - refused(&drawns) >= 3);
}

#[test]
fn each_failure_is_decoded_as_the_python_decodes_it() {
    let cases = cases();
    let found: Vec<String> = cases
        .failures
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let got = outcome(error_of_message(&c.failure), describe_failure);
            wrong(got, (&c.refused, &c.described), i, &c.name)
        })
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
    // That the tables reached the cases, refused and taken, and every kind
    // of failure among those taken.
    let refused = cases
        .failures
        .iter()
        .filter(|c| !c.refused.is_empty())
        .count();
    assert!(refused >= 40, "{refused} refused");
    assert!(cases.failures.len() - refused >= 40);
    for class in [
        "ConstraintError",
        "Unanchored",
        "BoxDependent",
        "Unproven",
        "WorkLimit",
        "OutOfBudget",
        "LayoutError",
        "UnspecifiedGeometry",
        "Fault",
        "CellError",
        "TechError",
    ] {
        let line = format!("class {class}\n");
        assert!(
            cases
                .failures
                .iter()
                .any(|c| c.described.starts_with(&line)),
            "{class}"
        );
    }
}

/// Where `encoded`, the Python's bytes of a value that its decoding takes,
/// isn't what the Rust's encoding gives of the value that its decoding
/// gives: by the case's index and name, and the first byte that differs.
fn encoded_wrong(rust: Option<Vec<u8>>, python: &[u8], i: usize, name: &str) -> Option<String> {
    let rust = rust.unwrap_or_default();
    (rust != python).then(|| {
        let at = rust.iter().zip(python).take_while(|(a, b)| a == b).count();
        format!(
            "{i}, {name}: {} bytes, the Python's {}, differing from byte {at}",
            rust.len(),
            python.len()
        )
    })
}

#[test]
fn each_value_taken_is_encoded_as_the_python_encodes_it() {
    let cases = cases();
    let mut found: Vec<String> = Vec::new();
    let mut taken = 0;
    for (i, c) in cases.drawings.iter().enumerate() {
        let rust = decision_of_message(&c.drawing.decision)
            .ok()
            .map(|d| decision_message(&d).encode_to_vec());
        taken += usize::from(rust.is_some());
        found.extend(encoded_wrong(rust, &c.decision_encoded, i, &c.name));
    }
    for (i, c) in cases.room_requests.iter().enumerate() {
        let rust = room_request_of_message(&c.room_request).ok().map(|r| {
            conflict_message(&r.conflict)
                .expect("a decoded conflict's factors")
                .encode_to_vec()
        });
        taken += usize::from(rust.is_some());
        found.extend(encoded_wrong(rust, &c.conflict_encoded, i, &c.name));
    }
    for (i, c) in cases.rooms.iter().enumerate() {
        let rust = room_of_message(&c.room).ok().map(|r| {
            room_message(&r)
                .expect("a decoded room's factors")
                .encode_to_vec()
        });
        taken += usize::from(rust.is_some());
        found.extend(encoded_wrong(rust, &c.encoded, i, &c.name));
    }
    for (i, c) in cases.drawns.iter().enumerate() {
        let rust = drawn_of_message(&c.drawn)
            .ok()
            .map(|d| drawn_message(&d).encode_to_vec());
        taken += usize::from(rust.is_some());
        found.extend(encoded_wrong(rust, &c.encoded, i, &c.name));
    }
    for (i, c) in cases.failures.iter().enumerate() {
        let rust = error_of_message(&c.failure).ok().map(|f| {
            failure_message(&f)
                .expect("a decoded failure's factors")
                .encode_to_vec()
        });
        taken += usize::from(rust.is_some());
        found.extend(encoded_wrong(rust, &c.encoded, i, &c.name));
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
    // That the cases reached the encoders: every one that the decoding
    // takes, each written again.
    assert!(taken >= 100, "{taken} taken");
}

#[test]
fn a_decision_alone_is_decoded_as_in_its_drawing_request() {
    // decision_of_message names its fields after "decision", as the
    // drawing's decoding names them after "drawing.decision".
    let cases = cases();
    for case in &cases.drawings {
        let alone = decision_of_message(&case.drawing.decision);
        let whole = decision_of(&case.drawing.decision, "drawing.decision");
        assert_eq!(
            alone
                .as_ref()
                .map(describe_decision)
                .map_err(|e| e.replacen("decision", "drawing.decision", 1)),
            whole.as_ref().map(describe_decision).map_err(String::clone),
            "{}",
            case.name
        );
    }
}

#[test]
fn the_cases_hold_refusals_and_what_is_taken() {
    // That the table reached the cases: its refusals of the first request,
    // of the drawing request and of the rows, what each takes, and each
    // taken one described.
    let cases = cases();
    let refused = |c: &[(&String, &String)]| c.iter().filter(|(r, _)| !r.is_empty()).count();
    let requests: Vec<(&String, &String)> = cases
        .drawings
        .iter()
        .map(|c| (&c.request_refused, &c.request_described))
        .collect();
    let drawings: Vec<(&String, &String)> = cases
        .drawings
        .iter()
        .map(|c| (&c.refused, &c.described))
        .collect();
    let rows: Vec<(&String, &String)> = cases
        .rows
        .iter()
        .map(|c| (&c.refused, &c.described))
        .collect();
    assert!(refused(&requests) >= 60, "{} refused", refused(&requests));
    assert!(refused(&drawings) >= 100, "{} refused", refused(&drawings));
    assert!(drawings.len() - refused(&drawings) >= 15);
    assert!(refused(&rows) >= 30, "{} refused", refused(&rows));
    assert_eq!(cases.drawings[0].name, "as written");
    assert!(
        cases.drawings[0]
            .request_described
            .contains("placed.native_rows.row 'upper'")
    );
    assert!(
        cases.drawings[0]
            .described
            .contains("decision.clusters.pair 'via1' ['u', 'v']")
    );
    assert_eq!(cases.rows[0].name, "as written");
    assert!(cases.rows[0].described.contains("align ('upper', 'cc')"));
    for (refused, described) in requests.iter().chain(&drawings).chain(&rows) {
        assert_eq!(refused.is_empty(), !described.is_empty());
    }
}

fn digest(message: &impl Message) -> String {
    Sha256::digest(message.encode_to_vec())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn truth(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

fn rect(r: &Rect) -> String {
    format!("Rect(x0={}, y0={}, x1={}, y1={})", r.x0, r.y0, r.x1, r.y1)
}

/// A tuple as Python's repr writes it, of its items' reprs.
fn tuple<T>(items: &[T], each: impl Fn(&T) -> String) -> String {
    match items {
        [one] => format!("({},)", each(one)),
        _ => format!(
            "({})",
            items.iter().map(each).collect::<Vec<String>>().join(", ")
        ),
    }
}

fn strs(items: &[String]) -> String {
    tuple(items, |s| repr(s))
}

fn shown<T: Display>(items: &[T]) -> String {
    tuple(items, |item| item.to_string())
}

fn describe_request(r: &Request) -> Vec<String> {
    let (circuit, placed) = (&r.circuit, &r.placed);
    let mut lines = vec![
        format!("rules {}", digest(&r.rules)),
        format!("circuit.name {}", repr(&circuit.name)),
        format!("circuit.module {}", digest(&circuit.module)),
    ];
    for (port, edge) in circuit.edges.iter() {
        lines.push(format!("circuit.edge {} {}", repr(port), repr(edge.name())));
    }
    for s in &r.stated {
        lines.push(format!("stated {s}"));
    }
    for s in &placed.shapes {
        lines.push(format!("placed.shape {}", shape_repr(s)));
    }
    lines.push(format!(
        "placed.extent {}",
        placed.extent.as_ref().map_or("None".to_string(), rect)
    ));
    let mut abutting: Vec<&str> = placed.abutting.iter().map(|e| e.name()).collect();
    abutting.sort();
    for edge in abutting {
        lines.push(format!("placed.abutting {}", repr(edge)));
    }
    for (port, at) in placed.pin_positions.iter() {
        lines.push(format!("placed.pin_position {} {at}", repr(port)));
    }
    let mut matched: Vec<String> = placed
        .matched_terminals
        .iter()
        .map(|s| format!("placed.matched_terminal {}", shape_repr(s)))
        .collect();
    matched.sort();
    lines.extend(matched);
    lines.push(format!("placed.frozen {}", truth(placed.frozen)));
    match &placed.native_rows {
        None => lines.push("placed.native_rows None".to_string()),
        Some(rows) => lines.extend(
            describe_rows(rows)
                .into_iter()
                .map(|line| format!("placed.native_rows.{line}")),
        ),
    }
    lines.push(format!("graph {}", digest(&r.graph)));
    for (name, s) in r.pins.iter() {
        lines.push(format!("pin {} {}", repr(name), shape_repr(s)));
    }
    match &r.objects {
        None => lines.push("objects None".to_string()),
        Some(objects) => {
            for (name, o) in objects.iter() {
                lines.push(format!("object {} {}", repr(name), object(o)));
            }
        }
    }
    lines.push(format!("widen {}", truth(r.widen)));
    lines.push(format!("completion {}", repr(r.completion.name())));
    lines
}

fn describe_drawing(d: &Drawing) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    lines.extend(
        describe_request(&d.first)
            .into_iter()
            .map(|l| format!("first.{l}")),
    );
    lines.extend(
        describe_decision(&d.decision)
            .into_iter()
            .map(|l| format!("decision.{l}")),
    );
    lines.extend(
        describe_rows(&d.native_rows)
            .into_iter()
            .map(|l| format!("native_rows.{l}")),
    );
    for s in &d.shapes {
        lines.push(format!("shape {}", shape_repr(s)));
    }
    lines.push(format!(
        "extent {}",
        d.extent.as_ref().map_or("None".to_string(), rect)
    ));
    lines
}

fn describe_decision(d: &Decision) -> Vec<String> {
    let mut lines = Vec::new();
    for (choice, option) in d.chosen.iter() {
        lines.push(format!("chosen {} {option}", repr(choice)));
    }
    for (variable, value) in d.offsets.iter() {
        lines.push(format!("offset {} {value}", repr(variable)));
    }
    lines.push(format!("gaps {}", shown(&d.gaps)));
    for o in &d.orders {
        lines.push(format!("order {}", digest(o)));
    }
    lines.push(format!("apart {}", shown(&d.apart)));
    lines.extend(
        describe_clusters(&d.clusters)
            .into_iter()
            .map(|l| format!("clusters.{l}")),
    );
    let mut crossings: Vec<String> = d
        .crossings
        .iter()
        .map(|c| format!("crossing {}", crossing_repr(c)))
        .collect();
    crossings.sort();
    lines.extend(crossings);
    for c in &d.choices {
        lines.push(format!("choice {}", choice(c)));
    }
    for (via, cuts) in d.targets.iter() {
        lines.push(format!("target {} {}", repr(via), sorted(cuts)));
    }
    lines.push(format!("stated {}", sorted(&d.stated)));
    lines.extend(
        describe_discovery(&d.discovery)
            .into_iter()
            .map(|l| format!("discovery.{l}")),
    );
    lines
}

fn describe_discovery(d: &Discovery) -> Vec<String> {
    let mut lines = Vec::new();
    for group in &d.groups {
        lines.push(format!("group {}", strs(group)));
    }
    for found in &d.passes {
        lines.push("pass".to_string());
        match &found.clusters {
            None => lines.push("pass.clusters None".to_string()),
            Some(clusters) => lines.extend(
                describe_clusters(clusters)
                    .into_iter()
                    .map(|l| format!("pass.clusters.{l}")),
            ),
        }
        let Some((forced, pairs)) = &found.candidates else {
            lines.push("pass.candidates None".to_string());
            continue;
        };
        for o in forced {
            lines.push(format!("pass.candidates.forced {}", digest(o)));
        }
        for relations in pairs {
            lines.push("pass.candidates.pair".to_string());
            for o in relations {
                lines.push(format!("pass.candidates.pair.relation {}", digest(o)));
            }
        }
    }
    lines
}

fn describe_room_request(r: &RoomRequest) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    lines.extend(
        describe_request(&r.request)
            .into_iter()
            .map(|l| format!("request.{l}")),
    );
    lines.extend(
        describe_conflict(&r.conflict)
            .into_iter()
            .map(|l| format!("conflict.{l}")),
    );
    for o in &r.orders {
        lines.push(format!("order {}", digest(o)));
    }
    let mut crossings: Vec<String> = r
        .crossings
        .iter()
        .map(|c| format!("crossing {}", crossing_repr(c)))
        .collect();
    crossings.sort();
    lines.extend(crossings);
    lines
}

/// An option as Python's repr writes it: None, or its value's.
fn optional<T>(value: &Option<T>, shown: impl Fn(&T) -> String) -> String {
    value.as_ref().map_or("None".to_string(), shown)
}

fn describe_conflict(c: &Conflict) -> Vec<String> {
    let mut lines: Vec<String> = c
        .rows
        .iter()
        .map(|r| {
            let terms = tuple(&r.terms, |(n, k)| format!("({}, {k})", repr(n)));
            format!(
                "row {terms} {} {} {} {} {} {}",
                r.lower,
                optional(&r.upper, |u| u.to_string()),
                repr(&r.reason),
                strs(&r.names),
                repr(&r.unit),
                repr(&r.source)
            )
        })
        .collect();
    lines.push(format!("grid {}", c.grid));
    lines.push(format!("factors {}", optional(&c.factors, |f| shown(f))));
    lines.push(format!("of {}", c.of));
    lines.push(format!("stopped {}", repr(&c.stopped)));
    lines.push(format!("off_grid {}", truth(c.off_grid)));
    lines.push(format!("chooses {}", truth(c.chooses)));
    lines
}

fn describe_room(r: &Room) -> Vec<String> {
    let mut lines = Vec::new();
    match &r.gaps {
        None => lines.push("gaps None".to_string()),
        Some(gaps) => {
            for g in gaps {
                lines.push(format!(
                    "gap {} {} {} {} {} {}",
                    repr(&g.upper),
                    repr(&g.lower),
                    g.placed,
                    g.least,
                    truth(g.free),
                    repr(&g.frame)
                ));
            }
        }
    }
    lines.push(format!("of {}", repr(&r.of)));
    match &r.conflict {
        None => lines.push("conflict None".to_string()),
        Some(c) => lines.extend(
            describe_conflict(c)
                .into_iter()
                .map(|l| format!("conflict.{l}")),
        ),
    }
    for g in &r.frames {
        lines.push(format!(
            "frame {} {} {} {} {}",
            repr(&g.left),
            repr(&g.right),
            g.placed,
            g.least,
            truth(g.free)
        ));
    }
    lines.push(format!("framed {}", truth(r.framed)));
    lines.push(format!(
        "undetermined {}",
        optional(&r.undetermined, |u| optional(&u.names, |n| strs(n)))
    ));
    lines.push(format!("widens {}", truth(r.widens())));
    lines
}

fn describe_failure(f: &Failure) -> Vec<String> {
    let class = match f {
        Failure::Constraint(_) => "ConstraintError",
        Failure::Unanchored(_) => "Unanchored",
        Failure::BoxDependent(_) => "BoxDependent",
        Failure::Unproven(_) => "Unproven",
        Failure::WorkLimit {
            out_of_budget: true,
            ..
        } => "OutOfBudget",
        Failure::WorkLimit { .. } => "WorkLimit",
        Failure::Refused {
            kind: RefusedKind::Request,
            ..
        } => "LayoutError",
        Failure::Refused {
            kind: RefusedKind::Geometry,
            ..
        } => "UnspecifiedGeometry",
        Failure::Refused {
            kind: RefusedKind::Fault,
            ..
        } => "Fault",
        Failure::Invalid {
            kind: InvalidKind::CellError,
            ..
        } => "CellError",
        Failure::Invalid {
            kind: InvalidKind::TechError,
            ..
        } => "TechError",
    };
    let mut lines = vec![format!("class {class}")];
    match f {
        Failure::Constraint(c) => {
            lines.push(format!("held {}", optional(&c.held, |h| repr(h.name()))));
            match &c.conflict {
                None => lines.push("conflict None".to_string()),
                Some(conflict) => lines.extend(
                    describe_conflict(conflict)
                        .into_iter()
                        .map(|l| format!("conflict.{l}")),
                ),
            }
            lines.push(format!("reason {}", repr(&c.reason)));
            lines.push(format!("lead {}", repr(c.lead.name())));
            lines.push(format!("notes {}", strs(&c.notes)));
            for o in &c.orders {
                lines.push(format!("order {}", digest(o)));
            }
            match &c.crossings {
                None => lines.push("crossings None".to_string()),
                Some(crossings) => {
                    let mut shown: Vec<String> = crossings
                        .iter()
                        .map(|c| format!("crossing {}", crossing_repr(c)))
                        .collect();
                    shown.sort();
                    lines.extend(shown);
                }
            }
        }
        Failure::Unanchored(names) => {
            lines.push(format!("names {}", strs(names)));
            let points = tuple(names, |n| {
                let (point, axis) = conflicts::point_of(n);
                format!("({}, {})", repr(point), repr(axis))
            });
            lines.push(format!("points {points}"));
        }
        Failure::BoxDependent(names) => lines.push(format!("names {}", strs(names))),
        Failure::Unproven(u) => {
            lines.push(format!("lacking {}", lacking(&u.lacking)));
            for k in &u.lacks {
                lines.push(format!(
                    "lack {} {} {} {} {} {}",
                    repr(&k.first),
                    repr(&k.first_layer),
                    repr(&k.second),
                    repr(&k.second_layer),
                    repr(&k.first_fill),
                    repr(&k.second_fill)
                ));
            }
            lines.push(format!("others {}", u.others));
        }
        Failure::WorkLimit { text, .. }
        | Failure::Refused { text, .. }
        | Failure::Invalid { text, .. } => lines.push(format!("text {}", repr(text))),
    }
    lines
}

fn lacking(l: &Lacking) -> String {
    match l {
        Lacking::Corner(c) => format!(
            "corner {} {} {} {} {} {} {}",
            repr(&c.first),
            repr(&c.second),
            repr(&c.layer),
            repr(&c.net),
            c.distance,
            repr(match c.kind {
                CornerKind::Width => "width",
                CornerKind::Space => "space",
            }),
            c.figure
        ),
        Lacking::Unfilled(u) => format!(
            "unfilled {} {} {} {} {} {} {} {} {} {}",
            repr(&u.first),
            repr(&u.first_net),
            repr(&u.second),
            repr(&u.second_net),
            repr(&u.layer),
            u.gap,
            u.space,
            truth(u.fill),
            optional(&u.across, |a| a.to_string()),
            u.least
        ),
        Lacking::Unseparated(x) => format!(
            "unseparated {} {} {} {} {} {} {} {} {} {}",
            repr(&x.first),
            repr(&x.first_layer),
            repr(&x.first_net),
            repr(&x.second),
            repr(&x.second_layer),
            repr(&x.second_net),
            repr(match x.by {
                By::None => "",
                By::TopPlate => "top_plate",
                By::BottomPlate => "bottom_plate",
                By::Spacing => "spacing",
                By::Array => "array",
            }),
            x.gap,
            repr(&x.statement),
            truth(x.one_net)
        ),
    }
}

fn describe_drawn(d: &Drawn) -> Vec<String> {
    let edge = |e: &Edge| repr(e.name());
    let mut lines = Vec::new();
    for (name, x, y) in &d.points {
        lines.push(format!("point {} {x} {y}", repr(name)));
    }
    for (owner, s) in &d.shapes {
        lines.push(format!("shape {} {}", repr(owner), shape_repr(s)));
    }
    lines.push(format!("constraints {}", d.constraints));
    for (name, segments) in &d.runs {
        lines.push(format!("run {} {}", repr(name), strs(segments)));
    }
    for b in &d.access_bounds {
        let side = match b.side {
            BoundSide::Above => "above",
            BoundSide::Below => "below",
        };
        lines.push(format!(
            "access_bound {} {} {} {}",
            repr(&b.access),
            shape_repr(&b.obstacle),
            repr(side),
            b.limit
        ));
    }
    for o in &d.orders {
        lines.push(format!("order {}", digest(o)));
    }
    for (net, s) in &d.pins {
        lines.push(format!("pin {} {}", repr(net), shape_repr(s)));
    }
    for (segment, side, s) in &d.to_edges {
        lines.push(format!(
            "to_edge {} {} {}",
            repr(segment),
            edge(side),
            shape_repr(s)
        ));
    }
    for (side, s) in &d.meeting {
        lines.push(format!("meeting {} {}", edge(side), shape_repr(s)));
    }
    for k in &d.kept {
        let text = match k {
            Kept::Spaced(s) => s.to_string(),
            Kept::Widened(w) => w.to_string(),
            Kept::SameMetal(m) => m.to_string(),
        };
        lines.push(format!("kept {text}"));
    }
    for (choice, why) in &d.cuts_kept {
        lines.push(format!("cut_kept {} {}", repr(choice), repr(why)));
    }
    for (via, way) in &d.cuts_chosen {
        let word = match way {
            Way::X => "x",
            Way::Y => "y",
            Way::One => "one",
        };
        lines.push(format!("cut_chosen {} {}", repr(via), repr(word)));
    }
    for o in &d.orders_chosen {
        lines.push(format!("order_chosen {o}"));
    }
    lines.push(format!("vias_found {}", sorted(&d.vias_found)));
    for c in &d.named_cuts {
        lines.push(format!("named_cut {} {}", repr(&c.via), shape_repr(&c.cut)));
    }
    for o in &d.orders_found {
        lines.push(format!("order_found {o}"));
    }
    lines.extend(
        describe_discovery(&d.discovery)
            .into_iter()
            .map(|l| format!("discovery.{l}")),
    );
    lines
}

fn describe_clusters(c: &Clusters) -> Vec<String> {
    let mut pairs: Vec<String> = c
        .pairs
        .iter()
        .map(|(layer, vias)| format!("pair {} {}", repr(layer), sorted(vias)))
        .collect();
    pairs.sort();
    let mut lines = pairs;
    for (layer, (space, past)) in c.gaps.iter() {
        lines.push(format!("gap {} {space} {past}", repr(layer)));
    }
    let mut tight: Vec<String> = c
        .tight
        .iter()
        .map(|(via, layer)| format!("tight {} {}", repr(via), repr(layer)))
        .collect();
    tight.sort();
    lines.extend(tight);
    for ((via, layer), b) in c.before.iter() {
        lines.push(format!(
            "before {} {} {} {}",
            repr(via),
            repr(layer),
            sorted(&b.holders),
            truth(b.crowded)
        ));
    }
    lines
}

fn choice(c: &CutChoice) -> String {
    let members: Vec<String> = c
        .members
        .iter()
        .map(|(via, cuts)| format!("({}, {})", repr(via), sorted(cuts)))
        .collect();
    let options: Vec<String> = c
        .options
        .iter()
        .map(|o| {
            let ways: Vec<String> = o
                .iter()
                .map(|(cut, way)| format!("({}, {})", repr(cut), way.repr()))
                .collect();
            format!("[{}]", ways.join(", "))
        })
        .collect();
    let left_out: Vec<&str> = Way::ALL
        .iter()
        .filter(|w| c.left_out.contains(w))
        .map(|w| w.repr())
        .collect();
    let optional = |s: &Option<String>| s.as_ref().map_or("None".to_string(), |s| repr(s));
    format!(
        "{} [{}] [{}] {} {} [{}] {}",
        repr(&c.name),
        members.join(", "),
        options.join(", "),
        optional(&c.axis),
        optional(&c.line),
        left_out.join(", "),
        repr(&c.free)
    )
}

/// A set of strs as Python's repr writes `sorted` of it, a list.
fn sorted(items: &BTreeSet<String>) -> String {
    let reprs: Vec<String> = items.iter().map(|s| repr(s)).collect();
    format!("[{}]", reprs.join(", "))
}

fn describe_rows(rows: &Rows) -> Vec<String> {
    let mut lines = Vec::new();
    for r in &rows.rows {
        lines.push(format!(
            "row {} {} {} {} {}",
            repr(&r.name),
            r.offset,
            rect(&r.envelope),
            repr(&r.frame),
            r.clearance
        ));
        lines.push(format!(
            "row.rail {}",
            r.rail.as_ref().map_or("None".to_string(), contact)
        ));
        for c in &r.contacts {
            lines.push(format!("row.contact {}", contact(c)));
        }
    }
    for f in &rows.frames {
        lines.push(format!(
            "frame {} {} {} {} {}",
            repr(&f.name),
            strs(&f.rows),
            f.offset,
            rect(&f.envelope),
            rect(&f.extent)
        ));
        for s in &f.shapes {
            lines.push(format!("frame.shape {}", shape_repr(s)));
        }
    }
    for (name, s) in rows.pins.iter() {
        lines.push(format!("pin {} {}", repr(name), shape_repr(s)));
    }
    for (name, o) in rows.objects.iter() {
        lines.push(format!("object {} {}", repr(name), object(o)));
    }
    for (name, row) in rows.anchors.iter() {
        lines.push(format!("anchor {} {}", repr(name), repr(row)));
    }
    for (s, row) in rows.owners.iter() {
        lines.push(format!("owner {} {}", shape_repr(s), repr(row)));
    }
    for (s, ((low, below), (high, above))) in rows.edges.iter() {
        lines.push(format!(
            "edges {} (({}, {below}), ({}, {above}))",
            shape_repr(s),
            repr(low),
            repr(high)
        ));
    }
    for r in &rows.reaches {
        lines.push(format!("reach {}", reach(r)));
    }
    for s in &rows.stepped {
        lines.push(format!("stepped {}", repr(&s.row)));
        for step in &s.steps {
            lines.push(format!(
                "stepped.step {} {}",
                step.limit,
                reach(&step.reach)
            ));
            for a in &step.apart {
                lines.push(format!("stepped.step.apart {}", apart(a)));
            }
        }
    }
    lines.push(format!("least {}", shown(&rows.least)));
    lines.push(format!("stated {}", shown(&rows.stated)));
    lines.push(format!("frame_gaps {}", shown(&rows.frame_gaps)));
    lines.push(format!(
        "align {}",
        match &rows.align {
            None => "None".to_string(),
            Some(Align::Top) => repr("top"),
            Some(Align::Bottom) => repr("bottom"),
            Some(Align::Named(names)) => strs(names),
        }
    ));
    for s in &rows.shapes {
        lines.push(format!("shape {}", shape_repr(s)));
    }
    lines
}

fn contact(c: &Contact) -> String {
    let kind = match c.kind {
        Kind::Gate => "gate",
        Kind::Sd => "sd",
        Kind::Rail => "rail",
        Kind::Terminal => "terminal",
    };
    format!(
        "{} {} {} {} {} {}",
        repr(&c.name),
        shape_repr(&c.shape),
        rect(&c.region),
        repr(kind),
        c.up.map_or("None", truth),
        truth(c.matched)
    )
}

fn object(o: &Object) -> String {
    let spaces: Vec<String> = o
        .spaces
        .iter()
        .map(|(layer, nm)| format!("{}: {nm}", repr(layer)))
        .collect();
    let role = match o.role {
        None => "None".to_string(),
        Some(Role::Bound) => repr("bound"),
        Some(Role::Rail) => repr("rail"),
        Some(Role::Metal) => repr("metal"),
        Some(Role::Support) => repr("support"),
    };
    format!(
        "{} {} {{{}}} {} {role} {}",
        rect(&o.rect),
        strs(&o.layers),
        spaces.join(", "),
        repr(&o.row),
        repr(&o.net)
    )
}

fn reach(r: &Reach) -> String {
    format!(
        "Reach(lower={}, upper={}, most={}, reason={})",
        repr(&r.lower),
        repr(&r.upper),
        r.most,
        repr(&r.reason)
    )
}

fn apart(a: &Apart) -> String {
    format!(
        "Apart(lower={}, upper={}, least={}, reason={})",
        repr(&a.lower),
        repr(&a.upper),
        a.least,
        repr(&a.reason)
    )
}
