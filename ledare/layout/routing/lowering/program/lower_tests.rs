// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The program's command line, its exit statuses and its writes: a wrong
//! command line (2), a limit that isn't one among them, and help (0); the
//! limits that it lowers at, which every result names, a build's where no
//! flag gives them; a request that it can't read (4), that
//! doesn't decode, of no kind or that its conversion refuses (1), in the
//! conversion's words, a path that isn't UTF-8 among them; rows of two
//! frames where no frames stand, refused where the solve moves them (0),
//! and drawn where nothing moves them, rows of one frame drawing as rows of
//! none; one that draws (0), its result and its trace; a trace whose header or event can't be
//! written (4), with no result; a stdout that can't be written (4); and a
//! result written whole or not at all, beside it under a name 18 bytes
//! longer, one whose write fails partway (4) leaving the last.

use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

use super::*;

fn args(given: &[&str]) -> Vec<OsString> {
    given.iter().map(OsString::from).collect()
}

/// The program run on `argv` in `here` with `input` on stdin: its status,
/// stdout and stderr.
fn ran(argv: &[&str], here: &Path, input: &[u8]) -> (u8, Vec<u8>, String) {
    ran_os(&args(argv), here, input)
}

fn ran_os(argv: &[OsString], here: &Path, input: &[u8]) -> (u8, Vec<u8>, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run(argv, here, &mut &input[..], &mut out, &mut err);
    (status, out, String::from_utf8(err).expect("text"))
}

/// A directory of the test's own.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).expect("a directory");
    made
}

#[test]
fn the_command_line_is_read_strictly_with_lexopt() {
    let lower = |request: &str, result: &str, trace: Option<&str>| Asked::Lower {
        request: request.into(),
        result: result.into(),
        trace: trace.map(OsString::from),
        limits: Limits::DEFAULT,
    };
    assert_eq!(asked(&args(&["-", "-"])), lower("-", "-", None));
    assert_eq!(
        asked(&args(&["--trace=t", "a", "b"])),
        lower("a", "b", Some("t"))
    );
    assert_eq!(
        asked(&args(&["a", "--trace=t", "b"])),
        lower("a", "b", Some("t"))
    );
    assert_eq!(
        asked(&args(&["--trace=-1", "a", "b"])),
        lower("a", "b", Some("-1"))
    );
    assert_eq!(
        asked(&args(&["--trace=-x y", "a", "b"])),
        lower("a", "b", Some("-x y"))
    );
    assert_eq!(asked(&args(&["--", "-x", "b"])), lower("-x", "b", None));
    assert_eq!(
        asked(&args(&["--", "-1", "-0.5"])),
        lower("-1", "-0.5", None)
    );
    assert_eq!(asked(&args(&["--", "-h", "b"])), lower("-h", "b", None));
    assert_eq!(asked(&args(&["a", "-h"])), Asked::Help);
    assert_eq!(asked(&args(&["--help"])), Asked::Help);
    for (wrong, why) in [
        (&["only-one"][..], "missing result"),
        (&[][..], "missing request, result"),
        (&["a", "b", "c"][..], "unexpected argument \"c\""),
        (&["--", "a", "b", "--"][..], "unexpected argument \"--\""),
        (&["--tr=t", "a", "b"][..], "unexpected option \"--tr\""),
        (&["-1", "-0.5"][..], "unexpected option \"-1\""),
        (&["-1e3", "a", "b"][..], "unexpected option \"-1\""),
        (
            &["a", "--trace", "t", "b"][..],
            "--trace requires --trace=<value>",
        ),
        (
            &["a", "b", "--trace", "-x"][..],
            "--trace requires --trace=<value>",
        ),
        (
            &["a", "b", "--trace"][..],
            "--trace requires --trace=<value>",
        ),
        (&["-h=x"][..], "-h/--help does not take a value"),
        (&["--help=x"][..], "-h/--help does not take a value"),
        (&["-hx"][..], "-h/--help does not take a value"),
        (&["-hh"][..], "-h/--help does not take a value"),
    ] {
        assert_eq!(asked(&args(wrong)), Asked::Wrong(why.into()), "{wrong:?}");
    }
    // Non-UTF-8 unexpected positional and non-UTF-8 option name format with
    // lossy U+FFFD inside `{:?}` rather than byte escapes.
    assert_eq!(
        asked(&[
            OsString::from("a"),
            OsString::from("b"),
            OsString::from_vec(b"extra_\xff".to_vec()),
        ]),
        Asked::Wrong("unexpected argument \"extra_\u{fffd}\"".into())
    );
    assert_eq!(
        asked(&[OsString::from_vec(b"--bad_\xff=1".to_vec())]),
        Asked::Wrong("unexpected option \"--bad_\u{fffd}\"".into())
    );
    assert_eq!(
        asked(&[OsString::from_vec(b"-\xff".to_vec())]),
        Asked::Wrong("unexpected option \"-\u{fffd}\"".into())
    );
    // Literal newline vs literal `\n` in an unexpected argument format
    // distinctly on two lines.
    let Asked::Wrong(why_nl) = asked(&args(&["a", "b", "bad\narg"])) else {
        panic!("expected Wrong");
    };
    let Asked::Wrong(why_bs) = asked(&args(&["a", "b", "bad\\narg"])) else {
        panic!("expected Wrong");
    };
    let err_nl = format_usage_error(&why_nl);
    let err_bs = format_usage_error(&why_bs);
    assert_eq!(err_nl.lines().count(), 2, "{err_nl:?}");
    assert_eq!(err_bs.lines().count(), 2, "{err_bs:?}");
    assert_ne!(err_nl, err_bs);
}

#[test]
fn the_limits_are_read_strictly_with_last_winning() {
    // Each limit as `--name=value`, among the paths and `--trace`, before
    // `--`; one given twice counts as given last (with every occurrence
    // validated), and one left out is a build's: 50 units a level, 100,000
    // conflicts a search and 200 units a metric
    // (decisions/routing.md, "Budget the metric solve's work ...").
    // A limit below a build's is a limit too. After `--` a flag is a path.
    // The narrowing's solves follow the work limit, a fifth of it, as a
    // build's 10 is of its 50 (`Limits::narrow_of`).
    let lower = |limits: Limits| Asked::Lower {
        request: "a".into(),
        result: "b".into(),
        trace: None,
        limits,
    };
    assert_eq!(
        asked(&args(&[
            "--work-limit=20",
            "a",
            "--conflict-limit=200000",
            "b",
            "--budget=220",
            "--workers=4",
        ])),
        lower(Limits {
            work: 20.0,
            conflicts: 200_000,
            budget: 220.0,
            workers: 4,
            narrow: 4.0,
        })
    );
    assert_eq!(
        asked(&args(&["--work-limit=20", "--work-limit=0.5", "a", "b"])),
        lower(Limits {
            work: 0.5,
            narrow: 0.1,
            ..Limits::DEFAULT
        })
    );
    assert_eq!(
        asked(&args(&[
            "--conflict-limit=10",
            "--conflict-limit=20",
            "a",
            "b",
        ])),
        lower(Limits {
            conflicts: 20,
            ..Limits::DEFAULT
        })
    );
    assert_eq!(
        asked(&args(&["--budget=50", "--budget=1e3", "a", "b"])),
        lower(Limits {
            budget: 1000.0,
            ..Limits::DEFAULT
        })
    );
    assert_eq!(
        asked(&args(&["--workers=8", "--workers=2", "a", "b"])),
        lower(Limits {
            workers: 2,
            ..Limits::DEFAULT
        })
    );
    assert_eq!(
        asked(&args(&["--", "--budget=1", "b"])),
        Asked::Lower {
            request: "--budget=1".into(),
            result: "b".into(),
            trace: None,
            limits: Limits::DEFAULT,
        }
    );
}

