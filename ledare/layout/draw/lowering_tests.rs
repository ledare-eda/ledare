// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of lowering.rs's own words: the signals and results that the
// lowering's program may end in, and the edges that the expansion names.
// draw_test.py holds the step to the Python's on the same command lines.

use super::*;

#[test]
fn a_signal_is_named_as_python_names_it() {
    // `signal.Signals(n).name` on Linux, each number's first name.
    for (number, name) in [
        (1, "SIGHUP"),
        (6, "SIGABRT"),
        (9, "SIGKILL"),
        (17, "SIGCHLD"),
        (24, "SIGXCPU"),
        (29, "SIGIO"),
        (31, "SIGSYS"),
        (34, "SIGRTMIN"),
        (64, "SIGRTMAX"),
    ] {
        assert_eq!(signal_name(number), name);
    }
    for number in [32, 33, 35, 63, 65] {
        assert_eq!(signal_name(number), format!("signal {number}"));
    }
}

#[test]
fn a_result_is_named_by_its_kind() {
    assert_eq!(Read::NoRoom.kind(), "no room");
    assert_eq!(Read::Drawn(Box::default()).kind(), "a Drawn");
    let room = results::Room {
        gaps: None,
        of: String::new(),
        conflict: None,
        frames: Vec::new(),
        framed: false,
        undetermined: None,
    };
    assert_eq!(Read::Room(Box::new(room)).kind(), "a Room");
}

#[test]
fn a_word_of_no_edge_is_refused_in_the_pythons_words() {
    let mut drawing = Drawing::default();
    let expanded = Expanded {
        abut: vec!["top".to_string(), "middle".to_string()],
        ..Default::default()
    };
    assert_eq!(
        abut(&mut drawing, &expanded),
        Err(Failure::Refused(
            "'middle' is no edge of a cell".to_string()
        ))
    );
    let expanded = Expanded {
        abut: vec!["top".to_string(), "left".to_string()],
        ..Default::default()
    };
    assert_eq!(abut(&mut drawing, &expanded), Ok(()));
    assert_eq!(
        drawing.own.abutting.iter().copied().collect::<Vec<_>>(),
        [Edge::Left, Edge::Top]
    );
}

#[test]
fn an_os_error_is_worded_as_pythons() {
    // `str(OSError(errno, strerror, path))`, as `subprocess` raises it of a
    // program that can't be run: its number, the C library's words and the
    // path's repr.
    let error = std::io::Error::from_raw_os_error(13);
    assert_eq!(
        os_words(&error, std::path::Path::new("/x/l'o")),
        "[Errno 13] Permission denied: '/x/l\\'o'"
    );
    let other = std::io::Error::other("none");
    assert_eq!(os_words(&other, std::path::Path::new("/x")), "none");
}

