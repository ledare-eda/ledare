//! The command line as reading.py's argparse parser reads it: its values,
//! and each refusal's words as Python 3.12.12's argparse writes them, of
//! the parser that refused it, its usage wrapped as argparse wraps it,
//! each case's words written by argparse itself of reading.py's parser.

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

/// Each refusal as argparse writes it, of reading.py's parser.
#[test]
fn a_refusal_is_argparse_s() {
    let cases: &[(&[&str], &str)] = &[
        (
            &[],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: the following arguments are required: command\n",
        ),
        (
            &["nope"],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: argument command: invalid choice: 'nope' (choose from lvs, symmetry, matching, electromigration, voltages, resistor_currents, preferred_resistor_currents, high_voltage_wells, poly_currents, narrow_poly, hot_carriers, diode_bias)\n",
        ),
        (
            &["--x", "lvs"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: the following arguments are required: --report, --netgen_report\n",
        ),
        (
            &["lvs"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: the following arguments are required: --report, --netgen_report\n",
        ),
        (
            &["lvs", "--report=r"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: the following arguments are required: --netgen_report\n",
        ),
        (
            &["lvs", "--report"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: argument --report: expected one argument\n",
        ),
        (
            &["lvs", "--report", "--netgen_report=n"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: argument --report: expected one argument\n",
        ),
        (
            &["lvs", "--report=r", "--netgen_report=n", "x"],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: unrecognized arguments: x\n",
        ),
        (
            &["electromigration", "--l=x", "--report=r", "--block=b"],
            "usage: reading electromigration [-h] --report REPORT\n                                [--declined-estimate DECLINED_ESTIMATE]\n                                [--estimate-override ESTIMATE_OVERRIDE]\n                                [--estimate-figure ESTIMATE_FIGURE] --block\n                                BLOCK [--listed LISTED]\n                                [--listed-child LISTED_CHILD]\nreading electromigration: error: ambiguous option: --l=x could match --listed, --listed-child\n",
        ),
        (
            &["poly_currents", "--e=1", "--report=r", "--block=b"],
            "usage: reading poly_currents [-h] --report REPORT\n                             [--declined-estimate DECLINED_ESTIMATE]\n                             [--estimate-override ESTIMATE_OVERRIDE]\n                             [--estimate-figure ESTIMATE_FIGURE] --block BLOCK\n                             [--listed LISTED]\nreading poly_currents: error: ambiguous option: --e=1 could match --estimate-override, --estimate-figure\n",
        ),
        (
            &["poly_currents", "--report=r"],
            "usage: reading poly_currents [-h] --report REPORT\n                             [--declined-estimate DECLINED_ESTIMATE]\n                             [--estimate-override ESTIMATE_OVERRIDE]\n                             [--estimate-figure ESTIMATE_FIGURE] --block BLOCK\n                             [--listed LISTED]\nreading poly_currents: error: the following arguments are required: --block\n",
        ),
        (
            &["hot_carriers", "--report=r", "--block"],
            "usage: reading hot_carriers [-h] --report REPORT\n                            [--declined-estimate DECLINED_ESTIMATE]\n                            [--estimate-override ESTIMATE_OVERRIDE]\n                            [--estimate-figure ESTIMATE_FIGURE] --block BLOCK\n                            [--listed LISTED]\nreading hot_carriers: error: argument --block: expected one argument\n",
        ),
        (
            &["lvs", "--report=r", "--netgen_report=n", "-h=1"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: argument -h/--help: ignored explicit argument '1'\n",
        ),
        (
            &["lvs", "--help=1"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: argument -h/--help: ignored explicit argument '1'\n",
        ),
        (
            &["lvs", "--", "--report=r"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: the following arguments are required: --report, --netgen_report\n",
        ),
        (
            &["--", "lvs"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: the following arguments are required: --report, --netgen_report\n",
        ),
        (
            &["lvs", "--report", "-5", "--netgen_report", "-x"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: argument --netgen_report: expected one argument\n",
        ),
        (
            &["narrow_poly", "--report=r", "--block=b", "--=x"],
            "usage: reading narrow_poly [-h] --report REPORT\n                           [--declined-estimate DECLINED_ESTIMATE]\n                           [--estimate-override ESTIMATE_OVERRIDE]\n                           [--estimate-figure ESTIMATE_FIGURE] --block BLOCK\n                           [--listed LISTED]\nreading narrow_poly: error: ambiguous option: --=x could match --help, --report, --declined-estimate, --estimate-override, --estimate-figure, --block, --listed\n",
        ),
        (
            &["voltages"],
            "usage: reading voltages [-h] --report REPORT\n                        [--declined-estimate DECLINED_ESTIMATE]\n                        [--estimate-override ESTIMATE_OVERRIDE]\n                        [--estimate-figure ESTIMATE_FIGURE] --block BLOCK\n                        [--listed LISTED]\n                        [--transient-figure TRANSIENT_FIGURE]\nreading voltages: error: the following arguments are required: --report, --block\n",
        ),
        (
            &["diode_bias", "--report=r"],
            "usage: reading diode_bias [-h] --report REPORT\n                          [--declined-estimate DECLINED_ESTIMATE]\n                          [--estimate-override ESTIMATE_OVERRIDE]\n                          [--estimate-figure ESTIMATE_FIGURE] --block BLOCK\n                          [--listed LISTED]\nreading diode_bias: error: the following arguments are required: --block\n",
        ),
        (
            &["--report=r", "lvs", "--report=r", "--netgen_report=n"],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: unrecognized arguments: --report=r\n",
        ),
        (
            &["lvs", "-h-x"],
            "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\nreading lvs: error: argument -h/--help: ignored explicit argument '-x'\n",
        ),
    ];
    for (argv, words) in cases {
        assert_eq!(refused_words(argv), *words, "{argv:?}");
    }
}

/// A command's options, by their names or a prefix of no other's, of
/// either form, the last of a stored one, each of an appended one in
/// order; a negative number a value; the first `--` taken by the command.
#[test]
fn a_command_s_options_are_read_as_argparse_reads_them() {
    let parsed = parse(
        "reading",
        READING,
        &strings(&[
            "--",
            "electromigration",
            "--rep=a",
            "--report",
            "b",
            "--block=-5",
            "--listed=x|y",
            "--listed",
            "z|w",
            "--listed-c=c|d|e",
            "--declined=e|why",
            "--estimate-f",
            "p|e||1",
        ]),
    )
    .expect("parsed");
    assert_eq!(parsed.command, "electromigration");
    assert_eq!(parsed.one("--report"), "b");
    assert_eq!(parsed.one("--block"), "-5");
    assert_eq!(parsed.all("--listed"), ["x|y", "z|w"]);
    assert_eq!(parsed.all("--listed-child"), ["c|d|e"]);
    assert_eq!(parsed.all("--declined-estimate"), ["e|why"]);
    assert_eq!(parsed.all("--estimate-figure"), ["p|e||1"]);
    assert!(parsed.all("--estimate-override").is_empty());
    // A value of a space, and an empty one.
    let parsed = parse(
        "reading",
        READING,
        &strings(&["lvs", "--report", "-a b", "--netgen_report="]),
    )
    .expect("parsed");
    assert_eq!(parsed.one("--report"), "-a b");
    assert_eq!(parsed.one("--netgen_report"), "");
    // A lone dash, a value.
    let parsed = parse(
        "reading",
        READING,
        &strings(&["lvs", "--report", "-", "--netgen_report", "n"]),
    )
    .expect("parsed");
    assert_eq!(parsed.one("--report"), "-");
}

/// `-h` refused where argparse would print its parser's help, by that
/// parser, and `-hx`'s `x` an extra; a negative number of Unicode's
/// digits a value, as argparse's pattern reads `\d`.
#[test]
fn help_is_refused_by_its_parser() {
    let lvs = "usage: reading lvs [-h] --report REPORT --netgen_report NETGEN_REPORT\n";
    for argv in [
        &["lvs", "-h"][..],
        &["lvs", "--report=r", "--netgen_report=n", "-hx=1"],
        &["lvs", "--he"],
        &["lvs", "-hh"],
    ] {
        assert_eq!(
            parse("reading", READING, &strings(argv)),
            Err(Refused::Help {
                usage: lvs.to_string(),
                prog: "reading lvs".to_string()
            }),
            "{argv:?}"
        );
    }
    let main = parse("reading", READING, &strings(&["-h", "lvs"])).unwrap_err();
    assert!(
        main.printed()
            .ends_with("reading: error: -h prints no help in this program: its usage is above\n"),
        "{main:?}"
    );
    let parsed = parse(
        "reading",
        READING,
        &strings(&["lvs", "--report", "-\u{663}", "--netgen_report", "-1.5"]),
    )
    .expect("parsed");
    assert_eq!(
        (parsed.one("--report"), parsed.one("--netgen_report")),
        ("-\u{663}", "-1.5")
    );
    for number in ["-5", "-.5", "-1.5", "-\u{663}\u{664}"] {
        assert!(negative_number(number), "{number}");
    }
    for other in ["-", "-.", "-5.", "-a", "--5", "-5a", "5"] {
        assert!(!negative_number(other), "{other}");
    }
}

/// A usage of one line where it fits, else wrapped as argparse wraps it;
/// a long name's on a line of its own.
#[test]
fn a_usage_is_wrapped_as_argparse_wraps_it() {
    let short = usage(78, "p", &["[-h]".to_string()], &[]);
    assert_eq!(short, "usage: p [-h]\n");
    let parts: Vec<String> = (0..12).map(|i| format!("[--option{i} O]")).collect();
    let long = "x".repeat(60);
    // Each written by argparse of a parser of these options and
    // positionals.
    assert_eq!(
        usage(78, &long, &parts[..2], &["POSITIONAL".to_string()]),
        format!("usage: {long}\n       [--option0 O] [--option1 O] POSITIONAL\n")
    );
    assert_eq!(
        usage(78, &long, &parts[..1], &[]),
        format!("usage: {long}\n       [--option0 O]\n")
    );
    assert_eq!(
        usage(78, "prog", &[], &["A".repeat(80), "B".to_string()]),
        format!(
            "usage: prog\n            {}\n            B\n",
            "A".repeat(80)
        )
    );
    assert_eq!(usage(78, "prog", &[], &[]), "usage: prog\n");
    // Of 78 columns, one line; of 79, wrapped.
    let fits = format!("[--{} O]", "x".repeat(63));
    assert_eq!(
        usage(78, "p", std::slice::from_ref(&fits), &[]),
        format!("usage: p {fits}\n")
    );
    let over = format!("[--{} O]", "x".repeat(64));
    assert_eq!(
        usage(78, "p", std::slice::from_ref(&over), &[]),
        format!("usage: p\n         {over}\n")
    );
    // Of positionals too, 78 columns on one line, which wrapping would
    // part.
    let positional = "X".repeat(64);
    assert_eq!(
        usage(
            78,
            "p",
            &["[-h]".to_string()],
            std::slice::from_ref(&positional)
        ),
        format!("usage: p [-h] {positional}\n")
    );
    // A long name's parts on one line where they fit, else each kind's
    // on lines of their own.
    let option = format!("[--{} O]", "o".repeat(36));
    let (first, second) = ("P".repeat(20), "Q".repeat(30));
    assert_eq!(
        usage(
            78,
            &long,
            std::slice::from_ref(&option),
            &[first.clone(), second.clone()]
        ),
        format!("usage: {long}\n       {option}\n       {first} {second}\n")
    );
}

/// `COLUMNS` read as Python's `int` reads it, of `shutil.get_terminal_size`
/// (Python 3.12.12's answers), the usage wrapped at it less two, as
/// argparse wraps it; of none, or of one that isn't a positive int, 80.
#[test]
fn the_usage_s_width_is_shutil_s() {
    for (text, read) in [
        ("40", Some(40)),
        (" 40 ", Some(40)),
        ("+40", Some(40)),
        ("4_0", Some(40)),
        ("-4", Some(-4)),
        ("4__0", None),
        ("_4", None),
        ("4_", None),
        ("\u{664}\u{660}", Some(40)),
        ("\t40\n", Some(40)),
        ("", None),
        ("x", None),
        ("-", None),
    ] {
        assert_eq!(python_int(text, 4300), read, "{text:?}");
    }
    assert!(python_int(&"1".repeat(4300), 4300).is_some());
    assert_eq!(python_int(&"1".repeat(4301), 4300), None);
    // Of another limit, or of none.
    assert_eq!(python_int(&"1".repeat(641), 640), None);
    assert!(python_int(&"0".repeat(5000), 0).is_some());
    let at = |columns: &'static str| {
        move |name: &str| (name == "COLUMNS").then(|| std::ffi::OsString::from(columns))
    };
    // The tests' stdout is no terminal.
    assert_eq!(terminal_width(&|_| None), 78);
    // A terminal's columns where COLUMNS gives none, and 80 of one of none.
    assert_eq!(width_of(&|_| None, &|| Some(50)), 48);
    assert_eq!(width_of(&|_| None, &|| Some(0)), 78);
    assert_eq!(width_of(&at("40"), &|| Some(50)), 38);
    assert_eq!(terminal_width(&at("0")), 78);
    assert_eq!(terminal_width(&at("40")), 38);
    // COLUMNS of more digits than PYTHONINTMAXSTRDIGITS lets `int` read
    // is none, and of a limit that Python refuses, the default's.
    let long = format!("{}40", "0".repeat(700));
    let limited = |limit: &'static str| {
        let long = long.clone();
        move |name: &str| match name {
            "COLUMNS" => Some(std::ffi::OsString::from(long.clone())),
            "PYTHONINTMAXSTRDIGITS" => Some(std::ffi::OsString::from(limit)),
            _ => None,
        }
    };
    assert_eq!(width_of(&limited("640"), &|| Some(50)), 48);
    assert_eq!(width_of(&limited("0"), &|| Some(50)), 38);
    assert_eq!(width_of(&limited("1"), &|| Some(50)), 38);
    assert_eq!(width_of(&limited(""), &|| Some(50)), 38);
    // COLUMNS as CPython 3.12's `shutil.get_terminal_size` reads it,
    // `int(os.environ['COLUMNS'])`, each CPython's own answer of its
    // columns, of a terminal of none: 80 where `int` refuses it, or it is
    // no more than 0.
    let long = "9".repeat(23);
    for (given, columns) in [
        ("40", 40),
        ("\x1c40", 80),
        ("\x1d40", 80),
        ("\x1e40", 80),
        ("\x1f40", 80),
        ("40\x1f", 80),
        ("\x0b40", 40),
        ("\x0c40", 40),
        ("\t40\n", 40),
        (" 40 ", 40),
        ("\u{a0}40", 40),
        ("\u{3000}40", 40),
        ("\u{2003}40", 40),
        ("+40", 40),
        ("-40", 80),
        ("4_0", 40),
        ("4__0", 80),
        ("_40", 80),
        ("0040", 40),
        ("", 80),
        ("0", 80),
        ("-0", 80),
        ("2147483648", 2_147_483_648),
        ("\u{661}\u{662}", 12),
        ("40.0", 80),
        ("x", 80),
    ] {
        let given = std::ffi::OsString::from(given);
        let variable = |name: &str| (name == "COLUMNS").then(|| given.clone());
        assert_eq!(width_of(&variable, &|| None), columns - 2, "{given:?}");
    }
    // Past an i64, as wide as an i64 holds, which wraps nothing.
    let variable = |name: &str| (name == "COLUMNS").then(|| std::ffi::OsString::from(&long));
    assert!(width_of(&variable, &|| None) > 1 << 60);
    let cases: &[(&str, &[&str], &str)] = &[
        (
            "40",
            &["poly_currents"],
            "usage: reading poly_currents [-h]\n                             --report\n                             REPORT\n                             [--declined-estimate DECLINED_ESTIMATE]\n                             [--estimate-override ESTIMATE_OVERRIDE]\n                             [--estimate-figure ESTIMATE_FIGURE]\n                             --block\n                             BLOCK\n                             [--listed LISTED]\nreading poly_currents: error: the following arguments are required: --report, --block\n",
        ),
        (
            "40",
            &[],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: the following arguments are required: command\n",
        ),
        (
            "60",
            &["poly_currents"],
            "usage: reading poly_currents [-h] --report REPORT\n                             [--declined-estimate DECLINED_ESTIMATE]\n                             [--estimate-override ESTIMATE_OVERRIDE]\n                             [--estimate-figure ESTIMATE_FIGURE]\n                             --block BLOCK\n                             [--listed LISTED]\nreading poly_currents: error: the following arguments are required: --report, --block\n",
        ),
        (
            "60",
            &[],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: the following arguments are required: command\n",
        ),
        (
            "100",
            &["poly_currents"],
            "usage: reading poly_currents [-h] --report REPORT [--declined-estimate DECLINED_ESTIMATE]\n                             [--estimate-override ESTIMATE_OVERRIDE]\n                             [--estimate-figure ESTIMATE_FIGURE] --block BLOCK [--listed LISTED]\nreading poly_currents: error: the following arguments are required: --report, --block\n",
        ),
        (
            "100",
            &[],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: the following arguments are required: command\n",
        ),
        (
            "3",
            &["poly_currents"],
            "usage: reading poly_currents\n       [-h]\n       --report\n       REPORT\n       [--declined-estimate DECLINED_ESTIMATE]\n       [--estimate-override ESTIMATE_OVERRIDE]\n       [--estimate-figure ESTIMATE_FIGURE]\n       --block\n       BLOCK\n       [--listed LISTED]\nreading poly_currents: error: the following arguments are required: --report, --block\n",
        ),
        (
            "3",
            &[],
            "usage: reading\n       [-h]\n       {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n       ...\nreading: error: the following arguments are required: command\n",
        ),
        (
            " 5_0 ",
            &["poly_currents"],
            "usage: reading poly_currents [-h] --report\n                             REPORT\n                             [--declined-estimate DECLINED_ESTIMATE]\n                             [--estimate-override ESTIMATE_OVERRIDE]\n                             [--estimate-figure ESTIMATE_FIGURE]\n                             --block BLOCK\n                             [--listed LISTED]\nreading poly_currents: error: the following arguments are required: --report, --block\n",
        ),
        (
            " 5_0 ",
            &[],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: the following arguments are required: command\n",
        ),
        (
            "x",
            &["poly_currents"],
            "usage: reading poly_currents [-h] --report REPORT\n                             [--declined-estimate DECLINED_ESTIMATE]\n                             [--estimate-override ESTIMATE_OVERRIDE]\n                             [--estimate-figure ESTIMATE_FIGURE] --block BLOCK\n                             [--listed LISTED]\nreading poly_currents: error: the following arguments are required: --report, --block\n",
        ),
        (
            "x",
            &[],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: the following arguments are required: command\n",
        ),
        (
            "0",
            &["poly_currents"],
            "usage: reading poly_currents [-h] --report REPORT\n                             [--declined-estimate DECLINED_ESTIMATE]\n                             [--estimate-override ESTIMATE_OVERRIDE]\n                             [--estimate-figure ESTIMATE_FIGURE] --block BLOCK\n                             [--listed LISTED]\nreading poly_currents: error: the following arguments are required: --report, --block\n",
        ),
        (
            "0",
            &[],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: the following arguments are required: command\n",
        ),
        (
            "-5",
            &["poly_currents"],
            "usage: reading poly_currents [-h] --report REPORT\n                             [--declined-estimate DECLINED_ESTIMATE]\n                             [--estimate-override ESTIMATE_OVERRIDE]\n                             [--estimate-figure ESTIMATE_FIGURE] --block BLOCK\n                             [--listed LISTED]\nreading poly_currents: error: the following arguments are required: --report, --block\n",
        ),
        (
            "-5",
            &[],
            "usage: reading [-h]\n               {lvs,symmetry,matching,electromigration,voltages,resistor_currents,preferred_resistor_currents,high_voltage_wells,poly_currents,narrow_poly,hot_carriers,diode_bias}\n               ...\nreading: error: the following arguments are required: command\n",
        ),
    ];
    for (columns, argv, words) in cases {
        let refused = parse("reading", READING, &strings(argv)).unwrap_err();
        let Refused::Usage {
            usage: _,
            words: said,
        } = &refused
        else {
            panic!("{refused:?}");
        };
        let options: Vec<String> = match argv.first() {
            Some(command) => std::iter::once(Option_::help())
                .chain((READING.options)(command).into_iter().skip(1))
                .flat_map(|option| option.usage())
                .collect(),
            None => vec!["[-h]".to_string()],
        };
        let (prog, positionals) = match argv.first() {
            Some(command) => (format!("reading {command}"), Vec::new()),
            None => (
                "reading".to_string(),
                vec![format!("{{{}}}", COMMANDS.join(",")), "...".to_string()],
            ),
        };
        let width = terminal_width(&at(columns));
        assert_eq!(
            format!("{}{said}\n", usage(width, &prog, &options, &positionals)),
            *words,
            "{columns:?} {argv:?}"
        );
    }
}

/// A value of a negative number's form and a final newline, as argparse's
/// `$` matches before it.
#[test]
fn a_negative_number_s_newline() {
    let parsed = parse(
        "reading",
        READING,
        &strings(&["lvs", "--report", "-1\n", "--netgen_report", "-.5\n"]),
    )
    .expect("parsed");
    assert_eq!(
        (parsed.one("--report"), parsed.one("--netgen_report")),
        ("-1\n", "-.5\n")
    );
    assert!(!negative_number("-1\n\n"));
    assert!(!negative_number("\n-1"));
}