#[test]
fn a_limit_that_isnt_one_is_a_wrong_command_line() {
    // A work limit or a budget is a positive, finite double, and a conflict
    // limit a whole number from 1 to 2^63 - 1, CP-SAT's parameter: 0, a
    // negative, a word, an infinity, a NaN, a fraction of conflicts and a
    // number past 64 bits are refused, each in words that name the flag
    // and quote the value; a flag without `=<value>` requires `--flag=<value>`.
    // Every occurrence is validated, so a later valid value cannot mask an
    // earlier invalid or non-UTF-8 one. Each is exit 2, its usage first.
    let units =
        |flag: &str, value: &str| format!("{flag}: {value:?} is not a positive, finite double");
    let whole = |value: &str| {
        format!(
            "--conflict-limit: {value:?} is not a whole number from 1 to \
             9223372036854775807"
        )
    };
    let worker =
        |value: &str| format!("--workers: {value:?} is not a whole number from 1 to 2147483647");
    let mut cases: Vec<(Vec<String>, String)> = Vec::new();
    for flag in ["--work-limit", "--budget"] {
        for value in ["0", "-1", "ten", "inf", "nan", "1e400", ""] {
            cases.push((vec![format!("{flag}={value}")], units(flag, value)));
        }
        // Repeated bad-first, valid-second must still be refused.
        cases.push((
            vec![format!("{flag}=0"), format!("{flag}=5")],
            units(flag, "0"),
        ));
        // Space-separated values and bare flags are refused.
        for extra in ["-1", "5", "-1e3"] {
            cases.push((
                vec![flag.into(), extra.into()],
                format!("{flag} requires {flag}=<value>"),
            ));
        }
        cases.push((vec![flag.into()], format!("{flag} requires {flag}=<value>")));
    }
    for value in ["0", "-5", "1.5", "1e3", "9223372036854775808"] {
        cases.push((vec![format!("--conflict-limit={value}")], whole(value)));
    }
    cases.push((
        vec!["--conflict-limit=0".into(), "--conflict-limit=10".into()],
        whole("0"),
    ));
    cases.push((
        vec!["--conflict-limit".into(), "-5".into()],
        "--conflict-limit requires --conflict-limit=<value>".into(),
    ));
    cases.push((
        vec!["--conflict-limit".into()],
        "--conflict-limit requires --conflict-limit=<value>".into(),
    ));
    for value in ["0", "-2", "1.5", "four", "2147483648"] {
        cases.push((vec![format!("--workers={value}")], worker(value)));
    }
    cases.push((
        vec!["--workers=0".into(), "--workers=2".into()],
        worker("0"),
    ));
    cases.push((
        vec!["--workers".into(), "-2".into()],
        "--workers requires --workers=<value>".into(),
    ));
    cases.push((
        vec!["--workers".into()],
        "--workers requires --workers=<value>".into(),
    ));
    let here = directory("limits");
    for (flags, why) in cases {
        let mut argv: Vec<&str> = vec!["-", "-"];
        argv.extend(flags.iter().map(String::as_str));
        assert_eq!(asked(&args(&argv)), Asked::Wrong(why.clone()), "{flags:?}");
        let (status, out, err) = ran(&argv, &here, b"");
        assert_eq!(
            (status, out.len(), err),
            (2, 0, format!("{USAGE_LINES}\nlower: error: {why}\n")),
            "{flags:?}"
        );
    }
    // Non-UTF-8 limit values are refused with lossy U+FFFD inside `{:?}`,
    // including when followed by a valid repeat.
    for (flag, valid) in [
        ("--work-limit", "5"),
        ("--conflict-limit", "100"),
        ("--budget", "50"),
        ("--workers", "2"),
    ] {
        let mut bad = format!("{flag}=bad").into_bytes();
        bad.push(0xff);
        let expected = format!("{flag} value is not UTF-8: \"bad\u{fffd}\"");
        assert_eq!(
            asked(&[
                OsString::from_vec(bad.clone()),
                OsString::from("-"),
                OsString::from("-"),
            ]),
            Asked::Wrong(expected.clone()),
            "{flag} single"
        );
        assert_eq!(
            asked(&[
                OsString::from_vec(bad),
                OsString::from(format!("{flag}={valid}")),
                OsString::from("-"),
                OsString::from("-"),
            ]),
            Asked::Wrong(expected),
            "{flag} bad-first"
        );
    }
}

#[test]
fn a_wrong_command_line_is_2_and_help_0() {
    let here = directory("usage");
    let (status, out, err) = ran(&["only-one"], &here, b"");
    assert_eq!((status, out.len()), (2, 0));
    assert_eq!(
        err,
        format!("{USAGE_LINES}\nlower: error: missing result\n")
    );
    let (status, out, err) = ran(&["--help"], &here, b"");
    assert_eq!((status, err.as_str()), (0, ""));
    assert_eq!(String::from_utf8(out).expect("text"), HELP);
}

