// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for `//ledare/layout/routing/lowering:lower_proxy`: pass-through
//! forwarding, `Request.completion` rewriting on all four `LoweringRequest`
//! kinds, `--rename=reversed` rewriting and `draw`-contract unmapping (mapping
//! `vias_found`, `orders_found`, `named_cuts`, `to_edges`, `cuts_kept`, and
//! `choices` strictly while clearing diagnostic trace and owner fields),
//! reserved/refused-name preservation, custom room keys and overlapping
//! decision choices, `implicit-frame` labels, `choices.sides` canonicalization,
//! strict leak rejection seeds against the real `lower` binary, sequential
//! recording, signal forwarding (including `SIGPIPE`), and exact CLI refusals.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{NamedCut, Rect, RelaxationStatement, Shape, shape};
use circuit_rust_proto::ledare::{Module, Netlist, Port, module, port};
use graph_rust_proto::ledare::routing::{
    AccessBound, Boundary, Correspondence, Distance, Export, Graph, Junction, Landing,
    NativeAccess, Node, Pair, Pin as GraphPin, SameMetal, Segment, Spacing, SpatialOrder, Via,
    Width, Within, access_bound, boundary, correspondence, native_access, node, pin, same_metal,
    segment, spatial_order, within,
};
use lowering_rust_proto::ledare::lowering::request::Completion;
use lowering_rust_proto::ledare::lowering::{
    Candidates, Choices, Chosen, Circuit, Clusters, Coordinate, CutChoice, CutKept, DecidedLevels,
    Decision, Discovery, Drawing, Drawn, DrawnPoint, Found, FrameGapTaken, GapTaken, Group, Limits,
    LoweringRequest, Meeting, Member, NetShape, Objective, Objects, OrderTaken, Owned, Pass,
    Placed, Request, Result as LoweringResult, RoomRequest, RoomTaken, RoomVia, Run, SideTaken,
    ToEdge, Work, cut_choice, failure, lowering_request, refused, result, room_taken,
};
use parameters_rust_proto::ledare::SingleCuts;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::{
    Anchor, Frame, Gap, Object, Owner, Pin as RowPin, Row, Rows, gap, object,
};
use statements_rust_proto::ledare::{
    Ordered, Sided, Spaced, Statement, TwoCuts, ordered, statement, two_cuts,
};

fn runfile(env: &str) -> PathBuf {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let key = std::env::var(env).unwrap_or_else(|_| panic!("env {env} not set"));
    let path = runfiles::rlocation!(r, &key).expect("rlocation");
    assert!(path.exists(), "missing runfile {path:?}");
    path
}

