// Tests of the crate `draw_arguments`: the command line read as
// stick_layout.py's parser and its `run` read a `draw` step's, the
// program's own flags among it, each refusal in its words, which
// draw_test.py holds to the Python's own (stick/stick_arguments.rs holds
// the parser's reading itself).

use super::*;
use std::ffi::{OsStr, OsString};

fn words(given: &[&str]) -> Vec<OsString> {
    given.iter().map(OsString::from).collect()
}

/// A command line of the step and every flag that every step requires,
/// then `more`.
fn line(more: &[&str]) -> Vec<OsString> {
    let mut found = vec![OsString::from("draw")];
    for flag in stick_arguments::REQUIRED {
        found.push(format!("{flag}={}", &flag[2..]).into());
    }
    found.extend(words(more));
    found
}

fn usage(argv: Vec<OsString>) -> String {
    match parse(&argv) {
        Err(Refused::Usage(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_parsers_refusals_are_the_programs() {
    assert_eq!(
        usage(line(&["--subcell=2"])),
        "ambiguous option: --subcell=2 could match --subcells, --subcell-cells, --subcell-depth"
    );
}

#[test]
fn the_programs_own_flags_are_taken_whole_alone() {
    // No abbreviation names the program's own flags.
    assert_eq!(
        parse(&line(&["--read=r"])).expect("parsed").get("--read"),
        Some(OsStr::new("r"))
    );
    assert_eq!(
        parse(&line(&["--placed=p"]))
            .expect("parsed")
            .get("--placed"),
        Some(OsStr::new("p"))
    );
    assert_eq!(
        usage(line(&["--place=p"])),
        "unrecognized arguments: --place=p"
    );
}

#[test]
fn a_step_other_than_draw_is_refused_in_the_programs_words() {
    match parse(
        &words(&["expand"])
            .into_iter()
            .chain(line(&[]).into_iter().skip(1))
            .collect::<Vec<_>>(),
    ) {
        Err(Refused::Step(words)) => assert_eq!(
            words,
            "draw: the program draws a layout, stick_layout's `draw` step, not `expand`"
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_run_refused_before_reading_a_file_is_its_words() {
    let exit = |more: &[&str]| match parse(&line(more)) {
        Err(Refused::Exit(words)) => words,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        exit(&["--part=p.binpb", "--subcells=s"]),
        "stick_layout draw: --part and --subcells: a drawing is a subcell's or the block's own \
         layout's, a subcell's callees given a --callee each"
    );
    assert_eq!(
        exit(&["--callee=p|c"]),
        "stick_layout draw: --callee without --part: a callee is given to the subcell that \
         calls it"
    );
    assert_eq!(
        exit(&["--script=s.star", "--choices=c.txtpb"]),
        "stick_layout draw: the choices are a stick diagram's, in its names: give no --choices \
         with --script"
    );
}

#[test]
fn a_missing_flag_and_a_subcells_block_file_are_refused_in_their_words() {
    let parsed = parse(&line(&["--gds=g", "--drawn-circuit=s", "--rows=r"])).expect("parsed");
    assert_eq!(
        parsed.required(&["--rows", "--expanded", "--cells"]),
        Err(Refused::Exit(
            "stick_layout draw: give --expanded, --cells".to_string()
        ))
    );
    assert_eq!(parsed.required(&["--rows"]), Ok(vec![OsStr::new("r")]));
    assert_eq!(
        written_alone(&parsed),
        Err(Refused::Exit(
            "stick_layout draw: a subcell's drawing writes its cells and its Drawing alone, as \
             its placer's file holds it: give no --gds, --drawn-circuit with --part"
                .to_string()
        ))
    );
    assert_eq!(written_alone(&parse(&line(&[])).expect("parsed")), Ok(()));
}

fn exit(argv: Vec<OsString>) -> String {
    match parse(&argv) {
        Err(Refused::Exit(words)) => words,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_lowerings_limits_are_taken_as_the_lowering_takes_them() {
    // Each whole, as `--name=value` or `--name value`, as the lowering's
    // program takes it, the last of none repeated.
    let found = parse(&line(&[
        "--work-limit=2.5",
        "--conflict-limit",
        "50000",
        "--budget=1e2",
        "--workers=4",
    ]))
    .expect("parsed");
    assert_eq!(found.get("--work-limit"), Some(OsStr::new("2.5")));
    assert_eq!(found.get("--conflict-limit"), Some(OsStr::new("50000")));
    assert_eq!(found.get("--budget"), Some(OsStr::new("1e2")));
    assert_eq!(found.get("--workers"), Some(OsStr::new("4")));
    // None given: a build's, as no flag is passed on.
    for flag in LIMITS {
        assert_eq!(parse(&line(&[])).expect("parsed").get(flag), None, "{flag}");
    }
}

#[test]
fn a_limit_that_the_lowering_wouldnt_take_is_refused_in_the_programs_words() {
    let double = "a positive, finite double";
    let long = format!("a whole number from 1 to {}", i64::MAX);
    let int = format!("a whole number from 1 to {}", i32::MAX);
    for (given, takes) in [
        ("--work-limit=0", double),
        ("--work-limit=-1", double),
        ("--work-limit=ten", double),
        ("--work-limit=inf", double),
        ("--budget=0.0", double),
        ("--budget=nan", double),
        ("--conflict-limit=0", long.as_str()),
        ("--conflict-limit=2.5", long.as_str()),
        ("--conflict-limit=many", long.as_str()),
        ("--workers=0", int.as_str()),
        ("--workers=-2", int.as_str()),
        ("--workers=4294967296", int.as_str()),
    ] {
        let (flag, value) = given.split_once('=').expect("a flag and its value");
        assert_eq!(
            exit(line(&[given])),
            format!("draw: {flag}='{value}': the lowering takes {takes}"),
            "{given}"
        );
    }
}

#[test]
fn a_limit_given_twice_is_refused_in_the_programs_words() {
    for flag in LIMITS {
        // Each form, and both, as the parser would take the last.
        for given in [
            vec![format!("{flag}=1"), format!("{flag}=2")],
            vec![flag.to_string(), "1".to_string(), format!("{flag}=2")],
        ] {
            let given: Vec<&str> = given.iter().map(String::as_str).collect();
            assert_eq!(
                exit(line(&given)),
                format!(
                    "draw: {flag} is given 2 times: each of the lowering's limits is given once"
                ),
                "{given:?}"
            );
        }
    }
}
