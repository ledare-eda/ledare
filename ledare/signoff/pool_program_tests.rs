// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The programs' command line, the limits of the pool's answers and what a
//! check's error says of a declined column, as pool.py and limits.py said
//! them.

use super::*;

const VOLTAGES: Takes = Takes {
    answers: true,
    signoff: false,
    cells: false,
    channels: false,
    records: false,
    limits: false,
    periods: true,
};

const DIODE_BIAS: Takes = Takes {
    answers: true,
    signoff: true,
    cells: false,
    channels: false,
    records: false,
    limits: false,
    periods: true,
};

/// hot_carriers_report's, which takes the records and the channels apart,
/// and no cells.
const HOT_CARRIERS: Takes = Takes {
    answers: true,
    signoff: false,
    cells: false,
    channels: true,
    records: true,
    limits: false,
    periods: false,
};

fn argv(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

/// Why `found` is refused: its refusal's last line's words, after
/// `tool report: error: `.
fn why(found: Result<Arguments, Usage>) -> String {
    let printed = found.unwrap_err().to_string();
    let last = printed.lines().last().unwrap_or_default();
    last.strip_prefix("tool report: error: ")
        .unwrap_or(last)
        .to_string()
}

/// What `arguments` refuses of `words`, the program `tool`'s, its two
/// lines.
fn refused(words: &[OsString], takes: Takes) -> String {
    arguments("tool", words, takes).unwrap_err().to_string()
}

/// The voltage check's every option, given.
const GIVEN: [&str; 9] = [
    "report",
    "--block=//b:b",
    "--circuit=c",
    "--pdk=p",
    "--descriptor=d",
    "--readings=r",
    "--pool-answers=p",
    "--answers=a",
    "--report=o",
];

const VOLTAGES_USAGE: &str = "usage: tool report --block=BLOCK --circuit=CIRCUIT --pdk=PDK \
                              --descriptor=DESCRIPTOR --readings=READINGS \
                              --pool-answers=POOL_ANSWERS --answers=ANSWERS --report=REPORT \
                              [--pool-part={given,deferred}] [--pool=POOL] \
                              [--pool-error=POOL_ERROR] \
                              [--simulation-results=SIMULATION_RESULTS] \
                              [--model-set=<set>] [--in-process]\n";

#[test]
fn the_report_command() {
    let mut words = GIVEN.to_vec();
    words.push("--in-process");
    let found = arguments("tool", &argv(&words), VOLTAGES).unwrap();
    assert_eq!(found.circuit, PathBuf::from("c"));
    assert_eq!(found.descriptor, PathBuf::from("d"));
    assert_eq!((found.block.as_str(), found.pdk.as_str()), ("//b:b", "p"));
    assert_eq!(found.signoff, None);
    assert!(!found.deferred && found.in_process);
    assert!(found.results.is_empty() && found.channel_results.is_empty());
    // The pool's results directories, each by its set as Bazel gives them
    // (`signoff_reports.bzl`), in the order given, whose plots the
    // readings' periods name.
    let mut words = GIVEN.to_vec();
    words.extend([
        "--simulation-results=ordinary=bazel-out/k8/bin/s/ordinary_results",
        "--simulation-results=ordinary=r0",
        "--simulation-results=mismatch=m1",
        "--model-set=ordinary",
        "--model-set=mismatch",
    ]);
    let found = arguments("tool", &argv(&words), VOLTAGES).unwrap();
    let named = |set: &str, path: &str| (set.to_string(), PathBuf::from(path));
    assert_eq!(
        found.results,
        [
            named("ordinary", "bazel-out/k8/bin/s/ordinary_results"),
            named("ordinary", "r0"),
            named("mismatch", "m1"),
        ]
    );
    // A directory without its set, sets not together, and a set that the
    // simulator doesn't declare (`--model-set`), refused.
    for (given, words_said) in [
        (&["--simulation-results=r1"][..], "isn't <set>=<directory>"),
        (
            &[
                "--model-set=ordinary",
                "--model-set=mismatch",
                "--simulation-results=ordinary=r0",
                "--simulation-results=unknown=u0",
            ][..],
            "--simulation-results: the set unknown isn't one that the simulator declares \
             (--model-set: ordinary, mismatch)",
        ),
        (
            &["--simulation-results=ordinary=r0"][..],
            "--simulation-results: the set ordinary isn't one that the simulator declares \
             (--model-set: none)",
        ),
        (
            &[
                "--model-set=ordinary",
                "--model-set=mismatch",
                "--simulation-results=ordinary=r0",
                "--simulation-results=mismatch=m0",
                "--simulation-results=ordinary=r1",
            ][..],
            "the set ordinary's directories aren't together",
        ),
    ] {
        let mut words = GIVEN.to_vec();
        words.extend(given);
        let refused = why(arguments("tool", &argv(&words), VOLTAGES));
        assert!(refused.contains(words_said), "{refused}");
    }
    // A check that reads no period takes none.
    let mut words = GIVEN.to_vec();
    words.push("--simulation-results=r1");
    assert_eq!(
        why(arguments(
            "tool",
            &argv(&words),
            Takes {
                periods: false,
                ..VOLTAGES
            }
        )),
        "unexpected option \"--simulation-results\""
    );
    let with = |part: &str| {
        let mut words = GIVEN.to_vec();
        words.push(part);
        arguments("tool", &argv(&words), VOLTAGES)
    };
    assert!(with("--pool-part=deferred").unwrap().deferred);
    assert!(!with("--pool-part=given").unwrap().deferred);
    // The part read in process, apart, never beside a deferred one.
    assert_eq!(with("--pool=q").unwrap().pool, Some(PathBuf::from("q")));
    assert_eq!(with("--pool-part=given").unwrap().pool, None);
    let mut both = GIVEN.to_vec();
    both.extend(["--pool-part=deferred", "--pool=q"]);
    let cases: [(Vec<&str>, &str); 9] = [
        (both, "--pool isn't given with --pool-part=deferred"),
        (
            [&GIVEN[..], &["--pool-part=later"]].concat(),
            "--pool-part=\"later\" is neither given nor deferred",
        ),
        (
            vec!["report", "--block=//b:b"],
            "missing --circuit, --pdk, --descriptor, --readings, --pool-answers, --answers, \
             --report",
        ),
        (
            [&GIVEN[..], &["--cells=x"]].concat(),
            "unexpected option \"--cells\"",
        ),
        (
            [&GIVEN[..], &["--block=//c:c"]].concat(),
            "--block given twice",
        ),
        (
            [&["report", "--circuit", "c"][..], &GIVEN[2..]].concat(),
            "--circuit requires --circuit=<value>",
        ),
        (
            [&["report", "--block="][..], &GIVEN[2..]].concat(),
            "--block is empty: give --block=<value>",
        ),
        (
            [&GIVEN[..], &["--in-process=1"]].concat(),
            "--in-process takes no value",
        ),
        ([&GIVEN[..], &["-h"]].concat(), "unexpected option \"-h\""),
    ];
    for (words, why) in cases {
        assert_eq!(
            refused(&argv(&words), VOLTAGES),
            format!("{VOLTAGES_USAGE}tool report: error: {why}\n"),
            "{words:?}"
        );
    }
    assert_eq!(
        refused(&argv(&["measure"]), VOLTAGES),
        "usage: tool {report} ...\ntool: error: unknown command \"measure\": expected report\n"
    );
}

#[test]
fn the_diode_bias_requires_its_sign_off_file_and_a_path_is_any_bytes() {
    use std::os::unix::ffi::OsStringExt;
    let mut words = argv(&GIVEN);
    assert!(refused(&words, DIODE_BIAS).ends_with("tool report: error: missing --signoff\n"));
    // Not the voltage check's, which reads no sign-off file.
    words.push(OsString::from("--signoff=s"));
    assert!(
        refused(&words, VOLTAGES)
            .ends_with("tool report: error: unexpected option \"--signoff\"\n")
    );
    assert_eq!(
        arguments("tool", &words, DIODE_BIAS).unwrap().signoff,
        Some(PathBuf::from("s"))
    );
    let mut bytes = argv(&GIVEN[..5]);
    bytes.push(OsString::from_vec(b"--readings=r\xff".to_vec()));
    bytes.extend(argv(&GIVEN[6..]));
    bytes.push(OsString::from("--signoff=s"));
    let found = arguments("tool", &bytes, DIODE_BIAS).unwrap();
    assert_eq!(found.readings.as_os_str().as_bytes(), b"r\xff");
    let mut text = argv(&GIVEN[..3]);
    text.push(OsString::from_vec(b"--pdk=p\xff".to_vec()));
    text.extend(argv(&GIVEN[4..]));
    assert!(
        refused(&text, DIODE_BIAS)
            .ends_with("tool report: error: --pdk=\"p\u{fffd}\" isn't UTF-8\n")
    );
}

#[test]
fn the_records_and_the_channels_of_a_check_that_takes_them() {
    use std::os::unix::ffi::OsStringExt;
    let with = |more: &[&[u8]]| {
        let mut words = argv(&GIVEN);
        words.extend(more.iter().map(|m| OsString::from_vec(m.to_vec())));
        arguments("tool", &words, HOT_CARRIERS)
    };
    let found = with(&[
        b"--unrecorded=3",
        b"--unrecorded=12",
        b"--unrecorded-error=3:e\xff",
        b"--channels-part=deferred",
    ])
    .unwrap();
    assert_eq!(found.unrecorded, [3, 12]);
    assert_eq!(found.unrecorded_error.len(), 1);
    assert_eq!(found.unrecorded_error[0].0, 3);
    assert_eq!(found.unrecorded_error[0].1.as_os_str().as_bytes(), b"e\xff");
    assert!(found.channels_deferred);
    // The flag, of no value, may be given again, as the fills' options
    // append; a stored option is given once.
    assert!(
        with(&[b"--in-process", b"--in-process"])
            .unwrap()
            .in_process
    );
    for (more, why) in [
        (
            &[&b"--unrecorded=+3"[..]][..],
            "--unrecorded=\"+3\" isn't a fill's number",
        ),
        (
            &[&b"--unrecorded=3"[..], b"--unrecorded=\xd9\xa3"][..],
            "--unrecorded=\"\u{663}\" isn't a fill's number",
        ),
        (
            &[&b"--unrecorded=3"[..], b"--unrecorded=\xff"][..],
            "--unrecorded=\"\u{fffd}\" isn't UTF-8",
        ),
        (
            &[&b"--unrecorded-error=x:p"[..]][..],
            "--unrecorded-error=\"x:p\" isn't <fill>:<path>",
        ),
        (
            &[&b"--unrecorded-error=4:p"[..]][..],
            "--unrecorded-error=4:... needs --unrecorded=4",
        ),
        (
            &[&b"--channels-part=deferred"[..], b"--channels=c"][..],
            "--channels isn't given with --channels-part=deferred",
        ),
    ] {
        let found = with(more).unwrap_err().to_string();
        assert!(
            found.ends_with(&format!("tool report: error: {why}\n")),
            "{more:?}: {found}"
        );
        assert_eq!(found.lines().count(), 2, "{found}");
    }
}

fn declining(temperatures: &[f64]) -> Limits {
    Limits {
        pdk: Pdk::default(),
        declined: vec![(
            "estimated_electromigration_at_150c".to_string(),
            temperatures.to_vec(),
        )],
    }
}

#[test]
fn a_declined_column_that_would_cover_the_use() {
    let error = "no source covers gf180mcuD at 140 °C: its electromigration limits are tabulated \
                 at 125 °C";
    assert_eq!(
        uncovered(error, &declining(&[150.0])).unwrap(),
        format!(
            "{error}; the target declines estimated_electromigration_at_150c, Ledare's estimate \
             of the limits above the PDK's hottest, which would cover it"
        )
    );
    // A column that covers no hotter use, or another error, says nothing.
    assert_eq!(uncovered(error, &declining(&[130.0])).unwrap(), error);
    assert_eq!(
        uncovered("the pool failed", &declining(&[150.0])).unwrap(),
        "the pool failed"
    );
    assert_eq!(
        uncovered("no source covers x at -5.5 °C", &declining(&[0.0])).unwrap(),
        "no source covers x at -5.5 °C; the target declines estimated_electromigration_at_150c, \
         Ledare's estimate of the limits above the PDK's hottest, which would cover it"
    );
    // Non-ASCII digits, superscripts, and non-temperature suffixes are not
    // matched as ASCII temperatures; a PDK's name of a separator that
    // `str.isspace` counts a space isn't matched either.
    for error in [
        "no source covers mock at \u{662}.\u{665} °C",
        "no source covers mock at \u{b2} °C",
        "no source covers mo\u{1c}ck at 140 °C",
        "no source covers mock at \u{662}.\u{665}x °C",
        "no source covers mock at \u{662}\u{665}",
    ] {
        assert_eq!(uncovered(error, &declining(&[150.0])).unwrap(), error);
    }
    // A temperature that Rust's parse of a float refuses.
    assert_eq!(
        uncovered("no source covers x at 1.2.3 °C", &declining(&[0.0])).unwrap_err(),
        Raised::new(Class::ValueError, "'1.2.3' isn't a number")
    );
}

#[test]
fn the_pools_limits() {
    use descriptor_answers_rust_proto::ledare::PlannedColumn;
    use quantity_rust_proto::ledare::Quantity;
    let celsius = |v: f64| Quantity {
        value: Some(v),
        unit: Some("degC".to_string()),
        ..Default::default()
    };
    let taken = DescriptorAnswers {
        planned: vec![
            PlannedColumn {
                estimate: "taken".to_string(),
                derating: buffa::MessageField::some(Quantity {
                    value: Some(0.5),
                    unit: Some("1".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            PlannedColumn {
                estimate: "declined".to_string(),
                declined: true,
                uncovered: vec![celsius(150.0)],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let found = limited(Pdk::default(), &taken).unwrap();
    assert_eq!(found.declined, vec![("declined".to_string(), vec![150.0])]);
    assert!(
        found
            .pdk
            .signoff
            .as_option()
            .unwrap()
            .electromigration
            .is_set()
    );
    let mut wrong = taken.clone();
    wrong.planned[1].uncovered[0].unit = Some("V".to_string());
    assert_eq!(
        limited(Pdk::default(), &wrong).unwrap_err().class,
        Class::QuantityError
    );
}

#[test]
fn a_bare_stop_iteration_is_its_class_alone() {
    assert_eq!(
        failed(&Raised::new(Class::StopIteration, "")),
        "StopIteration"
    );
    assert_eq!(failed(&Raised::new(Class::ValueError, "")), "ValueError: ");
    assert_eq!(failed(&Raised::key("M1")), "KeyError: 'M1'");
}

#[test]
fn the_channels_apart_of_a_check_that_reads_them() {
    let mut words = argv(&[
        "report",
        "--block=//b:b",
        "--circuit=c",
        "--pdk=p",
        "--descriptor=d",
        "--readings=r",
        "--pool-answers=p",
        "--answers=a",
        "--report=o",
    ]);
    let found = arguments("tool", &words, HOT_CARRIERS).unwrap();
    assert_eq!(channels(&found).unwrap(), Part::InFile);
    // Not a check's that reads no channels of its own.
    words.push(OsString::from("--channels=c"));
    assert_eq!(
        why(arguments("tool", &words, VOLTAGES)),
        "unexpected option \"--channels\""
    );
    let found = arguments("tool", &words, HOT_CARRIERS).unwrap();
    assert_eq!(channels(&found).unwrap(), Part::Given(PathBuf::from("c")));
    words.push(OsString::from("--channels-part=deferred"));
    assert_eq!(
        why(arguments("tool", &words, HOT_CARRIERS)),
        "--channels isn't given with --channels-part=deferred"
    );
    words.pop();
    words.push(OsString::from("--channels-part=later"));
    assert_eq!(
        why(arguments("tool", &words, HOT_CARRIERS)),
        "--channels-part=\"later\" is neither given nor deferred"
    );
    // The words of what reading them raised, read where the check reads
    // them: a file that isn't there, its OSError then.
    words.pop();
    words.push(OsString::from("--channels-error=/nonexistent/words"));
    let found = arguments("tool", &words, HOT_CARRIERS).unwrap();
    let refused = channels(&found).unwrap_err();
    assert_eq!(
        refused,
        Raised::new(
            Class::Os("FileNotFoundError"),
            "/nonexistent/words: No such file or directory (os error 2)"
        )
    );
}

#[test]
fn a_sweeps_run_and_its_unmade_records() {
    let mut words = argv(&[
        "report",
        "--block=//b:b",
        "--circuit=c",
        "--pdk=p",
        "--descriptor=d",
        "--readings=r",
        "--pool-answers=p",
        "--answers=a",
        "--report=o",
    ]);
    // A flag, of every program: it takes no value.
    let found = arguments("tool", &words, VOLTAGES).unwrap();
    assert!(!found.in_process);
    words.push(OsString::from("--in-process"));
    let found = arguments("tool", &words, VOLTAGES).unwrap();
    assert!(found.in_process);
    // The records made, all of them, or all but those named.
    let found = arguments("tool", &words, HOT_CARRIERS).unwrap();
    assert_eq!(unrecorded(&found, 7).unwrap(), None);
    words.push(OsString::from("--unrecorded=2"));
    assert_eq!(
        why(arguments("tool", &words, VOLTAGES)),
        "unexpected option \"--unrecorded\""
    );
    words.push(OsString::from("--unrecorded=5"));
    let found = arguments("tool", &words, HOT_CARRIERS).unwrap();
    assert_eq!(found.unrecorded, vec![2, 5]);
    // A fill past an unmade one made, as a check that skips a fill asks
    // for a later one.
    assert_eq!(unrecorded(&found, 1).unwrap(), None);
    assert_eq!(unrecorded(&found, 3).unwrap(), None);
    // What making one raised that the check reports, its words, read
    // where the check asks for it, empty or not; of a path holding a
    // colon too.
    let dir = std::env::var("TEST_TMPDIR").unwrap_or_else(|_| "/tmp".to_string());
    let path = PathBuf::from(dir).join("unrecorded:words");
    std::fs::write(&path, b"").unwrap();
    words.push(OsString::from(format!(
        "--unrecorded-error=5:{}",
        path.display()
    )));
    let found = arguments("tool", &words, HOT_CARRIERS).unwrap();
    assert_eq!(found.unrecorded_error, vec![(5, path.clone())]);
    assert_eq!(unrecorded(&found, 5).unwrap(), Some(String::new()));
    // Its words without its fill named unmade, or without a fill: refused.
    words.retain(|w| w != "--unrecorded=5");
    assert_eq!(
        why(arguments("tool", &words, HOT_CARRIERS)),
        "--unrecorded-error=5:... needs --unrecorded=5"
    );
    words.pop();
    words.push(OsString::from("--unrecorded-error=x"));
    assert_eq!(
        why(arguments("tool", &words, HOT_CARRIERS)),
        "--unrecorded-error=\"x\" isn\'t <fill>:<path>"
    );
    words.pop();
    words.push(OsString::from("--unrecorded=two"));
    assert_eq!(
        why(arguments("tool", &words, HOT_CARRIERS)),
        "--unrecorded=\"two\" isn\'t a fill\'s number"
    );
    assert_eq!(unrecorded_line(4), "unrecorded fill 4");
}

/// A descriptor that isn't there: the FileNotFoundError that pool.py's
/// `pdk_lib.load` raised of the PDK's runfile, in its words, as the
/// Python's programs failed where the PDK wasn't a dependency.
#[test]
fn a_missing_descriptor_in_the_python_s_words() {
    let given = Arguments {
        pdk: "gf180mcuD".to_string(),
        descriptor: PathBuf::from("/nonexistent/gf180mcuD.binpb"),
        ..Default::default()
    };
    let refused = descriptor(&given).unwrap_err();
    assert_eq!(
        failed(&refused),
        "FileNotFoundError: descriptor of 'gf180mcuD' is not in the runfiles; is the PDK a dependency?"
    );
}

#[test]
fn file_errors_use_rust_wording_and_open_paths_as_given() {
    use std::ffi::OsStr;
    let base = std::env::var("TEST_TMPDIR").unwrap_or_else(|_| "/tmp".to_string());
    let dir = PathBuf::from(&base).join(format!("pool_file_paths_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dir_text = dir.display();
    let unnormalized = format!("{dir_text}//./no_such_file.binpb");
    assert_eq!(
        read(Path::new(&unnormalized)).unwrap_err(),
        Raised::new(
            Class::Os("FileNotFoundError"),
            format!("{unnormalized}: No such file or directory (os error 2)")
        )
    );
    let missing = dir.join(OsStr::from_bytes(b"missing-\xff.binpb"));
    assert_eq!(
        read(&missing).unwrap_err(),
        Raised::new(
            Class::Os("FileNotFoundError"),
            format!("{dir_text}/missing-\u{fffd}.binpb: No such file or directory (os error 2)")
        )
    );
    #[cfg(not(target_os = "macos"))]
    {
        // Distinct fixtures at the raw non-UTF-8 path and its U+FFFD lossy twin
        // prove `read` and `write` open paths by raw OsStr rather than lossy text.
        let raw = dir.join(OsStr::from_bytes(b"bad-\xff.binpb"));
        let lossy = dir.join("bad-\u{fffd}.binpb");
        std::fs::write(&raw, b"raw bytes").unwrap();
        std::fs::write(&lossy, b"lossy bytes").unwrap();
        assert_eq!(read(&raw), Ok(b"raw bytes".to_vec()));
        assert_eq!(read(&lossy), Ok(b"lossy bytes".to_vec()));
        write(&raw, b"updated raw").unwrap();
        assert_eq!(std::fs::read(&raw).unwrap(), b"updated raw");
        assert_eq!(std::fs::read(&lossy).unwrap(), b"lossy bytes");
    }

    assert_eq!(
        write(&dir, b"").unwrap_err(),
        Raised::new(
            Class::Os("IsADirectoryError"),
            format!("{dir_text}: Is a directory (os error 21)")
        )
    );
    let _ = std::fs::remove_dir_all(&dir);
}
