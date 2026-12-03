// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for `answers_reading`'s native `--option=value` command-line parser
//! and command dispatch (proposals/done/layout_in_rust.md, step 19d-1).

use tests_program::command;

use super::*;

fn strings(argv: &[&str]) -> Vec<String> {
    argv.iter().map(|a| a.to_string()).collect()
}

/// Refusals report single-line usage and reject missing commands/flags, bare
/// flags without `=value`, abbreviated flags, `--`, and explicit values on `-h`.
#[test]
fn refusals_report_single_line_usage_and_error() {
    let main = "usage: answers_reading [-h] {drc,signoff} ...\n";
    let drc = "usage: answers_reading drc [-h] --report=REPORT --pdk-manifest=PDK_MANIFEST --files=FILES [--listed=LISTED] [--listed-guidelines=LISTED_GUIDELINES] [--signoff-report=SIGNOFF_REPORT]\n";
    let signoff = "usage: answers_reading signoff [-h] --report=REPORT --pdk-manifest=PDK_MANIFEST [--listed=LISTED] [--estimates=ESTIMATES]\n";

    let cases: &[(&[&str], String)] = &[
        (
            &[],
            format!("{main}answers_reading: error: missing command: expected drc, signoff\n"),
        ),
        (
            &["nope"],
            format!(
                "{main}answers_reading: error: unknown command \"nope\": expected drc, signoff\n"
            ),
        ),
        (
            &["drc"],
            format!("{drc}answers_reading drc: error: missing --report, --pdk-manifest, --files\n"),
        ),
        (
            &["drc", "--report=r"],
            format!("{drc}answers_reading drc: error: missing --pdk-manifest, --files\n"),
        ),
        (
            &["drc", "--report=r", "--pdk-manifest=m", "--files=f", "x"],
            format!("{drc}answers_reading drc: error: unexpected argument \"x\"\n"),
        ),
        (
            &[
                "drc",
                "--list=x",
                "--report=r",
                "--pdk-manifest=m",
                "--files=f",
            ],
            format!("{drc}answers_reading drc: error: unexpected option \"--list\"\n"),
        ),
        (
            &["drc", "--report", "--pdk-manifest=m", "--files=f"],
            format!("{drc}answers_reading drc: error: --report requires --report=<value>\n"),
        ),
        (
            &["signoff"],
            format!("{signoff}answers_reading signoff: error: missing --report, --pdk-manifest\n"),
        ),
        (
            &["signoff", "--report=r", "--pdk-manifest=m", "--e=1"],
            format!("{signoff}answers_reading signoff: error: unexpected option \"--e\"\n"),
        ),
        (
            &[
                "drc",
                "--report=r",
                "--pdk-manifest=m",
                "--files=f",
                "--signoff-report",
            ],
            format!(
                "{drc}answers_reading drc: error: --signoff-report requires --signoff-report=<value>\n"
            ),
        ),
        (
            &["drc", "--report=r", "--pdk-manifest=m", "--files=f", "-h=1"],
            format!("{drc}answers_reading drc: error: -h/--help does not take a value\n"),
        ),
        (
            &["--", "drc"],
            format!("{main}answers_reading: error: unexpected argument \"--\"\n"),
        ),
        (
            &["drc", "--sig"],
            format!("{drc}answers_reading drc: error: unexpected option \"--sig\"\n"),
        ),
    ];
    for (argv, words) in cases {
        let refused = command::parse(PROG, ANSWERS, &strings(argv))
            .map(|parsed| format!("{parsed:?}"))
            .unwrap_err();
        assert_eq!(refused.printed(), *words, "{argv:?}");
    }
}

/// The `drc` command's options require exact `--option=value` flags; optional
/// `--signoff-report` defaults to empty and abbreviated flags are refused.
#[test]
fn the_drc_command_s_options() {
    let parsed = command::parse(
        PROG,
        ANSWERS,
        &strings(&[
            "drc",
            "--report=r",
            "--pdk-manifest=m",
            "--files=f",
            "--listed=drc|a",
            "--listed=antenna|b",
            "--listed-guidelines=g",
        ]),
    )
    .expect("parsed");
    assert_eq!(parsed.all("--listed"), ["drc|a", "antenna|b"]);
    assert_eq!(parsed.all("--listed-guidelines"), ["g"]);
    assert_eq!(parsed.one("--signoff-report"), "");

    let abbreviated = command::parse(
        PROG,
        ANSWERS,
        &strings(&[
            "drc",
            "--report=r",
            "--pdk-manifest=m",
            "--files=f",
            "--listed-g=g",
        ]),
    );
    assert!(abbreviated.is_err(), "{abbreviated:?}");
}

/// Both commands run their tests: the sign-off test of a report that the
/// runfiles don't hold raises as `answers_reading` raises it.
#[test]
fn the_signoff_test_runs() {
    let argv: Vec<std::ffi::OsString> = [
        "signoff",
        "--report=_main/no/report",
        "--pdk-manifest=_main/no/manifest",
    ]
    .iter()
    .map(Into::into)
    .collect();
    let ended = run(&argv);
    assert_eq!(ended.status, 1);
    assert_eq!(
        String::from_utf8(ended.stderr).unwrap(),
        "FileNotFoundError: _main/no/report is not in the runfiles\n"
    );
}
