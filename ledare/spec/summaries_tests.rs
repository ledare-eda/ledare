// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A report's summaries and the check of a label's units, as reports.py
//! made them: the cases that reports_test checks through `summarize`, and
//! the orders and words that it doesn't reach.

use measurement_rust_proto::ledare::Condition;

use super::*;

fn measured(test: &str, label: &str, relative: f64, passed: bool) -> Measurement {
    Measurement {
        test: test.to_owned(),
        label: label.to_owned(),
        value: relative,
        relative_margin: relative,
        passed,
        ..Default::default()
    }
}

fn in_unit(label: &str, unit: &str, quantity: bool) -> Measurement {
    Measurement {
        test: "t".to_owned(),
        label: label.to_owned(),
        unit: unit.to_owned(),
        quantity,
        passed: true,
        ..Default::default()
    }
}

fn labels(report: &SpecReport) -> Vec<(&str, &str)> {
    report
        .expectations
        .iter()
        .map(|s| (s.test.as_str(), s.label.as_str()))
        .collect()
}

#[test]
fn groups_are_in_the_order_that_first_names_them() {
    let groups = grouped([("b", 1), ("a", 2), ("b", 3)]);
    assert_eq!(groups, vec![("b", vec![1, 3]), ("a", vec![2])]);
    let measurements = [
        measured("t", "y", 1.0, true),
        measured("t", "x", 2.0, true),
        measured("t", "y", 3.0, true),
    ];
    let by = by_label(&measurements);
    let keys: Vec<Key> = by.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys, [("t", "y"), ("t", "x")]);
    assert_eq!(
        by[0].1.iter().map(|m| m.value).collect::<Vec<_>>(),
        [1.0, 3.0]
    );
}

#[test]
fn a_summary_counts_and_holds_the_worst() {
    let measurements = [
        measured("t", "x", 0.5, true),
        measured("t", "x", -0.25, false),
        measured("t", "x", 0.1, true),
    ];
    let all: Vec<&Measurement> = measurements.iter().collect();
    let made = summary("t", "x", &all).unwrap();
    assert_eq!((made.test.as_str(), made.label.as_str()), ("t", "x"));
    assert!(!made.passed);
    assert_eq!((made.evaluations, made.failures), (3, 1));
    assert_eq!(*made.worst, measurements[1]);
    // Of measurements that all pass.
    let made = summary("t", "x", &[&measurements[0], &measurements[2]]).unwrap();
    assert!(made.passed);
    assert_eq!(made.failures, 0);
    assert_eq!(made.worst.value, 0.1);
    // Of none, as Python's `min` refuses it.
    assert_eq!(
        summary("t", "x", &[]).unwrap_err().to_string(),
        "min() iterable argument is empty"
    );
}

#[test]
fn a_summarys_worst_is_set_though_it_is_empty() {
    // As Python's message, made with `worst=`, sets it whatever it holds.
    let empty = Measurement::default();
    assert!(summary("", "", &[&empty]).unwrap().worst.is_set());
}

#[test]
fn a_count_out_of_an_int32s_range_is_refused_in_protobufs_words() {
    assert_eq!(int32(i64::from(i32::MAX)), Ok(i32::MAX));
    assert_eq!(
        int32(1 << 31).unwrap_err().to_string(),
        "Value out of range: 2147483648"
    );
}

#[test]
fn a_label_in_two_units_or_of_quantities_and_numbers_is_a_problem() {
    let measurements = [
        in_unit("x", "", false),
        in_unit("x", "no unit", false),
        in_unit("y", "V", false),
        in_unit("y", "V", true),
        in_unit("z", "mV", true),
        in_unit("w", "V", true),
        in_unit("w", "mV", true),
        in_unit("w", "", true),
        in_unit("w", "V", true),
    ];
    assert_eq!(
        unit_problems(&measurements),
        [
            (
                ("t", "x"),
                "t/x is recorded in no unit and in no unit: a label's measurements are in \
                 one unit at every condition, its limit's"
                    .to_owned()
            ),
            (
                ("t", "y"),
                "t/y is recorded as a quantity at some conditions and as a number at \
                 others: a label's measurements are all quantities or none"
                    .to_owned()
            ),
            (
                ("t", "w"),
                "t/w is recorded in no unit, V and in mV: a label's measurements are in \
                 one unit at every condition, its limit's"
                    .to_owned()
            ),
        ]
    );
}

