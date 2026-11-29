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
};

const DIODE_BIAS: Takes = Takes {
    answers: true,
    signoff: true,
    cells: false,
    channels: false,
    records: false,
    limits: false,
};

fn argv(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

#[test]
fn the_report_command() {
    let found = arguments(
        &argv(&[
            "report",
            "--block=//b:b",
            "--circuit",
            "c.binpb",
            "--pdk=gf180mcuD",
            "--descriptor=d.binpb",
            "--readings=r.binpb",
            "--pool-answers=p.binpb",
            "--answers=a.binpb",
            "--report=out.binpb",
        ]),
        VOLTAGES,
    )
    .unwrap();
    assert_eq!(found.circuit, PathBuf::from("c.binpb"));
    assert_eq!(found.descriptor, PathBuf::from("d.binpb"));
    assert_eq!(found.signoff, None);
    assert!(!found.deferred);
    let with = |part: &str| {
        let mut words = vec![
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
        words.push(part);
        arguments(&argv(&words), VOLTAGES)
    };
    assert!(with("--pool-part=deferred").unwrap().deferred);
    assert!(!with("--pool-part=given").unwrap().deferred);
    // The part read in process, apart, never beside a deferred one.
    assert_eq!(with("--pool=q").unwrap().pool, Some(PathBuf::from("q")));
    assert_eq!(with("--pool-part=given").unwrap().pool, None);
    let mut both = vec![
        "report",
        "--block=//b:b",
        "--circuit=c",
        "--pdk=p",
        "--descriptor=d",
        "--readings=r",
        "--pool-answers=p",
        "--answers=a",
        "--report=o",
        "--pool-part=deferred",
    ];
    both.push("--pool=q");
    assert_eq!(
        arguments(&argv(&both), VOLTAGES).unwrap_err().0,
        "argument --pool: not allowed with argument --pool-part=deferred"
    );
    assert_eq!(
        with("--pool-part=later").unwrap_err().0,
        "argument --pool-part: invalid choice: 'later' (choose from 'given', 'deferred')"
    );
    assert_eq!(
        arguments(&argv(&["report", "--block=//b:b"]), VOLTAGES)
            .unwrap_err()
            .0,
        "the following arguments are required: --circuit, --pdk, --descriptor, --readings, \
         --pool-answers, --answers, --report"
    );
    assert_eq!(
        arguments(&argv(&["measure"]), VOLTAGES).unwrap_err().0,
        "no command 'measure'; the command is report"
    );
    assert_eq!(
        arguments(&argv(&["report", "--cells=x"]), VOLTAGES)
            .unwrap_err()
            .0,
        "unrecognized argument: --cells"
    );
}

#[test]
fn the_diode_bias_requires_its_sign_off_file_and_a_path_is_any_bytes() {
    use std::os::unix::ffi::OsStringExt;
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
    assert_eq!(
        arguments(&words, DIODE_BIAS).unwrap_err().0,
        "the following arguments are required: --signoff"
    );
    // Not the voltage check's, which reads no sign-off file.
    words.push(OsString::from("--signoff=s"));
    assert_eq!(
        arguments(&words, VOLTAGES).unwrap_err().0,
        "unrecognized argument: --signoff"
    );
    assert_eq!(
        arguments(&words, DIODE_BIAS).unwrap().signoff,
        Some(PathBuf::from("s"))
    );
    words.push(OsString::from_vec(b"--readings=r\xff".to_vec()));
    let found = arguments(&words, DIODE_BIAS).unwrap();
    assert_eq!(found.readings.as_os_str().as_bytes(), b"r\xff");
    words.push(OsString::from_vec(b"--pdk=p\xff".to_vec()));
    assert_eq!(
        arguments(&words, DIODE_BIAS).unwrap_err().0,
        "argument --pdk: not UTF-8"
    );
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
    // Unicode's decimal digits, which Python's `\d` and `float` read: the
    // Arabic-Indic 2.5 °C, which the column covers.
    assert_eq!(
        uncovered(
            "no source covers mock at \u{662}.\u{665} °C",
            &declining(&[100.0])
        )
        .unwrap(),
        "no source covers mock at \u{662}.\u{665} °C; the target declines \
         estimated_electromigration_at_150c, Ledare's estimate of the limits above the PDK's \
         hottest, which would cover it"
    );
    // A superscript two, a digit but no decimal one, which `\d` doesn't
    // match; and a PDK's name of a separator that `str.isspace` counts a
    // space, which `\S` doesn't, so that neither says anything.
    // And digits of several bytes followed by what isn't " °C", which the
    // regex backs off from a character at a time to no match, cutting no
    // digit.
    for error in [
        "no source covers mock at \u{b2} °C",
        "no source covers mo\u{1c}ck at 140 °C",
        "no source covers mock at \u{662}.\u{665}x °C",
        "no source covers mock at \u{662}\u{665}",
    ] {
        assert_eq!(uncovered(error, &declining(&[150.0])).unwrap(), error);
    }
    // A temperature that Python's float refuses, as its uncovered raised.
    assert_eq!(
        uncovered("no source covers x at 1.2.3 °C", &declining(&[0.0])).unwrap_err(),
        Raised::new(
            Class::ValueError,
            "could not convert string to float: '1.2.3'"
        )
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
    const HOT_CARRIERS: Takes = Takes {
        answers: true,
        signoff: false,
        cells: false,
        channels: true,
        records: true,
        limits: false,
    };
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
    let found = arguments(&words, HOT_CARRIERS).unwrap();
    assert_eq!(channels(&found).unwrap(), Part::InFile);
    // Not a check's that reads no channels of its own.
    words.push(OsString::from("--channels=c"));
    assert_eq!(
        arguments(&words, VOLTAGES).unwrap_err().0,
        "unrecognized argument: --channels"
    );
    let found = arguments(&words, HOT_CARRIERS).unwrap();
    assert_eq!(channels(&found).unwrap(), Part::Given(PathBuf::from("c")));
    words.push(OsString::from("--channels-part=deferred"));
    assert_eq!(
        arguments(&words, HOT_CARRIERS).unwrap_err().0,
        "argument --channels: not allowed with argument --channels-part=deferred"
    );
    words.pop();
    words.push(OsString::from("--channels-part=later"));
    assert_eq!(
        arguments(&words, HOT_CARRIERS).unwrap_err().0,
        "argument --channels-part: invalid choice: 'later' (choose from 'given', 'deferred')"
    );
    // The words of what reading them raised, read where the check reads
    // them: a file that isn't there, its OSError then.
    words.pop();
    words.push(OsString::from("--channels-error=/nonexistent/words"));
    let found = arguments(&words, HOT_CARRIERS).unwrap();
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
    const HOT_CARRIERS: Takes = Takes {
        answers: true,
        signoff: false,
        cells: false,
        channels: true,
        records: true,
        limits: false,
    };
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
    let found = arguments(&words, VOLTAGES).unwrap();
    assert!(!found.in_process);
    words.push(OsString::from("--in-process"));
    let found = arguments(&words, VOLTAGES).unwrap();
    assert!(found.in_process);
    // The records made, all of them, or all but those named.
    let found = arguments(&words, HOT_CARRIERS).unwrap();
    assert_eq!(unrecorded(&found, 7).unwrap(), None);
    words.push(OsString::from("--unrecorded=2"));
    assert_eq!(
        arguments(&words, VOLTAGES).unwrap_err().0,
        "unrecognized argument: --unrecorded"
    );
    words.push(OsString::from("--unrecorded=5"));
    let found = arguments(&words, HOT_CARRIERS).unwrap();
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
    let found = arguments(&words, HOT_CARRIERS).unwrap();
    assert_eq!(found.unrecorded_error, vec![(5, path.clone())]);
    assert_eq!(unrecorded(&found, 5).unwrap(), Some(String::new()));
    // Its words without its fill named unmade, or without a fill: refused.
    words.retain(|w| w != "--unrecorded=5");
    assert_eq!(
        arguments(&words, HOT_CARRIERS).unwrap_err().0,
        "argument --unrecorded-error: not allowed without argument --unrecorded=5"
    );
    words.pop();
    words.push(OsString::from("--unrecorded-error=x"));
    assert_eq!(
        arguments(&words, HOT_CARRIERS).unwrap_err().0,
        "argument --unrecorded-error: not <fill>:<path>: x"
    );
    words.pop();
    words.push(OsString::from("--unrecorded=two"));
    assert_eq!(
        arguments(&words, HOT_CARRIERS).unwrap_err().0,
        "argument --unrecorded: invalid int value: 'two'"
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
        "FileNotFoundError: _main/ledare/pdk/gf180mcuD.binpb is not in the runfiles; is the PDK a \
         dependency?"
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
    assert_eq!(
        write(&dir, b"").unwrap_err(),
        Raised::new(
            Class::Os("IsADirectoryError"),
            format!("{dir_text}: Is a directory (os error 21)")
        )
    );
    let _ = std::fs::remove_dir_all(&dir);
}