#[test]
fn a_room_is_asked_of_a_conflict_between_native_rows_alone() {
    // lowered.py's `_failed`: none of a failure that isn't a conflict, of
    // a conflict without crossings, which the lowering met before it made
    // its constraints, or of rows that aren't native; else the conflict
    // anew, of no kind, no reason, its default lead and no notes, with the
    // first request.
    let conflict = conflicts::Conflict {
        rows: vec![conflicts::Row::new(&[("a.x", 1)], 5, None, "r")],
        grid: 5,
        factors: None,
        of: 1,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
    };
    let error = failures::ConstraintFailure {
        held: None,
        conflict: Some(conflict.clone()),
        reason: "why".to_string(),
        lead: failures::Lead::Rows,
        notes: vec!["a note".to_string()],
        orders: Vec::new(),
        crossings: Some(Default::default()),
    };
    let mut first = RequestMessage::default();
    let native = |first: &mut RequestMessage| {
        first
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default();
    };
    let found = failures::Failure::Constraint(error.clone());
    assert!(room(&found, &first).is_none(), "rows that aren't native");
    native(&mut first);
    let (asking, request) = room(&found, &first)
        .expect("a room's request")
        .expect("a conflict that can be written");
    assert_eq!(
        asking,
        failures::Failure::Constraint(failures::ConstraintFailure {
            reason: String::new(),
            lead: failures::Lead::Conflict,
            notes: Vec::new(),
            ..error.clone()
        })
    );
    assert_eq!(request.request.as_option(), Some(&first));
    let unmade = failures::Failure::Constraint(failures::ConstraintFailure {
        crossings: None,
        ..error.clone()
    });
    assert!(room(&unmade, &first).is_none(), "no crossings");
    let held = failures::Failure::Constraint(failures::ConstraintFailure {
        conflict: None,
        ..error.clone()
    });
    assert!(room(&held, &first).is_none(), "no conflict");
    // Of a kind held, which its decoding took, and of an excess past a
    // float's range in um: refused asked anew, before its room's request.
    let mut past = conflict.clone();
    past.factors = Some(vec![num_bigint::BigInt::from(10).pow(400)]);
    let unwritable = failures::Failure::Constraint(failures::ConstraintFailure {
        held: Some(conflicts::Held::RunCycle),
        conflict: Some(past),
        ..error.clone()
    });
    assert_eq!(
        room(&unwritable, &first).expect("a conflict between native rows"),
        Err(
            "a conflict's factors add up to an excess past a float's range in um, in which its \
             text says it"
                .to_string()
        )
    );
    assert!(room(&failures::Failure::BoxDependent(Vec::new()), &first).is_none());
}

#[test]
fn an_os_error_is_of_its_errnos_class() {
    // CPython's OSError of each errno that it names a class of, as
    // `type(OSError(errno, "")).__name__` names it on Linux; any other a
    // plain OSError (commit 2e3a464f4).
    for (errno, expected) in [
        (1, "PermissionError"),
        (2, "FileNotFoundError"),
        (3, "ProcessLookupError"),
        (4, "InterruptedError"),
        (10, "ChildProcessError"),
        (11, "BlockingIOError"),
        (13, "PermissionError"),
        (17, "FileExistsError"),
        (20, "NotADirectoryError"),
        (21, "IsADirectoryError"),
        (32, "BrokenPipeError"),
        (103, "ConnectionAbortedError"),
        (104, "ConnectionResetError"),
        (108, "BrokenPipeError"),
        (110, "TimeoutError"),
        (111, "ConnectionRefusedError"),
        (114, "BlockingIOError"),
        (115, "BlockingIOError"),
        (5, "OSError"),
        (12, "OSError"),
    ] {
        let error = std::io::Error::from_raw_os_error(errno);
        let Stopped::Raised { class, .. } = spawn_error(std::path::Path::new("/x"), &error) else {
            panic!("an OSError");
        };
        assert_eq!(class, expected, "errno {errno}");
    }
}

#[test]
fn a_lengths_refusal_is_of_the_pythons_class() {
    // A pin's place unset, NaN or no whole number of nm, each units.py's
    // ValueError, refused in its words of that class, which the failure's
    // record holds (draw_failure.proto's `refusal_class`); an infinity
    // `round`'s OverflowError, a traceback of no refusal's class.
    use units_rust_proto::ledare::{Length, length::Value};
    let refused = |value: Option<Value>| {
        let length = Length {
            value,
            ..Default::default()
        };
        match length_nm(&length, "b") {
            Err(refusal) => (refusal.failure, refusal.class),
            Ok(_) => panic!("{length:?} taken"),
        }
    };
    for (value, words) in [
        (None, "length is unset"),
        (
            Some(Value::Um(f64::NAN)),
            "cannot convert float NaN to integer",
        ),
        (
            Some(Value::Um(0.0001)),
            "0.0001 um is not a whole number of nanometers",
        ),
    ] {
        assert_eq!(
            refused(value),
            (Failure::Refused(words.to_string()), "ValueError")
        );
    }
    let (failure, class) = refused(Some(Value::Um(f64::INFINITY)));
    assert!(matches!(failure, Failure::Raised(_)), "{failure:?}");
    assert_eq!(class, "");
}