#[test]
fn a_refused_label_is_its_tests_error_once_in_the_order_of_labels() {
    let mut report = SpecReport {
        measurements: vec![
            in_unit("y", "V", true),
            in_unit("y", "mV", true),
            in_unit("x", "V", true),
            in_unit("x", "A", true),
            in_unit("ok", "V", true),
        ],
        ..Default::default()
    };
    summarize(&mut report).unwrap();
    assert_eq!(labels(&report), [("t", "ok")]);
    let errors: Vec<&str> = report.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(
        errors,
        [
            "t/x is recorded in A and in V: a label's measurements are in one unit at \
             every condition, its limit's",
            "t/y is recorded in V and in mV: a label's measurements are in one unit at \
             every condition, its limit's",
        ]
    );
    assert!(
        report
            .errors
            .iter()
            .all(|e| e.test == "t" && e.condition.is_unset())
    );
    // Once, though summarized again, as a merged report is.
    let refused = refuse_mixed_units(&mut report);
    assert_eq!(report.errors.len(), 2);
    let mut refused: Vec<(String, String)> = refused.into_iter().collect();
    refused.sort();
    assert_eq!(
        refused,
        [
            ("t".to_owned(), "x".to_owned()),
            ("t".to_owned(), "y".to_owned())
        ]
    );
    // An error of the same words at a condition is another: a test's own.
    report.errors.retain(|e| !e.message.starts_with("t/x"));
    report.errors.push(TestError {
        test: "t".to_owned(),
        message: "t/x is recorded in V and in A: a label's measurements are in one unit \
                  at every condition, its limit's"
            .to_owned(),
        condition: MessageField::some(Condition {
            corner: "ss".to_owned(),
            ..Default::default()
        }),
        ..Default::default()
    });
    refuse_mixed_units(&mut report);
    assert_eq!(report.errors.len(), 3);
    assert!(report.errors[2].condition.is_unset());
}