#[test]
fn process_exit_codes_and_streams_match_the_contract() {
    let here = directory("process_cli");
    let run_proc = |argv: &[OsString]| {
        Command::new(program())
            .args(argv)
            .current_dir(&here)
            .env("BUILD_WORKING_DIRECTORY", &here)
            .output()
            .expect("spawn lower")
    };

    // Parser refusals exit 2, write nothing to stdout, and write the two-line
    // usage and error to stderr whole.
    for (argv, expected_error) in [
        (args(&["only-one"]), "missing result"),
        (
            args(&["--bogus=1", "-", "-"]),
            "unexpected option \"--bogus\"",
        ),
        (
            args(&["--work-limit", "5", "-", "-"]),
            "--work-limit requires --work-limit=<value>",
        ),
        (
            args(&["--work-limit=-1", "-", "-"]),
            "--work-limit: \"-1\" is not a positive, finite double",
        ),
        (args(&["--help=1"]), "-h/--help does not take a value"),
        (args(&["-hx"]), "-h/--help does not take a value"),
        (
            vec![
                OsString::from_vec(b"--work-limit=bad\xff".to_vec()),
                OsString::from("-"),
                OsString::from("-"),
            ],
            "--work-limit value is not UTF-8: \"bad\u{fffd}\"",
        ),
    ] {
        let output = run_proc(&argv);
        assert_eq!(output.status.code(), Some(2), "argv={argv:?}");
        assert!(
            output.stdout.is_empty(),
            "argv={argv:?}, stdout={:?}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!("{USAGE_LINES}\nlower: error: {expected_error}\n"),
            "argv={argv:?}"
        );
    }

    // `-h` and `--help` exit 0, write HELP to stdout, and write nothing to stderr.
    for help in ["-h", "--help"] {
        let output = run_proc(&args(&[help]));
        assert_eq!(output.status.code(), Some(0), "help={help}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), HELP, "help={help}");
        assert!(
            output.stderr.is_empty(),
            "help={help}, stderr={:?}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn a_request_that_it_cant_read_is_4() {
    let here = directory("unread");
    let (status, out, err) = ran(&["missing.binpb", "-"], &here, b"");
    assert_eq!((status, out.len()), (4, 0));
    assert!(
        err.starts_with("lower: can't read missing.binpb: "),
        "{err}"
    );
}

#[test]
fn a_malformed_request_is_1_in_lower_pys_words() {
    let here = directory("malformed");
    // Bytes that don't decode: a field of wire type 7, which none has.
    let (status, _, err) = ran(&["-", "-"], &here, &[0x0f]);
    assert_eq!(status, 1);
    assert!(err.starts_with("lower: can't decode -: "), "{err}");
    // No kind, and a first request whose conversion refuses it, in the
    // conversion's words, which name the field (the crate `messages`'
    // tests hold the conversion's refusals).
    let unset = lowering::LoweringRequest::default().encode_to_vec();
    let (status, _, err) = ran(&["-", "-"], &here, &unset);
    assert_eq!(
        (status, err.as_str()),
        (
            1,
            "lower: - is malformed: request: its kind (first, drawing, room or needed_room) \
             is unset\n"
        )
    );
    let first = lowering::LoweringRequest {
        request: Some(Kind::First(Box::default())),
        ..Default::default()
    };
    std::fs::write(here.join("first.binpb"), first.encode_to_vec()).expect("written");
    let (status, out, err) = ran(&["first.binpb", "out.binpb"], &here, b"");
    assert_eq!(
        (status, out.len(), err.as_str()),
        (
            1,
            0,
            "lower: first.binpb is malformed: request.rules: unset\n"
        )
    );
    assert!(!here.join("out.binpb").exists());
}

/// A request of more elements than buffa's default decoder reads: 32 MiB of
/// them, which a layout of some 200,000 shapes makes, is its limit.
fn request_past_buffas_limit() -> lowering::LoweringRequest {
    let pin = placed_rust_proto::ledare::rows::Pin {
        name: "p".into(),
        ..Default::default()
    };
    lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(lowering::Request {
            pins: vec![pin; 600_000],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn the_build_decoder_reads_a_message_that_buffas_default_refuses() {
    let request = request_past_buffas_limit();
    let bytes = request.encode_to_vec();
    let refused = lowering::LoweringRequest::decode_from_slice(&bytes)
        .expect_err("the request is past buffa's default limit, or the test proves nothing");
    assert_eq!(refused.to_string(), "element memory limit exceeded");
    let decoded = build_decode::decode::<lowering::LoweringRequest>(&bytes).expect("decodes");
    assert_eq!(decoded, request);
}

#[test]
fn a_request_past_buffas_default_limit_decodes_in_the_program() {
    let here = directory("large");
    let bytes = request_past_buffas_limit().encode_to_vec();
    let (status, _, err) = ran(&["-", "-"], &here, &bytes);
    // Past decoding, the conversion refuses it, as it refuses a first request
    // of no rules.
    assert_eq!(status, 1, "{err}");
    assert_eq!(err, "lower: - is malformed: request.rules: unset\n");
}

/// A first request on sky130A of two native rows alone, `names` top to
/// bottom, the upper at y = 200 and the lower at 0, each 100 nm square, of
/// the frames `frames`, and no frames given, their gaps' least `least`:
/// nothing to route, but its single-cut pass frees the upper row, as every
/// row but the bottom one of a stack, and its solve takes that row's offset
/// as the rows' span.
fn two_rows_first(names: [&str; 2], frames: [&str; 2], least: &[i64]) -> lowering::Request {
    use cell_rust_proto::ledare::Rect;
    use placed_rust_proto::ledare::rows::Row;
    let mut first = lowering::Request {
        completion: buffa::EnumValue::from(lowering::request::Completion::RULE),
        rules: buffa::MessageField::some(sky130a()),
        ..Default::default()
    };
    let circuit = first.circuit.get_or_insert_default();
    circuit.name = "stack".into();
    circuit.module.get_or_insert_default().name = "stack".into();
    first.graph.get_or_insert_default();
    let rows = first
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    for ((name, y0), frame) in names.into_iter().zip([200, 0]).zip(frames) {
        rows.rows.push(Row {
            name: name.into(),
            offset: y0,
            envelope: buffa::MessageField::some(Rect {
                x0: 0,
                y0,
                x1: 100,
                y1: y0 + 100,
                ..Default::default()
            }),
            frame: frame.into(),
            ..Default::default()
        });
    }
    rows.least = least.to_vec();
    first
}

/// `two_rows_first`'s rows, upper above lower, lowered as a first request.
fn two_rows(frames: [&str; 2], least: &[i64]) -> Vec<u8> {
    lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(two_rows_first(
            ["upper", "lower"],
            frames,
            least,
        )))),
        ..Default::default()
    }
    .encode_to_vec()
}

/// `two_rows_first`'s rows drawn as they stand: a drawing request whose
/// decision decides nothing, and whose rows are its first request's, so
/// that it moves no row.
fn two_rows_drawn(names: [&str; 2], frames: [&str; 2], least: &[i64]) -> Vec<u8> {
    let first = two_rows_first(names, frames, least);
    let native_rows = first
        .placed
        .as_option()
        .expect("placed")
        .native_rows
        .clone();
    // The decided point: the cell's box alone, the rows' envelopes, 0 to
    // 100 nm across and 0 to 300 up, as nothing else is drawn.
    let point = [
        ("$box.bottom", 0),
        ("$box.left", 0),
        ("$box.right", 100),
        ("$box.top", 300),
    ]
    .map(|(variable, value)| lowering::Coordinate {
        variable: variable.into(),
        value,
        ..Default::default()
    });
    let decision = lowering::Decision {
        clusters: buffa::MessageField::some(lowering::Clusters::default()),
        discovery: buffa::MessageField::some(lowering::Discovery::default()),
        work: buffa::MessageField::some(lowering::Work::default()),
        levels: buffa::MessageField::some(lowering::DecidedLevels::default()),
        bounds: buffa::MessageField::some(lowering::DecidedBounds::default()),
        point: point.to_vec(),
        ..Default::default()
    };
    lowering::LoweringRequest {
        request: Some(Kind::Drawing(Box::new(lowering::Drawing {
            first: buffa::MessageField::some(first),
            decision: buffa::MessageField::some(decision),
            native_rows,
            ..Default::default()
        }))),
        ..Default::default()
    }
    .encode_to_vec()
}

#[test]
fn rows_of_two_frames_where_none_stand_are_refused_where_the_solve_moves_them() {
    // Upper of frame left above lower of frame right, and no frames: the
    // solve takes them as one stack, frees upper and names its offset as
    // the rows' span, but the gaps pair rows only within one frame, none
    // here, so no relation names upper, and the metric met a term of a
    // variable that it never made, a bug's panic (exit 3). The pass that
    // optimizes the span refuses the rows (row_places.rs's `span_held`),
    // the request's failure, written as its result (exit 0).
    let here = directory("rows_of_two_frames");
    let (status, out, err) = ran(&["-", "-"], &here, &two_rows(["left", "right"], &[]));
    assert_eq!((status, err.as_str()), (0, ""));
    let result = lowering::Result::decode_from_slice(&out).expect("a result");
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Refused(refused)) = &failure.failure
    else {
        panic!("a refusal: {failure:?}");
    };
    assert_eq!(
        (refused.kind.as_known(), refused.text.as_str()),
        (
            Some(lowering::refused::Kind::REQUEST),
            "rows upper and lower are in frames 'left' and 'right', where no frames stand: \
             the solve moves the rows as one stack, whose gaps pair neighbours of one frame"
        )
    );
    // The same rows drawn as they stand, and two rows of one name, each
    // where it stands: a drawing that moves no row optimizes no span and
    // moves no row by its name, so it draws them, the cell's box from the
    // lower's bottom, 0, to the upper's top, 300 nm, which its decision
    // gives and the drawing checks. A refusal of such rows in the decoding
    // (exit 1), or wherever the rows are read rather than where the solve
    // moves them, would refuse either.
    for (names, frames, least) in [
        (["upper", "lower"], ["left", "right"], &[][..]),
        (["same", "same"], ["", ""], &[0][..]),
    ] {
        let (status, out, err) = ran(&["-", "-"], &here, &two_rows_drawn(names, frames, least));
        assert_eq!((status, err.as_str()), (0, ""), "{names:?} {frames:?}");
        let result = lowering::Result::decode_from_slice(&out).expect("a result");
        let Some(Given::Drawn(drawn)) = &result.result else {
            panic!("a drawing: {result:?}");
        };
        assert_eq!(
            drawn.objective.as_option().and_then(|o| o.box_height),
            Some(300),
            "{names:?} {frames:?}"
        );
    }
    // Rows of one frame, though it names none, are read as rows of none
    // (''): one stack, its one gap pairing them, so each draws the same,
    // and reports that gap in the frame that its rows name, f or none, the
    // one difference; refusing any frame's name but '' where none stand, or
    // reading such a name as a frame's, would tell them apart otherwise.
    fn gaps(result: &mut lowering::Result) -> &mut Vec<lowering::GapTaken> {
        match &mut result.result {
            Some(Given::Drawn(drawn)) => &mut drawn.choices.get_or_insert_default().gaps,
            other => panic!("a drawing: {other:?}"),
        }
    }
    let drawn = |frames: [&str; 2]| -> lowering::Result {
        let (status, out, err) = ran(&["-", "-"], &here, &two_rows(frames, &[0]));
        assert_eq!((status, err.as_str()), (0, ""), "{frames:?}");
        lowering::Result::decode_from_slice(&out).expect("a result")
    };
    let (mut named, mut unnamed) = (drawn(["f", "f"]), drawn(["", ""]));
    let reported = |result: &mut lowering::Result| -> Vec<(String, String, String)> {
        gaps(result)
            .iter()
            .map(|g| (g.upper.clone(), g.lower.clone(), g.frame.clone()))
            .collect()
    };
    assert_eq!(
        (reported(&mut named), reported(&mut unnamed)),
        (
            vec![("upper".into(), "lower".into(), "f".into())],
            vec![("upper".into(), "lower".into(), String::new())]
        )
    );
    gaps(&mut named)[0].frame.clear();
    assert_eq!(named.encode_to_vec(), unnamed.encode_to_vec());
}

/// A first request on sky130A of a wire up m1 from pin p to pin q, from
/// -10 to +10 um, beside metal of their net drawn before the routing 100
/// nm to its right, joined to both pins: its decide pass draws.
fn wire_request() -> lowering::Request {
    use cell_rust_proto::ledare::{Rect, Shape};
    use circuit_rust_proto::ledare::{Netlist, Port, module, port};
    use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind as NodeKind;
    use graph_rust_proto::ledare::routing::{Node, Pin, Segment, pin, segment};
    let rect = |x0, y0, x1, y1| Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    let shape = |r: Rect| Shape {
        layer: "m1".into(),
        net: "x".into(),
        rect: buffa::MessageField::some(r),
        ..Default::default()
    };
    let h = 10_000;
    let mut m = lowering::Request {
        completion: buffa::EnumValue::from(lowering::request::Completion::RULE),
        rules: buffa::MessageField::some(sky130a()),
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
    let placed = m.placed.get_or_insert_default();
    for r in [
        rect(240, -h, 380, h),
        rect(0, -h, 380, -h + 140),
        rect(0, h - 140, 380, h),
    ] {
        placed.shapes.push(shape(r));
    }
    placed.extent = buffa::MessageField::some(rect(0, -h, 380, h));
    let graph = m.graph.get_or_insert_default();
    for (name, y0, y1) in [("p", -h, -h + 140), ("q", h - 140, h)] {
        m.pins.push(placed_rust_proto::ledare::rows::Pin {
            name: name.into(),
            shape: buffa::MessageField::some(shape(rect(0, y0, 140, y1))),
            ..Default::default()
        });
        graph.nodes.push(Node {
            kind: Some(NodeKind::Pin(Box::new(Pin {
                name: name.into(),
                source: name.into(),
                native_area: buffa::EnumValue::from(pin::NativeArea::OFF),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    graph.segments.push(Segment {
        name: "wire".into(),
        layer: "m1".into(),
        start: "p".into(),
        end: "q".into(),
        direction: buffa::EnumValue::from(segment::Direction::UP),
        ..Default::default()
    });
    m.objects.get_or_insert_default();
    m
}

/// The wire request (`wire_request`) with its wire run from pin p up to the
/// cell's top edge, which a boundary ends it at, rather than to q, and
/// exported there: the edge's reach is the cell's extent, which the metric
/// solves.
fn reaching_request() -> lowering::Request {
    use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind as NodeKind;
    use graph_rust_proto::ledare::routing::{Boundary, Export, Node, boundary};
    let mut m = wire_request();
    m.pins.truncate(1);
    let graph = m.graph.get_or_insert_default();
    graph.nodes.truncate(1);
    graph.nodes.push(Node {
        kind: Some(NodeKind::Boundary(Box::new(Boundary {
            name: "edge".into(),
            layer: "m1".into(),
            side: buffa::EnumValue::from(boundary::Side::TOP),
            ..Default::default()
        }))),
        ..Default::default()
    });
    graph.segments[0].end = "edge".into();
    graph.exports.push(Export {
        net: "x".into(),
        segment: "wire".into(),
        ..Default::default()
    });
    m
}

#[test]
fn a_request_that_draws_is_0_with_the_wire_and_its_trace() {
    // A wire between two pins (`wire_request`), whose decide pass draws:
    // its points stand at the two pins' centres (70 nm inside each end).
    // Both pins fix x at 70 nm. `--trace` writes the request's trace, of
    // its entry, beside the result; what its events hold is no part of the
    // result's contract.
    let here = directory("drawn");
    let message = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(wire_request()))),
        ..Default::default()
    };
    let (status, out, err) = ran(
        &["--trace=traces", "-", "-"],
        &here,
        &message.encode_to_vec(),
    );
    assert_eq!((status, err.as_str()), (0, ""));
    let result = lowering::Result::decode_from_slice(&out).expect("a result");
    let Some(Given::Drawn(drawn)) = result.result else {
        panic!("a drawing");
    };
    assert_eq!(
        drawn
            .points
            .iter()
            .map(|p| (p.name.as_str(), p.x, p.y))
            .collect::<Vec<_>>(),
        [("p", 70, -9930), ("q", 70, 9930)]
    );
    // The existing metal is 100 nm to the right of this wire. The two
    // pins join it to that metal, so the lowering fills that subspacing
    // gap along their common height. The wire's end caps reach 70 nm past
    // its points, to the pins' outer edges. No via or detour was requested.
    let shapes: Vec<_> = drawn
        .shapes
        .iter()
        .map(|owned| {
            let shape = owned.shape.as_option().expect("a shape");
            let r = shape.rect.as_option().expect("a rectangle");
            (
                owned.owner.as_str(),
                shape.layer.as_str(),
                shape.net.as_str(),
                (r.x0, r.y0, r.x1, r.y1),
            )
        })
        .collect();
    assert_eq!(
        shapes,
        [
            ("$native_fill:wire:0", "m1", "x", (140, -10000, 240, 10000)),
            ("wire", "m1", "x", (0, -10000, 140, 10000)),
        ]
    );
    let written = std::fs::read(here.join("traces").join("0.first.binpb")).expect("its trace");
    let trace = Trace::decode_from_slice(&written).expect("a trace");
    assert_eq!(trace.entry, "first");
    assert!(!trace.events.is_empty());
}

/// The limits that `result` names, as the program wrote them.
fn named(result: &lowering::Result) -> (f64, i64, f64, i32) {
    let limits = result.limits.as_option().expect("the result's limits");
    (limits.work, limits.conflicts, limits.budget, limits.workers)
}

#[test]
fn a_result_names_the_limits_that_it_was_solved_at() {
    // The wire (`wire_request`), drawn at a build's limits where no flag
    // gives them, 50 units, 100,000 conflicts, 200 units and 1 worker
    // (written unset, 0) (decisions/routing.md, "Budget the metric solve's
    // work ..."), which its result names; and at raised ones, 100 units,
    // 200,000 conflicts, 400 units and 4 workers, which it names, the same
    // points drawn, as its solves take a sliver of either. A failure names
    // them too: the ruleless request's, refused before any solve.
    let here = directory("named");
    let wire = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(wire_request()))),
        ..Default::default()
    }
    .encode_to_vec();
    let points = |result: &lowering::Result| {
        let Some(Given::Drawn(drawn)) = &result.result else {
            panic!("a drawing: {result:?}");
        };
        drawn
            .points
            .iter()
            .map(|p| (p.name.clone(), p.x, p.y))
            .collect::<Vec<_>>()
    };
    let raised = [
        "--work-limit=100",
        "--conflict-limit=200000",
        "--budget=400",
        "--workers=4",
        "-",
        "-",
    ];
    let (status, out, err) = ran(&["-", "-"], &here, &wire);
    assert_eq!((status, err.as_str()), (0, ""));
    let built = lowering::Result::decode_from_slice(&out).expect("a result");
    assert_eq!(named(&built), (50.0, 100_000, 200.0, 0));
    let (status, out, err) = ran(&raised, &here, &wire);
    assert_eq!((status, err.as_str()), (0, ""));
    let tools = lowering::Result::decode_from_slice(&out).expect("a result");
    assert_eq!(named(&tools), (100.0, 200_000, 400.0, 4));
    assert_eq!(points(&tools), points(&built));
    let ruleless = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(ruleless()))),
        ..Default::default()
    }
    .encode_to_vec();
    let (status, out, _) = ran(&raised, &here, &ruleless);
    assert_eq!(status, 0);
    let failed = lowering::Result::decode_from_slice(&out).expect("a result");
    assert!(matches!(failed.result, Some(Given::Failure(_))));
    assert_eq!(named(&failed), (100.0, 200_000, 400.0, 4));
}

#[test]
fn the_flags_hold_the_requests_solves_to_their_limits() {
    use lowering::__buffa::oneof::work_limit::Limit as L;
    // The wire run to the cell's edge (`reaching_request`), whose solves
    // are the metric's, which it draws at a build's limits; at a budget of
    // 1e-9 units, a nanosecond of CP-SAT's reckoning of its work, less than
    // loading a model takes (cpsat_tests'
    // `each_call_stops_at_its_own_work_limit`), its first solve, its
    // single-cut pass's, runs out of the budget, below a build's work
    // limit, and the failure names the budget at its value, which no one
    // solve meets alone; at a work limit of 1e-9 and a build's budget, the
    // first solve meets its work limit at its first level, the wire
    // length, as the single-cut pass's solve gives no levels before its
    // objective. A program that lowered at a build's limits whatever its
    // flags would draw the wire.
    let here = directory("held");
    let wire = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(reaching_request()))),
        ..Default::default()
    }
    .encode_to_vec();
    let (status, out, err) = ran(&["-", "-"], &here, &wire);
    assert_eq!((status, err.as_str()), (0, ""));
    let built = lowering::Result::decode_from_slice(&out).expect("a result");
    assert!(matches!(built.result, Some(Given::Drawn(_))), "{built:?}");
    let limit = |flag: &str| {
        let (status, out, err) = ran(&[flag, "-", "-"], &here, &wire);
        assert_eq!((status, err.as_str()), (0, ""), "{flag}");
        let result = lowering::Result::decode_from_slice(&out).expect("a result");
        let Some(Given::Failure(failure)) = &result.result else {
            panic!("{flag}: a failure: {result:?}");
        };
        let Some(lowering::__buffa::oneof::failure::Failure::WorkLimit(limit)) = &failure.failure
        else {
            panic!("{flag}: a work limit: {failure:?}");
        };
        (
            limit.out_of_budget,
            limit.what.clone(),
            limit.limit.clone(),
            limit.r#pass.as_known(),
        )
    };
    assert_eq!(
        limit("--budget=1e-9"),
        (
            true,
            String::new(),
            Some(L::Budget(1e-9)),
            Some(lowering::Pass::SINGLE_CUT)
        )
    );
    assert_eq!(
        limit("--work-limit=1e-9"),
        (
            false,
            "the wire length".into(),
            Some(L::Work(1e-9)),
            Some(lowering::Pass::SINGLE_CUT)
        )
    );
}

