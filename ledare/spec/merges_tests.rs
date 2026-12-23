// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A check's shards merged, as reading.py's `merge` and reports.py's
//! `combined` made them: the cases that spec_test.py checked through
//! `reading.merge`, and the orders, fields and words that it doesn't
//! reach.

use lvs_report_rust_proto::ledare::LvsReport;
use measurement_rust_proto::ledare::{
    CollectionReduction, Condition, Every, EveryMember, ReductionKind, Sampled,
};
use spec_report_rust_proto::ledare::spec_report::Netlist;
use spec_report_rust_proto::ledare::{ChildForm, TestError, child_form};

use reports::summaries::summarize;

use super::*;

/// A measurement of a gain at `corner`, with its margin and its relative
/// margin, or none, marked.
fn gain(corner: &str, margin: f64, relative: Option<f64>) -> Measurement {
    Measurement {
        test: "test_gain".to_owned(),
        label: "gain".to_owned(),
        condition: MessageField::some(Condition {
            corner: corner.to_owned(),
            ..Default::default()
        }),
        unit: "dB".to_owned(),
        value: 40.0 + margin,
        margin,
        relative_margin: relative.unwrap_or(0.0),
        no_relative_margin: relative.is_none(),
        passed: margin >= 0.0,
        quantity: true,
        ..Default::default()
    }
}

/// A shard's report of `measurements`, summarized.
fn shard(measurements: Vec<Measurement>) -> SpecReport {
    let mut report = SpecReport {
        block: "b".to_owned(),
        pdk: "sky130A".to_owned(),
        measurements,
        ..Default::default()
    };
    summarize(&mut report).unwrap();
    report
}

/// A shard's report of its summaries alone, as a table's fixture's.
fn alone(measurements: Vec<Measurement>) -> SpecReport {
    let mut report = shard(measurements);
    report.measurements.clear();
    report
}

fn corner(measurement: &Measurement) -> &str {
    &measurement.condition.corner
}

fn merged_one(reports: &[SpecReport]) -> SpecReport {
    let mut merged = merge(reports).unwrap();
    assert_eq!(merged.len(), 1);
    merged.remove(0)
}

#[test]
fn a_merge_summarizes_all_its_shards_measurements() {
    // By margin together, though one shard's alone rank by relative margin.
    let legacy = shard(vec![
        gain("ss", 10.0, Some(0.1)),
        gain("tt", 1.0, Some(0.5)),
    ]);
    assert_eq!(legacy.expectations[0].worst.margin, 10.0);
    let quantity = shard(vec![gain("ff", 3.0, None)]);
    for shards in [
        [legacy.clone(), quantity.clone()],
        [quantity.clone(), legacy.clone()],
    ] {
        let merged = merged_one(&shards);
        let mut all = SpecReport {
            measurements: merged.measurements.clone(),
            ..Default::default()
        };
        summarize(&mut all).unwrap();
        assert_eq!(merged.expectations, all.expectations);
        assert_eq!(merged.expectations[0].worst.margin, 1.0);
    }
}

#[test]
fn a_merge_keeps_its_shards_fields_in_their_order() {
    let mut first = shard(vec![gain("ss", 1.0, None)]);
    first.module = "m".to_owned();
    first.resting = vec!["first's".to_owned()];
    first.errors.push(TestError {
        test: "test_a".to_owned(),
        message: "first".to_owned(),
        ..Default::default()
    });
    let mut second = shard(vec![gain("tt", 2.0, None), gain("ff", 3.0, None)]);
    second.module = "m".to_owned();
    // A later shard's other fields are its first's.
    second.resting = vec!["second's".to_owned()];
    second.errors.push(TestError {
        test: "test_b".to_owned(),
        message: "second".to_owned(),
        ..Default::default()
    });
    let merged = merged_one(&[first.clone(), second]);
    let corners: Vec<&str> = merged.measurements.iter().map(corner).collect();
    assert_eq!(corners, ["ss", "tt", "ff"]);
    let errors: Vec<&str> = merged.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(errors, ["first", "second"]);
    assert_eq!(merged.resting, ["first's"]);
    assert_eq!(merged.module, "m");
    let summary = &merged.expectations[0];
    assert_eq!((summary.evaluations, corner(&summary.worst)), (3, "ss"));
}

