// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the crate `signoff_command` beside the tests' programs' style,
//! which reading_tests/command_tests.rs holds: the actions' programs'
//! styles, of flags, paths, a stored option given once, a program without
//! subcommands and the help that a program offers.

use super::*;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

/// A program of two commands, `make` and `check`, `make` of a path, a text
/// and a flag, `check` of a text appended.
const TOOL: Program = Program {
    commands: &["make", "check"],
    options: tool_options,
};

fn tool_options(command: &str) -> Vec<Option_> {
    let mut found = vec![Option_::help()];
    match command {
        "make" => found.extend([
            Option_::stored("--out", true).path().metavar("<path>"),
            Option_::stored("--pdk", false).metavar("<name>"),
            Option_::flag("--quick"),
        ]),
        _ => found.push(Option_::appended("--listed")),
    }
    found
}

/// A program without subcommands, of a required path and an optional one.
const PLAIN: Program = Program {
    commands: &[],
    options: plain_options,
};

fn plain_options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--report", true).path().metavar("<path>"),
        Option_::stored("--cells", false).path().metavar("<path>"),
    ]
}

const ONCE: Style = Style {
    help: Help::Offered,
    stored: Stored::Once,
};

const NONE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn os(argv: &[&[u8]]) -> Vec<OsString> {
    argv.iter()
        .map(|a| OsString::from_vec(a.to_vec()))
        .collect()
}

fn printed(program: Program, style: Style, argv: &[&[u8]]) -> String {
    match parse_with("tool", program, style, &os(argv)) {
        Err(refused) => refused.printed(),
        Ok(parsed) => panic!("{argv:?} parsed: {parsed:?}"),
    }
}

#[test]
fn a_path_keeps_its_bytes_and_a_flag_takes_no_value() {
    let parsed = parse_with(
        "tool",
        TOOL,
        ONCE,
        &os(&[b"make", b"--out=a\xff/b", b"--pdk=gf180mcuD", b"--quick"]),
    )
    .unwrap();
    assert_eq!(parsed.command, "make");
    assert_eq!(parsed.path("--out").unwrap().as_bytes(), b"a\xff/b");
    assert_eq!(parsed.one("--pdk"), "gf180mcuD");
    assert!(parsed.given("--quick"));
    let plain = parse_with("tool", TOOL, ONCE, &os(&[b"make", b"--out=o"])).unwrap();
    assert!(!plain.given("--quick") && !plain.given("--pdk"));
    assert_eq!(plain.path("--pdk"), None);
    let make = "usage: tool make [-h] --out=<path> [--pdk=<name>] [--quick]\n";
    assert_eq!(
        printed(TOOL, ONCE, &[b"make", b"--out=o", b"--quick=1"]),
        format!("{make}tool make: error: --quick takes no value\n")
    );
}

#[test]
fn a_text_that_isnt_utf8_is_refused_each_value_of_an_appended_one() {
    let make = "usage: tool make [-h] --out=<path> [--pdk=<name>] [--quick]\n";
    assert_eq!(
        printed(TOOL, ONCE, &[b"make", b"--out=o", b"--pdk=g\xff\n"]),
        format!("{make}tool make: error: --pdk=\"g\u{fffd}\\n\" isn't UTF-8\n")
    );
    let check = "usage: tool check [-h] [--listed=LISTED]\n";
    assert_eq!(
        printed(TOOL, ONCE, &[b"check", b"--listed=a", b"--listed=b\xff"]),
        format!("{check}tool check: error: --listed=\"b\u{fffd}\" isn't UTF-8\n")
    );
    let parsed = parse_with(
        "tool",
        TOOL,
        ONCE,
        &os(&[b"check", b"--listed=a", b"--listed=a"]),
    )
    .unwrap();
    assert_eq!(parsed.all("--listed"), ["a", "a"]);
}

#[test]
fn a_stored_option_given_twice_is_refused_once_or_its_last_kept() {
    let make = "usage: tool make [-h] --out=<path> [--pdk=<name>] [--quick]\n";
    assert_eq!(
        printed(TOOL, ONCE, &[b"make", b"--out=a", b"--out=b"]),
        format!("{make}tool make: error: --out given twice\n")
    );
    let style = Style {
        help: Help::Refused,
        stored: Stored::LastWins,
    };
    let kept = parse_with("tool", TOOL, style, &os(&[b"make", b"--out=a", b"--out=b"])).unwrap();
    assert_eq!(kept.path("--out").unwrap(), "b");
}