/// The program as its own binary, to run as a process.
fn program() -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    runfiles
        .rlocation(std::env::var("LOWER_BINARY").expect("the test supplies the program path"))
        .expect("the program")
}

/// A first request of a descriptor of no layout rules, "toy", its circuit,
/// placement and graph empty: its rules' failure, before any trace event
/// or solve.
fn ruleless() -> lowering::Request {
    let mut first = lowering::Request {
        completion: buffa::EnumValue::from(lowering::request::Completion::RULE),
        ..Default::default()
    };
    first.rules.get_or_insert_default().name = "toy".into();
    first
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    first.placed.get_or_insert_default();
    first.graph.get_or_insert_default();
    first
}

/// The program run as its own process in `here` on `argv`, `request` on
/// its stdin, under a file-size limit of `limit` bytes (RLIMIT_FSIZE)
/// that only the child gets: its exit status, stdout and stderr.
fn ran_limited(
    here: &Path,
    argv: &[&str],
    request: &[u8],
    limit: u64,
) -> (Option<i32>, Vec<u8>, String) {
    let mut command = Command::new(program());
    command
        .args(argv)
        .current_dir(here)
        .env("BUILD_WORKING_DIRECTORY", here)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: after fork this calls only setrlimit, which needs no
    // allocation or lock; its argument is a live C-layout value.
    unsafe {
        command.pre_exec(move || {
            let limit = libc::rlimit {
                rlim_cur: limit,
                rlim_max: limit,
            };
            if libc::setrlimit(libc::RLIMIT_FSIZE, &limit) == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        });
    }
    let mut child = command.spawn().expect("the program started");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(request)
        .expect("the request written");
    let output = child.wait_with_output().expect("the program finished");
    let err = String::from_utf8(output.stderr).expect("text");
    (output.status.code(), output.stdout, err)
}

