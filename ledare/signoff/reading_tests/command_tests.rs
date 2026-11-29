// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for `tests_program::command`'s native Rust `--option=value` parser
//! (proposals/done/layout_in_rust.md, step 19d-1).

use super::*;

fn strings(argv: &[&str]) -> Vec<String> {
    argv.iter().map(|a| a.to_string()).collect()
}

fn refused_words(argv: &[&str]) -> String {
    match parse("reading", READING, &strings(argv)) {
        Err(refused) => refused.printed(),
        Ok(parsed) => panic!("{argv:?} parsed: {parsed:?}"),
    }
}

/// Exact `--option=value` options are parsed for stored (last wins) and
/// appended (in order) options, including empty values, values containing `=`,
/// values starting with `-` or `--`, and values with spaces.
#[test]
fn exact_equals_options_are_parsed() {
    let parsed = parse(
        "reading",
        READING,
        &strings(&[
            "electromigration",
            "--report=a",
            "--report=b",
            "--block=-5",
            "--listed=x|y",
            "--listed=z|w=1",
            "--listed-child=c|d|e",
            "--declined-estimate=e|why with spaces",
            "--estimate-figure=p|e||1",
        ]),
    )
    .expect("parsed");
    assert_eq!(parsed.command, "electromigration");
    assert_eq!(parsed.one("--report"), "b");
    assert_eq!(parsed.one("--block"), "-5");
    assert_eq!(parsed.all("--listed"), ["x|y", "z|w=1"]);
    assert_eq!(parsed.all("--listed-child"), ["c|d|e"]);
    assert_eq!(parsed.all("--declined-estimate"), ["e|why with spaces"]);
    assert_eq!(parsed.all("--estimate-figure"), ["p|e||1"]);
    assert!(parsed.all("--estimate-override").is_empty());

    // Values starting with `--`, empty values, and lone `-` work cleanly
    // because only `--option=value` is accepted.
    let parsed = parse(
        "reading",
        READING,
        &strings(&["lvs", "--report=--literal", "--netgen_report="]),
    )
    .expect("parsed");
    assert_eq!(parsed.one("--report"), "--literal");
    assert_eq!(parsed.one("--netgen_report"), "");

    let parsed = parse(
        "reading",
        READING,
        &strings(&["lvs", "--report=-", "--netgen_report=-a b"]),
    )
    .expect("parsed");
    assert_eq!(parsed.one("--report"), "-");
    assert_eq!(parsed.one("--netgen_report"), "-a b");
}

/// Missing commands, invalid commands, missing required flags, bare flags
/// without `=value`, and unrecognized arguments are refused with single-line
/// usage and error text.
#[test]
fn refusals_report_single_line_usage_and_error() {
    let main = "usage: reading [-h] {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias} ...\n";
    let lvs = "usage: reading lvs [-h] --report=REPORT --netgen_report=NETGEN_REPORT\n";
    let em = "usage: reading electromigration [-h] --report=REPORT [--declined-estimate=DECLINED_ESTIMATE] [--estimate-override=ESTIMATE_OVERRIDE] [--estimate-figure=ESTIMATE_FIGURE] --block=BLOCK [--listed=LISTED] [--listed-child=LISTED_CHILD]\n";
    let poly = "usage: reading poly_currents [-h] --report=REPORT [--declined-estimate=DECLINED_ESTIMATE] [--estimate-override=ESTIMATE_OVERRIDE] [--estimate-figure=ESTIMATE_FIGURE] --block=BLOCK [--listed=LISTED]\n";

    let cases: &[(&[&str], String)] = &[
        (
            &[],
            format!(
                "{main}reading: error: missing command: expected lvs, symmetry, matching, \
                 electromigration, voltages, resistor_currents, preferred_resistor_currents, \
                 high_voltage_wells, poly_currents, narrow_poly, hot_carriers, diode_bias\n"
            ),
        ),
        (
            &["nope"],
            format!(
                "{main}reading: error: unknown command \"nope\": expected lvs, symmetry, matching, \
                 electromigration, voltages, resistor_currents, preferred_resistor_currents, \
                 high_voltage_wells, poly_currents, narrow_poly, hot_carriers, diode_bias\n"
            ),
        ),
        (
            &["--report=r", "lvs", "--report=r", "--netgen_report=n"],
            format!("{main}reading: error: unexpected option \"--report\"\n"),
        ),
        (
            &["lvs"],
            format!("{lvs}reading lvs: error: missing --report, --netgen_report\n"),
        ),
        (
            &["lvs", "--report=r"],
            format!("{lvs}reading lvs: error: missing --netgen_report\n"),
        ),
        (
            &["lvs", "--report"],
            format!("{lvs}reading lvs: error: --report requires --report=<value>\n"),
        ),
        (
            &["lvs", "--report", "r", "--netgen_report=n"],
            format!("{lvs}reading lvs: error: --report requires --report=<value>\n"),
        ),
        (
            &["lvs", "--report=r", "--netgen_report=n", "extra"],
            format!("{lvs}reading lvs: error: unexpected argument \"extra\"\n"),
        ),
        (
            &["lvs", "--report=r", "--netgen_report=n", "-h=1"],
            format!("{lvs}reading lvs: error: -h/--help does not take a value\n"),
        ),
        (
            &["lvs", "--help=1"],
            format!("{lvs}reading lvs: error: -h/--help does not take a value\n"),
        ),
        (
            &["poly_currents", "--report=r"],
            format!("{poly}reading poly_currents: error: missing --block\n"),
        ),
        (
            &["electromigration", "--l=x", "--report=r", "--block=b"],
            format!("{em}reading electromigration: error: unexpected option \"--l\"\n"),
        ),
    ];
    for (argv, expected) in cases {
        assert_eq!(refused_words(argv), *expected, "{argv:?}");
    }
}