#[test]
fn a_program_without_subcommands_reads_its_options_alone() {
    let parsed = parse_with("tool", PLAIN, NONE, &os(&[b"--report=r", b"--cells=c"])).unwrap();
    assert_eq!(parsed.command, "");
    assert_eq!(parsed.path("--report").unwrap(), "r");
    let usage = "usage: tool --report=<path> [--cells=<path>]\n";
    for (argv, why) in [
        (&[][..], "missing --report"),
        (&[&b"--cells=c"[..]][..], "missing --report"),
        (&[&b"report"[..]][..], "unexpected argument \"report\""),
        (
            &[&b"--report"[..]][..],
            "--report requires --report=<value>",
        ),
        (&[&b"-h"[..]][..], "unexpected option \"-h\""),
        (&[&b"--help"[..]][..], "unexpected option \"--help\""),
        (
            &[&b"--report=r"[..], &b"--"[..]][..],
            "unexpected argument \"--\"",
        ),
        (
            &[&b"--bad\nflag=1"[..]][..],
            "unexpected option \"--bad\\nflag\"",
        ),
    ] {
        assert_eq!(
            printed(PLAIN, NONE, argv),
            format!("{usage}tool: error: {why}\n"),
            "{argv:?}"
        );
    }
    assert_eq!(
        refusal("tool", PLAIN, NONE, "", "a\nb".to_string()).printed(),
        format!("{usage}tool: error: a\\nb\n")
    );
}

#[test]
fn the_help_that_a_program_offers_is_its_usages() {
    let make = "usage: tool make [-h] --out=<path> [--pdk=<name>] [--quick]\n";
    for argv in [&[&b"-h"[..]][..], &[&b"--help"[..]][..]] {
        assert_eq!(
            parse_with("tool", TOOL, ONCE, &os(argv)),
            Err(Refused::Helped(format!(
                "{make}       tool check [-h] [--listed=LISTED]\n"
            ))),
            "{argv:?}"
        );
    }
    assert_eq!(
        parse_with("tool", TOOL, ONCE, &os(&[b"make", b"-h"])),
        Err(Refused::Helped(make.to_string()))
    );
    assert_eq!(
        printed(TOOL, ONCE, &[b"make", b"--help=1"]),
        format!("{make}tool make: error: -h/--help does not take a value\n")
    );
    // A program of no help has no `-h` before its subcommand either, nor
    // `[-h]` in its usage.
    assert_eq!(
        printed(TOOL, NONE, &[b"-h"]),
        "usage: tool {make,check} ...\ntool: error: unexpected option \"-h\"\n"
    );
    assert_eq!(
        refusal("tool", TOOL, ONCE, "make", "x".to_string()).printed(),
        format!("{make}tool make: error: x\n")
    );
}

/// A program of one command, `run`, of a PDK by its name or its file, one
/// of them, and two directories that go together.
const GROUPED: Program = Program {
    commands: &["run"],
    options: grouped_options,
};

fn grouped_options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--pdk", false)
            .metavar("<name>")
            .one_of("pdk"),
        Option_::stored("--descriptor", false).path().one_of("pdk"),
        Option_::stored("--out", true).path(),
        Option_::stored("--run-files", false)
            .path()
            .together("files"),
        Option_::stored("--files", false).path().together("files"),
    ]
}

#[test]
fn a_group_is_shown_in_the_usage_and_held_to_its_relation() {
    let usage = "usage: tool run (--pdk=<name> | --descriptor=DESCRIPTOR) --out=OUT \
                 [--run-files=RUN_FILES --files=FILES]\n";
    for (argv, why) in [
        (
            &[&b"run"[..], b"--out=o"][..],
            "missing --pdk or --descriptor",
        ),
        (
            &[&b"run"[..], b"--out=o", b"--pdk=p", b"--descriptor=d"][..],
            "give one of --pdk and --descriptor, not both",
        ),
        (
            &[&b"run"[..], b"--out=o", b"--pdk=p", b"--files=f"][..],
            "--run-files and --files go together",
        ),
        (&[&b"run"[..], b"--pdk=p"][..], "missing --out"),
    ] {
        assert_eq!(
            printed(GROUPED, NONE, argv),
            format!("{usage}tool run: error: {why}\n"),
            "{argv:?}"
        );
    }
    for argv in [
        &[&b"run"[..], b"--out=o", b"--pdk=p"][..],
        &[
            &b"run"[..],
            b"--out=o",
            b"--descriptor=d",
            b"--run-files=r",
            b"--files=f",
        ][..],
    ] {
        assert!(
            parse_with("tool", GROUPED, NONE, &os(argv)).is_ok(),
            "{argv:?}"
        );
    }
}

/// A program of directories that go together, and a flag within them.
const WITHIN: Program = Program {
    commands: &["run"],
    options: |_| {
        vec![
            Option_::stored("--out", true).path(),
            Option_::flag("--keep").within("files"),
            Option_::stored("--run-files", false)
                .path()
                .together("files"),
            Option_::stored("--files", false).path().together("files"),
        ]
    },
};