/// Fail a trace's write at `limit` bytes, checking the program's contract
/// for stdout, a new result file and an existing one. Return the trace so
/// far, to distinguish a header failure from an event failure.
fn trace_write_fails(name: &str, first: lowering::Request, limit: u64) -> Vec<u8> {
    let here = directory(name);
    let request = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(first))),
        ..Default::default()
    }
    .encode_to_vec();
    let result_path = here.join("result.binpb");
    for (result, previous) in [
        ("-", None),
        ("result.binpb", None),
        ("result.binpb", Some(&b"last result"[..])),
    ] {
        if let Some(previous) = previous {
            std::fs::write(&result_path, previous).expect("the last result");
        }
        let (status, out, err) =
            ran_limited(&here, &["--trace=traces", "-", result], &request, limit);
        // Trace I/O is the program's own failure (4), even when lowering
        // could return a result. It stops before writing that result, to
        // stdout or a file alike, so the previous result stays unchanged.
        assert_eq!((status, out), (Some(4), Vec::new()), "{result}: {err}");
        // Name the trace, not a result-file write that the same limit
        // could also stop if the trace's error were ignored.
        assert!(
            err.starts_with(&format!(
                "lower: can't write {}: ",
                here.join("traces").display()
            )),
            "{result}: {err}"
        );
        match previous {
            Some(previous) => assert_eq!(
                std::fs::read(&result_path).expect("the last result"),
                previous
            ),
            None => assert!(!result_path.exists()),
        }
    }
    std::fs::read(here.join("traces/0.first.binpb")).expect("the trace so far")
}

