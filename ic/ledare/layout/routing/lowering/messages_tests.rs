//! The first request's and the native rows' decoding, held to the Python's
//! on the same messages (message_cases.proto): testdata/drawing.txtpb's
//! first request and testdata/rows.txtpb's rows, as written and as each
//! edit of message_edits.py leaves them, each refused in the words of the
//! Python's refusal, or taken where it takes it, and then giving what it
//! gives, described as message_cases.py describes it.

use std::fmt::Display;

use buffa::Message;
use lowered_rows::{Contact, Kind, Role};
use message_cases_rust_proto::ledare::lowering::MessageCases;
use placed::{Apart, Reach};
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

#[test]
fn each_first_request_is_decoded_as_the_python_decodes_it() {
    let cases = cases();
    let mut wrong = Vec::new();
    for (i, case) in cases.requests.iter().enumerate() {
        let found = outcome(request_of_message(&case.request), describe_request);
        if found != (case.refused.clone(), case.described.clone()) {
            wrong.push(format!(
                "{i}, {}:\n  Python: {:?}\n  Rust:   {:?}",
                case.name,
                (&case.refused, &case.described),
                found
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn each_rows_message_is_decoded_as_the_python_decodes_it() {
    let cases = cases();
    let mut wrong = Vec::new();
    for (i, case) in cases.rows.iter().enumerate() {
        let found = outcome(rows_messages::rows_of_message(&case.rows), describe_rows);
        if found != (case.refused.clone(), case.described.clone()) {
            wrong.push(format!(
                "{i}, {}:\n  Python: {:?}\n  Rust:   {:?}",
                case.name,
                (&case.refused, &case.described),
                found
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_cases_hold_refusals_and_what_is_taken() {
    // That the table reached the cases: its refusals of the first request
    // and of the rows, what both take, and each taken one described.
    let cases = cases();
    let refused = |c: &[(String, String)]| c.iter().filter(|(r, _)| !r.is_empty()).count();
    let requests: Vec<(String, String)> = cases
        .requests
        .iter()
        .map(|c| (c.refused.clone(), c.described.clone()))
        .collect();
    let rows: Vec<(String, String)> = cases
        .rows
        .iter()
        .map(|c| (c.refused.clone(), c.described.clone()))
        .collect();
    assert!(refused(&requests) >= 60, "{} refused", refused(&requests));
    assert!(requests.len() - refused(&requests) >= 9);
    assert!(refused(&rows) >= 30, "{} refused", refused(&rows));
    assert_eq!(cases.requests[0].name, "as written");
    assert!(
        cases.requests[0]
            .described
            .contains("placed.native_rows.row 'upper'")
    );
    assert_eq!(cases.rows[0].name, "as written");
    assert!(cases.rows[0].described.contains("align ('upper', 'cc')"));
    for (refused, described) in requests.iter().chain(&rows) {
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