#[test]
fn what_the_statements_check_raised_is_refused_of_its_class() {
    // A statement's ValueError and the rules' TechError, each said after
    // the step's banner, of its class; an IndexError a traceback, of no
    // refusal's class.
    let value = raised_failure(
        "m",
        statements::Raised::Value(statements::Failure::Value("two rows".to_string())),
    );
    assert_eq!(
        (value.failure, value.class),
        (Failure::Refused("two rows".to_string()), "ValueError")
    );
    let rules = raised_failure(
        "m",
        statements::Raised::Rules(tech::Error::Rules("no rule x".to_string())),
    );
    assert_eq!(
        (rules.failure, rules.class),
        (Failure::Refused("no rule x".to_string()), "TechError")
    );
    let index = raised_failure("m", statements::Raised::Index("list index out of range"));
    assert!(
        matches!(index.failure, Failure::Raised(_)),
        "{:?}",
        index.failure
    );
    assert_eq!(index.class, "");
}

fn valid_limits() -> LimitsMessage {
    LimitsMessage {
        work: 10.0,
        conflicts: 100_000,
        budget: 110.0,
        workers: 1,
        ..Default::default()
    }
}

#[test]
fn room_request_of_matches_room_on_a_native_row_conflict() {
    let conflict = conflicts::Conflict {
        rows: vec![conflicts::Row::new(&[("a.x", 1)], 5, None, "r")],
        grid: 5,
        factors: None,
        of: 1,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
    };
    let found = failures::Failure::Constraint(failures::ConstraintFailure {
        held: None,
        conflict: Some(conflict),
        reason: "why".to_string(),
        lead: failures::Lead::Rows,
        notes: vec!["a note".to_string()],
        orders: Vec::new(),
        crossings: Some(Default::default()),
    });
    let outcome = Outcome {
        result: Some(result::Result::Failure(Box::new(
            messages::failure_message(&found).expect("failure message"),
        ))),
        limits: MessageField::some(valid_limits()),
        ..Default::default()
    };
    let mut first = RequestMessage::default();
    assert_eq!(
        room_request_of(&first, &outcome).ok(),
        Some(None),
        "non-native rows ask for no room"
    );
    first
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    let (_, expected) = room(&found, &first)
        .expect("a room's request")
        .expect("a conflict that can be written");
    assert_eq!(room_request_of(&first, &outcome).ok(), Some(Some(expected)));
}

#[test]
fn room_request_of_refuses_non_failure_outcomes() {
    let first = RequestMessage::default();
    let no_room = Outcome {
        result: Some(result::Result::NoRoom(Default::default())),
        limits: MessageField::some(valid_limits()),
        ..Default::default()
    };
    let err = room_request_of(&first, &no_room).expect_err("NoRoom refused");
    let Failure::Raised(raised) = &err.failure else {
        panic!("expected ProgramError Raised, got {:?}", err.failure);
    };
    assert_eq!(raised.class, "ProgramError");
    assert_eq!(raised.words, "the first request gave no room");

    let drawn_outcome = Outcome {
        result: Some(result::Result::Drawn(Box::new(
            lowering_rust_proto::ledare::lowering::Drawn {
                discovery: MessageField::some(Default::default()),
                work: MessageField::some(Default::default()),
                objective: MessageField::some(Default::default()),
                choices: MessageField::some(Default::default()),
                ..Default::default()
            },
        ))),
        limits: MessageField::some(valid_limits()),
        ..Default::default()
    };
    let err = room_request_of(&first, &drawn_outcome).expect_err("Drawn refused");
    let Failure::Raised(raised) = &err.failure else {
        panic!("expected ProgramError Raised, got {:?}", err.failure);
    };
    assert_eq!(raised.class, "ProgramError");
    assert_eq!(raised.words, "room_request_of requires a Failure result");
}