#[test]
fn an_option_within_a_group_is_shown_in_it_and_given_only_with_it() {
    // In the group's brackets, after its options, however it is declared.
    let usage = "usage: tool run --out=OUT [--run-files=RUN_FILES --files=FILES [--keep]]\n";
    for (argv, why) in [
        (
            &[&b"run"[..], b"--out=o", b"--keep"][..],
            "--keep goes with --run-files and --files",
        ),
        // The group's own relation first.
        (
            &[&b"run"[..], b"--out=o", b"--keep", b"--files=f"][..],
            "--run-files and --files go together",
        ),
    ] {
        assert_eq!(
            printed(WITHIN, NONE, argv),
            format!("{usage}tool run: error: {why}\n"),
            "{argv:?}"
        );
    }
    let group = [&b"run"[..], b"--out=o", b"--run-files=r", b"--files=f"];
    let parsed = parse_with("tool", WITHIN, NONE, &os(&group)).unwrap();
    assert!(!parsed.given("--keep"));
    // A flag may be given again.
    let kept = [&group[..], &[&b"--keep"[..], b"--keep"]].concat();
    assert!(
        parse_with("tool", WITHIN, NONE, &os(&kept))
            .unwrap()
            .given("--keep")
    );
}

#[test]
#[should_panic(expected = "isn't a group that goes together")]
fn an_option_within_a_group_of_one_of_is_refused() {
    const ONE_OF: Program = Program {
        commands: &[],
        options: |_| {
            vec![
                Option_::stored("--pdk", false).one_of("pdk"),
                Option_::stored("--descriptor", false).one_of("pdk"),
                Option_::flag("--quick").within("pdk"),
            ]
        },
    };
    let _ = parse_with("tool", ONE_OF, NONE, &os(&[b"--pdk=p"]));
}

#[test]
fn a_name_that_isnt_utf8_matches_no_declared_one() {
    // `lexopt` reads an option's name lossily, `\xff` as U+FFFD, which no
    // name of a table, each ASCII, holds; and a subcommand is matched
    // against its bytes.
    assert_eq!(
        printed(TOOL, ONCE, &[b"mak\xff"]),
        "usage: tool [-h] {make,check} ...\ntool: error: unknown command \"mak\u{fffd}\": \
         expected make, check\n"
    );
    let make = "usage: tool make [-h] --out=<path> [--pdk=<name>] [--quick]\n";
    assert_eq!(
        printed(TOOL, ONCE, &[b"make", b"--ou\xff=o"]),
        format!("{make}tool make: error: unexpected option \"--ou\u{fffd}\"\n")
    );
}

const UNICODE: Program = Program {
    commands: &[],
    options: unicode_options,
};

fn unicode_options(_: &str) -> Vec<Option_> {
    vec![Option_::stored("--na\u{fffd}", false)]
}

#[test]
#[should_panic(expected = "isn't an ASCII option name")]
fn a_table_of_a_name_that_isnt_ascii_is_refused() {
    let _ = parse_with("tool", UNICODE, NONE, &os(&[b"--na\xff=v"]));
}

#[test]
#[should_panic(expected = "a program of no help doesn't take")]
fn a_table_of_help_in_a_program_of_none_is_refused() {
    let _ = parse_with("tool", TOOL, NONE, &os(&[b"make", b"--out=o"]));
}

/// A program of one command, of two flags, one of which is given.
const FLAGGED: Program = Program {
    commands: &[],
    options: flagged_options,
};

fn flagged_options(_: &str) -> Vec<Option_> {
    vec![
        Option_::flag("--quick").one_of("mode"),
        Option_::flag("--slow").one_of("mode"),
    ]
}

#[test]
fn a_flag_in_a_group_is_shown_bare() {
    let usage = "usage: tool (--quick | --slow)\n";
    assert_eq!(
        printed(FLAGGED, NONE, &[]),
        format!("{usage}tool: error: missing --quick or --slow\n")
    );
    assert_eq!(
        printed(FLAGGED, NONE, &[b"--quick", b"--slow"]),
        format!("{usage}tool: error: give one of --quick and --slow, not both\n")
    );
    let parsed = parse_with("tool", FLAGGED, NONE, &os(&[b"--slow"])).unwrap();
    assert!(parsed.given("--slow") && !parsed.given("--quick"));
}

#[test]
fn an_option_that_names_something_isnt_empty() {
    const NAMED: Program = Program {
        commands: &[],
        options: |_| {
            vec![
                Option_::stored("--pdk", true).nonempty(),
                Option_::stored("--note", false),
            ]
        },
    };
    let usage = "usage: tool --pdk=PDK [--note=NOTE]\n";
    assert_eq!(
        printed(NAMED, NONE, &[b"--pdk="]),
        format!("{usage}tool: error: --pdk is empty: give --pdk=<value>\n")
    );
    // Another option may be empty.
    let parsed = parse_with("tool", NAMED, NONE, &os(&[b"--pdk=p", b"--note="])).unwrap();
    assert_eq!((parsed.one("--pdk"), parsed.given("--note")), ("p", true));
}