#[test]
fn each_check_is_merged_apart_in_the_order_that_first_names_it() {
    let schematic = shard(vec![gain("ss", 1.0, None)]);
    let mut extracted = shard(vec![gain("tt", 2.0, None)]);
    extracted.netlist = Netlist::EXTRACTED.into();
    let mut other = shard(vec![gain("ff", 3.0, None)]);
    other.pdk = "gf180mcuD".to_owned();
    let merged = merge(&[extracted.clone(), schematic.clone(), other, schematic]).unwrap();
    let checks: Vec<(&str, i32, usize)> = merged
        .iter()
        .map(|r| (r.pdk.as_str(), r.netlist.to_i32(), r.measurements.len()))
        .collect();
    assert_eq!(
        checks,
        [("sky130A", 2, 1), ("sky130A", 0, 2), ("gf180mcuD", 0, 1)]
    );
}

#[test]
fn shards_of_different_lvs_reports_are_refused() {
    let mut first = shard(vec![gain("ss", 1.0, None)]);
    let mut second = shard(vec![gain("tt", 1.0, None)]);
    // An LVS report set but empty is one unset, as Python compares them.
    second.lvs = MessageField::some(LvsReport::default());
    assert_eq!(merge(&[first.clone(), second.clone()]).unwrap().len(), 1);
    first.lvs = MessageField::some(LvsReport {
        gds_sha256: "a".to_owned(),
        ..Default::default()
    });
    assert_eq!(
        merge(&[first, second]).unwrap_err().to_string(),
        "cannot combine shards with different LVS reports"
    );
}

#[test]
fn summaries_alone_merge_by_their_worsts_where_they_rank_alike() {
    for (a, b) in [
        (gain("ss", 3.0, None), gain("tt", 1.0, None)),
        (gain("tt", 1.0, None), gain("ss", 3.0, None)),
    ] {
        let merged = merged_one(&[alone(vec![a]), alone(vec![b])]);
        let summary = &merged.expectations[0];
        assert_eq!((summary.evaluations, corner(&summary.worst)), (2, "tt"));
    }
    let shards = [
        alone(vec![gain("aa", 3.0, None)]),
        alone(vec![gain("bb", 1.0, Some(0.5))]),
        alone(vec![gain("cc", 10.0, Some(0.1))]),
    ];
    for order in [
        [&shards[0], &shards[1], &shards[2]],
        [&shards[2], &shards[1], &shards[0]],
    ] {
        let reports: Vec<SpecReport> = order.into_iter().cloned().collect();
        assert_eq!(
            merge(&reports).unwrap_err().to_string(),
            "test_gain/gain: its shards' summaries can't be merged without their \
             measurements, as some rank them by relative margin and some by margin, whose \
             worst of all only the measurements give"
        );
    }
    let merged = merged_one(&shards[1..]);
    assert_eq!(corner(&merged.expectations[0].worst), "cc");
}

#[test]
fn a_shard_of_fewer_measurements_than_its_summary_counts_by_its_summary() {
    let passing = shard(vec![gain("ss", 1.0, Some(0.1))]);
    let failing = alone(vec![gain("ff", -2.0, Some(-0.2))]);
    for shards in [
        [passing.clone(), failing.clone()],
        [failing.clone(), passing.clone()],
    ] {
        let merged = merged_one(&shards);
        let summary = &merged.expectations[0];
        assert_eq!(
            (summary.passed, summary.evaluations, summary.failures),
            (false, 2, 1)
        );
        assert_eq!(corner(&summary.worst), "ff");
        // Merged again: its one measurement is fewer than its summary's two
        // evaluations, so the summary stands.
        let again = merged_one(std::slice::from_ref(&merged));
        let summary = &again.expectations[0];
        assert_eq!((summary.evaluations, summary.failures), (2, 1));
    }
}