fn temp_dir(tag: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("lower_proxy_test_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_fake_lower(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).expect("write fake lower");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    path
}

fn run_proxy(args: &[String], stdin_bytes: &[u8]) -> std::process::Output {
    let mut child = Command::new(runfile("LOWER_PROXY"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn lower_proxy");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin_bytes)
        .expect("write stdin");
    child.wait_with_output().expect("wait")
}

#[test]
fn passthrough_forwards_bytes_flags_stderr_and_exit_status() {
    let dir = temp_dir("passthrough");
    let record_dir = dir.join("recorded");
    let capture_stdin = dir.join("seen_stdin.bin");
    let capture_args = dir.join("seen_args.txt");

    let ok_lower = write_fake_lower(
        &dir,
        "fake_ok.sh",
        &format!(
            "printf '%s\\n' \"$@\" > '{}'\ncat > '{}'\nprintf 'stdout-bytes'\nprintf 'stderr-note\\n' >&2\nexit 0",
            capture_args.display(),
            capture_stdin.display(),
        ),
    );
    let raw_request = b"arbitrary-unparsed-bytes";
    let out = run_proxy(
        &[
            format!("--real-lower={}", ok_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--".to_string(),
            "--work-limit=12".to_string(),
            "--workers=2".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        raw_request,
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, b"stdout-bytes");
    assert_eq!(out.stderr, b"stderr-note\n");
    assert_eq!(std::fs::read(&capture_stdin).unwrap(), raw_request);
    assert_eq!(
        std::fs::read_to_string(&capture_args).unwrap(),
        "--work-limit=12\n--workers=2\n-\n-\n"
    );
    assert_eq!(
        std::fs::read(record_dir.join("0.request.binpb")).unwrap(),
        raw_request
    );
    assert_eq!(
        std::fs::read_to_string(record_dir.join("0.flags.txt")).unwrap(),
        "--work-limit=12\n--workers=2\n"
    );
    assert_eq!(
        std::fs::read(record_dir.join("0.result.binpb")).unwrap(),
        b"stdout-bytes"
    );

    // Non-zero exit from downstream records request and flags, not result,
    // and preserves stderr and exit code.
    let fail_lower = write_fake_lower(
        &dir,
        "fake_fail.sh",
        "cat >/dev/null\nprintf 'lower failed\\n' >&2\nexit 5",
    );
    let out = run_proxy(
        &[
            format!("--real-lower={}", fail_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        b"second-request",
    );
    assert_eq!(out.status.code(), Some(5));
    assert_eq!(out.stderr, b"lower failed\n");
    assert_eq!(
        std::fs::read(record_dir.join("1.request.binpb")).unwrap(),
        b"second-request"
    );
    assert_eq!(
        std::fs::read_to_string(record_dir.join("1.flags.txt")).unwrap(),
        ""
    );
    assert!(!record_dir.join("1.result.binpb").exists());
}

#[test]
fn rewrites_completion_on_all_four_request_kinds() {
    let dir = temp_dir("rewrite");
    let record_dir = dir.join("recorded");
    let seen_path = dir.join("downstream.binpb");
    let echo_lower = write_fake_lower(
        &dir,
        "fake_echo.sh",
        &format!(
            "cat > '{}'\ncat '{}'",
            seen_path.display(),
            seen_path.display()
        ),
    );

    let rule_req = Request {
        completion: Completion::RULE.into(),
        ..Default::default()
    };
    let cases: [(&str, LoweringRequest); 4] = [
        (
            "first",
            LoweringRequest {
                request: Some(lowering_request::Request::First(Box::new(rule_req.clone()))),
                ..Default::default()
            },
        ),
        (
            "drawing",
            LoweringRequest {
                request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
                    first: MessageField::some(rule_req.clone()),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ),
        (
            "room",
            LoweringRequest {
                request: Some(lowering_request::Request::Room(Box::new(RoomRequest {
                    request: MessageField::some(rule_req.clone()),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ),
        (
            "needed_room",
            LoweringRequest {
                request: Some(lowering_request::Request::NeededRoom(Box::new(rule_req))),
                ..Default::default()
            },
        ),
    ];

    for (index, (tag, req)) in cases.iter().enumerate() {
        let out = run_proxy(
            &[
                format!("--real-lower={}", echo_lower.display()),
                format!("--record-dir={}", record_dir.display()),
                "--completion=reversed".to_string(),
                "--".to_string(),
                "-".to_string(),
                "-".to_string(),
            ],
            &req.encode_to_vec(),
        );
        assert_eq!(out.status.code(), Some(0), "{tag}");
        let seen = LoweringRequest::decode_from_slice(&std::fs::read(&seen_path).unwrap())
            .expect("decode downstream");
        let recorded = LoweringRequest::decode_from_slice(
            &std::fs::read(record_dir.join(format!("{index}.request.binpb"))).unwrap(),
        )
        .expect("decode recorded");
        assert_eq!(seen, recorded, "{tag}");
        let completion = match &seen.request {
            Some(lowering_request::Request::First(r)) => r.completion,
            Some(lowering_request::Request::Drawing(d)) => d.first.completion,
            Some(lowering_request::Request::Room(r)) => r.request.completion,
            Some(lowering_request::Request::NeededRoom(r)) => r.completion,
            None => panic!("{tag}: unset request"),
        };
        assert_eq!(completion, Completion::REVERSED, "{tag}");
    }

    // `--completion=rule` rewrites REVERSED back to RULE.
    let rev_req = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(Request {
            completion: Completion::REVERSED.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let out = run_proxy(
        &[
            format!("--real-lower={}", echo_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--completion=rule".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &rev_req.encode_to_vec(),
    );
    assert_eq!(out.status.code(), Some(0));
    let seen = LoweringRequest::decode_from_slice(&std::fs::read(&seen_path).unwrap())
        .expect("decode downstream");
    let Some(lowering_request::Request::First(r)) = seen.request else {
        panic!("expected First");
    };
    assert_eq!(r.completion, Completion::RULE);
}

#[test]
fn refuses_bad_cli_in_exact_words() {
    let cases: [(&str, Vec<&str>, &str); 12] = [
        (
            "missing_real_lower",
            vec!["--record-dir=/tmp/r", "--", "-", "-"],
            "lower_proxy: missing --real-lower\n",
        ),
        (
            "missing_record_dir",
            vec!["--real-lower=/bin/true", "--", "-", "-"],
            "lower_proxy: missing --record-dir\n",
        ),
        (
            "missing_sep",
            vec!["--real-lower=/bin/true", "--record-dir=/tmp/r"],
            "lower_proxy: missing `--` before lower arguments\n",
        ),
        (
            "unknown_flag",
            vec![
                "--bogus=1",
                "--real-lower=/bin/true",
                "--record-dir=/tmp/r",
                "--",
                "-",
                "-",
            ],
            "lower_proxy: unknown flag --bogus\n",
        ),
        (
            "duplicate_real_lower",
            vec![
                "--real-lower=/bin/true",
                "--real-lower=/bin/false",
                "--record-dir=/tmp/r",
                "--",
                "-",
                "-",
            ],
            "lower_proxy: duplicate flag --real-lower\n",
        ),
        (
            "empty_record_dir",
            vec!["--real-lower=/bin/true", "--record-dir=", "--", "-", "-"],
            "lower_proxy: empty value for --record-dir\n",
        ),
        (
            "bad_completion",
            vec![
                "--real-lower=/bin/true",
                "--record-dir=/tmp/r",
                "--completion=sideways",
                "--",
                "-",
                "-",
            ],
            "lower_proxy: unknown --completion=\"sideways\"\n",
        ),
        (
            "duplicate_rename",
            vec![
                "--real-lower=/bin/true",
                "--record-dir=/tmp/r",
                "--rename=reversed",
                "--rename=reversed",
                "--",
                "-",
                "-",
            ],
            "lower_proxy: duplicate flag --rename\n",
        ),
        (
            "bad_rename",
            vec![
                "--real-lower=/bin/true",
                "--record-dir=/tmp/r",
                "--rename=bogus",
                "--",
                "-",
                "-",
            ],
            "lower_proxy: unknown --rename=\"bogus\"\n",
        ),
        (
            "missing_dash_dash",
            vec!["--real-lower=/bin/true", "--record-dir=/tmp/r", "--", "-"],
            "lower_proxy: lower stand-in takes `[--flag=value ...] - -`, not [\"-\"]\n",
        ),
        (
            "file_args",
            vec![
                "--real-lower=/bin/true",
                "--record-dir=/tmp/r",
                "--",
                "in",
                "out",
            ],
            "lower_proxy: lower stand-in takes `[--flag=value ...] - -`, not [\"in\", \"out\"]\n",
        ),
        (
            "bare_lower_flag",
            vec![
                "--real-lower=/bin/true",
                "--record-dir=/tmp/r",
                "--",
                "--workers",
                "-",
                "-",
            ],
            "lower_proxy: lower stand-in takes `[--flag=value ...] - -`, not [\"--workers\", \"-\", \"-\"]\n",
        ),
    ];

    for (tag, raw_args, expected) in cases {
        let args: Vec<String> = raw_args.into_iter().map(str::to_string).collect();
        let out = run_proxy(&args, b"");
        assert_eq!(out.status.code(), Some(2), "{tag}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), expected, "{tag}");
    }
}

#[test]
fn forwards_child_terminating_signal_including_sigpipe() {
    let dir = temp_dir("signals");
    let record_dir = dir.join("recorded");

    // SIGPIPE (13): Rust ignores SIGPIPE by default, so the proxy must restore
    // SIG_DFL before re-raising it; otherwise it would fall through to exit 1.
    let sigpipe_lower = write_fake_lower(
        &dir,
        "fake_sigpipe.sh",
        "cat >/dev/null\ntrap - PIPE\nkill -PIPE $$",
    );
    let out = run_proxy(
        &[
            format!("--real-lower={}", sigpipe_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        b"sigpipe-request",
    );
    assert_eq!(out.status.code(), None);
    assert_eq!(out.status.signal(), Some(13));
    assert_eq!(
        std::fs::read(record_dir.join("0.request.binpb")).unwrap(),
        b"sigpipe-request"
    );
    assert!(!record_dir.join("0.result.binpb").exists());

    let sigterm_lower = write_fake_lower(&dir, "fake_sigterm.sh", "cat >/dev/null\nkill -TERM $$");
    let out = run_proxy(
        &[
            format!("--real-lower={}", sigterm_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        b"sigterm-request",
    );
    assert_eq!(out.status.code(), None);
    assert_eq!(out.status.signal(), Some(15));
    assert_eq!(
        std::fs::read(record_dir.join("1.request.binpb")).unwrap(),
        b"sigterm-request"
    );
    assert!(!record_dir.join("1.result.binpb").exists());
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn shape_on(layer: &str, net: &str, r: Rect) -> Shape {
    Shape {
        layer: layer.into(),
        rect: MessageField::some(r),
        net: net.into(),
        source: shape::Source::GENERATED.into(),
        ..Default::default()
    }
}

fn row_object(name: &str, r: Rect) -> Object {
    Object {
        name: name.into(),
        rect: MessageField::some(r),
        layers: vec!["m1".into()],
        ..Default::default()
    }
}

/// A build's limits, as a result of the lowering's names them.
fn default_limits() -> Limits {
    Limits {
        work: 50.0,
        conflicts: 100_000,
        budget: 200.0,
        workers: 1,
        ..Default::default()
    }
}

fn write_reply_lower(dir: &Path, name: &str, seen_path: &Path, reply_path: &Path) -> PathBuf {
    write_fake_lower(
        dir,
        name,
        &format!(
            "cat > '{}'\ncat '{}'",
            seen_path.display(),
            reply_path.display()
        ),
    )
}

#[test]
fn rename_reversed_unmaps_draw_contract_fields_and_clears_diagnostic_trace() {
    let dir = temp_dir("rename_contract");
    let record_dir = dir.join("recorded");
    let seen_path = dir.join("downstream.binpb");
    let reply_path = dir.join("reply.binpb");

    let graph = Graph {
        nodes: vec![
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "p_a".into(),
                    source: "native_pin_a".into(),
                    native_area: pin::NativeArea::OFF.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "v_a".into(),
                    bottom: "m1".into(),
                    top: "m2".into(),
                    at: Some("p_a".into()),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "v_z".into(),
                    bottom: "m1".into(),
                    top: "m2".into(),
                    on: MessageField::some(Landing {
                        first: "p_a".into(),
                        second: "b_top".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Boundary(Box::new(Boundary {
                    name: "b_top".into(),
                    layer: "m2".into(),
                    side: boundary::Side::TOP.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        segments: vec![Segment {
            name: "s_main".into(),
            layer: "m2".into(),
            start: "v_a".into(),
            end: "b_top".into(),
            direction: segment::Direction::UP.into(),
            ..Default::default()
        }],
        orders: vec![SpatialOrder {
            direction: spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec!["v_a".into(), "obj_row".into()],
            name: "author_order".into(),
            label: "author_order_label".into(),
            ..Default::default()
        }],
        exports: vec![Export {
            net: "sig".into(),
            segment: "s_main".into(),
            parts: vec!["s_main".into()],
            ..Default::default()
        }],
        correspondences: vec![Correspondence {
            name: "corr".into(),
            pairs: vec![Pair {
                first: "v_a".into(),
                second: "v_z".into(),
                ..Default::default()
            }],
            about: MessageField::some(Pair {
                first: "p_a".into(),
                second: "p_a".into(),
                ..Default::default()
            }),
            transform: correspondence::Transform::MIRROR_X.into(),
            ..Default::default()
        }],
        accesses: vec![NativeAccess {
            name: "acc".into(),
            pin: "p_a".into(),
            landing: "v_a".into(),
            side: native_access::Side::UP.into(),
            envelope: vec!["v_a".into()],
            ..Default::default()
        }],
        spacings: vec![Spacing {
            name: "sp".into(),
            a: vec!["sig".into()],
            b: vec!["vss".into()],
            times: 2,
            label: "sp_label".into(),
            ..Default::default()
        }],
        widths: vec![Width {
            name: "wd".into(),
            nets: vec!["sig".into()],
            nm: 400,
            label: "wd_label".into(),
            ..Default::default()
        }],
        same_metals: vec![SameMetal {
            name: "sm".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: same_metal::Coverage::NONE.into(),
            ..Default::default()
        }],
        withins: vec![Within {
            name: "wi".into(),
            item: "v_a".into(),
            object: "obj_row".into(),
            end: within::End::RIGHT.into(),
            layers: vec!["m1".into()],
            label: "wi_label".into(),
            ..Default::default()
        }],
        distances: vec![Distance {
            name: "di".into(),
            first: "v_a".into(),
            second: "v_z".into(),
            most: 500,
            label: "di_label".into(),
            ..Default::default()
        }],
        ..Default::default()
    };

    let objs = vec![row_object("obj_row", rect(0, 0, 1000, 500))];
    let native_rows = Rows {
        rows: vec![
            Row {
                name: "r_top".into(),
                frame: "f_left".into(),
                ..Default::default()
            },
            Row {
                name: "r_bot".into(),
                frame: "f_left".into(),
                ..Default::default()
            },
        ],
        frames: vec![
            Frame {
                name: "f_left".into(),
                rows: vec!["r_top".into(), "r_bot".into()],
                ..Default::default()
            },
            Frame {
                name: "f_right".into(),
                ..Default::default()
            },
        ],
        pins: vec![RowPin {
            name: "native_pin_a".into(),
            shape: MessageField::some(shape_on("m1", "sig", rect(0, 0, 100, 100))),
            ..Default::default()
        }],
        objects: objs.clone(),
        anchors: vec![
            Anchor {
                name: "native_pin_a".into(),
                row: "r_top".into(),
                ..Default::default()
            },
            Anchor {
                name: "obj_row".into(),
                row: "r_top".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let req = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(Request {
            graph: MessageField::some(graph.clone()),
            objects: MessageField::some(Objects {
                objects: objs.clone(),
                ..Default::default()
            }),
            placed: MessageField::some(Placed {
                native_rows: MessageField::some(native_rows),
                ..Default::default()
            }),
            stated: vec![
                Statement {
                    kind: Some(statement::Kind::SingleCuts(Box::new(SingleCuts {
                        nets: vec!["sig".into()],
                        at: vec!["v_a".into(), "v_z".into()],
                        why: Some("one cut".into()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Statement {
                    kind: Some(statement::Kind::TwoCuts(Box::new(TwoCuts {
                        at: vec!["v_z".into()],
                        along: two_cuts::Axis::X.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Statement {
                    kind: Some(statement::Kind::NoEndPads(Box::new(RelaxationStatement {
                        at: vec!["v_a".into()],
                        why: "no pad".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Statement {
                    kind: Some(statement::Kind::Ordered(Box::new(Ordered {
                        first: "v_a".into(),
                        second: "obj_row".into(),
                        relation: ordered::Relation::LEFT_OF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Statement {
                    kind: Some(statement::Kind::Sided(Box::new(Sided {
                        via: "v_a".into(),
                        other: "existing geometry".into(),
                        layer: "m2".into(),
                        relation: ordered::Relation::BELOW.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            completion: Completion::RULE.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };

    let names = renaming::reversed_names(&graph, &objs);
    let rn = |old: &str| names[old].clone();
    assert!(rn("v_z") < rn("v_a"));

    // Build a renamed `Result::Drawn` carrying both draw-consumed fields and
    // diagnostic trace fields, plus two `choices.sides` entries whose alias
    // order differs from original order (`"existing geometry"` < `rn("obj_row")`
    // vs `"existing geometry"` < `"obj_row"` / reversed two objects).
    let raw_drawn = Drawn {
        // Draw-consumed points and runs — strictly validated and unmapped.
        points: vec![
            DrawnPoint {
                name: rn("v_z"),
                x: 200,
                y: 300,
                ..Default::default()
            },
            DrawnPoint {
                name: rn("v_a"),
                x: 100,
                y: 100,
                ..Default::default()
            },
        ],
        // Diagnostic trace fields — must be cleared by the proxy.
        decided_points: vec![DrawnPoint {
            name: rn("v_a"),
            x: 100,
            y: 100,
            ..Default::default()
        }],
        runs: vec![Run {
            name: rn("s_main"),
            segments: vec![rn("s_main")],
            ..Default::default()
        }],
        access_bounds: vec![AccessBound {
            access: rn("acc"),
            side: access_bound::Side::ABOVE.into(),
            limit: 500,
            ..Default::default()
        }],
        orders: vec![SpatialOrder {
            direction: spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec![rn("v_a"), rn("obj_row")],
            name: "author_order".into(),
            ..Default::default()
        }],
        discovery: MessageField::some(Discovery {
            groups: vec![Group {
                vias: vec![rn("v_z"), rn("v_a")],
                ..Default::default()
            }],
            passes: vec![Found {
                clusters: MessageField::some(Clusters::default()),
                candidates: MessageField::some(Candidates::default()),
                pass: Pass::DRAW.into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        // Shapes: node/segment owners unmapped, synthetic `$`-prefixed fill
        // owners cleared. End rooms: geometry kept, owner cleared.
        shapes: vec![
            Owned {
                owner: rn("s_main"),
                shape: MessageField::some(shape_on("m2", "sig", rect(10, 20, 30, 40))),
                ..Default::default()
            },
            Owned {
                owner: format!("$pad_join:{}:{}", rn("v_a"), rn("v_z")),
                shape: MessageField::some(shape_on("m2", "sig", rect(30, 20, 40, 40))),
                ..Default::default()
            },
        ],
        end_rooms: vec![Owned {
            owner: rn("v_a"),
            shape: MessageField::some(shape_on("m2", "sig", rect(0, 0, 100, 100))),
            ..Default::default()
        }],
        // Pass-through fields (no routing names).
        pins: vec![NetShape {
            net: "sig".into(),
            shape: MessageField::some(shape_on("m2", "sig", rect(10, 40, 30, 50))),
            ..Default::default()
        }],
        meeting: vec![Meeting {
            side: port::Edge::TOP.into(),
            shape: MessageField::some(shape_on("m2", "sig", rect(10, 40, 30, 50))),
            ..Default::default()
        }],
        kept: vec![Statement {
            kind: Some(statement::Kind::Spaced(Box::new(Spaced {
                a: vec!["sig".into()],
                b: vec!["vss".into()],
                times: 2,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        constraints: 17,
        objective: MessageField::some(Objective {
            wire_length: 1200,
            ..Default::default()
        }),
        decided: MessageField::some(DecidedLevels {
            wire_length: 1200,
            bounded_edges: 400,
            ..Default::default()
        }),
        work: MessageField::some(Work::default()),
        // Draw-consumed fields — strictly validated and unmapped.
        to_edges: vec![ToEdge {
            segment: rn("s_main"),
            side: port::Edge::TOP.into(),
            shape: MessageField::some(shape_on("m2", "sig", rect(10, 20, 30, 40))),
            ..Default::default()
        }],
        cuts_kept: vec![CutKept {
            choice: rn("v_z"),
            why: "the solve finds no room for a second cut".into(),
            ..Default::default()
        }],
        vias_found: vec![rn("v_z"), rn("v_a")],
        named_cuts: vec![
            NamedCut {
                via: rn("v_z"),
                cut: MessageField::some(shape_on("via1", "sig", rect(50, 50, 60, 60))),
                ..Default::default()
            },
            NamedCut {
                via: rn("v_a"),
                cut: MessageField::some(shape_on("via1", "sig", rect(10, 10, 20, 20))),
                ..Default::default()
            },
        ],
        orders_found: vec![Statement {
            kind: Some(statement::Kind::Ordered(Box::new(Ordered {
                first: rn("v_a"),
                second: rn("obj_row"),
                relation: ordered::Relation::LEFT_OF.into(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        choices: MessageField::some(Choices {
            rooms: vec![RoomTaken {
                choice: rn("v_z"),
                vias: vec![
                    RoomVia {
                        via: rn("v_a"),
                        net: "sig".into(),
                        cuts: vec!["via1".into()],
                        ..Default::default()
                    },
                    RoomVia {
                        via: rn("v_z"),
                        net: "sig".into(),
                        cuts: vec!["via1".into()],
                        ..Default::default()
                    },
                ],
                way: cut_choice::Way::ONE_CUT.into(),
                mode: room_taken::Mode::AUTO.into(),
                free: rn("v_z"),
                stated: false,
                ..Default::default()
            }],
            orders: vec![OrderTaken {
                order: MessageField::some(Ordered {
                    first: rn("v_a"),
                    second: rn("obj_row"),
                    relation: ordered::Relation::LEFT_OF.into(),
                    ..Default::default()
                }),
                open: true,
                stated: false,
                ..Default::default()
            }],
            // Intentionally in non-canonical original order (`v_z` before `v_a`,
            // and `obj_row` before `"existing geometry"`).
            sides: vec![
                SideTaken {
                    via: rn("v_z"),
                    layer: "m2".into(),
                    other: rn("obj_row"),
                    relation: ordered::Relation::LEFT_OF.into(),
                    ..Default::default()
                },
                SideTaken {
                    via: rn("v_a"),
                    layer: "m2".into(),
                    other: rn("obj_row"),
                    relation: ordered::Relation::ABOVE.into(),
                    ..Default::default()
                },
                SideTaken {
                    via: rn("v_a"),
                    layer: "m2".into(),
                    other: "existing geometry".into(),
                    relation: ordered::Relation::BELOW.into(),
                    ..Default::default()
                },
            ],
            gaps: vec![GapTaken {
                upper: "r_top".into(),
                lower: "r_bot".into(),
                frame: "f_left".into(),
                nm: 1000,
                stated: MessageField::some(Gap {
                    gap: Some(gap::Gap::AtLeast(0)),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            frame_gaps: vec![FrameGapTaken {
                left: "f_left".into(),
                right: "f_right".into(),
                nm: 2000,
                stated: MessageField::some(Gap {
                    gap: Some(gap::Gap::Nm(2000)),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let reply = LoweringResult {
        result: Some(result::Result::Drawn(Box::new(raw_drawn))),
        limits: MessageField::some(default_limits()),
        ..Default::default()
    };
    std::fs::write(&reply_path, reply.encode_to_vec()).unwrap();
    let fake_lower = write_reply_lower(&dir, "fake_lower.sh", &seen_path, &reply_path);

    let out = run_proxy(
        &[
            format!("--real-lower={}", fake_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--completion=reversed".to_string(),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &req.encode_to_vec(),
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Downstream request got reversed names, preserved pin sources and diagnostic labels.
    let seen = LoweringRequest::decode_from_slice(&std::fs::read(&seen_path).unwrap()).unwrap();
    let Some(lowering_request::Request::First(seen_first)) = seen.request else {
        panic!("expected First");
    };
    assert_eq!(seen_first.completion, Completion::REVERSED);
    let seen_graph = seen_first.graph.as_option().unwrap();
    assert_eq!(seen_graph.spacings[0].label, "sp_label");
    assert_eq!(seen_graph.widths[0].label, "wd_label");
    assert_eq!(seen_graph.withins[0].label, "wi_label");
    assert_eq!(seen_graph.distances[0].label, "di_label");
    let seen_rows = seen_first.placed.native_rows.as_option().unwrap();
    assert_eq!(seen_rows.pins[0].name, "native_pin_a");
    assert_eq!(seen_rows.objects[0].name, rn("obj_row"));
    assert_eq!(seen_rows.anchors[0].name, "native_pin_a");
    assert_eq!(seen_rows.anchors[1].name, rn("obj_row"));

    // Decoded stdout passes `messages::drawn_of_message` (the exact decoder `draw` uses).
    let unmapped = LoweringResult::decode_from_slice(&out.stdout).unwrap();
    let Some(result::Result::Drawn(d)) = unmapped.result else {
        panic!("expected Drawn");
    };
    messages::drawn_of_message(&d).expect("unmapped Drawn must pass messages::drawn_of_message");

    // 1. Cleared diagnostic fields are empty (discovery kept set and empty).
    assert!(d.decided_points.is_empty());
    assert!(d.access_bounds.is_empty());
    assert!(d.orders.is_empty());
    assert!(d.discovery.is_set());
    assert_eq!(d.discovery.as_option().unwrap(), &Discovery::default());
    assert_eq!(d.end_rooms.len(), 1);
    assert_eq!(d.end_rooms[0].owner, "");

    // 2. Consumed fields are strictly unmapped; points re-sorted to original
    //    order, runs and node/segment shape owners unmapped, synthetic fill
    //    owners cleared, room keys mapped bijectively (`rn("v_z") -> "v_z"`),
    //    and `choices.sides` canonicalized by original names.
    assert_eq!(
        d.points
            .iter()
            .map(|p| (p.name.as_str(), p.x, p.y))
            .collect::<Vec<_>>(),
        vec![("v_a", 100, 100), ("v_z", 200, 300)]
    );
    assert_eq!(d.runs.len(), 1);
    assert_eq!(d.runs[0].name, "s_main");
    assert_eq!(d.runs[0].segments, vec!["s_main"]);
    assert_eq!(d.shapes.len(), 2);
    assert_eq!(d.shapes[0].owner, "s_main");
    assert_eq!(
        d.shapes[0]
            .shape
            .as_option()
            .unwrap()
            .rect
            .as_option()
            .unwrap(),
        &rect(10, 20, 30, 40)
    );
    assert_eq!(d.shapes[1].owner, "");
    assert_eq!(
        d.shapes[1]
            .shape
            .as_option()
            .unwrap()
            .rect
            .as_option()
            .unwrap(),
        &rect(30, 20, 40, 40)
    );
    assert_eq!(d.vias_found, vec!["v_a", "v_z"]);
    assert_eq!(
        d.named_cuts
            .iter()
            .map(|c| c.via.as_str())
            .collect::<Vec<_>>(),
        vec!["v_a", "v_z"]
    );
    assert_eq!(d.to_edges[0].segment, "s_main");
    assert_eq!(d.cuts_kept[0].choice, "v_z");
    let Some(statement::Kind::Ordered(ord)) = &d.orders_found[0].kind else {
        panic!("expected Ordered");
    };
    assert_eq!(
        (ord.first.as_str(), ord.second.as_str()),
        ("v_a", "obj_row")
    );

    let choices = d.choices.as_option().unwrap();
    assert_eq!(choices.rooms[0].choice, "v_z");
    assert_eq!(choices.rooms[0].free, "v_z");
    assert_eq!(
        choices.rooms[0]
            .vias
            .iter()
            .map(|v| v.via.as_str())
            .collect::<Vec<_>>(),
        vec!["v_a", "v_z"]
    );
    assert_eq!(
        choices
            .sides
            .iter()
            .map(|s| (s.via.as_str(), s.other.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("v_a", "existing geometry"),
            ("v_a", "obj_row"),
            ("v_z", "obj_row"),
        ]
    );
    assert_eq!(choices.gaps[0].frame, "f_left");
    assert_eq!(choices.frame_gaps[0].left, "f_left");
    assert_eq!(choices.frame_gaps[0].right, "f_right");

    // 3. Unexpected statement kind in `kept` is refused loudly.
    let bad_kept_reply = LoweringResult {
        result: Some(result::Result::Drawn(Box::new(Drawn {
            kept: vec![Statement {
                kind: Some(statement::Kind::Ordered(Box::new(Ordered {
                    first: rn("v_a"),
                    second: rn("obj_row"),
                    relation: ordered::Relation::LEFT_OF.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            discovery: MessageField::some(Discovery::default()),
            objective: MessageField::some(Objective::default()),
            work: MessageField::some(Work::default()),
            choices: MessageField::some(Choices::default()),
            ..Default::default()
        }))),
        limits: MessageField::some(default_limits()),
        ..Default::default()
    };
    let bad_reply_path = dir.join("bad_kept.binpb");
    std::fs::write(&bad_reply_path, bad_kept_reply.encode_to_vec()).unwrap();
    let bad_lower = write_reply_lower(&dir, "bad_kept.sh", &seen_path, &bad_reply_path);
    let bad_out = run_proxy(
        &[
            format!("--real-lower={}", bad_lower.display()),
            format!("--record-dir={}", dir.join("bad_kept_rec").display()),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &req.encode_to_vec(),
    );
    assert_eq!(bad_out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&bad_out.stderr).contains("drawn.kept[0]"),
        "stderr: {}",
        String::from_utf8_lossy(&bad_out.stderr)
    );
}

#[test]
fn rename_reversed_handles_two_round_decision_to_drawing_and_room_requests() {
    let dir = temp_dir("rename_multi_round");
    let record_dir = dir.join("recorded");
    let graph = Graph {
        nodes: vec![
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "v_a".into(),
                    bottom: "m1".into(),
                    top: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "v_b".into(),
                    bottom: "m1".into(),
                    top: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let base_rows = Rows {
        objects: vec![row_object("obj_1", rect(0, 0, 100, 100))],
        ..Default::default()
    };
    let names = renaming::reversed_names(&graph, &base_rows.objects);
    let rn = |old: &str| names[old].clone();

    let first_req = Request {
        graph: MessageField::some(graph),
        objects: MessageField::some(Objects {
            objects: base_rows.objects.clone(),
            ..Default::default()
        }),
        placed: MessageField::some(Placed {
            native_rows: MessageField::some(base_rows.clone()),
            ..Default::default()
        }),
        ..Default::default()
    };

    // Round 1 returns `Decision` in renamed names — passed through unchanged.
    let decision = Decision {
        choices: vec![CutChoice {
            name: rn("v_b"),
            members: vec![
                Member {
                    via: rn("v_a"),
                    cuts: vec!["via1".into()],
                    ..Default::default()
                },
                Member {
                    via: rn("v_b"),
                    cuts: vec!["via1".into()],
                    ..Default::default()
                },
            ],
            free: rn("v_b"),
            ..Default::default()
        }],
        chosen: vec![Chosen {
            choice: rn("v_b"),
            option: 0,
            ..Default::default()
        }],
        point: vec![Coordinate {
            variable: format!("{}.x", rn("v_a")),
            value: 100,
            ..Default::default()
        }],
        ..Default::default()
    };
    let r1_seen = dir.join("r1.seen.binpb");
    let r1_reply = dir.join("r1.reply.binpb");
    std::fs::write(
        &r1_reply,
        LoweringResult {
            result: Some(result::Result::Decision(Box::new(decision.clone()))),
            limits: MessageField::some(default_limits()),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let r1_lower = write_reply_lower(&dir, "r1.sh", &r1_seen, &r1_reply);
    let out1 = run_proxy(
        &[
            format!("--real-lower={}", r1_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &LoweringRequest {
            request: Some(lowering_request::Request::First(Box::new(
                first_req.clone(),
            ))),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    assert_eq!(out1.status.code(), Some(0));
    let dec_out = LoweringResult::decode_from_slice(&out1.stdout).unwrap();
    let Some(result::Result::Decision(passed_decision)) = dec_out.result else {
        panic!("expected Decision passthrough");
    };
    assert_eq!(*passed_decision, decision);

    // Round 2 sends `Drawing` with round 1's `decision` and moved `native_rows`.
    let r2_seen = dir.join("r2.seen.binpb");
    let r2_reply = dir.join("r2.reply.binpb");
    std::fs::write(
        &r2_reply,
        LoweringResult {
            result: Some(result::Result::Drawn(Box::new(Drawn {
                vias_found: vec![rn("v_b"), rn("v_a")],
                discovery: MessageField::some(Discovery::default()),
                objective: MessageField::some(Objective::default()),
                work: MessageField::some(Work::default()),
                choices: MessageField::some(Choices {
                    rooms: vec![RoomTaken {
                        choice: rn("v_b"),
                        vias: vec![
                            RoomVia {
                                via: rn("v_a"),
                                net: "a".into(),
                                cuts: vec!["via1".into()],
                                ..Default::default()
                            },
                            RoomVia {
                                via: rn("v_b"),
                                net: "a".into(),
                                cuts: vec!["via1".into()],
                                ..Default::default()
                            },
                        ],
                        way: cut_choice::Way::X.into(),
                        mode: room_taken::Mode::AUTO.into(),
                        free: rn("v_b"),
                        stated: false,
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            limits: MessageField::some(default_limits()),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let r2_lower = write_reply_lower(&dir, "r2.sh", &r2_seen, &r2_reply);
    let out2 = run_proxy(
        &[
            format!("--real-lower={}", r2_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &LoweringRequest {
            request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
                first: MessageField::some(first_req.clone()),
                decision: MessageField::some(*passed_decision),
                native_rows: MessageField::some(base_rows),
                ..Default::default()
            }))),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    assert_eq!(
        out2.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out2.stderr)
    );
    let seen2 = LoweringRequest::decode_from_slice(&std::fs::read(&r2_seen).unwrap()).unwrap();
    let Some(lowering_request::Request::Drawing(seen_drawing)) = seen2.request else {
        panic!("expected Drawing");
    };
    assert_eq!(seen_drawing.decision.as_option().unwrap(), &decision);
    assert_eq!(
        seen_drawing.native_rows.as_option().unwrap().objects[0].name,
        rn("obj_1")
    );
    let drawn2 = LoweringResult::decode_from_slice(&out2.stdout).unwrap();
    let Some(result::Result::Drawn(d2)) = drawn2.result else {
        panic!("expected Drawn");
    };
    assert_eq!(d2.vias_found, vec!["v_a", "v_b"]);
    assert_eq!(d2.choices.as_option().unwrap().rooms[0].choice, "v_b");

    // `Room` and `NeededRoom` rename their embedded `Request` and pass `Room` through.
    let room_seen = dir.join("room.seen.binpb");
    let room_reply = dir.join("room.reply.binpb");
    std::fs::write(
        &room_reply,
        LoweringResult {
            result: Some(result::Result::Room(Box::default())),
            limits: MessageField::some(default_limits()),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let room_lower = write_reply_lower(&dir, "room.sh", &room_seen, &room_reply);
    for (tag, lr) in [
        (
            "room",
            LoweringRequest {
                request: Some(lowering_request::Request::Room(Box::new(RoomRequest {
                    request: MessageField::some(first_req.clone()),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ),
        (
            "needed_room",
            LoweringRequest {
                request: Some(lowering_request::Request::NeededRoom(Box::new(
                    first_req.clone(),
                ))),
                ..Default::default()
            },
        ),
    ] {
        let out = run_proxy(
            &[
                format!("--real-lower={}", room_lower.display()),
                format!("--record-dir={}", record_dir.display()),
                "--rename=reversed".to_string(),
                "--".to_string(),
                "-".to_string(),
                "-".to_string(),
            ],
            &lr.encode_to_vec(),
        );
        assert_eq!(out.status.code(), Some(0), "{tag}");
        let seen = LoweringRequest::decode_from_slice(&std::fs::read(&room_seen).unwrap()).unwrap();
        let seen_first = match seen.request {
            Some(lowering_request::Request::Room(r)) => r.request.into_option().unwrap(),
            Some(lowering_request::Request::NeededRoom(r)) => *r,
            other => panic!("{tag}: unexpected {other:?}"),
        };
        assert_eq!(
            renaming::node_name(&seen_first.graph.nodes[0]),
            rn("v_a"),
            "{tag}"
        );
    }
}

fn gf180_pdk() -> Pdk {
    let pdk_bytes = std::fs::read(runfile("GF180MCUD")).expect("read gf180mcuD");
    Pdk::decode_from_slice(&pdk_bytes).expect("decode gf180mcuD")
}

fn run_real_lower(req_bytes: &[u8]) -> LoweringResult {
    let real_lower = runfile("LOWER");
    let mut child = Command::new(&real_lower)
        .args(["-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn real lower");
    child.stdin.take().unwrap().write_all(req_bytes).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "direct lower stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    LoweringResult::decode_from_slice(&out.stdout).expect("decode direct Result")
}

fn run_proxied_real_lower(record_dir: &Path, req_bytes: &[u8]) -> LoweringResult {
    let real_lower = runfile("LOWER");
    let out = run_proxy(
        &[
            format!("--real-lower={}", real_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        req_bytes,
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "proxy stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    LoweringResult::decode_from_slice(&out.stdout).expect("decode proxied Result")
}

fn shape_multiset(owned: &[Owned]) -> BTreeMap<Vec<u8>, usize> {
    let mut counts = BTreeMap::new();
    for o in owned {
        let bytes = o.shape.as_option().expect("shape set").encode_to_vec();
        *counts.entry(bytes).or_insert(0) += 1;
    }
    counts
}

fn owned_shape_multiset(owned: &[Owned]) -> BTreeMap<(String, Vec<u8>), usize> {
    let mut counts = BTreeMap::new();
    for o in owned {
        let owner = if o.owner.starts_with('$') {
            String::new()
        } else {
            o.owner.clone()
        };
        let bytes = o.shape.as_option().expect("shape set").encode_to_vec();
        *counts.entry((owner, bytes)).or_insert(0) += 1;
    }
    counts
}

fn canonical_sides(sides: &[SideTaken]) -> Vec<SideTaken> {
    let mut sorted = sides.to_vec();
    sorted.sort_by(|a, b| {
        (
            a.via.as_str(),
            a.layer.as_str(),
            a.other.as_str(),
            a.shape,
            a.relation.to_i32(),
        )
            .cmp(&(
                b.via.as_str(),
                b.layer.as_str(),
                b.other.as_str(),
                b.shape,
                b.relation.to_i32(),
            ))
    });
    sorted
}

/// Asserts that `proxied` obeys the `--rename=reversed` draw contract and
/// matches `direct` across all geometry, pass-through, and draw-consumed
/// fields:
/// - passes `messages::drawn_of_message`,
/// - cleared diagnostic trace fields (`decided_points`, `access_bounds`,
///   `orders`, `discovery`, `end_rooms[*].owner`) and synthetic `$`-prefixed
///   `shapes[*].owner` fill labels are empty,
/// - `points`, `runs`, `shapes` (including unmapped node/segment owners),
///   `end_rooms`, `pins`, `meeting`, `kept`, `to_edges`, `vias_found`,
///   `named_cuts`, `orders_found`, `constraints`, `objective`, `decided`,
///   `choices.orders`, `choices.gaps`, `choices.frame_gaps`, and canonicalized
///   `choices.sides` match `direct` identically,
/// - `choices.rooms` and `cuts_kept` match room memberships, ways, modes,
///   `stated` flags, free-group partition, and `why` strings (allowing
///   bijectively unmapped room/free representatives).
fn assert_draw_contract_matches_direct(proxied: &Drawn, direct: &Drawn) {
    messages::drawn_of_message(proxied)
        .expect("proxied Drawn must pass messages::drawn_of_message");

    // Cleared diagnostic trace & synthetic owners.
    assert!(proxied.decided_points.is_empty());
    assert!(proxied.access_bounds.is_empty());
    assert!(proxied.orders.is_empty());
    assert!(proxied.discovery.is_set());
    assert_eq!(
        proxied.discovery.as_option().unwrap(),
        &Discovery::default()
    );
    assert!(proxied.shapes.iter().all(|o| !o.owner.starts_with('$')));
    assert!(proxied.end_rooms.iter().all(|o| o.owner.is_empty()));

    // Geometry and pass-throughs.
    assert_eq!(proxied.points, direct.points);
    assert_eq!(proxied.runs, direct.runs);
    assert_eq!(
        owned_shape_multiset(&proxied.shapes),
        owned_shape_multiset(&direct.shapes)
    );
    assert_eq!(
        shape_multiset(&proxied.end_rooms),
        shape_multiset(&direct.end_rooms)
    );
    assert_eq!(proxied.pins, direct.pins);
    assert_eq!(proxied.meeting, direct.meeting);
    assert_eq!(proxied.kept, direct.kept);
    assert_eq!(proxied.constraints, direct.constraints);
    assert_eq!(proxied.objective, direct.objective);
    assert_eq!(proxied.decided, direct.decided);

    // Draw-consumed direct-equality fields.
    assert_eq!(proxied.to_edges, direct.to_edges);
    assert_eq!(proxied.vias_found, direct.vias_found);
    assert_eq!(proxied.named_cuts, direct.named_cuts);
    assert_eq!(proxied.orders_found, direct.orders_found);

    // Choices.
    let pc = proxied.choices.as_option().expect("proxied choices");
    let dc = direct.choices.as_option().expect("direct choices");
    assert_eq!(pc.orders, dc.orders);
    assert_eq!(pc.gaps, dc.gaps);
    assert_eq!(pc.frame_gaps, dc.frame_gaps);
    assert_eq!(
        pc.sides,
        canonical_sides(&pc.sides),
        "proxied sides not canonical"
    );
    assert_eq!(pc.sides, canonical_sides(&dc.sides));

    assert_eq!(pc.rooms.len(), dc.rooms.len());
    let mut proxied_free_groups: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    let mut direct_free_groups: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    let mut proxied_room_vias: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut direct_room_vias: HashMap<&str, Vec<&str>> = HashMap::new();
    for (pr, dr) in pc.rooms.iter().zip(dc.rooms.iter()) {
        assert_eq!(pr.vias, dr.vias);
        assert_eq!(pr.way, dr.way);
        assert_eq!(pr.mode, dr.mode);
        assert_eq!(pr.stated, dr.stated);
        assert_eq!(pr.free.is_empty(), dr.free.is_empty());
        let pv: Vec<&str> = pr.vias.iter().map(|v| v.via.as_str()).collect();
        let dv: Vec<&str> = dr.vias.iter().map(|v| v.via.as_str()).collect();
        proxied_room_vias.insert(pr.choice.as_str(), pv.clone());
        direct_room_vias.insert(dr.choice.as_str(), dv.clone());
        if !pr.free.is_empty() {
            proxied_free_groups
                .entry(pr.free.as_str())
                .or_default()
                .extend(pv);
            direct_free_groups
                .entry(dr.free.as_str())
                .or_default()
                .extend(dv);
        }
    }
    let proxied_partition: BTreeSet<BTreeSet<&str>> = proxied_free_groups.into_values().collect();
    let direct_partition: BTreeSet<BTreeSet<&str>> = direct_free_groups.into_values().collect();
    assert_eq!(proxied_partition, direct_partition);

    let proxied_kept: Vec<(Vec<&str>, &str)> = proxied
        .cuts_kept
        .iter()
        .map(|k| (proxied_room_vias[k.choice.as_str()].clone(), k.why.as_str()))
        .collect();
    let direct_kept: Vec<(Vec<&str>, &str)> = direct
        .cuts_kept
        .iter()
        .map(|k| (direct_room_vias[k.choice.as_str()].clone(), k.why.as_str()))
        .collect();
    assert_eq!(proxied_kept, direct_kept);
}

/// Real `gf180mcuD` request exercising BOTH:
/// - a split `single_cuts` mirror pair `{v_alpha, v_zeta}` (two singleton
///   rooms sharing `free`, plus `vias_found` and `named_cuts`), and
/// - an unsplit mirror pair `{v_beta, v_omega}` (one real 2-via mirror room
///   whose renamed `choice`/`free` is `rn("v_omega") < rn("v_beta")`).
fn gf180_pair_request() -> Request {
    let pin_shapes = [
        ("src_a_bot", "m1", "a", rect(0, 0, 1200, 1200)),
        ("src_a_top", "m2", "a", rect(0, 4000, 1200, 5200)),
        ("src_b_bot", "m1", "b", rect(4400, 0, 5600, 1200)),
        ("src_b_top", "m2", "b", rect(4400, 4000, 5600, 5200)),
        ("src_c_bot", "m1", "c", rect(10000, 0, 11200, 1200)),
        ("src_c_top", "m2", "c", rect(10000, 4000, 11200, 5200)),
        ("src_d_bot", "m1", "d", rect(14400, 0, 15600, 1200)),
        ("src_d_top", "m2", "d", rect(14400, 4000, 15600, 5200)),
    ];
    Request {
        rules: MessageField::some(gf180_pdk()),
        circuit: MessageField::some(Circuit {
            name: "pairs".into(),
            module: MessageField::some(Module {
                name: "pairs".into(),
                ports: ["a", "b", "c", "d"]
                    .into_iter()
                    .map(|name| Port {
                        name: name.into(),
                        ..Default::default()
                    })
                    .collect(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["a", "b", "c", "d"]
                        .into_iter()
                        .map(str::to_string)
                        .collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            }),
            ..Default::default()
        }),
        stated: vec![Statement {
            kind: Some(statement::Kind::SingleCuts(Box::new(SingleCuts {
                nets: vec!["a".into(), "b".into()],
                at: vec!["v_alpha".into(), "v_zeta".into()],
                why: Some("keep split pair at one cut".into()),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        placed: MessageField::some(Placed {
            shapes: pin_shapes
                .iter()
                .map(|(_, layer, net, r)| shape_on(layer, net, r.clone()))
                .collect(),
            extent: MessageField::some(rect(0, 0, 15600, 5200)),
            ..Default::default()
        }),
        pins: pin_shapes
            .iter()
            .map(|(name, layer, net, r)| RowPin {
                name: (*name).into(),
                shape: MessageField::some(shape_on(layer, net, r.clone())),
                ..Default::default()
            })
            .collect(),
        graph: MessageField::some(Graph {
            nodes: vec![
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_alpha_bot".into(),
                        source: "src_a_bot".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_alpha_top".into(),
                        source: "src_a_top".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_zeta_bot".into(),
                        source: "src_b_bot".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_zeta_top".into(),
                        source: "src_b_top".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_beta_bot".into(),
                        source: "src_c_bot".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_beta_top".into(),
                        source: "src_c_top".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_omega_bot".into(),
                        source: "src_d_bot".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_omega_top".into(),
                        source: "src_d_top".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Via(Box::new(Via {
                        name: "v_alpha".into(),
                        bottom: "m1".into(),
                        top: "m2".into(),
                        at: Some("p_alpha_bot".into()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Via(Box::new(Via {
                        name: "v_zeta".into(),
                        bottom: "m1".into(),
                        top: "m2".into(),
                        at: Some("p_zeta_bot".into()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Via(Box::new(Via {
                        name: "v_beta".into(),
                        bottom: "m1".into(),
                        top: "m2".into(),
                        at: Some("p_beta_bot".into()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Via(Box::new(Via {
                        name: "v_omega".into(),
                        bottom: "m1".into(),
                        top: "m2".into(),
                        at: Some("p_omega_bot".into()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            segments: vec![
                Segment {
                    name: "s_alpha".into(),
                    layer: "m2".into(),
                    start: "v_alpha".into(),
                    end: "p_alpha_top".into(),
                    direction: segment::Direction::UP.into(),
                    ..Default::default()
                },
                Segment {
                    name: "s_zeta".into(),
                    layer: "m2".into(),
                    start: "v_zeta".into(),
                    end: "p_zeta_top".into(),
                    direction: segment::Direction::UP.into(),
                    ..Default::default()
                },
                Segment {
                    name: "s_beta".into(),
                    layer: "m2".into(),
                    start: "v_beta".into(),
                    end: "p_beta_top".into(),
                    direction: segment::Direction::UP.into(),
                    ..Default::default()
                },
                Segment {
                    name: "s_omega".into(),
                    layer: "m2".into(),
                    start: "v_omega".into(),
                    end: "p_omega_top".into(),
                    direction: segment::Direction::UP.into(),
                    ..Default::default()
                },
            ],
            correspondences: vec![
                Correspondence {
                    name: "mirror_split".into(),
                    pairs: vec![Pair {
                        first: "v_alpha".into(),
                        second: "v_zeta".into(),
                        ..Default::default()
                    }],
                    about: MessageField::some(Pair {
                        first: "p_alpha_bot".into(),
                        second: "p_zeta_bot".into(),
                        ..Default::default()
                    }),
                    transform: correspondence::Transform::MIRROR_X.into(),
                    ..Default::default()
                },
                Correspondence {
                    name: "mirror_unsplit".into(),
                    pairs: vec![Pair {
                        first: "v_beta".into(),
                        second: "v_omega".into(),
                        ..Default::default()
                    }],
                    about: MessageField::some(Pair {
                        first: "p_beta_bot".into(),
                        second: "p_omega_bot".into(),
                        ..Default::default()
                    }),
                    transform: correspondence::Transform::MIRROR_X.into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        completion: Completion::RULE.into(),
        ..Default::default()
    }
}

#[test]
fn rename_reversed_end_to_end_with_real_lower() {
    let dir = temp_dir("rename_real_lower");
    let record_dir = dir.join("recorded");
    let req_bytes = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(
            gf180_pair_request(),
        ))),
        ..Default::default()
    }
    .encode_to_vec();

    let direct_r = run_real_lower(&req_bytes);
    let Some(result::Result::Drawn(direct_drawn)) = direct_r.result else {
        panic!("direct lower did not return Drawn: {:?}", direct_r.result);
    };
    let Some(result::Result::Drawn(proxied_drawn)) =
        run_proxied_real_lower(&record_dir, &req_bytes).result
    else {
        panic!("proxy did not return Drawn");
    };

    // Recorded request & result used reversed `n<6 digits>` tokens.
    let recorded_req = LoweringRequest::decode_from_slice(
        &std::fs::read(record_dir.join("0.request.binpb")).unwrap(),
    )
    .unwrap();
    let Some(lowering_request::Request::First(rec_first)) = recorded_req.request else {
        panic!("recorded First");
    };
    let rec_names: Vec<&str> = rec_first
        .graph
        .nodes
        .iter()
        .map(renaming::node_name)
        .collect();
    assert!(
        rec_names.iter().all(|n| n.starts_with('n') && n.len() == 7),
        "expected reversed tokens in recorded request, got {rec_names:?}"
    );
    let recorded_res = LoweringResult::decode_from_slice(
        &std::fs::read(record_dir.join("0.result.binpb")).unwrap(),
    )
    .unwrap();
    let Some(result::Result::Drawn(rec_drawn)) = recorded_res.result else {
        panic!("recorded Drawn");
    };
    assert_eq!(rec_drawn.vias_found.len(), 2);
    assert!(rec_drawn.vias_found.iter().all(|v| v.starts_with('n')));

    assert_draw_contract_matches_direct(&proxied_drawn, &direct_drawn);

    // Bijective room keys: in the renamed namespace `rn("v_omega") < rn("v_beta")`
    // and `rn("v_zeta") < rn("v_alpha")`, so the proxy unmaps them bijectively
    // back to `"v_omega"` and `"v_zeta"` without applying a least-via rule.
    let rooms = &proxied_drawn.choices.as_option().unwrap().rooms;
    assert_eq!(
        rooms
            .iter()
            .map(|r| (
                r.choice.as_str(),
                r.vias.iter().map(|v| v.via.as_str()).collect::<Vec<_>>(),
                r.free.as_str(),
                r.stated,
            ))
            .collect::<Vec<_>>(),
        vec![
            ("v_omega", vec!["v_beta", "v_omega"], "v_omega", false),
            ("v_alpha", vec!["v_alpha"], "v_zeta", true),
            ("v_zeta", vec!["v_zeta"], "v_zeta", true),
        ]
    );
}

fn build_two_row_widening_rows(upper_offset: i64, row_frame: &str) -> Rows {
    let lower_pin = shape_on("m1", "a", rect(200, 100, 800, 500));
    let upper_pin = shape_on(
        "m2",
        "a",
        rect(200, upper_offset + 100, 800, upper_offset + 500),
    );
    let mid_left = shape_on("m2", "b", rect(1400, 100, 2000, 500));
    let mid_right = shape_on("m2", "b", rect(3200, 100, 3800, 500));
    let upper_env = rect(0, upper_offset, 4000, upper_offset + 600);
    let lower_env = rect(0, 0, 4000, 600);
    Rows {
        rows: vec![
            Row {
                name: "upper".into(),
                frame: row_frame.into(),
                offset: upper_offset,
                envelope: MessageField::some(upper_env.clone()),
                ..Default::default()
            },
            Row {
                name: "lower".into(),
                frame: row_frame.into(),
                offset: 0,
                envelope: MessageField::some(lower_env.clone()),
                ..Default::default()
            },
        ],
        pins: vec![
            RowPin {
                name: "upper.pin_a".into(),
                shape: MessageField::some(upper_pin.clone()),
                ..Default::default()
            },
            RowPin {
                name: "lower.pin_a".into(),
                shape: MessageField::some(lower_pin.clone()),
                ..Default::default()
            },
            RowPin {
                name: "lower.pin_bl".into(),
                shape: MessageField::some(mid_left.clone()),
                ..Default::default()
            },
            RowPin {
                name: "lower.pin_br".into(),
                shape: MessageField::some(mid_right.clone()),
                ..Default::default()
            },
        ],
        objects: vec![
            Object {
                name: "upper.bound".into(),
                rect: MessageField::some(upper_env),
                layers: vec!["m1".into(), "m2".into()],
                row: "upper".into(),
                role: object::Role::BOUND.into(),
                ..Default::default()
            },
            Object {
                name: "lower.bound".into(),
                rect: MessageField::some(lower_env),
                layers: vec!["m1".into(), "m2".into()],
                row: "lower".into(),
                role: object::Role::BOUND.into(),
                ..Default::default()
            },
        ],
        anchors: vec![
            Anchor {
                name: "upper.pin_a".into(),
                row: "upper".into(),
                ..Default::default()
            },
            Anchor {
                name: "lower.pin_a".into(),
                row: "lower".into(),
                ..Default::default()
            },
            Anchor {
                name: "lower.pin_bl".into(),
                row: "lower".into(),
                ..Default::default()
            },
            Anchor {
                name: "lower.pin_br".into(),
                row: "lower".into(),
                ..Default::default()
            },
            Anchor {
                name: "upper.bound".into(),
                row: "upper".into(),
                ..Default::default()
            },
            Anchor {
                name: "lower.bound".into(),
                row: "lower".into(),
                ..Default::default()
            },
        ],
        owners: vec![
            Owner {
                shape: 0,
                row: "upper".into(),
                ..Default::default()
            },
            Owner {
                shape: 1,
                row: "lower".into(),
                ..Default::default()
            },
            Owner {
                shape: 2,
                row: "lower".into(),
                ..Default::default()
            },
            Owner {
                shape: 3,
                row: "lower".into(),
                ..Default::default()
            },
        ],
        least: vec![600],
        stated: vec![Gap {
            gap: Some(gap::Gap::AtLeast(0)),
            ..Default::default()
        }],
        shapes: vec![upper_pin, lower_pin, mid_left, mid_right],
        ..Default::default()
    }
}

fn two_row_widening_first_request(row_frame: &str) -> Request {
    let initial_rows = build_two_row_widening_rows(600, row_frame);
    Request {
        rules: MessageField::some(gf180_pdk()),
        circuit: MessageField::some(Circuit {
            name: "widen".into(),
            module: MessageField::some(Module {
                name: "widen".into(),
                ports: ["a", "b"]
                    .into_iter()
                    .map(|name| Port {
                        name: name.into(),
                        ..Default::default()
                    })
                    .collect(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["a".into(), "b".into()],
                    ..Default::default()
                }))),
                ..Default::default()
            }),
            ..Default::default()
        }),
        placed: MessageField::some(Placed {
            shapes: initial_rows.shapes.clone(),
            extent: MessageField::some(rect(0, 0, 4000, 1200)),
            native_rows: MessageField::some(initial_rows.clone()),
            ..Default::default()
        }),
        pins: initial_rows.pins.clone(),
        objects: MessageField::some(Objects {
            objects: initial_rows.objects.clone(),
            ..Default::default()
        }),
        graph: MessageField::some(Graph {
            nodes: vec![
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_a_low".into(),
                        source: "lower.pin_a".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_a_up".into(),
                        source: "upper.pin_a".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Via(Box::new(Via {
                        name: "v_a".into(),
                        bottom: "m1".into(),
                        top: "m2".into(),
                        at: Some("p_a_low".into()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_bl".into(),
                        source: "lower.pin_bl".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_br".into(),
                        source: "lower.pin_br".into(),
                        native_area: pin::NativeArea::OFF.into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Junction(Box::new(Junction {
                        name: "j_bl".into(),
                        layer: "m2".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Junction(Box::new(Junction {
                        name: "j_br".into(),
                        layer: "m2".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            segments: vec![
                Segment {
                    name: "s_a".into(),
                    layer: "m2".into(),
                    start: "v_a".into(),
                    end: "p_a_up".into(),
                    direction: segment::Direction::UP.into(),
                    ..Default::default()
                },
                Segment {
                    name: "s_bl_up".into(),
                    layer: "m2".into(),
                    start: "p_bl".into(),
                    end: "j_bl".into(),
                    direction: segment::Direction::UP.into(),
                    ..Default::default()
                },
                Segment {
                    name: "s_mid".into(),
                    layer: "m2".into(),
                    start: "j_bl".into(),
                    end: "j_br".into(),
                    direction: segment::Direction::RIGHT.into(),
                    ..Default::default()
                },
                Segment {
                    name: "s_br_up".into(),
                    layer: "m2".into(),
                    start: "p_br".into(),
                    end: "j_br".into(),
                    direction: segment::Direction::UP.into(),
                    ..Default::default()
                },
            ],
            orders: vec![SpatialOrder {
                direction: spatial_order::Direction::BOTTOM_TO_TOP.into(),
                items: vec!["lower.bound".into(), "s_mid".into(), "upper.bound".into()],
                name: "mid_between_rows".into(),
                ..Default::default()
            }],
            widths: vec![Width {
                name: "wide_mid".into(),
                nets: vec!["b".into()],
                nm: 320,
                label: "wide_mid_label".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        completion: Completion::RULE.into(),
        ..Default::default()
    }
}

#[test]
fn rename_reversed_two_round_widening_end_to_end_with_real_lower() {
    let dir = temp_dir("rename_two_round_real_lower");
    let record_dir = dir.join("recorded");
    let first = two_row_widening_first_request("");

    let round1_bytes = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(first.clone()))),
        ..Default::default()
    }
    .encode_to_vec();
    let Some(result::Result::Decision(direct_decision)) = run_real_lower(&round1_bytes).result
    else {
        panic!("direct round 1 did not return Decision");
    };
    let Some(result::Result::Decision(proxied_decision)) =
        run_proxied_real_lower(&record_dir, &round1_bytes).result
    else {
        panic!("proxied round 1 did not return Decision");
    };
    assert_eq!(proxied_decision.row_offsets, direct_decision.row_offsets);
    let upper_offset = direct_decision
        .row_offsets
        .iter()
        .find(|r| r.row == "upper")
        .expect("upper RowOffset")
        .offset;
    assert!(upper_offset > 600);

    let widened_rows = build_two_row_widening_rows(upper_offset, "");
    let direct_round2_bytes = LoweringRequest {
        request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
            first: MessageField::some(first.clone()),
            decision: MessageField::some(*direct_decision),
            native_rows: MessageField::some(widened_rows.clone()),
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec();
    let proxied_round2_bytes = LoweringRequest {
        request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
            first: MessageField::some(first),
            decision: MessageField::some(*proxied_decision),
            native_rows: MessageField::some(widened_rows),
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec();

    let Some(result::Result::Drawn(direct_drawn)) = run_real_lower(&direct_round2_bytes).result
    else {
        panic!("direct round 2 did not return Drawn");
    };
    let Some(result::Result::Drawn(proxied_drawn)) =
        run_proxied_real_lower(&record_dir, &proxied_round2_bytes).result
    else {
        panic!("proxied round 2 did not return Drawn");
    };
    assert_draw_contract_matches_direct(&proxied_drawn, &direct_drawn);
}

fn run_proxy_with_tampered_real_result(
    dir: &Path,
    tag: &str,
    req_bytes: &[u8],
    real_renamed_result: &LoweringResult,
    mutate: impl FnOnce(&mut Drawn),
) -> std::process::Output {
    let mut tampered = real_renamed_result.clone();
    let Some(result::Result::Drawn(drawn)) = &mut tampered.result else {
        panic!("expected Drawn in real renamed result");
    };
    mutate(drawn);
    let seen_path = dir.join(format!("{tag}.seen.binpb"));
    let reply_path = dir.join(format!("{tag}.reply.binpb"));
    std::fs::write(&reply_path, tampered.encode_to_vec()).unwrap();
    let fake = write_reply_lower(dir, &format!("{tag}.sh"), &seen_path, &reply_path);
    run_proxy(
        &[
            format!("--real-lower={}", fake.display()),
            format!("--record-dir={}", dir.join(format!("{tag}.rec")).display()),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        req_bytes,
    )
}

#[test]
fn seed_rejects_raw_leaked_or_unknown_names_in_consumed_fields_with_real_lower() {
    let dir = temp_dir("seed_consumed_leaks");
    let record_dir = dir.join("recorded");
    let mut first = gf180_pair_request();
    // Add a stated order so `orders_found` is populated by real `lower`.
    first.stated.push(Statement {
        kind: Some(statement::Kind::Ordered(Box::new(Ordered {
            first: "v_alpha".into(),
            second: "v_zeta".into(),
            relation: ordered::Relation::LEFT_OF.into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let req_bytes = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(first))),
        ..Default::default()
    }
    .encode_to_vec();
    let _ = run_proxied_real_lower(&record_dir, &req_bytes);
    let real_renamed = LoweringResult::decode_from_slice(
        &std::fs::read(record_dir.join("0.result.binpb")).unwrap(),
    )
    .unwrap();
    let Some(result::Result::Drawn(ref raw)) = real_renamed.result else {
        panic!("expected Drawn");
    };
    assert_eq!(raw.vias_found.len(), 2);
    assert!(!raw.named_cuts.is_empty());
    assert!(!raw.orders_found.is_empty());

    // 1. Leaked original name in `vias_found` (restoring raw sort order).
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "leak_vias_found",
        &req_bytes,
        &real_renamed,
        |d| {
            d.vias_found[0] = "v_alpha".into();
            d.vias_found.sort();
        },
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("drawn.vias_found"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 2. Unsorted `vias_found`.
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "unsorted_vias_found",
        &req_bytes,
        &real_renamed,
        |d| {
            d.vias_found.reverse();
        },
    );
    assert_eq!(out.status.code(), Some(1));

    // 3. Leaked original name in `named_cuts`.
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "leak_named_cuts",
        &req_bytes,
        &real_renamed,
        |d| {
            d.named_cuts[0].via = "v_alpha".into();
            d.named_cuts.sort_by(|a, b| {
                let al = a.cut.as_option().map_or("", |s| s.layer.as_str());
                let bl = b.cut.as_option().map_or("", |s| s.layer.as_str());
                (&a.via, al).cmp(&(&b.via, bl))
            });
        },
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("drawn.named_cuts"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 4. Leaked original name in `orders_found`.
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "leak_orders_found",
        &req_bytes,
        &real_renamed,
        |d| {
            let Some(statement::Kind::Ordered(ord)) = &mut d.orders_found[0].kind else {
                panic!("expected Ordered");
            };
            ord.first = "v_alpha".into();
        },
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("drawn.orders_found"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 5. Leaked original name in `to_edges[*].segment`.
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "leak_to_edges",
        &req_bytes,
        &real_renamed,
        |d| {
            d.to_edges.push(ToEdge {
                segment: "s_alpha".into(),
                side: port::Edge::TOP.into(),
                shape: MessageField::some(shape_on("m2", "a", rect(0, 0, 100, 100))),
                ..Default::default()
            });
        },
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("drawn.to_edges"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 6. Invalid `choices.rooms[*].choice` (leaked original name AND unrelated alias).
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "leak_room_choice",
        &req_bytes,
        &real_renamed,
        |d| {
            d.choices.as_option_mut().unwrap().rooms[0].choice = "v_beta".into();
        },
    );
    assert_eq!(out.status.code(), Some(1));
    let unrelated_alias = raw.vias_found[0].clone(); // `v_alpha` or `v_zeta`, not in room 0 `{v_beta, v_omega}`
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "unrelated_alias_room_choice",
        &req_bytes,
        &real_renamed,
        |d| {
            d.choices.as_option_mut().unwrap().rooms[0].choice = unrelated_alias;
        },
    );
    assert_eq!(out.status.code(), Some(1));

    // 7. Invalid `choices.rooms[*].free` (leaked original name AND unrelated alias).
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "leak_room_free",
        &req_bytes,
        &real_renamed,
        |d| {
            let rooms = &mut d.choices.as_option_mut().unwrap().rooms;
            rooms[1].free = "v_alpha".into();
            rooms[2].free = "v_alpha".into();
        },
    );
    assert_eq!(out.status.code(), Some(1));
    let other_room_alias = raw.choices.as_option().unwrap().rooms[0].vias[0]
        .via
        .clone();
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "unrelated_alias_room_free",
        &req_bytes,
        &real_renamed,
        |d| {
            let rooms = &mut d.choices.as_option_mut().unwrap().rooms;
            rooms[1].free = other_room_alias.clone();
            rooms[2].free = other_room_alias;
        },
    );
    assert_eq!(out.status.code(), Some(1));

    // 8. Swapped trailing `single_cuts` rooms in `choices.rooms`.
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "swap_trailing_rooms",
        &req_bytes,
        &real_renamed,
        |d| {
            let rooms = &mut d.choices.as_option_mut().unwrap().rooms;
            assert_eq!(rooms.len(), 3);
            rooms.swap(1, 2);
        },
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("choices.rooms trailing single_cuts"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 9. Unknown / leaked `cuts_kept[*].choice`.
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "leak_cuts_kept",
        &req_bytes,
        &real_renamed,
        |d| {
            d.cuts_kept.push(CutKept {
                choice: "v_beta".into(),
                why: "no room".into(),
                ..Default::default()
            });
        },
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("drawn.cuts_kept"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 10. Leaked original name in `choices.sides`.
    let out =
        run_proxy_with_tampered_real_result(&dir, "leak_sides", &req_bytes, &real_renamed, |d| {
            d.choices.as_option_mut().unwrap().sides.push(SideTaken {
                via: "v_alpha".into(),
                layer: "m2".into(),
                other: "existing geometry".into(),
                relation: ordered::Relation::LEFT_OF.into(),
                ..Default::default()
            });
        });
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("choices.sides"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 11. Unknown row or frame in `choices.gaps` and `choices.frame_gaps`.
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "bad_gap_frame",
        &req_bytes,
        &real_renamed,
        |d| {
            d.choices.as_option_mut().unwrap().gaps.push(GapTaken {
                upper: "unknown_row".into(),
                lower: "unknown_row_2".into(),
                frame: "bogus_frame".into(),
                nm: 0,
                stated: MessageField::some(Gap {
                    gap: Some(gap::Gap::Nm(0)),
                    ..Default::default()
                }),
                ..Default::default()
            });
        },
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("choices.gaps"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn seed_accepts_custom_room_key_and_overlapping_decision_choices_with_real_lower() {
    let dir = temp_dir("seed_custom_room_key");
    let record_dir = dir.join("recorded");
    let first = two_row_widening_first_request("");

    // Round 1: get a genuine renamed `Decision` from real `lower`.
    let round1_bytes = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(first.clone()))),
        ..Default::default()
    }
    .encode_to_vec();
    let Some(result::Result::Decision(base_decision)) =
        run_proxied_real_lower(&record_dir, &round1_bytes).result
    else {
        panic!("round 1 did not return Decision");
    };
    let upper_offset = base_decision
        .row_offsets
        .iter()
        .find(|r| r.row == "upper")
        .expect("upper RowOffset")
        .offset;
    let widened_rows = build_two_row_widening_rows(upper_offset, "");
    assert!(
        !base_decision.choices.is_empty(),
        "expected a CutChoice on v_a in decision"
    );

    // 1. Rename the paired decision's choice key and chosen key to `"custom-room-key"`.
    //    Real `lower` accepts it and emits `RoomTaken.choice == "custom-room-key"`.
    let mut custom_decision = (*base_decision).clone();
    let old_key = custom_decision.choices[0].name.clone();
    let via_alias = custom_decision.choices[0].members[0].via.clone();
    custom_decision.choices[0].name = "custom-room-key".into();
    for ch in &mut custom_decision.chosen {
        if ch.choice == old_key {
            ch.choice = "custom-room-key".into();
        }
    }
    let custom_round2 = LoweringRequest {
        request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
            first: MessageField::some(first.clone()),
            decision: MessageField::some(custom_decision.clone()),
            native_rows: MessageField::some(widened_rows.clone()),
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec();
    let custom_rec = dir.join("custom_rec");
    let Some(result::Result::Drawn(custom_drawn)) =
        run_proxied_real_lower(&custom_rec, &custom_round2).result
    else {
        panic!("custom-room-key Drawing did not return Drawn");
    };
    messages::drawn_of_message(&custom_drawn).expect("custom-room-key Drawn must decode cleanly");
    let custom_rooms = &custom_drawn.choices.as_option().unwrap().rooms;
    assert_eq!(custom_rooms.len(), 1);
    assert_eq!(custom_rooms[0].choice, "custom-room-key");
    assert_eq!(custom_rooms[0].vias[0].via, "v_a");

    // Tampering the custom-key room's `choice` to a leaked original name fails loudly.
    let raw_custom_result = LoweringResult::decode_from_slice(
        &std::fs::read(custom_rec.join("0.result.binpb")).unwrap(),
    )
    .unwrap();
    let tamper_out = run_proxy_with_tampered_real_result(
        &dir,
        "tamper_custom_key",
        &custom_round2,
        &raw_custom_result,
        |d| {
            d.choices.as_option_mut().unwrap().rooms[0].choice = "v_a".into();
        },
    );
    assert_eq!(tamper_out.status.code(), Some(1));

    // 2. Overlapping choices in a paired `Decision` (two choices share `via_alias`,
    //    so the later choice draws `via_alias` and the earlier one is omitted or
    //    reports a smaller membership than its `decision.choices` entry).
    let mut overlap_decision = (*base_decision).clone();
    let taken_option = overlap_decision
        .chosen
        .iter()
        .find(|c| c.choice == old_key)
        .map(|c| c.option)
        .unwrap_or(0);
    let cuts = overlap_decision.choices[0].members[0].cuts.clone();
    let base_options = overlap_decision.choices[0].options.clone();
    overlap_decision.choices.push(CutChoice {
        name: "later-overlap-choice".into(),
        members: vec![Member {
            via: via_alias,
            cuts,
            ..Default::default()
        }],
        options: base_options,
        free: overlap_decision.choices[0].free.clone(),
        ..Default::default()
    });
    overlap_decision.chosen.push(Chosen {
        choice: "later-overlap-choice".into(),
        option: taken_option,
        ..Default::default()
    });
    let overlap_round2 = LoweringRequest {
        request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
            first: MessageField::some(first),
            decision: MessageField::some(overlap_decision),
            native_rows: MessageField::some(widened_rows),
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec();
    let overlap_rec = dir.join("overlap_rec");
    let Some(result::Result::Drawn(overlap_drawn)) =
        run_proxied_real_lower(&overlap_rec, &overlap_round2).result
    else {
        panic!("overlapping-choices Drawing did not return Drawn");
    };
    messages::drawn_of_message(&overlap_drawn)
        .expect("overlapping-choices Drawn must decode cleanly");
    let overlap_rooms = &overlap_drawn.choices.as_option().unwrap().rooms;
    assert_eq!(overlap_rooms.len(), 1);
    assert_eq!(overlap_rooms[0].choice, "later-overlap-choice");
    assert_eq!(overlap_rooms[0].vias[0].via, "v_a");

    // Tampering the winning overlapping room's `choice` back to the earlier
    // `decision.choices` key (`old_key`, which also listed `via_alias` in its
    // members and shares `free`, but drew none of its vias) must be refused.
    let raw_overlap_result = LoweringResult::decode_from_slice(
        &std::fs::read(overlap_rec.join("0.result.binpb")).unwrap(),
    )
    .unwrap();
    let losing_key_out = run_proxy_with_tampered_real_result(
        &dir,
        "losing_overlap_key",
        &overlap_round2,
        &raw_overlap_result,
        |d| {
            d.choices.as_option_mut().unwrap().rooms[0].choice = old_key.clone();
        },
    );
    assert_eq!(losing_key_out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&losing_key_out.stderr).contains("drawn by later decision choice"),
        "stderr: {}",
        String::from_utf8_lossy(&losing_key_out.stderr)
    );

    // 3. Overlapping decision choices where an earlier 2-via choice keeps only
    //    one via in `room.vias` and its own key alias is drawn by the later
    //    choice (smaller reported membership than `decision.choices`).
    let pair_graph = Graph {
        nodes: vec![
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "v_a".into(),
                    bottom: "m1".into(),
                    top: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "v_b".into(),
                    bottom: "m1".into(),
                    top: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let pair_names = renaming::reversed_names(&pair_graph, &[]);
    let pair_rn = |old: &str| pair_names[old].clone();
    let shrunk_req = LoweringRequest {
        request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
            first: MessageField::some(Request {
                graph: MessageField::some(pair_graph),
                ..Default::default()
            }),
            decision: MessageField::some(Decision {
                choices: vec![
                    CutChoice {
                        name: pair_rn("v_b"),
                        members: vec![
                            Member {
                                via: pair_rn("v_a"),
                                cuts: vec!["via1".into()],
                                ..Default::default()
                            },
                            Member {
                                via: pair_rn("v_b"),
                                cuts: vec!["via1".into()],
                                ..Default::default()
                            },
                        ],
                        free: pair_rn("v_b"),
                        ..Default::default()
                    },
                    CutChoice {
                        name: "override-b".into(),
                        members: vec![Member {
                            via: pair_rn("v_b"),
                            cuts: vec!["via1".into()],
                            ..Default::default()
                        }],
                        free: pair_rn("v_b"),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec();
    let shrunk_reply = LoweringResult {
        result: Some(result::Result::Drawn(Box::new(Drawn {
            discovery: MessageField::some(Discovery::default()),
            objective: MessageField::some(Objective::default()),
            work: MessageField::some(Work::default()),
            choices: MessageField::some(Choices {
                rooms: vec![
                    // Choice 1 (`pair_rn("v_b")`) only drew `v_a` because
                    // Choice 2 (`"override-b"`) drew `v_b`!
                    RoomTaken {
                        choice: pair_rn("v_b"),
                        vias: vec![RoomVia {
                            via: pair_rn("v_a"),
                            net: "a".into(),
                            cuts: vec!["via1".into()],
                            ..Default::default()
                        }],
                        way: cut_choice::Way::X.into(),
                        mode: room_taken::Mode::AUTO.into(),
                        free: pair_rn("v_b"),
                        stated: false,
                        ..Default::default()
                    },
                    RoomTaken {
                        choice: "override-b".into(),
                        vias: vec![RoomVia {
                            via: pair_rn("v_b"),
                            net: "a".into(),
                            cuts: vec!["via1".into()],
                            ..Default::default()
                        }],
                        way: cut_choice::Way::ONE_CUT.into(),
                        mode: room_taken::Mode::STATED.into(),
                        free: pair_rn("v_b"),
                        stated: false,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        }))),
        limits: MessageField::some(default_limits()),
        ..Default::default()
    };
    let shrunk_seen = dir.join("shrunk.seen.binpb");
    let shrunk_reply_path = dir.join("shrunk.reply.binpb");
    std::fs::write(&shrunk_reply_path, shrunk_reply.encode_to_vec()).unwrap();
    let shrunk_lower = write_reply_lower(&dir, "shrunk.sh", &shrunk_seen, &shrunk_reply_path);
    let shrunk_out = run_proxy(
        &[
            format!("--real-lower={}", shrunk_lower.display()),
            format!("--record-dir={}", dir.join("shrunk_rec").display()),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &shrunk_req,
    );
    assert_eq!(
        shrunk_out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&shrunk_out.stderr)
    );
    let shrunk_res = LoweringResult::decode_from_slice(&shrunk_out.stdout).unwrap();
    let Some(result::Result::Drawn(shrunk_drawn)) = shrunk_res.result else {
        panic!("expected Drawn");
    };
    let shrunk_rooms = &shrunk_drawn.choices.as_option().unwrap().rooms;
    assert_eq!(shrunk_rooms[0].choice, "v_b");
    assert_eq!(shrunk_rooms[0].vias[0].via, "v_a");
    assert_eq!(shrunk_rooms[1].choice, "override-b");
    assert_eq!(shrunk_rooms[1].vias[0].via, "v_b");
}

#[test]
fn seed_accepts_implicit_frame_label_with_real_lower() {
    let dir = temp_dir("seed_implicit_frame");
    let record_dir = dir.join("recorded");
    let first = two_row_widening_first_request("implicit-frame");

    // Round 1 (`rows.frames` empty, both rows labelled `"implicit-frame"`).
    let round1_bytes = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(first.clone()))),
        ..Default::default()
    }
    .encode_to_vec();
    let Some(result::Result::Decision(direct_decision)) = run_real_lower(&round1_bytes).result
    else {
        panic!("direct round 1 did not return Decision");
    };
    let Some(result::Result::Decision(proxied_decision)) =
        run_proxied_real_lower(&record_dir, &round1_bytes).result
    else {
        panic!("proxied round 1 did not return Decision");
    };
    let upper_offset = direct_decision
        .row_offsets
        .iter()
        .find(|r| r.row == "upper")
        .expect("upper RowOffset")
        .offset;
    let widened_rows = build_two_row_widening_rows(upper_offset, "implicit-frame");

    let direct_round2 = LoweringRequest {
        request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
            first: MessageField::some(first.clone()),
            decision: MessageField::some(*direct_decision),
            native_rows: MessageField::some(widened_rows.clone()),
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec();
    let proxied_round2 = LoweringRequest {
        request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
            first: MessageField::some(first),
            decision: MessageField::some(*proxied_decision),
            native_rows: MessageField::some(widened_rows),
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec();

    let Some(result::Result::Drawn(direct_drawn)) = run_real_lower(&direct_round2).result else {
        panic!("direct round 2 did not return Drawn");
    };
    let Some(result::Result::Drawn(proxied_drawn)) =
        run_proxied_real_lower(&record_dir, &proxied_round2).result
    else {
        panic!("proxied round 2 did not return Drawn");
    };
    assert_draw_contract_matches_direct(&proxied_drawn, &direct_drawn);
    assert_eq!(
        proxied_drawn.choices.as_option().unwrap().gaps[0].frame,
        "implicit-frame"
    );

    // An invented frame label not carried by the request is still rejected.
    let raw_round2 = LoweringResult::decode_from_slice(
        &std::fs::read(record_dir.join("1.result.binpb")).unwrap(),
    )
    .unwrap();
    let bad_frame = run_proxy_with_tampered_real_result(
        &dir,
        "bogus_frame",
        &proxied_round2,
        &raw_round2,
        |d| {
            d.choices.as_option_mut().unwrap().gaps[0].frame = "not-a-frame".into();
        },
    );
    assert_eq!(bad_frame.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&bad_frame.stderr).contains("not-a-frame"),
        "stderr: {}",
        String::from_utf8_lossy(&bad_frame.stderr)
    );
}

#[test]
fn seed_preserves_reserved_and_refused_names_with_real_lower() {
    let dir = temp_dir("seed_reserved_names");

    // 1. Segment named `"existing geometry"` (`passes::unreserved`): must stay refused.
    let mut seg_unheld = gf180_pair_request();
    seg_unheld.graph.as_option_mut().unwrap().segments[0].name = "existing geometry".into();
    // 2. Placed object named `"existing geometry"` (`passes::unreserved`): must stay refused.
    let mut obj_unheld = gf180_pair_request();
    obj_unheld.objects = MessageField::some(Objects {
        objects: vec![row_object("existing geometry", rect(20000, 0, 21000, 1000))],
        ..Default::default()
    });
    // 3. `$`-prefixed segment name (`proofs::checked`): must stay refused.
    let mut dollar_seg = gf180_pair_request();
    dollar_seg.graph.as_option_mut().unwrap().segments[0].name = "$reserved".into();
    // 4. Empty `Within.name` (`proofs::withins_checked`): must stay refused.
    let mut empty_within = gf180_pair_request();
    empty_within.objects = MessageField::some(Objects {
        objects: vec![row_object("box_obj", rect(0, 0, 20000, 6000))],
        ..Default::default()
    });
    empty_within
        .graph
        .as_option_mut()
        .unwrap()
        .withins
        .push(Within {
            name: "".into(),
            item: "v_alpha".into(),
            object: "box_obj".into(),
            end: within::End::RIGHT.into(),
            layers: vec!["m1".into()],
            ..Default::default()
        });

    for (tag, request, expected_fragment) in [
        (
            "segment_existing_geometry",
            seg_unheld,
            "segment 'existing geometry'",
        ),
        (
            "object_existing_geometry",
            obj_unheld,
            "object 'existing geometry'",
        ),
        ("dollar_prefixed_segment", dollar_seg, "without a $ prefix"),
        (
            "empty_within_name",
            empty_within,
            "withins need nonempty names",
        ),
    ] {
        let req_bytes = LoweringRequest {
            request: Some(lowering_request::Request::First(Box::new(request))),
            ..Default::default()
        }
        .encode_to_vec();
        let direct = run_real_lower(&req_bytes);
        let proxied = run_proxied_real_lower(&dir.join(tag), &req_bytes);

        let Some(result::Result::Failure(direct_fail)) = direct.result else {
            panic!("{tag}: direct lower should refuse, got {:?}", direct.result);
        };
        let Some(result::Result::Failure(proxied_fail)) = proxied.result else {
            panic!("{tag}: proxied lower hid refusal, got {:?}", proxied.result);
        };
        let Some(failure::Failure::Refused(direct_refused)) = direct_fail.failure else {
            panic!("{tag}: expected Refused from direct lower");
        };
        let Some(failure::Failure::Refused(proxied_refused)) = proxied_fail.failure else {
            panic!("{tag}: expected Refused from proxied lower");
        };
        assert_eq!(direct_refused.kind, refused::Kind::REQUEST, "{tag}");
        assert_eq!(proxied_refused.kind, refused::Kind::REQUEST, "{tag}");
        assert!(
            direct_refused.text.contains(expected_fragment),
            "{tag}: direct refusal text {:?} missing {:?}",
            direct_refused.text,
            expected_fragment
        );
        assert!(
            proxied_refused.text.contains(expected_fragment),
            "{tag}: proxied refusal text {:?} missing {:?}",
            proxied_refused.text,
            expected_fragment
        );
    }
}

#[test]
fn seed_avoids_absent_references_and_pin_names_with_real_lower() {
    let dir = temp_dir("seed_avoid_collisions");
    let record_dir = dir.join("recorded");
    let mut first = gf180_pair_request();

    // Add an absent name `"n000008"` to `single_cuts.at`: naive `reversed_names`
    // would assign `"n000008"` to an existing pin, causing real `lower` to
    // refuse the request while direct `lower` ignores the absent name and draws.
    let Some(statement::Kind::SingleCuts(sc)) = &mut first.stated[0].kind else {
        panic!("expected SingleCuts");
    };
    sc.at.push("n000008".into());

    // Also name a real native pin `"n000001"` so generated aliases must avoid
    // live pin names too.
    first.pins[0].name = "n000001".into();
    let Some(node::Kind::Pin(p0)) = &mut first.graph.as_option_mut().unwrap().nodes[0].kind else {
        panic!("expected Pin");
    };
    p0.source = "n000001".into();

    let req_bytes = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(first))),
        ..Default::default()
    }
    .encode_to_vec();

    let Some(result::Result::Drawn(direct_drawn)) = run_real_lower(&req_bytes).result else {
        panic!("direct lower did not return Drawn");
    };
    let Some(result::Result::Drawn(proxied_drawn)) =
        run_proxied_real_lower(&record_dir, &req_bytes).result
    else {
        panic!("proxy did not return Drawn");
    };

    let recorded_req = LoweringRequest::decode_from_slice(
        &std::fs::read(record_dir.join("0.request.binpb")).unwrap(),
    )
    .unwrap();
    let Some(lowering_request::Request::First(rec_first)) = recorded_req.request else {
        panic!("recorded First");
    };
    let rec_node_names: Vec<&str> = rec_first
        .graph
        .nodes
        .iter()
        .map(renaming::node_name)
        .collect();
    assert!(!rec_node_names.contains(&"n000001"));
    assert!(!rec_node_names.contains(&"n000008"));

    assert_draw_contract_matches_direct(&proxied_drawn, &direct_drawn);
}

#[test]
fn seed_rejects_wrong_object_kind_aliases_with_real_lower() {
    let dir = temp_dir("seed_wrong_kind");
    let record_dir = dir.join("recorded");
    let mut first = two_row_widening_first_request("");
    // Name `v_a` in `SingleCuts` so real `lower` populates `vias_found` and
    // `named_cuts` alongside the real `Junction`s (`j_bl`, `j_br`) and
    // `Segment`s (`s_a`, `s_mid`).
    first.stated.push(Statement {
        kind: Some(statement::Kind::SingleCuts(Box::new(SingleCuts {
            nets: vec!["a".into()],
            at: vec!["v_a".into()],
            why: Some("populate named_cuts for wrong-kind seed".into()),
            ..Default::default()
        }))),
        ..Default::default()
    });

    // Round 1 -> round 2 with real `lower` gives a genuine renamed `Drawn`
    // containing real `Junction` nodes (`j_bl`, `j_br`), a real `Via` (`v_a`),
    // real `Segment`s (`s_a`, `s_mid`), and `named_cuts`.
    let round1_bytes = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(first.clone()))),
        ..Default::default()
    }
    .encode_to_vec();
    let Some(result::Result::Decision(decision)) =
        run_proxied_real_lower(&record_dir, &round1_bytes).result
    else {
        panic!("round 1 did not return Decision");
    };
    let upper_offset = decision
        .row_offsets
        .iter()
        .find(|r| r.row == "upper")
        .expect("upper RowOffset")
        .offset;
    let widened_rows = build_two_row_widening_rows(upper_offset, "");
    let round2_bytes = LoweringRequest {
        request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
            first: MessageField::some(first.clone()),
            decision: MessageField::some(*decision),
            native_rows: MessageField::some(widened_rows),
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec();
    let _ = run_proxied_real_lower(&record_dir, &round2_bytes);

    let recorded_req = LoweringRequest::decode_from_slice(
        &std::fs::read(record_dir.join("0.request.binpb")).unwrap(),
    )
    .unwrap();
    let Some(lowering_request::Request::First(rec_first)) = recorded_req.request else {
        panic!("recorded First");
    };
    let junction_alias = rec_first
        .graph
        .nodes
        .iter()
        .find_map(|n| match &n.kind {
            Some(node::Kind::Junction(j)) => Some(j.name.clone()),
            _ => None,
        })
        .expect("junction alias in recorded request");
    let segment_alias = rec_first.graph.segments[0].name.clone();
    let real_renamed = LoweringResult::decode_from_slice(
        &std::fs::read(record_dir.join("1.result.binpb")).unwrap(),
    )
    .unwrap();
    let Some(result::Result::Drawn(ref raw)) = real_renamed.result else {
        panic!("recorded Drawn");
    };
    assert!(!raw.named_cuts.is_empty(), "expected named_cuts for v_a");

    // 1. Injecting a junction alias into `named_cuts[*].via` (and restoring
    //    `(via, layer)` sort order) must be rejected.
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "junction_in_named_cuts",
        &round2_bytes,
        &real_renamed,
        |d| {
            d.named_cuts[0].via = junction_alias.clone();
            d.named_cuts.sort_by(|a, b| {
                let al = a.cut.as_option().map_or("", |s| s.layer.as_str());
                let bl = b.cut.as_option().map_or("", |s| s.layer.as_str());
                (&a.via, al).cmp(&(&b.via, bl))
            });
        },
    );
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("drawn.named_cuts") && stderr.contains("is not a via"),
        "stderr: {stderr}"
    );

    // 2. Injecting a junction alias into `to_edges[*].segment` must be rejected.
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "junction_in_to_edges",
        &round2_bytes,
        &real_renamed,
        |d| {
            d.to_edges.push(ToEdge {
                segment: junction_alias.clone(),
                side: port::Edge::TOP.into(),
                shape: MessageField::some(shape_on("m2", "a", rect(0, 0, 100, 100))),
                ..Default::default()
            });
        },
    );
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("drawn.to_edges") && stderr.contains("is not a segment"),
        "stderr: {stderr}"
    );

    // 3. Injecting a segment alias into `vias_found` and `choices.sides[*].via`
    //    must be rejected too.
    let out = run_proxy_with_tampered_real_result(
        &dir,
        "segment_in_vias_found",
        &round2_bytes,
        &real_renamed,
        |d| {
            d.vias_found.push(segment_alias.clone());
            d.vias_found.sort();
        },
    );
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("drawn.vias_found") && stderr.contains("is not a via"),
        "stderr: {stderr}"
    );

    let out = run_proxy_with_tampered_real_result(
        &dir,
        "junction_in_sides_via",
        &round2_bytes,
        &real_renamed,
        |d| {
            d.choices.as_option_mut().unwrap().sides.push(SideTaken {
                via: junction_alias,
                layer: "m2".into(),
                other: "existing geometry".into(),
                relation: ordered::Relation::LEFT_OF.into(),
                ..Default::default()
            });
        },
    );
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("choices.sides") && stderr.contains("is not a via"),
        "stderr: {stderr}"
    );
}

#[test]
fn seed_refuses_custom_decision_key_colliding_with_alias_original_name_with_real_lower() {
    let dir = temp_dir("seed_custom_key_collision");
    let record_dir = dir.join("recorded");

    // Extend the two-row widening fixture with a second independent via `v_c`
    // on net `c` so round 1's `Decision` carries two distinct `CutChoice`s
    // (one for `v_a`, one for `v_c`).
    let build_two_via_rows = |upper_offset: i64| -> Rows {
        let mut rows = build_two_row_widening_rows(upper_offset, "");
        let lower_pin_c = shape_on("m1", "c", rect(4400, 100, 5000, 500));
        let upper_pin_c = shape_on(
            "m2",
            "c",
            rect(4400, upper_offset + 100, 5000, upper_offset + 500),
        );
        let upper_env = rect(0, upper_offset, 5400, upper_offset + 600);
        let lower_env = rect(0, 0, 5400, 600);
        rows.rows[0].envelope = MessageField::some(upper_env.clone());
        rows.rows[1].envelope = MessageField::some(lower_env.clone());
        rows.objects[0].rect = MessageField::some(upper_env);
        rows.objects[1].rect = MessageField::some(lower_env);
        rows.pins.push(RowPin {
            name: "upper.pin_c".into(),
            shape: MessageField::some(upper_pin_c.clone()),
            ..Default::default()
        });
        rows.pins.push(RowPin {
            name: "lower.pin_c".into(),
            shape: MessageField::some(lower_pin_c.clone()),
            ..Default::default()
        });
        rows.anchors.push(Anchor {
            name: "upper.pin_c".into(),
            row: "upper".into(),
            ..Default::default()
        });
        rows.anchors.push(Anchor {
            name: "lower.pin_c".into(),
            row: "lower".into(),
            ..Default::default()
        });
        let upper_idx = i32::try_from(rows.shapes.len()).unwrap();
        rows.shapes.push(upper_pin_c);
        let lower_idx = i32::try_from(rows.shapes.len()).unwrap();
        rows.shapes.push(lower_pin_c);
        rows.owners.push(Owner {
            shape: upper_idx,
            row: "upper".into(),
            ..Default::default()
        });
        rows.owners.push(Owner {
            shape: lower_idx,
            row: "lower".into(),
            ..Default::default()
        });
        rows
    };

    let mut first = two_row_widening_first_request("");
    let initial_rows = build_two_via_rows(600);
    let module = first
        .circuit
        .as_option_mut()
        .unwrap()
        .module
        .as_option_mut()
        .unwrap();
    module.ports.push(Port {
        name: "c".into(),
        ..Default::default()
    });
    let Some(module::Body::Netlist(netlist)) = module.body.as_mut() else {
        panic!("expected Netlist");
    };
    netlist.nets.push("c".into());
    first.placed = MessageField::some(Placed {
        shapes: initial_rows.shapes.clone(),
        extent: MessageField::some(rect(0, 0, 5400, 1200)),
        native_rows: MessageField::some(initial_rows.clone()),
        ..Default::default()
    });
    first.pins = initial_rows.pins.clone();
    first.objects = MessageField::some(Objects {
        objects: initial_rows.objects.clone(),
        ..Default::default()
    });
    let graph = first.graph.as_option_mut().unwrap();
    graph.nodes.extend([
        Node {
            kind: Some(node::Kind::Pin(Box::new(GraphPin {
                name: "p_c_low".into(),
                source: "lower.pin_c".into(),
                native_area: pin::NativeArea::OFF.into(),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Node {
            kind: Some(node::Kind::Pin(Box::new(GraphPin {
                name: "p_c_up".into(),
                source: "upper.pin_c".into(),
                native_area: pin::NativeArea::OFF.into(),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Node {
            kind: Some(node::Kind::Via(Box::new(Via {
                name: "v_c".into(),
                bottom: "m1".into(),
                top: "m2".into(),
                at: Some("p_c_low".into()),
                ..Default::default()
            }))),
            ..Default::default()
        },
    ]);
    graph.segments.push(Segment {
        name: "s_c".into(),
        layer: "m2".into(),
        start: "v_c".into(),
        end: "p_c_up".into(),
        direction: segment::Direction::UP.into(),
        ..Default::default()
    });

    let round1_bytes = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(first.clone()))),
        ..Default::default()
    }
    .encode_to_vec();
    let Some(result::Result::Decision(base_decision)) =
        run_proxied_real_lower(&record_dir, &round1_bytes).result
    else {
        panic!("round 1 did not return Decision");
    };
    assert_eq!(
        base_decision.choices.len(),
        2,
        "expected two cut choices (for v_a and v_c)"
    );
    let upper_offset = base_decision
        .row_offsets
        .iter()
        .find(|r| r.row == "upper")
        .expect("upper RowOffset")
        .offset;
    let widened_rows = build_two_via_rows(upper_offset);

    // Find the alias for `v_a` from the recorded renamed round-1 request.
    let recorded_r1 = LoweringRequest::decode_from_slice(
        &std::fs::read(record_dir.join("0.request.binpb")).unwrap(),
    )
    .unwrap();
    let Some(lowering_request::Request::First(rec_first)) = recorded_r1.request else {
        panic!("recorded First");
    };
    let v_a_idx = first
        .graph
        .nodes
        .iter()
        .position(|n| renaming::node_name(n) == "v_a")
        .expect("v_a node");
    let v_a_alias = renaming::node_name(&rec_first.graph.nodes[v_a_idx]).to_string();

    // Keep the choice for `v_a` at its generated alias `v_a_alias`, and rename
    // the OTHER choice (`v_c`'s) to the original routing name `"v_a"`.
    let mut colliding_decision = (*base_decision).clone();
    let other_choice_idx = colliding_decision
        .choices
        .iter()
        .position(|c| c.name != v_a_alias)
        .expect("second choice");
    let old_other_key = colliding_decision.choices[other_choice_idx].name.clone();
    colliding_decision.choices[other_choice_idx].name = "v_a".into();
    for ch in &mut colliding_decision.chosen {
        if ch.choice == old_other_key {
            ch.choice = "v_a".into();
        }
    }

    let colliding_round2 = LoweringRequest {
        request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
            first: MessageField::some(first),
            decision: MessageField::some(colliding_decision),
            native_rows: MessageField::some(widened_rows),
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec();

    // Run `lower_proxy --rename=reversed` against real `lower`. Real `lower`
    // succeeds with two distinct keys (`v_a_alias` and `"v_a"`), recorded in
    // `collision_rec/0.result.binpb`, and `lower_proxy` refuses the unmapping
    // collision explicitly naming both colliding keys.
    let collision_rec = dir.join("collision_rec");
    let real_lower = runfile("LOWER");
    let out = run_proxy(
        &[
            format!("--real-lower={}", real_lower.display()),
            format!("--record-dir={}", collision_rec.display()),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &colliding_round2,
    );
    // Confirm real `lower` itself succeeded and emitted both distinct room keys.
    let raw_lower_res = LoweringResult::decode_from_slice(
        &std::fs::read(collision_rec.join("0.result.binpb")).unwrap(),
    )
    .unwrap();
    let Some(result::Result::Drawn(raw_drawn)) = raw_lower_res.result else {
        panic!("real lower should have drawn both rooms");
    };
    let raw_keys: BTreeSet<&str> = raw_drawn
        .choices
        .as_option()
        .unwrap()
        .rooms
        .iter()
        .map(|r| r.choice.as_str())
        .collect();
    assert_eq!(
        raw_keys,
        BTreeSet::from([v_a_alias.as_str(), "v_a"]),
        "real lower should have drawn two distinct keys"
    );

    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("\"v_a\"")
            && stderr.contains(&v_a_alias)
            && stderr.contains("custom decision keys"),
        "expected explicit refusal naming both colliding keys, got: {stderr}"
    );
}

#[test]
fn reversed_renaming_avoids_dangling_site_reference_aliases() {
    // An invalid site alternative whose segment references an unknown node
    // named `n000001` must stay invalid under `--rename=reversed` rather than
    // having `n000001` collide with a generated alias for a real node.
    let mut first = gf180_pair_request();
    first
        .graph
        .get_or_insert_default()
        .sites
        .push(graph_rust_proto::ledare::routing::Site {
            name: "s0".into(),
            family: "test".into(),
            alternatives: vec![graph_rust_proto::ledare::routing::Alternative {
                name: "bad".into(),
                segments: vec![Segment {
                    name: "bad_seg".into(),
                    layer: "m1".into(),
                    start: "n000001".into(),
                    end: "n000001".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        });
    let req_bytes = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(first))),
        ..Default::default()
    }
    .encode_to_vec();

    let dir = temp_dir("site_avoid");
    let seen = dir.join("seen.binpb");
    let reply_path = dir.join("reply.binpb");
    let reply = LoweringResult {
        result: Some(result::Result::Failure(Box::default())),
        limits: MessageField::some(default_limits()),
        ..Default::default()
    };
    std::fs::write(&reply_path, reply.encode_to_vec()).unwrap();
    let fake_lower = write_reply_lower(&dir, "site_avoid.sh", &seen, &reply_path);
    let out = run_proxy(
        &[
            format!("--real-lower={}", fake_lower.display()),
            format!("--record-dir={}", dir.join("rec").display()),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &req_bytes,
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let seen_req = LoweringRequest::decode_from_slice(&std::fs::read(&seen).unwrap()).unwrap();
    let Some(lowering_request::Request::First(seen_first)) = seen_req.request else {
        panic!("expected First request");
    };
    let seen_graph = seen_first.graph.as_option().unwrap();
    let all_node_names: BTreeSet<&str> = seen_graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Pin(p)) => Some(p.name.as_str()),
            Some(node::Kind::Junction(j)) => Some(j.name.as_str()),
            Some(node::Kind::Via(v)) => Some(v.name.as_str()),
            Some(node::Kind::Boundary(b)) => Some(b.name.as_str()),
            None => None,
        })
        .collect();
    assert!(
        !all_node_names.contains("n000001"),
        "generated node aliases {all_node_names:?} must avoid dangling site reference n000001"
    );
    let bad_seg = &seen_graph.sites[0].alternatives[0].segments[0];
    assert_eq!(bad_seg.start, "n000001");
}

#[test]
fn rename_reversed_renames_an_open_site_rooms_request_and_passes_its_sites_conflict_through() {
    // A room's request of a graph of sites: its request's site, slot and
    // alternatives' items renamed as a first request's are, and its
    // conflict, of the failure's names, with the sites that it implicates
    // and each alternative's own conflict, passed through as round 1 gave
    // it; and a failure whose conflict holds them passed back unchanged.
    use graph_rust_proto::ledare::routing::{Alternative, Site, SlotBinding};
    use lowering_rust_proto::ledare::lowering::{
        AlternativeConflict, Conflict, ConflictRow, Failure, SiteConflict, Term,
    };
    let dir = temp_dir("rename_open_site_room");
    let record_dir = dir.join("recorded");
    let via = |name: &str| Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: name.into(),
            bottom: "m1".into(),
            top: "m2".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let graph = Graph {
        nodes: vec![via("v_a")],
        sites: vec![Site {
            name: "s".into(),
            slots: vec!["s.via".into()],
            alternatives: vec![Alternative {
                name: "one".into(),
                nodes: vec![via("s.one.v")],
                bindings: vec![SlotBinding {
                    slot: "s.via".into(),
                    node: "s.one.v".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let names = renaming::reversed_names(&graph, &[]);
    let rn = |old: &str| names[old].clone();
    let first_req = Request {
        graph: MessageField::some(graph),
        ..Default::default()
    };
    let row = |reason: &str| ConflictRow {
        terms: vec![Term {
            variable: format!("$site.{}.0", rn("s")),
            coefficient: 1,
            ..Default::default()
        }],
        reason: reason.into(),
        names: vec![rn("s")],
        ..Default::default()
    };
    let branch = Conflict {
        rows: vec![row("its own")],
        grid: 5,
        of: 1,
        chooses: true,
        ..Default::default()
    };
    let conflict = Conflict {
        rows: vec![row("joint")],
        grid: 5,
        of: 1,
        chooses: true,
        sites: MessageField::some(SiteConflict {
            site: rn("s"),
            sites: vec![rn("s")],
            alternatives: vec![AlternativeConflict {
                alternative: "one".into(),
                conflict: MessageField::some(branch),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let seen_path = dir.join("room.seen.binpb");
    let reply_path = dir.join("room.reply.binpb");
    let failure = LoweringResult {
        result: Some(result::Result::Failure(Box::new(Failure {
            failure: Some(failure::Failure::Conflict(Box::new(
                lowering_rust_proto::ledare::lowering::ConstraintFailure {
                    conflict: MessageField::some(conflict.clone()),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }))),
        limits: MessageField::some(default_limits()),
        ..Default::default()
    };
    std::fs::write(&reply_path, failure.encode_to_vec()).unwrap();
    let lower = write_reply_lower(&dir, "room.sh", &seen_path, &reply_path);
    let out = run_proxy(
        &[
            format!("--real-lower={}", lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &LoweringRequest {
            request: Some(lowering_request::Request::Room(Box::new(RoomRequest {
                request: MessageField::some(first_req),
                conflict: MessageField::some(conflict.clone()),
                ..Default::default()
            }))),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let seen = LoweringRequest::decode_from_slice(&std::fs::read(&seen_path).unwrap()).unwrap();
    let Some(lowering_request::Request::Room(room)) = seen.request else {
        panic!("a room's request");
    };
    let site = &room.request.as_option().unwrap().graph.sites[0];
    assert_eq!(site.name, rn("s"));
    assert_eq!(site.slots, [rn("s.via")]);
    assert_eq!(site.alternatives[0].name, "one");
    assert_eq!(site.alternatives[0].bindings[0].node, rn("s.one.v"));
    assert_eq!(room.conflict.as_option().unwrap(), &conflict);
    assert_eq!(out.stdout, failure.encode_to_vec());
}

#[test]
fn rename_reversed_renames_bound_lines_and_avoids_dangling_bound_line_references() {
    use lowering_rust_proto::ledare::lowering::{
        BoundLine, LineAxis, LineMidpoint, LineTerm, MirrorAxis, MirrorSource, PassiveRowPair,
        PlacedLine, bound_line, line_term, mirror_source,
    };

    let dir = temp_dir("rename_bound_lines");

    // 1. Downstream rewriting check (all bound-line variants + dangling `n000001` avoid).
    let seen_path = dir.join("seen.binpb");
    let reply_path = dir.join("reply.binpb");
    let mut graph = Graph {
        nodes: vec![
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "p_u".into(),
                    source: "p_u".into(),
                    native_area: pin::NativeArea::OFF.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "p_l".into(),
                    source: "p_l".into(),
                    native_area: pin::NativeArea::OFF.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Boundary(Box::new(Boundary {
                    name: "b_u".into(),
                    layer: "m1".into(),
                    side: boundary::Side::RIGHT.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Boundary(Box::new(Boundary {
                    name: "b_l".into(),
                    layer: "m1".into(),
                    side: boundary::Side::RIGHT.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        segments: vec![
            Segment {
                name: "seg_u".into(),
                layer: "m1".into(),
                start: "p_u".into(),
                end: "b_u".into(),
                direction: segment::Direction::RIGHT.into(),
                ..Default::default()
            },
            Segment {
                name: "seg_l".into(),
                layer: "m1".into(),
                start: "p_l".into(),
                end: "b_l".into(),
                direction: segment::Direction::RIGHT.into(),
                ..Default::default()
            },
        ],
        correspondences: vec![Correspondence {
            name: "sym_y".into(),
            transform: correspondence::Transform::MIRROR_Y.into(),
            about: MessageField::some(Pair {
                first: "p_u".into(),
                second: "p_l".into(),
                ..Default::default()
            }),
            pairs: vec![Pair {
                first: "b_u".into(),
                second: "b_l".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let bound_lines = vec![
        BoundLine {
            label: "single_seg_label".into(),
            axis: LineAxis::Y.into(),
            at_nm: 2000,
            source: Some(bound_line::Source::Single(Box::new(LineTerm {
                kind: Some(line_term::Kind::Segment("seg_u".into())),
                ..Default::default()
            }))),
            ..Default::default()
        },
        BoundLine {
            label: "mid_seg_node_label".into(),
            axis: LineAxis::Y.into(),
            at_nm: 1200,
            source: Some(bound_line::Source::Midpoint(Box::new(LineMidpoint {
                first: MessageField::some(LineTerm {
                    kind: Some(line_term::Kind::Segment("seg_u".into())),
                    ..Default::default()
                }),
                second: MessageField::some(LineTerm {
                    kind: Some(line_term::Kind::Node("b_l".into())),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            ..Default::default()
        },
        BoundLine {
            label: "mirror_corr_label".into(),
            axis: LineAxis::Y.into(),
            at_nm: 1200,
            source: Some(bound_line::Source::Mirror(Box::new(MirrorAxis {
                name: "mirror_name_kept".into(),
                sources: vec![
                    MirrorSource {
                        kind: Some(mirror_source::Kind::Correspondence("sym_y".into())),
                        ..Default::default()
                    },
                    MirrorSource {
                        kind: Some(mirror_source::Kind::RailRow("row_mid".into())),
                        ..Default::default()
                    },
                    MirrorSource {
                        kind: Some(mirror_source::Kind::PassiveRows(Box::new(PassiveRowPair {
                            upper: "row_u".into(),
                            lower: "row_l".into(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    MirrorSource {
                        kind: Some(mirror_source::Kind::Placed(Box::new(PlacedLine {
                            row: "row_u".into(),
                            frame: "f_main".into(),
                            local_quarter_nm: 400,
                            source_id: "X1.sym".into(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        },
        // Dangling reference spelling `n000001` must be avoided by `collect_avoid`
        // and left untouched so an invalid request stays invalid.
        BoundLine {
            label: "dangling_seg".into(),
            axis: LineAxis::Y.into(),
            at_nm: 400,
            source: Some(bound_line::Source::Single(Box::new(LineTerm {
                kind: Some(line_term::Kind::Segment("n000001".into())),
                ..Default::default()
            }))),
            ..Default::default()
        },
    ];

    let probe_req = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(Request {
            graph: MessageField::some(graph.clone()),
            placed: MessageField::some(Placed {
                bound_lines: bound_lines.clone(),
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let reply = LoweringResult {
        result: Some(result::Result::Failure(Box::default())),
        limits: MessageField::some(default_limits()),
        ..Default::default()
    };
    std::fs::write(&reply_path, reply.encode_to_vec()).unwrap();
    let fake_lower = write_reply_lower(&dir, "bound_lines.sh", &seen_path, &reply_path);
    let out = run_proxy(
        &[
            format!("--real-lower={}", fake_lower.display()),
            format!("--record-dir={}", dir.join("rec_fake").display()),
            "--rename=reversed".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &probe_req.encode_to_vec(),
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let seen = LoweringRequest::decode_from_slice(&std::fs::read(&seen_path).unwrap()).unwrap();
    let Some(lowering_request::Request::First(seen_first)) = seen.request else {
        panic!("expected First request");
    };
    let seen_graph = seen_first.graph.as_option().unwrap();
    let seg_u_renamed = seen_graph.segments[0].name.clone();
    let b_l_renamed = match seen_graph.nodes[3].kind.as_ref() {
        Some(node::Kind::Boundary(b)) => b.name.clone(),
        other => panic!("expected boundary node, got {other:?}"),
    };
    let corr_renamed = seen_graph.correspondences[0].name.clone();
    assert_ne!(seg_u_renamed, "seg_u");
    assert_ne!(seg_u_renamed, "n000001");
    assert_ne!(b_l_renamed, "b_l");
    assert_ne!(corr_renamed, "sym_y");

    let seen_lines = &seen_first.placed.as_option().unwrap().bound_lines;
    assert_eq!(seen_lines.len(), 4);
    assert_eq!(seen_lines[0].label, "single_seg_label");
    assert_eq!(
        seen_lines[0].source.as_ref(),
        Some(&bound_line::Source::Single(Box::new(LineTerm {
            kind: Some(line_term::Kind::Segment(seg_u_renamed.clone())),
            ..Default::default()
        })))
    );
    assert_eq!(seen_lines[1].label, "mid_seg_node_label");
    match seen_lines[1].source.as_ref() {
        Some(bound_line::Source::Midpoint(mid)) => {
            assert_eq!(
                mid.first.as_option().and_then(|t| t.kind.as_ref()),
                Some(&line_term::Kind::Segment(seg_u_renamed))
            );
            assert_eq!(
                mid.second.as_option().and_then(|t| t.kind.as_ref()),
                Some(&line_term::Kind::Node(b_l_renamed))
            );
        }
        other => panic!("expected Midpoint, got {other:?}"),
    }
    assert_eq!(seen_lines[2].label, "mirror_corr_label");
    match seen_lines[2].source.as_ref() {
        Some(bound_line::Source::Mirror(m)) => {
            assert_eq!(m.name, "mirror_name_kept");
            assert_eq!(
                m.sources[0].kind.as_ref(),
                Some(&mirror_source::Kind::Correspondence(corr_renamed))
            );
            assert_eq!(
                m.sources[1].kind.as_ref(),
                Some(&mirror_source::Kind::RailRow("row_mid".into()))
            );
            assert_eq!(
                m.sources[2].kind.as_ref(),
                Some(&mirror_source::Kind::PassiveRows(Box::new(
                    PassiveRowPair {
                        upper: "row_u".into(),
                        lower: "row_l".into(),
                        ..Default::default()
                    }
                )))
            );
            assert_eq!(
                m.sources[3].kind.as_ref(),
                Some(&mirror_source::Kind::Placed(Box::new(PlacedLine {
                    row: "row_u".into(),
                    frame: "f_main".into(),
                    local_quarter_nm: 400,
                    source_id: "X1.sym".into(),
                    ..Default::default()
                })))
            );
        }
        other => panic!("expected Mirror, got {other:?}"),
    }
    // Dangling `n000001` was preserved and not collided with by any generated alias.
    assert_eq!(
        seen_lines[3].source.as_ref(),
        Some(&bound_line::Source::Single(Box::new(LineTerm {
            kind: Some(line_term::Kind::Segment("n000001".into())),
            ..Default::default()
        })))
    );

    // 2. End-to-end parity against the real `lower` binary: direct and
    //    `--rename=reversed` proxied runs must both draw identically.
    let shape_u = shape_on("m1", "su", rect(200, 1800, 700, 2200));
    let shape_l = shape_on("m1", "sl", rect(200, 200, 700, 600));
    graph.correspondences[0].free = Vec::new();
    let real_req = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(Request {
            completion: Completion::RULE.into(),
            rules: MessageField::some(gf180_pdk()),
            graph: MessageField::some(graph),
            circuit: MessageField::some(Circuit {
                name: "top".into(),
                module: MessageField::some(Module {
                    name: "top".into(),
                    ports: ["su", "sl"]
                        .into_iter()
                        .map(|name| Port {
                            name: name.into(),
                            direction: port::Direction::INOUT.into(),
                            ..Default::default()
                        })
                        .collect(),
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["su".into(), "sl".into()],
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            pins: vec![
                RowPin {
                    name: "p_u".into(),
                    shape: MessageField::some(shape_u.clone()),
                    ..Default::default()
                },
                RowPin {
                    name: "p_l".into(),
                    shape: MessageField::some(shape_l.clone()),
                    ..Default::default()
                },
            ],
            placed: MessageField::some(Placed {
                shapes: vec![shape_u, shape_l],
                extent: MessageField::some(rect(0, 0, 1800, 2400)),
                bound_lines: vec![
                    BoundLine {
                        label: "seg_u_at_2000".into(),
                        axis: LineAxis::Y.into(),
                        at_nm: 2000,
                        source: Some(bound_line::Source::Single(Box::new(LineTerm {
                            kind: Some(line_term::Kind::Segment("seg_u".into())),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    BoundLine {
                        label: "mid_at_1200".into(),
                        axis: LineAxis::Y.into(),
                        at_nm: 1200,
                        source: Some(bound_line::Source::Midpoint(Box::new(LineMidpoint {
                            first: MessageField::some(LineTerm {
                                kind: Some(line_term::Kind::Segment("seg_u".into())),
                                ..Default::default()
                            }),
                            second: MessageField::some(LineTerm {
                                kind: Some(line_term::Kind::Node("b_l".into())),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    BoundLine {
                        label: "mirror_at_1200".into(),
                        axis: LineAxis::Y.into(),
                        at_nm: 1200,
                        source: Some(bound_line::Source::Mirror(Box::new(MirrorAxis {
                            name: "my".into(),
                            sources: vec![MirrorSource {
                                kind: Some(mirror_source::Kind::Correspondence("sym_y".into())),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let req_bytes = real_req.encode_to_vec();
    let direct = run_real_lower(&req_bytes);
    let proxied = run_proxied_real_lower(&dir.join("rec_real"), &req_bytes);
    let Some(result::Result::Drawn(d_direct)) = direct.result else {
        panic!("expected direct Drawn, got {:?}", direct.result);
    };
    let Some(result::Result::Drawn(d_proxied)) = proxied.result else {
        panic!("expected proxied Drawn, got {:?}", proxied.result);
    };
    assert_eq!(
        shape_multiset(&d_direct.shapes),
        shape_multiset(&d_proxied.shapes),
        "proxied --rename=reversed bound-line drawing must match direct lower"
    );
}