#[test]
fn a_result_whose_write_fails_partway_is_4_and_leaves_the_last() {
    // The ruleless request's result, its rules' failure, is 68 bytes:
    // Result's `failure` (field 5) holds Failure's `invalid` (7), which
    // holds its `kind`, TECH_ERROR (2), a tag and a byte, and its `text`,
    // "toy's descriptor has no layout rules", a tag, a length and 36
    // bytes, 40 in all; each message around it adds a tag and a one-byte
    // length, 42 and then 44. Its `limits` (6), a build's, hold two doubles,
    // a tag and 8 bytes each, and 100,000 conflicts, a tag and a varint of
    // 17 bits in 3 bytes, 22 in all, and a tag and a one-byte length, 24.
    let request = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(ruleless()))),
        ..Default::default()
    }
    .encode_to_vec();
    let here = directory("result_cut_short");
    let (status, whole, err) = ran(&["-", "-"], &here, &request);
    assert_eq!((status, whole.len(), err.as_str()), (0, 68, ""));
    // Under a limit of 32 bytes, which nothing else that the program
    // writes meets (its request comes on stdin, and it writes no trace),
    // the temporary's first write takes 32 of the 68 bytes and the next,
    // at the limit, fails with EFBIG, SIGXFSZ ignored: the result's
    // write fails partway, a part of it written. The program says so and
    // exits 4, and removes the temporary rather than putting its part in
    // the last result's place: the last result stays, byte for byte, and
    // alone.
    let path = here.join("result.binpb");
    std::fs::write(&path, b"the last result").expect("the last result");
    let (status, out, err) = ran_limited(&here, &["-", "result.binpb"], &request, 32);
    assert_eq!(
        (status, out, err),
        (
            Some(4),
            Vec::new(),
            format!(
                "lower: can't write result.binpb: {}\n",
                io::Error::from_raw_os_error(libc::EFBIG)
            )
        )
    );
    assert_eq!(
        std::fs::read(&path).expect("the last result"),
        b"the last result"
    );
    let names: Vec<OsString> = std::fs::read_dir(&here)
        .expect("listed")
        .map(|e| e.expect("an entry").file_name())
        .collect();
    assert_eq!(names, [OsString::from("result.binpb")]);
}

#[test]
fn a_trace_header_that_cant_be_written_is_4_and_leaves_no_result() {
    // A first request's header is a string field: its tag, its length and
    // "first" (seven bytes). A one-byte file limit allows only the tag.
    // No layout rules means refusal before any event: a later event's
    // write must not mask a header error that the program ignored.
    let written = trace_write_fails("trace_header_failed", ruleless(), 1);
    assert_eq!(written, [0x0a]);
}

#[test]
fn a_stdout_that_cant_be_written_is_4_and_says_so() {
    // The ruleless request, refused as its rules are built: where stdout
    // takes it, its result is that failure, exit 0. Where stdout can't, a
    // full writer (ENOSPC) or a pipe whose reader is gone (EPIPE, as Rust's
    // runtime ignores SIGPIPE, so the write fails rather than the signal
    // ending the program), the
    // result is lost, which is the program's own I/O: exit 4, stderr naming
    // stdout, `-`, and the write's error, and nothing else. Neither keeps a
    // byte of what was written to it.
    let request = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(ruleless()))),
        ..Default::default()
    }
    .encode_to_vec();
    let here = directory("stdout");
    let ran = |stdout: Stdio, reader_gone: bool| {
        let mut child = Command::new(program())
            .args(["-", "-"])
            .current_dir(&here)
            .env("BUILD_WORKING_DIRECTORY", &here)
            .stdin(Stdio::piped())
            .stdout(stdout)
            .stderr(Stdio::piped())
            .spawn()
            .expect("the program started");
        if reader_gone {
            // Before the request is written, so before the program, which
            // reads the whole request first, writes anything.
            drop(child.stdout.take());
        }
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(&request)
            .expect("the request written");
        let output = child.wait_with_output().expect("the program finished");
        let err = String::from_utf8(output.stderr).expect("text");
        (output.status.code(), output.stdout, err)
    };
    let (status, out, err) = ran(Stdio::piped(), false);
    assert_eq!((status, err.as_str()), (Some(0), ""));
    let result = lowering::Result::decode_from_slice(&out).expect("a result");
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Invalid(invalid)) = &failure.failure
    else {
        panic!("invalid: {failure:?}");
    };
    assert_eq!(
        (invalid.kind.as_known(), invalid.text.as_str()),
        (
            Some(lowering::invalid::Kind::TECH_ERROR),
            "toy's descriptor has no layout rules"
        )
    );
    // Inject a full writer: /dev/full is not available on macOS. The
    // separate process still exercises the runtime's real pipe behavior.
    struct Full;
    impl Write for Full {
        fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
            Err(io::Error::from_raw_os_error(libc::ENOSPC))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut err = Vec::new();
    let status = run(
        &args(&["-", "-"]),
        &here,
        &mut &request[..],
        &mut Full,
        &mut err,
    );
    assert_eq!(
        (status, String::from_utf8(err).expect("text")),
        (
            4,
            format!(
                "lower: can't write -: {}\n",
                io::Error::from_raw_os_error(libc::ENOSPC)
            )
        )
    );
    let (status, out, err) = ran(Stdio::piped(), true);
    assert_eq!(
        (status, out, err),
        (
            Some(4),
            Vec::new(),
            format!(
                "lower: can't write -: {}\n",
                io::Error::from_raw_os_error(libc::EPIPE)
            )
        )
    );
}