#[test]
fn a_shards_last_summary_of_a_label_counts_where_it_has_several() {
    let mut report = alone(vec![gain("ss", 1.0, None)]);
    let mut later = report.expectations[0].clone();
    later.evaluations = 5;
    report.expectations.push(later);
    let summary = &merged_one(&[report]).expectations[0];
    assert_eq!(summary.evaluations, 5);
}

#[test]
fn labels_are_in_the_order_that_the_shards_first_name_them() {
    let mut a = gain("ss", 1.0, None);
    a.label = "a".to_owned();
    let mut b = gain("ss", 1.0, None);
    b.label = "b".to_owned();
    let mut c = gain("ss", 1.0, None);
    c.label = "c".to_owned();
    // Its summaries first, then its measurements of other labels.
    let mut first = alone(vec![b.clone()]);
    first.measurements = vec![c.clone(), b];
    let second = shard(vec![a]);
    let merged = merged_one(&[first, second]);
    let labels: Vec<&str> = merged
        .expectations
        .iter()
        .map(|s| s.label.as_str())
        .collect();
    assert_eq!(labels, ["b", "c", "a"]);
}

#[test]
fn a_label_in_two_units_is_its_error_once_through_merges() {
    let mut volts = gain("ss", 1.0, None);
    volts.unit = "V".to_owned();
    let millivolts = gain("ff", 1.0, None);
    let shards = [shard(vec![volts]), shard(vec![millivolts])];
    assert!(shards.iter().all(|s| s.expectations.len() == 1));
    let merged = merged_one(&shards);
    assert!(merged.expectations.is_empty());
    let errors: Vec<(&str, &str)> = merged
        .errors
        .iter()
        .map(|e| (e.test.as_str(), e.message.as_str()))
        .collect();
    assert_eq!(
        errors,
        [(
            "test_gain",
            "test_gain/gain is recorded in V and in dB: a label's measurements are in one \
             unit at every condition, its limit's"
        )]
    );
    let mut again = merged_one(&[merged]);
    summarize(&mut again).unwrap();
    assert_eq!(again.errors.len(), 1);
}

#[test]
fn shards_that_record_a_label_in_two_units_of_its_typed_kind_merge_as_a_whole_run() {
    // One shard records the gain's label in V/V, the other in mV/V, both
    // typed in V/V: each passes alone, and their merge records both in V/V,
    // as a whole run's summary does, its summary made of them.
    let in_unit = |corner: &str, unit: &str, value: f64, bound: f64| Measurement {
        unit: unit.to_owned(),
        typed_unit: "V/V".to_owned(),
        value,
        limit: MessageField::some(expectations::limits::at_least(bound)),
        no_relative_margin: false,
        ..gain(corner, value - bound, Some((value - bound) / bound))
    };
    let shards = [
        shard(vec![in_unit("ss", "V/V", 30.0, 20.0)]),
        shard(vec![in_unit("ff", "mV/V", 25000.0, 20000.0)]),
    ];
    assert!(shards.iter().all(|s| s.errors.is_empty()));
    let merged = merged_one(&shards);
    assert_eq!(merged.errors, Vec::new());
    let units: Vec<(&str, f64)> = merged
        .measurements
        .iter()
        .map(|m| (m.unit.as_str(), m.value))
        .collect();
    assert_eq!(units, [("V/V", 30.0), ("V/V", 25.0)]);
    let mut whole = shard(vec![
        in_unit("ss", "V/V", 30.0, 20.0),
        in_unit("ff", "mV/V", 25000.0, 20000.0),
    ]);
    summarize(&mut whole).unwrap();
    assert_eq!(merged.measurements, whole.measurements);
    assert_eq!(merged.expectations, whole.expectations);
    assert_eq!(merged.expectations[0].worst.value, 25.0);
}

