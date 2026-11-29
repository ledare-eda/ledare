// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `stick_arguments`: stick_layout's command line parsed on
// `lexopt` (`--flag=value` only, no abbreviations or `-h`/`--help`, standard
// signed ASCII `i64` `--subcell-depth` validated on every occurrence, lossy
// U+FFFD in refusal messages).

use super::*;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

fn words(given: &[&str]) -> Vec<OsString> {
    given.iter().map(OsString::from).collect()
}

/// A command line of the step and every flag that every step requires,
/// then `more`.
fn line(more: &[&str]) -> Vec<OsString> {
    let mut found = vec![OsString::from("draw")];
    for flag in REQUIRED {
        found.push(format!("{flag}={}", &flag[2..]).into());
    }
    found.extend(words(more));
    found
}

/// `argv` read with no flags of a program's own.
fn parse_(argv: &[OsString]) -> Result<Arguments, Refused> {
    parse(argv, &[])
}

fn usage(argv: Vec<OsString>) -> String {
    match parse_(&argv) {
        Err(Refused::Usage(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn flags_require_attached_equals_and_keep_the_last_or_all_values() {
    let parsed = parse_(&line(&[
        "--diagram=first.stk",
        "--diagram=second.stk",
        "--child-cells=//a|a.binpb",
        "--child-cells=//b|b.binpb",
        "--subcell-depth=1",
        "--subcell-depth=2",
        "--output=ignored",
        "--choices=-1",
        "--text=-",
        "--drawn=",
        "--rows=--not a flag",
    ]))
    .expect("parsed");
    assert_eq!(parsed.get("--diagram"), Some(OsStr::new("second.stk")));
    assert_eq!(
        parsed.all("--diagram"),
        words(&["first.stk", "second.stk"]).as_slice()
    );
    assert_eq!(parsed.get("--block"), Some(OsStr::new("block")));
    assert_eq!(parsed.child_cells(), words(&["//a|a.binpb", "//b|b.binpb"]));
    assert_eq!(parsed.subcell_depth(), 2);
    assert!(!parsed.script());
    assert_eq!(parsed.get("--gds"), None);
    assert_eq!(parsed.get("--choices"), Some(OsStr::new("-1")));
    assert_eq!(parsed.get("--text"), Some(OsStr::new("-")));
    assert_eq!(parsed.get("--drawn"), Some(OsStr::new("")));
    assert_eq!(parsed.get("--rows"), Some(OsStr::new("--not a flag")));
    // Default `--subcell-depth` when omitted is 1.
    assert_eq!(parse_(&line(&[])).expect("parsed").subcell_depth(), 1);
}

#[test]
fn bare_flags_and_space_separated_values_are_refused() {
    for (flag, extra) in [
        ("--choices", Some("c")),
        ("--choices", Some("--gds=new")),
        ("--choices", Some("--nonsense")),
        ("--choices", Some("-1")),
        ("--choices", Some("-")),
        ("--choices", Some("")),
        ("--choices", Some("--")),
        ("--subcell-depth", Some("2")),
        ("--rows", None),
    ] {
        let mut more = vec!["--gds=old", flag];
        if let Some(next) = extra {
            more.push(next);
        }
        assert_eq!(
            usage(line(&more)),
            format!("{flag} requires {flag}=<value>"),
            "{more:?}"
        );
    }
}

#[test]
fn missing_unknown_invalid_step_and_extra_arguments_are_refused() {
    assert_eq!(
        usage(words(&["draw", "--block=b"])),
        "missing --variant, --pdk, --descriptors, --pdks, --parameters-text, --parameters, \
         --circuit-in, --pdk-descriptor"
    );
    assert_eq!(
        usage(vec![]),
        "missing step, --block, --variant, --pdk, --descriptors, --pdks, --parameters-text, \
         --parameters, --circuit-in, --pdk-descriptor"
    );
    assert_eq!(
        usage(line(&["--nothing=1"])),
        "unexpected option \"--nothing\""
    );
    assert_eq!(
        usage(line(&["--nothing"])),
        "unexpected option \"--nothing\""
    );
    assert_eq!(usage(line(&["--=x"])), "unexpected option \"--\"");
    assert_eq!(usage(line(&["-=x"])), "unexpected option \"-=\"");
    assert_eq!(usage(line(&["-z"])), "unexpected option \"-z\"");
    assert_eq!(usage(line(&["extra"])), "unexpected argument \"extra\"");
    let mut wrong = line(&[]);
    wrong[0] = "sketch".into();
    assert_eq!(
        usage(wrong),
        "unknown step \"sketch\": expected declarations, expand, draw"
    );
    // An invalid step is refused before a later bad flag, and a bad flag
    // before the step is refused first.
    let mut first = line(&["--subcell-depth=x"]);
    first[0] = "bad".into();
    assert_eq!(
        usage(first),
        "unknown step \"bad\": expected declarations, expand, draw"
    );
    let mut after = words(&["--subcell-depth=x"]);
    after.extend(line(&[]).into_iter().map(
        |word| {
            if word == "draw" { "bad".into() } else { word }
        },
    ));
    assert!(
        usage(after).starts_with("invalid --subcell-depth \"x\":"),
        "expected subcell-depth error before bad step"
    );
    // Two positional arguments: the second is refused.
    let mut two = words(&["draw", "draw"]);
    two.extend(line(&[]).into_iter().skip(1));
    assert_eq!(usage(two), "unexpected argument \"draw\"");
}

#[test]
fn subcell_depth_is_standard_signed_ascii_i64_validated_on_every_occurrence() {
    let many_zeros = format!("{}2", "0".repeat(5000));
    for (given, expected) in [
        ("2", 2_i64),
        ("+3", 3),
        ("-0", 0),
        ("007", 7),
        ("-12", -12),
        ("9223372036854775807", i64::MAX),
        ("-9223372036854775808", i64::MIN),
        (many_zeros.as_str(), 2),
    ] {
        let flag = format!("--subcell-depth={given}");
        let parsed = parse_(&line(&[flag.as_str()])).expect(given);
        assert_eq!(parsed.subcell_depth(), expected, "{given}");
    }
    // PEP 515 underscores, whitespace, Unicode `Nd` digits, non-integers, and
    // empty values are refused.
    for rejected in [
        "1_000", " 2 ", "\u{663}", "0_2", "\u{b2}", "1.0", "", "two", "it's",
    ] {
        let flag = format!("--subcell-depth={rejected}");
        let err = usage(line(&[flag.as_str()]));
        assert!(
            err.starts_with(&format!("invalid --subcell-depth {rejected:?}:")),
            "{rejected:?}: {err}"
        );
    }
    // Values out of range for `i64` (including 641-digit numbers) are refused.
    let long = "1".repeat(641);
    for overflow in ["9223372036854775808", "-9223372036854775809", long.as_str()] {
        let flag = format!("--subcell-depth={overflow}");
        assert_eq!(
            usage(line(&[flag.as_str()])),
            format!("--subcell-depth {overflow:?} is out of range"),
            "{overflow}"
        );
    }
    // Every occurrence of repeated `--subcell-depth` is validated: an invalid
    // earlier value cannot be masked by a later valid one.
    for rejected in ["1_0", " 2 ", "\u{663}", "9223372036854775808"] {
        let first = format!("--subcell-depth={rejected}");
        let err = usage(line(&[first.as_str(), "--subcell-depth=2"]));
        assert!(
            err.contains("--subcell-depth"),
            "earlier {rejected:?} must be refused even when followed by valid value: {err}"
        );
    }
}

#[test]
fn abbreviations_help_and_double_dash_are_refused() {
    // Abbreviations and ambiguous prefixes are all refused as unexpected options.
    for given in ["--subcell=2", "--subcell-de=2", "--pdk-d=x", "--choi=c"] {
        let name = given.split('=').next().expect("flag");
        assert_eq!(
            usage(line(&[given])),
            format!("unexpected option {name:?}"),
            "{given}"
        );
    }
    // Help flags (bare or with value) are refused as unexpected options.
    for (given, expected) in [
        ("-h", "unexpected option \"-h\""),
        ("-hx", "unexpected option \"-h\""),
        ("-h=", "unexpected option \"-h\""),
        ("-h-x", "unexpected option \"-h\""),
        ("--help", "unexpected option \"--help\""),
        ("--help=x", "unexpected option \"--help\""),
        ("--he", "unexpected option \"--he\""),
        ("--he=y", "unexpected option \"--he\""),
    ] {
        assert_eq!(usage(line(&[given])), expected, "{given}");
    }
    // `--` is refused anywhere on the command line (before the step, trailing,
    // or before another flag); an attached `--choices=--` is a value.
    assert_eq!(
        parse_(&line(&["--choices=--"]))
            .expect("attached -- value")
            .get("--choices"),
        Some(OsStr::new("--"))
    );
    let mut after: Vec<OsString> = line(&[]).into_iter().skip(1).collect();
    after.extend(words(&["--", "draw"]));
    assert_eq!(usage(after), "unexpected argument \"--\"");
    assert_eq!(usage(line(&["--"])), "unexpected argument \"--\"");
    assert_eq!(
        usage(line(&["--", "--rows=r"])),
        "unexpected argument \"--\""
    );
    let mut no_step: Vec<OsString> = line(&[]).into_iter().skip(1).collect();
    no_step.push("--".into());
    assert_eq!(usage(no_step), "unexpected argument \"--\"");
    let mut dashes: Vec<OsString> = line(&[]).into_iter().skip(1).collect();
    dashes.extend(words(&["--", "--", "draw"]));
    assert_eq!(usage(dashes), "unexpected argument \"--\"");
}

#[test]
fn non_utf8_paths_keep_raw_bytes_and_data_flags_validate_every_occurrence() {
    let mut argv = line(&[]);
    argv.push(OsString::from_vec(b"--choices=\xff".to_vec()));
    argv.push(OsString::from_vec(b"--diagram=d\xfe.stk".to_vec()));
    let parsed = parse_(&argv).expect("parsed");
    assert_eq!(
        parsed.get("--choices").map(OsStr::as_bytes),
        Some(&b"\xff"[..])
    );
    assert_eq!(parsed.printed("--diagram"), "d\u{fffd}.stk");
    assert_eq!(parsed.utf8("--block"), Some("block"));

    // Every occurrence of data flags (`--block`, `--variant`, `--pdk`, `--pdks`)
    // is checked for UTF-8 as parsed, so a later valid value cannot mask an
    // earlier invalid one.
    for flag in ["--block", "--variant", "--pdk", "--pdks"] {
        let mut raw = format!("{flag}=bad").into_bytes();
        raw.push(0xfe);
        let mut single = line(&[]);
        single.push(OsString::from_vec(raw.clone()));
        assert_eq!(
            usage(single),
            format!("{flag} value is not UTF-8"),
            "{flag} single"
        );
        let mut masked: Vec<OsString> = line(&[])
            .into_iter()
            .filter(|arg| !arg.as_bytes().starts_with(format!("{flag}=").as_bytes()))
            .collect();
        masked.push(OsString::from_vec(raw));
        masked.push(OsString::from(format!("{flag}=valid")));
        assert_eq!(
            usage(masked),
            format!("{flag} value is not UTF-8"),
            "{flag} repeated bad-first"
        );
    }

    let mut odd = line(&[]);
    odd.push(OsString::from_vec(b"--subcell-depth=\xff".to_vec()));
    let err = usage(odd);
    assert_eq!(err, "invalid --subcell-depth \"\u{fffd}\": not UTF-8");
    assert!(!err.contains("\\udc"), "{err}");

    let mut unknown = line(&[]);
    unknown.push(OsString::from_vec(b"--\xff".to_vec()));
    let err = usage(unknown);
    assert_eq!(err, "unexpected option \"--\u{fffd}\"");
    assert!(!err.contains("\\udc"), "{err}");

    let mut unknown_short = line(&[]);
    unknown_short.push(OsString::from_vec(b"-\xff".to_vec()));
    let err = usage(unknown_short);
    assert_eq!(err, "unexpected option \"-\u{fffd}\"");
    assert!(!err.contains("\\udc"), "{err}");

    let mut step = line(&[]);
    step[0] = OsString::from_vec(b"dr\xe2aw".to_vec());
    let err = usage(step);
    assert_eq!(
        err,
        "unknown step \"dr\u{fffd}aw\": expected declarations, expand, draw"
    );
    assert!(!err.contains("\\udc"), "{err}");

    let mut extra = line(&[]);
    extra.push(OsString::from_vec(b"ex\xfftra".to_vec()));
    let err = usage(extra);
    assert_eq!(err, "unexpected argument \"ex\u{fffd}tra\"");
    assert!(!err.contains("\\udc"), "{err}");
}

#[test]
fn refusal_formatting_and_exit_statuses() {
    let refused = Refused::Usage("unexpected option \"--x\"".to_string());
    assert_eq!(
        refused.words(),
        format!("{USAGE}stick_layout: error: unexpected option \"--x\"\n")
    );
    assert_eq!(refused.status(), 2);
    assert_eq!(Refused::Step("wrong".to_string()).status(), 2);
    assert_eq!(Refused::Exit("give".to_string()).words(), "give\n");
    assert_eq!(Refused::Exit("give".to_string()).status(), 1);
}

#[test]
fn a_programs_own_flags_are_taken_whole_with_equals() {
    let own = ["--read", "--placed"];
    assert_eq!(
        parse(&line(&["--read=r"]), &own)
            .expect("parsed")
            .get("--read"),
        Some(OsStr::new("r"))
    );
    assert_eq!(
        parse(&line(&["--placed=p"]), &own)
            .expect("parsed")
            .get("--placed"),
        Some(OsStr::new("p"))
    );
    assert_eq!(
        parse(&line(&["--placed", "p"]), &own).err(),
        Some(Refused::Usage(
            "--placed requires --placed=<value>".to_string()
        ))
    );
    for (given, own, expected) in [
        ("--place=p", &own[..], "unexpected option \"--place\""),
        ("--read=r", &[][..], "unexpected option \"--read\""),
    ] {
        assert_eq!(
            parse(&line(&[given]), own).err(),
            Some(Refused::Usage(expected.to_string())),
            "{given}"
        );
    }
}

#[test]
fn the_step_is_kept_and_named_where_a_flag_that_it_requires_is_missing() {
    let mut argv = line(&["--rows=r"]);
    argv[0] = "expand".into();
    let parsed = parse_(&argv).expect("parsed");
    assert_eq!(parsed.step(), "expand");
    assert_eq!(
        parsed.required(&["--stick-expand", "--rows", "--output"]),
        Err(Refused::Exit(
            "stick_layout expand: give --stick-expand, --output".to_string()
        ))
    );
    assert_eq!(parsed.required(&["--rows"]), Ok(vec![OsStr::new("r")]));
}