#[test]
fn a_trace_event_that_cant_be_written_is_4_and_leaves_no_result() {
    // The same seven-byte header fits whole, leaving no room for the
    // wire request's first assembled event. The trace is still a readable
    // header, but its failed append must prevent the wire's result.
    let header = Trace {
        entry: "first".into(),
        ..Default::default()
    }
    .encode_to_vec();
    let written = trace_write_fails("trace_event_failed", wire_request(), header.len() as u64);
    let trace = Trace::decode_from_slice(&written).expect("the whole header");
    assert_eq!((trace.entry.as_str(), trace.events.len()), ("first", 0));
}

#[test]
fn an_unexpected_panic_is_3_and_leaves_no_result() {
    // No accepted request is meant to cause a bug. Inject one through the
    // program's reader: main's same guard must catch it before a result
    // replaces the last file, rather than turning it into a failure of
    // the request (which would exit 0 and write a result).
    struct Panicking;
    impl Read for Panicking {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            panic!("a bug");
        }
    }
    let here = directory("panicked");
    let path = here.join("result.binpb");
    std::fs::write(&path, b"last result").expect("written");
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = guarded(|| {
        run(
            &args(&["-", "result.binpb"]),
            &here,
            &mut Panicking,
            &mut out,
            &mut err,
        )
    });
    assert_eq!((status, out), (3, Vec::new()));
    assert_eq!(
        std::fs::read(path).expect("the last result"),
        b"last result"
    );
}

#[test]
fn a_refusal_of_the_assembly_is_its_result_written_whole() {
    // The written drawing request's first request, its order naming an
    // object that the request doesn't hold, which the assembly refuses
    // (the crate `graph_rows`' `graph_orders`): the refusal its result, and
    // its trace no event, the assembly's ending in it.
    let mut drawing = lowering::Drawing::decode_from_slice(&drawing()).expect("the drawing");
    drawing.first.get_or_insert_default().rules = buffa::MessageField::some(sky130a());
    let first = drawing.first.as_option().expect("a first request").clone();
    let message = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(first))),
        ..Default::default()
    };
    let here = directory("assembly_refused");
    let (status, out, err) = ran(
        &["--trace=traces", "-", "-"],
        &here,
        &message.encode_to_vec(),
    );
    assert_eq!((status, err.as_str()), (0, ""));
    let result = lowering::Result::decode_from_slice(&out).expect("a result");
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Refused(refused)) = &failure.failure
    else {
        panic!("a refusal: {failure:?}");
    };
    assert_eq!(
        (refused.kind.as_known(), refused.text.as_str()),
        (
            Some(lowering::refused::Kind::REQUEST),
            "orders[0]: unknown or empty object row.lower"
        )
    );
    let written = std::fs::read(here.join("traces/0.first.binpb")).expect("its trace");
    let trace = Trace::decode_from_slice(&written).expect("a trace");
    assert_eq!((trace.entry.as_str(), trace.events.len()), ("first", 0));
}

/// A file of the runfiles, by the path that the test supplies in its environment.
fn runfile(env_key: &str) -> Vec<u8> {
    let path = std::env::var(env_key).expect("the test supplies the runfiles path");
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes")
}

/// testdata/drawing.txtpb, which the build writes as its binary.
fn drawing() -> Vec<u8> {
    runfile("DRAWING")
}

/// sky130A's descriptor.
fn sky130a() -> pdk_rust_proto::ledare::Pdk {
    pdk_rust_proto::ledare::Pdk::decode_from_slice(&runfile("SKY130A")).expect("a descriptor")
}

#[test]
fn a_failure_on_the_way_is_its_result_written_whole() {
    // The written drawing request's first request, of a descriptor of no
    // layout rules: the rules' failure (the passes' own cases hold its
    // words), written as the result, exit 0, to a file and to stdout alike,
    // its trace begun.
    let drawing = lowering::Drawing::decode_from_slice(&drawing()).expect("the drawing");
    let first = drawing.first.as_option().expect("a first request").clone();
    let message = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(first))),
        ..Default::default()
    };
    let here = directory("failed");
    let (status, out, err) = ran(
        &["--trace=traces", "-", "result.binpb"],
        &here,
        &message.encode_to_vec(),
    );
    assert_eq!((status, out.len(), err.as_str()), (0, 0, ""));
    let written = std::fs::read(here.join("result.binpb")).expect("the result");
    let result = lowering::Result::decode_from_slice(&written).expect("a result");
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Invalid(invalid)) = &failure.failure
    else {
        panic!("invalid: {failure:?}");
    };
    assert_eq!(
        (invalid.kind.as_known(), invalid.text.as_str()),
        (
            Some(lowering::invalid::Kind::TECH_ERROR),
            "toy's descriptor has no layout rules"
        )
    );
    let trace = std::fs::read(here.join("traces").join("0.first.binpb")).expect("its trace");
    assert_eq!(
        Trace::decode_from_slice(&trace).expect("a trace").entry,
        "first"
    );
    let (status, out, _) = ran(&["-", "-"], &here, &message.encode_to_vec());
    assert_eq!((status, out), (0, written));
}

#[test]
fn a_result_is_written_whole_or_not_at_all() {
    let here = directory("written");
    let path = here.join("result.binpb");
    written(&path, b"first").expect("written");
    written(&path, b"second").expect("written again");
    assert_eq!(std::fs::read(&path).expect("read"), b"second");
    // As open() makes a file: for its owner, group and others, as the umask
    // lets, which is at most 0o666.
    let mode = std::fs::metadata(&path)
        .expect("its mode")
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0);
    assert_eq!(mode & 0o600, 0o600);
    // A place that it can't replace, a directory: what was there stays, and
    // nothing is left beside it.
    let taken = here.join("taken");
    std::fs::create_dir(&taken).expect("a directory");
    std::fs::write(taken.join("inside"), b"kept").expect("written");
    assert!(written(&taken, b"lost").is_err());
    // The program must report that same write refusal as its own I/O,
    // exit 4, after lowering a valid request; no result goes to stdout.
    let request = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(wire_request()))),
        ..Default::default()
    };
    let (status, out, err) = ran(&["-", "taken"], &here, &request.encode_to_vec());
    assert_eq!(
        (
            status,
            out.len(),
            err.starts_with("lower: can't write taken:")
        ),
        (4, 0, true)
    );
    assert_eq!(std::fs::read(taken.join("inside")).expect("kept"), b"kept");
    let left: Vec<String> = std::fs::read_dir(&here)
        .expect("listed")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|n| n.ends_with(".partial"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    // A directory that isn't there: nothing written.
    assert!(written(&here.join("missing").join("result.binpb"), b"x").is_err());
}