#[test]
fn a_merge_of_summaries_alone_keeps_each_worsts_verdict_through_a_conversion() {
    // Two shards of summaries alone, as tables' fixtures are: one's worst
    // fails a band from about 1e-322 mV, which in V rounds to 0, and the
    // other's passes in V, both typed in V. The merge converts the first's
    // worst into V, keeps its failure, and counts it.
    let failing = Measurement {
        unit: "mV".to_owned(),
        typed_unit: "V".to_owned(),
        value: 0.0,
        limit: MessageField::some(expectations::limits::between(1e-322, 1e-278).unwrap()),
        passed: false,
        ..gain("ss", -1e-322, Some(-1e-322 / 1e-278))
    };
    let passing = Measurement {
        unit: "V".to_owned(),
        typed_unit: "V".to_owned(),
        value: 1.0,
        limit: MessageField::some(expectations::limits::at_most(2.0)),
        ..gain("ff", 1.0, Some(0.5))
    };
    let merged = merged_one(&[alone(vec![failing]), alone(vec![passing])]);
    assert_eq!(merged.errors, Vec::new());
    let summary = &merged.expectations[0];
    assert_eq!(
        (summary.passed, summary.evaluations, summary.failures),
        (false, 2, 1)
    );
    assert_eq!(summary.worst.unit, "V");
    assert!(!summary.worst.passed);
}

#[test]
fn a_label_typed_in_two_units_by_its_shards_is_refused_as_a_whole_run_refuses_it() {
    // Each shard holds one of two expectations that share a label, each
    // typed in its own unit though recorded in one: each shard passes it,
    // and their merge refuses it, as a whole run's summary would.
    let typed = |corner: &str, unit: &str| Measurement {
        typed_unit: unit.to_owned(),
        ..gain(corner, 1.0, None)
    };
    let shards = [
        shard(vec![typed("ss", "dB")]),
        shard(vec![typed("ff", "V/V")]),
    ];
    assert!(shards.iter().all(|s| s.errors.is_empty()));
    let merged = merged_one(&shards);
    assert!(merged.expectations.is_empty());
    let errors: Vec<&str> = merged.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(
        errors,
        [
            "test_gain/gain is held to limits that the checker types in V/V and in dB: a label is \
          recorded in one unit, so expectations that share it state their limits in one"
        ]
    );
    let mut whole = shard(vec![typed("ss", "dB"), typed("ff", "V/V")]);
    summarize(&mut whole).unwrap();
    assert_eq!(whole.errors, merged.errors);
}

#[test]
fn summaries_alone_are_held_to_one_unit_as_their_measurements_would_be() {
    // Two shards of summaries alone, each passing, whose worsts are typed in
    // dBm and in dBW, and two whose worsts are recorded in dBm and in dBW
    // with no typed unit: the merge refuses each label before it combines
    // their counts or chooses a worst, as a whole run of the same records
    // refuses it.
    let level = |corner: &str, unit: &str, typed: &str| Measurement {
        unit: unit.to_owned(),
        typed_unit: typed.to_owned(),
        ..gain(corner, 1.0, None)
    };
    for (ss, ff, why) in [
        (
            level("ss", "dBm", "dBm"),
            level("ff", "dBW", "dBW"),
            "test_gain/gain is held to limits that the checker types in dBW and in dBm: a label \
             is recorded in one unit, so expectations that share it state their limits in one",
        ),
        (
            level("ss", "dBm", ""),
            level("ff", "dBW", ""),
            "test_gain/gain is recorded in dBW and in dBm: a label's measurements are in one \
             unit at every condition, its limit's",
        ),
    ] {
        let shards = [alone(vec![ss.clone()]), alone(vec![ff.clone()])];
        assert!(shards.iter().all(|s| s.expectations[0].passed));
        let merged = merged_one(&shards);
        assert!(merged.expectations.is_empty(), "{why}");
        let errors: Vec<&str> = merged.errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(errors, [why]);
        let mut whole = shard(vec![ss, ff]);
        summarize(&mut whole).unwrap();
        assert_eq!(whole.errors, merged.errors);
    }
}