/// Rejected tokens containing newlines or quotes are escaped via `{:?}` so the
/// diagnostic is always strictly two lines (usage + single error line).
#[test]
fn rejected_tokens_with_newlines_stay_on_two_lines() {
    let main = "usage: reading [-h] {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias} ...\n";
    let lvs = "usage: reading lvs [-h] --report=REPORT --netgen_report=NETGEN_REPORT\n";

    let bad_command = refused_words(&["no\nsuch"]);
    assert_eq!(bad_command.lines().count(), 2, "{bad_command}");
    assert_eq!(
        bad_command,
        format!(
            "{main}reading: error: unknown command \"no\\nsuch\": expected lvs, symmetry, \
             matching, electromigration, voltages, resistor_currents, \
             preferred_resistor_currents, high_voltage_wells, poly_currents, narrow_poly, \
             hot_carriers, diode_bias\n"
        )
    );

    let bad_arg = refused_words(&["lvs", "--report=r", "--netgen_report=n", "extra\nline"]);
    assert_eq!(bad_arg.lines().count(), 2, "{bad_arg}");
    assert_eq!(
        bad_arg,
        format!("{lvs}reading lvs: error: unexpected argument \"extra\\nline\"\n")
    );

    let bad_long = refused_words(&["lvs", "--bad\nflag=1"]);
    assert_eq!(bad_long.lines().count(), 2, "{bad_long}");
    assert_eq!(
        bad_long,
        format!("{lvs}reading lvs: error: unexpected option \"--bad\\nflag\"\n")
    );

    let bad_short = refused_words(&["lvs", "-\n"]);
    assert_eq!(bad_short.lines().count(), 2, "{bad_short}");
    assert_eq!(
        bad_short,
        format!("{lvs}reading lvs: error: unexpected option \"-\\n\"\n")
    );

    // A non-UTF-8 argument with an embedded newline is also escaped with `{:?}`
    // so `command_line` stays on two lines.
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let non_utf8_ended = crate::command_line(
        "reading",
        READING,
        &COMMANDS,
        &|_| String::new(),
        &[OsString::from_vec(b"\xff\nextra".to_vec())],
    )
    .unwrap_err();
    assert_eq!(non_utf8_ended.status, 2);
    let non_utf8 = String::from_utf8(non_utf8_ended.stderr).unwrap();
    assert_eq!(non_utf8.lines().count(), 2, "{non_utf8}");
    assert_eq!(
        non_utf8,
        format!("{main}reading: error: an argument isn't UTF-8: \"\u{fffd}\\nextra\"\n")
    );
}

/// `-h` and `--help` are refused with the parser's usage and exit status 2
/// (both at top level and under a subcommand).
#[test]
fn help_is_refused_with_usage() {
    let lvs = "usage: reading lvs [-h] --report=REPORT --netgen_report=NETGEN_REPORT\n";
    for argv in [
        &["lvs", "-h"][..],
        &["lvs", "--help"][..],
        &["lvs", "--report=r", "-h"][..],
    ] {
        assert_eq!(
            parse("reading", READING, &strings(argv)),
            Err(Refused::Help {
                usage: lvs.to_string(),
                prog: "reading lvs".to_string(),
            }),
            "{argv:?}"
        );
    }
    for argv in [&["-h"][..], &["--help"][..], &["-h", "lvs"][..]] {
        let err = parse("reading", READING, &strings(argv)).unwrap_err();
        assert!(
            matches!(err, Refused::Help { ref prog, .. } if prog == "reading"),
            "{argv:?}: {err:?}"
        );
        assert!(
            err.printed().ends_with(
                "reading: error: -h prints no help in this program: its usage is above\n"
            ),
            "{argv:?}: {err:?}"
        );
    }
}

/// CPython `argparse` quirks are refused: prefix abbreviations, `--flag value`,
/// `--` end-of-options, chained short flags, and Unicode negative numbers.
#[test]
fn argparse_quirks_are_refused() {
    for argv in [
        // Prefix abbreviations.
        &["lvs", "--rep=r", "--netgen_report=n"][..],
        &["lvs", "--he"][..],
        &[
            "electromigration",
            "--report=r",
            "--block=b",
            "--listed-c=x",
        ][..],
        // Space-separated `--flag value` (including negative numbers and Unicode `-١`).
        &["lvs", "--report", "r", "--netgen_report", "n"][..],
        &["lvs", "--report", "-5", "--netgen_report", "-1.5"][..],
        &["lvs", "--report", "-\u{663}", "--netgen_report", "-1.5"][..],
        // `--` separator.
        &["--", "lvs", "--report=r", "--netgen_report=n"][..],
        &["lvs", "--", "--report=r", "--netgen_report=n"][..],
        &["lvs", "--report=r", "--netgen_report=n", "--"][..],
        // Chained single-dash short flags and values attached to -h/--help.
        &["-h=1"][..],
        &["--help=1"][..],
        &["-hh"][..],
        &["lvs", "-hh"][..],
        &["lvs", "-hx=1"][..],
        &["lvs", "-h-x"][..],
    ] {
        let err = parse("reading", READING, &strings(argv)).unwrap_err();
        assert!(
            matches!(err, Refused::Usage { .. }),
            "expected Usage refusal for {argv:?}, got {err:?}"
        );
    }
}

/// `refused()` formats pre-parse errors under the single-line main usage.
#[test]
fn refused_uses_single_line_main_usage() {
    let err = refused("reading", READING, "bad input".to_string());
    assert_eq!(
        err.printed(),
        "usage: reading [-h] {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias} ...\nreading: error: bad input\n"
    );
}
