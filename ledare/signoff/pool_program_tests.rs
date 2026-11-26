//! The programs' command line, the limits of the pool's answers and what a
//! check's error says of a declined column, as pool.py and limits.py said
//! them.

use super::*;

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
        false,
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
        arguments(&argv(&words), false)
    };
    assert!(with("--pool-part=deferred").unwrap().deferred);
    assert!(!with("--pool-part=given").unwrap().deferred);
    assert_eq!(
        with("--pool-part=later").unwrap_err().0,
        "argument --pool-part: invalid choice: 'later' (choose from 'given', 'deferred')"
    );
    assert_eq!(
        arguments(&argv(&["report", "--block=//b:b"]), false)
            .unwrap_err()
            .0,
        "the following arguments are required: --circuit, --pdk, --descriptor, --readings, \
         --pool-answers, --answers, --report"
    );
    assert_eq!(
        arguments(&argv(&["measure"]), false).unwrap_err().0,
        "no command 'measure'; the command is report"
    );
    assert_eq!(
        arguments(&argv(&["report", "--cells=x"]), false)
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
        arguments(&words, true).unwrap_err().0,
        "the following arguments are required: --signoff"
    );
    // Not the voltage check's, which reads no sign-off file.
    words.push(OsString::from("--signoff=s"));
    assert_eq!(
        arguments(&words, false).unwrap_err().0,
        "unrecognized argument: --signoff"
    );
    assert_eq!(
        arguments(&words, true).unwrap().signoff,
        Some(PathBuf::from("s"))
    );
    words.push(OsString::from_vec(b"--readings=r\xff".to_vec()));
    let found = arguments(&words, true).unwrap();
    assert_eq!(found.readings.as_os_str().as_bytes(), b"r\xff");
    words.push(OsString::from_vec(b"--pdk=p\xff".to_vec()));
    assert_eq!(
        arguments(&words, true).unwrap_err().0,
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