#[test]
fn a_label_of_two_kinds_that_each_shard_refused_is_its_error_once_with_its_label() {
    // Each shard holds a gain at a condition and a group's under one label,
    // and refuses it; their merge says it once, of that label.
    let grouped = |corner: &str| {
        let mut m = gain(corner, 1.0, None);
        m.group = MessageField::some(measurement_rust_proto::ledare::Group {
            kept: vec!["corner".to_owned()],
            conditions: vec![0, 1],
            ..Default::default()
        });
        m
    };
    let shards = [
        shard(vec![gain("ss", 1.0, None), grouped("ss")]),
        shard(vec![gain("ff", 1.0, None), grouped("ff")]),
    ];
    assert!(
        shards
            .iter()
            .all(|s| s.errors.len() == 1 && s.expectations.is_empty())
    );
    let merged = merged_one(&shards);
    assert!(merged.expectations.is_empty());
    let errors: Vec<(&str, &str)> = merged
        .errors
        .iter()
        .map(|e| (e.test.as_str(), e.label.as_str()))
        .collect();
    assert_eq!(errors, [("test_gain", "gain")]);
    let mut again = merged_one(&[merged]);
    summarize(&mut again).unwrap();
    assert_eq!(again.errors.len(), 1);
}

#[test]
fn a_label_in_two_units_that_shards_refused_is_its_error_once_however_they_came() {
    // Three shards of one label, two of them each in two units, merged in
    // either order: one error, of the label, in the units' sorted order.
    let in_unit = |corner: &str, unit: &str| {
        let mut m = gain(corner, 1.0, None);
        m.unit = unit.to_owned();
        m
    };
    let shards = [
        shard(vec![in_unit("ss", "mA"), in_unit("tt", "uA")]),
        shard(vec![in_unit("ff", "uA"), in_unit("sf", "mA")]),
        shard(vec![in_unit("fs", "uA")]),
    ];
    let errors = |merged: &SpecReport| -> Vec<(String, String, String)> {
        merged
            .errors
            .iter()
            .map(|e| (e.test.clone(), e.label.clone(), e.message.clone()))
            .collect()
    };
    let forward = merged_one(&shards);
    let backward = merged_one(&[shards[2].clone(), shards[1].clone(), shards[0].clone()]);
    let expected = [(
        "test_gain".to_owned(),
        "gain".to_owned(),
        "test_gain/gain is recorded in mA and in uA: a label's measurements are in one \
         unit at every condition, its limit's"
            .to_owned(),
    )];
    assert_eq!(errors(&forward), expected);
    assert_eq!(errors(&backward), expected);
    assert!(forward.expectations.is_empty());
}

#[test]
fn no_shards_merge_to_no_reports() {
    assert!(merge(&[]).unwrap().is_empty());
    assert_eq!(
        combined("t", "x", &[]).unwrap_err().to_string(),
        "min() iterable argument is empty"
    );
}