#[test]
fn a_path_that_isnt_utf8_is_read_as_its_bytes() {
    // Keep the path's bytes through argument parsing for `<request>`,
    // `<result>`, and `--trace`, whether or not the host filesystem permits
    // those names. Diagnostics replace the byte.
    let here = directory("bytes");
    let name = OsString::from_vec(b"request-\xff.binpb".to_vec());
    let result_name = OsString::from_vec(b"result-\xfe.binpb".to_vec());
    let trace_flag = OsString::from_vec(b"--trace=trace-\xfd".to_vec());
    let trace_dir = OsString::from_vec(b"trace-\xfd".to_vec());
    assert_eq!(
        asked(&[trace_flag.clone(), name.clone(), result_name.clone()]),
        Asked::Lower {
            request: name.clone(),
            result: result_name.clone(),
            trace: Some(trace_dir.clone()),
            limits: Limits::DEFAULT,
        }
    );
    if std::fs::write(here.join(&name), b"").is_err() {
        // APFS refuses non-UTF-8 names: report the filesystem's read error
        // (4), without panicking or silently substituting another path.
        let error = std::fs::read(here.join(&name)).expect_err("the name cannot be read");
        let (status, out, err) = ran_os(&[name, "-".into()], &here, b"");
        assert_eq!(
            (status, out, err),
            (
                4,
                Vec::new(),
                format!("lower: can't read request-\u{fffd}.binpb: {error}\n")
            )
        );
        return;
    }
    // An empty request of no kind is malformed (1) where the name is valid.
    let (status, out, err) = ran_os(&[name, "-".into()], &here, b"");
    assert_eq!((status, out.len()), (1, 0));
    assert!(
        err.starts_with("lower: request-\u{fffd}.binpb is malformed: request: its kind"),
        "{err}"
    );
    // Non-UTF-8 `--trace` and `<result>` write their files at the raw byte paths.
    let ruleless_req = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(ruleless()))),
        ..Default::default()
    }
    .encode_to_vec();
    let (status, out, err) = ran_os(
        &[trace_flag, "-".into(), result_name.clone()],
        &here,
        &ruleless_req,
    );
    assert_eq!((status, out.len(), err.as_str()), (0, 0, ""));
    assert!(here.join(&result_name).exists());
    assert!(here.join(&trace_dir).join("0.first.binpb").exists());
}

#[test]
fn process_non_utf8_build_working_directory_resolves_relative_paths() {
    // `main` reads `BUILD_WORKING_DIRECTORY` via `var_os`, so a non-UTF-8
    // directory resolves relative `<request>` and `<result>` paths under it
    // rather than falling back to `.` (`current_dir`).
    let parent = directory("non_utf8_bwd");
    let bwd = parent.join(OsString::from_vec(b"dir-\xff".to_vec()));
    let request = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(ruleless()))),
        ..Default::default()
    }
    .encode_to_vec();
    if std::fs::create_dir(&bwd).is_err() {
        // APFS refuses non-UTF-8 directory names: placing `req.binpb` in
        // `parent` (`.`) ensures a fallback to `.` would succeed (0) instead
        // of failing to read under `bwd` (4).
        std::fs::write(parent.join("req.binpb"), &request).expect("request written");
        let output = Command::new(program())
            .args(["req.binpb", "res.binpb"])
            .current_dir(&parent)
            .env("BUILD_WORKING_DIRECTORY", &bwd)
            .output()
            .expect("spawn lower");
        assert_eq!(output.status.code(), Some(4));
        assert!(output.stdout.is_empty());
        assert!(!parent.join("res.binpb").exists());
        return;
    }
    std::fs::write(bwd.join("req.binpb"), &request).expect("request written");
    let output = Command::new(program())
        .args(["req.binpb", "res.binpb"])
        .current_dir(&parent)
        .env("BUILD_WORKING_DIRECTORY", &bwd)
        .output()
        .expect("spawn lower");
    assert_eq!(
        (
            output.status.code(),
            output.stdout.len(),
            String::from_utf8_lossy(&output.stderr).into_owned()
        ),
        (Some(0), 0, String::new())
    );
    assert!(!parent.join("res.binpb").exists());
    let written = std::fs::read(bwd.join("res.binpb")).expect("result written under bwd");
    let result = lowering::Result::decode_from_slice(&written).expect("decoded result");
    assert!(matches!(result.result, Some(Given::Failure(_))));
}

#[test]
fn a_result_takes_a_name_as_long_as_lower_py_takes() {
    // Its temporary, `.<name>.<eight>.partial`, is 18 bytes past the name,
    // which a name of 237 bytes keeps within a file name's 255 and one of
    // 238 passes: that one fails (ENAMETOOLONG), nothing left beside it.
    let here = directory("long");
    let long = here.join("x".repeat(237));
    written(&long, b"kept").expect("written");
    assert_eq!(std::fs::read(&long).expect("read"), b"kept");
    let longer = here.join("y".repeat(238));
    let failed = written(&longer, b"lost").expect_err("a name too long");
    assert_eq!(failed.raw_os_error(), Some(libc::ENAMETOOLONG), "{failed}");
    let names: Vec<OsString> = std::fs::read_dir(&here)
        .expect("listed")
        .map(|e| e.expect("an entry").file_name())
        .collect();
    assert_eq!(names, [OsString::from("x".repeat(237))]);
    // A temporary's form: eight of `LETTERS` between the dots.
    let (temporary, file) = beside(&here, OsStr::new("r")).expect("made");
    drop(file);
    let made = temporary
        .file_name()
        .expect("a name")
        .to_str()
        .expect("text");
    assert_eq!((&made[..3], &made[11..]), (".r.", ".partial"), "{made}");
    assert!(made[3..11].bytes().all(|b| LETTERS.contains(&b)), "{made}");
}

#[test]
fn no_room_is_its_result_written_whole() {
    // The written room's request, its failed request the written drawing
    // request's first, of sky130A's rules and no native rows: no room,
    // exit 0.
    let mut room = lowering::RoomRequest::decode_from_slice(&runfile("ROOM_REQUEST"))
        .expect("the room's request");
    let drawing = lowering::Drawing::decode_from_slice(&drawing()).expect("the drawing");
    let mut first = drawing.first.as_option().expect("a first request").clone();
    first.rules = buffa::MessageField::some(sky130a());
    first.placed.get_or_insert_default().native_rows = buffa::MessageField::none();
    room.request = buffa::MessageField::some(first);
    let message = lowering::LoweringRequest {
        request: Some(Kind::Room(Box::new(room))),
        ..Default::default()
    };
    let here = directory("no_room");
    let (status, out, err) = ran(&["-", "-"], &here, &message.encode_to_vec());
    assert_eq!((status, err.as_str()), (0, ""));
    let result = lowering::Result::decode_from_slice(&out).expect("a result");
    assert_eq!(result.result, Some(Given::NoRoom(true)));
}
