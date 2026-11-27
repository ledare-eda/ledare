//! The program's command line as answers_reading.py's argparse parser
//! reads it, each refusal's words as Python 3.12.12's argparse writes them
//! of that parser; its own refusal of the sign-off test, which
//! answers_reading.py runs until its step.

use tests_program::command;

use super::*;

fn strings(argv: &[&str]) -> Vec<String> {
    argv.iter().map(|a| a.to_string()).collect()
}

/// Each refusal as argparse writes it, of answers_reading.py's parser.
#[test]
fn a_refusal_is_argparse_s() {
    let cases: &[(&[&str], &str)] = &[
        (
            &[],
            "usage: answers_reading [-h] {drc,signoff} ...\nanswers_reading: error: the following arguments are required: command\n",
        ),
        (
            &["nope"],
            "usage: answers_reading [-h] {drc,signoff} ...\nanswers_reading: error: argument command: invalid choice: 'nope' (choose from drc, signoff)\n",
        ),
        (
            &["drc"],
            "usage: answers_reading drc [-h] --report REPORT --files FILES\n                           [--listed LISTED]\n                           [--listed-guidelines LISTED_GUIDELINES]\n                           [--signoff-report SIGNOFF_REPORT]\nanswers_reading drc: error: the following arguments are required: --report, --files\n",
        ),
        (
            &["drc", "--report=r"],
            "usage: answers_reading drc [-h] --report REPORT --files FILES\n                           [--listed LISTED]\n                           [--listed-guidelines LISTED_GUIDELINES]\n                           [--signoff-report SIGNOFF_REPORT]\nanswers_reading drc: error: the following arguments are required: --files\n",
        ),
        (
            &["drc", "--report=r", "--files=f", "x"],
            "usage: answers_reading [-h] {drc,signoff} ...\nanswers_reading: error: unrecognized arguments: x\n",
        ),
        (
            &["drc", "--list=x", "--report=r", "--files=f"],
            "usage: answers_reading drc [-h] --report REPORT --files FILES\n                           [--listed LISTED]\n                           [--listed-guidelines LISTED_GUIDELINES]\n                           [--signoff-report SIGNOFF_REPORT]\nanswers_reading drc: error: ambiguous option: --list=x could match --listed, --listed-guidelines\n",
        ),
        (
            &["drc", "--report", "--files=f"],
            "usage: answers_reading drc [-h] --report REPORT --files FILES\n                           [--listed LISTED]\n                           [--listed-guidelines LISTED_GUIDELINES]\n                           [--signoff-report SIGNOFF_REPORT]\nanswers_reading drc: error: argument --report: expected one argument\n",
        ),
        (
            &["signoff"],
            "usage: answers_reading signoff [-h] --report REPORT [--listed LISTED]\n                               [--declined-estimate DECLINED_ESTIMATE]\n                               [--estimate-override ESTIMATE_OVERRIDE]\n                               [--estimate-figure ESTIMATE_FIGURE]\nanswers_reading signoff: error: the following arguments are required: --report\n",
        ),
        (
            &["signoff", "--report=r", "--e=1"],
            "usage: answers_reading signoff [-h] --report REPORT [--listed LISTED]\n                               [--declined-estimate DECLINED_ESTIMATE]\n                               [--estimate-override ESTIMATE_OVERRIDE]\n                               [--estimate-figure ESTIMATE_FIGURE]\nanswers_reading signoff: error: ambiguous option: --e=1 could match --estimate-override, --estimate-figure\n",
        ),
        (
            &["drc", "--report=r", "--files=f", "--signoff-report"],
            "usage: answers_reading drc [-h] --report REPORT --files FILES\n                           [--listed LISTED]\n                           [--listed-guidelines LISTED_GUIDELINES]\n                           [--signoff-report SIGNOFF_REPORT]\nanswers_reading drc: error: argument --signoff-report: expected one argument\n",
        ),
        (
            &["drc", "--report=r", "--files=f", "-h=1"],
            "usage: answers_reading drc [-h] --report REPORT --files FILES\n                           [--listed LISTED]\n                           [--listed-guidelines LISTED_GUIDELINES]\n                           [--signoff-report SIGNOFF_REPORT]\nanswers_reading drc: error: argument -h/--help: ignored explicit argument '1'\n",
        ),
        (
            &["--", "drc"],
            "usage: answers_reading drc [-h] --report REPORT --files FILES\n                           [--listed LISTED]\n                           [--listed-guidelines LISTED_GUIDELINES]\n                           [--signoff-report SIGNOFF_REPORT]\nanswers_reading drc: error: the following arguments are required: --report, --files\n",
        ),
        (
            &["drc", "--sig"],
            "usage: answers_reading drc [-h] --report REPORT --files FILES\n                           [--listed LISTED]\n                           [--listed-guidelines LISTED_GUIDELINES]\n                           [--signoff-report SIGNOFF_REPORT]\nanswers_reading drc: error: argument --signoff-report: expected one argument\n",
        ),
    ];
    for (argv, words) in cases {
        let refused = command::parse(PROG, ANSWERS, &strings(argv))
            .map(|parsed| format!("{parsed:?}"))
            .unwrap_err();
        assert_eq!(refused.printed(), *words, "{argv:?}");
    }
}

/// The drc command's options, its sign-off report one that may be none.
#[test]
fn the_drc_command_s_options() {
    let parsed = command::parse(
        PROG,
        ANSWERS,
        &strings(&[
            "drc",
            "--report=r",
            "--files=f",
            "--listed=drc|a",
            "--listed=antenna|b",
            "--listed-g=g",
        ]),
    )
    .expect("parsed");
    assert_eq!(parsed.all("--listed"), ["drc|a", "antenna|b"]);
    assert_eq!(parsed.all("--listed-guidelines"), ["g"]);
    assert_eq!(parsed.one("--signoff-report"), "");
}

/// The sign-off test refused, as answers_reading.py runs it until its
/// step ports it.
#[test]
fn the_signoff_test_is_refused() {
    let argv: Vec<std::ffi::OsString> = ["signoff", "--report=r"].iter().map(Into::into).collect();
    let ended = run(&argv);
    assert_eq!(ended.status, 2);
    let said = String::from_utf8(ended.stderr).unwrap();
    assert!(
        said.ends_with(
            "answers_reading: error: signoff's test runs ledare/signoff/answers_reading.py, not \
             this program, until proposals/layout_in_rust.md's step 16i-12 ports it\n"
        ),
        "{said}"
    );
    assert_eq!(
        refused("x".to_string()).printed().lines().last(),
        Some("answers_reading: error: x")
    );
}