#[test]
fn a_merge_keeps_every_members_and_reads_legacy_every_without_members() {
    let mut with_members = gain("ss", 1.0, None);
    with_members.every = MessageField::some(Every {
        key: "1".to_owned(),
        count: 2,
        members: vec![
            EveryMember {
                key: "0".to_owned(),
                value: 43.0,
                estimate: Some(42.0),
                ..Default::default()
            },
            EveryMember {
                key: "1".to_owned(),
                value: 41.0,
                estimate: Some(40.5),
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    // An older report whose `Every` has no `members` merges cleanly alongside.
    let mut legacy = gain("tt", 2.0, None);
    legacy.every = MessageField::some(Every {
        key: "0".to_owned(),
        count: 2,
        ..Default::default()
    });
    let merged = merged_one(&[
        shard(vec![with_members.clone()]),
        shard(vec![legacy.clone()]),
    ]);
    assert_eq!(merged.measurements.len(), 2);
    assert_eq!(merged.measurements[0].every, with_members.every);
    assert_eq!(merged.measurements[1].every, legacy.every);
    assert!(merged.measurements[1].every.members.is_empty());
    assert_eq!(merged.expectations[0].worst.every, with_members.every);
    // Summaries alone also preserve every.members from the worse shard.
    let from_summaries = merged_one(&[alone(vec![legacy]), alone(vec![with_members.clone()])]);
    assert_eq!(
        from_summaries.expectations[0].worst.every,
        with_members.every
    );
}

#[test]
fn a_merge_keeps_collection_reduction_on_measurements_and_worst() {
    let mut worse = gain("ss", 1.0, None);
    worse.collection_reduction = MessageField::some(CollectionReduction {
        kind: buffa::EnumValue::from(ReductionKind::PEAK_TO_PEAK),
        count: 4,
        greatest: Some("3".to_owned()),
        least: Some("1".to_owned()),
        ..Default::default()
    });
    let mut better = gain("tt", 3.0, None);
    better.collection_reduction = MessageField::some(CollectionReduction {
        kind: buffa::EnumValue::from(ReductionKind::PEAK_TO_PEAK),
        count: 4,
        greatest: Some("2".to_owned()),
        least: Some("0".to_owned()),
        ..Default::default()
    });
    let merged = merged_one(&[shard(vec![better.clone()]), shard(vec![worse.clone()])]);
    assert_eq!(
        merged.measurements[0].collection_reduction,
        better.collection_reduction
    );
    assert_eq!(
        merged.measurements[1].collection_reduction,
        worse.collection_reduction
    );
    assert_eq!(
        merged.expectations[0].worst.collection_reduction,
        worse.collection_reduction
    );
    let from_summaries = merged_one(&[alone(vec![better]), alone(vec![worse.clone()])]);
    assert_eq!(
        from_summaries.expectations[0].worst.collection_reduction,
        worse.collection_reduction
    );
}

#[test]
fn shards_of_different_child_forms_are_refused() {
    let mut first = shard(vec![gain("ss", 1.0, None)]);
    let mut second = shard(vec![gain("tt", 2.0, None)]);
    let form = ChildForm {
        field: "first".to_owned(),
        target: "//blocks/inverter:inverter".to_owned(),
        form: child_form::Form::EXTRACTED.into(),
        module: "inverter_0123_extracted".to_owned(),
        ..Default::default()
    };
    first.child_forms.push(form.clone());
    second.child_forms.push(form.clone());
    let merged = merged_one(&[first.clone(), second.clone()]);
    assert_eq!(merged.child_forms, vec![form]);

    second.child_forms[0].module = "inverter_9999_extracted".to_owned();
    assert_eq!(
        merge(&[first, second]).unwrap_err().to_string(),
        "cannot combine shards with different child forms"
    );
}

#[test]
fn shards_of_different_postlayout_subsets_are_refused() {
    use spec_report_rust_proto::ledare::PostlayoutSubset;

    let mut first = shard(vec![gain("ss", 1.0, None)]);
    let mut second = shard(vec![gain("tt", 2.0, None)]);
    let subset = PostlayoutSubset {
        test: "test_gain".to_owned(),
        full_conditions: 225,
        subset_conditions: 25,
        why: "extracted budget".to_owned(),
        ..Default::default()
    };
    first.postlayout_subsets.push(subset.clone());
    second.postlayout_subsets.push(subset.clone());
    let merged = merged_one(&[first.clone(), second.clone()]);
    assert_eq!(merged.postlayout_subsets, vec![subset]);

    let mut diff_subset = second;
    diff_subset.postlayout_subsets[0].subset_conditions = 10;
    assert_eq!(
        merge(&[first, diff_subset]).unwrap_err().to_string(),
        "cannot combine shards with different post-layout subsets"
    );
}

#[test]
fn shards_that_run_only_narrows_differently_are_refused() {
    use spec_report_rust_proto::ledare::RunOnly;

    let mut first = shard(vec![gain("ss", 1.0, None)]);
    let mut second = shard(vec![gain("tt", 2.0, None)]);
    let narrowed = RunOnly {
        kept: vec!["test_gain".to_owned()],
        left_out: vec!["test_area".to_owned()],
        ..Default::default()
    };
    first.run_only = buffa::MessageField::some(narrowed.clone());
    second.run_only = buffa::MessageField::some(narrowed.clone());
    let merged = merged_one(&[first.clone(), second.clone()]);
    assert_eq!(merged.run_only.as_option(), Some(&narrowed));

    let mut whole = second;
    whole.run_only = buffa::MessageField::none();
    assert_eq!(
        merge(&[first, whole]).unwrap_err().to_string(),
        "cannot combine shards that run_only narrows differently"
    );
}

#[test]
fn shards_of_different_extracted_wiring_are_refused() {
    use spec_report_rust_proto::ledare::{Pex, pex::Level};

    let mut first = shard(vec![gain("ss", 1.0, None)]);
    let mut second = shard(vec![gain("tt", 2.0, None)]);
    let pex = buffa::MessageField::some(Pex {
        stated: Level::REDUCED.into(),
        used: Level::REDUCED.into(),
        ..Default::default()
    });
    first.pex = pex.clone();
    assert_eq!(
        merge(&[first.clone(), second.clone()])
            .unwrap_err()
            .to_string(),
        "cannot combine shards with different extracted wiring"
    );
    second.pex = pex.clone();
    assert_eq!(merged_one(&[first, second]).pex, pex);
}

#[test]
fn a_merge_keeps_a_geometric_statistics_record_through_a_conversion() {
    // A factor, a geometric sigma's three sigma, typed in %: one shard
    // records it in 1, the other in %, each marked geometric and with no
    // relative margin, as a factor of 1 is no spread. Their merge records
    // both in %, its estimate converted too, as a whole run's summary does.
    let factor = |corner: &str, unit: &str, scale: f64, value: f64| Measurement {
        label: "match_3sigma".to_owned(),
        unit: unit.to_owned(),
        typed_unit: "%".to_owned(),
        value: value * scale,
        margin: (1.05 - value) * scale,
        limit: MessageField::some(expectations::limits::at_most(1.05 * scale)),
        passed: value <= 1.05,
        sampled: MessageField::some(Sampled {
            estimate: (value - 0.01) * scale,
            samples: 30,
            confidence: 0.95,
            geometric: true,
            ..Default::default()
        }),
        ..gain(corner, 0.0, None)
    };
    let shards = [
        shard(vec![factor("ss", "1", 1.0, 1.04)]),
        shard(vec![factor("ff", "%", 100.0, 1.07)]),
    ];
    let merged = merged_one(&shards);
    assert_eq!(merged.errors, Vec::new());
    for measurement in &merged.measurements {
        assert_eq!(measurement.unit, "%");
        assert!(measurement.no_relative_margin);
        assert!(measurement.sampled.as_option().is_some_and(|s| s.geometric));
    }
    let first = &merged.measurements[0];
    assert!((first.value - 104.0).abs() < 1e-9 && (first.sampled.estimate - 103.0).abs() < 1e-9);
    let mut whole = shard(vec![
        factor("ss", "1", 1.0, 1.04),
        factor("ff", "%", 100.0, 1.07),
    ]);
    summarize(&mut whole).unwrap();
    assert_eq!(merged.measurements, whole.measurements);
    assert_eq!(merged.expectations, whole.expectations);
    // Ranked by its margin, the failing one is the worst.
    assert_eq!(corner(&merged.expectations[0].worst), "ff");
}