/// The inputs of a module `m` of nothing on sky130A, of a diagram d.stk,
/// of no parameters.
fn bare_inputs() -> Inputs {
    use buffa_descriptor::DescriptorPool;
    use buffa_descriptor::generated::descriptor::{
        DescriptorProto, FileDescriptorProto, FileDescriptorSet,
    };
    use buffa_descriptor::reflect::DynamicMessage;
    use circuit_rust_proto::ledare::Package;

    let pool = DescriptorPool::new(FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("t.proto".into()),
            package: Some("t".into()),
            syntax: Some("proto3".into()),
            message_type: vec![DescriptorProto {
                name: Some("P".into()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("parameter descriptors");
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let pdk_path = runfiles
        .rlocation(std::env::var("SKY130A").expect("SKY130A"))
        .expect("sky130A descriptor");
    let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(
        &std::fs::read(pdk_path).expect("pdk bytes"),
    )
    .expect("pdk decode");
    Inputs {
        source: draw_inputs::Source::Diagram(PathBuf::from("d.stk")),
        part: None,
        message: "t.P".into(),
        parameters: DynamicMessage::new_by_name(std::sync::Arc::new(pool), "t.P")
            .expect("empty parameters"),
        tech: tech::Tech::new(pdk).expect("tech rules"),
        package: Package {
            top: "m".into(),
            modules: vec![Module {
                name: "m".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        children: child_cells::Children::new(Vec::new()),
        subcells: Vec::new(),
        declarations: Default::default(),
        statements: Default::default(),
    }
}

/// Where a bare layout's failures are said: the module `m`'s diagram d.stk.
fn bare_said() -> Said<'static> {
    Said {
        block: "m",
        name: "d.stk",
        path: OsStr::new("d.stk"),
        script: false,
    }
}

/// A drawing of no rows placed but its native rows' record, of nothing.
fn bare_drawing() -> Drawing {
    let mut drawing = Drawing::default();
    drawing.rows.native = Some(draw_state::Native {
        rows: Object::Rows(Box::default()),
        placed: None,
    });
    drawing
}

#[test]
fn prepared_of_keeps_lowereds_snapshot_before_withins_error_precedence() {
    use graph_rust_proto::ledare::routing::{Graph, Within, within::End};

    let inputs = bare_inputs();
    let expanded = Expanded {
        graph: MessageField::some(Graph {
            withins: vec![Within {
                name: "w".into(),
                item: "v".into(),
                object: "o".into(),
                points: true,
                end: End::LEFT.into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let said = bare_said();

    let make_drawing = |x: i64| {
        let mut drawing = bare_drawing();
        drawing
            .rows
            .row_cells
            .push(Object::RowCell(Box::new(draw_rows::row_cells::RowCell {
                name: "X1".into(),
                row: "r".into(),
                shapes: Vec::new(),
                bbox: Rect::new(0, 0, 10, 10),
            })));
        drawing.cell.placements.push(PlacementMessage {
            name: "X1".into(),
            x,
            y: 0,
            ..Default::default()
        });
        drawing
    };

    // With an overflowing child placement and an invalid point `within`,
    // `prepared_of` reports the snapshot's OverflowError first, matching `lowered`.
    let mut overflowing = make_drawing(i64::MAX);
    let err = prepared_of(&mut overflowing, &inputs, &expanded, &said)
        .err()
        .expect("OverflowError before withins");
    let Failure::Raised(raised) = &err.failure else {
        panic!("expected OverflowError Raised, got {:?}", err.failure);
    };
    assert_eq!(raised.class, "OverflowError");

    // Without overflow, `prepared_of` reaches `withins` and reports its refusal.
    let mut valid = make_drawing(0);
    let err = prepared_of(&mut valid, &inputs, &expanded, &said)
        .err()
        .expect("withins refusal");
    let Failure::Refused(words) = &err.failure else {
        panic!("expected Failure::Refused, got {:?}", err.failure);
    };
    assert!(
        words.contains("a within by its points takes no end, left"),
        "{words}"
    );
}

/// What `lowered` gives, field by field: its result's bytes, the rows that
/// it moved, its choices and what it drew.
fn lowered_parts(
    lowered: Lowered,
) -> (
    Vec<u8>,
    Option<Placed>,
    lowering_rust_proto::ledare::lowering::Choices,
    lowering_rust_proto::ledare::lowering::Drawn,
) {
    (
        lowered.result,
        lowered.moved,
        lowered.choices,
        lowered.drawn,
    )
}

#[test]
fn lowered_from_the_request_that_lowered_builds_lowers_as_lowered_does() {
    // `lowered` builds its first request and lowers it by `lower_first`,
    // which `lowered_from` runs on a request given: given the one that
    // `lowered` builds, of an empty graph on a bare layout, it gives what
    // `lowered` gives, field by field.
    let inputs = bare_inputs();
    let expanded = Expanded::default();
    let said = bare_said();
    let mut built = bare_drawing();
    let module = top(&inputs).expect("the module");
    let prepared = prepare(&mut built, &inputs, module, &expanded, &said)
        .unwrap_or_else(|r| panic!("prepared: {}", r.failure.said()));
    let snapshot = snapshot(&built, &inputs, module, &prepared.placed, &prepared.given)
        .unwrap_or_else(|f| panic!("the snapshot: {}", f.said()));
    let first = request::first(&snapshot, &prepared.graph);
    let by_lowered = lowered(&mut bare_drawing(), &inputs, &expanded, &said, &[])
        .unwrap_or_else(|r| panic!("lowered: {}", r.failure.said()));
    let from = lowered_from(&mut bare_drawing(), &inputs, &first, &expanded, &said, &[])
        .unwrap_or_else(|r| panic!("lowered_from: {}", r.failure.said()));
    assert_eq!(lowered_parts(from), lowered_parts(by_lowered));
}

#[test]
fn lowered_from_draws_between_pins_that_no_drawing_holds() {
    // A test's own first request, as lowered.py's `lower` took a test's
    // pins: the module's net x's m2 track w between two pins that the
    // request names, which no drawing holds and so no first request that
    // `lowered` builds; it draws w between them, its rows unmoved.
    use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
    use graph_rust_proto::ledare::routing::{Graph, Pin, Segment, pin, segment};
    let mut inputs = bare_inputs();
    let module = &mut inputs.package.modules[0];
    module.ports.push(circuit_rust_proto::ledare::Port {
        name: "x".into(),
        direction: port::Direction::INOUT.into(),
        ..Default::default()
    });
    module.body = Some(circuit_rust_proto::ledare::module::Body::Netlist(Box::new(
        circuit_rust_proto::ledare::Netlist {
            nets: vec!["x".into()],
            ..Default::default()
        },
    )));
    let expanded = Expanded::default();
    // A diagram of no text, which a failure's words would read.
    let diagram =
        PathBuf::from(std::env::var("TEST_TMPDIR").expect("a test's tmpdir")).join("d.stk");
    std::fs::write(&diagram, "").expect("the diagram written");
    let said = Said {
        path: diagram.as_os_str(),
        ..bare_said()
    };
    let mut drawing = bare_drawing();
    let module = top(&inputs).expect("the module");
    let prepared = prepare(&mut drawing, &inputs, module, &expanded, &said)
        .unwrap_or_else(|r| panic!("prepared: {}", r.failure.said()));
    let snapshot = snapshot(&drawing, &inputs, module, &prepared.placed, &prepared.given)
        .unwrap_or_else(|f| panic!("the snapshot: {}", f.said()));
    let node = |name: &str| graph_rust_proto::ledare::routing::Node {
        kind: Some(Kind::Pin(Box::new(Pin {
            name: name.into(),
            source: name.into(),
            native_area: pin::NativeArea::OFF.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let graph = Graph {
        nodes: vec![node("w0"), node("w1")],
        segments: vec![Segment {
            name: "w".into(),
            layer: "m2".into(),
            start: "w0".into(),
            end: "w1".into(),
            direction: segment::Direction::RIGHT.into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut first = request::first(&snapshot, &graph);
    for (name, x) in [("w0", -2000), ("w1", 2000)] {
        first.pins.push(placed_rust_proto::ledare::rows::Pin {
            name: name.into(),
            shape: MessageField::some(Shape {
                layer: "m2".into(),
                net: "x".into(),
                rect: MessageField::some(RectMessage {
                    x0: x - 140,
                    y0: 0,
                    x1: x + 140,
                    y1: 280,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    let from = lowered_from(&mut drawing, &inputs, &first, &expanded, &said, &[])
        .unwrap_or_else(|r| panic!("lowered_from: {}", r.failure.said()));
    assert!(from.moved.is_none());
    let drawn: Vec<_> = from
        .drawn
        .shapes
        .iter()
        .map(|o| {
            let shape = o.shape.as_option().expect("its shape");
            let at = shape.rect.as_option().map(|r| (r.x0, r.y0, r.x1, r.y1));
            (
                o.owner.as_str(),
                shape.layer.as_str(),
                shape.net.as_str(),
                at,
            )
        })
        .collect();
    // w's m2 from w0's centre to w1's, at the rules' least width.
    assert_eq!(drawn, [("w", "m2", "x", Some((-2000, 0, 2000, 140)))]);
}

mod heads {
    use std::collections::BTreeMap;

    use buffa::MessageField;
    use graph_rust_proto::ledare::routing::{
        Correspondence, Graph, Node, Pair, Pin, Segment, Via, correspondence, node, segment,
    };

    use super::super::heads_unalike;

    fn pin(name: &str) -> Node {
        Node {
            kind: Some(node::Kind::Pin(Box::new(Pin {
                name: name.to_string(),
                source: name.to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn via(name: &str, at: &str) -> Node {
        Node {
            kind: Some(node::Kind::Via(Box::new(Via {
                name: name.to_string(),
                at: Some(at.to_string()),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn pair(first: &str, second: &str) -> Pair {
        Pair {
            first: first.to_string(),
            second: second.to_string(),
            ..Default::default()
        }
    }

    /// Two rows' heads, the upper's and the lower's, each with a pin and a
    /// via that stands at it, the vias paired by a correspondence `c`, about
    /// `about`.
    fn graph(about: Option<Pair>) -> Graph {
        Graph {
            nodes: vec![
                pin("upper.bias.gate.0"),
                pin("lower.bias.gate.2"),
                via("t.bias/upper.bias.gate.0.via", "upper.bias.gate.0"),
                via("t.bias/lower.bias.gate.2.via", "lower.bias.gate.2"),
            ],
            correspondences: vec![Correspondence {
                name: "c".to_string(),
                pairs: vec![pair(
                    "t.bias/upper.bias.gate.0.via",
                    "t.bias/lower.bias.gate.2.via",
                )],
                about: about.map_or(MessageField::none(), MessageField::some),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn choices(upper: bool, lower: bool) -> BTreeMap<String, (bool, String)> {
        let say = |one: bool| {
            if one {
                "single_cuts(\"bias\", at=...) names it".to_string()
            } else {
                "no statement of single cuts names it or states its net whole".to_string()
            }
        };
        BTreeMap::from([
            ("upper.bias.gate.0".to_string(), (upper, say(upper))),
            ("lower.bias.gate.2".to_string(), (lower, say(lower))),
        ])
    }

    #[test]
    fn a_pair_of_vias_at_heads_kept_unalike_is_refused_with_each_side_s_source() {
        assert_eq!(
            heads_unalike(&graph(None), &choices(false, true)).as_deref(),
            Some(
                "the correspondence `c` pairs `t.bias/upper.bias.gate.0.via` and \
                 `t.bias/lower.bias.gate.2.via`, and so the heads `lower.bias.gate.2` and \
                 `upper.bias.gate.0`: `lower.bias.gate.2` keeps one cut, as \
                 single_cuts(\"bias\", at=...) names it, and `upper.bias.gate.0` two, as no \
                 statement of single cuts names it or states its net whole; mirror images keep \
                 their cuts alike, so state both heads, or neither"
            )
        );
    }

    #[test]
    fn heads_kept_alike_and_nodes_at_no_head_pass() {
        assert_eq!(heads_unalike(&graph(None), &choices(true, true)), None);
        assert_eq!(heads_unalike(&graph(None), &choices(false, false)), None);
        // Neither via stands at a head that the rows drew.
        assert_eq!(heads_unalike(&graph(None), &BTreeMap::new()), None);
    }

    /// Two vias on one track between two rows, v0 and v2, each met by an
    /// escape from the upper row's head above it and one from the lower's
    /// below it, as a diagram's track joins two rows' gates, and stand at
    /// none: paired under `transform`.
    fn track(transform: correspondence::Transform) -> Graph {
        let escape = |head: &str, via: &str, direction: segment::Direction| Segment {
            name: format!("{head}.escape"),
            start: head.to_string(),
            end: via.to_string(),
            direction: direction.into(),
            ..Default::default()
        };
        let lone = |name: &str| Node {
            kind: Some(node::Kind::Via(Box::new(Via {
                name: name.to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        };
        Graph {
            nodes: vec![
                pin("upper.bias.gate.0"),
                pin("upper.bias.gate.2"),
                pin("lower.bias.gate.0"),
                pin("lower.bias.gate.2"),
                lone("v0"),
                lone("v2"),
            ],
            segments: vec![
                escape("upper.bias.gate.0", "v0", segment::Direction::DOWN),
                escape("lower.bias.gate.0", "v0", segment::Direction::UP),
                escape("upper.bias.gate.2", "v2", segment::Direction::DOWN),
                escape("lower.bias.gate.2", "v2", segment::Direction::UP),
            ],
            correspondences: vec![Correspondence {
                name: "c".to_string(),
                pairs: vec![pair("v0", "v2")],
                transform: transform.into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn paired_vias_pair_the_heads_that_their_escapes_meet_as_the_transform_turns_them() {
        // The upper row's two heads keep one cut, the lower's two.
        let say = |one: bool| {
            if one {
                "it is named".to_string()
            } else {
                "it is not".to_string()
            }
        };
        let choices: BTreeMap<String, (bool, String)> = [
            ("upper.bias.gate.0", true),
            ("upper.bias.gate.2", true),
            ("lower.bias.gate.0", false),
            ("lower.bias.gate.2", false),
        ]
        .into_iter()
        .map(|(h, one)| (h.to_string(), (one, say(one))))
        .collect();
        // Across a vertical axis, each via's head above it pairs with its
        // image's above it, the upper row's with the upper's: alike.
        assert_eq!(
            heads_unalike(&track(correspondence::Transform::MIRROR_X), &choices),
            None
        );
        // A half turn pairs the head above one via with the head below the
        // other, the upper row's with the lower's.
        assert_eq!(
            heads_unalike(&track(correspondence::Transform::HALF_TURN), &choices).as_deref(),
            Some(
                "the correspondence `c` pairs `v0` and `v2`, and so the heads \
                 `upper.bias.gate.0` and `lower.bias.gate.2`: `upper.bias.gate.0` keeps one \
                 cut, as it is named, and `lower.bias.gate.2` two, as it is not; mirror images \
                 keep their cuts alike, so state both heads, or neither"
            )
        );
        // So does a mirror across a horizontal axis.
        assert!(heads_unalike(&track(correspondence::Transform::MIRROR_Y), &choices).is_some());
    }

    #[test]
    fn the_centre_s_pins_are_held_alike_too() {
        let mut g = graph(Some(pair("upper.bias.gate.0", "lower.bias.gate.2")));
        g.correspondences[0].pairs.clear();
        assert!(
            heads_unalike(&g, &choices(true, false))
                .is_some_and(|words| words.contains("pairs `upper.bias.gate.0` and"))
        );
    }
}
