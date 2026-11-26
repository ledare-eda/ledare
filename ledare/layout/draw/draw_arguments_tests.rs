// Tests of the crate `draw_arguments`: the command line read as
// stick_layout.py's parser and its `run` read a `draw` step's, each refusal
// in its words, which draw_test.py holds to the Python's own.

use super::*;
use std::os::unix::ffi::OsStringExt;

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

fn usage(argv: Vec<OsString>) -> String {
    match parse(&argv) {
        Err(Refused::Usage(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_flags_value_is_given_after_an_equals_sign_or_apart_and_the_last_given_stands() {
    let parsed = parse(&line(&[
        "--diagram",
        "first.stk",
        "--diagram=second.stk",
        "--child-cells=//a|a.binpb",
        "--child-cells",
        "//b|b.binpb",
        "--subcell-depth=2",
        "--output=ignored",
        // A value that argparse took as an argument: a negative number, a
        // hyphen alone, an empty word, a word with a space.
        "--choices",
        "-1",
        "--text",
        "-",
        "--drawn",
        "",
        "--rows",
        "--not a flag",
    ]))
    .expect("parsed");
    assert_eq!(parsed.get("--diagram"), Some(OsStr::new("second.stk")));
    assert_eq!(parsed.get("--block"), Some(OsStr::new("block")));
    assert_eq!(parsed.child_cells(), words(&["//a|a.binpb", "//b|b.binpb"]));
    assert!(!parsed.script());
    assert_eq!(parsed.get("--gds"), None);
    assert_eq!(parsed.get("--choices"), Some(OsStr::new("-1")));
    assert_eq!(parsed.get("--text"), Some(OsStr::new("-")));
    assert_eq!(parsed.get("--drawn"), Some(OsStr::new("")));
    assert_eq!(parsed.get("--rows"), Some(OsStr::new("--not a flag")));
}

#[test]
fn a_flag_takes_no_flag_as_its_value() {
    // `--choices --gds=new` gives --choices no value, as argparse refused
    // it, where taking the next word kept the earlier --gds.
    for next in [
        "--gds=new",
        "--nonsense",
        "-abc",
        "--",
        "--subcell=2",
        "-h",
        "--choi",
        "--help=x",
    ] {
        assert_eq!(
            usage(line(&["--gds=old", "--choices", next])),
            "argument --choices: expected one argument",
            "{next}"
        );
    }
    assert_eq!(
        usage(line(&["--rows"])),
        "argument --rows: expected one argument"
    );
}

#[test]
fn what_argparse_refused_is_a_usage_in_its_words() {
    assert_eq!(
        usage(words(&["draw", "--block=b"])),
        "the following arguments are required: --variant, --pdk, --descriptors, --pdks, \
         --parameters-text, --parameters, --circuit-in, --pdk-descriptor"
    );
    assert_eq!(
        usage(vec![]),
        "the following arguments are required: step, --block, --variant, --pdk, --descriptors, \
         --pdks, --parameters-text, --parameters, --circuit-in, --pdk-descriptor"
    );
    assert_eq!(
        usage(line(&["--nothing=1", "extra", "--nothing", "x"])),
        "unrecognized arguments: --nothing=1 extra --nothing x"
    );
    assert_eq!(
        usage(line(&["--subcell-depth=two"])),
        "argument --subcell-depth: invalid int value: 'two'"
    );
    assert_eq!(
        usage(line(&["--subcell-depth=it's"])),
        "argument --subcell-depth: invalid int value: \"it's\""
    );
    let mut wrong = line(&[]);
    wrong[0] = "sketch".into();
    assert_eq!(
        usage(wrong),
        "argument step: invalid choice: 'sketch' (choose from declarations, expand, draw)"
    );
    // An abbreviation of more than one flag, in their order.
    assert_eq!(
        usage(line(&["--subcell=2"])),
        "ambiguous option: --subcell=2 could match --subcells, --subcell-cells, --subcell-depth"
    );
    assert_eq!(
        usage(line(&["--pdk-d=x"])),
        "ambiguous option: --pdk-d=x could match --pdk-descriptor, --pdk-descriptors"
    );
}

#[test]
fn the_refusals_come_in_argparses_order() {
    // The step is refused as it is taken, before a flag after it.
    let mut first = line(&["--subcell-depth=x"]);
    first[0] = "bad".into();
    assert_eq!(
        usage(first),
        "argument step: invalid choice: 'bad' (choose from declarations, expand, draw)"
    );
    // A flag before the step is refused first.
    let mut after = words(&["--subcell-depth=x"]);
    after.extend(line(&[]).into_iter().map(
        |word| {
            if word == "draw" { "bad".into() } else { word }
        },
    ));
    assert_eq!(
        usage(after),
        "argument --subcell-depth: invalid int value: 'x'"
    );
    // What is missing before what is unrecognized.
    assert_eq!(
        usage(words(&["draw", "--nothing"])),
        "the following arguments are required: --block, --variant, --pdk, --descriptors, \
         --pdks, --parameters-text, --parameters, --circuit-in, --pdk-descriptor"
    );
    // An argument before any flag is the step, and the next is
    // unrecognized.
    let mut two = words(&["draw", "draw"]);
    two.extend(line(&[]).into_iter().skip(1));
    assert_eq!(usage(two), "unrecognized arguments: draw");
}

#[test]
fn ints_are_read_as_int_reads_them() {
    for read in ["1_000", " 2 ", "+3", "-1", "\u{663}", "9223372036854775808"] {
        assert!(parse(&line(&["--subcell-depth", read])).is_ok(), "{read}");
    }
    for refused in ["1__0", "_1", "\u{b2}", "1.0", ""] {
        assert_eq!(
            usage(line(&[&format!("--subcell-depth={refused}")])),
            format!(
                "argument --subcell-depth: invalid int value: {}",
                python_format::repr(refused)
            )
        );
    }
}

#[test]
fn an_abbreviation_and_dashes_are_read_as_argparse_read_them() {
    // An abbreviation of one flag is the flag.
    let parsed = parse(&line(&["--subcell-de=2", "--choi", "c", "--rea=x"])).err();
    assert_eq!(
        parsed,
        Some(Refused::Usage(
            "unrecognized arguments: --rea=x".to_string()
        ))
    );
    let parsed = parse(&line(&["--subcell-de=2", "--choi", "c"])).expect("parsed");
    assert_eq!(parsed.get("--subcell-depth"), Some(OsStr::new("2")));
    assert_eq!(parsed.get("--choices"), Some(OsStr::new("c")));
    assert_eq!(
        usage(line(&["--subcell-de=x"])),
        "argument --subcell-depth: invalid int value: 'x'"
    );
    // `-=` names every flag, as an abbreviation of `-`.
    assert!(
        usage(line(&["-=x"])).starts_with("ambiguous option: -=x could match -h, --help, --block")
    );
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
    // After `--`, every word an argument: the step, where none is yet.
    let mut after: Vec<OsString> = line(&[]).into_iter().skip(1).collect();
    after.extend(words(&["--", "draw"]));
    assert!(parse(&after).is_ok());
    after.push("--rows=r".into());
    assert_eq!(usage(after), "unrecognized arguments: --rows=r");
    assert_eq!(
        usage(line(&["--", "--rows=r"])),
        "unrecognized arguments: -- --rows=r"
    );
    let mut no_step: Vec<OsString> = line(&[]).into_iter().skip(1).collect();
    no_step.push("--".into());
    assert_eq!(usage(no_step), "the following arguments are required: step");
    let mut dashes: Vec<OsString> = line(&[]).into_iter().skip(1).collect();
    dashes.extend(words(&["--", "--", "draw"]));
    assert_eq!(
        usage(dashes),
        "argument step: invalid choice: '--' (choose from declarations, expand, draw)"
    );
    assert_eq!(
        usage(line(&["--choices", "--"])),
        "argument --choices: expected one argument"
    );
}

#[test]
fn the_help_is_refused() {
    // The help, which argparse printed: refused as unrecognized.
    for given in ["-h", "--help", "--he", "-hx"] {
        assert_eq!(
            usage(line(&[given])),
            format!("unrecognized arguments: {given}"),
            "{given}"
        );
    }
    // Of a value, refused in argparse's words.
    for (given, value) in [
        ("--help=x", "x"),
        ("-h=", ""),
        ("--he=y", "y"),
        ("-h-x", "-x"),
    ] {
        assert_eq!(
            usage(line(&[given])),
            format!("argument -h/--help: ignored explicit argument '{value}'"),
            "{given}"
        );
    }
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
fn a_word_of_no_utf8_is_read_as_pythons_str_of_it() {
    let mut argv = line(&[]);
    argv.push(OsString::from_vec(b"--choices=\xff".to_vec()));
    argv.push(OsString::from_vec(b"--diagram=d\xfe.stk".to_vec()));
    let parsed = parse(&argv).expect("parsed");
    assert_eq!(
        parsed.get("--choices").map(OsStr::as_bytes),
        Some(&b"\xff"[..])
    );
    assert_eq!(parsed.printed("--diagram"), "d\\udcfe.stk");
    let mut odd = line(&[]);
    odd.push(OsString::from_vec(b"--subcell-depth=\xff".to_vec()));
    assert_eq!(
        usage(odd),
        "argument --subcell-depth: invalid int value: '\\udcff'"
    );
    let mut unknown = line(&[]);
    unknown.push(OsString::from_vec(b"--\xff".to_vec()));
    assert_eq!(usage(unknown), "unrecognized arguments: --\\udcff");
    let mut step = line(&[]);
    step[0] = OsString::from_vec(b"dr\xe2aw".to_vec());
    assert_eq!(
        usage(step),
        "argument step: invalid choice: 'dr\\udce2aw' (choose from declarations, expand, draw)"
    );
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
fn a_refusals_words_are_printed_as_the_python_printed_them() {
    let refused = Refused::Usage("unrecognized arguments: x".to_string());
    assert_eq!(
        refused.words(),
        format!("{USAGE}stick_layout: error: unrecognized arguments: x\n")
    );
    assert_eq!(refused.status(), 2);
    assert_eq!(Refused::Exit("give".to_string()).words(), "give\n");
    assert_eq!(Refused::Exit("give".to_string()).status(), 1);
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