#[test]
fn a_report_without_problems_is_left_as_it_is() {
    let mut report = SpecReport {
        measurements: vec![in_unit("x", "V", true)],
        expectations: vec![ExpectationSummary {
            test: "stale".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let before = report.clone();
    assert!(refuse_mixed_units(&mut report).is_empty());
    assert_eq!(report, before);
}

#[test]
fn summaries_are_sorted_by_test_then_label_by_code_point() {
    let mut report = SpecReport {
        measurements: vec![
            measured("test_b", "a", 1.0, true),
            measured("test_a", "z", 1.0, true),
            measured("test_a", "é", 1.0, true),
            measured("test_a", "Z", 1.0, true),
            measured("test_a", "\u{10000}", 1.0, true),
            measured("test_a", "\u{ff61}", 1.0, true),
            measured("test_a", "z", -1.0, false),
        ],
        // Replaced, whatever they were.
        expectations: vec![ExpectationSummary::default()],
        ..Default::default()
    };
    summarize(&mut report).unwrap();
    assert_eq!(
        labels(&report),
        [
            ("test_a", "Z"),
            ("test_a", "z"),
            ("test_a", "é"),
            ("test_a", "\u{ff61}"),
            ("test_a", "\u{10000}"),
            ("test_b", "a"),
        ]
    );
    let z = &report.expectations[1];
    assert_eq!((z.evaluations, z.failures, z.passed), (2, 1, false));
    assert!(report.errors.is_empty());
}

#[test]
fn a_report_of_no_measurements_has_no_summaries() {
    let mut report = SpecReport::default();
    summarize(&mut report).unwrap();
    assert_eq!(report, SpecReport::default());
}

#[test]
fn a_label_of_conditions_and_of_groups_is_refused_before_it_is_summarized() {
    // An each(...) over keys that only the run knows, whose key names a
    // spread over conditions' label: two conditions' measurements and a
    // group's under `span`, which no reader could count as one kind.
    let grouped = || {
        let mut m = in_unit("span", "K", true);
        m.group = MessageField::some(measurement_rust_proto::ledare::Group {
            kept: vec!["corner".to_owned()],
            conditions: vec![0, 1],
            ..Default::default()
        });
        m
    };
    let mut report = SpecReport {
        measurements: vec![
            in_unit("span", "K", true),
            in_unit("span", "K", true),
            grouped(),
            grouped(),
            in_unit("ok", "V", true),
        ],
        ..Default::default()
    };
    summarize(&mut report).unwrap();
    assert_eq!(labels(&report), [("t", "ok")]);
    let errors: Vec<&str> = report.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(
        errors,
        [
            "t/span is recorded at the test's conditions and at groups of them, of a \
          reduction over conditions: a label's measurements are of one kind, so give each \
          kind a label of its own, as of an each(...) whose key names another \
          expectation's label"
        ]
    );
    // Its error names the label, whose line alone it is of; a label of two
    // units names none, as before.
    let labelled: Vec<&str> = report.errors.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labelled, ["span"]);
    // Groups alone, or conditions alone, keep their summary.
    let mut alone = SpecReport {
        measurements: vec![grouped(), grouped()],
        ..Default::default()
    };
    summarize(&mut alone).unwrap();
    assert_eq!(labels(&alone), [("t", "span")]);
    assert!(alone.errors.is_empty());
}

#[test]
fn a_refusal_names_its_label_and_its_one_expectation_held_at_groups() {
    // Two grouped bounds of one label in two units: refused, of the label
    // alone; of one expectation's groups alone, that expectation too.
    let grouped = |unit: &str, expectation: i32| {
        let mut m = in_unit("span", unit, true);
        m.group = MessageField::some(measurement_rust_proto::ledare::Group {
            kept: vec!["corner".to_owned()],
            conditions: vec![0, 1],
            expectation,
            ..Default::default()
        });
        m
    };
    let owned = |measurements: Vec<Measurement>| {
        let mut report = SpecReport {
            measurements,
            ..Default::default()
        };
        summarize(&mut report).unwrap();
        report
            .errors
            .iter()
            .map(|e| (e.label.clone(), e.expectation))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        owned(vec![grouped("uA", 2), grouped("mA", 3)]),
        [("span".to_owned(), None)]
    );
    assert_eq!(
        owned(vec![grouped("uA", 2), grouped("mA", 2)]),
        [("span".to_owned(), Some(2))]
    );
    assert_eq!(
        owned(vec![
            in_unit("span", "uA", true),
            in_unit("span", "mA", true)
        ]),
        [("span".to_owned(), None)]
    );
}

/// A measurement of `label` in `unit`, whose limit the checker typed in
/// `typed`.
fn typed(label: &str, unit: &str, typed: &str) -> Measurement {
    Measurement {
        typed_unit: typed.to_owned(),
        ..in_unit(label, unit, true)
    }
}

#[test]
fn a_label_held_to_limits_typed_in_two_units_is_refused() {
    // Typed in two units, however their values are recorded, as of a key
    // of each(...) that names another expectation's label.
    let mut report = SpecReport {
        measurements: vec![
            typed("v", "V", "V"),
            typed("v", "V", "mV"),
            typed("w", "mV", "V"),
            typed("w", "mV", "V"),
            // One that records no typed unit is compared by its unit alone.
            typed("x", "V", "V"),
            typed("x", "V", ""),
        ],
        ..Default::default()
    };
    summarize(&mut report).unwrap();
    assert_eq!(labels(&report), [("t", "w"), ("t", "x")]);
    let errors: Vec<&str> = report.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(
        errors,
        [
            "t/v is held to limits that the checker types in V and in mV: a label is recorded in \
          one unit, so expectations that share it state their limits in one"
        ]
    );
}

#[test]
fn a_label_typed_in_one_unit_is_recorded_in_it_where_its_records_differ() {
    use measurement_rust_proto::ledare::{Every, EveryMember, Sampled};
    // At most 1 V and at most 500 mV, typed in mV: both recorded in mV, the
    // margin converted as the difference that it is, the verdict and the
    // relative margin as the expectation evaluated them.
    let mut volts = typed("v", "V", "mV");
    volts.value = 0.25;
    volts.limit = MessageField::some(expectations::limits::at_most(1.0));
    volts.margin = 0.75;
    volts.relative_margin = 0.75;
    volts.sampled = MessageField::some(Sampled {
        estimate: 0.2,
        ..Default::default()
    });
    volts.every = MessageField::some(Every {
        members: vec![EveryMember {
            key: "a".to_owned(),
            value: 0.25,
            estimate: Some(0.2),
            ..Default::default()
        }],
        ..Default::default()
    });
    let mut millivolts = typed("v", "mV", "mV");
    millivolts.value = 250.0;
    millivolts.limit = MessageField::some(expectations::limits::at_most(500.0));
    millivolts.margin = 250.0;
    millivolts.relative_margin = 0.5;
    // A label whose records take one unit keeps it, though typed in another.
    let kept = typed("w", "mV", "V");
    let mut report = SpecReport {
        measurements: vec![volts, millivolts, kept],
        ..Default::default()
    };
    summarize(&mut report).unwrap();
    assert_eq!(report.errors, Vec::new());
    let converted = &report.measurements[0];
    assert_eq!((converted.unit.as_str(), converted.value), ("mV", 250.0));
    assert_eq!(
        converted.limit.as_option(),
        Some(&expectations::limits::at_most(1000.0))
    );
    assert_eq!((converted.margin, converted.passed), (750.0, true));
    assert_eq!(converted.relative_margin, 0.75);
    assert_eq!(converted.sampled.estimate, 200.0);
    let member = &converted.every.members[0];
    assert_eq!((member.value, member.estimate), (250.0, Some(200.0)));
    assert_eq!(report.measurements[2].unit, "mV");
    assert_eq!(labels(&report), [("t", "v"), ("t", "w")]);
    // Units of two kinds aren't converted, and the label is refused.
    let mut report = SpecReport {
        measurements: vec![typed("g", "V/V", "V/V"), typed("g", "dB", "V/V")],
        ..Default::default()
    };
    summarize(&mut report).unwrap();
    assert_eq!(
        report.errors[0].message,
        "t/g is recorded in V/V and in dB: a label's measurements are in one unit at every \
         condition, its limit's"
    );
}

#[test]
fn a_conversion_keeps_each_records_verdict() {
    // A band from about 1e-322 mV, which 0 fails, beside a passing record in
    // V, typed in V: converted into V, the band's lower edge rounds to 0,
    // which 0 meets, but the record keeps the failure that its expectation
    // evaluated, and the label's counts and worst are its records'.
    let mut failing = typed("v", "mV", "V");
    failing.value = 0.0;
    failing.limit = MessageField::some(expectations::limits::between(1e-322, 1e-278).unwrap());
    failing.margin = -1e-322;
    failing.relative_margin = -1e-322 / 1e-278;
    failing.passed = false;
    let mut passing = typed("v", "V", "V");
    passing.value = 1.0;
    passing.limit = MessageField::some(expectations::limits::at_most(2.0));
    passing.margin = 1.0;
    passing.relative_margin = 0.5;
    let mut report = SpecReport {
        measurements: vec![failing, passing],
        ..Default::default()
    };
    summarize(&mut report).unwrap();
    let converted = &report.measurements[0];
    assert_eq!(converted.unit, "V");
    assert!(!converted.passed);
    assert!(converted.margin <= 0.0 && converted.margin.is_sign_negative());
    let summary = &report.expectations[0];
    assert_eq!(
        (summary.passed, summary.evaluations, summary.failures),
        (false, 2, 1)
    );
    assert!(!summary.worst.passed);
}
