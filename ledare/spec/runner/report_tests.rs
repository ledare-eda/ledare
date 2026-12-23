// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! report.rs's and evaluation.rs's tests, on the tests' own block and
//! type (tests.rs): each test's measurements at its conditions, in their
//! names' order, its statistics the expectation core's, and its errors; and
//! what a report records beside them, which the OTA's checks don't
//! exercise: the supply's cap with its sources and the tests that state
//! more, the mismatches of Ledare's choosing, and what sessions simulated
//! and read back of a finger's stress, each session once.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::{MapKey, MapValue, Value as Field};
use expectations::estimates::Estimate;
use expectations::gradients::sensitivity;
use expectations::recording::Expectation;
use expectations::statistics::{geometric_mean, geometric_sigma, mean, samples, sigma};
use expectations::values::Given;
use measurement_rust_proto::ledare::{CollectionReduction, Measurement, ReductionKind, limit};
use pdk_rust_proto::ledare::voltage_figures::Kind;
use pdk_rust_proto::ledare::{
    CapacitorClass, Pdk, ResistorClass, VoltageFigure, voltage_figure, voltages,
};
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, Simulated};
use quantity_rust_proto::ledare::Quantity;
use result_rust_proto::ledare::sim::{Count, Record, Values};
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use simulator_facts_rust_proto::ledare::simulator_facts::Added;
use spec_format::model::Test;
use spec_report_rust_proto::ledare::{ChosenMismatch, ChosenStress, SpecReport};
use stages_testing::{Pool, Session, op, problems, simulation, simulations};

use crate::conditions::Condition;
use crate::evaluation::Evaluation;
use crate::figures::{DeclaredResult, ExpectedResults, Extracted};
use crate::protocol;
use crate::report::{Check, Shard, report};
use crate::stages::Stages;
use crate::tests::{BENCH, bench, block, message, messages, pdk, pool, probe, q, quantity, spec};
use crate::{BlockUnderTest, Coupling};

const RESULT: &str = "ledare.runner_test.ProbeResult";

const TESTS: &str = r#"
        "response": test(
            conditions = corners("tt", "ss") * supplies(1.0, 1.1, 1.2),
            measures = [gain := bench().gain],
            expect = [
                at_most(layout().area, q("1 um^2"), label = "area"),
                at_least(gain.gain, q("2 V/V"), label = "gain"),
            ],
        ),
        "mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(3 * sigma(gains.gain), q("1 V/V"), label = "spread"),
                at_most(abs(mean(gains.gain) - q("5 V/V")), q("1 V/V"), label = "mean"),
                at_most(-mean(gains.gain) / 2, q("1 V/V"), label = "half"),
            ],
        ),
        "slopes": test(
            measures = [gains := gradients(bench().gain)],
            expect = [
                at_most(threshold_sensitivity(gains.gain), q("1 (V/V)/(V/m)"), label = "slope"),
            ],
        ),
"#;

/// The gains of `TESTS`' calls, by their ids: each condition's and
/// sample's own.
pub(crate) fn gains() -> BTreeMap<String, f64> {
    let mut found = BTreeMap::new();
    for index in 0..4 {
        found.insert(format!("response/{index}/gain/0"), 3.0 + f64::from(index));
    }
    for (sample, gain) in [4.5, 5.25, 6.0].into_iter().enumerate() {
        found.insert(format!("mismatch/0/gains/{sample}"), gain);
    }
    for case in 0..16 {
        let gain = 10.0 + f64::from(case) * f64::from(case) / 7.0;
        found.insert(format!("slopes/0/gains/{case}"), gain);
    }
    found
}

/// A call's result, of the tests' type, its gain `gain` in V/V and its
/// fraction a tenth of it, in 1; or neither set.
fn result(pool: &Arc<DescriptorPool>, id: &str, gain: Option<f64>) -> protocol::Response {
    result_without(pool, id, gain, None)
}

/// As `result`, its levels without the key `dropped`, where it names one.
fn result_without(
    pool: &Arc<DescriptorPool>,
    id: &str,
    gain: Option<f64>,
    dropped: Option<&str>,
) -> protocol::Response {
    let fields = gain
        .map(|gain| {
            // Inserted out of their keys' order, which the map sorts.
            let levels = |of: &[(&str, f64)]| {
                Field::Map(MapValue::from_entries(
                    of.iter()
                        .filter(|(key, _)| Some(*key) != dropped)
                        .map(|(key, volts)| {
                            (MapKey::String(key.to_string()), quantity(pool, *volts, "V"))
                        })
                        .collect(),
                ))
            };
            let group = |name: &str, scale: f64| {
                Field::Message(message(
                    pool,
                    "ledare.runner_test.ProbeGroup",
                    vec![
                        ("name", Field::String(name.to_string())),
                        (
                            "voltages",
                            levels(&[("tail", gain * scale), ("ref", gain * scale / 4.0)]),
                        ),
                    ],
                ))
            };
            vec![
                ("gain", quantity(pool, gain, "V/V")),
                ("fraction", quantity(pool, gain / 10.0, "1")),
                (
                    "levels",
                    levels(&[("tail", gain), ("ibias", gain / 2.0), ("ref", gain / 4.0)]),
                ),
                (
                    "groups",
                    Field::List(vec![group("load", 2.0), group("bias", 0.5)]),
                ),
                // A list of quantities, a map of messages, by its keys,
                // inserted out of their order, and a list of messages.
                (
                    "errors",
                    Field::List(
                        [1.0, 2.0, 3.0]
                            .iter()
                            .map(|n| quantity(pool, n * gain, "V"))
                            .collect(),
                    ),
                ),
                (
                    "tracks",
                    Field::Map(MapValue::from_entries(vec![
                        (MapKey::String("b".to_string()), group("b", 3.0)),
                        (MapKey::String("a".to_string()), group("a", 1.0)),
                    ])),
                ),
                (
                    "steps",
                    Field::List(
                        [1.0, 2.0]
                            .iter()
                            .map(|n| {
                                Field::Message(message(
                                    pool,
                                    "ledare.runner_test.ProbeStep",
                                    vec![
                                        (
                                            "settling",
                                            Field::List(vec![
                                                quantity(pool, n * gain * 1e-9, "s"),
                                                quantity(pool, n * gain * 2e-9, "s"),
                                            ]),
                                        ),
                                        // The first step settled, the
                                        // second not.
                                        ("settled", Field::Bool(*n < 1.5)),
                                    ],
                                ))
                            })
                            .collect(),
                    ),
                ),
                (
                    "fractions",
                    Field::List([0.5, 1.0].iter().map(|n| quantity(pool, *n, "1")).collect()),
                ),
                ("slope", quantity(pool, gain / 100.0, "dB/%")),
            ]
        })
        .unwrap_or_default();
    protocol::Response {
        id: id.to_string(),
        outcome: Some(protocol::response::Outcome::Result(Box::new(
            protocol::Packed {
                type_name: RESULT.to_string(),
                payload: message(pool, RESULT, fields).encode_to_vec(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// Every call's extraction of `gains`.
pub(crate) fn extracted(
    pool: &Arc<DescriptorPool>,
    gains: &BTreeMap<String, f64>,
) -> protocol::Responses {
    protocol::Responses {
        responses: gains
            .iter()
            .map(|(id, gain)| result(pool, id, Some(*gain)))
            .collect(),
        ..Default::default()
    }
}

/// The tests' block, with its layout's area and width and the records of
/// its report that its Python wrote.
fn reported() -> BlockUnderTest {
    BlockUnderTest {
        area: MessageField::some(q(0.25e-12, "m^2")),
        width: MessageField::some(q(0.5e-6, "m")),
        report: MessageField::some(SpecReport {
            block: "//test:block".to_string(),
            pdk: "test".to_string(),
            module: "amp_0123456789ab".to_string(),
            ..Default::default()
        }),
        ..block()
    }
}

/// A pool of no stage, of a plan that simulated nothing.
fn no_stages() -> Stages {
    // SAFETY: no directory, which nothing writes.
    unsafe { Stages::new(Vec::new(), Vec::new(), Vec::new()) }.expect("no stages")
}

/// The report of `tests` from `responses`, `block` and `plan`, what its
/// plan simulated found through `stages`.
fn written_report(
    tests: &str,
    responses: &protocol::Responses,
    block: &BlockUnderTest,
    plan: &Preparation,
    stages: Stages,
) -> Result<SpecReport, String> {
    shard_report(tests, responses, block, plan, stages, Shard::WHOLE)
}

/// As `written_report`, of the check's shard `shard`.
fn shard_report(
    tests: &str,
    responses: &protocol::Responses,
    block: &BlockUnderTest,
    plan: &Preparation,
    stages: Stages,
    shard: Shard,
) -> Result<SpecReport, String> {
    report_of(&spec(tests), responses, block, plan, stages, shard)
}

/// As `shard_report`, of the spec `spec`.
fn report_of(
    spec: &spec_format::model::Spec,
    responses: &protocol::Responses,
    block: &BlockUnderTest,
    plan: &Preparation,
    stages: Stages,
    shard: Shard,
) -> Result<SpecReport, String> {
    deferring_report(spec, responses, block, plan, stages, shard, false)
}

/// As `report_of`, of a check that `defers_layout` or not.
fn deferring_report(
    spec: &spec_format::model::Spec,
    responses: &protocol::Responses,
    block: &BlockUnderTest,
    plan: &Preparation,
    stages: Stages,
    shard: Shard,
    defers_layout: bool,
) -> Result<SpecReport, String> {
    deferring_report_with_bench(
        &bench(),
        spec,
        responses,
        block,
        plan,
        stages,
        shard,
        defers_layout,
    )
}

#[allow(clippy::too_many_arguments)]
fn deferring_report_with_bench(
    bench: &spec_format::model::Bench,
    spec: &spec_format::model::Spec,
    responses: &protocol::Responses,
    block: &BlockUnderTest,
    plan: &Preparation,
    stages: Stages,
    shard: Shard,
    defers_layout: bool,
) -> Result<SpecReport, String> {
    let pool = pool();
    let messages = messages(&pool);
    let expected = ExpectedResults::new(spec, bench, &[probe(false)]);
    let extracted = Extracted::new(pool, &expected, responses).expect("extractions");
    report(
        &Check {
            bench,
            spec,
            spec_file: "test.spec",
            messages: &messages,
            block,
            plan,
            extracted: &extracted,
            unsimulated: &[],
            shard,
            defers_layout,
            typed: &crate::evaluation::UNTYPED,
        },
        &stages,
    )
}

pub(crate) fn simple_report(tests: &str, responses: &protocol::Responses) -> SpecReport {
    written_report(
        tests,
        responses,
        &reported(),
        &Preparation::default(),
        no_stages(),
    )
    .expect("a report")
}

/// `value` as the expectation core records it against `at_most(limit)`.
fn recorded_at_most(label: &str, value: Given, limit: Quantity) -> Measurement {
    Expectation::new(
        label,
        false,
        vec![(String::new(), value)],
        EnumValue::default(),
    )
    .expect("an expectation")
    .at_most(&limit)
    .expect("a limit")
    .record()
    .expect("a measurement")
}

/// The gains of the samples `ids` of `gains`, as quantities.
fn sampled(gains: &BTreeMap<String, f64>, prefix: &str, count: usize) -> Vec<Quantity> {
    (0..count)
        .map(|sample| q(gains[&format!("{prefix}/{sample}")], "V/V"))
        .collect()
}

#[test]
fn a_report_records_each_tests_measurements_at_its_conditions_in_its_names_order() {
    let pool = pool();
    let found = simple_report(TESTS, &extracted(&pool, &gains()));
    assert_eq!(found.errors, Vec::new());
    let order: Vec<(&str, &str)> = found
        .measurements
        .iter()
        .map(|m| (m.test.as_str(), m.label.as_str()))
        .collect();
    let mut expected = vec![
        ("test_mismatch", "spread"),
        ("test_mismatch", "mean"),
        ("test_mismatch", "half"),
    ];
    for _ in 0..4 {
        expected.extend([("test_response", "area"), ("test_response", "gain")]);
    }
    expected.push(("test_slopes", "slope"));
    assert_eq!(order, expected);
    // The second of the response's conditions is at the cap, 1.95 V of
    // 1.8 V: its supplies of 1.1 and 1.2 times the nominal are one.
    let capped = &found.measurements[6];
    let condition = capped.condition.as_option().expect("a condition");
    assert_eq!(condition.corner, "tt");
    assert_eq!(condition.passive_corner, "");
    assert_eq!(condition.temperature.as_option(), Some(&q(27.0, "degC")));
    let at_cap = Condition {
        supply_scale: 1.95 / 1.8,
        ..Condition::default()
    };
    let vdd = at_cap.vdd(&pdk()).expect("a supply");
    assert_eq!(condition.vdd.as_option(), Some(&q(vdd, "V")));
    let gain = recorded_at_least_gain(4.0);
    assert_eq!(capped.value, gain.value);
    assert_eq!(capped.margin, gain.margin);
    assert_eq!(capped.unit, "V/V");
    // Its area, the block's, in the limit's unit.
    assert_eq!(found.measurements[5].unit, "um^2");
    assert_eq!(
        found.measurements[5].value,
        quantity::convert(0.25e-12, "m^2", "um^2").expect("converts")
    );
    // And its width, which a test reads as it reads the area.
    let widths = simple_report(
        &TESTS.replace(
            r#"at_most(layout().area, q("1 um^2"), label = "area")"#,
            r#"at_most(layout().width, q("1 um"), label = "area")"#,
        ),
        &extracted(&pool, &gains()),
    );
    assert_eq!(widths.errors, Vec::new());
    assert_eq!(widths.measurements[5].unit, "um");
    assert_eq!(widths.measurements[5].value, 0.5);
    // Each label summarized, sorted by test and label.
    let summaries: Vec<(&str, &str, i32)> = found
        .expectations
        .iter()
        .map(|s| (s.test.as_str(), s.label.as_str(), s.evaluations))
        .collect();
    assert_eq!(
        summaries,
        [
            ("test_mismatch", "half", 1),
            ("test_mismatch", "mean", 1),
            ("test_mismatch", "spread", 1),
            ("test_response", "area", 4),
            ("test_response", "gain", 4),
            ("test_slopes", "slope", 1),
        ]
    );
    assert_eq!(found.block, "//test:block");
}

#[test]
fn a_report_records_what_run_only_narrows_its_check_to() {
    let pool = pool();
    let marked = TESTS.replace(r#""slopes": test("#, r#""slopes": test(run_only = True, "#);
    // Every shard's report names the marks whole, the kept test's
    // measurements alone among its cases.
    for shard in [Shard::WHOLE, Shard { index: 1, count: 2 }] {
        let found = shard_report(
            &marked,
            &extracted(&pool, &gains()),
            &reported(),
            &Preparation::default(),
            no_stages(),
            shard,
        )
        .expect("a report");
        let narrowed = found.run_only.as_option().expect("narrowed");
        assert_eq!(narrowed.kept, ["test_slopes"]);
        assert_eq!(narrowed.left_out, ["test_response", "test_mismatch"]);
        assert!(
            found.measurements.iter().all(|m| m.test == "test_slopes"),
            "{:?}",
            found.measurements
        );
    }
    // A spec that marks none narrows nothing.
    let whole = simple_report(TESTS, &extracted(&pool, &gains()));
    assert!(!whole.run_only.is_set());
}

#[test]
fn a_report_records_how_many_conditions_a_marks_conditions_keep() {
    use spec_report_rust_proto::ledare::RunOnlyConditions;

    let pool = pool();
    // The response's four conditions, tt and ss, each at the nominal supply
    // and at the cap, which 1.1 and 1.2 of it are; ss's two kept.
    let marked = TESTS.replace(
        r#""response": test("#,
        r#""response": test(run_only = corners("ss"), "#,
    );
    let found = simple_report(&marked, &extracted(&pool, &gains()));
    let narrowed = found.run_only.as_option().expect("narrowed");
    assert_eq!(
        narrowed.conditions,
        [RunOnlyConditions {
            test: "test_response".to_owned(),
            conditions: 4,
            ran: 2,
            ..Default::default()
        }]
    );
    let corners: Vec<&str> = found
        .measurements
        .iter()
        .filter_map(|m| m.condition.as_option().map(|c| c.corner.as_str()))
        .collect();
    assert_eq!(corners, ["ss", "ss", "ss", "ss"]);
    // A mark of no conditions runs all of them.
    let all = TESTS.replace(
        r#""response": test("#,
        r#""response": test(run_only = True, "#,
    );
    let found = simple_report(&all, &extracted(&pool, &gains()));
    let narrowed = found.run_only.as_option().expect("narrowed");
    assert_eq!(narrowed.conditions[0].conditions, 4);
    assert_eq!(narrowed.conditions[0].ran, 4);
}

#[test]
fn each_records_a_maps_figures_apart_in_its_keys_order() {
    // As spec.py's `each` records a mapping that a Python spec sorted:
    // each key's figure a measurement of its own, labelled by its key.
    let pool = pool();
    let found = simple_report(
        &TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            r#"at_most(each(gain.levels), q("10 V"), label = "{}_level"),"#,
        ),
        &extracted(&pool, &gains()),
    );
    assert_eq!(found.errors, Vec::new());
    let first: Vec<(&str, f64, &str)> = found
        .measurements
        .iter()
        .filter(|m| m.test == "test_response")
        .take(4)
        .map(|m| (m.label.as_str(), m.value, m.unit.as_str()))
        .collect();
    // The first condition's gain is 3, its levels' 3, 1.5 and 0.75 V.
    assert_eq!(
        first,
        [
            ("area", 0.25, "um^2"),
            ("ibias_level", 1.5, "V"),
            ("ref_level", 0.75, "V"),
            ("tail_level", 3.0, "V"),
        ]
    );
}

#[test]
fn each_records_a_written_dicts_figures_apart_in_its_written_order() {
    // As spec.py's `each` records a dict that a Python spec built: each
    // key's figure, an expression as an expectation's value is, a
    // measurement of its own, labelled by its key, in the order written,
    // not sorted, as a map of a result's is.
    let pool = pool();
    let found = simple_report(
        &TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            r#"at_most(each({"tail": gain.levels["tail"], "ibias": gain.levels["ibias"] * 2}), q("10 V"), label = "{}_level"),"#,
        ),
        &extracted(&pool, &gains()),
    );
    assert_eq!(found.errors, Vec::new());
    let first: Vec<(&str, f64, &str)> = found
        .measurements
        .iter()
        .filter(|m| m.test == "test_response")
        .take(3)
        .map(|m| (m.label.as_str(), m.value, m.unit.as_str()))
        .collect();
    // The first condition's gain is 3, its levels' tail 3 and ibias 1.5 V.
    assert_eq!(
        first,
        [
            ("area", 0.25, "um^2"),
            ("tail_level", 3.0, "V"),
            ("ibias_level", 3.0, "V"),
        ]
    );
    // And of statistics of a population, each its own estimate's bound.
    let spread = r#"at_most(3 * sigma(gains.gain), q("1 V/V"), label = "spread"),"#;
    let statistics = simple_report(
        &TESTS.replace(
            spread,
            r#"at_most(each({"spread": 3 * sigma(gains.gain), "half": sigma(gains.gain) / 2}), q("1 V/V"), label = "{}_gain"),"#,
        ),
        &extracted(&pool, &gains()),
    );
    let plain = simple_report(TESTS, &extracted(&pool, &gains()));
    assert_eq!(statistics.errors, Vec::new());
    let recorded = |report: &SpecReport, label: &str| {
        report
            .measurements
            .iter()
            .find(|m| m.label == label)
            .cloned()
            .expect("the measurement")
    };
    let labels: Vec<&str> = statistics
        .measurements
        .iter()
        .filter(|m| m.test == "test_mismatch")
        .map(|m| m.label.as_str())
        .collect();
    assert_eq!(labels, ["spread_gain", "half_gain", "mean", "half"]);
    let mut spread = recorded(&statistics, "spread_gain");
    spread.label = "spread".to_string();
    assert_eq!(spread, recorded(&plain, "spread"));
}

#[test]
fn each_keeps_the_figures_recorded_before_one_whose_record_raises() {
    // Within `each(...)`, keys are recorded in turn and the statement stops at
    // the first key whose record fails: the good key's measurement and summary
    // are kept, later keys inside that `each(...)` (`after_key`) are not
    // recorded, the statement records one error at its condition, and sibling
    // expectations after it (`mean`, `half`) still evaluate and record.
    let pool = pool();
    let found = simple_report(
        &TESTS.replace(
            r#"at_most(3 * sigma(gains.gain), q("1 V/V"), label = "spread"),"#,
            r#"at_most(each({"good": q("1 V/V"), "bad": 0 * sigma(gains.gain), "after_key": q("1 V/V")}), q("2 V/V"), label = "{}_gain"),"#,
        ),
        &extracted(&pool, &gains()),
    );
    let recorded: Vec<Measurement> = found
        .measurements
        .iter()
        .filter(|m| m.test == "test_mismatch")
        .map(|m| {
            let mut m = m.clone();
            m.test.clear();
            m.condition = MessageField::none();
            m
        })
        .collect();
    assert_eq!(
        recorded[0],
        recorded_at_most("good_gain", Given::Quantity(q(1.0, "V/V")), q(2.0, "V/V"))
    );
    let labels: Vec<&str> = recorded.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, ["good_gain", "mean", "half"]);
    let summaries: Vec<(&str, i32)> = found
        .expectations
        .iter()
        .filter(|s| s.test == "test_mismatch")
        .map(|s| (s.label.as_str(), s.evaluations))
        .collect();
    assert_eq!(summaries, [("good_gain", 1), ("half", 1), ("mean", 1)]);
    let errors: Vec<(&str, Option<i32>, &str)> = found
        .errors
        .iter()
        .filter(|e| e.test == "test_mismatch")
        .map(|e| (e.label.as_str(), e.expectation, e.message.as_str()))
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].0, "{}_gain");
    assert_eq!(errors[0].1, Some(0));
    assert!(
        errors[0].2.contains("bad_gain: its 3 samples don't spread"),
        "{errors:?}"
    );
}

/// The measurements of `test_response` at its first condition, whose gain
/// is 3, by label, value and unit, of the tests with `expectation` in
/// place of its gain's; and the report's errors.
fn first_condition(expectation: &str) -> (Vec<(String, f64, String)>, Vec<String>) {
    let pool = pool();
    let found = simple_report(
        &TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            expectation,
        ),
        &extracted(&pool, &gains()),
    );
    let condition = found.measurements.first().map(|m| m.condition.clone());
    let measured = found
        .measurements
        .iter()
        .filter(|m| m.test == "test_response" && Some(&m.condition) == condition.as_ref())
        .filter(|m| m.label != "area")
        .map(|m| (m.label.clone(), m.value, m.unit.clone()))
        .collect();
    let errors = found.errors.iter().map(|e| e.message.clone()).collect();
    (measured, errors)
}

/// `(label, value, unit)` as `first_condition` gives them.
fn measured(found: &[(&str, f64, &str)]) -> Vec<(String, f64, String)> {
    found
        .iter()
        .map(|(label, value, unit)| (label.to_string(), *value, unit.to_string()))
        .collect()
}

#[test]
fn each_and_worst_read_across_a_collection_by_its_keys_in_its_order() {
    // A list by its positions, from 0; a slice by its positions in the
    // whole list, as Python keeps them for `start`; a map of messages by
    // its keys, sorted; named elements by their names, in their list's
    // order; and through each element to its figure, a position too.
    for (expectation, expected) in [
        (
            r#"at_most(each(gain.errors), q("10 V"), label = "{}_error"),"#,
            vec![
                ("0_error", 3.0, "V"),
                ("1_error", 6.0, "V"),
                ("2_error", 9.0, "V"),
            ],
        ),
        (
            r#"at_most(each(gain.errors[1:]), q("10 V"), label = "{}_error"),"#,
            vec![("1_error", 6.0, "V"), ("2_error", 9.0, "V")],
        ),
        (
            r#"at_most(each(gain.errors[-1:]), q("10 V"), label = "{}_error"),"#,
            vec![("2_error", 9.0, "V")],
        ),
        (
            r#"at_most(each(gain.tracks.voltages["tail"]), q("10 V"), label = "{}_tail"),"#,
            vec![("a_tail", 3.0, "V"), ("b_tail", 9.0, "V")],
        ),
        (
            r#"at_most(each(gain.groups.voltages["tail"]), q("10 V"), label = "{}_tail"),"#,
            vec![("load_tail", 6.0, "V"), ("bias_tail", 1.5, "V")],
        ),
        (
            r#"at_most(each(gain.steps.settling[1] / 2), q("1 s"), label = "{}_settling"),"#,
            // Each step's second settling, n * gain * 2 ns, halved.
            vec![
                ("0_settling", 1.0 * 3.0 * 2e-9 / 2.0, "s"),
                ("1_settling", 2.0 * 3.0 * 2e-9 / 2.0, "s"),
            ],
        ),
    ] {
        let (found, errors) = first_condition(expectation);
        assert_eq!(errors, Vec::<String>::new(), "{expectation}");
        assert_eq!(found, measured(&expected), "{expectation}");
    }
    // worst records the one nearest failing, the largest under at_most,
    // with its key and how many it held.
    let pool = pool();
    let found = simple_report(
        &TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            r#"at_most(worst(gain.errors[1:]), q("10 V"), label = "error"),"#,
        ),
        &extracted(&pool, &gains()),
    );
    let error = found
        .measurements
        .iter()
        .find(|m| m.label == "error")
        .expect("the measurement");
    assert_eq!((error.value, error.unit.as_str()), (9.0, "V"));
    assert_eq!((error.every.key.as_str(), error.every.count), ("2", 2));
    let members: Vec<(&str, f64, Option<f64>)> = error
        .every
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.value, m.estimate))
        .collect();
    assert_eq!(members, [("1", 6.0, None), ("2", 9.0, None)]);
}

#[test]
fn a_peak_to_peak_or_a_sum_of_levels_is_refused_where_the_run_reduces_it() {
    // The run refuses what the checker does, in its words, where it reduces
    // a collection, as levels compose by ratio.
    for (expectation, words) in [
        (
            r#"at_most(peak_to_peak(to(gain.tracks.voltages["tail"], "dBV")), q("20 dB"), label = "dbv_pp"),"#,
            "peak_to_peak(...) is the greatest less the least, and levels, as in dBV, compose by ratio: greatest_to_least_ratio(...) is the greatest over the least, a gain in dB",
        ),
        (
            r#"at_most(sum(to(gain.tracks.voltages["tail"], "dBV")), q("20 dBV"), label = "dbv_sum"),"#,
            "sum(...) adds, and levels, as in dBV, have no sum: their values add in V, sum(to(x, \"V\"))",
        ),
    ] {
        let found = simple_report(
            &TESTS.replace(
                r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
                expectation,
            ),
            &extracted(&pool(), &gains()),
        );
        assert!(!found.errors.is_empty(), "{expectation}");
        assert!(
            found.errors.iter().all(|e| e.message.ends_with(words)),
            "{:?}",
            found.errors
        );
    }
}

#[test]
fn greatest_least_and_peak_to_peak_evaluate_collections_and_record_members() {
    let pool = pool();
    let coupling_block = |entries: &[(&str, f64)]| BlockUnderTest {
        coupling: [(
            "ibias".to_string(),
            Coupling {
                aggressors: entries
                    .iter()
                    .map(|(net, farads)| (net.to_string(), q(*farads, "F")))
                    .collect(),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect(),
        ..reported()
    };
    let coupling_report = |prefix: &str, expectation: &str, block: &BlockUnderTest| {
        let text = format!(
            "{prefix}{}",
            crate::tests::spec_text(&format!(r#""c": test(expect = [{expectation}]),"#))
        );
        report_of(
            &spec_format::read_spec(&text).expect("the spec reads"),
            &protocol::Responses::default(),
            block,
            &Preparation::default(),
            no_stages(),
            Shard::WHOLE,
        )
        .expect("a report")
    };
    let reduction = |kind: ReductionKind,
                     count: i32,
                     greatest: Option<&str>,
                     least: Option<&str>,
                     nan: Option<&str>| {
        CollectionReduction {
            kind: EnumValue::from(kind),
            count,
            greatest: greatest.map(str::to_string),
            least: least.map(str::to_string),
            nan: nan.map(str::to_string),
            ..Default::default()
        }
    };

    // 1. Maps (Unicode code-point order), lists, slices (whole-list indices)
    // and repeated named messages (list order, NOT alphabetical: "load" before
    // "bias").
    let found = simple_report(
        &TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            concat!(
                r#"at_most(greatest(gain.errors[1:]), q("10 V"), label = "slice_hi"),"#,
                "\n",
                r#"at_least(least(gain.errors[1:]), q("1 V"), label = "slice_lo"),"#,
                "\n",
                r#"at_most(peak_to_peak(gain.errors[1:]), q("10 V"), label = "slice_pp"),"#,
                "\n",
                r#"at_most(greatest(gain.tracks.voltages["tail"]), q("10 V"), label = "map_hi"),"#,
                "\n",
                r#"at_least(least(gain.groups.voltages["tail"]), q("1 V"), label = "group_lo"),"#,
                "\n",
                r#"at_most(peak_to_peak(gain.groups.voltages["tail"]), q("10 V"), label = "group_pp"),"#,
                "\n",
                r#"at_most(peak_to_peak(gain.fractions), q("1 1"), label = "frac_pp"),"#,
                "\n",
                r#"at_most(peak_to_peak(ln(gain.fractions)), q("2 1"), label = "num_pp"),"#,
                "\n",
                r#"at_most(greatest(to(gain.tracks.voltages["tail"], "dBV")), q("30 dBV"), label = "dbv_hi"),"#,
                "\n",
                r#"at_most(peak_to_peak(condition().temperature + gain.fractions * q("10 K")), q("10 K"), label = "temp_pp"),"#,
                "\n",
                r#"at_most(greatest(condition().temperature + gain.fractions * q("10 K")), q("50 degC"), label = "temp_hi"),"#,
                "\n",
            ),
        ),
        &extracted(&pool, &gains()),
    );
    assert_eq!(found.errors, Vec::new());
    let first_of = |label: &str| {
        found
            .measurements
            .iter()
            .find(|m| m.label == label)
            .unwrap_or_else(|| panic!("missing {label}"))
    };
    // First condition has gain = 3:
    // errors = [3 V, 6 V, 9 V] -> errors[1:] = [("1", 6), ("2", 9)]
    // tracks.voltages["tail"] = [("a", 3 V), ("b", 9 V)]
    // groups.voltages["tail"] = [("load", 6 V), ("bias", 1.5 V)]
    let slice_hi = first_of("slice_hi");
    assert_eq!((slice_hi.value, slice_hi.unit.as_str()), (9.0, "V"));
    assert_eq!(
        slice_hi.collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::GREATEST,
            2,
            Some("2"),
            None,
            None
        ))
    );
    let slice_lo = first_of("slice_lo");
    assert_eq!((slice_lo.value, slice_lo.unit.as_str()), (6.0, "V"));
    assert_eq!(
        slice_lo.collection_reduction.as_option(),
        Some(&reduction(ReductionKind::LEAST, 2, None, Some("1"), None))
    );
    let slice_pp = first_of("slice_pp");
    assert_eq!((slice_pp.value, slice_pp.unit.as_str()), (3.0, "V"));
    assert_eq!(
        slice_pp.collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::PEAK_TO_PEAK,
            2,
            Some("2"),
            Some("1"),
            None
        ))
    );
    // Summary preserves collection_reduction on worst.
    let pp_summary = found
        .expectations
        .iter()
        .find(|e| e.label == "slice_pp")
        .expect("slice_pp summary");
    assert!(pp_summary.worst.collection_reduction.is_set());
    // Plain expectation leaves collection_reduction unset.
    assert!(first_of("area").collection_reduction.is_unset());

    let map_hi = first_of("map_hi");
    assert_eq!((map_hi.value, map_hi.unit.as_str()), (9.0, "V"));
    assert_eq!(
        map_hi.collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::GREATEST,
            2,
            Some("b"),
            None,
            None
        ))
    );
    let group_lo = first_of("group_lo");
    assert_eq!((group_lo.value, group_lo.unit.as_str()), (1.5, "V"));
    assert_eq!(
        group_lo.collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::LEAST,
            2,
            None,
            Some("bias"),
            None
        ))
    );
    let group_pp = first_of("group_pp");
    assert_eq!((group_pp.value, group_pp.unit.as_str()), (4.5, "V"));
    assert_eq!(
        group_pp.collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::PEAK_TO_PEAK,
            2,
            Some("load"),
            Some("bias"),
            None
        ))
    );
    // Dimensionless quantity (1) and bare number (Figure::Number).
    let frac_pp = first_of("frac_pp");
    assert_eq!((frac_pp.value, frac_pp.unit.as_str()), (0.5, "1"));
    assert_eq!(
        frac_pp.collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::PEAK_TO_PEAK,
            2,
            Some("1"),
            Some("0"),
            None
        ))
    );
    let num_pp = first_of("num_pp");
    assert!((num_pp.value - 2.0_f64.ln()).abs() < 1e-12);
    assert_eq!(num_pp.unit, "1");
    assert_eq!(
        num_pp.collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::PEAK_TO_PEAK,
            2,
            Some("1"),
            Some("0"),
            None
        ))
    );
    // Levels (dBV): greatest keeps dBV, which only orders them.
    let dbv_hi = first_of("dbv_hi");
    assert!((dbv_hi.value - 20.0 * (9.0_f64).log10()).abs() < 1e-12);
    assert_eq!(dbv_hi.unit, "dBV");
    assert!(dbv_hi.no_relative_margin);
    // Absolute temperature (degC): peak_to_peak is in K with relative margin; greatest keeps degC.
    let temp_pp = first_of("temp_pp");
    assert_eq!((temp_pp.value, temp_pp.unit.as_str()), (5.0, "K"));
    assert!(!temp_pp.no_relative_margin);
    assert!((temp_pp.relative_margin - 0.5).abs() < 1e-12);
    let temp_hi = first_of("temp_hi");
    assert_eq!((temp_hi.value, temp_hi.unit.as_str()), (37.0, "degC"));
    assert!(temp_hi.no_relative_margin);

    // 2. Ties: first in members' order (map sorted by Unicode code points,
    // repeated named messages in list order, signed zeros -0.0 vs +0.0).
    let tied = coupling_block(&[("b", 5.0), ("a", 5.0), ("c", 1.0), ("d", 1.0)]);
    let r = coupling_report(
        "",
        r#"at_most(peak_to_peak(layout().coupling["ibias"]), q("10 F"), label = "pp")"#,
        &tied,
    );
    assert_eq!(r.errors, Vec::new());
    assert_eq!(r.measurements[0].value, 4.0);
    assert_eq!(
        r.measurements[0].collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::PEAK_TO_PEAK,
            4,
            Some("a"),
            Some("c"),
            None
        ))
    );
    // Signed zero tie: -0.0 at "a" before +0.0 at "b" keeps "a" and -0.0.
    let signed_zeros = coupling_block(&[("b", 0.0), ("a", -0.0)]);
    let r_g = coupling_report(
        "",
        r#"at_most(greatest(layout().coupling["ibias"]), q("1 F"), label = "g")"#,
        &signed_zeros,
    );
    assert!(r_g.measurements[0].value == 0.0 && r_g.measurements[0].value.is_sign_negative());
    assert_eq!(
        r_g.measurements[0].collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::GREATEST,
            2,
            Some("a"),
            None,
            None
        ))
    );
    let r_l = coupling_report(
        "",
        r#"at_least(least(layout().coupling["ibias"]), q("-1 F"), label = "l")"#,
        &signed_zeros,
    );
    assert!(r_l.measurements[0].value == 0.0 && r_l.measurements[0].value.is_sign_negative());
    assert_eq!(
        r_l.measurements[0].collection_reduction.as_option(),
        Some(&reduction(ReductionKind::LEAST, 2, None, Some("a"), None))
    );
    // Repeated named messages tie: "load" appears before "bias" in list order
    // (despite "bias" < "load" alphabetically); tie picks "load".
    let tie_group = simple_report(
        &TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            r#"at_most(greatest(gain.groups.voltages["tail"] * 0), q("1 V"), label = "tied_group"),"#,
        ),
        &extracted(&pool, &gains()),
    );
    let tg = tie_group
        .measurements
        .iter()
        .find(|m| m.label == "tied_group")
        .expect("tied_group");
    assert_eq!(
        tg.collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::GREATEST,
            2,
            Some("load"),
            None,
            None
        ))
    );

    // 3. Single-member collection: finite -> 0.0 for peak_to_peak; +inf -> NaN
    // with both greatest and least naming that member and nan unset.
    let one_finite = coupling_block(&[("only", 3.5)]);
    for (expr, expected_val, expected_rec) in [
        (
            r#"at_most(greatest(layout().coupling["ibias"]), q("5 F"), label = "g")"#,
            3.5,
            reduction(ReductionKind::GREATEST, 1, Some("only"), None, None),
        ),
        (
            r#"at_least(least(layout().coupling["ibias"]), q("1 F"), label = "l")"#,
            3.5,
            reduction(ReductionKind::LEAST, 1, None, Some("only"), None),
        ),
        (
            r#"at_most(peak_to_peak(layout().coupling["ibias"]), q("1 F"), label = "p")"#,
            0.0,
            reduction(
                ReductionKind::PEAK_TO_PEAK,
                1,
                Some("only"),
                Some("only"),
                None,
            ),
        ),
    ] {
        let r = coupling_report("", expr, &one_finite);
        assert_eq!(r.errors, Vec::new());
        assert_eq!(r.measurements[0].value, expected_val);
        assert!(r.measurements[0].passed);
        assert_eq!(
            r.measurements[0].collection_reduction.as_option(),
            Some(&expected_rec)
        );
    }

    // 4. Empty collection: refused with TestError, matching sum.
    let empty = coupling_block(&[]);
    for (expr, why) in [
        (
            r#"at_most(greatest(layout().coupling["ibias"]), q("1 F"), label = "g")"#,
            r#"greatest(...) reduces the figures of layout().coupling["ibias"], which has none"#,
        ),
        (
            r#"at_least(least(layout().coupling["ibias"]), q("1 F"), label = "l")"#,
            r#"least(...) reduces the figures of layout().coupling["ibias"], which has none"#,
        ),
        (
            r#"at_most(peak_to_peak(layout().coupling["ibias"]), q("1 F"), label = "p")"#,
            r#"peak_to_peak(...) reduces the figures of layout().coupling["ibias"], which has none"#,
        ),
    ] {
        let r = coupling_report("", expr, &empty);
        assert!(r.measurements.is_empty());
        assert!(
            r.errors.iter().any(|e| e.message.contains(why)),
            "{expr}: {:?}",
            r.errors
        );
    }

    // 5. NaN member: all three return NaN, passed == false, margin is NaN,
    // nan names the FIRST NaN member in members' order, greatest/least unset.
    let with_nan = coupling_block(&[("a", 1.0), ("c", f64::NAN), ("b", f64::NAN)]);
    for (expr, kind) in [
        (
            r#"at_most(greatest(layout().coupling["ibias"]), q("5 F"), label = "g")"#,
            ReductionKind::GREATEST,
        ),
        (
            r#"at_least(least(layout().coupling["ibias"]), q("0 F"), label = "l")"#,
            ReductionKind::LEAST,
        ),
        (
            r#"at_most(peak_to_peak(layout().coupling["ibias"]), q("5 F"), label = "p")"#,
            ReductionKind::PEAK_TO_PEAK,
        ),
    ] {
        let r = coupling_report("", expr, &with_nan);
        assert_eq!(r.errors, Vec::new(), "{expr}");
        let m = &r.measurements[0];
        assert!(m.value.is_nan(), "{expr}: {}", m.value);
        assert!(m.margin.is_nan(), "{expr}: {}", m.margin);
        assert!(!m.passed, "{expr}");
        assert_eq!(
            m.collection_reduction.as_option(),
            Some(&reduction(kind, 3, None, None, Some("b")))
        );
    }

    // 6. Infinities: opposite infinities -> +inf; same infinities -> NaN with
    // both greatest and least named and nan unset.
    let opp_inf = coupling_block(&[("a", f64::NEG_INFINITY), ("b", 1.0), ("c", f64::INFINITY)]);
    let r_opp = coupling_report(
        "",
        r#"at_most(peak_to_peak(layout().coupling["ibias"]), q("5 F"), label = "p")"#,
        &opp_inf,
    );
    assert_eq!(r_opp.errors, Vec::new());
    assert!(r_opp.measurements[0].value.is_infinite() && r_opp.measurements[0].value > 0.0);
    assert!(!r_opp.measurements[0].passed);
    assert_eq!(
        r_opp.measurements[0].collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::PEAK_TO_PEAK,
            3,
            Some("c"),
            Some("a"),
            None
        ))
    );
    for same_inf in [
        coupling_block(&[("a", f64::INFINITY), ("b", f64::INFINITY)]),
        coupling_block(&[("a", f64::NEG_INFINITY), ("b", f64::NEG_INFINITY)]),
        coupling_block(&[("a", f64::INFINITY)]),
    ] {
        let count = same_inf.coupling["ibias"].aggressors.len() as i32;
        let r_same = coupling_report(
            "",
            r#"at_most(peak_to_peak(layout().coupling["ibias"]), q("5 F"), label = "p")"#,
            &same_inf,
        );
        assert_eq!(r_same.errors, Vec::new());
        let m = &r_same.measurements[0];
        assert!(m.value.is_nan());
        assert!(!m.passed);
        assert_eq!(
            m.collection_reduction.as_option(),
            Some(&reduction(
                ReductionKind::PEAK_TO_PEAK,
                count,
                Some("a"),
                Some("a"),
                None
            ))
        );
    }

    // 7. Empty map key "" preserved distinctly from unset via optional string.
    let empty_key = coupling_block(&[("", 2.0), ("a", 1.0)]);
    let r_empty_key = coupling_report(
        "",
        r#"at_most(greatest(layout().coupling["ibias"]), q("5 F"), label = "g")"#,
        &empty_key,
    );
    assert_eq!(r_empty_key.errors, Vec::new());
    assert_eq!(r_empty_key.measurements[0].value, 2.0);
    assert_eq!(
        r_empty_key.measurements[0].collection_reduction.as_option(),
        Some(&reduction(ReductionKind::GREATEST, 2, Some(""), None, None))
    );

    // 8. Keyed dict with mixed units (mV and V; dBm and dBW) converts into the
    // first member's unit before comparing, a level's composed with a gain in
    // dB by ratio, and takes difference_unit for a linear peak_to_peak.
    let two = coupling_block(&[("a", 1.0), ("b", 1.0)]);
    let r_mixed = coupling_report(
        "swings = {\"a\": q(\"500 mV\"), \"b\": q(\"1 V\")}\n\n",
        r#"at_most(peak_to_peak(layout().coupling["ibias"] * swings), q("1 C"), label = "q")"#,
        &two,
    );
    assert_eq!(r_mixed.errors, Vec::new());
    assert!((r_mixed.measurements[0].value - 0.5).abs() < 1e-12);
    assert_eq!(
        r_mixed.measurements[0].collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::PEAK_TO_PEAK,
            2,
            Some("b"),
            Some("a"),
            None
        ))
    );
    let mixed_levels_spec = format!(
        "powers = {{\"a\": q(\"0 dBm\"), \"b\": q(\"-27 dBW\")}}\n\n{}",
        crate::tests::spec_text(&TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            r#"at_most(greatest(powers * amplitude_db(gain.tracks.voltages["tail"] / gain.tracks.voltages["tail"])), q("5 dBm"), label = "p"),"#,
        ))
    );
    let r_mixed_levels = report_of(
        &spec_format::read_spec(&mixed_levels_spec).expect("the spec reads"),
        &extracted(&pool, &gains()),
        &reported(),
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
    )
    .expect("a report");
    assert_eq!(r_mixed_levels.errors, Vec::new());
    // -27 dBW = +3 dBm, the greatest, times a gain of 0 dB.
    let mixed_p = r_mixed_levels
        .measurements
        .iter()
        .find(|m| m.label == "p")
        .expect("p");
    assert!((mixed_p.value - 3.0).abs() < 1e-12);
    assert_eq!(mixed_p.unit, "dBm");
    assert!(mixed_p.no_relative_margin);
    assert_eq!(
        mixed_p.collection_reduction.as_option(),
        Some(&reduction(
            ReductionKind::GREATEST,
            2,
            Some("b"),
            None,
            None
        ))
    );
}

#[test]
fn every_keeps_all_members_in_a_reports_shard_including_statistics() {
    let pool = pool();
    let check_invariants = |measurement: &Measurement| {
        let every = measurement.every.as_option().expect("an every measurement");
        assert_eq!(
            usize::try_from(every.count).expect("non-negative count"),
            every.members.len()
        );
        let mut seen = std::collections::BTreeSet::new();
        for member in &every.members {
            assert!(
                seen.insert(member.key.as_str()),
                "duplicate {:?}",
                member.key
            );
        }
        let judged = every
            .members
            .iter()
            .find(|m| m.key == every.key)
            .expect("judged member");
        assert_eq!(judged.value.to_bits(), measurement.value.to_bits());
        match measurement.sampled.as_option() {
            Some(sampled) => {
                assert_eq!(
                    judged.estimate.map(f64::to_bits),
                    Some(sampled.estimate.to_bits())
                );
                assert!(every.members.iter().all(|m| m.estimate.is_some()));
            }
            None => assert!(every.members.iter().all(|m| m.estimate.is_none())),
        }
    };
    let found = simple_report(
        &TESTS.replace(
            r#"at_most(3 * sigma(gains.gain), q("1 V/V"), label = "spread"),"#,
            concat!(
                r#"at_most(worst(3 * sigma(gains.errors[1:])), q("20 V"), label = "errors_3sigma"),"#,
                "\n",
                r#"at_most(worst(abs(mean(gains.levels) - q("2 V"))), q("5 V"), label = "levels_mean"),"#,
                "\n",
                r#"at_most(worst(3 * sigma(gains.errors * 0)), q("1 V"), label = "unspread_all"),"#,
            ),
        ),
        &extracted(&pool, &gains()),
    );
    // `errors_3sigma` and `levels_mean` succeed and record before `unspread_all`
    // refuses the judged unspread member and stops the test with a TestError.
    let spread_m = found
        .measurements
        .iter()
        .find(|m| m.label == "errors_3sigma")
        .expect("errors_3sigma");
    check_invariants(spread_m);
    let keys: Vec<&str> = spread_m
        .every
        .members
        .iter()
        .map(|m| m.key.as_str())
        .collect();
    assert_eq!(keys, ["1", "2"]);
    assert_eq!(spread_m.every.key, "2");
    // The summary's worst keeps the same members too.
    let spread_summary = found
        .expectations
        .iter()
        .find(|s| s.label == "errors_3sigma")
        .expect("errors_3sigma summary");
    assert_eq!(spread_summary.worst.every, spread_m.every);
    // Expected statistic values from the core directly.
    for (idx, scale) in [(0, 2.0), (1, 3.0)] {
        let xs: Vec<Quantity> = [4.5, 5.25, 6.0]
            .into_iter()
            .map(|g| q(g * scale, "V"))
            .collect();
        let est = sigma(&xs).unwrap().scaled(3.0).unwrap().0;
        let member = &spread_m.every.members[idx];
        assert_eq!(member.value.to_bits(), est.upper.to_bits());
        assert_eq!(
            member.estimate.map(f64::to_bits),
            Some(est.estimate.to_bits())
        );
    }

    // Map keys sorted: ibias (gain/2), ref (gain/4), tail (gain).
    let mean_m = found
        .measurements
        .iter()
        .find(|m| m.label == "levels_mean")
        .expect("levels_mean");
    check_invariants(mean_m);
    let keys: Vec<&str> = mean_m
        .every
        .members
        .iter()
        .map(|m| m.key.as_str())
        .collect();
    assert_eq!(keys, ["ibias", "ref", "tail"]);
    assert_eq!(mean_m.every.key, "tail");
    for (idx, scale) in [(0, 0.5), (1, 0.25), (2, 1.0)] {
        let xs: Vec<Quantity> = [4.5, 5.25, 6.0]
            .into_iter()
            .map(|g| q(g * scale, "V"))
            .collect();
        let est = mean(&xs)
            .unwrap()
            .minus(&q(2.0, "V"))
            .unwrap()
            .absolute()
            .unwrap()
            .0;
        let member = &mean_m.every.members[idx];
        assert_eq!(member.value.to_bits(), est.upper.to_bits());
        assert_eq!(
            member.estimate.map(f64::to_bits),
            Some(est.estimate.to_bits())
        );
    }

    // `unspread_all` refused its judged member: no measurement recorded, TestError written.
    assert!(found.measurements.iter().all(|m| m.label != "unspread_all"));
    assert!(
        found.errors.iter().any(|e| e
            .message
            .contains("unspread_all[0]: its 3 samples don't spread")),
        "{:?}",
        found.errors
    );

    // An errored member (missing map key in one sample) writes no measurement.
    let mut responses = extracted(&pool, &gains());
    responses.responses.retain(|r| r.id != "mismatch/0/gains/1");
    responses.responses.push(result_without(
        &pool,
        "mismatch/0/gains/1",
        Some(5.25),
        Some("ref"),
    ));
    let missing = simple_report(
        &TESTS.replace(
            r#"at_most(3 * sigma(gains.gain), q("1 V/V"), label = "spread"),"#,
            r#"at_most(worst(3 * sigma(gains.levels)), q("20 V"), label = "levels_3sigma"),"#,
        ),
        &responses,
    );
    assert!(
        missing
            .measurements
            .iter()
            .all(|m| m.label != "levels_3sigma")
    );
    assert!(
        missing
            .errors
            .iter()
            .any(|e| e.message.contains("differ in their keys")),
        "{:?}",
        missing.errors
    );
}

#[test]
fn is_true_records_its_conditions_as_expect_true_does() {
    // As spec.py's `expect_true` records them through the expectation
    // core's `functional`: each condition 1 or 0, of no unit, held to at
    // least 1; of worst(...), the first that is false, by its key, and
    // how many it held, or the first where none is.
    let pool = pool();
    let report = |expectation: &str| {
        simple_report(
            &TESTS.replace(
                r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
                expectation,
            ),
            &extracted(&pool, &gains()),
        )
    };
    for (expectation, (value, passed, key, count, expected_members)) in [
        (
            r#"is_true(worst(gain.steps.settled), label = "settled"),"#,
            (0.0, false, "1", 2, vec![("0", 1.0), ("1", 0.0)]),
        ),
        (
            r#"is_true(worst(gain.steps[:1].settled), label = "settled"),"#,
            (1.0, true, "0", 1, vec![("0", 1.0)]),
        ),
        (
            r#"is_true(gain.steps[0].settled, label = "settled"),"#,
            (1.0, true, "", 0, vec![]),
        ),
    ] {
        let found = report(expectation);
        let settled = found
            .measurements
            .iter()
            .find(|m| m.label == "settled")
            .unwrap_or_else(|| panic!("{expectation}: {found:?}"));
        assert_eq!(
            (
                settled.value,
                settled.unit.as_str(),
                settled.passed,
                settled.every.key.as_str(),
                settled.every.count
            ),
            (value, "", passed, key, count),
            "{expectation}"
        );
        let members: Vec<(&str, f64)> = settled
            .every
            .members
            .iter()
            .map(|m| {
                assert!(m.estimate.is_none());
                (m.key.as_str(), m.value)
            })
            .collect();
        assert_eq!(members, expected_members, "{expectation}");
    }
}

#[test]
fn a_limit_of_each_keys_own_holds_each_figure_to_its_own_bound() {
    // Each error held to its own bound, its double, which its record holds;
    // and a relative tolerance about each key's own target.
    let pool = pool();
    let report = |expectation: &str| {
        simple_report(
            &TESTS.replace(
                r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
                expectation,
            ),
            &extracted(&pool, &gains()),
        )
    };
    let found = report(r#"at_most(each(gain.errors), each(gain.errors * 2), label = "{}_error"),"#);
    assert_eq!(found.errors, Vec::new());
    let condition = found.measurements.first().map(|m| m.condition.clone());
    let bounds: Vec<(String, f64, f64)> = found
        .measurements
        .iter()
        .filter(|m| m.label.ends_with("_error") && Some(&m.condition) == condition.as_ref())
        .map(|m| {
            let Some(limit::Kind::AtMost(most)) = m.limit.kind else {
                panic!("{}: an upper bound", m.label);
            };
            (m.label.clone(), m.value, most)
        })
        .collect();
    assert_eq!(
        bounds,
        [
            ("0_error".to_string(), 3.0, 6.0),
            ("1_error".to_string(), 6.0, 12.0),
            ("2_error".to_string(), 9.0, 18.0),
        ]
    );
    let relative = report(
        r#"within(each(gain.tracks.voltages["tail"]), each(gain.tracks.voltages["tail"]), relative = 0.1, label = "{}_tail"),"#,
    );
    assert_eq!(relative.errors, Vec::new());
    assert!(
        relative
            .measurements
            .iter()
            .filter(|m| m.label.ends_with("_tail"))
            .all(|m| m.passed)
    );
    // A bound whose keys aren't the value's, refused as the expectation
    // core refuses a mapping of other keys.
    let other = report(r#"at_most(each(gain.errors), each(gain.errors[1:]), label = "{}_error"),"#);
    let messages: Vec<&str> = other.errors.iter().map(|e| e.message.as_str()).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("a limit's keys ['1', '2'] aren't the values' ['0', '1', '2']")),
        "{messages:?}"
    );
}

#[test]
fn a_limit_reads_a_measures_figure_through_a_key_or_a_position() {
    // Every bound of every limit form — at_least, at_most, between, within
    // (target and tolerance, absolute and relative, plain and in each(...))
    // — reads a measure's figure through a map's key, a
    // list's position, or both, recording value, limit and margin.
    let pool = pool();
    let report = simple_report(
        &TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            r#"at_least(gain.levels["tail"], gain.levels["ibias"], label = "at_least_map"),
                at_most(gain.errors[0], gain.errors[1], label = "at_most_list"),
                between(gain.errors[1], gain.errors[0], gain.errors[2], label = "between_list"),
                within(
                    gain.steps[1].settling[0],
                    gain.steps[0].settling[1],
                    absolute = gain.steps[0].settling[0],
                    label = "within_nested",
                ),
                within(
                    gain.tracks["b"].voltages["tail"],
                    gain.tracks["a"].voltages["tail"],
                    absolute = q("10 V"),
                    label = "within_map",
                ),
                within(
                    gain.levels["tail"],
                    gain.levels["ibias"],
                    relative = gain.fractions[1],
                    label = "relative_fraction",
                ),
                within(
                    each(gain.tracks.voltages["tail"]),
                    each(gain.tracks.voltages["tail"]),
                    relative = gain.fractions[0],
                    label = "{}_each_fraction",
                ),"#,
        ),
        &extracted(&pool, &gains()),
    );
    assert_eq!(report.errors, Vec::new());
    // At the first condition (response/0/gain/0, gain = 3.0):
    // levels = {tail: 3 V, ibias: 1.5 V, ref: 0.75 V},
    // errors = [3 V, 6 V, 9 V],
    // tracks = {a: {tail: 3 V}, b: {tail: 9 V}},
    // steps = [{settling: [3 ns, 6 ns]}, {settling: [6 ns, 12 ns]}],
    // fractions = [0.5, 1.0].
    let first = report.measurements.first().map(|m| m.condition.clone());
    let at_first = |label: &str| {
        report
            .measurements
            .iter()
            .find(|m| m.label == label && Some(&m.condition) == first.as_ref())
            .unwrap_or_else(|| panic!("no measurement {label}"))
    };
    let m = at_first("at_least_map");
    assert_eq!(m.value, 3.0);
    assert_eq!(m.unit, "V");
    assert_eq!(m.limit.kind, Some(limit::Kind::AtLeast(1.5)));
    assert_eq!(m.margin, 1.5);
    assert!(m.passed);

    let m = at_first("at_most_list");
    assert_eq!(m.value, 3.0);
    assert_eq!(m.unit, "V");
    assert_eq!(m.limit.kind, Some(limit::Kind::AtMost(6.0)));
    assert_eq!(m.margin, 3.0);
    assert!(m.passed);

    let m = at_first("between_list");
    assert_eq!(m.value, 6.0);
    assert_eq!(m.unit, "V");
    let Some(limit::Kind::Between(range)) = &m.limit.kind else {
        panic!("between_list: a range");
    };
    assert_eq!((range.low, range.high), (3.0, 9.0));
    assert_eq!(m.margin, 3.0);
    assert!(m.passed);

    let m = at_first("within_nested");
    let step1_0 = 2.0 * 3.0 * 1e-9;
    let step0_1 = 1.0 * 3.0 * 2e-9;
    let step0_0 = 1.0 * 3.0 * 1e-9;
    assert_eq!(m.value, step1_0);
    assert_eq!(m.unit, "s");
    let Some(limit::Kind::Between(range)) = &m.limit.kind else {
        panic!("within_nested: a range");
    };
    assert_eq!(
        (range.low, range.high),
        (step0_1 - step0_0, step0_1 + step0_0)
    );
    assert_eq!(
        m.margin,
        (step1_0 - (step0_1 - step0_0)).min((step0_1 + step0_0) - step1_0)
    );
    assert!(m.passed);

    let m = at_first("within_map");
    assert_eq!(m.value, 9.0);
    assert_eq!(m.unit, "V");
    let Some(limit::Kind::Between(range)) = &m.limit.kind else {
        panic!("within_map: a range");
    };
    assert_eq!((range.low, range.high), (-7.0, 13.0));
    assert_eq!(m.margin, 4.0);
    assert!(m.passed);

    let m = at_first("relative_fraction");
    assert_eq!(m.value, 3.0);
    assert_eq!(m.unit, "V");
    let Some(limit::Kind::Between(range)) = &m.limit.kind else {
        panic!("relative_fraction: a range");
    };
    assert_eq!((range.low, range.high), (0.0, 3.0));
    assert_eq!(m.margin, 0.0);
    assert!(m.passed);

    for (label, target, tol) in [("a_each_fraction", 3.0, 1.5), ("b_each_fraction", 9.0, 4.5)] {
        let m = at_first(label);
        assert_eq!(m.value, target);
        assert_eq!(m.unit, "V");
        let Some(limit::Kind::Between(range)) = &m.limit.kind else {
            panic!("{label}: a range");
        };
        assert_eq!((range.low, range.high), (target - tol, target + tol));
        assert_eq!(m.margin, tol);
        assert!(m.passed);
    }

    // A layout coupling figure read through its two map keys also stands
    // in a limit.
    let coupled = BlockUnderTest {
        coupling: [(
            "ibias".to_string(),
            Coupling {
                aggressors: [
                    ("outa".to_string(), q(2e-15, "F")),
                    ("outb".to_string(), q(5e-15, "F")),
                ]
                .into_iter()
                .collect(),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect(),
        ..reported()
    };
    let coupling_report = written_report(
        r#""coupling": test(
            expect = [
                at_most(
                    layout().coupling["ibias"]["outa"],
                    layout().coupling["ibias"]["outb"],
                    label = "coupling_limit",
                ),
            ],
        ),"#,
        &protocol::Responses::default(),
        &coupled,
        &Preparation::default(),
        no_stages(),
    )
    .expect("a report");
    assert_eq!(coupling_report.errors, Vec::new());
    let m = &coupling_report.measurements[0];
    assert_eq!(m.label, "coupling_limit");
    assert_eq!(m.value, 2e-15);
    assert_eq!(m.unit, "F");
    assert_eq!(m.limit.kind, Some(limit::Kind::AtMost(5e-15)));
    assert!((m.margin - 3e-15).abs() < 1e-30, "{}", m.margin);
    assert!(m.passed);
}

#[test]
fn a_limit_refuses_a_statistic_of_monte_carlo_samples() {
    // Even if an unchecked model reaches evaluation, the runner still
    // refuses a statistic of Monte Carlo samples in any limit bound or
    // band's tolerance and records no measurement.
    let bound_cases = [
        r#"at_least(q("1 V/V"), sigma(gains.gain), label = "at_least")"#,
        r#"at_most(q("1 V/V"), mean(gains.gain), label = "at_most")"#,
        r#"between(q("1 V/V"), q("0 V/V"), 3 * sigma(gains.gain), label = "between")"#,
        r#"within(q("1 V/V"), sigma(gains.gain), absolute = q("1 V/V"), label = "within_target")"#,
        r#"within(q("1 V/V"), q("1 V/V"), absolute = sigma(gains.gain), label = "within_tol")"#,
        r#"within(q("1 V/V"), sigma(gains.gain), relative = 0.1, label = "relative_target")"#,
        r#"within(q("1 V/V"), q("1 V/V"), relative = sigma(gains.fraction), label = "rel_frac")"#,
        r#"within(q("1 V/V"), q("1 V/V"), factor = sigma(gains.fraction), label = "factor")"#,
        r#"at_least(each({"a": q("1 V")}), sigma(gains.levels["tail"]), label = "{}_each_bound")"#,
        r#"within(each({"a": q("1 V")}), q("1 V"), relative = sigma(gains.fraction), label = "{}_each_frac")"#,
    ];
    for expect in bound_cases {
        let found = sampled_test(expect);
        assert_eq!(found.measurements, Vec::new(), "{expect}");
        assert_eq!(found.errors.len(), 1, "{expect}: {:?}", found.errors);
        let error = &found.errors[0].message;
        assert!(
            error.contains("a limit is a quantity, not a statistic of samples"),
            "{expect}: {error}"
        );
    }
}

#[test]
fn sum_adds_the_layouts_coupling_into_a_net_as_pythons_sum_does() {
    // The coupling into ibias by aggressor, in their keys' order, outa's,
    // outb's and outc's, added as Python's sum adds floats, compensated:
    // in order, outb's and outc's magnitudes, 1 F each, would round away
    // from outa's 1e16 F, whose spacing is 2 F.
    let coupled = |aggressors: &[(&str, f64)]| Coupling {
        aggressors: aggressors
            .iter()
            .map(|(net, farads)| (net.to_string(), q(*farads, "F")))
            .collect(),
        ..Default::default()
    };
    let block = |aggressors: &[(&str, f64)]| BlockUnderTest {
        coupling: [("ibias".to_string(), coupled(aggressors))]
            .into_iter()
            .collect(),
        ..reported()
    };
    let three = block(&[("outc", -1.0), ("outa", 1e16), ("outb", 1.0)]);
    let report = |expectation: &str, block: &BlockUnderTest| {
        written_report(
            &format!(r#""coupling": test(expect = [{expectation}]),"#),
            &protocol::Responses::default(),
            block,
            &Preparation::default(),
            no_stages(),
        )
        .expect("a report")
    };
    let values = |found: &SpecReport| -> Vec<(String, f64, String)> {
        assert_eq!(found.errors, Vec::new());
        found
            .measurements
            .iter()
            .map(|m| (m.label.clone(), m.value, m.unit.clone()))
            .collect()
    };
    for (expectation, expected) in [
        (
            r#"at_most(sum(abs(layout().coupling["ibias"])), q("2 F"), label = "coupling")"#,
            vec![("coupling", 1e16 + 2.0, "F")],
        ),
        (
            r#"at_most(sum(abs(layout().coupling["ibias"]) / 2), q("2 F"), label = "coupling")"#,
            vec![("coupling", 5e15 + 1.0, "F")],
        ),
        (
            r#"at_most(sum(layout().coupling["ibias"]), q("2 F"), label = "coupling")"#,
            vec![("coupling", 1e16, "F")],
        ),
        (
            r#"at_most(each(layout().coupling["ibias"]), q("2 F"), label = "{}_coupling")"#,
            vec![
                ("outa_coupling", 1e16, "F"),
                ("outb_coupling", 1.0, "F"),
                ("outc_coupling", -1.0, "F"),
            ],
        ),
        (
            r#"at_most(layout().coupling["ibias"]["outb"], q("2 F"), label = "outb")"#,
            vec![("outb", 1.0, "F")],
        ),
    ] {
        assert_eq!(
            values(&report(expectation, &three)),
            measured(&expected),
            "{expectation}"
        );
    }
    // worst records the one nearest failing, with its key.
    let found = report(
        r#"at_most(worst(layout().coupling["ibias"]), q("2 F"), label = "coupling")"#,
        &three,
    );
    assert_eq!(found.errors, Vec::new());
    let every = &found.measurements[0];
    assert_eq!((every.value, every.every.key.as_str()), (1e16, "outa"));
    let members: Vec<(&str, f64, Option<f64>)> = every
        .every
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.value, m.estimate))
        .collect();
    assert_eq!(
        members,
        [
            ("outa", 1e16, None),
            ("outb", 1.0, None),
            ("outc", -1.0, None)
        ]
    );
    // A net that isn't sensitive, a block that carries no coupling, an
    // aggressor that couples nothing, and a sum of none.
    for (expectation, block, why) in [
        (
            r#"at_most(sum(layout().coupling["vdd"]), q("2 F"), label = "coupling")"#,
            three.clone(),
            "vdd is no sensitive net of the block's schematic, whose coupling layout().coupling reads: its sensitive nets are ibias",
        ),
        (
            r#"at_most(sum(layout().coupling["ibias"]), q("2 F"), label = "coupling")"#,
            reported(),
            "the block under test carries no coupling into ibias, which layout().coupling reads: its schematic declares no sensitive net",
        ),
        (
            r#"at_most(layout().coupling["ibias"]["vdd"], q("2 F"), label = "coupling")"#,
            three.clone(),
            "vdd couples nothing into ibias: its aggressors are outa, outb and outc",
        ),
        (
            r#"at_most(sum(layout().coupling["ibias"]), q("2 F"), label = "coupling")"#,
            block(&[]),
            "sum(...) adds the figures of layout().coupling[\"ibias\"], which has none",
        ),
    ] {
        let found = report(expectation, &block);
        let messages: Vec<&str> = found.errors.iter().map(|e| e.message.as_str()).collect();
        assert!(
            messages.iter().any(|m| m.contains(why)),
            "{expectation}: {messages:?}"
        );
    }
}

#[test]
fn a_dict_by_key_weighs_each_aggressor_by_its_own_value() {
    // The coupling into ibias by aggressor, each weighed by its own swing,
    // F times V a charge: each 1 V, outc's an expression that the scope
    // evaluates; added in the keys' order as Python's sum adds floats,
    // compensated, outb's and outc's charges, 1 C each, which in order
    // would round away from outa's 1e16 C, whose spacing is 2 C.
    let block = BlockUnderTest {
        coupling: [(
            "ibias".to_string(),
            Coupling {
                aggressors: [("outc", -1.0), ("outa", 1e16), ("outb", 1.0)]
                    .iter()
                    .map(|(net, farads)| (net.to_string(), q(*farads, "F")))
                    .collect(),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect(),
        ..reported()
    };
    let report = |swings: &str, expectation: &str| {
        let text = format!(
            "swings = {swings}\n\n{}",
            crate::tests::spec_text(&format!(r#""coupling": test(expect = [{expectation}]),"#))
        );
        report_of(
            &spec_format::read_spec(&text).expect("the spec reads"),
            &protocol::Responses::default(),
            &block,
            &Preparation::default(),
            no_stages(),
            Shard::WHOLE,
        )
        .expect("a report")
    };
    let swings = r#"{"outa": q("1 V"), "outb": q("1 V"), "outc": q("2 V") / 2}"#;
    let values = |found: &SpecReport| -> Vec<(String, f64, String)> {
        assert_eq!(found.errors, Vec::new());
        found
            .measurements
            .iter()
            .map(|m| (m.label.clone(), m.value, m.unit.clone()))
            .collect()
    };
    for (expectation, expected) in [
        (
            r#"at_most(sum(abs(layout().coupling["ibias"]) * swings), q("2 C"), label = "charge")"#,
            vec![("charge", 1e16 + 2.0, "C")],
        ),
        (
            r#"at_most(each(abs(layout().coupling["ibias"]) * swings / 2), q("2 C"), label = "{}_charge")"#,
            vec![
                ("outa_charge", 5e15, "C"),
                ("outb_charge", 0.5, "C"),
                ("outc_charge", 0.5, "C"),
            ],
        ),
    ] {
        assert_eq!(
            values(&report(swings, expectation)),
            measured(&expected),
            "{expectation}"
        );
    }
    // Each key by its own: outc's weight alone doubled.
    let doubled = r#"{"outc": q("2 V"), "outb": q("1 V"), "outa": q("1 V")}"#;
    assert_eq!(
        values(&report(
            doubled,
            r#"at_most(each(abs(layout().coupling["ibias"]) * swings), q("2 C"), label = "{}_charge")"#,
        )),
        measured(&[
            ("outa_charge", 1e16, "C"),
            ("outb_charge", 1.0, "C"),
            ("outc_charge", 2.0, "C"),
        ])
    );
    // Its keys exactly the collection's: a key that either lacks refused,
    // both named, so that an aggressor that a layout adds isn't weighed by
    // nothing, nor a weight left over.
    let summed =
        r#"at_most(sum(abs(layout().coupling["ibias"]) * swings), q("2 C"), label = "charge")"#;
    for (swings, why) in [
        (
            r#"{"outa": q("1 V"), "outb": q("1 V")}"#,
            r#"swings weighs each key of layout().coupling["ibias"] by its own, and its keys ["outa", "outb"] aren't the collection's ["outa", "outb", "outc"]"#,
        ),
        (
            r#"{"outa": q("1 V"), "outb": q("1 V"), "outc": q("1 V"), "outd": q("1 V")}"#,
            r#"swings weighs each key of layout().coupling["ibias"] by its own, and its keys ["outa", "outb", "outc", "outd"] aren't the collection's ["outa", "outb", "outc"]"#,
        ),
        // A key that the file escapes is written as the spec's reader reads
        // it, not as Rust's Debug escapes it, `"out\u{200b}"`.
        (
            r#"{"outa": q("1 V"), "outb": q("1 V"), "outc": q("1 V"), "out\u200b": q("1 V")}"#,
            "swings weighs each key of layout().coupling[\"ibias\"] by its own, and its keys [\"outa\", \"outb\", \"outc\", \"out\u{200b}\"] aren't the collection's [\"outa\", \"outb\", \"outc\"]",
        ),
    ] {
        let found = report(swings, summed);
        let messages: Vec<&str> = found.errors.iter().map(|e| e.message.as_str()).collect();
        assert!(
            messages.iter().any(|m| m.contains(why)),
            "{swings}: {messages:?}"
        );
    }
}

#[test]
fn each_reads_across_a_populations_figures_key_by_key() {
    // Each key's statistic of the samples' figures at it, as the
    // expectation core computes it of that key's samples, in the map's
    // keys' order.
    let pool = pool();
    let gains = gains();
    let found = simple_report(
        &TESTS.replace(
            r#"at_most(3 * sigma(gains.gain), q("1 V/V"), label = "spread"),"#,
            r#"at_most(each(3 * sigma(gains.levels)), q("1 V"), label = "{}_3sigma"),"#,
        ),
        &extracted(&pool, &gains),
    );
    assert_eq!(found.errors, Vec::new());
    let recorded: Vec<Measurement> = found
        .measurements
        .iter()
        .filter(|m| m.test == "test_mismatch" && m.label.ends_with("_3sigma"))
        .map(|m| {
            let mut m = m.clone();
            m.test.clear();
            m.condition = MessageField::none();
            m
        })
        .collect();
    let expected: Vec<Measurement> = [("ibias", 0.5), ("ref", 0.25), ("tail", 1.0)]
        .iter()
        .map(|(key, scale)| {
            let samples: Vec<Quantity> = (0..3)
                .map(|sample| q(gains[&format!("mismatch/0/gains/{sample}")] * scale, "V"))
                .collect();
            let spread = sigma(&samples).expect("a sigma");
            recorded_at_most(
                &format!("{key}_3sigma"),
                Given::Statistic(spread.scaled(3.0).expect("scaled").0),
                q(1.0, "V"),
            )
        })
        .collect();
    assert_eq!(recorded, expected);
}

#[test]
fn a_crossing_is_refused_where_its_elements_differ_or_lack_one() {
    // A sample whose map lacks a key that the first has: the samples
    // differ in their keys, which a key's statistic would read alike.
    let pool = pool();
    let responses = protocol::Responses {
        responses: gains()
            .iter()
            .map(|(id, gain)| {
                let dropped = (id == "mismatch/0/gains/1").then_some("ref");
                result_without(&pool, id, Some(*gain), dropped)
            })
            .collect(),
        ..Default::default()
    };
    let found = simple_report(
        &TESTS.replace(
            r#"at_most(3 * sigma(gains.gain), q("1 V/V"), label = "spread"),"#,
            r#"at_most(each(3 * sigma(gains.levels)), q("1 V"), label = "{}_3sigma"),"#,
        ),
        &responses,
    );
    let errors: Vec<&str> = found
        .errors
        .iter()
        .filter(|e| e.test == "test_mismatch")
        .map(|e| e.message.as_str())
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains(
            "gains.levels: gains's samples or cases read across it differ in their keys, ibias, ref, tail in the first and ibias, tail in mismatch/0/gains/1"
        ),
        "{errors:?}"
    );
    // A position past a list's end.
    let (_, errors) = first_condition(r#"at_most(gain.errors[5], q("10 V"), label = "error"),"#);
    assert!(
        errors[0].contains("gain.errors has no element [5]: it has 3"),
        "{errors:?}"
    );
}

#[test]
fn each_reads_a_map_through_named_elements_as_any_figure_is_read() {
    // Its path walked as an expression's: through a list of named
    // messages, by an element's name, as `bias_voltages` of
    // `groups["bias"]`, not the first element's.
    let pool = pool();
    let found = simple_report(
        &TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            r#"at_most(each(gain.groups["bias"].voltages), q("10 V"), label = "{}_voltage"),"#,
        ),
        &extracted(&pool, &gains()),
    );
    assert_eq!(found.errors, Vec::new());
    let first: Vec<(&str, f64)> = found
        .measurements
        .iter()
        .filter(|m| m.test == "test_response")
        .take(3)
        .map(|m| (m.label.as_str(), m.value))
        .collect();
    // The first condition's gain is 3, the bias group's tail half of it.
    assert_eq!(
        first,
        [
            ("area", 0.25),
            ("ref_voltage", 0.375),
            ("tail_voltage", 1.5)
        ]
    );
}

fn recorded_at_least_gain(gain: f64) -> Measurement {
    Expectation::new(
        "gain",
        false,
        vec![(String::new(), Given::Quantity(q(gain, "V/V")))],
        EnumValue::default(),
    )
    .expect("an expectation")
    .at_least(&q(2.0, "V/V"))
    .expect("a limit")
    .record()
    .expect("a measurement")
}

#[test]
fn a_populations_statistics_are_the_expectation_cores() {
    let pool = pool();
    let gains = gains();
    let found = simple_report(TESTS, &extracted(&pool, &gains));
    let samples_of = sampled(&gains, "mismatch/0/gains", 3);
    let spread: Estimate = sigma(&samples_of).expect("a sigma");
    let limit = q(1.0, "V/V");
    let statistic = |estimate: Estimate| Given::Statistic(estimate.0);
    let expected = [
        recorded_at_most(
            "spread",
            statistic(spread.scaled(3.0).expect("scaled")),
            limit.clone(),
        ),
        recorded_at_most(
            "mean",
            statistic(
                mean(&samples_of)
                    .expect("a mean")
                    .minus(&q(5.0, "V/V"))
                    .expect("less")
                    .absolute()
                    .expect("its size"),
            ),
            limit.clone(),
        ),
        recorded_at_most(
            "half",
            statistic(
                mean(&samples_of)
                    .expect("a mean")
                    .negated()
                    .expect("negated")
                    .over(2.0)
                    .expect("halved"),
            ),
            limit,
        ),
    ];
    for (found, expected) in found.measurements[..3].iter().zip(expected) {
        let mut found = found.clone();
        found.test.clear();
        found.condition = MessageField::none();
        assert_eq!(found, expected);
    }
    // The gradients' worst, in the unit of the gains' differences over
    // the gradient's: of their normative unit, 1, as like units cancel, and
    // recorded in its limit's unit, (V/V)/(V/m), the same figure.
    let cases = sampled(&gains, "slopes/0/gains", 16);
    let (numbers, stated) = samples(&cases, "gradient_sensitivities").expect("numbers");
    let per = sensitivity(&numbers.try_into().expect("sixteen"), &stated)
        .expect("a sensitivity")
        .threshold;
    let slope = found.measurements.last().expect("the slope");
    assert_eq!(per.unit, "1/(V/m)");
    assert_eq!(slope.unit, "(V/V)/(V/m)");
    assert_eq!(slope.value, per.sensitivity.worst());
}

#[test]
fn a_refused_call_fails_its_condition_before_any_expectation() {
    let pool = pool();
    let mut responses = extracted(&pool, &gains());
    let refused = responses
        .responses
        .iter_mut()
        .find(|r| r.id == "response/1/gain/0")
        .expect("the call");
    refused.outcome = Some(protocol::response::Outcome::Error(
        "the type raised".to_string(),
    ));
    let found = simple_report(TESTS, &responses);
    let [error] = found.errors.as_slice() else {
        panic!("one error: {:?}", found.errors);
    };
    assert_eq!(error.test, "test_response");
    assert_eq!(error.message, "response/1/gain/0: the type raised");
    let condition = error.condition.as_option().expect("its condition");
    assert_eq!(condition.corner, "tt");
    assert_ne!(condition.vdd.as_option(), Some(&q(1.8, "V")));
    let responses_measured = found
        .measurements
        .iter()
        .filter(|m| m.test == "test_response")
        .count();
    assert_eq!(responses_measured, 6);
}

#[test]
fn a_response_of_no_gain_fails_its_check_in_db_and_stops_nothing() {
    // A gain of 0 V/V is -inf dB: held to a least gain, to a band about
    // 0 dB and, through a derived value, to a limit that converts a number,
    // it fails each, and every expectation after it records too. Composed
    // as the 0 that it is, times a gain or to a power, it is -inf still, and
    // fails alike.
    let tests = r#"
        "response": test(
            conditions = corners("tt", "ss") * supplies(1.0, 1.1, 1.2),
            measures = [gain := bench().gain],
            derived = [level := amplitude_db(gain.gain)],
            expect = [
                at_least(amplitude_db(gain.gain), q("6 dB"), label = "gain"),
                at_least(amplitude_db(gain.gain) * q("20 dB"), q("6 dB"), label = "cascade"),
                within(amplitude_db(gain.gain), q("0 dB"), factor = q("0.05 dB"), label = "passband"),
                at_least(level, amplitude_db(2), label = "level"),
                at_least(level ** 2, q("6 dB"), label = "squared"),
                at_most(power_db(gain.gain), q("80 dB"), label = "leak"),
            ],
        ),
"#;
    let pool = pool();
    let gains: BTreeMap<String, f64> = [0.0, 1.0, 2.0, 1000.0]
        .into_iter()
        .enumerate()
        .map(|(index, gain)| (format!("response/{index}/gain/0"), gain))
        .collect();
    let found = simple_report(tests, &extracted(&pool, &gains));
    assert_eq!(found.errors, Vec::new());
    let of = |label: &str| -> Vec<&Measurement> {
        found
            .measurements
            .iter()
            .filter(|m| m.label == label)
            .collect()
    };
    for label in ["gain", "cascade", "passband", "level", "squared", "leak"] {
        assert_eq!(of(label).len(), 4, "{label}");
    }
    for label in ["gain", "cascade", "passband", "level", "squared"] {
        let none = of(label)[0];
        assert_eq!(
            (none.value, none.unit.as_str(), none.passed),
            (f64::NEG_INFINITY, "dB", false),
            "{label}"
        );
    }
    assert_eq!(of("gain")[0].margin, f64::NEG_INFINITY);
    // No gain is under any most, as a gain of 0 is.
    let leak = of("leak")[0];
    assert_eq!((leak.value, leak.passed), (f64::NEG_INFINITY, true));
    // A gain of 1 is 0 dB, within the band, and one of 2 at the least that
    // `amplitude_db(2)`, a quantity in dB, gives.
    assert!(of("passband")[1].passed);
    let level = of("level")[2];
    let least = 20.0 * 2f64.log10();
    assert_eq!(level.limit.kind, Some(limit::Kind::AtLeast(least)));
    assert_eq!((level.value, level.unit.as_str()), (least, "dB"));
    assert!(level.passed);
}

/// The errors of `report` whose messages say `words`.
fn errors_saying<'r>(report: &'r SpecReport, words: &str) -> Vec<&'r str> {
    report
        .errors
        .iter()
        .map(|error| error.message.as_str())
        .filter(|message| message.contains(words))
        .collect()
}

#[test]
fn a_gain_over_a_dead_references_level_stops_in_a_reduction_over_conditions() {
    // At tt's capped supply the reference has no gain: a gain over its
    // level, -inf dB, is a division by 0, where their dB subtracted would
    // make that member +inf, which `greatest` would pick, passing however
    // far each other member falls short. The member gives no value, so its
    // group errs; ss's group is held as ever, and an ordering of the dead
    // level, `least`, takes it as it stands.
    let tests = r#"
        "response": test(
            conditions = corners("tt", "ss") * supplies(1.0, 1.1, 1.2),
            measures = [out := bench().gain, ref := bench().gain],
            expect = [
                at_most(least(amplitude_db(ref.gain), over = "supply", per = "corner"), q("0 dB"), label = "quietest"),
                at_least(greatest(amplitude_db(out.gain) / amplitude_db(ref.gain), over = "supply", per = "corner"), q("6 dB"), label = "isolation"),
            ],
        ),
"#;
    let pool = pool();
    let gains: BTreeMap<String, f64> = (0..4)
        .flat_map(|index| {
            let reference = if index == 1 { 0.0 } else { 1.0 };
            [
                (format!("response/{index}/out/0"), 1.0),
                (format!("response/{index}/ref/0"), reference),
            ]
        })
        .collect();
    assert_eq!(checker_diagnostics(tests), Vec::<String>::new());
    let found = simple_report(tests, &extracted(&pool, &gains));
    let refused = errors_saying(&found, "a division by 0");
    assert_eq!(refused.len(), 1, "{:?}", found.errors);
    assert!(
        refused[0].contains("greatest(...) over supply"),
        "{refused:?}"
    );
    let isolation = labelled(&found, "isolation");
    assert_eq!(isolation.len(), 1, "{isolation:?}");
    assert_eq!((isolation[0].value, isolation[0].passed), (0.0, false));
    let quietest: Vec<(f64, bool)> = labelled(&found, "quietest")
        .iter()
        .map(|m| (m.value, m.passed))
        .collect();
    assert_eq!(quietest, [(f64::NEG_INFINITY, true), (0.0, true)]);
}

#[test]
fn a_zero_ratio_member_is_the_least_of_a_collection() {
    // The errors less 1 V, over 1 V: ratios of 0, 1 and 2, of which the
    // first is -inf dB, which the least of them takes as it stands.
    let tests = r#"
        "least": test(
            measures = [gain := bench().gain],
            expect = [at_most(least(amplitude_db((gain.errors - q("1 V")) / q("1 V"))), q("0 dB"), label = "least")],
        ),
"#;
    let pool = pool();
    let gains: BTreeMap<String, f64> = [("least/0/gain/0".to_string(), 1.0)].into();
    assert_eq!(checker_diagnostics(tests), Vec::<String>::new());
    let found = simple_report(tests, &extracted(&pool, &gains));
    assert_eq!(found.errors, Vec::new());
    let least = labelled(&found, "least");
    assert_eq!(least.len(), 1);
    assert_eq!((least[0].value, least[0].passed), (f64::NEG_INFINITY, true));
}

/// The static checker's diagnostics of the runner tests' spec of `tests`,
/// against the schema that the run reads it by.
fn checker_diagnostics(tests: &str) -> Vec<String> {
    use crate::tests::{PARAMETERS, REQUIREMENTS, descriptors};
    let schema = spec_format::Schema::new(
        descriptors(),
        PARAMETERS,
        REQUIREMENTS,
        "ledare.Condition",
        vec![probe(false)],
        &["inp", "out", "vdd", "vss"].map(String::from),
    )
    .expect("the runner tests' schema");
    spec_format::check(&bench(), &spec(tests), &schema)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn a_gain_over_a_dead_references_stops_instead_of_passing() {
    // A gain in dB over a reference's of no gain, -inf dB, is a division by
    // 0, refused as a linear one is, where their dB subtracted would be
    // +inf, over any floor: the test stops at that condition and records
    // the others, where the reference has a gain.
    let tests = r#"
        "response": test(
            conditions = corners("tt", "ss") * supplies(1.0, 1.1, 1.2),
            measures = [gain := bench().gain],
            expect = [
                at_least(amplitude_db(q("10 V/V")) / amplitude_db(gain.gain), q("6 dB"), label = "over_reference"),
            ],
        ),
"#;
    assert_eq!(checker_diagnostics(tests), Vec::<String>::new());
    let pool = pool();
    let gains: BTreeMap<String, f64> = [0.0, 1.0, 2.0, 1000.0]
        .into_iter()
        .enumerate()
        .map(|(index, gain)| (format!("response/{index}/gain/0"), gain))
        .collect();
    let found = simple_report(tests, &extracted(&pool, &gains));
    let [error] = found.errors.as_slice() else {
        panic!("one error: {:?}", found.errors);
    };
    assert!(
        error.message.contains("a division by 0"),
        "{}",
        error.message
    );
    let recorded: Vec<&Measurement> = found
        .measurements
        .iter()
        .filter(|m| m.label == "over_reference")
        .collect();
    assert!(recorded.iter().all(|m| m.value.is_finite()), "{recorded:?}");
    assert!(!recorded.iter().any(|m| m.value == f64::INFINITY));
}

#[test]
fn a_density_of_zero_is_minus_infinity_of_its_level_in_a_value_and_a_collection() {
    // A noise density of 0 W/Hz is -inf dBm/Hz, under any most, which a
    // value held to a limit takes as it stands, as a level's -inf, and
    // which the least of several orders as the least.
    let tests = r#"
        "noise": test(
            measures = [noise := bench().gain],
            expect = [
                at_most(to(noise.density, "dBm/Hz"), q("-120 dBm/Hz"), label = "noise"),
                at_most(least(to(noise.densities, "dBm/Hz")), q("-120 dBm/Hz"), label = "quietest"),
                at_most(greatest(to(noise.densities, "dBm/Hz")), q("-120 dBm/Hz"), label = "noisiest"),
            ],
        ),
"#;
    assert_eq!(checker_diagnostics(tests), Vec::<String>::new());
    let pool = pool();
    let fields = vec![
        ("gain", quantity(&pool, 1.0, "V/V")),
        ("density", quantity(&pool, 0.0, "W/Hz")),
        (
            "densities",
            Field::List(vec![
                quantity(&pool, 0.0, "W/Hz"),
                quantity(&pool, 1e-17, "W/Hz"),
            ]),
        ),
    ];
    let responses = protocol::Responses {
        responses: vec![protocol::Response {
            id: "noise/0/noise/0".to_string(),
            outcome: Some(protocol::response::Outcome::Result(Box::new(
                protocol::Packed {
                    type_name: RESULT.to_string(),
                    payload: message(&pool, RESULT, fields).encode_to_vec(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = simple_report(tests, &responses);
    assert_eq!(found.errors, Vec::new());
    let held = |label: &str| -> (f64, String, bool) {
        let [measurement] = labelled(&found, label)[..] else {
            panic!("one {label}: {:?}", found.measurements);
        };
        (
            measurement.value,
            measurement.unit.clone(),
            measurement.passed,
        )
    };
    assert_eq!(
        held("noise"),
        (f64::NEG_INFINITY, "dBm/Hz".to_string(), true)
    );
    assert_eq!(
        held("quietest"),
        (f64::NEG_INFINITY, "dBm/Hz".to_string(), true)
    );
    let (noisiest, unit, passed) = held("noisiest");
    assert!((noisiest + 140.0).abs() < 1e-9, "{noisiest}");
    assert_eq!((unit.as_str(), passed), ("dBm/Hz", true));
}

/// A call's result of the tests' type of `fields` alone.
fn result_of(
    pool: &Arc<DescriptorPool>,
    id: &str,
    fields: Vec<(&str, Field)>,
) -> protocol::Response {
    protocol::Response {
        id: id.to_string(),
        outcome: Some(protocol::response::Outcome::Result(Box::new(
            protocol::Packed {
                type_name: RESULT.to_string(),
                payload: message(pool, RESULT, fields).encode_to_vec(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

#[test]
fn a_slopes_minus_infinity_is_no_least_of_a_collection_or_over_conditions() {
    // A slope of -inf dB/K is no level of 0, so neither the least of a
    // collection nor the least over the test's conditions takes it, where
    // it would pass under every most: each reduction errs, naming it.
    let tests = r#"
        "collection": test(
            conditions = supplies(1.0, 1.2),
            measures = [response := bench().gain],
            expect = [at_most(least(response.slopes), q("0 dB/K"), label = "collection")],
        ),
        "over": test(
            conditions = supplies(1.0, 1.2),
            measures = [response := bench().gain],
            expect = [at_most(least(response.slope, over = "supply"), q("0 dB/%"), label = "over")],
        ),
"#;
    assert_eq!(checker_diagnostics(tests), Vec::<String>::new());
    let pool = pool();
    let at = |test: &str, index: usize, slope: f64| {
        result_of(
            &pool,
            &format!("{test}/{index}/response/0"),
            vec![
                ("gain", quantity(&pool, 1.0, "V/V")),
                ("slope", quantity(&pool, slope, "dB/%")),
                (
                    "slopes",
                    Field::List(vec![
                        quantity(&pool, slope, "dB/K"),
                        quantity(&pool, 0.5, "dB/K"),
                    ]),
                ),
            ],
        )
    };
    let responses = protocol::Responses {
        responses: ["collection", "over"]
            .into_iter()
            .flat_map(|test| [at(test, 0, -0.5), at(test, 1, f64::NEG_INFINITY)])
            .collect(),
        ..Default::default()
    };
    let found = simple_report(tests, &responses);
    for label in ["collection", "over"] {
        assert!(
            labelled(&found, label).iter().all(|m| m.value.is_finite()),
            "{label}: {:?}",
            found.measurements
        );
    }
    assert!(
        labelled(&found, "over").is_empty(),
        "{:?}",
        found.measurements
    );
    let refused = errors_saying(&found, "-inf dB/");
    assert!(
        refused.iter().any(|r| r.contains("dB/K")) && refused.iter().any(|r| r.contains("dB/%")),
        "{:?}",
        found.errors
    );
}

#[test]
fn a_reduction_of_each_sample_orders_a_gain_of_none_at_one_point() {
    // A sample's gain of none at one supply is -inf dB there, which its
    // greatest over the supplies only orders: of gains 0 and 2 it is 2 as a
    // ratio. The mean of the samples' greatest is held as any statistic is,
    // by the checker and by the run.
    let tests = r#"
        "mc": test(
            conditions = supplies(1.0, 1.2),
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            derived = [top := greatest(amplitude_db(gains.gain), over = "supply")],
            expect = [at_most(mean(amplitude_ratio(top)), q("10 1"), label = "top")],
        ),
"#;
    assert_eq!(checker_diagnostics(tests), Vec::<String>::new());
    let pool = pool();
    let gains: BTreeMap<String, f64> = [(0.0, 2.0), (1.0, 1.0), (3.0, 1.5)]
        .into_iter()
        .enumerate()
        .flat_map(|(sample, (low, high))| {
            [
                (format!("mc/0/gains/{sample}"), low),
                (format!("mc/1/gains/{sample}"), high),
            ]
        })
        .collect();
    let found = simple_report(tests, &extracted(&pool, &gains));
    assert_eq!(found.errors, Vec::new());
    let [top] = labelled(&found, "top")[..] else {
        panic!("one mean: {:?}", found.measurements);
    };
    // The mean of the samples' greatest, 2, 1 and 3, as ratios; its bound
    // is what the limit checks.
    let sampled = top.sampled.as_option().expect("a statistic's record");
    assert!(
        (sampled.estimate - 2.0).abs() < 1e-12,
        "{}",
        sampled.estimate
    );
    assert_eq!(sampled.samples, 3);
    assert!(top.passed);
    // A member that is no number still fails the group, naming the sample.
    let mut nan = gains.clone();
    nan.insert("mc/0/gains/1".to_string(), f64::NAN);
    let found = simple_report(tests, &extracted(&pool, &nan));
    assert!(labelled(&found, "top").is_empty());
    assert_eq!(
        errors_saying(&found, "is no number of sample 1").len(),
        1,
        "{:?}",
        found.errors
    );
}

#[test]
fn an_inverse_conversion_gives_no_infinity_of_a_finite_level_in_a_reduction() {
    // A gain 7000 dB up is a ratio past the doubles' range, which the
    // reduction's members would carry as +inf, over any least.
    let tests = r#"
        "response": test(
            conditions = supplies(1.0, 1.2),
            measures = [gain := bench().gain],
            expect = [
                at_least(
                    greatest(amplitude_ratio(amplitude_db(gain.gain) * q("7000 dB")), over = "supply"),
                    q("1 1"),
                    label = "huge",
                ),
            ],
        ),
"#;
    assert_eq!(checker_diagnostics(tests), Vec::<String>::new());
    let pool = pool();
    let gains: BTreeMap<String, f64> = [("response/0/gain/0", 1.0), ("response/1/gain/0", 2.0)]
        .into_iter()
        .map(|(id, gain)| (id.to_string(), gain))
        .collect();
    let found = simple_report(tests, &extracted(&pool, &gains));
    assert!(
        labelled(&found, "huge").is_empty(),
        "{:?}",
        found.measurements
    );
    assert_eq!(
        errors_saying(&found, "its ratio is past the doubles' range").len(),
        1,
        "{:?}",
        found.errors
    );
}

#[test]
fn an_unset_figure_records_its_error_after_the_measurements_before_it() {
    let pool = pool();
    let mut responses = extracted(&pool, &gains());
    let unset = responses
        .responses
        .iter_mut()
        .find(|r| r.id == "response/0/gain/0")
        .expect("the call");
    *unset = result(&pool, "response/0/gain/0", None);
    let found = simple_report(TESTS, &responses);
    let [error] = found.errors.as_slice() else {
        panic!("one error: {:?}", found.errors);
    };
    assert_eq!(error.test, "test_response");
    assert_eq!(error.label, "gain");
    assert_eq!(error.expectation, Some(1));
    assert!(
        error
            .message
            .contains("gain.gain isn't set, which an expression reads"),
        "{}",
        error.message
    );
    let first: Vec<&str> = found
        .measurements
        .iter()
        .filter(|m| m.test == "test_response")
        .map(|m| m.label.as_str())
        .take(2)
        .collect();
    // The first condition's area, then the second condition's.
    assert_eq!(first, ["area", "area"]);
}

#[test]
fn a_spec_s_formulas_report_as_their_expressions_in_place() {
    // A product of conditions, a limit, a number that scales a statistic
    // and a limit of the gradient that every spec assumes, as formulas and
    // in place: one report, to the byte.
    let in_place = TESTS.replace(
        "q(\"1 (V/V)/(V/m)\")",
        "q(\"1 V/V\") / process().threshold_gradient",
    );
    let read = in_place
        .replace("corners(\"tt\", \"ss\") * supplies(1.0, 1.1, 1.2)", "pvt")
        .replace("q(\"1 um^2\")", "most")
        .replace("3 * sigma", "three * sigma")
        .replace("q(\"1 V/V\") / process().threshold_gradient", "per");
    let formulas = "pvt = corners(\"tt\", \"ss\") * supplies(1.0, 1.1, 1.2)\nmost = q(\"1 um^2\")\nthree = 3\nper = q(\"1 V/V\") / process().threshold_gradient\n";
    let text = format!("{formulas}{}", crate::tests::spec_text(&read));
    let spec = spec_format::read_spec(&text).expect("the spec reads");
    assert_eq!(spec.formulas.len(), 4);
    let pool = pool();
    let responses = extracted(&pool, &gains());
    let block = BlockUnderTest {
        threshold_gradient: MessageField::some(q(2e-3, "V/m")),
        ..reported()
    };
    let written = |spec: &spec_format::model::Spec| {
        report_of(
            spec,
            &responses,
            &block,
            &Preparation::default(),
            no_stages(),
            Shard::WHOLE,
        )
        .expect("a report")
    };
    let found = written(&spec);
    assert_eq!(found, written(&crate::tests::spec(&in_place)));
    assert!(found.errors.is_empty(), "{:?}", found.errors);
    assert_eq!(found.measurements.len(), 4 * 2 + 3 + 1);
}

/// A spec that measures nothing is reported on no calls, as any other:
/// its tests read the block's layout alone (decisions/specs.md, "A spec of
/// data that measures nothing plans no simulation, ...").
#[test]
fn a_spec_that_measures_nothing_is_reported_on_no_calls() {
    let found = simple_report(
        r#""area": test(expect = [at_most(layout().area, q("1 um^2"), label = "area")]),"#,
        &protocol::Responses::default(),
    );
    assert_eq!(found.errors, Vec::new());
    let recorded: Vec<(&str, &str, bool)> = found
        .measurements
        .iter()
        .map(|m| (m.test.as_str(), m.label.as_str(), m.passed))
        .collect();
    assert_eq!(recorded, [("test_area", "area", true)]);
    assert_eq!(found.measurements[0].value, 0.25);
}

#[test]
fn a_test_that_states_no_expectation_records_so() {
    let pool = pool();
    let messages = messages(&pool);
    let block = reported();
    let responses = protocol::Responses::default();
    let expected = ExpectedResults::default();
    let extracted = Extracted::new(pool, &expected, &responses).expect("extractions");
    let formulas = crate::tests::no_formulas();
    let evaluation = Evaluation {
        spec_file: "test.spec",
        formulas: &formulas,
        messages: &messages,
        block: &block,
        extracted: &extracted,
        typed: &crate::evaluation::UNTYPED,
    };
    let test = Test {
        name: "none".to_string(),
        ..Default::default()
    };
    let found = evaluation.test(&test, 0, &Condition::default(), 1.8);
    assert_eq!(found.measurements, Vec::new());
    assert_eq!(
        found.errors,
        [crate::evaluation::RecordedError {
            message: "made no expectations".to_string(),
            label: String::new(),
            expectation: None,
        }]
    );
    // A block without a layout has no area.
    let unlaid = BlockUnderTest {
        area: MessageField::none(),
        ..reported()
    };
    let found = written_report(
        r#""area": test(expect = [at_most(layout().area, q("1 m^2"), label = "area")]),"#,
        &protocol::Responses::default(),
        &unlaid,
        &Preparation::default(),
        no_stages(),
    )
    .expect("a report");
    assert!(
        found.errors[0].message.contains("has no layout cells"),
        "{}",
        found.errors[0].message
    );
}

/// The tests' PDK with a source for each figure that caps the supply,
/// `figures`' own, else the answer's, of the kind of a device's life.
fn sourced(figures: [(f64, &str); 3]) -> Pdk {
    let mut found = pdk();
    let signoff = found.signoff.get_or_insert_default();
    let answer = signoff.voltages.get_or_insert_default();
    answer.source = "the manual".to_string();
    let Some(voltages::Answer::Limits(limits)) = &mut answer.answer else {
        panic!("limits");
    };
    limits.kind = EnumValue::from(Kind::RELIABILITY);
    let figure = |(volts, source): (f64, &str)| VoltageFigure {
        figure: Some(voltage_figure::Figure::AtMost(Box::new(q(volts, "V")))),
        source: source.to_string(),
        ..Default::default()
    };
    let nmos = limits.mosfets[0].nmos.get_or_insert_default();
    nmos.gate_source = MessageField::some(figure(figures[0]));
    nmos.drain_source = MessageField::some(figure(figures[1]));
    let pmos = limits.mosfets[0].pmos.get_or_insert_default();
    pmos.reverse_bias = MessageField::some(figure(figures[2]));
    found
}

#[test]
fn the_supply_cap_names_its_kind_its_sources_and_the_tests_that_state_more() {
    let pool = pool();
    let block = BlockUnderTest {
        pdk: MessageField::some(sourced([(1.98, "a"), (1.95, "b"), (1.95, "")])),
        ..reported()
    };
    let found = written_report(
        TESTS,
        &extracted(&pool, &gains()),
        &block,
        &Preparation::default(),
        no_stages(),
    )
    .expect("a report");
    let cap = found.supply_cap.as_option().expect("a cap");
    assert_eq!(cap.device_class, "core");
    assert_eq!((cap.nominal, cap.highest), (1.8, 1.95));
    assert_eq!(cap.scale, 1.95 / 1.8);
    assert_eq!(cap.kind, EnumValue::from(Kind::RELIABILITY));
    assert_eq!(cap.source, "b; the manual");
    let capped: Vec<(&str, &[f64])> = cap
        .capped
        .iter()
        .map(|c| (c.test.as_str(), c.stated.as_slice()))
        .collect();
    assert_eq!(capped, [("test_response", [1.1, 1.2].as_slice())]);
    assert!(cap.capped_measurements.is_empty());
}

#[test]
fn the_supply_cap_reports_capped_measurement_instances_and_ignores_uncapped_ones() {
    let pool = pool();
    let custom_bench = spec_format::read_bench(&BENCH.replace(
        "\"grounded\": probe(follower, output = net(\"vss\")),",
        r#""grounded": probe(follower, output = net("vss")),
        "high_gain": probe(
            follower,
            output = net("out"),
            at = pvt(corner = "tt", temperature = 27, supply = 1.2),
        ),
        "at_cap_gain": probe(
            follower,
            output = net("out"),
            at = pvt(corner = "tt", temperature = 27, supply = 1.0833333333333333),
        ),
        "corner_only": probe(
            follower,
            output = net("out"),
            at = pvt(corner = "ss"),
        ),
        "unused_high": probe(
            follower,
            output = net("out"),
            at = pvt(supply = 1.3),
        ),
        "deferred_high": probe(
            follower,
            output = net("out"),
            at = pvt(supply = 1.25),
        ),"#,
    ))
    .expect("custom bench reads");
    let custom_spec = spec(
        r#"
        "nominal_only": test(
            conditions = corners("tt"),
            measures = [
                a := bench().high_gain,
                b := bench().high_gain,
                exact := bench().at_cap_gain,
                low := bench().nominal_gain,
                corner := bench().corner_only,
            ],
            expect = [at_least(a.gain, q("1 V/V"), label = "gain")],
        ),
        "also_high": test(
            conditions = corners("tt") * supplies(1.0, 1.1),
            measures = [hi := bench().high_gain],
            expect = [at_least(hi.gain, q("1 V/V"), label = "gain")],
        ),
        "slopes": test(
            measures = [grad := gradients(bench().deferred_high)],
            expect = [at_most(threshold_sensitivity(grad.gain), q("1 m"), label = "slope")],
        ),
"#,
    );
    let block = BlockUnderTest {
        pdk: MessageField::some(sourced([(1.98, "a"), (1.95, "b"), (1.95, "")])),
        ..reported()
    };
    let responses = extracted(&pool, &BTreeMap::new());
    // Before layout (defers_layout = true): `slopes` is deferred, so
    // `deferred_high` and `unused_high` are not reported; `at_cap_gain`,
    // `nominal_gain`, and `corner_only` are not above the cap; `high_gain`
    // is reported once with both running tests that measure it.
    let before = deferring_report_with_bench(
        &custom_bench,
        &custom_spec,
        &responses,
        &block,
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
        true,
    )
    .expect("pre-layout report");
    let cap = before.supply_cap.as_option().expect("a cap");
    assert_eq!(cap.highest, 1.95);
    assert_eq!(cap.scale, 1.95 / 1.8);
    let capped_tests: Vec<(&str, &[f64])> = cap
        .capped
        .iter()
        .map(|c| (c.test.as_str(), c.stated.as_slice()))
        .collect();
    assert_eq!(capped_tests, [("test_also_high", [1.1].as_slice())]);
    let capped_instances: Vec<(&str, Vec<&str>, f64)> = cap
        .capped_measurements
        .iter()
        .map(|m| {
            (
                m.instance.as_str(),
                m.tests.iter().map(String::as_str).collect(),
                m.stated,
            )
        })
        .collect();
    assert_eq!(
        capped_instances,
        [(
            "high_gain",
            vec!["test_also_high", "test_nominal_only"],
            1.2
        )]
    );
    // After layout (defers_layout = false): `slopes` runs, so `deferred_high`
    // is reported beside `high_gain`, in instance name order; `unused_high`
    // stays unreported.
    let after = deferring_report_with_bench(
        &custom_bench,
        &custom_spec,
        &responses,
        &block,
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
        false,
    )
    .expect("post-layout report");
    let after_instances: Vec<(&str, Vec<&str>, f64)> = after
        .supply_cap
        .as_option()
        .expect("a cap")
        .capped_measurements
        .iter()
        .map(|m| {
            (
                m.instance.as_str(),
                m.tests.iter().map(String::as_str).collect(),
                m.stated,
            )
        })
        .collect();
    assert_eq!(
        after_instances,
        [
            ("deferred_high", vec!["test_slopes"], 1.25),
            (
                "high_gain",
                vec!["test_also_high", "test_nominal_only"],
                1.2
            ),
        ]
    );
    // When only a measurement instance is capped (no test conditions above
    // cap), `capped` is empty and `capped_measurements` still records it.
    let instance_only_spec = spec(
        r#"
        "nominal_only": test(
            conditions = corners("tt"),
            measures = [a := bench().high_gain],
            expect = [at_least(a.gain, q("1 V/V"), label = "gain")],
        ),
"#,
    );
    let instance_only = deferring_report_with_bench(
        &custom_bench,
        &instance_only_spec,
        &responses,
        &block,
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
        false,
    )
    .expect("instance-only report");
    let cap = instance_only.supply_cap.as_option().expect("a cap");
    assert!(cap.capped.is_empty());
    assert_eq!(cap.capped_measurements.len(), 1);
    assert_eq!(cap.capped_measurements[0].instance, "high_gain");
    assert_eq!(cap.capped_measurements[0].tests, ["test_nominal_only"]);
    assert_eq!(cap.capped_measurements[0].stated, 1.2);
}

/// A session of a simulation whose lowering found `estimates` and `added`
/// (`Located`).
fn session(estimates: &[&str], added: &[&str]) -> Session {
    Session {
        estimates: estimates.iter().map(|s| s.to_string()).collect(),
        added: added.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

/// A directory of the test's own.
fn scratch(name: &str) -> PathBuf {
    let base: PathBuf =
        std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), Into::into);
    let path = base.join(format!("report_tests-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path
}

/// A plan of `invocations`, each its id and its simulations' sessions,
/// every one simulated in one stage, an operating point each, and that
/// stage's pool, in the test's directory `name`.
fn simulated_plan(name: &str, invocations: Vec<(&str, Vec<Session>)>) -> (Preparation, Stages) {
    let mut plan = Preparation::default();
    let mut planned = Vec::new();
    let mut sessions = Vec::new();
    for (id, own) in invocations {
        let first = u32::try_from(planned.len()).expect("a test's simulations");
        let count = u32::try_from(own.len()).expect("a test's simulations");
        for found in own {
            planned.push((id, Default::default(), simulation(&[op()], &[])));
            sessions.push(found);
        }
        plan.invocations.push(PreparedInvocation {
            id: id.to_string(),
            complete: true,
            history: vec![Simulated {
                stage: 0,
                simulations: (first..first + count).collect(),
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    let mut pool = Pool::new(&scratch(name));
    pool.stage(simulations(&planned), sessions);
    (plan, pool.stages())
}

fn chosen(estimate: &str, cell: &str, declined: bool, own: f64) -> ChosenMismatch {
    ChosenMismatch {
        estimate: estimate.to_string(),
        phrase: format!("{estimate}'s mismatch"),
        cell: cell.to_string(),
        coefficient_percent_um: 2.0,
        declined,
        own_percent_um: own,
        ..Default::default()
    }
}

/// The tests' PDK with resistor and capacitor classes.
fn classed() -> Pdk {
    Pdk {
        resistor_classes: vec![
            ResistorClass {
                name: "rpoly".to_string(),
                cell: "RES_A".to_string(),
                ..Default::default()
            },
            ResistorClass {
                name: "rdiff".to_string(),
                cell: "res_b".to_string(),
                ..Default::default()
            },
        ],
        capacitor_classes: vec![CapacitorClass {
            name: "mim".to_string(),
            cell: "cap_c".to_string(),
            ..Default::default()
        }],
        ..pdk()
    }
}

/// What the tests' PDK's simulator states, with a cell whose mismatch its
/// models add.
fn classed_facts() -> SimulatorFacts {
    SimulatorFacts {
        added: vec![Added {
            cell: "cap_c".to_string(),
            coefficient: MessageField::some(q(1.0, "%*um")),
            ..Default::default()
        }],
        mismatch_cells: vec!["cap_c".to_string()],
        ..Default::default()
    }
}

#[test]
fn the_chosen_mismatches_are_those_that_samples_deal_or_the_block_chooses() {
    let pool = pool();
    let (plan, stages) = simulated_plan(
        "chosen",
        vec![
            ("mismatch/0/gains/0", vec![session(&["est_a"], &["cap_c"])]),
            ("response/0/gain/0", vec![session(&["est_a"], &[])]),
        ],
    );
    let block = BlockUnderTest {
        pdk: MessageField::some(classed()),
        facts: MessageField::some(classed_facts()),
        mismatches: vec![
            chosen("est_a", "res_a", false, 0.0),
            chosen("est_b", "res_b", true, 0.0),
            chosen("est_c", "res_c", false, 0.0),
            chosen("est_d", "res_b", false, 3.0),
        ],
        ..reported()
    };
    let found = written_report(TESTS, &extracted(&pool, &gains()), &block, &plan, stages)
        .expect("a report");
    let records: Vec<(&str, &str, &str, Vec<&str>)> = found
        .chosen
        .iter()
        .map(|c| {
            (
                c.estimate.as_str(),
                c.device_class.as_str(),
                c.cell.as_str(),
                c.tests.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        records,
        [
            (
                "est_a",
                "rpoly",
                "res_a",
                vec!["test_mismatch", "test_response"]
            ),
            ("est_b", "rdiff", "res_b", vec![]),
            ("est_d", "rdiff", "res_b", vec![]),
            ("", "mim", "cap_c", vec!["test_mismatch"]),
        ]
    );
    assert_eq!(found.chosen[0].phrase, "est_a's mismatch");
    assert_eq!(found.chosen[3].coefficient_percent_um, 1.0);
    // A dealt estimate of a cell of no class fails the report, as
    // `_device_class` raises.
    let unclassed = BlockUnderTest {
        mismatches: vec![chosen("est_a", "res_z", false, 0.0)],
        ..block
    };
    let (plan, stages) = simulated_plan(
        "unclassed",
        vec![
            ("mismatch/0/gains/0", vec![session(&["est_a"], &["cap_c"])]),
            ("response/0/gain/0", vec![session(&["est_a"], &[])]),
        ],
    );
    let why = written_report(
        TESTS,
        &extracted(&pool, &gains()),
        &unclassed,
        &plan,
        stages,
    )
    .expect_err("no class");
    assert_eq!(why, "test has no resistor or capacitor class of res_z");
}

/// What a member's netlist states of `fingers` extracted MOSFET instances,
/// each scaled at `scale`, as its compile program writes it
/// (`Member.netlisted`).
fn netlisted(fingers: u64, scale: f64) -> Record {
    Record {
        counts: vec![
            Count {
                name: "instances".to_string(),
                count: fingers,
                ..Default::default()
            },
            Count {
                name: "scaled".to_string(),
                count: fingers,
                ..Default::default()
            },
        ],
        values: vec![Values {
            name: "scale".to_string(),
            values: vec![q(scale, "1")],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// What a seed's read-back found: `fingers` instances, each a finger, at
/// `scale`, and `found`'s problems.
fn read_back(fingers: u64, scale: f64, found: &[&str]) -> Record {
    Record {
        counts: vec![
            Count {
                name: "fingers".to_string(),
                count: fingers,
                ..Default::default()
            },
            Count {
                name: "instances".to_string(),
                count: fingers,
                ..Default::default()
            },
        ],
        values: vec![Values {
            name: "scale".to_string(),
            values: vec![q(scale, "1")],
            ..Default::default()
        }],
        ..problems(found)
    }
}

#[test]
fn what_sessions_simulated_and_read_back_counts_each_session_once() {
    let pool = pool();
    // A member at the estimate's scale, which two invocations share, and
    // a sample's, whose read-back found 12 problems at another scale.
    let shared = || Session {
        key: Some("d1".to_string()),
        netlisted: Some(netlisted(2, 1.0)),
        whole: Some(Record::default()),
        seeded: Some(read_back(2, 1.0, &[])),
        ..Default::default()
    };
    let twelve: Vec<String> = (0..12)
        .map(|n| format!("seed 3: m.x{n} (nfet.3): delvto"))
        .collect();
    let twelve: Vec<&str> = twelve.iter().map(String::as_str).collect();
    let (plan, stages) = simulated_plan(
        "read_back",
        vec![
            ("response/0/gain/0", vec![shared()]),
            ("response/1/gain/0", vec![shared()]),
            (
                "mismatch/0/gains/0",
                vec![Session {
                    key: Some("d2".to_string()),
                    set: Some("mismatch".to_string()),
                    seed: 3,
                    netlisted: Some(netlisted(6, 1.0)),
                    whole: Some(Record::default()),
                    seeded: Some(read_back(6, 0.5, &twelve)),
                    ..Default::default()
                }],
            ),
        ],
    );
    let mut block = reported();
    block.report.get_or_insert_default().stressed = vec![ChosenStress {
        estimate: "stress".to_string(),
        fingers: 8,
        ..Default::default()
    }];
    let found = written_report(TESTS, &extracted(&pool, &gains()), &block, &plan, stages)
        .expect("a report");
    let [recorded] = found.stressed.as_slice() else {
        panic!("one estimate");
    };
    assert_eq!(recorded.fingers, 8);
    assert_eq!(
        (recorded.sessions, recorded.instances, recorded.scaled),
        (2, 8, 8)
    );
    assert_eq!(recorded.scales, [1.0]);
    assert_eq!(recorded.read_back_sessions, 2);
    // The sample's fingers read once, though read twice.
    assert_eq!(
        (recorded.read_back_instances, recorded.read_back_fingers),
        (8, 8)
    );
    assert_eq!(recorded.read_back_scales, [0.5, 1.0]);
    assert_eq!(recorded.read_back_problems.len(), 11);
    assert_eq!(
        recorded.read_back_problems[0],
        "session d2: seed 3: m.x0 (nfet.3): delvto"
    );
    assert_eq!(recorded.read_back_problems[10], "and 2 more");
}

#[test]
fn an_extraction_of_another_type_or_twice_is_refused() {
    let pool = pool();
    let expected = ExpectedResults::new(&spec(TESTS), &bench(), &[probe(false)]);
    let mut responses = extracted(&pool, &gains());
    responses.responses.push(responses.responses[0].clone());
    let twice = Extracted::new(pool.clone(), &expected, &responses).err();
    assert_eq!(
        twice.as_deref(),
        Some("mismatch/0/gains/0 is extracted twice")
    );
    let mut custom = ExpectedResults::default();
    custom.insert(
        "x",
        "y",
        DeclaredResult {
            type_name: "probe".to_string(),
            result: RESULT.to_string(),
        },
    );
    let mut other = result(&pool, "x/0/y/0", Some(1.0));
    if let Some(protocol::response::Outcome::Result(packed)) = &mut other.outcome {
        packed.type_name = "test.Other".to_string();
    }
    let extracted = Extracted::new(
        pool,
        &custom,
        &protocol::Responses {
            responses: vec![other],
            ..Default::default()
        },
    )
    .expect("refused result is stored per call");
    assert_eq!(
        extracted.refusal("x/0/y/0").as_deref(),
        Some(
            "y (probe): extracted a test.Other, not its declared result ledare.runner_test.ProbeResult"
        )
    );
}

/// Each case of ledare/spec/dut's `chosen_records`: what the block under
/// test's Python wrote of gf180mcuD's estimates, and the plan as the
/// runner's ids name its tests.
fn chosen_cases() -> Vec<(
    BlockUnderTest,
    Preparation,
    index_rust_proto::ledare::sim::Compiled,
)> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let paths = std::env::var("CHOSEN_RECORDS").expect("the records' paths");
    let file = |name: &str| {
        let path = paths
            .split_whitespace()
            .find(|path| path.ends_with(&format!("/{name}")))
            .unwrap_or_else(|| panic!("{name} is a record"));
        let found = runfiles.rlocation(path).expect("in the runfiles");
        std::fs::read(found).expect("the record")
    };
    (0..3)
        .map(|case| {
            let block = BlockUnderTest::decode_from_slice(&file(&format!("block_{case}.binpb")))
                .expect("a block");
            let plan = Preparation::decode_from_slice(&file(&format!("plan_{case}.binpb")))
                .expect("a plan");
            let compiled = index_rust_proto::ledare::sim::Compiled::decode_from_slice(&file(
                &format!("compiled_{case}.binpb"),
            ))
            .expect("an index");
            (block, plan, compiled)
        })
        .collect()
}

/// gf180mcuD's estimate of its poly resistor's mismatch, as a report
/// records it, with the tests whose samples rest on it.
fn resistor_record(tests: &[&str], declined: bool, own: f64) -> ChosenMismatch {
    ChosenMismatch {
        estimate: "estimated_resistor_mismatch".to_string(),
        phrase: "resistor mismatch".to_string(),
        firmness: "Ledare's estimate".to_string(),
        estimated: "Ledare's estimated".to_string(),
        basis: "another PDK's figure".to_string(),
        source: "SKY130's res_high_po and res_xhigh_po".to_string(),
        missing: "GF's model document gives ppolyf_u_1k no local statistical model \
                  (table 1.4.4), and its models draw no mismatch of it"
            .to_string(),
        device_class: "poly_high".to_string(),
        cell: "ppolyf_u_1k".to_string(),
        coefficient_percent_um: 3.47,
        tests: tests.iter().map(|test| test.to_string()).collect(),
        declined,
        own_percent_um: own,
        ..Default::default()
    }
}

/// What the runner records of gf180mcuD's estimates in each case, as the
/// Python check recorded them when it went, written down then: the
/// estimate dealt by two tests' samples, with the tests as a report names
/// them, and the MIM capacitor's added mismatch by one's; the estimate
/// declined, and overridden, though no sample has a unit of it.
#[test]
fn the_chosen_mismatches_are_these_records_of_the_same_plan() {
    let expected = [
        vec![
            resistor_record(&["test_matching", "test_mismatch"], false, 0.0),
            ChosenMismatch {
                device_class: "mim".to_string(),
                cell: "cap_mim_2f0fF".to_string(),
                coefficient_percent_um: 5.27,
                tests: vec!["test_mismatch".to_string()],
                ..Default::default()
            },
        ],
        vec![resistor_record(&[], true, 0.0)],
        vec![resistor_record(&[], false, 2.5)],
    ];
    for (case, ((block, plan, compiled), expected)) in
        chosen_cases().iter().zip(expected).enumerate()
    {
        // Each invocation's simulations, each one whose lowering found its
        // estimates and its added cells, as the stage's index places them.
        let invocations: Vec<(&str, Vec<Session>)> = plan
            .invocations
            .iter()
            .map(|invocation| {
                let sessions = invocation
                    .history
                    .iter()
                    .flat_map(|simulated| &simulated.simulations)
                    .map(|&position| {
                        let found = &compiled.simulations[position as usize];
                        Session {
                            estimates: found.estimates.clone(),
                            added: found.added.clone(),
                            ..Default::default()
                        }
                    })
                    .collect();
                (invocation.id.as_str(), sessions)
            })
            .collect();
        let (simulated_plan, stages) = simulated_plan(&format!("records_{case}"), invocations);
        let simulated =
            crate::report::simulated(&simulated_plan, &stages).expect("the plan's simulations");
        let mut found = SpecReport::default();
        crate::report::record_chosen(
            &mut found,
            block.pdk.as_option().expect("a PDK"),
            &block.facts,
            &simulated,
            &block.mismatches,
        )
        .expect("records");
        assert_eq!(found.chosen, expected, "case {case}");
    }
}

/// An adaptive measurement's estimate that an earlier round's simulation
/// dealt and its last round's doesn't is credited to no test: a report
/// attributes what the stage that its measurement reads simulated
/// (`finally_simulated`), as main read each invocation's last sessions,
/// while the stress totals keep every stage's (`simulated`).
#[test]
fn an_estimate_of_a_superseded_round_is_credited_to_no_test() {
    let id = "mismatch/0/gains/0";
    let mut pool = Pool::new(&scratch("superseded"));
    let planned = || simulations(&[(id, Default::default(), simulation(&[op()], &[]))]);
    pool.stage(planned(), vec![session(&["est_a"], &[])]);
    pool.stage(planned(), vec![session(&[], &[])]);
    let stages = pool.stages();
    let plan = Preparation {
        invocations: vec![PreparedInvocation {
            id: id.to_string(),
            complete: true,
            history: (0..2)
                .map(|stage| Simulated {
                    stage,
                    simulations: vec![0],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mismatches = [chosen("est_a", "res_a", false, 0.0)];
    let recorded = |simulated: &[(String, crate::stages::Simulated<'_>)]| {
        let mut found = SpecReport::default();
        crate::report::record_chosen(
            &mut found,
            &classed(),
            &classed_facts(),
            simulated,
            &mismatches,
        )
        .expect("records");
        found.chosen
    };
    let last = crate::report::finally_simulated(&plan, &stages).expect("the last stage's");
    assert_eq!(last.len(), 1);
    assert_eq!(recorded(&last), Vec::<ChosenMismatch>::new());
    let every = crate::report::simulated(&plan, &stages).expect("every stage's");
    assert_eq!(every.len(), 2);
    let credited = recorded(&every);
    assert_eq!(credited.len(), 1);
    assert_eq!(credited[0].tests, ["test_mismatch"]);
}

/// The one test of a spec whose expectations are `expect`, of three Monte
/// Carlo samples of the tests' type, evaluated at the nominal condition.
fn sampled_test(expect: &str) -> crate::evaluation::Recorded {
    let pool = pool();
    let messages = messages(&pool);
    let block = reported();
    let responses = extracted(&pool, &gains());
    let spec = spec(&format!(
        r#""mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [{expect}],
        ),"#
    ));
    let expected = ExpectedResults::new(&spec, &bench(), &[probe(false)]);
    let extracted = Extracted::new(pool, &expected, &responses).expect("extractions");
    let formulas = crate::tests::no_formulas();
    let evaluation = Evaluation {
        spec_file: "test.spec",
        formulas: &formulas,
        messages: &messages,
        block: &block,
        extracted: &extracted,
        typed: &crate::evaluation::UNTYPED,
    };
    evaluation.test(&spec.tests[0], 0, &Condition::default(), 1.8)
}

#[test]
fn an_estimates_arithmetic_is_python_s_of_numbers_and_quantities() {
    // As spec.py's `Estimate` takes each operator: of a number, written,
    // a number's field or the condition's supply scale; of a quantity, of
    // the unit 1 too, in the product or the quotient of their units; each
    // step the expectation core's, which refuses what means nothing of the
    // estimate's unit, or would negate a spread, in its words.
    let gains = gains();
    let gain = sampled(&gains, "mismatch/0/gains", 3);
    let fraction: Vec<Quantity> = gain
        .iter()
        .map(|g| q(g.value.expect("a value") / 10.0, "1"))
        .collect();
    let s = sigma(&gain).expect("a sigma");
    let m = mean(&fraction).expect("a mean");
    let refused = |found: Result<Estimate, expectations::estimates::Refusal>| {
        found.expect_err("refused").to_string()
    };
    let nothing_else = bounds::NOTHING_ELSE.to_string();
    let ok = |found: Result<Estimate, expectations::estimates::Refusal>| {
        Ok::<Estimate, String>(found.expect("an estimate"))
    };
    let cases: Vec<(&str, Result<Estimate, String>)> = vec![
        ("2 * sigma(gains.gain)", ok(s.scaled(2.0))),
        ("sigma(gains.gain) * 2", ok(s.scaled(2.0))),
        ("sigma(gains.gain) * p().ratio", ok(s.scaled(3.0))),
        ("sigma(gains.gain) * p().fraction", ok(s.scaled(0.25))),
        (
            "sigma(gains.gain) * condition().supply_scale",
            ok(s.scaled(1.0)),
        ),
        (
            r#"q("2 1") * sigma(gains.gain)"#,
            ok(s.multiplied(&q(2.0, "1"))),
        ),
        (
            r#"sigma(gains.gain) * q("2 V")"#,
            ok(s.multiplied(&q(2.0, "V"))),
        ),
        // Of a field's quantity, as of one written, in F over pF, their
        // ratio.
        (
            r#"sigma(gains.gain) * r().load / q("1 pF")"#,
            ok(s.multiplied(&q(1e-12, "F"))
                .and_then(|e| e.divided(&q(1.0, "pF")))),
        ),
        ("sigma(gains.gain) / 2", ok(s.over(2.0))),
        (
            r#"sigma(gains.gain) / q("2 1")"#,
            ok(s.divided(&q(2.0, "1"))),
        ),
        (
            r#"to(sigma(gains.gain) / q("2 1"), "V/V")"#,
            ok(s.divided(&q(2.0, "1")).and_then(|e| e.converted("V/V"))),
        ),
        (
            r#"to(sigma(gains.gain) / q("2 V"), "1/V")"#,
            ok(s.divided(&q(2.0, "V")).and_then(|e| e.converted("1/V"))),
        ),
        (r#"to(sigma(gains.gain), "%")"#, ok(s.converted("%"))),
        (
            r#"to(sigma(gains.gain) / q("2 V"), "V")"#,
            Err(refused(
                s.divided(&q(2.0, "V")).and_then(|e| e.converted("V")),
            )),
        ),
        (
            r#"to(sigma(gains.gain), "dB")"#,
            Err(refused(s.converted("dB"))),
        ),
        (
            r#"mean(gains.fraction) + q("0.1 1")"#,
            ok(m.plus(&q(0.1, "1"))),
        ),
        (
            r#"q("0.1 1") + mean(gains.fraction)"#,
            ok(m.plus(&q(0.1, "1"))),
        ),
        ("mean(gains.fraction) + 0.1", ok(m.plus_number(0.1))),
        ("0.1 + mean(gains.fraction)", ok(m.plus_number(0.1))),
        (
            r#"mean(gains.fraction) + q("0.1 V")"#,
            Err(refused(m.plus(&q(0.1, "V")))),
        ),
        (
            r#"mean(gains.fraction) - q("0.1 1")"#,
            ok(m.minus(&q(0.1, "1"))),
        ),
        ("mean(gains.fraction) - 0.1", ok(m.plus_number(-0.1))),
        // The relative error of a mean in %, its ratio less 100 %.
        (
            r#"to(mean(gains.fraction) / q("0.5 1"), "%") - 1"#,
            ok(m.divided(&q(0.5, "1"))
                .and_then(|e| e.converted("%"))
                .and_then(|e| e.plus_number(-1.0))),
        ),
        (
            r#"mean(gains.fraction) * q("2 V") + 0.1"#,
            Err(refused(
                m.multiplied(&q(2.0, "V")).and_then(|e| e.plus_number(0.1)),
            )),
        ),
        (
            r#"q("1 1") - mean(gains.fraction)"#,
            Err(nothing_else.clone()),
        ),
        ("1 - mean(gains.fraction)", Err(nothing_else.clone())),
        (r#"q("1 V") / sigma(gains.gain)"#, Err(nothing_else.clone())),
        ("-mean(gains.fraction)", ok(m.negated())),
        ("+sigma(gains.gain)", Err(nothing_else.clone())),
        (
            r#"abs(mean(gains.fraction) - q("1 1"))"#,
            ok(m.minus(&q(1.0, "1")).and_then(|e| e.absolute())),
        ),
        ("sigma(gains.gain) ** 2", Err(nothing_else.clone())),
        ("sigma(gains.gain) * sigma(gains.gain)", Err(nothing_else)),
        // A spread is never negated, by its negation or a negative number
        // or quantity, of the run's sign too.
        ("-sigma(gains.gain)", Err(refused(s.negated()))),
        ("sigma(gains.gain) * -2", Err(refused(s.scaled(-2.0)))),
        ("sigma(gains.gain) / -2", Err(refused(s.over(-2.0)))),
        (
            "sigma(gains.gain) / (condition().supply_scale - 2)",
            Err(refused(s.over(-1.0))),
        ),
        (
            r#"sigma(gains.gain) / (q("1 V") * (condition().supply_scale - 2))"#,
            Err(refused(s.divided(&q(-1.0, "V")))),
        ),
        (
            r#"sigma(gains.gain) / abs(q("1 V") * (condition().supply_scale - 2))"#,
            ok(s.divided(&q(1.0, "V"))),
        ),
        (
            r#"sigma(gains.gain) * q("-2 V")"#,
            Err(refused(s.multiplied(&q(-2.0, "V")))),
        ),
        // A statistic takes neither a product nor a quotient with a level,
        // a value in dB or a temperature in degC.
        (
            r#"sigma(gains.gain) * q("3 dB")"#,
            Err(refused(s.multiplied(&q(3.0, "dB")))),
        ),
        (
            r#"sigma(gains.gain) / q("-10 dBm")"#,
            Err(refused(s.divided(&q(-10.0, "dBm")))),
        ),
        (
            r#"sigma(gains.gain) / q("25 degC")"#,
            Err(refused(s.divided(&q(25.0, "degC")))),
        ),
        // A NaN never counts as a pass: a product, a quotient, a conversion
        // or a number's shift that gives a statistic that isn't finite is
        // refused, here past the doubles' range.
        (
            r#"sigma(gains.gain) * q("1e308 V")"#,
            Err(refused(s.multiplied(&q(1e308, "V")))),
        ),
        (
            r#"sigma(gains.gain) / q("1e-308 V")"#,
            Err(refused(s.divided(&q(1e-308, "V")))),
        ),
        (
            r#"to(sigma(gains.gain) * q("1e300 V"), "nV")"#,
            Err(refused(
                s.multiplied(&q(1e300, "V")).and_then(|e| e.converted("nV")),
            )),
        ),
        (
            r#"to(mean(gains.fraction), "%") + 1e308"#,
            Err(refused(m.converted("%").and_then(|e| e.plus_number(1e308)))),
        ),
    ];
    for (value, expected) in cases {
        let unit = match &expected {
            Ok(estimate) => estimate.0.unit.clone(),
            Err(_) => "V/V".to_string(),
        };
        let found = sampled_test(&format!(
            r#"at_most({value}, q("100 {unit}"), label = "x"),
               at_least(q("1 V"), q("0 V"), label = "after")"#
        ));
        match expected {
            Ok(estimate) => {
                assert_eq!(found.errors, Vec::new(), "{value}");
                let mut x = found.measurements[0].clone();
                x.test.clear();
                x.condition = MessageField::none();
                let made = recorded_at_most("x", Given::Statistic(estimate.0), q(100.0, &unit));
                assert_eq!(x, made, "{value}");
                assert_eq!(found.measurements[1].label, "after", "{value}");
            }
            Err(words) => {
                assert_eq!(found.errors.len(), 1, "{value}: {:?}", found.errors);
                let error = &found.errors[0];
                assert_eq!(error.label, "x", "{value}");
                assert_eq!(error.expectation, Some(0), "{value}");
                // The later expectation still evaluates and records.
                let labels: Vec<&str> = found
                    .measurements
                    .iter()
                    .map(|m| m.label.as_str())
                    .collect();
                assert_eq!(labels, ["after"], "{value}");
                assert!(
                    error.message.starts_with("test.spec:"),
                    "{value}: {}",
                    error.message
                );
                assert!(
                    error.message.ends_with(&words),
                    "{value}: {}, not {words}",
                    error.message
                );
            }
        }
    }
}

/// A geometric statistic end to end: the run computes the expectation
/// core's statistic of each sample's figure, takes its own list of
/// arithmetic, records it in its limit's unit, marked geometric, a factor
/// with no relative margin, and refuses at run time what the samples or the
/// exponent's value make no geometric statistic of.
#[test]
fn a_geometric_statistic_is_the_cores_from_the_run_to_the_record() {
    let gains = gains();
    let gain = sampled(&gains, "mismatch/0/gains", 3);
    let decibels: Vec<Quantity> = gain
        .iter()
        .map(|g| q(20.0 * g.value.expect("a value").log10(), "dB"))
        .collect();
    let levels: Vec<Quantity> = gain
        .iter()
        .map(|g| q(g.value.expect("a value"), "V"))
        .collect();
    let at_most = |label: &str, estimate: Estimate, limit: Quantity| {
        recorded_at_most(label, Given::Statistic(estimate.0), limit)
    };
    let found = sampled_test(
        r#"at_most(geometric_sigma(amplitude_db(gains.gain)) ** 3, q("0.3 dB"), label = "gain_3sigma"),
           at_most(geometric_sigma(gains.gain) ** 3, 1.5, label = "factor"),
           at_most(geometric_mean(gains.gain), q("6 V/V"), label = "centre"),
           at_most(geometric_mean(amplitude_db(gains.gain)), q("20 dB"), label = "centre_db"),
           at_most(geometric_mean(to(gains.levels["tail"], "dBV")), q("6 V"), label = "level")"#,
    );
    assert_eq!(found.errors, Vec::new());
    let in_db: Vec<Quantity> = decibels.clone();
    let expected = [
        at_most(
            "gain_3sigma",
            geometric_sigma(&in_db).unwrap().raised(3.0).unwrap(),
            q(0.3, "dB"),
        ),
        at_most(
            "factor",
            geometric_sigma(&gain).unwrap().raised(3.0).unwrap(),
            q(1.5, "1"),
        ),
        at_most("centre", geometric_mean(&gain).unwrap(), q(6.0, "V/V")),
        at_most(
            "centre_db",
            geometric_mean(&decibels).unwrap(),
            q(20.0, "dB"),
        ),
    ];
    for (found, expected) in found.measurements.iter().zip(&expected) {
        let mut found = found.clone();
        found.test.clear();
        found.condition = MessageField::none();
        assert_eq!(&found, expected);
    }
    // The worked example: three sigma of the gain's spread, in dB, its
    // bound three times the spread's, which fails 0.3 dB.
    let example = &found.measurements[0];
    let spread = geometric_sigma(&decibels).unwrap().0;
    assert_eq!(example.unit, "dB");
    assert_eq!(example.value, spread.upper * 3.0);
    assert!(!example.passed && example.no_relative_margin);
    assert!(example.sampled.as_option().is_some_and(|s| s.geometric));
    let factor = &found.measurements[1];
    assert_eq!(factor.unit, "1");
    assert!(factor.no_relative_margin && factor.value > 1.0);
    // The mean of levels, in dBV, held to a limit in V, recorded in V.
    let tails: Vec<Quantity> = levels
        .iter()
        .map(|v| q(20.0 * v.value.expect("a value").log10(), "dBV"))
        .collect();
    let level = &found.measurements[4];
    let mean_level = geometric_mean(&tails).unwrap().0;
    assert_eq!(level.unit, "V");
    assert_eq!(
        level.value,
        quantity::convert(mean_level.upper, "dBV", "V").unwrap()
    );
    assert!(level.sampled.as_option().is_some_and(|s| s.geometric));
    // A derived value that names a geometric statistic is one, with its
    // list.
    let derived = {
        let pool = pool();
        let messages = messages(&pool);
        let block = reported();
        let responses = extracted(&pool, &gains);
        let spec = spec(
            r#""mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            derived = [spread := geometric_sigma(gains.gain)],
            expect = [at_most(spread ** 3, 1.5, label = "factor")],
        ),"#,
        );
        let expected = ExpectedResults::new(&spec, &bench(), &[probe(false)]);
        let extracted = Extracted::new(pool, &expected, &responses).expect("extractions");
        let formulas = crate::tests::no_formulas();
        let evaluation = Evaluation {
            spec_file: "test.spec",
            formulas: &formulas,
            messages: &messages,
            block: &block,
            extracted: &extracted,
            typed: &crate::evaluation::UNTYPED,
        };
        evaluation.test(&spec.tests[0], 0, &Condition::default(), 1.8)
    };
    assert_eq!(derived.errors, Vec::new());
    assert_eq!(derived.measurements[0].value, factor.value);
    // Nor does any power make samples that spread none: to the power 1e-12,
    // a factor within a rounding of 1, they are held to the limit.
    let tiny = sampled_test(r#"at_most(geometric_sigma(gains.gain) ** 1e-12, 1.5, label = "x")"#);
    assert_eq!(tiny.errors, Vec::new());
    assert!(tiny.measurements[0].passed);
    // What only the run's figures show is refused there, each naming what
    // it refuses: a sample that isn't positive, an exponent of 0, and
    // samples that don't spread, of a factor and of levels.
    for (expect, words) in [
        (
            r#"at_most(geometric_mean(-gains.gain), q("6 V/V"), label = "x")"#,
            "geometric_mean(...)'s sample 0 is -4.5 V/V, which isn't positive",
        ),
        (
            r#"at_most(geometric_sigma(gains.gain) ** (condition().supply_scale - 1), 1.5, label = "x")"#,
            "a geometric sigma's power is by a positive finite number",
        ),
        (
            r#"at_most(geometric_sigma(gains.gain / gains.gain), 1.5, label = "x")"#,
            "x: its 3 samples don't spread",
        ),
        // No power makes samples that don't spread a spread, as whether
        // they spread is decided of the samples.
        (
            r#"at_most(geometric_sigma(amplitude_db(gains.gain / gains.gain)) ** 100, q("0.3 dB"), label = "x")"#,
            "x: its 3 samples don't spread",
        ),
        (
            r#"at_most(geometric_mean(to(q("1 V"), "dBV") * amplitude_db(gains.levels["tail"] / gains.levels["ref"])), q("20 dBV"), label = "x")"#,
            "x: its 3 samples don't spread",
        ),
    ] {
        let found = sampled_test(expect);
        assert_eq!(found.errors.len(), 1, "{expect}: {:?}", found.errors);
        let error = &found.errors[0].message;
        assert!(error.contains(words), "{expect}: {error}");
        assert_eq!(found.measurements, Vec::new(), "{expect}");
    }
}

/// The sense resistor's current: three sigma of drops in V over its
/// resistance is in the quotient of their units, one current whether the
/// resistance is written in ohm or in mohm, converted to A or held as it
/// stands to a limit in uA, where a quotient by the divisor's figure alone
/// gave one a thousand times the other. Over a negative current a spread is
/// refused, naming abs(...), and over its size it is the spread over it.
#[test]
fn a_statistic_over_a_quantity_is_in_the_quotient_of_their_units() {
    let gains = gains();
    let drops: Vec<Quantity> = sampled(&gains, "mismatch/0/gains", 3)
        .iter()
        .map(|gain| q(gain.value.expect("a value"), "V"))
        .collect();
    let spread = sigma(&drops).and_then(|s| s.scaled(3.0)).expect("a spread");
    let current = spread
        .divided(&q(0.01, "ohm"))
        .and_then(|e| e.converted("uA"))
        .expect("a current");
    for resistance in [r#"q("0.01 ohm")"#, r#"q("10 mohm")"#] {
        for value in [
            format!(r#"to(3 * sigma(gains.errors[0]) / {resistance}, "A")"#),
            format!("3 * sigma(gains.errors[0]) / {resistance}"),
        ] {
            let found = sampled_test(&format!(
                r#"at_most({value}, q("10 uA"), label = "current")"#
            ));
            assert_eq!(found.errors, Vec::new(), "{value}");
            let recorded = &found.measurements[0];
            assert_eq!(recorded.unit, "uA", "{value}");
            assert!(!recorded.passed, "{value}");
            let (bound, sampled) = (
                recorded.value,
                recorded.sampled.as_option().expect("sampled").estimate,
            );
            for (found, expected) in [(bound, current.0.upper), (sampled, current.0.estimate)] {
                assert!(
                    (found - expected).abs() <= 1e-12 * expected,
                    "{value}: {found}, not {expected}"
                );
            }
        }
    }
    // Over a negative quantity, its sign the run's, a spread is refused;
    // over its size, abs(...), it is the spread over that.
    let negative = sampled_test(
        r#"at_most(3 * sigma(gains.errors[0]) / (q("-1 mA") * condition().supply_scale), q("10 kohm"), label = "x")"#,
    );
    assert_eq!(negative.errors.len(), 1, "{:?}", negative.errors);
    let error = &negative.errors[0].message;
    assert!(
        error.ends_with(&bounds::never_negated("a negative quantity, -1 mA,")),
        "{error}"
    );
    let size = sampled_test(
        r#"at_most(3 * sigma(gains.errors[0]) / abs(q("-1 mA") * condition().supply_scale), q("10 kohm"), label = "x")"#,
    );
    assert_eq!(size.errors, Vec::new());
    let expected = spread
        .divided(&q(1.0, "mA"))
        .and_then(|e| e.converted("kohm"))
        .expect("a resistance");
    assert!((size.measurements[0].value - expected.0.upper).abs() <= 1e-12 * expected.0.upper);
}

#[test]
fn an_estimate_over_a_number_of_zero_raises_as_python_does() {
    // At the nominal condition, whose supply scale is 1, between two
    // expectations: Python's `1 / divisor` raises ZeroDivisionError, which
    // records an error for `x` (where an infinite estimate would pass) while
    // both `before` and `after` still evaluate and record.
    let found = sampled_test(
        r#"at_most(sigma(gains.gain), q("100 V/V"), label = "before"),
           at_least(sigma(gains.gain) / (condition().supply_scale - 1), q("0 V/V"), label = "x"),
           at_least(q("1 V"), q("0 V"), label = "after")"#,
    );
    let labels: Vec<&str> = found
        .measurements
        .iter()
        .map(|m| m.label.as_str())
        .collect();
    assert_eq!(labels, ["before", "after"]);
    assert_eq!(found.errors.len(), 1, "{:?}", found.errors);
    let error = &found.errors[0];
    assert_eq!(error.label, "x");
    assert_eq!(error.expectation, Some(1));
    assert!(
        error.message.ends_with(": float division by zero"),
        "{}",
        error.message
    );
    assert_eq!(
        expectations::estimates::Refusal::ZeroDivision.to_string(),
        "float division by zero"
    );
}

/// A report's records, each kind's bytes in their order, as a merge of its
/// shards holds them, whatever order they came in, and the rest of it.
struct Records {
    rest: SpecReport,
    measurements: Vec<Vec<u8>>,
    errors: Vec<Vec<u8>>,
    summaries: Vec<Vec<u8>>,
}

/// `report`'s records.
fn records(report: &SpecReport) -> Records {
    let sorted = |found: Vec<Vec<u8>>| {
        let mut found = found;
        found.sort();
        found
    };
    let mut rest = report.clone();
    let measurements = sorted(
        rest.measurements
            .drain(..)
            .map(|m| m.encode_to_vec())
            .collect(),
    );
    let errors = sorted(rest.errors.drain(..).map(|e| e.encode_to_vec()).collect());
    let summaries = sorted(
        rest.expectations
            .drain(..)
            .map(|e| e.encode_to_vec())
            .collect(),
    );
    Records {
        rest,
        measurements,
        errors,
        summaries,
    }
}

#[test]
fn a_sharded_check_deals_each_case_to_one_shard() {
    // The block's cases, each with its error, which the check runs first:
    // its generator's determinism and its fingers' places.
    let pool = pool();
    let responses = extracted(&pool, &gains());
    let mut block = reported();
    for (name, test) in [("Determinism", "determinism"), ("Places", "places")] {
        block.cases.push(dut_rust_proto::ledare::dut::BlockCase {
            name: name.to_string(),
            test: test.to_string(),
            ..Default::default()
        });
        block.report.get_or_insert_default().errors.push(
            spec_report_rust_proto::ledare::TestError {
                test: test.to_string(),
                message: format!("{test} fails"),
                ..Default::default()
            },
        );
    }
    let write = |shard: Shard| {
        shard_report(
            TESTS,
            &responses,
            &block,
            &Preparation::default(),
            no_stages(),
            shard,
        )
        .expect("a report")
    };
    let whole = write(Shard::WHOLE);
    for count in [2, 3] {
        let shards: Vec<SpecReport> = (0..count)
            .map(|index| write(Shard { index, count }))
            .collect();
        // Each case in one shard: each of the block's errors once, and each
        // test's measurement at a condition once.
        let errors: Vec<&str> = shards
            .iter()
            .flat_map(|report| report.errors.iter().map(|error| error.test.as_str()))
            .collect();
        assert_eq!(errors.len(), 2, "{errors:?}");
        let measured: usize = shards.iter().map(|report| report.measurements.len()).sum();
        assert_eq!(measured, whole.measurements.len(), "{count} shards");
        // Merged as the readers merge them, in their shards' order, the
        // whole check's records.
        let merged = reading::merges::merge(&shards).expect("merged");
        let alone = reading::merges::merge(std::slice::from_ref(&whole)).expect("merged");
        assert_eq!(merged.len(), 1);
        let (found, expected) = (records(&merged[0]), records(&alone[0]));
        assert_eq!(found.rest, expected.rest, "{count} shards: the report");
        assert_eq!(
            found.measurements.len(),
            expected.measurements.len(),
            "{count} shards: measurements"
        );
        for (index, (a, b)) in found
            .measurements
            .iter()
            .zip(&expected.measurements)
            .enumerate()
        {
            assert_eq!(
                Measurement::decode_from_slice(a).expect("a measurement"),
                Measurement::decode_from_slice(b).expect("a measurement"),
                "{count} shards: measurement {index}"
            );
        }
        assert_eq!(found.errors, expected.errors, "{count} shards: errors");
        // Each summary that of all the shards, but which of the worst cases
        // that tie it keeps, which the shards' order decides, as a Python
        // check's (proposals/done/measurements.md, step 5, MR (e)).
        let summaries = |found: &[Vec<u8>]| {
            let mut summaries: Vec<_> = found
                .iter()
                .map(|bytes| {
                    let mut summary =
                        spec_report_rust_proto::ledare::ExpectationSummary::decode_from_slice(
                            bytes,
                        )
                        .expect("a summary");
                    if let Some(worst) = summary.worst.as_option_mut() {
                        worst.condition = MessageField::none();
                    }
                    summary.encode_to_vec()
                })
                .collect();
            summaries.sort();
            summaries
        };
        assert_eq!(
            summaries(&found.summaries),
            summaries(&expected.summaries),
            "{count} shards: summaries"
        );
    }
    // A shard past the check's is refused.
    let past = shard_report(
        TESTS,
        &responses,
        &block,
        &Preparation::default(),
        no_stages(),
        Shard { index: 2, count: 2 },
    );
    assert_eq!(past.expect_err("refused"), "no shard 2 of 2");
}

// ---------------------------------------------------------------------------
// What the voltage divider's port added (proposals/done/measurements.md, step
// 6): what a limit holds, the PDK's descriptor, exact lengths, and a
// statistic of an expression of each sample's figures.
// ---------------------------------------------------------------------------

/// The one test of a spec whose measures are `measures` and whose
/// expectations are `expect`, of the tests' type's extractions of
/// `gains()`, as the test `mismatch`, at the nominal condition, on `block`, whose parameters' length
/// is `length`, a field of `ledare.Length` and its value.
fn evaluated(
    measures: &str,
    expect: &str,
    block: &BlockUnderTest,
    length: (&str, buffa_descriptor::reflect::Value),
) -> crate::evaluation::Recorded {
    let pool = pool();
    let parameters = crate::tests::message(
        &pool,
        crate::tests::PARAMETERS,
        vec![
            ("bias_current", quantity(&pool, 20.0, "uA")),
            (
                "length",
                buffa_descriptor::reflect::Value::Message(crate::tests::message(
                    &pool,
                    "ledare.Length",
                    vec![length],
                )),
            ),
        ],
    );
    let requirements = crate::tests::message(
        &pool,
        crate::tests::REQUIREMENTS,
        vec![("load", quantity(&pool, 1e-12, "F"))],
    );
    let messages = crate::scope::Messages::decode(
        pool.clone(),
        crate::tests::PARAMETERS,
        &parameters.encode_to_vec(),
        crate::tests::REQUIREMENTS,
        &requirements.encode_to_vec(),
    )
    .expect("the messages");
    let responses = extracted(&pool, &gains());
    let spec = spec(&format!(
        r#""mismatch": test(
            measures = [{measures}],
            expect = [{expect}],
        ),"#
    ));
    let expected = ExpectedResults::new(&spec, &bench(), &[probe(false)]);
    let extracted = Extracted::new(pool, &expected, &responses).expect("extractions");
    let formulas = crate::tests::no_formulas();
    let evaluation = Evaluation {
        spec_file: "test.spec",
        formulas: &formulas,
        messages: &messages,
        block,
        extracted: &extracted,
        typed: &crate::evaluation::UNTYPED,
    };
    evaluation.test(&spec.tests[0], 0, &Condition::default(), 1.8)
}

/// The tests' block, its PDK's descriptor holding a resistor class of a
/// fixed width, as sky130A's poly_high, and one of none, as gf180mcuD's.
fn resistive() -> BlockUnderTest {
    let class = |name: &str, sheet: f64, end: f64, least: i64, fixed: i64| ResistorClass {
        name: name.to_string(),
        sheet_resistance: MessageField::some(q(sheet, "ohm/sq")),
        end_resistance: MessageField::some(q(end, "ohm")),
        min_width_nm: least,
        min_length_nm: least,
        fixed_width_nm: fixed,
        ..Default::default()
    };
    BlockUnderTest {
        pdk: MessageField::some(Pdk {
            grid_nm: 5,
            resistor_classes: vec![
                class("fixed", 387.0, 610.0, 350, 350),
                class("wide", 1029.0, 170.0, 1000, 0),
            ],
            ..pdk()
        }),
        ..reported()
    }
}

#[test]
fn a_limit_records_the_guideline_that_it_holds() {
    let block = reported();
    let length = ("um", buffa_descriptor::reflect::Value::F64(6.0));
    let found = evaluated(
        r#"gains := monte_carlo(bench().gain, samples = 3)"#,
        r#"at_most(3 * sigma(gains.gain), q("10 V/V"), label = "spread", holds = "RESISTOR_SIZE")"#,
        &block,
        length.clone(),
    );
    assert_eq!(found.errors, Vec::new());
    assert_eq!(
        found.measurements[0].holds,
        EnumValue::from(holds_rust_proto::ledare::Holds::RESISTOR_SIZE)
    );
    // As the expectation core holds it: resistors' size by a spread alone.
    let found = evaluated(
        r#"gains := monte_carlo(bench().gain, samples = 3)"#,
        r#"at_most(abs(mean(gains.gain)), q("10 V/V"), label = "level", holds = "RESISTOR_SIZE")"#,
        &block,
        length,
    );
    assert_eq!(found.errors.len(), 1, "{:?}", found.errors);
    let error = &found.errors[0].message;
    assert!(
        error.starts_with("test.spec:") && error.contains("only a spread of Monte Carlo samples"),
        "{error}"
    );
}

#[test]
fn a_spec_reads_the_pdks_descriptor_and_its_exact_lengths() {
    let block = resistive();
    // A unit's resistance, as the voltage divider's Python spec estimates
    // it: the sheet resistance times the squares, the length over the
    // width, fixed where the class fixes it, else the least, plus its ends.
    let estimate = |class: &str| {
        format!(
            r#"at_most(to(to(pdk().resistor_classes["{class}"].sheet_resistance, "ohm/sq") * (p().length / max(pdk().resistor_classes["{class}"].fixed_width_nm, pdk().resistor_classes["{class}"].min_width_nm)) + to(pdk().resistor_classes["{class}"].end_resistance, "ohm"), "ohm"), q("1000000 ohm"), label = "{class}")"#
        )
    };
    let expect = format!(
        r#"{}, {}, at_least(p().length, q("1 um"), label = "length"), at_least(pdk().grid_nm, q("1 nm"), label = "grid")"#,
        estimate("fixed"),
        estimate("wide")
    );
    for (field, value, nm) in [
        ("um", buffa_descriptor::reflect::Value::F64(6.0), 6000.0),
        ("nm", buffa_descriptor::reflect::Value::I64(19000), 19000.0),
        // A length in um, whole in nm only as it rounds, as units.length_nm
        // reads it.
        ("um", buffa_descriptor::reflect::Value::F64(0.46), 460.0),
    ] {
        let found = evaluated("", &expect, &block, (field, value));
        assert_eq!(found.errors, Vec::new(), "{field}");
        let values: Vec<f64> = found.measurements.iter().map(|m| m.value).collect();
        assert_eq!(
            values,
            [
                387.0 * (nm / 350.0) + 610.0,
                1029.0 * (nm / 1000.0) + 170.0,
                quantity::convert(nm, "nm", "um").expect("converts"),
                5.0,
            ],
            "{field}"
        );
        let units: Vec<&str> = found.measurements.iter().map(|m| m.unit.as_str()).collect();
        assert_eq!(units, ["ohm", "ohm", "um", "nm"]);
    }
    // A class that the descriptor lacks, and a length that isn't whole in
    // nm, are refused.
    let found = evaluated(
        "",
        &estimate("other"),
        &block,
        ("um", buffa_descriptor::reflect::Value::F64(6.0)),
    );
    assert_eq!(found.errors.len(), 1, "{:?}", found.errors);
    let error = &found.errors[0].message;
    assert!(
        error.contains(r#"pdk().resistor_classes["other"] isn't set"#),
        "{error}"
    );
    let found = evaluated(
        "",
        r#"at_least(p().length, q("1 um"), label = "length")"#,
        &block,
        ("um", buffa_descriptor::reflect::Value::F64(0.0004)),
    );
    assert_eq!(found.errors.len(), 1, "{:?}", found.errors);
    let error = &found.errors[0].message;
    assert!(
        error.contains("p().length is 0.0004 um, which is no whole number of nanometres"),
        "{error}"
    );
}

#[test]
fn a_statistic_reads_an_expression_of_each_samples_figures() {
    // Each sample's value computed as the expression gives it, then the
    // statistic of those, as a Python spec's comprehension does.
    let gains = gains();
    let gain = sampled(&gains, "mismatch/0/gains", 3);
    let of_each = |f: &dyn Fn(f64) -> f64, unit: &str| -> Vec<Quantity> {
        gain.iter()
            .map(|g| q(f(g.value.expect("a value")), unit))
            .collect()
    };
    let block = reported();
    for (argument, samples) in [
        (
            r#"gains.gain * 2 - q("1 V/V")"#,
            of_each(&|g| g * 2.0 - 1.0, "V/V"),
        ),
        // Two of each sample's figures, the gain times its tenth.
        (
            "gains.gain * gains.fraction",
            of_each(&|g| g * (g / 10.0), "V/V"),
        ),
        (
            "gains.gain / condition().vdd",
            of_each(&|g| g / 1.8, "(V/V)/V"),
        ),
    ] {
        let unit = samples[0].unit.clone().expect("a unit");
        let found = evaluated(
            r#"gains := monte_carlo(bench().gain, samples = 3)"#,
            &format!(r#"at_most(3 * sigma({argument}), q("100 {unit}"), label = "spread")"#),
            &block,
            ("um", buffa_descriptor::reflect::Value::F64(6.0)),
        );
        assert_eq!(found.errors, Vec::new(), "{argument}");
        let mut spread = found.measurements[0].clone();
        spread.test.clear();
        spread.condition = MessageField::none();
        let estimate = sigma(&samples)
            .expect("a sigma")
            .scaled(3.0)
            .expect("scaled");
        assert_eq!(
            spread,
            recorded_at_most("spread", Given::Statistic(estimate.0), q(100.0, &unit)),
            "{argument}"
        );
    }
}

#[test]
fn a_report_records_each_condition_s_axes_of_the_block_s_own() {
    let pool = pool();
    let tests = r#"
        "swept": test(
            conditions = sweep("level", q("0.5 V"), q("900 mV")),
            measures = [gain := bench().gain],
            expect = [at_least(gain.fraction * condition()["level"], q("1 mV"), label = "level")],
        ),
"#;
    let gains = BTreeMap::from([
        ("swept/0/gain/0".to_string(), 4.0),
        ("swept/1/gain/0".to_string(), 2.0),
    ]);
    let found = simple_report(tests, &extracted(&pool, &gains));
    assert_eq!(found.errors, Vec::new());
    // Each condition's level, in its sweep's unit, which its expectation
    // read, in the limit's unit.
    let swept: Vec<(&str, Option<&Quantity>, f64)> = found
        .measurements
        .iter()
        .map(|m| {
            let condition = m.condition.as_option().expect("a condition");
            let level = &condition.swept[0];
            (level.name.as_str(), level.quantity.as_option(), m.value)
        })
        .collect();
    assert_eq!(
        swept,
        [
            (
                "level",
                Some(&q(0.5, "V")),
                quantity::convert(4.0 / 10.0 * 0.5, "V", "mV").expect("converts")
            ),
            ("level", Some(&q(900.0, "mV")), 2.0 / 10.0 * 900.0),
        ]
    );
}

#[test]
fn a_report_records_each_points_row_columns_in_condition_swept() {
    let pool = pool();
    let tests = r#"
        "pts": test(
            conditions = points(
                "pair",
                columns = ["scale", "level"],
                rows = [
                    [q("2 1"), q("0.5 V")],
                    [q("3 1"), q("900 mV")],
                ],
            ),
            measures = [gain := bench().gain],
            expect = [at_least(gain.fraction * condition()["level"] * condition()["scale"], q("1 mV"), label = "level")],
        ),
"#;
    let gains = BTreeMap::from([
        ("pts/0/gain/0".to_string(), 4.0),
        ("pts/1/gain/0".to_string(), 2.0),
    ]);
    let found = simple_report(tests, &extracted(&pool, &gains));
    assert_eq!(found.errors, Vec::new());
    let recorded: Vec<_> = found
        .measurements
        .iter()
        .map(|m| {
            let condition = m.condition.as_option().expect("a condition");
            let cols: Vec<_> = condition
                .swept
                .iter()
                .map(|s| (s.name.as_str(), s.quantity.as_option()))
                .collect();
            (cols, m.value)
        })
        .collect();
    assert_eq!(
        recorded,
        [
            (
                vec![("level", Some(&q(0.5, "V"))), ("scale", Some(&q(2.0, "1"))),],
                quantity::convert(4.0 / 10.0 * 0.5 * 2.0, "V", "mV").expect("converts")
            ),
            (
                vec![
                    ("level", Some(&q(900.0, "mV"))),
                    ("scale", Some(&q(3.0, "1"))),
                ],
                2.0 / 10.0 * 900.0 * 3.0
            ),
        ]
    );
}

#[test]
fn a_check_that_defers_the_layout_names_the_tests_that_it_leaves_in_every_shard() {
    let spec = spec(
        r#""area": test(expect = [at_most(layout().area, q("1 m^2"), label = "area"), at_most(layout().width, q("1 m"), label = "width")]),
        "slopes": test(measures = [gains := gradients(bench().gain)], expect = [at_most(threshold_sensitivity(gains.gain), q("1 m"), label = "slope")]),"#,
    );
    let block = reported();
    let write = |shard: Shard, defers: bool| {
        deferring_report(
            &spec,
            &protocol::Responses::default(),
            &block,
            &Preparation::default(),
            no_stages(),
            shard,
            defers,
        )
        .expect("a report")
    };
    let whole = write(Shard::WHOLE, true);
    let left: Vec<(&str, Vec<&str>)> = whole
        .left_to_layout
        .iter()
        .map(|left| {
            (
                left.test.as_str(),
                left.labels.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        left,
        [
            ("test_area", vec!["area", "width"]),
            ("test_slopes", vec!["slope"])
        ]
    );
    assert_eq!(
        whole.left_to_layout[0].why,
        "it reads the drawn cell's size, layout().area or layout().width"
    );
    // Neither judged nor an error: the check after layout judges them.
    assert!(whole.measurements.is_empty() && whole.expectations.is_empty());
    assert!(whole.errors.is_empty(), "{:?}", whole.errors);
    // Every shard names them all, which a merge keeps once.
    let shards: Vec<SpecReport> = (0..2)
        .map(|index| write(Shard { index, count: 2 }, true))
        .collect();
    for shard in &shards {
        assert_eq!(shard.left_to_layout, whole.left_to_layout);
    }
    let merged = reading::merges::merge(&shards).expect("merged");
    assert_eq!(merged[0].left_to_layout, whole.left_to_layout);
    // Shards that leave different tests don't merge.
    let mut other = shards[1].clone();
    other.left_to_layout.pop();
    assert!(reading::merges::merge(&[shards[0].clone(), other]).is_err());
    // A check that doesn't defer judges them: the area of the block under
    // test, and the gradients' cases, of which this pool extracted none.
    let judged = write(Shard::WHOLE, false);
    assert!(judged.left_to_layout.is_empty());
    assert!(
        judged.measurements.iter().any(|m| m.test == "test_area"),
        "{:?}",
        judged.measurements
    );
    assert!(
        judged
            .errors
            .iter()
            .any(|error| error.test == "test_slopes"),
        "{:?}",
        judged.errors
    );
    // Of a block without cells, the area's test is an error.
    let mut uncelled = reported();
    uncelled.area = MessageField::none();
    uncelled.width = MessageField::none();
    let judged = deferring_report(
        &spec,
        &protocol::Responses::default(),
        &uncelled,
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
        false,
    )
    .expect("a report");
    assert!(
        judged
            .errors
            .iter()
            .any(|error| error.test == "test_area" && error.message.contains("has no layout cells")),
        "{:?}",
        judged.errors
    );
}

#[test]
fn extractions_are_held_to_their_declared_result_type_and_fields_stated_units() {
    // Even when a custom measurement program (not built on `program.py`) or a
    // replayed `--extracted` file supplies a packed result directly, the
    // runner refuses wrong message types and wrong quantity units before
    // evaluation — recording a test error at that condition, with no panic —
    // while accepting `"any"` fields holding any valid unit (including levels).
    let pool = pool();
    let packed = |id: &str, type_name: &str, fields: Vec<(&str, Field)>| protocol::Response {
        id: id.to_string(),
        outcome: Some(protocol::response::Outcome::Result(Box::new(
            protocol::Packed {
                type_name: type_name.to_string(),
                payload: if type_name.is_empty() || pool.message_by_name(type_name).is_none() {
                    Vec::new()
                } else {
                    message(&pool, type_name, fields).encode_to_vec()
                },
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let map_of = |entries: Vec<(&str, Field)>| {
        Field::Map(MapValue::from_entries(
            entries
                .into_iter()
                .map(|(k, v)| (MapKey::String(k.to_string()), v))
                .collect(),
        ))
    };
    let one_test = r#"
        "check": test(
            conditions = corners("tt", "ss"),
            measures = [gain := bench().gain],
            expect = [at_least(gain.gain, q("2 V/V"), label = "gain")],
        ),
    "#;

    // 1. Accepted: valid stated units plus `"any"` field holding a level (`dBm`)
    // and another non-SI unit (`LSB`).
    for any_unit in ["dBm", "LSB"] {
        let responses = protocol::Responses {
            responses: vec![
                packed(
                    "check/0/gain/0",
                    RESULT,
                    vec![
                        ("gain", quantity(&pool, 5.0, "V/V")),
                        ("anything", quantity(&pool, -10.0, any_unit)),
                    ],
                ),
                packed(
                    "check/1/gain/0",
                    RESULT,
                    vec![
                        ("gain", quantity(&pool, 4.0, "V/V")),
                        ("anything", quantity(&pool, 0.5, any_unit)),
                    ],
                ),
            ],
            ..Default::default()
        };
        let found = simple_report(one_test, &responses);
        assert_eq!(found.errors, Vec::new(), "{any_unit}");
        assert_eq!(found.measurements.len(), 2, "{any_unit}");
        assert!(found.measurements.iter().all(|m| m.passed), "{any_unit}");
    }

    // 2. Refused at condition 0 while valid condition 1 still records:
    // same-dimension mismatch in singular, level, map, repeated, singular
    // nested message, repeated nested message, map of messages; missing
    // value/unit; invalid unit in `"any"`; and wrong declared message type.
    let half_quantity =
        |fields: Vec<(&str, Field)>| Field::Message(message(&pool, "ledare.Quantity", fields));
    let cases: Vec<(&str, protocol::Response, &str)> = vec![
        (
            "singular same-dimension mismatch",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![("gain", quantity(&pool, 5000.0, "mV/V"))],
            ),
            "check/0/gain/0: gain (probe): gain is in \"mV/V\", where its field states \"V/V\": \
             return it in \"V/V\", or state [(ledare.dimension) = \"mV/V\"] on the field",
        ),
        (
            "ratio in dB in stated linear field",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![("gain", quantity(&pool, 20.0, "dB"))],
            ),
            "check/0/gain/0: gain (probe): gain: \"dB\" is no unit of dimension \"V/V\": a field of \
             \"V/V\" takes linear units, and \"dB\" is a ratio in dB",
        ),
        (
            "map of quantities mismatch",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![
                    ("gain", quantity(&pool, 5.0, "V/V")),
                    (
                        "levels",
                        map_of(vec![("tail", quantity(&pool, 900.0, "mV"))]),
                    ),
                ],
            ),
            "check/0/gain/0: gain (probe): levels[\"tail\"] is in \"mV\", where its field states \
             \"V\": return it in \"V\", or state [(ledare.dimension) = \"mV\"] on the field",
        ),
        (
            "repeated quantities mismatch",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![
                    ("gain", quantity(&pool, 5.0, "V/V")),
                    ("errors", Field::List(vec![quantity(&pool, 10.0, "mV")])),
                ],
            ),
            "check/0/gain/0: gain (probe): errors[0] is in \"mV\", where its field states \"V\": \
             return it in \"V\", or state [(ledare.dimension) = \"mV\"] on the field",
        ),
        (
            "singular nested message mismatch",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![
                    ("gain", quantity(&pool, 5.0, "V/V")),
                    (
                        "step",
                        Field::Message(message(
                            &pool,
                            "ledare.runner_test.ProbeStep",
                            vec![("settling", Field::List(vec![quantity(&pool, 5.0, "ns")]))],
                        )),
                    ),
                ],
            ),
            "check/0/gain/0: gain (probe): step.settling[0] is in \"ns\", where its field states \
             \"s\": return it in \"s\", or state [(ledare.dimension) = \"ns\"] on the field",
        ),
        (
            "repeated nested message mismatch",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![
                    ("gain", quantity(&pool, 5.0, "V/V")),
                    (
                        "steps",
                        Field::List(vec![Field::Message(message(
                            &pool,
                            "ledare.runner_test.ProbeStep",
                            vec![("settling", Field::List(vec![quantity(&pool, 5.0, "ns")]))],
                        ))]),
                    ),
                ],
            ),
            "check/0/gain/0: gain (probe): steps[0].settling[0] is in \"ns\", where its field \
             states \"s\": return it in \"s\", or state [(ledare.dimension) = \"ns\"] on the field",
        ),
        (
            "map of messages mismatch",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![
                    ("gain", quantity(&pool, 5.0, "V/V")),
                    (
                        "tracks",
                        map_of(vec![(
                            "a",
                            Field::Message(message(
                                &pool,
                                "ledare.runner_test.ProbeGroup",
                                vec![(
                                    "voltages",
                                    map_of(vec![("tail", quantity(&pool, 900.0, "mV"))]),
                                )],
                            )),
                        )]),
                    ),
                ],
            ),
            "check/0/gain/0: gain (probe): tracks[\"a\"].voltages[\"tail\"] is in \"mV\", where \
             its field states \"V\": return it in \"V\", or state [(ledare.dimension) = \"mV\"] \
             on the field",
        ),
        (
            "quantity missing unit",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![("gain", half_quantity(vec![("value", Field::F64(5.0))]))],
            ),
            "check/0/gain/0: gain (probe): gain is a quantity without its unit",
        ),
        (
            "quantity missing value",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![(
                    "gain",
                    half_quantity(vec![("unit", Field::String("V/V".to_string()))]),
                )],
            ),
            "check/0/gain/0: gain (probe): gain is a quantity without its value",
        ),
        (
            "invalid unit in any field",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![
                    ("gain", quantity(&pool, 5.0, "V/V")),
                    ("anything", quantity(&pool, 1.0, "volt")),
                ],
            ),
            "check/0/gain/0: gain (probe): anything: unit \"volt\":",
        ),
        (
            "wrong declared message type in descriptors",
            packed(
                "check/0/gain/0",
                "ledare.runner_test.ProbeParameters",
                vec![("per_decade", Field::I32(10))],
            ),
            "check/0/gain/0: gain (probe): extracted a ledare.runner_test.ProbeParameters, not its \
             declared result ledare.runner_test.ProbeResult",
        ),
        (
            "empty message type",
            packed("check/0/gain/0", "", vec![]),
            "check/0/gain/0: gain (probe): extracted a message of no type, not its declared \
             result ledare.runner_test.ProbeResult",
        ),
    ];
    for (label, bad_call, want_prefix) in cases {
        let responses = protocol::Responses {
            responses: vec![
                bad_call,
                packed(
                    "check/1/gain/0",
                    RESULT,
                    vec![("gain", quantity(&pool, 4.0, "V/V"))],
                ),
            ],
            ..Default::default()
        };
        let found = simple_report(one_test, &responses);
        assert_eq!(found.measurements.len(), 1, "{label}");
        assert_eq!(found.errors.len(), 1, "{label}: {:?}", found.errors);
        assert_eq!(found.errors[0].test, "test_check", "{label}");
        assert!(
            found.errors[0].message.starts_with(want_prefix),
            "{label}: got {:?}, want prefix {:?}",
            found.errors[0].message,
            want_prefix
        );
    }

    // 3. Population (Monte Carlo) sample violation fails that test's condition.
    let mut mc = extracted(&pool, &gains());
    mc.responses.retain(|r| r.id != "mismatch/0/gains/1");
    mc.responses.push(packed(
        "mismatch/0/gains/1",
        RESULT,
        vec![("gain", quantity(&pool, 5250.0, "mV/V"))],
    ));
    let found = simple_report(
        r#"
        "mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most(3 * sigma(gains.gain), q("1 V/V"), label = "spread")],
        ),
        "#,
        &mc,
    );
    assert!(found.measurements.is_empty());
    assert_eq!(found.errors.len(), 1);
    assert_eq!(
        found.errors[0].message,
        "mismatch/0/gains/1: gains (probe): gain is in \"mV/V\", where its field states \"V/V\": \
         return it in \"V/V\", or state [(ledare.dimension) = \"mV/V\"] on the field"
    );
}

#[test]
fn spec_statistics_of_db_samples_or_levels_are_refused_in_the_checkers_words() {
    let pool = pool();
    let mut responses = protocol::Responses::default();
    for sample in 0..3 {
        responses.responses.push(result(
            &pool,
            &format!("mc/0/gains/{sample}"),
            Some(100.0 + sample as f64),
        ));
    }
    for case in 0..16 {
        responses.responses.push(result(
            &pool,
            &format!("grad/0/gains/{case}"),
            Some(100.0 + case as f64),
        ));
    }
    let report = |test_name: &str, measure: &str, expectation: &str| {
        simple_report(
            &format!(
                r#"
                "{test_name}": test(
                    measures = [gains := {measure}],
                    expect = [{expectation}],
                ),
                "#
            ),
            &responses,
        )
    };
    let mc = "monte_carlo(bench().gain, samples = 3)";
    let grad = "gradients(bench().gain)";
    // All four statistics refuse samples in dB and levels at run time in
    // the checker's and the core's words (`bounds::statistic_unit`).
    for (test_name, measure, stat, sample, unit) in [
        ("mc", mc, "sigma", "amplitude_db(gains.gain)", "dB"),
        ("mc", mc, "mean", "amplitude_db(gains.gain)", "dB"),
        (
            "grad",
            grad,
            "threshold_sensitivity",
            "amplitude_db(gains.gain)",
            "dB",
        ),
        (
            "grad",
            grad,
            "current_factor_sensitivity",
            "amplitude_db(gains.gain)",
            "dB",
        ),
        (
            "mc",
            mc,
            "mean",
            "to(gains.fraction * q(\"1 mW\"), \"dBm\")",
            "dBm",
        ),
        (
            "mc",
            mc,
            "sigma",
            "to(gains.fraction * q(\"1 mW\"), \"dBm\")",
            "dBm",
        ),
    ] {
        let found = report(
            test_name,
            measure,
            &format!("at_most({stat}({sample}), q(\"1 {unit}\"), label = \"s\")"),
        );
        assert!(found.measurements.is_empty(), "{stat} ({unit})");
        assert_eq!(found.errors.len(), 1, "{stat} ({unit}): {:?}", found.errors);
        let expected = bounds::statistic_unit(stat, unit).unwrap_err().to_string();
        assert!(
            found.errors[0].message.ends_with(&expected),
            "{stat} ({unit}): got {:?}, want suffix {:?}",
            found.errors[0].message,
            expected
        );
    }
    // What the refusals name runs and records cleanly: the statistic of the
    // ratios, and the mean of the powers in W, which a limit in dBm holds,
    // as a level meets a linear value of its dimension in a comparison.
    for (test_name, measure, expectation) in [
        (
            "mc",
            mc,
            "at_most(sigma(amplitude_ratio(amplitude_db(gains.gain))), q(\"100 1\"), label = \"s\")",
        ),
        (
            "grad",
            grad,
            "at_most(threshold_sensitivity(amplitude_ratio(amplitude_db(gains.gain))), q(\"1e6 1/(V/m)\"), label = \"s\")",
        ),
        (
            "mc",
            mc,
            "at_most(mean(to(to(gains.fraction * q(\"1 mW\"), \"dBm\"), \"W\")), q(\"30 dBm\"), label = \"s\")",
        ),
    ] {
        let found = report(test_name, measure, expectation);
        assert!(found.errors.is_empty(), "{expectation}: {:?}", found.errors);
        assert_eq!(found.measurements.len(), 1, "{expectation}");
    }
    let power = report(
        "mc",
        mc,
        "at_most(mean(to(to(gains.fraction * q(\"1 mW\"), \"dBm\"), \"W\")), q(\"30 dBm\"), label = \"s\")",
    );
    assert_eq!(power.measurements[0].unit, "dBm");

    // `g^34` at run time: states that its normative spelling exceeds the unit
    // grammar's bounds, with no respelling suggestion.
    let g34 = simple_report(
        r#"
        "mc": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most(sigma(gains.fraction * q("1 g^34")), q("100 g^34"), label = "s")],
        ),
        "#,
        &responses,
    );
    assert!(g34.measurements.is_empty());
    assert_eq!(g34.errors.len(), 1, "{:?}", g34.errors);
    let expected_g34 = bounds::arithmetic::samples_unit("sigma", &["g^34"])
        .expect_err("no normative unit")
        .to_string();
    assert!(
        g34.errors[0].message.ends_with(&expected_g34),
        "got {:?}, want suffix {:?}",
        g34.errors[0].message,
        expected_g34
    );
    assert!(!g34.errors[0].message.contains("to("));
}

#[test]
fn static_checker_and_runner_agree_on_unfixed_units_and_bounds() {
    use crate::tests::{PARAMETERS, REQUIREMENTS, descriptors};
    let pool = pool();
    let schema = spec_format::Schema::new(
        descriptors(),
        PARAMETERS,
        REQUIREMENTS,
        "ledare.Condition",
        vec![probe(false)],
        &["inp", "out", "vdd", "vss"].map(String::from),
    )
    .expect("runner test schema");

    let run_with_block = |formulas: &str,
                          tests: &str,
                          req_fields: Vec<(&str, Field)>,
                          block: &BlockUnderTest,
                          responses: &protocol::Responses|
     -> (Vec<String>, SpecReport) {
        let bench_model = bench();
        let text = format!("{formulas}{}", crate::tests::spec_text(tests));
        let spec_model = spec_format::read_spec(&text).expect("the spec reads");
        let static_diags: Vec<String> = spec_format::check(&bench_model, &spec_model, &schema)
            .into_iter()
            .map(|d| d.message)
            .collect();
        let length = Field::Message(message(
            &pool,
            "ledare.Length",
            vec![("nm", Field::I64(1000))],
        ));
        let parameters = message(
            &pool,
            PARAMETERS,
            vec![
                ("bias_current", quantity(&pool, 20.0, "uA")),
                ("fraction", Field::F64(0.25)),
                ("length", length),
            ],
        );
        let mut all_reqs = vec![("load", quantity(&pool, 1e-12, "F"))];
        all_reqs.extend(req_fields);
        let requirements = message(&pool, REQUIREMENTS, all_reqs);
        let custom_messages = crate::scope::Messages::decode(
            pool.clone(),
            PARAMETERS,
            &parameters.encode_to_vec(),
            REQUIREMENTS,
            &requirements.encode_to_vec(),
        )
        .expect("custom messages");
        let expected = ExpectedResults::new(&spec_model, &bench_model, &[probe(false)]);
        let extracted = Extracted::new(pool.clone(), &expected, responses).expect("extractions");
        let found = report(
            &Check {
                bench: &bench_model,
                spec: &spec_model,
                spec_file: "test.spec",
                messages: &custom_messages,
                block,
                plan: &Preparation::default(),
                extracted: &extracted,
                unsimulated: &[],
                shard: Shard::WHOLE,
                defers_layout: false,
                typed: &crate::evaluation::UNTYPED,
            },
            &no_stages(),
        )
        .expect("report runs");
        (static_diags, found)
    };
    let default_block = reported();
    let run_with = |formulas: &str,
                    tests: &str,
                    req_fields: Vec<(&str, Field)>,
                    responses: &protocol::Responses|
     -> (Vec<String>, SpecReport) {
        run_with_block(formulas, tests, req_fields, &default_block, responses)
    };

    let mut mc_responses = protocol::Responses::default();
    for sample in 0..3 {
        mc_responses.responses.push(result(
            &pool,
            &format!("mc/0/samples/{sample}"),
            Some(100.0 + sample as f64),
        ));
    }
    let empty = protocol::Responses::default();

    // A slope per % times a field of no dimension takes no arithmetic, so
    // that no file's spelling chooses what it computes, whether the field
    // is declared % or 1 and whichever of them its file writes: the checker
    // refuses it, and the run, which a model that no checker took reaches,
    // refuses it too, in the evaluator's words.
    let no_arithmetic = "dB/% is a compound unit with a logarithmic part, which takes no arithmetic: compare it, or hold it to a limit or a range in its unit";
    for field in ["fraction_pct", "fraction_one"] {
        let slope_spec = format!(
            r#"
        "mc": test(
            measures = [samples := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most(mean(samples.slope * r().{field}), q("10 dB/%"), label = "s")],
        ),
    "#
        );
        for written in [(1.0, "%"), (0.01, "1")] {
            let (diags, rep) = run_with(
                "",
                &slope_spec,
                vec![(field, quantity(&pool, written.0, written.1))],
                &mc_responses,
            );
            assert_eq!(diags.len(), 1, "{field} {written:?}: {diags:?}");
            assert!(
                diags[0].contains(no_arithmetic),
                "{field} {written:?}: {diags:?}"
            );
            assert!(rep.measurements.is_empty(), "{field} {written:?}");
            assert_eq!(rep.errors.len(), 1, "{field} {written:?}: {:?}", rep.errors);
            assert!(
                rep.errors[0].message.contains(no_arithmetic),
                "{field} {written:?}: {:?}",
                rep.errors[0].message
            );
        }
    }
    // An axis that a spec authors, which no field declares, may write the
    // fraction in % or in 1: the slope times it would be 1 dB of 0.1 % and a
    // slope still of 0.001 in 1. Both spellings are refused alike, by the
    // checker and by the run.
    for written in [r#"q("0.1 %")"#, r#"q("0.001 1")"#] {
        let tests = format!(
            r#"
        "check": test(
            conditions = sweep("fraction", {written}),
            expect = [at_most(q("10 dB/%") * condition()["fraction"], q("2 dB"), label = "s")],
        ),
    "#
        );
        let (diags, rep) = run_with("", &tests, Vec::new(), &empty);
        assert_eq!(diags.len(), 1, "{written}: {diags:?}");
        assert!(diags[0].contains(no_arithmetic), "{written}: {diags:?}");
        assert!(rep.measurements.is_empty(), "{written}");
        assert_eq!(rep.errors.len(), 1, "{written}: {:?}", rep.errors);
        assert!(
            rep.errors[0].message.contains(no_arithmetic),
            "{written}: {:?}",
            rep.errors[0].message
        );
    }

    // A compound unit with a logarithmic part takes no band, as a value or
    // as a target: a density in dB/Hz may be a noise density or a filter's
    // slope, so its unit names no tolerance. A value written so the checker
    // refuses, and the run too, which a model that no checker took reaches.
    let no_band = |named: &str, unit: &str| {
        format!(
            "{named} in {unit} takes no within, as a unit with a logarithmic part over another names no tolerance: state the ends of its range, between(value, low, high)"
        )
    };
    for (expectation, words) in [
        (
            r#"within(q("1 dB/Hz"), q("2 dB/Hz"), absolute = q("1 dB"), label = "d")"#,
            no_band("d: a value", "dB/Hz"),
        ),
        (
            r#"within(q("1 W/Hz"), q("0 dBm/Hz"), factor = q("1 dB"), label = "d")"#,
            no_band("d: a target", "dBm/Hz"),
        ),
    ] {
        let tests = format!(
            r#"
        "check": test(
            expect = [{expectation}],
        ),
    "#
        );
        let (diags, rep) = run_with("", &tests, Vec::new(), &empty);
        assert_eq!(diags, std::slice::from_ref(&words));
        assert!(rep.measurements.is_empty());
        assert_eq!(rep.errors.len(), 1, "{:?}", rep.errors);
        assert!(
            rep.errors[0].message.ends_with(&words),
            "{:?}",
            rep.errors[0].message
        );
    }
    // Its range, which `between` states, it takes.
    let density_range = r#"
        "check": test(
            expect = [between(q("1 dB/Hz"), q("0 dB/Hz"), q("2 dB/Hz"), label = "d")],
        ),
    "#;
    let (diags, rep) = run_with("", density_range, Vec::new(), &empty);
    assert!(diags.is_empty(), "{diags:?}");
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(rep.measurements.len(), 1);

    // Round 2 finding 1: `max_offset` declared `V`: `within(q("1 V"),
    // q("0 dBV"), factor = r().max_offset - q("1 V"))` checks, its tolerance
    // unfixed, as on `origin/main`, and fails at run time: a factor about a
    // level is in dB, and a difference of volts is none.
    let var_diff_spec = r#"
        "check": test(
            expect = [within(q("1 V"), q("0 dBV"), factor = r().max_offset - q("1 V"), label = "v")],
        ),
    "#;
    let (diags, rep) = run_with(
        "",
        var_diff_spec,
        vec![("max_offset", quantity(&pool, 1.0, "V"))],
        &empty,
    );
    assert!(diags.is_empty(), "var_diff: {diags:?}");
    assert!(rep.measurements.is_empty());
    assert_eq!(rep.errors.len(), 1, "var_diff: {:?}", rep.errors);

    // Round 2 finding 2: with formula `x = r().max_offset` (declared `V`),
    // `q("2 dBV") - (x - x)`, a level less a linear value, is refused, by the
    // checker and by the run alike.
    let nested_sub_spec = r#"
        "check": test(
            expect = [within(q("1 V"), x, factor = q("5 dBV") - (q("2 dBV") - (x - x)), label = "v")],
        ),
    "#;
    let (diags, rep) = run_with(
        "x = r().max_offset\n\n",
        nested_sub_spec,
        vec![("max_offset", quantity(&pool, 1.0, "V"))],
        &empty,
    );
    assert_eq!(diags.len(), 1, "nested_sub: {diags:?}");
    assert!(
        diags[0].contains("a level composes with a gain in dB alone"),
        "nested_sub: {diags:?}"
    );
    assert!(rep.measurements.is_empty());
    assert_eq!(rep.errors.len(), 1, "nested_sub: {:?}", rep.errors);

    // Round 2 finding 3: `long_mass` declared `g^34` + 45 `*1` factors (94
    // chars), supplied `g^34`: `r().long_mass * q("1 g^2") * p().length` checks
    // (using `m` as `origin/main` did: 100 chars) and records against `g^36*m`,
    // both directly and through a formula `w = p().length`.
    for (formulas, expr) in [
        ("", r#"r().long_mass * q("1 g^2") * p().length"#),
        ("w = p().length\n\n", r#"r().long_mass * q("1 g^2") * w"#),
    ] {
        let long_mass_spec = format!(
            r#"
            "check": test(
                expect = [at_most({expr}, q("1 g^36*m"), label = "s")],
            ),
            "#
        );
        let (diags, rep) = run_with(
            formulas,
            &long_mass_spec,
            vec![("long_mass", quantity(&pool, 1.0, "g^34"))],
            &empty,
        );
        assert!(diags.is_empty(), "{expr}: {diags:?}");
        assert!(rep.errors.is_empty(), "{expr}: {:?}", rep.errors);
        assert_eq!(rep.measurements.len(), 1, "{expr}");
        assert_eq!(rep.measurements[0].unit, "g^36*m", "{expr}");
    }

    // Round 1 finding 3: `r().span_power` declared `ym^16`, supplied `m^16`,
    // multiplied twice by exact-length `p().length` (`nm`): checks (using `m`
    // as `origin/main` did) and records against `m^18`.
    let span_power_spec = r#"
        "check": test(
            expect = [at_most(r().span_power * p().length * p().length, q("1 m^18"), label = "s")],
        ),
    "#;
    let (diags, rep) = run_with(
        "",
        span_power_spec,
        vec![("span_power", quantity(&pool, 1.0, "m^16"))],
        &empty,
    );
    assert!(diags.is_empty(), "{diags:?}");
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(rep.measurements.len(), 1);

    // And an already-normative unfixed operand (`r().span` declared `m`,
    // supplied `Qm`) canceling a literal `ym^16 * nm * nm` also checks and
    // records.
    let span_cancel_spec = r#"
        "check": test(
            expect = [at_most(r().span * q("1 ym^16") * p().length * p().length, q("1 m^19"), label = "s")],
        ),
    "#;
    let (diags, rep) = run_with(
        "",
        span_cancel_spec,
        vec![("span", quantity(&pool, 1.0, "Qm"))],
        &empty,
    );
    assert!(diags.is_empty(), "{diags:?}");
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(rep.measurements.len(), 1);

    // Round 3 finding 1: five tables each alternating `p().length` and
    // `q("1 m")` check (staying under the 16-choice cap because lengths stay
    // typed in `m`) and record all 32 passes.
    let five_tables_formulas = r#"
x0 = {0: p().length, 1: q("1 m")}[condition()["a0"]]
x1 = {0: p().length, 1: q("1 m")}[condition()["a1"]]
x2 = {0: p().length, 1: q("1 m")}[condition()["a2"]]
x3 = {0: p().length, 1: q("1 m")}[condition()["a3"]]
x4 = {0: p().length, 1: q("1 m")}[condition()["a4"]]

"#;
    let five_tables_tests = r#"
        "tables": test(
            conditions = sweep("a0", q("0 1"), q("1 1")) * sweep("a1", q("0 1"), q("1 1")) * sweep("a2", q("0 1"), q("1 1")) * sweep("a3", q("0 1"), q("1 1")) * sweep("a4", q("0 1"), q("1 1")),
            expect = [at_most(x0 + x1 + x2 + x3 + x4, q("6 m"), label = "case")],
        ),
    "#;
    let (diags, rep) = run_with(five_tables_formulas, five_tables_tests, vec![], &empty);
    assert!(diags.is_empty(), "five_tables: {diags:?}");
    assert!(rep.errors.is_empty(), "five_tables: {:?}", rep.errors);
    assert_eq!(rep.measurements.len(), 32);
    assert!(rep.measurements.iter().all(|m| m.passed));

    // Round 3 finding 2: `current_factor_sensitivity` over a length-based
    // 46-factor sample expression checks (using `m`, within the 100-char
    // grammar bound) and records cleanly.
    let mut grad_responses = protocol::Responses::default();
    for case in 0..16 {
        grad_responses.responses.push(result(
            &pool,
            &format!("grad/0/cases/{case}"),
            Some(100.0 + case as f64),
        ));
    }
    let sens_grammar_spec = r#"
        "grad": test(
            measures = [cases := gradients(bench().gain)],
            expect = [at_most(current_factor_sensitivity(p().length * q("1 1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1") * cases.fraction), q("1e-2 m^2"), label = "case")],
        ),
    "#;
    let (diags, rep) = run_with("", sens_grammar_spec, vec![], &grad_responses);
    assert!(diags.is_empty(), "sens_grammar: {diags:?}");
    assert!(rep.errors.is_empty(), "sens_grammar: {:?}", rep.errors);
    assert_eq!(rep.measurements.len(), 1);

    // Round 3 finding 3: `layout().width` is file-backed (`BlockUnderTest`
    // stating `0.5 um`); checker accepts and runner records in `um`.
    let layout_um_block = BlockUnderTest {
        width: MessageField::some(q(0.5, "um")),
        ..reported()
    };
    let layout_um_spec = r#"
        "layout": test(
            expect = [between(layout().width, layout().width, q("1 um"), label = "case")],
        ),
    "#;
    let (diags, rep) = run_with_block("", layout_um_spec, vec![], &layout_um_block, &empty);
    assert!(diags.is_empty(), "layout_um: {diags:?}");
    assert!(rep.errors.is_empty(), "layout_um: {:?}", rep.errors);
    assert_eq!(rep.measurements.len(), 1);
    assert_eq!(rep.measurements[0].unit, "um");
    assert!(rep.measurements[0].passed);

    // Round 3 finding 4: non-exact `within` fallback names exact lengths in
    // `m` (matching `origin/main`).
    let unfixed_diag_spec = r#"
        "check": test(
            expect = [within(q("1 V"), r().max_offset, absolute = p().length, label = "case")],
        ),
    "#;
    let (diags, _) = run_with(
        "",
        unfixed_diag_spec,
        vec![("max_offset", quantity(&pool, 1.0, "V"))],
        &empty,
    );
    assert_eq!(
        diags,
        ["case's tolerance is a difference of its target's, in V, and this is in m"]
    );

    // Round 3 note 5: `-to(..., "dBV")` is refused at check time as on
    // `origin/main` (the `to(...)` node keeps its level kind).
    let negated_conv_spec = r#"
        "check": test(
            expect = [at_most(-to(r().max_offset + to(p().length * q("1 V/m"), "V"), "dBV"), q("1 dBV"), label = "case")],
        ),
    "#;
    let (diags, _) = run_with(
        "",
        negated_conv_spec,
        vec![("max_offset", quantity(&pool, 1.0, "V"))],
        &empty,
    );
    assert_eq!(diags.len(), 1, "negated_conv: {diags:?}");
    assert!(
        diags[0].contains("can't negate dBV"),
        "negated_conv: {diags:?}"
    );

    // Exact `within` bounds (`0 dBV` / `1 dB`) with an unfixed value (`V`
    // declared, supplied `dBV` or `V`) check statically and record in `dBV`.
    let unfixed_val_spec = r#"
        "check": test(
            expect = [within(r().max_offset, q("0 dBV"), factor = q("1 dB"), label = "case")],
        ),
    "#;
    for unit in ["V", "dBV"] {
        let (diags, rep) = run_with(
            "",
            unfixed_val_spec,
            vec![("max_offset", quantity(&pool, 1.0, unit))],
            &empty,
        );
        assert!(diags.is_empty(), "unfixed_val {unit}: {diags:?}");
        assert!(
            rep.errors.is_empty(),
            "unfixed_val {unit}: {:?}",
            rep.errors
        );
        assert_eq!(rep.measurements.len(), 1, "unfixed_val {unit}");
        assert_eq!(rep.measurements[0].unit, "dBV", "unfixed_val {unit}");
    }

    // A requirement of a field of dB, as the OTA's least gain is: the checker
    // types it in dB as the run reads it, so both take its ratio and both
    // refuse it to amplitude_db, which it is in already.
    let gain = protocol::Responses {
        responses: vec![result(&pool, "check/0/gain/0", Some(10.0))],
        ..Default::default()
    };
    let of_db = |expect: &str| {
        let tests = format!(
            r#"
        "check": test(
            measures = [gain := bench().gain],
            expect = [{expect}],
        ),
    "#
        );
        run_with(
            "",
            &tests,
            vec![("min_gain_db", quantity(&pool, 20.0, "dB"))],
            &gain,
        )
    };
    let (diags, rep) =
        of_db(r#"at_least(gain.gain, amplitude_ratio(r().min_gain_db) * q("1 V/V"), label = "g")"#);
    assert!(diags.is_empty(), "{diags:?}");
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    let [measured] = rep.measurements.as_slice() else {
        panic!("one measurement: {:?}", rep.measurements);
    };
    assert_eq!(
        (measured.value, measured.unit.as_str(), measured.passed),
        (10.0, "V/V", true)
    );
    let (diags, rep) =
        of_db(r#"at_least(amplitude_db(gain.gain), amplitude_db(r().min_gain_db), label = "g")"#);
    let in_db = "can't take amplitude_db of dB";
    let already = "it is in dB already, which amplitude_db would state it in";
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].contains(in_db) && diags[0].contains(already),
        "{diags:?}"
    );
    assert!(rep.measurements.is_empty(), "{:?}", rep.measurements);
    assert_eq!(rep.errors.len(), 1, "{:?}", rep.errors);
    let refused = &rep.errors[0].message;
    assert!(
        refused.contains(in_db) && refused.contains(already),
        "{refused}"
    );

    // A collection that a model mixes, a power and then a level, as a field
    // of dimension any may: the run refuses a sum or a spread of it at the
    // level, whichever member comes first, rather than converting the level
    // unasked.
    let mixed_spread = "peak_to_peak(...) is the greatest less the least, and levels, as in dBm";
    for order in [[(1.0, "mW"), (0.0, "dBm")], [(0.0, "dBm"), (1.0, "mW")]] {
        let anythings = Field::List(
            order
                .iter()
                .map(|(value, unit)| quantity(&pool, *value, unit))
                .collect(),
        );
        let mixed = protocol::Responses {
            responses: vec![result_of(
                &pool,
                "check/0/gain/0",
                vec![
                    ("gain", quantity(&pool, 1.0, "V/V")),
                    ("anythings", anythings),
                ],
            )],
            ..Default::default()
        };
        for (expect, words) in [
            (
                r#"at_most(sum(gain.anythings), q("1 W"), label = "s")"#,
                "levels, as in dBm, have no sum",
            ),
            (
                r#"at_most(peak_to_peak(gain.anythings), q("1 W"), label = "s")"#,
                mixed_spread,
            ),
        ] {
            let tests = format!(
                r#"
        "check": test(
            measures = [gain := bench().gain],
            expect = [{expect}],
        ),
    "#
            );
            let (_, rep) = run_with("", &tests, Vec::new(), &mixed);
            assert!(
                rep.measurements.is_empty(),
                "{order:?} {expect}: {:?}",
                rep.measurements
            );
            assert_eq!(rep.errors.len(), 1, "{order:?} {expect}: {:?}", rep.errors);
            assert!(
                rep.errors[0].message.contains(words),
                "{order:?} {expect}: {:?}",
                rep.errors[0].message
            );
        }
    }
    // A spread over the test's conditions alike, of a figure of dimension
    // any that a model gives as a power at one supply and a level at the
    // other.
    for order in [[(1.0, "mW"), (0.0, "dBm")], [(0.0, "dBm"), (1.0, "mW")]] {
        let mixed = protocol::Responses {
            responses: order
                .iter()
                .enumerate()
                .map(|(index, (value, unit))| {
                    result_of(
                        &pool,
                        &format!("check/{index}/gain/0"),
                        vec![
                            ("gain", quantity(&pool, 1.0, "V/V")),
                            ("anything", quantity(&pool, *value, unit)),
                        ],
                    )
                })
                .collect(),
            ..Default::default()
        };
        let tests = r#"
        "check": test(
            conditions = supplies(1.0, 1.2),
            measures = [gain := bench().gain],
            expect = [at_most(peak_to_peak(gain.anything, over = "supply"), q("1 W"), label = "s")],
        ),
    "#;
        let (_, rep) = run_with("", tests, Vec::new(), &mixed);
        assert!(
            rep.measurements.is_empty(),
            "{order:?}: {:?}",
            rep.measurements
        );
        assert!(
            rep.errors.iter().any(|e| e.message.contains(mixed_spread)),
            "{order:?}: {:?}",
            rep.errors
        );
    }
}

/// One-sided plan-vs-run soundness invariant: for every spec case and every
/// extraction, if the run (`report`) records cleanly (`errors.is_empty()`),
/// then static checking (`spec_format::check`) and planning (`plan::plan`)
/// MUST both accept.
///
/// Includes all 41 cases from the earlier agreement suite (#305) plus probes
/// covering tables (including unselected bad cases), keyed dicts, `each`,
/// `worst`, `sum` (including multi-unit keyed weights), mixed `min`/`max`
/// over extracted values, role-keyed and coupling labels, label collisions,
/// and multi-extraction variations over values, map keys, and list lengths.
#[test]
fn plan_accepts_every_cleanly_recorded_run() {
    use crate::conditions::{gradients as gradient_cases, resolve};
    use crate::plan::{Check as PlanCheck, plan as plan_spec};
    use crate::scope::Messages;
    use crate::tests::{
        PARAMETERS, REQUIREMENTS, descriptors as test_descriptors, pdk as test_pdk, spec_text,
    };
    use spec_format::{Formulas, Schema, model::measure};

    #[derive(Clone)]
    struct Extraction {
        name: &'static str,
        gain_base: f64,
        levels: Vec<(&'static str, f64)>,
        errors: Vec<f64>,
    }

    let default_extraction = Extraction {
        name: "default_ab",
        gain_base: 100.0,
        levels: vec![("a", 1.0), ("b", 2.0)],
        errors: vec![0.1, 0.2],
    };
    let alt_keys_extraction = Extraction {
        name: "alt_xyz_len3",
        gain_base: 100.0,
        levels: vec![("x", 1.0), ("y", 2.0), ("z", 3.0)],
        errors: vec![0.1, 0.2, 0.3],
    };
    let low_gain_extraction = Extraction {
        name: "low_gain_2vv",
        gain_base: 2.0,
        levels: vec![("a", 1.0), ("b", 2.0)],
        errors: vec![0.1, 0.2],
    };

    enum Outcome {
        /// Both plan (static + `limit_units`) and run accept.
        BothAccept,
        /// Both plan and run refuse with the same core message.
        BothRefuse {
            message: &'static str,
            expected_plan_errors: usize,
        },
        /// Under `each(...)`, plan refuses naming the written label template
        /// (never expanding it), and run refuses naming the first key.
        PlanTemplateRunKeyed {
            plan_message: &'static str,
            run_message: &'static str,
        },
        /// The static checker refuses in its words, where it knows the
        /// labels, and the run in the report's, where it assembles them.
        PlanAndRunRefuse {
            plan_message: &'static str,
            run_message: &'static str,
        },
        /// Plan accepts (outside the narrow 3-predicate rule, or `Unknown`);
        /// run refuses.
        RunOnlyRefuses { run_message: &'static str },
        /// Plan accepts; across extractions the run may accept or refuse,
        /// and whenever the run records cleanly, the one-sided invariant
        /// holds (and at least one extraction records cleanly).
        PlanAcceptsRunVaries,
    }

    struct Case {
        name: &'static str,
        spec_src: String,
        requirements: Vec<(&'static str, f64, &'static str)>,
        threshold_gradient: Option<(f64, &'static str)>,
        extractions: Vec<Extraction>,
        expect: Outcome,
    }

    fn strip_location(message: &str) -> (Option<u32>, &str) {
        if let Some(rest) = message.strip_prefix("test.spec:")
            && let Some((line_str, after_line)) = rest.split_once(':')
            && let Ok(line) = line_str.parse::<u32>()
            && let Some((col_str, body)) = after_line.split_once(": ")
            && col_str.parse::<u32>().is_ok()
        {
            return (Some(line), body);
        }
        (None, message)
    }

    fn strip_provenance(body: &str) -> &str {
        if let Some((prefix, suffix)) = body.rsplit_once(" (")
            && suffix.ends_with(')')
            && suffix.contains(" is in ")
        {
            return prefix;
        }
        body
    }

    let pool = pool();
    let bench = bench();
    let types = [probe(false)];
    let pdk = test_pdk();

    let run_case = |case: &Case| {
        let mut req_fields = vec![("load", quantity(&pool, 1e-12, "F"))];
        for (name, val, unit) in &case.requirements {
            req_fields.push((name, quantity(&pool, *val, unit)));
        }
        let parameters = message(
            &pool,
            PARAMETERS,
            vec![
                ("bias_current", quantity(&pool, 5.0, "uA")),
                ("fraction", Field::F64(0.25)),
            ],
        );
        let requirements = message(&pool, REQUIREMENTS, req_fields);
        let msgs = Messages::decode(
            pool.clone(),
            PARAMETERS,
            &parameters.encode_to_vec(),
            REQUIREMENTS,
            &requirements.encode_to_vec(),
        )
        .expect("messages");

        let mut blk = reported();
        if let Some((val, unit)) = case.threshold_gradient {
            blk.threshold_gradient = MessageField::some(q(val, unit));
        }
        if case.name.starts_with("layout_width_um_") {
            blk.width = MessageField::some(q(5.0, "um"));
        }
        blk.coupling.insert(
            "ibias".to_string(),
            Coupling {
                aggressors: BTreeMap::from([
                    ("a".to_string(), q(1e-15, "F")),
                    ("b".to_string(), q(2e-15, "F")),
                ]),
                ..Default::default()
            },
        );

        let parsed = spec_format::read_spec(&case.spec_src)
            .unwrap_or_else(|e| panic!("case {}: spec failed to parse: {e:?}", case.name));

        // Path 1: static check + plan-time check (the exact path `spec_runner plan` takes).
        let ports: Vec<String> = ["inp", "out", "vdd", "vss"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let schema = Schema::new(
            test_descriptors(),
            PARAMETERS,
            REQUIREMENTS,
            "ledare.Condition",
            types.to_vec(),
            &ports,
        )
        .expect("schema");
        let (static_diags, typed) = spec_format::check_typed(&bench, &parsed, &schema);
        let plan_errs: Vec<String> = if !static_diags.is_empty() {
            static_diags
                .into_iter()
                .map(|d| match d.at {
                    Some(at) => format!("test.spec:{}:{}: {}", at.line, at.column, d.message),
                    None => format!("test.spec: {}", d.message),
                })
                .collect()
        } else {
            let check = PlanCheck {
                bench: &bench,
                bench_file: "test.bench",
                spec: &parsed,
                spec_file: "test.spec",
                types: &types,
                pool: pool.clone(),
                messages: &msgs,
                block: &blk,
                stages: 1,
                unsimulated: &[],
                defers_layout: false,
            };
            match plan_spec(&check) {
                Ok(_) => Vec::new(),
                Err(errs) => errs,
            }
        };

        // Path 2: evaluation + summary on each extraction.
        let spec_formulas = Formulas::of(&parsed.formulas, "test.spec").expect("spec formulas");
        let mut clean_runs = 0usize;
        let mut failed_runs = 0usize;

        for extraction in &case.extractions {
            let mut response_list = Vec::new();
            for test in &parsed.tests {
                let expanded = spec_formulas
                    .expanded(&test.conditions, &test.added, "test.spec")
                    .expect("expanded conditions");
                let conditions = resolve(&expanded, &pdk).expect("resolved conditions");
                for (index, condition) in conditions.iter().enumerate() {
                    for found in &test.measures {
                        let count = match &found.population {
                            Some(measure::Population::MonteCarlo(pop)) => pop.samples as usize,
                            Some(measure::Population::Gradients(_)) => {
                                gradient_cases(condition).len()
                            }
                            None => 1,
                        };
                        for sample in 0..count {
                            let id = format!("{}/{index}/{}/{sample}", test.name, found.name);
                            let g = extraction.gain_base + sample as f64;
                            let levels_entries: Vec<(MapKey, Field)> = extraction
                                .levels
                                .iter()
                                .map(|(k, v)| {
                                    (MapKey::String((*k).to_string()), quantity(&pool, *v, "V"))
                                })
                                .collect();
                            let error_items: Vec<Field> = extraction
                                .errors
                                .iter()
                                .map(|v| quantity(&pool, *v, "V"))
                                .collect();
                            response_list.push(protocol::Response {
                                id,
                                outcome: Some(protocol::response::Outcome::Result(Box::new(
                                    protocol::Packed {
                                        type_name: RESULT.to_string(),
                                        payload: message(
                                            &pool,
                                            RESULT,
                                            vec![
                                                ("gain", quantity(&pool, g, "V/V")),
                                                (
                                                    "fraction",
                                                    quantity(
                                                        &pool,
                                                        1.0 + 0.01 * sample as f64,
                                                        "1",
                                                    ),
                                                ),
                                                (
                                                    "levels",
                                                    Field::Map(MapValue::from_entries(
                                                        levels_entries,
                                                    )),
                                                ),
                                                ("errors", Field::List(error_items)),
                                                (
                                                    "channel_length",
                                                    Field::Message(message(
                                                        &pool,
                                                        "ledare.Length",
                                                        vec![("um", Field::F64(0.18))],
                                                    )),
                                                ),
                                            ],
                                        )
                                        .encode_to_vec(),
                                        ..Default::default()
                                    },
                                ))),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
            let responses = protocol::Responses {
                responses: response_list,
                ..Default::default()
            };
            let expected_results = ExpectedResults::new(&parsed, &bench, &types);
            let extracted =
                Extracted::new(pool.clone(), &expected_results, &responses).expect("extractions");
            let rep = report(
                &Check {
                    bench: &bench,
                    spec: &parsed,
                    spec_file: "test.spec",
                    messages: &msgs,
                    block: &blk,
                    plan: &Preparation::default(),
                    extracted: &extracted,
                    unsimulated: &[],
                    shard: Shard::WHOLE,
                    defers_layout: false,
                    typed: &typed,
                },
                &no_stages(),
            );

            // Hard one-sided invariant checked on EVERY case and EVERY extraction:
            // if the run recorded cleanly, plan MUST have accepted.
            let run_clean = matches!(&rep, Ok(r) if r.errors.is_empty());
            if run_clean {
                clean_runs += 1;
                assert!(
                    plan_errs.is_empty(),
                    "ONE-SIDED INVARIANT VIOLATED in case {} (extraction {}): run recorded \
                     cleanly, but plan refused with: {plan_errs:?}",
                    case.name,
                    extraction.name
                );
            } else {
                failed_runs += 1;
            }

            let run_error_text = match &rep {
                Ok(r) if !r.errors.is_empty() => Some(r.errors[0].message.clone()),
                Ok(_) => None,
                Err(why) => Some(why.clone()),
            };

            match &case.expect {
                Outcome::BothAccept => {
                    assert!(
                        plan_errs.is_empty(),
                        "case {} ({}): expected plan to accept, got {plan_errs:?}",
                        case.name,
                        extraction.name
                    );
                    assert!(
                        run_clean,
                        "case {} ({}): expected run to record cleanly, got {run_error_text:?}",
                        case.name, extraction.name
                    );
                }
                Outcome::BothRefuse {
                    message,
                    expected_plan_errors,
                } => {
                    assert_eq!(
                        plan_errs.len(),
                        *expected_plan_errors,
                        "case {} ({}): expected {expected_plan_errors} plan error(s), got {plan_errs:?}",
                        case.name,
                        extraction.name
                    );
                    let run_msg = run_error_text.as_deref().unwrap_or_else(|| {
                        panic!(
                            "case {} ({}): expected run to refuse",
                            case.name, extraction.name
                        )
                    });
                    let (plan_line, plan_body) = strip_location(&plan_errs[0]);
                    let plan_core = strip_provenance(plan_body);
                    let (run_line, run_body) = strip_location(run_msg);
                    assert_eq!(
                        plan_core, *message,
                        "case {} ({}): plan message mismatch (full: {:?})",
                        case.name, extraction.name, plan_errs[0]
                    );
                    assert_eq!(
                        run_body, *message,
                        "case {} ({}): run message mismatch (full: {:?})",
                        case.name, extraction.name, run_msg
                    );
                    if let (Some(pl), Some(rl)) = (plan_line, run_line) {
                        assert_eq!(
                            pl, rl,
                            "case {} ({}): plan line {pl} != run line {rl}",
                            case.name, extraction.name
                        );
                    }
                }
                Outcome::PlanTemplateRunKeyed {
                    plan_message,
                    run_message,
                }
                | Outcome::PlanAndRunRefuse {
                    plan_message,
                    run_message,
                } => {
                    assert_eq!(
                        plan_errs.len(),
                        1,
                        "case {} ({}): expected 1 plan error, got {plan_errs:?}",
                        case.name,
                        extraction.name
                    );
                    let run_msg = run_error_text.as_deref().unwrap_or_else(|| {
                        panic!(
                            "case {} ({}): expected run to refuse",
                            case.name, extraction.name
                        )
                    });
                    let (plan_line, plan_body) = strip_location(&plan_errs[0]);
                    let plan_core = strip_provenance(plan_body);
                    let (run_line, run_body) = strip_location(run_msg);
                    assert_eq!(
                        plan_core, *plan_message,
                        "case {} ({}): plan message mismatch (full: {:?})",
                        case.name, extraction.name, plan_errs[0]
                    );
                    assert!(
                        run_body.ends_with(run_message),
                        "case {} ({}): run message {:?} did not end with {:?}",
                        case.name,
                        extraction.name,
                        run_body,
                        run_message
                    );
                    if let (Some(pl), Some(rl)) = (plan_line, run_line) {
                        assert_eq!(
                            pl, rl,
                            "case {} ({}): plan line {pl} != run line {rl}",
                            case.name, extraction.name
                        );
                    }
                }
                Outcome::RunOnlyRefuses { run_message } => {
                    assert!(
                        plan_errs.is_empty(),
                        "case {} ({}): expected plan to accept, got {plan_errs:?}",
                        case.name,
                        extraction.name
                    );
                    let run_msg = run_error_text.as_deref().unwrap_or_else(|| {
                        panic!(
                            "case {} ({}): expected run to refuse",
                            case.name, extraction.name
                        )
                    });
                    let (_, run_body) = strip_location(run_msg);
                    assert_eq!(
                        run_body, *run_message,
                        "case {} ({}): run message mismatch (full: {:?})",
                        case.name, extraction.name, run_msg
                    );
                }
                Outcome::PlanAcceptsRunVaries => {
                    assert!(
                        plan_errs.is_empty(),
                        "case {} ({}): expected plan to accept, got {plan_errs:?}",
                        case.name,
                        extraction.name
                    );
                }
            }
        }

        if matches!(case.expect, Outcome::PlanAcceptsRunVaries) {
            assert!(
                clean_runs > 0 && failed_runs > 0,
                "case {}: expected at least one clean and one failing extraction (clean={clean_runs}, failed={failed_runs})",
                case.name
            );
        }
    };

    let one = || vec![default_extraction.clone()];
    let two_keys = || vec![default_extraction.clone(), alt_keys_extraction.clone()];
    let two_gains = || vec![default_extraction.clone(), low_gain_extraction.clone()];

    let cases = vec![
        // === 1. Tables & keyed dicts (from #305 + Round 1 & Round 2 probes) ===
        // Round 2 probe: table whose cases have file-backed units, all matching
        // `within`'s tolerance; run records cleanly -> plan accepts (and a
        // formula over that table also accepts).
        Case {
            name: "table_file_backed_cases_in_within_accepted",
            spec_src: r#"
target = {0: r().low, 1: r().high}[condition()["mode"]]
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            conditions = sweep("mode", q("0 1"), q("1 1")),
            measures = [m := bench().gain],
            expect = [within(m.levels["a"], target, absolute = q("1 V"), label = "g")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![("low", 0.5, "V"), ("high", 1.5, "V")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        // Table whose cases a file spells in mV and in V in `within`:
        // `Held::Table` is Unknown at plan (never imitates table selection),
        // and the report records the label in its typed unit, the first
        // case's, so that no file's spelling decides whether it is accepted.
        Case {
            name: "table_mixed_file_units_in_within_recorded_in_its_typed_unit_accepted",
            spec_src: r#"
raw = {0: r().low, 1: r().high}[condition()["mode"]]
target = raw * 1
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            conditions = sweep("mode", q("0 1"), q("1 1")),
            measures = [m := bench().gain],
            expect = [within(m.levels["a"], target, absolute = q("1 V"), label = "g")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![("low", 500.0, "mV"), ("high", 1.5, "V")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "keyed_dict_distinct_linear_units_per_key_accepted",
            spec_src: r#"
bounds = {"a": r().low, "b": r().high}
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            measures = [m := bench().gain],
            expect = [at_least(each(m.levels), each(bounds * to((m.levels / m.levels) / q("1 V/V"), "1")), label = "lvl_{}")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![("low", 100.0, "mV"), ("high", 1.0, "V")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        // Round 2 probe: `sum(...)` over keyed dict with multi-unit entries (`mV` and `V`).
        Case {
            name: "sum_over_keyed_dict_multi_unit_entries_accepted",
            spec_src: r#"
swings = {"a": q("500 mV"), "b": q("1 V")}
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            expect = [at_most(sum(abs(layout().coupling["ibias"]) * swings), q("10 fC"), label = "charge")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        // === 2. Mixed min/max and differences of levels (incl. multi-extraction) ===
        Case {
            name: "min_mixed_held_in_db_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [at_most(min(q("40 dB"), q("0 dB") / q("0 dB")), q("1 dB"), label = "gain")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        // Multi-extraction probe: `min` over extracted `amplitude_db(m.gain)`
        // and `q("20 dB") / q("5 dB")`, run with both gain = 100 V/V (40 dB,
        // min picks the quotient) and gain = 2 V/V (6.02 dB, min picks the
        // gain).
        Case {
            name: "min_mixed_extracted_two_values_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [at_least(min(amplitude_db(m.gain), q("20 dB") / q("5 dB")), q("1 dB"), label = "gain")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: two_gains(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "max_all_differences_held_in_db_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [at_most(max(q("10 dBV") / q("5 dBV"), q("20 dBV") / q("10 dBV")), q("20 dB"), label = "diff")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        // === 3. Authored dicts, coupling labels, extraction keys & label collisions ===
        Case {
            name: "each_authored_dict_label_typed_in_two_units_refused_both",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [
                at_least(each({"a": q("1 V")}), q("1 V"), label = "voltage_{}"),
                at_least(q("1 V"), q("1000 mV"), label = "voltage_a"),
            ],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::PlanAndRunRefuse {
                plan_message: "voltage_a labels expectations of test t whose limits are typed in V and in mV: a label is recorded in one unit, so state their limits in one, or give each a label of its own",
                run_message: "test_t/voltage_a is held to limits that the checker types in V and in mV: a label is recorded in one unit, so expectations that share it state their limits in one",
            },
        },
        Case {
            name: "each_authored_dict_tolerance_names_template_at_plan_and_key_at_run",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(each({"a": q("1 V")}), r().target, factor = q("10 mV"), label = "gain_{}")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::PlanTemplateRunKeyed {
                plan_message: "gain_{}: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in mV",
                run_message: "gain_a: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in mV",
            },
        },
        Case {
            name: "each_authored_dict_reverse_order_names_template_at_plan_and_first_key_at_run",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(each({"b": q("1 V"), "a": q("1 V")}), r().target, factor = q("10 mV"), label = "gain_{}")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::PlanTemplateRunKeyed {
                plan_message: "gain_{}: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in mV",
                run_message: "gain_b: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in mV",
            },
        },
        Case {
            name: "each_coupling_known_keys_collision_left_to_run",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [
                at_most(each(layout().coupling["ibias"]), q("10 fF"), label = "c_{}"),
                at_most(q("1 fF"), q("1e-15 F"), label = "c_a"),
            ],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::RunOnlyRefuses {
                run_message: "test_t/c_a is held to limits that the checker types in F and in fF: a label is recorded in one unit, so expectations that share it state their limits in one",
            },
        },
        // Label collision with same unit is valid at both plan and run.
        Case {
            name: "each_coupling_same_unit_overlap_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [
                at_most(each(layout().coupling["ibias"]), q("10 fF"), label = "c_{}"),
                at_most(q("1 fF"), q("10 fF"), label = "c_a"),
            ],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        // Multi-extraction probe: extraction-only map keys `m.levels`.
        // Extraction `default_ab` (keys "a", "b") has no collision with "lvl_x" -> run clean!
        // Extraction `alt_xyz_len3` (keys "x", "y", "z") collides on "lvl_x" in V vs mV -> run refuses!
        Case {
            name: "extraction_only_map_keys_collision_varies_across_extractions",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [
                at_least(each(m.levels), q("0 V"), label = "lvl_{}"),
                at_least(q("1 V"), q("500 mV"), label = "lvl_x"),
            ],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: two_keys(),
            expect: Outcome::PlanAcceptsRunVaries,
        },
        Case {
            name: "extraction_only_map_keys_collision_left_to_run",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [
                at_least(each(m.levels), q("0 V"), label = "lvl_{}"),
                at_least(q("1 V"), q("500 mV"), label = "lvl_a"),
            ],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::RunOnlyRefuses {
                run_message: "test_t/lvl_a is held to limits that the checker types in V and in mV: a label is recorded in one unit, so expectations that share it state their limits in one",
            },
        },
        // A key that the run's map gives and a label written out, typed
        // alike in V, one bound by a requirement that its file states in mV:
        // the report records the label in V, its typed unit.
        Case {
            name: "extraction_only_map_key_and_label_typed_alike_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [
                at_least(each(m.levels), r().target, label = "lvl_{}"),
                at_least(m.levels["a"], q("0.1 V"), label = "lvl_a"),
            ],
        ),
        "#,
            ),
            requirements: vec![("target", 100.0, "mV")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "extraction_only_map_keys_tolerance_names_template_at_plan_and_key_at_run",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(each(m.levels), r().target, factor = q("10 mV"), label = "v_{}")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            extractions: two_keys(),
            expect: Outcome::PlanTemplateRunKeyed {
                plan_message: "v_{}: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in mV",
                run_message: ": a factor about a target in V is a number of at least 1, factor = 1.1, not a value in mV",
            },
        },
        // Multi-extraction probe: repeated list `m.errors` across len 2 and len 3.
        Case {
            name: "repeated_list_scalar_bounds_across_list_lengths_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [
                between(m.errors[0], m.errors[1], q("1 V"), label = "err_range"),
                at_most(sum(m.errors), q("2 V"), label = "err_sum"),
                at_most(each(m.errors), q("1 V"), label = "err_{}"),
            ],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: two_keys(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "repeated_list_measured_scalar_bound_mismatch_refused_both",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [between(m.errors[0], m.errors[1], r().low, label = "err_range")],
        ),
        "#,
            ),
            requirements: vec![("low", -6.0, "dBV")],
            threshold_gradient: None,
            extractions: two_keys(),
            expect: Outcome::BothRefuse {
                message: "err_range: a range's bounds are in units of one kind that convert into each other, not in V and dBV",
                expected_plan_errors: 1,
            },
        },
        // Multi-extraction probe: indexing `m.errors[2]` fails on a 2-element
        // extraction and records cleanly on a 3-element extraction; plan accepts.
        Case {
            name: "repeated_list_index_varies_across_extractions",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(m.errors[0], m.errors[2], absolute = q("1 V"), label = "err2")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: two_keys(),
            expect: Outcome::PlanAcceptsRunVaries,
        },
        // === 4. Multi-unit sweeps ===
        Case {
            name: "multi_unit_sweep_within_recorded_in_its_typed_unit_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("iin", q("5 uA"), q("1 mA")),
            expect = [within(q("5 uA"), condition()["iin"], absolute = q("1 uA"), label = "current")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "sweep_within_tolerance_mismatch",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("iin", q("1 mA")),
            expect = [within(q("1 mA"), condition()["iin"], factor = q("10 uA"), label = "current")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "current: a factor about a target in mA is a number of at least 1, factor = 1.1, not a value in uA",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "multi_unit_sweep_at_least_recorded_in_its_typed_unit_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("iin", q("5 uA"), q("1 mA")),
            expect = [at_least(q("2 mA"), condition()["iin"], label = "current")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "multi_unit_sweep_between_recorded_in_its_typed_unit_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("iin", q("5 uA"), q("1 mA")),
            expect = [between(q("5 uA"), condition()["iin"], q("10 mA"), label = "current")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "multi_unit_sweep_relative_band_recorded_in_its_typed_unit_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("iin", q("5 uA"), q("1 mA")),
            expect = [within(p().bias_current, condition()["iin"], relative = 0.5, label = "i")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "sweep_relative_band_about_dbm_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("p", q("0 dBm"), q("10 dBm")),
            expect = [within(q("0 dBm"), condition()["p"], relative = 0.05, label = "pwr")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "pwr: a band about a target in dBm is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not relative",
                expected_plan_errors: 1,
            },
        },
        // === 5. Statistics without normative unit (#311 static + file-backed run) ===
        Case {
            name: "sigma_of_db_samples_refused_statically",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most(sigma(amplitude_db(gains.gain)), q("1 dB"), label = "s")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "sigma(...) is the standard deviation, and samples in dB are ratios written as their logarithms, which compose by ratio: sigma(amplitude_ratio(x)) or sigma(power_ratio(x)) is the spread of their ratios, and geometric_sigma(x) the spread of their dB",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "mean_of_db_samples_refused_statically",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_least(mean(amplitude_db(gains.gain)), q("1 dB"), label = "s")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "mean(...) is the arithmetic mean, and samples in dB are ratios written as their logarithms, which compose by ratio: mean(amplitude_ratio(x)) or mean(power_ratio(x)) is the mean of their ratios, and geometric_mean(x) the mean of their dB",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "threshold_sensitivity_of_db_samples_refused_statically",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [gains := gradients(bench().gain)],
            expect = [at_most(threshold_sensitivity(amplitude_db(gains.gain)), q("1 dB/(V/m)"), label = "s")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "threshold_sensitivity(...) of samples in dB would be in a compound unit with a logarithmic part, which no arithmetic makes: take it of their ratios, threshold_sensitivity(amplitude_ratio(x)) or threshold_sensitivity(power_ratio(x))",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "current_factor_sensitivity_of_db_samples_refused_statically",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [gains := gradients(bench().gain)],
            expect = [at_most(current_factor_sensitivity(amplitude_db(gains.gain)), q("1 dB/(%/mm)"), label = "s")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "current_factor_sensitivity(...) of samples in dB would be in a compound unit with a logarithmic part, which no arithmetic makes: take it of their ratios, current_factor_sensitivity(amplitude_ratio(x)) or current_factor_sensitivity(power_ratio(x))",
                expected_plan_errors: 1,
            },
        },
        // === 6. File-backed requirements, nested to(...), reference levels, process(), at=pvt, sum of products, every ===
        Case {
            name: "relative_band_about_file_db_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(amplitude_db(m.gain), r().min_dc_gain, relative = 0.05, label = "dc_gain")],
        ),
        "#,
            ),
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "dc_gain: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not relative",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "between_file_mv_and_v_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [between(q("500 mV"), r().low, r().high, label = "window")],
        ),
        "#,
            ),
            requirements: vec![("low", 100.0, "mV"), ("high", 1.0, "V")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "within_file_v_and_mv_tol_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(q("1 V"), r().target, absolute = q("10 mV"), label = "vref")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "within_dbm_target_mw_tolerance_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(q("0 dBm"), q("0 dBm"), factor = q("1 mW"), label = "pwr")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "pwr: a factor about a target in dBm is in dB, factor = q(\"0.05 dB\"), not in mW",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "within_dbv_reference_level_tolerance_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(q("0 dBV"), q("0 dBV"), factor = q("1 dBV"), label = "lvl")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "lvl: a factor about a target in dBV is in dB, factor = q(\"0.05 dB\"), not in dBV",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "nested_to_within_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(amplitude_db(m.gain), to(r().min_dc_gain, "dB"), factor = q("1 V/V"), label = "nested")],
        ),
        "#,
            ),
            requirements: vec![("min_dc_gain", 40.0, "dB")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "nested: a factor about a target in dB is in dB, factor = q(\"0.05 dB\"), not in V/V",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "at_pvt_limit_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().nominal_gain],
            expect = [within(amplitude_db(m.gain), r().min_dc_gain, absolute = q("10 V/V"), label = "nom")],
        ),
        "#,
            ),
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "nom: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "sum_of_products_multi_unit_sweep_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = corners("tt") * sweep("iin", q("5 uA")) + corners("ff") * sweep("iin", q("1 mA")),
            expect = [within(q("5 uA"), condition()["iin"], absolute = q("1 uA"), label = "cur")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "every_over_result_map_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(worst(m.levels), r().target, factor = q("10 mV"), label = "all_v")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            extractions: two_keys(),
            expect: Outcome::BothRefuse {
                message: "all_v: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in mV",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "every_over_result_map_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(worst(m.levels), r().target, absolute = q("2 V"), label = "all_v")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            extractions: two_keys(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "process_gradient_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(q("10 V/m"), process().threshold_gradient, factor = q("1 mV/mm"), label = "grad")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: Some((10.0, "V/m")),
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "grad: a factor about a target in V/m is a number of at least 1, factor = 1.1, not a value in mV/mm",
                expected_plan_errors: 1,
            },
        },
        // === 7. Deep plain-value formula chains (regression for stack overflow) ===
        // 3,000 chained Hz formulas exceed both the 2 MiB thread-stack overflow
        // threshold (n=523 fastbuild, n=1854 opt) and the 8 MiB main-thread
        // threshold (n=2134 fastbuild) at e8e8a9caf; iterative in-order
        // resolution accepts it cleanly and matches the run.
        Case {
            name: "deep_formula_chain_hz_accepted",
            spec_src: {
                let chain_len = 3000usize;
                let mut src = String::from("f0 = q(\"1 Hz\") * 1\n");
                for i in 1..chain_len {
                    src.push_str(&format!("f{i} = f{} * 1\n", i - 1));
                }
                let last = chain_len - 1;
                src.push_str(&format!(
                    r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {{
        "t": test(
            expect = [within(q("1 Hz"), f{last}, absolute = q("1 Hz"), label = "freq")],
        ),
    }},
)
"#
                ));
                src
            },
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        // Deep chain whose root formula reads a file field in dB and propagates
        // it through 3,000 formulas to a `within` with a V/V tolerance: passes
        // static check, refused at plan (with provenance) and at run.
        Case {
            name: "deep_formula_chain_file_db_tolerance_refused",
            spec_src: {
                let chain_len = 3000usize;
                let mut src = String::from("f0 = r().min_dc_gain ** 1\n");
                for i in 1..chain_len {
                    src.push_str(&format!("f{i} = f{} ** 1\n", i - 1));
                }
                let last = chain_len - 1;
                src.push_str(&format!(
                    r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {{
        "t": test(
            measures = [m := bench().gain],
            expect = [within(amplitude_db(m.gain), f{last}, absolute = q("10 V/V"), label = "chain_gain")],
        ),
    }},
)
"#
                ));
                src
            },
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothRefuse {
                message: "chain_gain: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute",
                expected_plan_errors: 1,
            },
        },
        // Accepted neighbour of `deep_formula_chain_file_db_tolerance_refused`:
        // same 3,000-formula dB chain with a `dB` tolerance.
        Case {
            name: "deep_formula_chain_file_db_tolerance_accepted_neighbour",
            spec_src: {
                let chain_len = 3000usize;
                let mut src = String::from("f0 = r().min_dc_gain ** 1\n");
                for i in 1..chain_len {
                    src.push_str(&format!("f{i} = f{} ** 1\n", i - 1));
                }
                let last = chain_len - 1;
                src.push_str(&format!(
                    r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {{
        "t": test(
            measures = [m := bench().gain],
            expect = [within(amplitude_db(m.gain), f{last}, factor = q("1 dB"), label = "chain_gain")],
        ),
    }},
)
"#
                ));
                src
            },
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        // Measured `ledare.Length` figure (stored in `um` inside `Length`, read
        // in `nm` by the runner): accepted in `nm` bounds and refused in `um`
        // bounds at both plan and run, independent of how the checker types
        // exact lengths.
        Case {
            name: "measured_length_nm_between_accepted",
            spec_src: r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "len": test(
            measures = [m := bench().gain],
            expect = [between(m.channel_length, m.channel_length, q("500 nm"), label = "len")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "measured_length_nm_within_accepted",
            spec_src: r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "len": test(
            measures = [m := bench().gain],
            expect = [within(m.channel_length, m.channel_length, absolute = q("5 nm"), label = "len")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "measured_length_um_between_accepted",
            spec_src: r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "len": test(
            measures = [m := bench().gain],
            expect = [between(m.channel_length, m.channel_length, q("1 um"), label = "len")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        // `layout().width` stated in `um` on `BlockUnderTest`: resolved from
        // `BlockUnderTest` via `Scope::named` rather than a fixed `m` unit.
        // Paired with `r().span` in `um` so `23feb7cd7`'s static checker defers
        // exact-unit checking while plan and run both resolve `layout().width`
        // in `um` (bare `layout().width` in `um` is also tested directly
        // against `plan` and `report` below).
        Case {
            name: "layout_width_um_within_accepted",
            spec_src: r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "w": test(
            expect = [within(q("5 um"), layout().width + (r().span - r().span), absolute = q("1 um"), label = "width")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![("span", 1.0, "um")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
        Case {
            name: "layout_width_um_m_tolerance_accepted",
            spec_src: r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "w": test(
            expect = [within(q("5 um"), layout().width + (r().span - r().span), absolute = q("1 m"), label = "width")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![("span", 1.0, "um")],
            threshold_gradient: None,
            extractions: one(),
            expect: Outcome::BothAccept,
        },
    ];

    // #305's cases and the extra probes, but the fourteen that mixed a
    // value in dB with a linear one, or a level with a linear value in a
    // sum, which share no comparison or arithmetic now (decibels and ratios,
    // step 4).
    assert_eq!(
        cases.len(),
        48,
        "expected the cases of #305 and the extra probes that still state their units"
    );
    for case in &cases {
        run_case(case);
    }
}

/// Direct plan-vs-report parity for bare `layout().width` stated in `um` on
/// `BlockUnderTest` and bare measured `ledare.Length` (`m.channel_length`),
/// verifying `limit_units.rs` resolves both to the exact units the run reads
/// (`um` from `BlockUnderTest`, `nm` from `scope::length_of`) with provenance,
/// independent of how `spec_format::check` types lengths or `layout()`.
#[test]
fn plan_and_report_agree_on_measured_length_and_layout_width_um() {
    use crate::plan::{Check as PlanCheck, plan as plan_spec};

    let pool = pool();
    let bench = bench();
    let types = [probe(false)];
    let msgs = messages(&pool);
    let mut blk = reported();
    blk.width = MessageField::some(q(5.0, "um"));

    let run_pair = |spec_src: &str,
                    with_measure: bool|
     -> (Result<(), Vec<String>>, Result<Vec<String>, String>) {
        let parsed = spec_format::read_spec(spec_src).expect("spec parses");
        let plan_result = plan_spec(&PlanCheck {
            bench: &bench,
            bench_file: "test.bench",
            spec: &parsed,
            spec_file: "test.spec",
            types: &types,
            pool: pool.clone(),
            messages: &msgs,
            block: &blk,
            stages: 1,
            unsimulated: &[],
            defers_layout: false,
        })
        .map(|_| ());
        let responses = if with_measure {
            protocol::Responses {
                responses: vec![protocol::Response {
                    id: "t/0/m/0".to_string(),
                    outcome: Some(protocol::response::Outcome::Result(Box::new(
                        protocol::Packed {
                            type_name: RESULT.to_string(),
                            payload: message(
                                &pool,
                                RESULT,
                                vec![
                                    ("gain", quantity(&pool, 100.0, "V/V")),
                                    (
                                        "channel_length",
                                        Field::Message(message(
                                            &pool,
                                            "ledare.Length",
                                            vec![("um", Field::F64(0.18))],
                                        )),
                                    ),
                                ],
                            )
                            .encode_to_vec(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }],
                ..Default::default()
            }
        } else {
            protocol::Responses::default()
        };
        let expected_results = ExpectedResults::new(&parsed, &bench, &types);
        let extracted =
            Extracted::new(pool.clone(), &expected_results, &responses).expect("extractions");
        let rep = report(
            &Check {
                bench: &bench,
                spec: &parsed,
                spec_file: "test.spec",
                messages: &msgs,
                block: &blk,
                plan: &Preparation::default(),
                extracted: &extracted,
                unsimulated: &[],
                shard: Shard::WHOLE,
                defers_layout: false,
                typed: &crate::evaluation::UNTYPED,
            },
            &no_stages(),
        )
        .map(|r| r.errors.into_iter().map(|e| e.message).collect());
        (plan_result, rep)
    };

    // Bare `layout().width` stated in `um`: `between` and `within` in `um`,
    // or in `m`, which converts, record cleanly and plan accepts; a bound of
    // another kind and a factor of a length are refused by both plan (with
    // `(layout().width is in um)` provenance) and report.
    for ok_spec in [
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(expect = [between(q("5 um"), layout().width, q("10 um"), label = "w")]),
    },
)
"#,
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(expect = [within(q("5 um"), layout().width, absolute = q("1 um"), label = "w")]),
    },
)
"#,
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(expect = [between(q("1 um"), layout().width, q("10 m"), label = "w")]),
    },
)
"#,
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(expect = [within(q("5 um"), layout().width, absolute = q("1 m"), label = "w")]),
    },
)
"#,
    ] {
        let (plan_res, rep_res) = run_pair(ok_spec, false);
        assert!(plan_res.is_ok(), "expected plan accept, got {plan_res:?}");
        assert_eq!(rep_res, Ok(vec![]), "expected clean report");
    }

    for (bad_spec, core_msg) in [
        (
            r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(expect = [between(q("1 um"), layout().width, q("0 dBV"), label = "w")]),
    },
)
"#,
            "w: a range's bounds are in units of one kind that convert into each other, not in um and dBV",
        ),
        (
            r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(expect = [within(q("5 um"), layout().width, factor = q("1 m"), label = "w")]),
    },
)
"#,
            "w: a factor about a target in um is a number of at least 1, factor = 1.1, not a value in m",
        ),
    ] {
        let (plan_res, rep_res) = run_pair(bad_spec, false);
        let plan_errs = plan_res.expect_err("expected plan refusal");
        assert_eq!(plan_errs.len(), 1, "{plan_errs:?}");
        assert!(
            plan_errs[0].ends_with(&format!("{core_msg} (layout().width is in um)")),
            "unexpected plan error: {plan_errs:?}"
        );
        let rep_errs = rep_res.expect("report returns errors");
        assert_eq!(rep_errs.len(), 1, "{rep_errs:?}");
        assert!(
            rep_errs[0].ends_with(core_msg),
            "unexpected report error: {rep_errs:?}"
        );
    }

    // Bare measured `ledare.Length` (`m.channel_length`): `between` and
    // `within` in `nm`, or `um`, which converts, record cleanly and plan
    // accepts; a factor of a length is refused by both plan (with
    // `(m.channel_length is in nm)` provenance) and report.
    for ok_spec in [
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            measures = [m := bench().gain],
            expect = [between(m.channel_length, m.channel_length, q("500 nm"), label = "len")],
        ),
    },
)
"#,
        r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            measures = [m := bench().gain],
            expect = [within(m.channel_length, m.channel_length, absolute = q("5 nm"), label = "len")],
        ),
    },
)
"#,
    ] {
        let (plan_res, rep_res) = run_pair(ok_spec, true);
        assert!(plan_res.is_ok(), "expected plan accept, got {plan_res:?}");
        assert_eq!(rep_res, Ok(vec![]), "expected clean report");
    }

    let bad_len = r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            measures = [m := bench().gain],
            expect = [between(m.channel_length, m.channel_length, q("1 um"), label = "len")],
        ),
    },
)
"#;
    let (plan_res, rep_res) = run_pair(bad_len, true);
    assert!(plan_res.is_ok(), "expected plan accept, got {plan_res:?}");
    assert_eq!(rep_res, Ok(vec![]), "expected clean report");
    let factor_len = bad_len.replace(
        r#"between(m.channel_length, m.channel_length, q("1 um"), label = "len")"#,
        r#"within(m.channel_length, m.channel_length, factor = q("1 um"), label = "len")"#,
    );
    let (plan_res, rep_res) = run_pair(&factor_len, true);
    let plan_errs = plan_res.expect_err("expected plan refusal");
    assert_eq!(plan_errs.len(), 1, "{plan_errs:?}");
    let core = "len: a factor about a target in nm is a number of at least 1, factor = 1.1, not a value in um";
    assert!(
        plan_errs[0].ends_with(&format!("{core} (m.channel_length is in nm)")),
        "unexpected plan error: {plan_errs:?}"
    );
    let rep_errs = rep_res.expect("report returns errors");
    assert_eq!(rep_errs.len(), 1, "{rep_errs:?}");
    assert!(
        rep_errs[0].ends_with(core),
        "unexpected report error: {rep_errs:?}"
    );
}

#[test]
fn derived_values_evaluate_in_order_lazily_once_per_condition_and_through_reductions() {
    let pool = pool();
    let msgs = messages(&pool);
    let blk = reported();
    let bench = bench();
    let types = [probe(false)];

    // 1. Values, ordering, chaining, collection reductions (`sum`, `greatest`,
    // `least`, `peak_to_peak`), derived Monte Carlo estimate & numeric scaling,
    // and derived scalar inside a statistic's argument.
    let spec_src = crate::tests::spec_text(
        r#"
        "chain": test(
            conditions = corners("tt", "ss"),
            measures = [gain := bench().gain],
            derived = [
                doubled := gain.gain * 2,
                shifted := doubled + q("1 V/V"),
                hi := greatest(gain.errors[1:]),
                lo := least(gain.errors[1:]),
                pp := peak_to_peak(gain.errors[1:]),
                total := sum(gain.errors[1:]),
                double_pp := pp * 2,
                limit_hi := hi + q("1 V"),
            ],
            expect = [
                at_least(shifted, q("5 V/V"), label = "shifted"),
                at_most(hi, limit_hi, label = "hi"),
                at_least(lo, q("0 V"), label = "lo"),
                at_most(double_pp, q("10 V"), label = "double_pp"),
                at_most(total, q("20 V"), label = "total"),
            ],
        ),
        "mc_derived": test(
            measures = [
                nominal := bench().gain,
                gains := monte_carlo(bench().gain, samples = 3),
            ],
            derived = [
                k := 3,
                s := sigma(gains.gain),
                spread := k * s,
                scale := nominal.gain,
                norm_spread := sigma(gains.gain / scale),
            ],
            expect = [
                at_most(spread, q("50 V/V"), label = "spread"),
                at_most(norm_spread, q("10 1"), label = "norm_spread"),
            ],
        ),
"#,
    );
    let parsed = spec_format::read_spec(&spec_src).expect("spec parses");
    let make_probe = |id: &str, gain: f64, errs: &[f64]| protocol::Response {
        id: id.to_string(),
        outcome: Some(protocol::response::Outcome::Result(Box::new(
            protocol::Packed {
                type_name: RESULT.to_string(),
                payload: message(
                    &pool,
                    RESULT,
                    vec![
                        ("gain", quantity(&pool, gain, "V/V")),
                        (
                            "errors",
                            Field::List(errs.iter().map(|&v| quantity(&pool, v, "V")).collect()),
                        ),
                    ],
                )
                .encode_to_vec(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let responses = protocol::Responses {
        responses: vec![
            make_probe("chain/0/gain/0", 3.0, &[10.0, 2.0, 5.0, 4.0]),
            make_probe("chain/1/gain/0", 4.0, &[10.0, 1.0, 6.0, 3.0]),
            make_probe("mc_derived/0/nominal/0", 5.0, &[]),
            make_probe("mc_derived/0/gains/0", 4.5, &[]),
            make_probe("mc_derived/0/gains/1", 5.25, &[]),
            make_probe("mc_derived/0/gains/2", 6.0, &[]),
        ],
        ..Default::default()
    };
    let expected_results = ExpectedResults::new(&parsed, &bench, &types);
    let extracted =
        Extracted::new(pool.clone(), &expected_results, &responses).expect("extractions");
    let rep = report(
        &Check {
            bench: &bench,
            spec: &parsed,
            spec_file: "test.spec",
            messages: &msgs,
            block: &blk,
            plan: &Preparation::default(),
            extracted: &extracted,
            unsimulated: &[],
            shard: Shard::WHOLE,
            defers_layout: false,
            typed: &crate::evaluation::UNTYPED,
        },
        &no_stages(),
    )
    .expect("report");
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    let value_of = |test: &str, corner: &str, label: &str| -> (f64, String, bool) {
        let m = rep
            .measurements
            .iter()
            .find(|m| {
                m.test == test
                    && m.label == label
                    && m.condition.as_option().is_some_and(|c| c.corner == corner)
            })
            .unwrap_or_else(|| panic!("missing {test}/{corner}/{label}"));
        (
            m.value,
            m.unit.clone(),
            m.collection_reduction.as_option().is_some(),
        )
    };
    // Condition 0 (tt): gain = 3 -> doubled = 6, shifted = 7; errors[1:] = [2, 5, 4]
    // -> hi = 5, lo = 2, pp = 3, double_pp = 6, total = 11.
    // Reading a derived collection reduction in a scalar expectation leaves
    // `Measurement.collection_reduction` unset.
    assert_eq!(
        value_of("test_chain", "tt", "shifted"),
        (7.0, "V/V".into(), false)
    );
    assert_eq!(value_of("test_chain", "tt", "hi"), (5.0, "V".into(), false));
    assert_eq!(value_of("test_chain", "tt", "lo"), (2.0, "V".into(), false));
    assert_eq!(
        value_of("test_chain", "tt", "double_pp"),
        (6.0, "V".into(), false)
    );
    assert_eq!(
        value_of("test_chain", "tt", "total"),
        (11.0, "V".into(), false)
    );
    // Condition 1 (ss): gain = 4 -> shifted = 9; errors[1:] = [1, 6, 3] -> hi = 6, double_pp = 10, total = 10.
    // Confirms derived cache does not leak across conditions.
    assert_eq!(
        value_of("test_chain", "ss", "shifted"),
        (9.0, "V/V".into(), false)
    );
    assert_eq!(value_of("test_chain", "ss", "hi"), (6.0, "V".into(), false));
    assert_eq!(
        value_of("test_chain", "ss", "double_pp"),
        (10.0, "V".into(), false)
    );
    assert_eq!(
        value_of("test_chain", "ss", "total"),
        (10.0, "V".into(), false)
    );

    // Monte Carlo derived matches direct `3 * sigma([4.5, 5.25, 6.0])` and
    // `sigma([4.5/5, 5.25/5, 6.0/5])`.
    let raw_sigma = sigma(&[q(4.5, "V/V"), q(5.25, "V/V"), q(6.0, "V/V")])
        .expect("sigma")
        .scaled(3.0)
        .expect("scaled");
    let spread_m = rep
        .measurements
        .iter()
        .find(|m| m.test == "test_mc_derived" && m.label == "spread")
        .expect("spread");
    assert!(spread_m.passed);
    assert!((spread_m.value - raw_sigma.0.upper).abs() < 1e-12);
    let norm_m = rep
        .measurements
        .iter()
        .find(|m| m.test == "test_mc_derived" && m.label == "norm_spread")
        .expect("norm_spread");
    assert!(norm_m.passed);

    // 2. Lazy, once-per-condition evaluation verified directly via
    // `Evaluation::test_counting_derived`:
    // - `d0` is read by `d1` AND by two expectations -> evaluated ONCE.
    // - `d1` is read by two expectations AND inside `each(...)` across 3 keys -> evaluated ONCE.
    // - `d2` reads an unset field (`gain.fraction`), NEVER read -> evaluated ZERO times, no error!
    // - `d3` is read only by the 2nd expectation -> evaluated ONCE.
    let lazy_src = crate::tests::spec_text(
        r#"
        "lazy": test(
            measures = [gain := bench().gain],
            derived = [
                d0 := gain.gain * 2,
                d1 := d0 + q("1 V/V"),
                d2 := gain.fraction + q("1 1"),
                d3 := d0 + q("2 V/V"),
            ],
            expect = [
                at_least(d0 + d1, q("10 V/V"), label = "sum1"),
                at_most(each(gain.errors - q("0 V") + (d1 - d1) / q("1 V/V") * q("1 V")), q("20 V"), label = "e_{}"),
                at_least(d0 + d1 + d3, q("15 V/V"), label = "sum2"),
            ],
        ),
"#,
    );
    let lazy_spec = spec_format::read_spec(&lazy_src).expect("parses");
    let lazy_responses = protocol::Responses {
        responses: vec![make_probe("lazy/0/gain/0", 3.0, &[1.0, 2.0, 3.0])],
        ..Default::default()
    };
    let lazy_expected = ExpectedResults::new(&lazy_spec, &bench, &types);
    let lazy_extracted =
        Extracted::new(pool.clone(), &lazy_expected, &lazy_responses).expect("extracted");
    let formulas = spec_format::Formulas::of(&lazy_spec.formulas, "test.spec").expect("formulas");
    let eval = Evaluation {
        spec_file: "test.spec",
        formulas: &formulas,
        messages: &msgs,
        block: &blk,
        extracted: &lazy_extracted,
        typed: &crate::evaluation::UNTYPED,
    };
    let (recorded, counts) =
        eval.test_counting_derived(&lazy_spec.tests[0], 0, &Condition::default(), 1.8);
    assert!(recorded.errors.is_empty(), "{:?}", recorded.errors);
    assert_eq!(recorded.measurements.len(), 5);
    assert_eq!(counts, vec![1, 1, 0, 1]);
}

#[test]
fn plan_and_report_agree_on_limit_units_through_derived_values() {
    use crate::plan::{Check as PlanCheck, plan as plan_spec};

    let pool = pool();
    let bench = bench();
    let types = [probe(false)];
    let msgs = messages(&pool);
    let mut blk = reported();
    blk.width = MessageField::some(q(5.0, "um"));

    let run_pair = |spec_src: &str| -> (Result<(), Vec<String>>, Result<Vec<String>, String>) {
        let parsed = spec_format::read_spec(spec_src).expect("spec parses");
        let plan_result = plan_spec(&PlanCheck {
            bench: &bench,
            bench_file: "test.bench",
            spec: &parsed,
            spec_file: "test.spec",
            types: &types,
            pool: pool.clone(),
            messages: &msgs,
            block: &blk,
            stages: 1,
            unsimulated: &[],
            defers_layout: false,
        })
        .map(|_| ());
        let responses = protocol::Responses {
            responses: vec![protocol::Response {
                id: "t/0/m/0".to_string(),
                outcome: Some(protocol::response::Outcome::Result(Box::new(
                    protocol::Packed {
                        type_name: RESULT.to_string(),
                        payload: message(
                            &pool,
                            RESULT,
                            vec![
                                ("gain", quantity(&pool, 100.0, "V/V")),
                                (
                                    "errors",
                                    Field::List(vec![
                                        quantity(&pool, 1.0, "V"),
                                        quantity(&pool, 2.0, "V"),
                                    ]),
                                ),
                                (
                                    "channel_length",
                                    Field::Message(message(
                                        &pool,
                                        "ledare.Length",
                                        vec![("um", Field::F64(0.18))],
                                    )),
                                ),
                            ],
                        )
                        .encode_to_vec(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let expected_results = ExpectedResults::new(&parsed, &bench, &types);
        let extracted =
            Extracted::new(pool.clone(), &expected_results, &responses).expect("extractions");
        let rep = report(
            &Check {
                bench: &bench,
                spec: &parsed,
                spec_file: "test.spec",
                messages: &msgs,
                block: &blk,
                plan: &Preparation::default(),
                extracted: &extracted,
                unsimulated: &[],
                shard: Shard::WHOLE,
                defers_layout: false,
                typed: &crate::evaluation::UNTYPED,
            },
            &no_stages(),
        )
        .map(|r| r.errors.into_iter().map(|e| e.message).collect());
        (plan_result, rep)
    };

    // Chained scalar derived value carrying `m.channel_length` (`nm`): a
    // range accepts in both plan and report; a factor of a length refuses in
    // both plan (with provenance) and report.
    let ok_scalar = r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            measures = [m := bench().gain],
            derived = [l0 := m.channel_length, l1 := l0 + q("20 nm")],
            expect = [between(m.channel_length, l1, q("500 nm"), label = "len")],
        ),
    },
)
"#;
    let (plan_res, rep_res) = run_pair(ok_scalar);
    assert!(plan_res.is_ok(), "{plan_res:?}");
    assert_eq!(rep_res, Ok(vec![]));

    let bad_scalar = r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            measures = [m := bench().gain],
            derived = [l0 := m.channel_length, l1 := l0 * 2],
            expect = [within(m.channel_length, l1, factor = q("1 um"), label = "len")],
        ),
    },
)
"#;
    let (plan_res, rep_res) = run_pair(bad_scalar);
    let plan_errs = plan_res.expect_err("plan should refuse mismatched units through derived");
    assert_eq!(plan_errs.len(), 1, "{plan_errs:?}");
    let core = "len: a factor about a target in nm is a number of at least 1, factor = 1.1, not a value in um";
    assert!(
        plan_errs[0].ends_with(&format!("{core} (m.channel_length is in nm)")),
        "{plan_errs:?}"
    );
    let rep_errs = rep_res.expect("report errors");
    assert_eq!(rep_errs.len(), 1, "{rep_errs:?}");
    assert!(rep_errs[0].ends_with(core), "{rep_errs:?}");

    // A collection-reduction derived value in a `between` bound stays unknown
    // at plan time (never falsely refusing) and evaluates cleanly at report time.
    let reduction_bound = r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            measures = [m := bench().gain],
            derived = [hi := greatest(m.errors)],
            expect = [between(q("1.5 V"), q("0 V"), hi, label = "e")],
        ),
    },
)
"#;
    let (plan_res, rep_res) = run_pair(reduction_bound);
    assert!(plan_res.is_ok(), "{plan_res:?}");
    assert_eq!(rep_res, Ok(vec![]));
}

#[test]
fn report_records_postlayout_subsets() {
    use spec_report_rust_proto::ledare::spec_report::Netlist;
    use spec_report_rust_proto::ledare::{PostlayoutSubset, SampleSubset};

    let spec_tests = r#"
        "response": test(
            conditions = corners("tt", "ss") * temperatures(27, 85),
            measures = [gain := bench().gain],
            after_layout = after_layout(
                conditions = corners("tt") * temperatures(27) + corners("ss") * temperatures(85),
                pdks = ["test"],
                why = "4 extracted corners exceed the budget",
            ),
            expect = [
                at_least(gain.gain, q("2 V/V"), label = "gain"),
            ],
        ),
        "mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 4)],
            after_layout = after_layout(
                samples = 2,
                pdks = ["test"],
                why = "4 samples exceeds extracted budget",
            ),
            expect = [
                at_most(3 * sigma(gains.gain), q("10 V/V"), label = "spread"),
            ],
        ),
    "#;
    let pool = pool();
    let parsed = spec(spec_tests);

    // Build extracted block on PDK "test" (matches pdks = ["test"]).
    let mut extracted_block = reported();
    extracted_block.report.as_option_mut().unwrap().netlist = EnumValue::from(Netlist::EXTRACTED);

    // Subset of response is indices 0 (tt, 27) and 3 (ss, 85); mismatch runs samples 0 and 1.
    let mut g = BTreeMap::new();
    g.insert("response/0/gain/0".to_string(), 3.0);
    g.insert("response/3/gain/0".to_string(), 6.0);
    g.insert("mismatch/0/gains/0".to_string(), 4.5);
    g.insert("mismatch/0/gains/1".to_string(), 5.5);

    let rep = report_of(
        &parsed,
        &extracted(&pool, &g),
        &extracted_block,
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
    )
    .expect("extracted report");
    assert_eq!(rep.errors, Vec::new());
    assert_eq!(
        rep.postlayout_subsets,
        vec![
            PostlayoutSubset {
                test: "test_mismatch".to_string(),
                full_conditions: 1,
                subset_conditions: 1,
                samples: vec![SampleSubset {
                    measure: "gains".to_string(),
                    full_samples: 4,
                    subset_samples: 2,
                    ..Default::default()
                }],
                why: "4 samples exceeds extracted budget".to_string(),
                ..Default::default()
            },
            PostlayoutSubset {
                test: "test_response".to_string(),
                full_conditions: 4,
                subset_conditions: 2,
                samples: vec![],
                why: "4 extracted corners exceed the budget".to_string(),
                ..Default::default()
            },
        ]
    );
    let response_summary = rep
        .expectations
        .iter()
        .find(|s| s.test == "test_response")
        .expect("response summary");
    assert_eq!(response_summary.evaluations, 2);
    let mismatch_summary = rep
        .expectations
        .iter()
        .find(|s| s.test == "test_mismatch")
        .expect("mismatch summary");
    assert_eq!(mismatch_summary.worst.sampled.samples, 2);

    // Schematic check on matching PDK runs all 4 conditions and 4 samples, with
    // postlayout_subsets empty.
    let mut full_g = BTreeMap::new();
    for i in 0..4 {
        full_g.insert(format!("response/{i}/gain/0"), 3.0 + f64::from(i));
    }
    for s in 0..4 {
        full_g.insert(format!("mismatch/0/gains/{s}"), 4.5 + 0.5 * f64::from(s));
    }
    let schem = report_of(
        &parsed,
        &extracted(&pool, &full_g),
        &reported(),
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
    )
    .expect("schematic report");
    assert_eq!(schem.errors, Vec::new());
    assert!(schem.postlayout_subsets.is_empty());
    assert_eq!(
        schem
            .expectations
            .iter()
            .find(|s| s.test == "test_response")
            .unwrap()
            .evaluations,
        4
    );
    assert_eq!(
        schem
            .expectations
            .iter()
            .find(|s| s.test == "test_mismatch")
            .unwrap()
            .worst
            .sampled
            .samples,
        4
    );

    // Extracted check on a non-matching PDK ("other") ignores after_layout.
    let mut other_block = extracted_block.clone();
    other_block.pdk.as_option_mut().unwrap().name = "other".to_string();
    other_block.report.as_option_mut().unwrap().pdk = "other".to_string();
    let other_rep = report_of(
        &parsed,
        &extracted(&pool, &full_g),
        &other_block,
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
    )
    .expect("non-matching pdk extracted report");
    assert_eq!(other_rep.errors, Vec::new());
    assert!(other_rep.postlayout_subsets.is_empty());
    assert_eq!(
        other_rep
            .expectations
            .iter()
            .find(|s| s.test == "test_response")
            .unwrap()
            .evaluations,
        4
    );
}

/// The test `response` of `TESTS`' conditions and its gains (`gains`),
/// at (tt, 1.0) 3, (tt, the cap) 4, (ss, 1.0) 5 and (ss, the cap) 6, with
/// `derived` and `expect`.
fn over_conditions(derived: &str, expect: &str) -> String {
    format!(
        r#"
        "response": test(
            conditions = corners("tt", "ss") * supplies(1.0, 1.1, 1.2),
            measures = [gain := bench().gain],
            derived = [{derived}],
            expect = [{expect}],
        ),
"#
    )
}

/// The measurements of `report` of `label`, in their order.
fn labelled<'r>(report: &'r SpecReport, label: &str) -> Vec<&'r Measurement> {
    report
        .measurements
        .iter()
        .filter(|m| m.label == label)
        .collect()
}

#[test]
fn a_reduction_over_conditions_records_a_measurement_a_group_after_the_conditions() {
    let pool = pool();
    let tests = over_conditions(
        r#"spread := peak_to_peak(gain.gain, over = "supply", per = "corner")"#,
        r#"
                at_least(gain.gain, q("2 V/V"), label = "gain"),
                at_most(spread, q("0.5 V/V"), label = "spread"),
                at_most(greatest(gain.gain, over = ["corner", "supply"]), q("5.5 V/V"), label = "most"),
            "#,
    );
    let found = simple_report(&tests, &extracted(&pool, &gains()));
    assert_eq!(found.errors, Vec::new());
    let labels: Vec<&str> = found
        .measurements
        .iter()
        .map(|m| m.label.as_str())
        .collect();
    // The conditions' cases first, in their order, then each expectation's
    // groups, in its order.
    assert_eq!(
        labels,
        ["gain", "gain", "gain", "gain", "spread", "spread", "most"]
    );
    assert!(labelled(&found, "gain").iter().all(|m| !m.group.is_set()));
    let spread = labelled(&found, "spread");
    // At each corner, the spread over its two supplies, 4 - 3 and 6 - 5.
    assert_eq!(
        spread
            .iter()
            .map(|m| (m.value, m.passed))
            .collect::<Vec<_>>(),
        [(1.0, false), (1.0, false)]
    );
    let tt = spread[0];
    let condition = tt.condition.as_option().expect("its condition");
    // The group's condition keeps its corner, and lacks the supply that it
    // collapses; the temperature, which the test doesn't state, is the
    // nominal one, which every condition of the group has.
    assert_eq!(condition.corner, "tt");
    assert!(!condition.vdd.is_set());
    assert_eq!(condition.temperature.as_option(), Some(&q(27.0, "degC")));
    let group = tt.group.as_option().expect("a group's");
    assert_eq!(group.kept, ["corner"]);
    assert_eq!(group.conditions, [0, 1]);
    let [reduction] = group.reductions.as_slice() else {
        panic!("one reduction: {:?}", group.reductions);
    };
    assert_eq!(reduction.kind, EnumValue::from(ReductionKind::PEAK_TO_PEAK));
    assert_eq!(reduction.derived, "spread");
    assert_eq!(reduction.over, ["supply"]);
    assert_eq!(reduction.per, ["corner"]);
    assert_eq!(reduction.group.corner, "tt");
    assert_eq!((reduction.value, reduction.unit.as_str()), (1.0, "V/V"));
    let members: Vec<(Option<&Quantity>, Vec<i32>, f64)> = reduction
        .members
        .iter()
        .map(|m| (m.point.vdd.as_option(), m.conditions.clone(), m.value))
        .collect();
    assert_eq!(
        members,
        [
            (Some(&q(1.8, "V")), vec![0], 3.0),
            (Some(&q(1.95, "V")), vec![1], 4.0),
        ]
    );
    assert!(reduction.members.iter().all(|m| m.point.corner.is_empty()));
    assert_eq!(
        (reduction.greatest, reduction.least, reduction.nan),
        (Some(1), Some(0), None)
    );
    // One group of the whole test: no axis kept, the expectation's own
    // value its record, the greatest at (ss, the cap).
    let [most] = labelled(&found, "most")[..] else {
        panic!("one measurement of most");
    };
    assert_eq!((most.value, most.passed), (6.0, false));
    let condition = most.condition.as_option().expect("its condition");
    assert!(condition.corner.is_empty() && !condition.vdd.is_set());
    let group = most.group.as_option().expect("a group's");
    assert!(group.kept.is_empty());
    assert_eq!(group.conditions, [0, 1, 2, 3]);
    assert_eq!(group.reductions[0].derived, "");
    assert_eq!(group.reductions[0].greatest, Some(3));
    assert_eq!(group.reductions[0].members.len(), 4);
}

#[test]
fn a_reduction_reads_an_earlier_ones_groups_at_its_members() {
    let pool = pool();
    let tests = over_conditions(
        r#"
                spread := peak_to_peak(gain.gain, over = "supply", per = "corner"),
                widest := greatest(spread, over = "corner"),
            "#,
        r#"at_most(widest, q("2 V/V"), label = "widest")"#,
    );
    let mut gains = gains();
    gains.insert("response/3/gain/0".to_string(), 7.5);
    let found = simple_report(&tests, &extracted(&pool, &gains));
    assert_eq!(found.errors, Vec::new());
    let [widest] = labelled(&found, "widest")[..] else {
        panic!("one measurement");
    };
    // tt's spread 1, ss's 2.5.
    assert_eq!(widest.value, 2.5);
    let group = widest.group.as_option().expect("a group's");
    let order: Vec<(&str, &str)> = group
        .reductions
        .iter()
        .map(|r| (r.derived.as_str(), r.group.corner.as_str()))
        .collect();
    // The widest first, then the spreads that its members read, each group
    // once.
    assert_eq!(order, [("widest", ""), ("spread", "tt"), ("spread", "ss")]);
    let reads: Vec<&[i32]> = group.reductions[0]
        .members
        .iter()
        .map(|m| m.reads.as_slice())
        .collect();
    assert_eq!(reads, [&[1][..], &[2][..]]);
    let points: Vec<&str> = group.reductions[0]
        .members
        .iter()
        .map(|m| m.point.corner.as_str())
        .collect();
    assert_eq!(points, ["tt", "ss"]);
    assert_eq!(group.reductions[0].greatest, Some(1));
}

#[test]
fn a_members_collection_reduction_its_ties_and_a_value_that_is_no_number() {
    let pool = pool();
    // Each member's value a derived value of a collection's greatest, read
    // alone, records the member that set it: the levels' tail, its gain.
    let tests = over_conditions(
        r#"
                most := greatest(gain.levels),
                spread := peak_to_peak(most, over = "corner", per = "supply"),
            "#,
        r#"at_most(spread, q("3 V"), label = "spread")"#,
    );
    let found = simple_report(&tests, &extracted(&pool, &gains()));
    assert_eq!(found.errors, Vec::new());
    let spread = labelled(&found, "spread");
    assert_eq!(
        spread.iter().map(|m| m.value).collect::<Vec<_>>(),
        [2.0, 2.0]
    );
    let reduction = &spread[0].group.reductions[0];
    let collection = reduction.members[0]
        .collection
        .as_option()
        .expect("its record");
    assert_eq!(collection.greatest.as_deref(), Some("tail"));
    // A tie names the first in the members' order; a member that is no
    // number makes the value none, naming the first such, which fails as a
    // value that is no number does.
    let mut tied = gains();
    tied.insert("response/1/gain/0".to_string(), 3.0);
    tied.insert("response/3/gain/0".to_string(), f64::NAN);
    let tests = over_conditions(
        "",
        r#"at_least(least(gain.gain, over = "supply", per = "corner"), q("1 V/V"), label = "low")"#,
    );
    let found = simple_report(&tests, &extracted(&pool, &tied));
    assert_eq!(found.errors, Vec::new());
    let low = labelled(&found, "low");
    assert_eq!(low[0].value, 3.0);
    assert_eq!(low[0].group.reductions[0].least, Some(0));
    assert!(low[1].value.is_nan() && !low[1].passed);
    let reduction = &low[1].group.reductions[0];
    assert_eq!((reduction.nan, reduction.least), (Some(1), None));
}

#[test]
fn a_member_that_gives_no_value_fails_its_group_naming_its_point() {
    let pool = pool();
    let mut responses = extracted(&pool, &gains());
    let refused = responses
        .responses
        .iter_mut()
        .find(|r| r.id == "response/3/gain/0")
        .expect("the call");
    refused.outcome = Some(protocol::response::Outcome::Error(
        "the type raised".to_string(),
    ));
    let tests = over_conditions(
        r#"spread := peak_to_peak(gain.gain, over = "supply", per = "corner")"#,
        r#"at_most(spread, q("2 V/V"), label = "spread")"#,
    );
    let found = simple_report(&tests, &responses);
    // A test whose expectations all read a reduction over conditions has
    // no case of a condition, so the refused call fails its group alone.
    assert_eq!(labelled(&found, "spread").len(), 1);
    let [error] = found.errors.as_slice() else {
        panic!("one error: {:?}", found.errors);
    };
    assert_eq!(
        error.message,
        "test.spec:10:24: peak_to_peak(...) over supply at corner ss: its member at supply 1.08333 gives no value: test.spec:10:47: response/3/gain/0: the type raised"
    );
    let condition = error.condition.as_option().expect("the group's");
    assert_eq!(condition.corner, "ss");
    assert!(!condition.vdd.is_set());
    // Its expectation's label and its group's own conditions, by which a
    // reader tells it from another expectation's error at the group.
    assert_eq!(error.label, "spread");
    let measured = &labelled(&found, "spread")[0].group.conditions;
    assert_eq!(error.group_conditions.len(), measured.len());
    assert!(
        error.group_conditions.contains(&3),
        "{:?}",
        error.group_conditions
    );
    assert!(!measured.contains(&3), "{measured:?}");
}

/// A call whose simulation failed, which its extraction refuses in
/// ngspice's words as the runner writes them (rounds.rs's `extractions`),
/// fails its test at its condition with those words, as a refused
/// extraction does, and its group's reduction over conditions is an error
/// that names it, never a figure of the members that remain; the other
/// conditions and groups are measured (proposals/done/looks.md, step 11).
#[test]
fn a_failed_simulation_fails_its_condition_and_every_group_that_holds_it() {
    let pool = pool();
    let mut responses = extracted(&pool, &gains());
    let aborted = "session 4f2a: doAnalyses: TRAN:  Timestep too small; time = 1.2e-09";
    responses
        .responses
        .iter_mut()
        .find(|r| r.id == "response/3/gain/0")
        .expect("the call")
        .outcome = Some(protocol::response::Outcome::Error(aborted.to_string()));
    let tests = over_conditions(
        r#"spread := peak_to_peak(gain.gain, over = "supply", per = "corner")"#,
        r#"
                at_least(gain.gain, q("2 V/V"), label = "gain"),
                at_most(spread, q("2 V/V"), label = "spread"),
                at_most(greatest(gain.gain, over = ["corner", "supply"]), q("9 V/V"), label = "most"),
"#,
    );
    let found = simple_report(&tests, &responses);
    let messages: Vec<(&str, &str)> = found
        .errors
        .iter()
        .map(|error| (error.label.as_str(), error.message.as_str()))
        .collect();
    let [(at, condition), (spread, of_spread), (most, of_most)] = messages.as_slice() else {
        panic!("three errors: {:?}", found.errors);
    };
    // Its condition's case, in its words.
    assert_eq!(*at, "");
    assert_eq!(*condition, format!("response/3/gain/0: {aborted}"));
    // Each group that holds it, naming it, with no figure.
    assert_eq!(*spread, "spread");
    assert!(
        of_spread.ends_with(&format!("response/3/gain/0: {aborted}")),
        "{of_spread}"
    );
    assert_eq!(*most, "most");
    assert!(
        of_most.ends_with(&format!("response/3/gain/0: {aborted}")),
        "{of_most}"
    );
    assert!(labelled(&found, "most").is_empty());
    // tt's spread, which doesn't hold it, is measured; ss's isn't.
    let spreads: Vec<&str> = labelled(&found, "spread")
        .iter()
        .map(|m| m.condition.corner.as_str())
        .collect();
    assert_eq!(spreads, ["tt"]);
    // The other conditions' gains are measured.
    assert_eq!(labelled(&found, "gain").len(), 3);
}

#[test]
fn a_groups_cases_are_dealt_to_shards_by_their_names_with_the_conditions() {
    let pool = pool();
    let tests = over_conditions(
        r#"spread := peak_to_peak(gain.gain, over = "supply", per = "corner")"#,
        r#"
                at_least(gain.gain, q("2 V/V"), label = "gain"),
                at_most(spread, q("2 V/V"), label = "spread"),
            "#,
    );
    let responses = extracted(&pool, &gains());
    let whole = simple_report(&tests, &responses);
    let mut dealt = Vec::new();
    for index in 0..2 {
        let shard = shard_report(
            &tests,
            &responses,
            &reported(),
            &Preparation::default(),
            no_stages(),
            Shard { index, count: 2 },
        )
        .expect("a shard's report");
        dealt.push(
            shard
                .measurements
                .iter()
                .map(|m| (m.label.clone(), m.condition.corner.clone()))
                .collect::<Vec<_>>(),
        );
    }
    // Six cases, four of conditions and two of groups, dealt by their
    // sorted names: test_response.spread[0000] and [0001] before
    // test_response[0000] to [0003], as a dot sorts before a bracket; each
    // shard's report holds its conditions' measurements before its
    // groups'.
    assert_eq!(
        dealt,
        [
            vec![
                ("gain".to_string(), "tt".to_string()),
                ("gain".to_string(), "ss".to_string()),
                ("spread".to_string(), "tt".to_string()),
            ],
            vec![
                ("gain".to_string(), "tt".to_string()),
                ("gain".to_string(), "ss".to_string()),
                ("spread".to_string(), "ss".to_string()),
            ],
        ]
    );
    assert_eq!(whole.measurements.len(), 6);
}

#[test]
fn two_expectations_groups_of_one_label_are_dealt_apart() {
    // Two expectations of `each` of one label, which give the group cases
    // of one name each: each case is dealt to one shard, so that the
    // shards' merged report is the whole check's.
    let pool = pool();
    let tests = over_conditions(
        r#"spread := peak_to_peak(gain.gain, over = "supply", per = "corner")"#,
        r#"
                at_most(each({"tight": spread}), q("2 V/V"), label = "spread_{}"),
                at_most(each({"loose": spread}), q("3 V/V"), label = "spread_{}"),
            "#,
    );
    let responses = extracted(&pool, &gains());
    let whole = simple_report(&tests, &responses);
    assert_eq!(whole.errors, Vec::new());
    assert_eq!(whole.measurements.len(), 4);
    let shards: Vec<SpecReport> = (0..2)
        .map(|index| {
            shard_report(
                &tests,
                &responses,
                &reported(),
                &Preparation::default(),
                no_stages(),
                Shard { index, count: 2 },
            )
            .expect("a shard's report")
        })
        .collect();
    let counts: Vec<usize> = shards.iter().map(|s| s.measurements.len()).collect();
    assert_eq!(counts, [2, 2]);
    let merged = reading::merges::merge(&shards).expect("merged");
    // Each label's evaluations, by label, as the readers count them.
    let evaluations = |report: &SpecReport| -> Vec<(String, i32)> {
        let mut found: Vec<(String, i32)> = report
            .expectations
            .iter()
            .map(|s| (s.label.clone(), s.evaluations))
            .collect();
        found.sort();
        found
    };
    assert_eq!(merged[0].measurements.len(), whole.measurements.len());
    assert_eq!(evaluations(&merged[0]), evaluations(&whole));
    assert_eq!(
        evaluations(&whole),
        [
            ("spread_loose".to_string(), 2),
            ("spread_tight".to_string(), 2)
        ]
    );
}

#[test]
fn a_members_values_are_in_their_own_unit_beside_the_results() {
    // A spread of the temperature is in K, its members in degC, as they are
    // recorded.
    let pool = pool();
    let tests = r#"
        "response": test(
            conditions = corners("tt") * temperatures(-40, 125),
            measures = [gain := bench().gain],
            expect = [
                at_most(peak_to_peak(condition().temperature, over = "temperature"), q("200 K"), label = "range"),
            ],
        ),
"#;
    let mut gains = BTreeMap::new();
    for index in 0..2 {
        gains.insert(format!("response/{index}/gain/0"), 3.0);
    }
    let found = simple_report(tests, &extracted(&pool, &gains));
    assert_eq!(found.errors, Vec::new());
    let reduction = &found.measurements[0].group.reductions[0];
    assert_eq!((reduction.value, reduction.unit.as_str()), (165.0, "K"));
    assert_eq!(reduction.member_unit, "degC");
    let values: Vec<f64> = reduction.members.iter().map(|m| m.value).collect();
    assert_eq!(values, [-40.0, 125.0]);
    // As the report's text writes the record.
    let text = reports::text_format::spec_report(&found);
    assert!(text.contains("unit: \"K\""), "{text}");
    assert!(text.contains("member_unit: \"degC\""), "{text}");
}

#[test]
fn a_groups_records_stand_in_the_order_first_read_each_before_its_members() {
    // `at_least(widest, low, ...)`: widest's record, then the two groups of
    // spread that its members read, then low's, which the bound reads.
    let pool = pool();
    let tests = over_conditions(
        r#"
                spread := peak_to_peak(gain.gain, over = "supply", per = "corner"),
                widest := greatest(spread, over = "corner"),
                low := least(gain.gain, over = ["corner", "supply"]),
            "#,
        r#"at_least(widest, low, label = "widest")"#,
    );
    let found = simple_report(&tests, &extracted(&pool, &gains()));
    assert_eq!(found.errors, Vec::new());
    let group = &found.measurements[0].group;
    let order: Vec<(&str, &str)> = group
        .reductions
        .iter()
        .map(|r| (r.derived.as_str(), r.group.corner.as_str()))
        .collect();
    assert_eq!(
        order,
        [
            ("widest", ""),
            ("spread", "tt"),
            ("spread", "ss"),
            ("low", "")
        ]
    );
    // The report's words say the group by its record: every axis that its
    // reductions collapse.
    let failed = &found.measurements[0];
    assert!(!failed.passed);
    let lines = reading::words::failures(&found).expect("its words");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("test_response [over corner and supply] widest")),
        "{lines:?}"
    );
}

#[test]
fn a_record_read_again_is_reused_by_its_position_earlier_or_later() {
    // `widest` and `narrowest` both read spread's two groups: widest's
    // record, spread's two, then narrowest's, whose members name spread's
    // records before it.
    let pool = pool();
    let tests = over_conditions(
        r#"
                spread := peak_to_peak(gain.gain, over = "supply", per = "corner"),
                widest := greatest(spread, over = "corner"),
                narrowest := least(spread, over = "corner"),
            "#,
        r#"at_least(widest, narrowest, label = "widest")"#,
    );
    let found = simple_report(&tests, &extracted(&pool, &gains()));
    assert_eq!(found.errors, Vec::new());
    let group = &found.measurements[0].group;
    let order: Vec<&str> = group
        .reductions
        .iter()
        .map(|r| r.derived.as_str())
        .collect();
    assert_eq!(order, ["widest", "spread", "spread", "narrowest"]);
    let reads = |at: usize| -> Vec<Vec<i32>> {
        group.reductions[at]
            .members
            .iter()
            .map(|m| m.reads.clone())
            .collect()
    };
    assert_eq!(reads(0), [vec![1], vec![2]]);
    assert_eq!(reads(3), [vec![1], vec![2]]);
}

#[test]
fn after_layout_runs_a_reductions_whole_groups_dealt_with_its_conditions() {
    use spec_report_rust_proto::ledare::spec_report::Netlist;
    // A spread over the temperature at each corner, narrowed after layout to
    // ss's whole group: the extracted check runs ss's two conditions and its
    // group, not tt's.
    let tests = r#"
        "response": test(
            conditions = corners("tt", "ss") * temperatures(27, 85),
            measures = [gain := bench().gain],
            after_layout = after_layout(
                conditions = corners("ss") * temperatures(27, 85),
                pdks = ["test"],
                why = "the slow corner alone after layout",
            ),
            expect = [
                at_least(gain.gain, q("2 V/V"), label = "gain"),
                at_most(peak_to_peak(gain.gain, over = "temperature", per = "corner"), q("5 V/V"), label = "spread"),
            ],
        ),
    "#;
    let pool = pool();
    let parsed = spec(tests);
    let mut block = reported();
    block.report.as_option_mut().unwrap().netlist = EnumValue::from(Netlist::EXTRACTED);
    let mut gains = BTreeMap::new();
    gains.insert("response/2/gain/0".to_string(), 5.0);
    gains.insert("response/3/gain/0".to_string(), 6.5);
    let responses = extracted(&pool, &gains);
    let whole = report_of(
        &parsed,
        &responses,
        &block,
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
    )
    .expect("extracted report");
    assert_eq!(whole.errors, Vec::new());
    let found: Vec<(&str, &str, f64)> = whole
        .measurements
        .iter()
        .map(|m| (m.label.as_str(), m.condition.corner.as_str(), m.value))
        .collect();
    assert_eq!(
        found,
        [
            ("gain", "ss", 5.0),
            ("gain", "ss", 6.5),
            ("spread", "ss", 1.5)
        ]
    );
    // Three cases, two of conditions and one of a group, each in one shard.
    let mut measured = 0;
    for index in 0..2 {
        let shard = report_of(
            &parsed,
            &responses,
            &block,
            &Preparation::default(),
            no_stages(),
            Shard { index, count: 2 },
        )
        .expect("a shard's report");
        measured += shard.measurements.len();
    }
    assert_eq!(measured, 3);
}

#[test]
fn a_groups_records_name_its_expectation_by_its_position_and_a_members_key() {
    // A label is no expectation's identity: each group's measurement and
    // error records its expectation's position among its test's, and of
    // each({...}) its member's key; nothing else records either.
    let pool = pool();
    let mut responses = extracted(&pool, &gains());
    responses
        .responses
        .iter_mut()
        .find(|r| r.id == "response/3/gain/0")
        .expect("the call")
        .outcome = Some(protocol::response::Outcome::Error(
        "the type raised".to_string(),
    ));
    let tests = over_conditions(
        r#"spread := peak_to_peak(gain.gain, over = "supply", per = "corner")"#,
        r#"
                at_least(gain.gain, q("2 V/V"), label = "gain"),
                at_most(spread, q("2 V/V"), label = "span"),
                at_least(spread, q("0 V/V"), label = "span"),
                at_most(each({"lo": spread, "hi": spread}), q("2 V/V"), label = "{}_spread"),
            "#,
    );
    let found = simple_report(&tests, &responses);
    for m in labelled(&found, "gain") {
        assert!(!m.group.is_set(), "{m:?}");
    }
    // The two bounds of one label, each its own expectation's.
    let span: Vec<(i32, String)> = labelled(&found, "span")
        .iter()
        .map(|m| (m.group.expectation, m.group.key.clone()))
        .collect();
    assert_eq!(span, [(1, String::new()), (2, String::new())]);
    for (label, key) in [("lo_spread", "lo"), ("hi_spread", "hi")] {
        let keyed: Vec<(i32, &str)> = labelled(&found, label)
            .iter()
            .map(|m| (m.group.expectation, m.group.key.as_str()))
            .collect();
        assert_eq!(keyed, [(3, key)], "{label}");
    }
    // ss's groups erred, each its expectation's; the condition's error none.
    let mut owned: Vec<(Option<i32>, &str, usize)> = found
        .errors
        .iter()
        .map(|e| (e.expectation, e.label.as_str(), e.group_conditions.len()))
        .collect();
    owned.sort();
    let size = labelled(&found, "span")[0].group.conditions.len();
    assert_eq!(
        owned,
        [
            (None, "", 0),
            (Some(1), "span", size),
            (Some(2), "span", size),
            (Some(3), "{}_spread", size),
        ]
    );
}

#[test]
fn a_grouped_each_over_keys_that_only_the_run_knows_records_each_members_key() {
    // each(layout().coupling["ibias"]) against a bound, the greatest over
    // the supply of a scaled farad, one group: each aggressor's measurement
    // records its key and its expectation, as the run reads the keys.
    let block = BlockUnderTest {
        coupling: [(
            "ibias".to_string(),
            Coupling {
                aggressors: [("clk", 1e-15), ("out", 2e-15)]
                    .iter()
                    .map(|(net, farads)| (net.to_string(), q(*farads, "F")))
                    .collect(),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect(),
        ..reported()
    };
    let text = crate::tests::spec_text(
        r#""c": test(
            conditions = supplies(1.0, 1.1),
            derived = [bound := greatest(q("1 F") * condition().supply_scale, over = "supply")],
            expect = [at_most(each(layout().coupling["ibias"]), bound, label = "ibias_{}")],
        ),"#,
    );
    let found = report_of(
        &spec_format::read_spec(&text).expect("the spec reads"),
        &protocol::Responses::default(),
        &block,
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
    )
    .expect("a report");
    assert!(found.errors.is_empty(), "{:?}", found.errors);
    let keyed: Vec<(&str, i32, &str)> = found
        .measurements
        .iter()
        .filter(|m| m.test == "test_c")
        .map(|m| (m.label.as_str(), m.group.expectation, m.group.key.as_str()))
        .collect();
    assert_eq!(keyed, [("ibias_clk", 0, "clk"), ("ibias_out", 0, "out")]);
}

/// The test `drift` of three Monte Carlo samples of the gain at `TESTS`'
/// response's conditions, (tt, 1.0) 0, (tt, the cap) 1, (ss, 1.0) 2 and
/// (ss, the cap) 3, with `derived` and `expect`.
fn of_each_sample(derived: &str, expect: &str) -> String {
    format!(
        r#"
        "drift": test(
            conditions = corners("tt", "ss") * supplies(1.0, 1.1, 1.2),
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            derived = [{derived}],
            expect = [{expect}],
        ),
"#
    )
}

/// Each sample's gain at each of `of_each_sample`'s conditions, sample k's
/// at condition i `gains[i][k]`, by their calls' ids.
fn sampled_gains(gains: [[f64; 3]; 4]) -> BTreeMap<String, f64> {
    let mut found = BTreeMap::new();
    for (index, samples) in gains.iter().enumerate() {
        for (sample, gain) in samples.iter().enumerate() {
            found.insert(format!("drift/{index}/gains/{sample}"), *gain);
        }
    }
    found
}

/// Each sample's gain, whose spread over the supply differs by sample: at
/// tt 0.5, 1 and 0, at ss 0, 2 and 1, which a spread of each condition's
/// samples, paired otherwise, wouldn't give.
const DRIFTING: [[f64; 3]; 4] = [
    [1.0, 2.0, 4.0],
    [1.5, 3.0, 4.0],
    [2.0, 2.0, 2.0],
    [2.0, 4.0, 3.0],
];

/// `values`, each in V/V.
fn in_gain(values: &[f64]) -> Vec<Quantity> {
    values.iter().map(|value| q(*value, "V/V")).collect()
}

#[test]
fn a_statistic_of_a_reduction_of_each_sample_pairs_the_samples_by_their_numbers() {
    let pool = pool();
    let tests = of_each_sample(
        r#"spread := peak_to_peak(gains.gain, over = "supply", per = "corner")"#,
        r#"
                at_most(3 * sigma(spread), q("2 V/V"), label = "spread_3sigma"),
                at_most(mean(spread), q("1 V/V"), label = "spread_mean"),
            "#,
    );
    let found = simple_report(&tests, &extracted(&pool, &sampled_gains(DRIFTING)));
    assert_eq!(found.errors, Vec::new());
    // Each corner's spreads, sample by sample, and their statistics, as the
    // expectation core records them.
    let spreads = [[0.5, 1.0, 0.0], [0.0, 2.0, 1.0]];
    let three = labelled(&found, "spread_3sigma");
    let means = labelled(&found, "spread_mean");
    assert_eq!((three.len(), means.len()), (2, 2));
    for (at, spread) in spreads.iter().enumerate() {
        let estimate = sigma(&in_gain(spread))
            .and_then(|found| found.scaled(3.0))
            .expect("a sigma");
        let want = recorded_at_most("spread_3sigma", Given::Statistic(estimate.0), q(2.0, "V/V"));
        assert_eq!(
            (three[at].value, three[at].margin, three[at].passed),
            (want.value, want.margin, want.passed)
        );
        assert_eq!(three[at].sampled, want.sampled);
        assert_eq!(three[at].sampled.samples, 3);
        let estimate = mean(&in_gain(spread)).expect("a mean");
        let want = recorded_at_most("spread_mean", Given::Statistic(estimate.0), q(1.0, "V/V"));
        assert_eq!(
            (means[at].value, means[at].sampled.clone()),
            (want.value, want.sampled)
        );
    }
    // A statistic that a derived value holds reads them alike.
    let derived = of_each_sample(
        r#"
                spread := peak_to_peak(gains.gain, over = "supply", per = "corner"),
                spread_sigma := sigma(spread),
            "#,
        r#"at_most(3 * spread_sigma, q("2 V/V"), label = "spread_3sigma")"#,
    );
    let again = simple_report(&derived, &extracted(&pool, &sampled_gains(DRIFTING)));
    assert_eq!(again.errors, Vec::new());
    let values = |report: &SpecReport| -> Vec<f64> {
        labelled(report, "spread_3sigma")
            .iter()
            .map(|m| m.value)
            .collect()
    };
    assert_eq!(values(&again), values(&found));
}

#[test]
fn a_reduction_of_each_sample_records_its_shape_and_no_samples_value() {
    let pool = pool();
    let tests = of_each_sample(
        r#"spread := peak_to_peak(gains.gain, over = "supply", per = "corner")"#,
        r#"at_most(each({"three": 3 * sigma(spread), "mean": mean(spread)}), q("2 V/V"), label = "spread_{}")"#,
    );
    let found = simple_report(&tests, &extracted(&pool, &sampled_gains(DRIFTING)));
    assert_eq!(found.errors, Vec::new());
    let labels: Vec<(&str, &str)> = found
        .measurements
        .iter()
        .map(|m| (m.label.as_str(), m.condition.corner.as_str()))
        .collect();
    // One case of each group, a measurement of each key.
    assert_eq!(
        labels,
        [
            ("spread_three", "tt"),
            ("spread_mean", "tt"),
            ("spread_three", "ss"),
            ("spread_mean", "ss"),
        ]
    );
    for measurement in &found.measurements {
        // At its group's condition, which lacks the supply that it
        // collapsed.
        assert!(!measurement.condition.vdd.is_set());
        let group = measurement.group.as_option().expect("a group's");
        assert_eq!(group.kept, ["corner"]);
        // Its records: the reduction's shape once, whichever key and sample
        // read it, and no value of a sample's.
        let [reduction] = group.reductions.as_slice() else {
            panic!("one reduction: {:?}", group.reductions);
        };
        assert!(reduction.each_sample);
        assert_eq!(reduction.kind, EnumValue::from(ReductionKind::PEAK_TO_PEAK));
        assert_eq!(reduction.derived, "spread");
        assert_eq!(
            (reduction.over.as_slice(), reduction.per.as_slice()),
            (&["supply".to_string()][..], &["corner".to_string()][..])
        );
        assert_eq!(reduction.group.corner, measurement.condition.corner);
        assert_eq!((reduction.value, reduction.unit.as_str()), (0.0, ""));
        assert!(reduction.members.is_empty());
        assert_eq!(
            (reduction.greatest, reduction.least, reduction.nan),
            (None, None, None)
        );
        assert!(reduction.member_unit.is_empty());
    }
    let conditions: Vec<&[i32]> = found
        .measurements
        .iter()
        .map(|m| m.group.conditions.as_slice())
        .collect();
    assert_eq!(conditions, [&[0, 1][..], &[0, 1], &[2, 3], &[2, 3]]);
}

#[test]
fn a_sample_that_gives_no_value_fails_its_group_naming_its_point_and_sample() {
    let pool = pool();
    let mut responses = extracted(&pool, &sampled_gains(DRIFTING));
    let refused = responses
        .responses
        .iter_mut()
        .find(|r| r.id == "drift/3/gains/1")
        .expect("the call");
    refused.outcome = Some(protocol::response::Outcome::Error(
        "the type raised".to_string(),
    ));
    let tests = of_each_sample(
        r#"spread := peak_to_peak(gains.gain, over = "supply", per = "corner")"#,
        r#"at_most(3 * sigma(spread), q("2 V/V"), label = "spread_3sigma")"#,
    );
    let found = simple_report(&tests, &responses);
    // tt's group holds; ss's fails, at its condition.
    assert_eq!(
        labelled(&found, "spread_3sigma")
            .iter()
            .map(|m| m.condition.corner.as_str())
            .collect::<Vec<_>>(),
        ["tt"]
    );
    let [error] = found.errors.as_slice() else {
        panic!("one error: {:?}", found.errors);
    };
    assert_eq!(
        error.message,
        "test.spec:10:24: peak_to_peak(...) over supply at corner ss: its member at supply 1.08333 gives no value of sample 1: test.spec:10:47: drift/3/gains/1: the type raised"
    );
    assert_eq!(error.condition.corner, "ss");
    assert_eq!(error.label, "spread_3sigma");
    assert_eq!(error.group_conditions, [2, 3]);
}

#[test]
fn each_keys_group_records_the_reductions_that_its_value_reads() {
    let pool = pool();
    // Two keys, each of its own reduction of each sample, and a reduction
    // over conditions that the bound reads, which every key's record keeps.
    let tests = of_each_sample(
        r#"
                spread := peak_to_peak(gains.gain, over = "supply", per = "corner"),
                top := greatest(gains.gain, over = "supply", per = "corner"),
                lowest := least(condition().vdd, over = "supply", per = "corner"),
            "#,
        r#"at_most(each({"spread": 3 * sigma(spread), "top": mean(top)}), q("9 V/V") * lowest / q("1 V"), label = "drift_{}")"#,
    );
    let found = simple_report(&tests, &extracted(&pool, &sampled_gains(DRIFTING)));
    assert_eq!(found.errors, Vec::new());
    let read = |label: &str| -> Vec<Vec<String>> {
        labelled(&found, label)
            .iter()
            .map(|m| {
                m.group
                    .reductions
                    .iter()
                    .map(|r| format!("{}{}", r.derived, if r.each_sample { " each" } else { "" }))
                    .collect()
            })
            .collect()
    };
    // Each key's own, then the bound's, in the order first read: the keys'
    // values before the limit.
    assert_eq!(
        read("drift_spread"),
        [["spread each", "lowest"], ["spread each", "lowest"]]
    );
    assert_eq!(
        read("drift_top"),
        [["top each", "lowest"], ["top each", "lowest"]]
    );
}

#[test]
fn a_samples_member_that_is_no_number_fails_its_group_naming_its_point_and_sample() {
    let pool = pool();
    let mut gains = sampled_gains(DRIFTING);
    gains.insert("drift/1/gains/1".to_string(), f64::NAN);
    let tests = of_each_sample(
        r#"spread := peak_to_peak(gains.gain, over = "supply", per = "corner")"#,
        r#"at_most(3 * sigma(spread), q("2 V/V"), label = "spread_3sigma")"#,
    );
    let found = simple_report(&tests, &extracted(&pool, &gains));
    // ss's group holds; tt's fails, naming its member and the sample.
    assert_eq!(
        labelled(&found, "spread_3sigma")
            .iter()
            .map(|m| m.condition.corner.as_str())
            .collect::<Vec<_>>(),
        ["ss"]
    );
    let [error] = found.errors.as_slice() else {
        panic!("one error: {:?}", found.errors);
    };
    assert_eq!(
        error.message,
        "test.spec:10:24: peak_to_peak(...) over supply at corner tt: its member at supply 1.08333 is no number of sample 1, which a statistic of the samples doesn't take"
    );
    assert_eq!(error.condition.corner, "tt");
}

#[test]
fn a_samples_member_that_is_infinite_fails_its_group_though_the_extreme_is_finite() {
    let pool = pool();
    let mut gains = sampled_gains(DRIFTING);
    // The greatest of tt's sample 1 would be 2, the member at 1.0, and the
    // member at the cap no finite value.
    gains.insert("drift/1/gains/1".to_string(), f64::NEG_INFINITY);
    let tests = of_each_sample(
        r#"top := greatest(gains.gain, over = "supply", per = "corner")"#,
        r#"at_most(3 * sigma(top), q("9 V/V"), label = "top_3sigma")"#,
    );
    let found = simple_report(&tests, &extracted(&pool, &gains));
    assert_eq!(
        labelled(&found, "top_3sigma")
            .iter()
            .map(|m| m.condition.corner.as_str())
            .collect::<Vec<_>>(),
        ["ss"]
    );
    let [error] = found.errors.as_slice() else {
        panic!("one error: {:?}", found.errors);
    };
    assert_eq!(
        error.message,
        "test.spec:10:24: greatest(...) over supply at corner tt: its member at supply 1.08333 is -inf of sample 1, which a statistic of the samples doesn't take"
    );
}

#[test]
fn a_cached_derived_value_reads_its_records_again_for_each_key_and_bound() {
    let pool = pool();
    // `shared` and `lowest` are each evaluated once, by the first key that
    // reads them; the second key and the bound read them from the cache,
    // and their records too.
    let tests = of_each_sample(
        r#"
                spread := peak_to_peak(gains.gain, over = "supply", per = "corner"),
                shared := 3 * sigma(spread),
                lowest := least(condition().vdd, over = "supply", per = "corner"),
            "#,
        r#"at_most(each({"a": shared, "b": 0.9 * shared, "c": mean(spread) + q("0 V/V") * lowest / q("1 V")}), q("9 V/V") * lowest / q("1 V"), label = "shared_{}")"#,
    );
    let found = simple_report(&tests, &extracted(&pool, &sampled_gains(DRIFTING)));
    assert_eq!(found.errors, Vec::new());
    for label in ["shared_a", "shared_b", "shared_c"] {
        let read: Vec<Vec<String>> = labelled(&found, label)
            .iter()
            .map(|m| {
                m.group
                    .reductions
                    .iter()
                    .map(|r| format!("{}{}", r.derived, if r.each_sample { " each" } else { "" }))
                    .collect()
            })
            .collect();
        assert_eq!(
            read,
            [["spread each", "lowest"], ["spread each", "lowest"]],
            "{label}"
        );
    }
}

/// The report of `tests` from `responses`, of the check's shard `shard`, as
/// a check writes it of a spec that its checker typed (`check_typed`), with
/// the requirements `requirements`.
fn typed_report(
    tests: &str,
    requirements: &[(&str, f64, &str)],
    responses: &protocol::Responses,
    shard: Shard,
) -> SpecReport {
    typed_report_of("", tests, requirements, responses, shard)
}

/// As `typed_report`, of a spec that binds `formulas` at its top.
fn typed_report_of(
    formulas: &str,
    tests: &str,
    requirements: &[(&str, f64, &str)],
    responses: &protocol::Responses,
    shard: Shard,
) -> SpecReport {
    use crate::tests::{PARAMETERS, REQUIREMENTS, descriptors};
    let pool = pool();
    let bench = bench();
    let types = [probe(false)];
    let parsed = spec_format::read_spec(&format!("{formulas}{}", crate::tests::spec_text(tests)))
        .expect("the tests' spec reads");
    let schema = spec_format::Schema::new(
        descriptors(),
        PARAMETERS,
        REQUIREMENTS,
        "ledare.Condition",
        types.to_vec(),
        &["inp", "out", "vdd", "vss"].map(String::from),
    )
    .expect("the tests' schema");
    let (diagnostics, typed) = spec_format::check_typed(&bench, &parsed, &schema);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let mut fields = vec![("load", quantity(&pool, 1e-12, "F"))];
    for (name, value, unit) in requirements {
        fields.push((name, quantity(&pool, *value, unit)));
    }
    let parameters = message(
        &pool,
        PARAMETERS,
        vec![("bias_current", quantity(&pool, 5.0, "uA"))],
    );
    let messages = crate::scope::Messages::decode(
        pool.clone(),
        PARAMETERS,
        &parameters.encode_to_vec(),
        REQUIREMENTS,
        &message(&pool, REQUIREMENTS, fields).encode_to_vec(),
    )
    .expect("messages");
    let expected = ExpectedResults::new(&parsed, &bench, &types);
    let extracted = Extracted::new(pool.clone(), &expected, responses).expect("extractions");
    report(
        &Check {
            bench: &bench,
            spec: &parsed,
            spec_file: "test.spec",
            messages: &messages,
            block: &reported(),
            plan: &Preparation::default(),
            extracted: &extracted,
            unsimulated: &[],
            shard,
            defers_layout: false,
            typed: &typed,
        },
        &no_stages(),
    )
    .expect("a report")
}

/// The calls of test `t`'s measure `m` at each of its `conditions`, each of
/// gain 1, its levels `ref` 0.25 V, `ibias` 0.5 V and `tail` 1 V, but the
/// level that `dropped` names at its condition.
fn label_unit_responses(conditions: usize, dropped: &[(usize, &str)]) -> protocol::Responses {
    let pool = pool();
    protocol::Responses {
        responses: (0..conditions)
            .map(|index| {
                let drop = dropped
                    .iter()
                    .find(|(at, _)| *at == index)
                    .map(|(_, key)| *key);
                result_without(&pool, &format!("t/{index}/m/0"), Some(1.0), drop)
            })
            .collect(),
        ..Default::default()
    }
}

/// `measurement`'s unit, the unit that the checker typed its limit in, and
/// its upper bound.
fn held_at_most(measurement: &Measurement) -> (&str, &str, f64) {
    let Some(limit::Kind::AtMost(bound)) = measurement.limit.kind else {
        panic!("{measurement:?} is held to no upper bound");
    };
    (&measurement.unit, &measurement.typed_unit, bound)
}

#[test]
fn a_label_whose_limits_differ_within_a_kind_is_recorded_in_their_typed_unit() {
    // An axis written 500 mV and 1 V: the checker types its reads in its
    // first written value's unit, mV, in which the report records the label
    // where its records are in both.
    let swept = r#"
        "t": test(
            conditions = sweep("vref", q("500 mV"), q("1 V")),
            measures = [m := bench().gain],
            expect = [at_most(m.levels["ref"], condition()["vref"], label = "v")],
        ),
    "#;
    let responses = label_unit_responses(2, &[]);
    let whole = typed_report(swept, &[], &responses, Shard::WHOLE);
    assert_eq!(whole.errors, Vec::new());
    let found: Vec<_> = whole.measurements.iter().map(held_at_most).collect();
    assert_eq!(found, [("mV", "mV", 500.0), ("mV", "mV", 1000.0)]);
    assert_eq!(whole.measurements[0].value, 250.0);
    assert_eq!(whole.expectations.len(), 1);
    // A shard of one condition records it as its limit gives it, and the
    // merge of the shards converts them as the whole run does.
    let shards: Vec<SpecReport> = (0..2)
        .map(|index| typed_report(swept, &[], &responses, Shard { index, count: 2 }))
        .collect();
    let alone: Vec<_> = shards
        .iter()
        .flat_map(|shard| shard.measurements.iter().map(held_at_most))
        .collect();
    assert_eq!(alone, [("mV", "mV", 500.0), ("V", "mV", 1.0)]);
    let merged = reading::merges::merge(&shards).expect("merged");
    assert_eq!(merged[0].errors, Vec::new());
    assert_eq!(merged[0].measurements, whole.measurements);
    assert_eq!(merged[0].expectations, whole.expectations);
}

#[test]
fn a_tables_cases_that_a_file_spells_apart_are_recorded_in_the_first_cases_unit() {
    // A table of two requirements, each declared in V, which a file states
    // in mV and in V: the checker types the table in its first case's unit,
    // V, in which the label is recorded, as it is where the file says 0.5 V.
    let formulas = "target = {0: r().low, 1: r().high}[condition()[\"mode\"]]\n\n";
    let tests = r#"
        "t": test(
            conditions = sweep("mode", q("0 1"), q("1 1")),
            measures = [m := bench().gain],
            expect = [within(m.levels["ref"], target, absolute = q("1 V"), label = "output")],
        ),
    "#;
    let responses = label_unit_responses(2, &[]);
    let bands = |requirements: &[(&str, f64, &str)], shard: Shard| {
        typed_report_of(formulas, tests, requirements, &responses, shard)
    };
    let spelled = bands(&[("low", 500.0, "mV"), ("high", 1.5, "V")], Shard::WHOLE);
    assert_eq!(spelled.errors, Vec::new());
    let alike = bands(&[("low", 0.5, "V"), ("high", 1.5, "V")], Shard::WHOLE);
    assert_eq!(alike.errors, Vec::new());
    let units: Vec<(&str, &str)> = spelled
        .measurements
        .iter()
        .map(|m| (m.unit.as_str(), m.typed_unit.as_str()))
        .collect();
    assert_eq!(units, [("V", "V"), ("V", "V")]);
    for (spelled, alike) in spelled.measurements.iter().zip(&alike.measurements) {
        assert!((spelled.value - alike.value).abs() < 1e-12, "{spelled:?}");
        assert_eq!(spelled.passed, alike.passed);
    }
    let shards: Vec<SpecReport> = (0..2)
        .map(|index| {
            bands(
                &[("low", 500.0, "mV"), ("high", 1.5, "V")],
                Shard { index, count: 2 },
            )
        })
        .collect();
    let merged = reading::merges::merge(&shards).expect("merged");
    assert_eq!(merged[0].errors, Vec::new());
    assert_eq!(merged[0].measurements, spelled.measurements);
}

/// Responses of `conditions` conditions, each a probe's power of `watts`
/// alone.
fn power_responses(conditions: usize, watts: f64) -> protocol::Responses {
    let pool = pool();
    protocol::Responses {
        responses: (0..conditions)
            .map(|index| protocol::Response {
                id: format!("t/{index}/m/0"),
                outcome: Some(protocol::response::Outcome::Result(Box::new(
                    protocol::Packed {
                        type_name: RESULT.to_string(),
                        payload: message(
                            &pool,
                            RESULT,
                            vec![("power", quantity(&pool, watts, "W"))],
                        )
                        .encode_to_vec(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_tables_levels_that_a_file_states_in_dbm_and_dbw_are_recorded_in_their_fields_unit() {
    // Two requirements declared in dBm, which a file states as 0 dBm and
    // -30 dBW, the target of a factor in dB by mode: the checker types the
    // table in its fields' unit, dBm, whichever case the file spells in
    // dBW, and the label is recorded in dBm, whole and merged from shards.
    let formulas = "target = {0: r().power_0, 1: r().power_1}[condition()[\"mode\"]]\n\n";
    let tests = r#"
        "t": test(
            conditions = sweep("mode", q("0 1"), q("1 1")),
            measures = [m := bench().gain],
            expect = [within(m.power, target, factor = q("1 dB"), label = "power")],
        ),
    "#;
    let responses = power_responses(2, 1e-3);
    let bands = |requirements: &[(&str, f64, &str)], shard: Shard| {
        typed_report_of(formulas, tests, requirements, &responses, shard)
    };
    for requirements in [
        [("power_0", 0.0, "dBm"), ("power_1", -30.0, "dBW")],
        [("power_0", -30.0, "dBW"), ("power_1", 0.0, "dBm")],
    ] {
        let whole = bands(&requirements, Shard::WHOLE);
        assert_eq!(whole.errors, Vec::new(), "{requirements:?}");
        for measurement in &whole.measurements {
            assert_eq!(
                (measurement.unit.as_str(), measurement.typed_unit.as_str()),
                ("dBm", "dBm"),
                "{requirements:?}"
            );
            assert!(measurement.passed, "{measurement:?}");
            assert!(measurement.value.abs() < 1e-9, "{measurement:?}");
            let Some(limit::Kind::Between(range)) = &measurement.limit.kind else {
                panic!("{measurement:?} is held to no range");
            };
            assert!(
                (range.low + 1.0).abs() < 1e-9 && (range.high - 1.0).abs() < 1e-9,
                "{measurement:?}"
            );
        }
        assert_eq!(whole.measurements.len(), 2);
        assert_eq!(whole.expectations.len(), 1);
        assert_eq!(
            (
                whole.expectations[0].evaluations,
                whole.expectations[0].failures
            ),
            (2, 0)
        );
        // A shard of one mode records its label as its limit gives it, in
        // dBW where the file states its case so, and the merge records it
        // in dBm, as the whole run does.
        let shards: Vec<SpecReport> = (0..2)
            .map(|index| bands(&requirements, Shard { index, count: 2 }))
            .collect();
        let alone: Vec<&str> = shards
            .iter()
            .flat_map(|shard| shard.measurements.iter().map(|m| m.unit.as_str()))
            .collect();
        let spelled: Vec<&str> = requirements.iter().map(|(_, _, unit)| *unit).collect();
        assert_eq!(alone, spelled);
        let merged = reading::merges::merge(&shards).expect("merged");
        assert_eq!(merged[0].errors, Vec::new(), "{requirements:?}");
        assert_eq!(merged[0].measurements, whole.measurements);
        assert_eq!(merged[0].expectations, whole.expectations);
    }
}

#[test]
fn a_slopes_product_with_a_field_of_no_dimension_is_the_same_whatever_its_file_writes() {
    // A slope per % times a field declared `%` is a voltage, as the checker
    // types it, whether the file writes the field as 0.1 % or as 0.001, read
    // alone and through a table by mode: a figure of no dimension reads in
    // its field's declared unit (`scope::declared`), so the product cancels
    // the slope's % alike, and converts to mV, where a slope per % times a
    // number wouldn't. (A slope in dB/% takes no arithmetic.)
    let formulas = "by_mode = {0: q(\"10 mV/%\") * r().fraction_pct, 1: q(\"10 mV/%\") * r().fraction_pct}[condition()[\"mode\"]]\n\n";
    let test = |target: &str| {
        format!(
            r#"
        "t": test(
            conditions = sweep("mode", q("0 1"), q("1 1")),
            expect = [within(q("1 mV"), to({target}, "mV"), absolute = q("0.5 mV"), label = "power")],
        ),
    "#
        )
    };
    let empty = protocol::Responses::default();
    for (formulas, target) in [
        (formulas, "by_mode"),
        ("", r#"q("10 mV/%") * r().fraction_pct"#),
    ] {
        let tests = test(target);
        let reports: Vec<SpecReport> = [(0.1, "%"), (0.001, "1")]
            .iter()
            .map(|&(value, unit)| {
                typed_report_of(
                    formulas,
                    &tests,
                    &[("fraction_pct", value, unit)],
                    &empty,
                    Shard::WHOLE,
                )
            })
            .collect();
        for (report, written) in reports.iter().zip(["0.1 %", "0.001"]) {
            assert_eq!(report.errors, Vec::new(), "{target}, {written}");
            assert_eq!(report.measurements.len(), 2, "{target}, {written}");
            for measurement in &report.measurements {
                assert_eq!(
                    measurement.unit, "mV",
                    "{target}, {written}: {measurement:?}"
                );
                assert!(measurement.passed, "{target}, {written}: {measurement:?}");
                let Some(limit::Kind::Between(range)) = &measurement.limit.kind else {
                    panic!("{target}, {written}: {measurement:?} is held to no range");
                };
                assert!(
                    (range.low - 0.5).abs() < 1e-12 && (range.high - 1.5).abs() < 1e-12,
                    "{target}, {written}: {measurement:?}"
                );
            }
        }
        assert_eq!(reports[0].expectations, reports[1].expectations, "{target}");
    }
}

#[test]
fn a_ratio_of_like_units_reads_in_its_fields_declared_unit_whatever_its_file_writes() {
    // A field declared V/V, which a file may state in any unit of no
    // dimension, as like units cancel: 500 mV/V, 0.5, 50 % and 0.5 A/A each
    // read as 0.5 V/V (`scope::declared`), held alone and through a
    // product, which is recorded in the unit that its operators give of the
    // declared one, mV*(V/V), whatever the file writes.
    let tests = r#"
        "t": test(
            expect = [
                at_most(q("0.25 V/V"), r().gain_tol, label = "ratio"),
                at_most(q("1 mV"), q("10 mV") * r().gain_tol, label = "scaled"),
            ],
        ),
    "#;
    let empty = protocol::Responses::default();
    let report = |value: f64, unit: &str| {
        let found = typed_report(tests, &[("gain_tol", value, unit)], &empty, Shard::WHOLE);
        assert_eq!(found.errors, Vec::new(), "{unit}");
        found
    };
    let declared = report(0.5, "V/V");
    assert_eq!(held_at_most(&declared.measurements[0]), ("V/V", "V/V", 0.5));
    assert_eq!(held_at_most(&declared.measurements[1]).2, 5.0);
    assert_eq!(declared.measurements[1].unit, "mV*(V/V)");
    for (value, unit) in [(500.0, "mV/V"), (0.5, "1"), (50.0, "%"), (0.5, "A/A")] {
        let found = report(value, unit);
        assert_eq!(found.measurements, declared.measurements, "{unit}");
        assert_eq!(found.expectations, declared.expectations, "{unit}");
    }
}

#[test]
fn a_label_whose_limits_take_one_unit_is_recorded_in_it_whatever_its_typing() {
    // A requirement declared in V, which its file states in mV, at every
    // condition: recorded in mV, as before, typed in V.
    let found = typed_report(
        r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [at_most(m.levels["ref"], r().target, label = "v")],
        ),
    "#,
        &[("target", 500.0, "mV")],
        &label_unit_responses(1, &[]),
        Shard::WHOLE,
    );
    assert_eq!(found.errors, Vec::new());
    assert_eq!(held_at_most(&found.measurements[0]), ("mV", "V", 500.0));
}

#[test]
fn expectations_that_share_a_label_typed_alike_are_recorded_in_their_typed_unit() {
    // Two requirements declared in V, which their file states in mV and in
    // V: the label is recorded in V, the checker's, however the file spells
    // them.
    let found = typed_report(
        r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [
                at_most(m.levels["ref"], r().low, label = "v"),
                at_most(m.levels["tail"], r().high, label = "v"),
            ],
        ),
    "#,
        &[("low", 500.0, "mV"), ("high", 2.0, "V")],
        &label_unit_responses(1, &[]),
        Shard::WHOLE,
    );
    assert_eq!(found.errors, Vec::new());
    let recorded: Vec<_> = found.measurements.iter().map(held_at_most).collect();
    assert_eq!(recorded, [("V", "V", 0.5), ("V", "V", 2.0)]);
    assert_eq!(found.expectations.len(), 1);
}

#[test]
fn a_key_of_each_and_a_label_written_out_typed_alike_are_recorded_in_their_typed_unit() {
    // A key of each(...) that names another expectation's label, which only
    // the run's measurements show: both typed in V, one bound by a
    // requirement that its file states in mV. Recorded in V, whole and as a
    // merge of shards, where each shard holds one.
    let tests = r#"
        "t": test(
            conditions = sweep("vref", q("1 V"), q("2 V")),
            measures = [m := bench().gain],
            expect = [
                at_least(each(m.levels), r().target, label = "rail_{}"),
                at_least(m.levels["ref"], condition()["vref"] / 10, label = "rail_ref"),
            ],
        ),
    "#;
    let responses = label_unit_responses(2, &[]);
    for target in [(0.1, "V"), (100.0, "mV")] {
        let requirements = [("target", target.0, target.1)];
        let whole = typed_report(tests, &requirements, &responses, Shard::WHOLE);
        assert_eq!(whole.errors, Vec::new(), "{target:?}");
        let rail: Vec<(&str, &str)> = whole
            .measurements
            .iter()
            .filter(|m| m.label == "rail_ref")
            .map(|m| (m.unit.as_str(), m.typed_unit.as_str()))
            .collect();
        assert_eq!(rail, [("V", "V"); 4], "{target:?}");
        let shards: Vec<SpecReport> = (0..2)
            .map(|index| typed_report(tests, &requirements, &responses, Shard { index, count: 2 }))
            .collect();
        let merged = reading::merges::merge(&shards).expect("merged");
        assert_eq!(merged[0].errors, Vec::new(), "{target:?}");
        assert_eq!(merged[0].expectations, whole.expectations, "{target:?}");
    }
}

#[test]
fn a_key_that_some_conditions_lack_keeps_its_records_unit() {
    // `ibias` at the condition of 1 V alone: its label's records take one
    // unit, V, which it keeps, as a label whose records agree does; the
    // other keys' records are in mV and in V, and are recorded in mV, their
    // typed unit.
    let found = typed_report(
        r#"
        "t": test(
            conditions = sweep("vref", q("500 mV"), q("1 V")),
            measures = [m := bench().gain],
            expect = [at_most(each(m.levels), condition()["vref"], label = "v_{}")],
        ),
    "#,
        &[],
        &label_unit_responses(2, &[(0, "ibias")]),
        Shard::WHOLE,
    );
    assert_eq!(found.errors, Vec::new());
    let ibias: Vec<_> = found
        .measurements
        .iter()
        .filter(|m| m.label == "v_ibias")
        .map(held_at_most)
        .collect();
    assert_eq!(ibias, [("V", "mV", 1.0)]);
    assert!(
        found
            .measurements
            .iter()
            .filter(|m| m.label != "v_ibias")
            .all(|m| m.unit == "mV" && m.typed_unit == "mV")
    );
}

// ---------------------------------------------------------------------------
// A spread by ratio, `greatest_to_least_ratio(...)` (proposals/done/decibels_and_ratios.md,
// step 6): the greatest over the least, beside `peak_to_peak`.
// ---------------------------------------------------------------------------

/// The proposal's worked example: a gain over temperature at each corner
/// and supply, held to 0.1 dB, its expectations `expect`.
fn gain_over_temperature(derived: &str, expect: &str) -> String {
    format!(
        r#"
        "response": test(
            conditions = corners("tt", "ss") * temperatures(-40, 27, 125) * supplies(1.0),
            measures = [gain := bench().gain],
            derived = [{derived}],
            expect = [{expect}],
        ),
"#
    )
}

/// The gains of `gain_over_temperature`'s calls: tt's from 10.012 at
/// -40 °C to 10.000 at 125 °C, ss's from 10.0 to 10.2.
fn gains_over_temperature() -> BTreeMap<String, f64> {
    [10.012, 10.006, 10.000, 10.0, 10.1, 10.2]
        .into_iter()
        .enumerate()
        .map(|(index, gain)| (format!("response/{index}/gain/0"), gain))
        .collect()
}

#[test]
fn a_gains_variation_over_temperature_records_its_ratio_in_db_and_two_temperatures() {
    // The worked example: a gain from 10.000 to 10.012 varies by 0.0104 dB,
    // under 0.1 dB, and its record names the two temperatures that set it.
    // The mistaken spelling, amplitude_db of the peak-to-peak, records the
    // dB of a difference, -38.4 dB, which passes any limit above it.
    let tests = gain_over_temperature(
        r#"spread := peak_to_peak(gain.gain, over = "temperature", per = ["corner", "supply"])"#,
        r#"
                at_most(
                    greatest_to_least_ratio(amplitude_db(gain.gain), over = "temperature", per = ["corner", "supply"]),
                    q("0.1 dB"),
                    label = "gain_variation",
                ),
                at_most(amplitude_db(spread), q("0.1 dB"), label = "mistaken"),
            "#,
    );
    assert_eq!(checker_diagnostics(&tests), Vec::<String>::new());
    let pool = pool();
    let found = simple_report(&tests, &extracted(&pool, &gains_over_temperature()));
    assert_eq!(found.errors, Vec::new());
    let variation = labelled(&found, "gain_variation");
    let words: Vec<(String, &str, bool)> = variation
        .iter()
        .map(|m| (format!("{:.4}", m.value), m.unit.as_str(), m.passed))
        .collect();
    // ss's gain varies by 2 %, 0.172 dB, over the limit.
    assert_eq!(
        words,
        [
            ("0.0104".to_string(), "dB", true),
            ("0.1720".to_string(), "dB", false)
        ]
    );
    assert!((variation[0].value - 20.0 * (10.012_f64 / 10.0).log10()).abs() < 1e-12);
    // Its record: a reduction of its own kind, in dB of members in dB, and
    // the members at -40 °C and 125 °C that set it.
    let group = variation[0].group.as_option().expect("a group's");
    assert_eq!(group.kept, ["corner", "supply"]);
    let [reduction] = group.reductions.as_slice() else {
        panic!("one reduction: {:?}", group.reductions);
    };
    assert_eq!(
        reduction.kind,
        EnumValue::from(ReductionKind::GREATEST_TO_LEAST_RATIO)
    );
    assert_eq!(
        (reduction.unit.as_str(), reduction.member_unit.as_str()),
        ("dB", "dB")
    );
    assert_eq!(reduction.value, variation[0].value);
    assert_eq!(
        (reduction.greatest, reduction.least, reduction.nan),
        (Some(0), Some(2), None)
    );
    let temperature = |position: Option<i32>| {
        let member =
            &reduction.members[usize::try_from(position.expect("set")).expect("a position")];
        member.point.temperature.as_option().cloned()
    };
    assert_eq!(temperature(reduction.greatest), Some(q(-40.0, "degC")));
    assert_eq!(temperature(reduction.least), Some(q(125.0, "degC")));
    assert_eq!(
        reading::words::describe_group(group, 2),
        [
            "at each corner and supply (2 groups)",
            "the greatest-to-least ratio over 3 points of temperature"
        ]
    );
    let mistaken = labelled(&found, "mistaken");
    assert_eq!(format!("{:.1}", mistaken[0].value), "-38.4");
    assert!(mistaken[0].passed);
}

#[test]
fn a_spread_by_ratio_across_a_collection_records_the_two_members_that_set_it() {
    // At the first condition, a gain of 3: levels ibias 1.5 V, ref 0.75 V
    // and tail 3 V; fractions 0.5 and 1.
    let pool = pool();
    let found = simple_report(
        &TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            concat!(
                r#"at_most(greatest_to_least_ratio(gain.levels), q("5 V/V"), label = "levels"),"#,
                "\n",
                r#"at_most(greatest_to_least_ratio(to(gain.levels, "dBV")), q("13 dB"), label = "levels_db"),"#,
                "\n",
                r#"at_most(greatest_to_least_ratio(gain.fractions), q("3 1"), label = "fractions"),"#,
                "\n",
                r#"at_most(greatest_to_least_ratio(exp(gain.fractions)), q("2 1"), label = "numbers"),"#,
                "\n",
            ),
        ),
        &extracted(&pool, &gains()),
    );
    assert_eq!(found.errors, Vec::new());
    let first_of = |label: &str| labelled(&found, label)[0];
    let record = |greatest: &str, least: &str, count: i32| CollectionReduction {
        kind: EnumValue::from(ReductionKind::GREATEST_TO_LEAST_RATIO),
        count,
        greatest: Some(greatest.to_string()),
        least: Some(least.to_string()),
        ..Default::default()
    };
    // Linear members: their quotient, in the quotient of their unit by
    // itself.
    let levels = first_of("levels");
    assert_eq!((levels.value, levels.unit.as_str()), (4.0, "V/V"));
    assert_eq!(
        levels.collection_reduction.as_option(),
        Some(&record("tail", "ref", 3))
    );
    // Levels: the greatest less the least, in dB.
    let levels_db = first_of("levels_db");
    assert!((levels_db.value - 20.0 * 4f64.log10()).abs() < 1e-12);
    assert_eq!(levels_db.unit, "dB");
    assert_eq!(
        levels_db.collection_reduction.as_option(),
        Some(&record("tail", "ref", 3))
    );
    // Of `1`, `1`; of numbers, a number.
    let fractions = first_of("fractions");
    assert_eq!((fractions.value, fractions.unit.as_str()), (2.0, "1"));
    assert_eq!(
        fractions.collection_reduction.as_option(),
        Some(&record("1", "0", 2))
    );
    let numbers = first_of("numbers");
    assert!((numbers.value - 0.5f64.exp()).abs() < 1e-12);
    assert_eq!(
        reading::words::describe_value(levels),
        "4 V/V (the greatest-to-least ratio of 3, [ref] to [tail])"
    );
}

#[test]
fn a_spread_by_ratio_refuses_each_member_that_it_takes_no_ratio_of() {
    // A test a refusal, each of one condition, at a gain of 1: errors of 1,
    // 2 and 3 V; levels ibias 0.5 V, ref 0.25 V and tail 1 V.
    let refusals = [
        // Of currents -1 mA and -3 mA the greatest over the least would be
        // 1/3, under any limit of a spread.
        (
            "negative",
            r#"greatest_to_least_ratio(-gain.errors)"#,
            "greatest_to_least_ratio(...)'s figure of 0 is -1 V, which isn't positive: of linear figures greatest_to_least_ratio(...) takes positive ones alone, as the greatest over the least of -2 mA and -1 mA would be 0.5, under any limit of a spread; write greatest_to_least_ratio(abs(...)) where their magnitudes are meant",
        ),
        (
            "zero",
            r#"greatest_to_least_ratio(gain.errors - q("1 V"))"#,
            "greatest_to_least_ratio(...)'s figure of 0 is 0 V, which isn't positive: of linear figures greatest_to_least_ratio(...) takes positive ones alone, as the greatest over 0 has no value",
        ),
        // A ratio of 0, converted.
        (
            "none",
            r#"greatest_to_least_ratio(amplitude_db((gain.errors - q("1 V")) / q("1 V")))"#,
            "greatest_to_least_ratio(...)'s figure of 0 is -inf dB, which isn't finite: of figures in dB and levels greatest_to_least_ratio(...) takes finite ones alone, as -inf is the level of none, over which the greatest has no ratio",
        ),
        (
            "temperature",
            r#"greatest_to_least_ratio(condition().temperature + gain.fractions * q("10 K"))"#,
            "greatest_to_least_ratio(...) takes no temperature in degC, as a ratio of temperatures in degC depends on where their zero is: their spread is peak_to_peak(...), in K",
        ),
        // A level among linear figures, which the first, 1 mW, would
        // convert into its unit.
        (
            "mixed",
            r#"greatest_to_least_ratio(max(powers, to(gain.levels * q("1 uA"), "dBm")))"#,
            "greatest_to_least_ratio(...)'s figure of ref is 0 dBm, in dB or a level, where its first figure, 1 mW, is linear: greatest_to_least_ratio(...) takes figures of one kind, as the first would decide between their quotient and their difference in dB; convert them into one unit with to(...)",
        ),
    ];
    let mut tests = String::new();
    for (name, value, _) in &refusals {
        tests.push_str(&format!(
            r#"
        "{name}": test(
            measures = [gain := bench().gain],
            expect = [at_most({value}, q("100 1"), label = "{name}")],
        ),
"#
        ));
    }
    let text = format!(
        "powers = {{\"ibias\": q(\"1 mW\"), \"ref\": q(\"0 dBm\"), \"tail\": q(\"2 mW\")}}\n\n{}",
        crate::tests::spec_text(&tests)
    );
    let pool = pool();
    let gains: BTreeMap<String, f64> = refusals
        .iter()
        .map(|(name, _, _)| (format!("{name}/0/gain/0"), 1.0))
        .collect();
    let found = report_of(
        &spec_format::read_spec(&text).expect("the spec reads"),
        &extracted(&pool, &gains),
        &reported(),
        &Preparation::default(),
        no_stages(),
        Shard::WHOLE,
    )
    .expect("a report");
    for (name, _, why) in &refusals {
        assert!(labelled(&found, name).is_empty(), "{name}");
        assert_eq!(
            errors_saying(&found, why).len(),
            1,
            "{name}: {:?}",
            found.errors
        );
    }
    // Their magnitudes, which abs(...) states, are a spread by ratio.
    let magnitudes = simple_report(
        r#"
        "magnitudes": test(
            measures = [gain := bench().gain],
            expect = [at_most(greatest_to_least_ratio(abs(-gain.errors)), q("4 V/V"), label = "magnitudes")],
        ),
"#,
        &extracted(&pool, &[("magnitudes/0/gain/0".to_string(), 1.0)].into()),
    );
    assert_eq!(magnitudes.errors, Vec::new());
    let found = labelled(&magnitudes, "magnitudes");
    assert_eq!((found[0].value, found[0].unit.as_str()), (3.0, "V/V"));
    // A member that is no number, as a gain that is none gives, is refused
    // too, naming it, where `peak_to_peak` records it.
    let none = simple_report(
        r#"
        "none": test(
            measures = [gain := bench().gain],
            expect = [at_most(greatest_to_least_ratio(gain.levels), q("4 V/V"), label = "none")],
        ),
"#,
        &extracted(&pool, &[("none/0/gain/0".to_string(), f64::NAN)].into()),
    );
    assert!(labelled(&none, "none").is_empty());
    assert_eq!(
        errors_saying(
            &none,
            "greatest_to_least_ratio(...)'s figure of ibias is no number, which isn't finite: greatest_to_least_ratio(...) takes positive finite figures alone"
        )
        .len(),
        1,
        "{:?}",
        none.errors
    );
}

#[test]
fn a_spread_by_ratio_over_conditions_names_the_member_that_it_refuses_by_its_point() {
    // At ss's 27 °C the gain is negative: the group's case fails, naming
    // the member by its point, and tt's group is held as ever.
    let tests = gain_over_temperature(
        "",
        r#"at_most(greatest_to_least_ratio(gain.gain, over = "temperature", per = ["corner", "supply"]), q("1.1 (V/V)/(V/V)"), label = "variation")"#,
    );
    assert_eq!(checker_diagnostics(&tests), Vec::<String>::new());
    let mut gains = gains_over_temperature();
    gains.insert("response/4/gain/0".to_string(), -10.1);
    let pool = pool();
    let found = simple_report(&tests, &extracted(&pool, &gains));
    let variation = labelled(&found, "variation");
    assert_eq!(variation.len(), 1);
    assert_eq!(variation[0].unit, "(V/V)/(V/V)");
    assert!((variation[0].value - 1.0012).abs() < 1e-12);
    let [error] = found.errors.as_slice() else {
        panic!("one error: {:?}", found.errors);
    };
    assert!(
        error.message.contains(
            "greatest_to_least_ratio(...)'s member at temperature 27 degC is -10.1 V/V, which isn't positive"
        ),
        "{}",
        error.message
    );
    assert_eq!(error.condition.corner, "ss");
}

#[test]
fn a_spread_by_ratio_of_ratios_is_of_no_dimension() {
    // Members in V/V, whose greatest over least is in (V/V)/(V/V), of no
    // dimension, as like units cancel: held to a limit in 1, in V/V, in A/A
    // or in % alike, and recorded in each limit's unit, the same figures as
    // in (V/V)/(V/V), but scaled into %.
    let report = |limit: &str| {
        let tests = gain_over_temperature(
            "",
            &format!(
                r#"at_most(greatest_to_least_ratio(gain.gain, over = "temperature", per = ["corner", "supply"]), {limit}, label = "variation")"#
            ),
        );
        assert_eq!(checker_diagnostics(&tests), Vec::<String>::new(), "{limit}");
        let pool = pool();
        let found = simple_report(&tests, &extracted(&pool, &gains_over_temperature()));
        assert_eq!(found.errors, Vec::new(), "{limit}");
        labelled(&found, "variation")
            .iter()
            .map(|m| (m.unit.clone(), m.value, m.passed))
            .collect::<Vec<_>>()
    };
    let written = report("q(\"1.1 (V/V)/(V/V)\")");
    assert!(!written.is_empty());
    for (limit, unit, scale) in [
        ("q(\"1.1 1\")", "1", 1.0),
        ("q(\"1.1 V/V\")", "V/V", 1.0),
        ("q(\"1.1 A/A\")", "A/A", 1.0),
        ("q(\"110 %\")", "%", 100.0),
    ] {
        let found = report(limit);
        assert_eq!(found.len(), written.len(), "{limit}");
        for ((found_unit, value, passed), (_, of, was)) in found.iter().zip(&written) {
            assert_eq!((found_unit.as_str(), passed), (unit, was), "{limit}");
            assert!(
                (value - of * scale).abs() <= 1e-12 * of * scale,
                "{limit}: {value} {of}"
            );
        }
    }
}

#[test]
fn a_spread_by_ratios_shards_merge_to_the_whole_runs_report() {
    // Typed as a check types it, over the conditions and across a
    // collection, dealt to two and three shards: merged, the whole check's
    // records, their reductions' records too.
    let tests = r#"
        "response": test(
            conditions = corners("tt", "ss") * supplies(1.0, 1.1, 1.2),
            measures = [gain := bench().gain],
            derived = [match := greatest_to_least_ratio(gain.levels)],
            expect = [
                at_most(greatest_to_least_ratio(amplitude_db(gain.gain), over = "supply", per = "corner"), q("3 dB"), label = "variation"),
                at_most(greatest_to_least_ratio(match, over = ["corner", "supply"]), q("2 1"), label = "matched"),
                at_most(greatest_to_least_ratio(gain.levels), q("5 V/V"), label = "levels"),
            ],
        ),
"#;
    let pool = pool();
    let responses = extracted(&pool, &gains());
    let whole = typed_report(tests, &[], &responses, Shard::WHOLE);
    assert_eq!(whole.errors, Vec::new());
    let variation = labelled(&whole, "variation");
    assert_eq!(variation.len(), 2);
    assert!(variation.iter().all(|m| m.typed_unit == "dB"));
    // tt's gains 3 and 4, a ratio of 4/3.
    assert!((variation[0].value - 20.0 * (4.0_f64 / 3.0).log10()).abs() < 1e-12);
    // A ratio of the matches, each in V/V, is in the quotient of their unit
    // by itself, of no dimension, which its limit in 1 records it in.
    let matched = labelled(&whole, "matched");
    assert_eq!((matched[0].value, matched[0].unit.as_str()), (1.0, "1"));
    let reduction = &matched[0].group.reductions[0];
    assert_eq!(
        (reduction.unit.as_str(), reduction.member_unit.as_str()),
        ("(V/V)/(V/V)", "V/V")
    );
    let members = &reduction.members;
    assert!(
        members
            .iter()
            .all(|m| m.collection.kind == EnumValue::from(ReductionKind::GREATEST_TO_LEAST_RATIO))
    );
    let alone = reading::merges::merge(std::slice::from_ref(&whole)).expect("merged");
    for count in [2, 3] {
        let shards: Vec<SpecReport> = (0..count)
            .map(|index| typed_report(tests, &[], &responses, Shard { index, count }))
            .collect();
        let merged = reading::merges::merge(&shards).expect("merged");
        let (found, expected) = (records(&merged[0]), records(&alone[0]));
        assert_eq!(found.measurements, expected.measurements, "{count} shards");
        assert_eq!(found.errors, expected.errors, "{count} shards");
        assert_eq!(
            found.summaries.len(),
            expected.summaries.len(),
            "{count} shards"
        );
    }
}

#[test]
fn a_samples_member_that_isnt_positive_fails_its_spread_by_ratio_naming_the_sample_and_the_point() {
    // Each part's spread by ratio over the supply, which a statistic of the
    // parts reads: a part whose gain at one supply is 0, or negative, has no
    // ratio there, so the group fails, naming the sample and the point, as
    // no record keeps a sample's members.
    let tests = r#"
        "mc": test(
            conditions = supplies(1.0, 1.05),
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            derived = [spread := greatest_to_least_ratio(gains.gain, over = "supply")],
            expect = [at_most(mean(spread), q("2 1"), label = "spread")],
        ),
"#;
    assert_eq!(checker_diagnostics(tests), Vec::<String>::new());
    let pool = pool();
    let gains = |low: [f64; 3], high: [f64; 3]| -> BTreeMap<String, f64> {
        (0..3)
            .flat_map(|sample| {
                [
                    (format!("mc/0/gains/{sample}"), low[sample]),
                    (format!("mc/1/gains/{sample}"), high[sample]),
                ]
            })
            .collect()
    };
    // Every part's gain positive: the mean of their ratios, 1.1, 1.2 and 1.
    let found = simple_report(
        tests,
        &extracted(&pool, &gains([2.0, 1.0, 3.0], [2.2, 1.2, 3.0])),
    );
    assert_eq!(found.errors, Vec::new());
    let [spread] = labelled(&found, "spread")[..] else {
        panic!("one mean: {:?}", found.measurements);
    };
    assert!(spread.passed);
    for (low, high, said) in [
        (
            [2.0, 1.0, 3.0],
            [2.2, 0.0, 3.0],
            "greatest_to_least_ratio(...)'s member at supply 1.05 of sample 1 is 0 V/V, which isn't positive",
        ),
        (
            [2.0, 1.0, -3.0],
            [2.2, 1.2, 3.0],
            "greatest_to_least_ratio(...)'s member at supply 1 of sample 2 is -3 V/V, which isn't positive",
        ),
    ] {
        let found = simple_report(tests, &extracted(&pool, &gains(low, high)));
        assert!(labelled(&found, "spread").is_empty());
        assert_eq!(
            errors_saying(&found, said).len(),
            1,
            "{said}: {:?}",
            found.errors
        );
    }
}

/// A NaN never counts as a pass: a statistic that isn't finite is refused,
/// never recorded, alone, in `each(...)` and in `worst(...)`. The run
/// refuses a sample that isn't a number before any statistic takes it, so
/// here the arithmetic makes one, past the doubles' range: the review's
/// example, a mean times 1e308 A, whose upper bound `at_least` would
/// otherwise pass over, and each and every member's spread times as much.
#[test]
fn a_statistic_that_isnt_finite_is_refused_alone_in_each_and_in_worst() {
    let pool = pool();
    let tests = |expectation: &str| {
        format!(
            r#""mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [
                {expectation},
                at_least(q("1 V"), q("0 V"), label = "after"),
            ],
        ),"#
        )
    };
    let words = "which isn't finite: no limit holds a statistic that isn't, as one that isn't a \
                 number would pass or fail it by accident, and an infinite bound would pass a \
                 limit on its side";
    for expectation in [
        r#"at_least(mean(gains.errors[0]) * q("1e308 A"), q("1 W"), label = "power")"#,
        r#"at_most(each(3 * sigma(gains.levels) * q("1e308 A")), q("1 W"), label = "{}_power")"#,
        r#"at_most(worst(3 * sigma(gains.errors) * q("1e308 A")), q("1 W"), label = "power")"#,
    ] {
        let found = simple_report(&tests(expectation), &extracted(&pool, &gains()));
        let refused = errors_saying(&found, words);
        assert_eq!(refused.len(), 1, "{expectation}: {:?}", found.errors);
        assert!(
            refused[0].contains("a statistic times 1e+308 A is"),
            "{expectation}: {}",
            refused[0]
        );
        assert!(
            found.measurements.iter().all(|m| m.label == "after"),
            "{expectation}: {:?}",
            found.measurements
        );
    }
}

/// The checker types a spread of temperatures in `degC` in `K`, as the run
/// gives it: converted to `mK` it checks and records, and to `degC`, an
/// absolute temperature, the checker refuses it, as the run does.
#[test]
fn a_spread_of_temperatures_is_in_kelvin_to_the_checker_and_the_run() {
    let pool = pool();
    let tests = |value: &str| {
        format!(
            r#""mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most({value}, q("10 K"), label = "drift")],
        ),"#
        )
    };
    let temperatures = r#"condition().temperature + gains.errors[0] * q("1 K/V")"#;
    let into_mk = tests(&format!(r#"to(sigma({temperatures}), "mK")"#));
    assert_eq!(checker_diagnostics(&into_mk), Vec::<String>::new());
    let found = simple_report(&into_mk, &extracted(&pool, &gains()));
    assert_eq!(found.errors, Vec::new());
    let [drift] = labelled(&found, "drift")[..] else {
        panic!("one drift: {:?}", found.measurements);
    };
    let kelvins: Vec<Quantity> = [4.5, 5.25, 6.0]
        .into_iter()
        .map(|g| q(27.0 + g, "degC"))
        .collect();
    let spread = sigma(&kelvins)
        .and_then(|s| s.converted("mK"))
        .expect("a spread in mK");
    assert_eq!(spread.0.unit, "mK");
    assert_eq!(drift.unit, "K");
    assert!((drift.value - spread.0.upper / 1000.0).abs() <= 1e-12 * drift.value);
    // Refused by the checker and the run alike, in the one definition's
    // words.
    let into_degc = tests(&format!(r#"to(sigma({temperatures}), "degC")"#));
    let refused = checker_diagnostics(&into_degc);
    assert_eq!(refused.len(), 1, "{refused:?}");
    let words = "\"K\" doesn't convert to \"degC\"";
    assert!(refused[0].contains(words), "{refused:?}");
    let found = simple_report(&into_degc, &extracted(&pool, &gains()));
    assert_eq!(errors_saying(&found, words).len(), 1, "{:?}", found.errors);
}

/// A mean of temperatures in `degC` shifts by a difference in `K` written
/// either side of `+`, as `+` commutes: the checker takes both orders, and
/// the run records the same temperature of each.
#[test]
fn a_mean_of_temperatures_shifts_by_a_difference_either_side() {
    let pool = pool();
    let tests = |value: &str| {
        format!(
            r#""mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most({value}, q("100 degC"), label = "warm")],
        ),"#
        )
    };
    let temperatures = r#"mean(condition().temperature + gains.errors[0] * q("1 K/V"))"#;
    let mut recorded = Vec::new();
    for value in [
        format!(r#"{temperatures} + q("1 K")"#),
        format!(r#"q("1 K") + {temperatures}"#),
    ] {
        let tests = tests(&value);
        assert_eq!(checker_diagnostics(&tests), Vec::<String>::new(), "{value}");
        let found = simple_report(&tests, &extracted(&pool, &gains()));
        assert_eq!(found.errors, Vec::new(), "{value}");
        let [warm] = labelled(&found, "warm")[..] else {
            panic!("one warm: {:?}", found.measurements);
        };
        assert_eq!(warm.unit, "degC", "{value}");
        recorded.push(warm.value.to_bits());
    }
    assert_eq!(recorded[0], recorded[1]);
}

/// An expectation that fails to evaluate (as when one item in a collection
/// leaves a field unset) records its own TestError with its label and
/// position while later expectations of the same test still evaluate and
/// report both passes and failures.
#[test]
fn an_errored_expectation_does_not_drop_later_expectations() {
    let pool = pool();
    // Exact shape of the reported bug: one item of a map leaves a field
    // unset while the scalar figures of the same result are set.
    let mut responses = protocol::Responses::default();
    let group_with = |name: &str, entries: &[(&str, f64)]| {
        Field::Message(message(
            &pool,
            "ledare.runner_test.ProbeGroup",
            vec![
                ("name", Field::String(name.to_string())),
                (
                    "voltages",
                    Field::Map(MapValue::from_entries(
                        entries
                            .iter()
                            .map(|(k, v)| {
                                (MapKey::String((*k).to_string()), quantity(&pool, *v, "V"))
                            })
                            .collect(),
                    )),
                ),
            ],
        ))
    };
    let tracks = Field::Map(MapValue::from_entries(vec![
        (
            MapKey::String("a".to_string()),
            group_with("a", &[("tail", 3.0), ("ref", 0.75)]),
        ),
        (
            MapKey::String("b".to_string()),
            group_with("b", &[("tail", 9.0)]),
        ),
    ]));
    responses.responses.push(protocol::Response {
        id: "transitions/0/gain/0".to_string(),
        outcome: Some(protocol::response::Outcome::Result(Box::new(
            protocol::Packed {
                type_name: RESULT.to_string(),
                payload: message(
                    &pool,
                    RESULT,
                    vec![
                        ("gain", quantity(&pool, 3.0, "V/V")),
                        ("fraction", quantity(&pool, 0.3, "1")),
                        ("tracks", tracks),
                    ],
                )
                .encode_to_vec(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let tests = r#""transitions": test(
        measures = [gain := bench().gain],
        expect = [
            at_most(worst(gain.tracks.voltages["tail"]), q("10 V"), label = "tail"),
            at_most(worst(gain.tracks.voltages["ref"]), q("1 V"), label = "ref"),
            at_least(gain.gain, q("10 V/V"), label = "failing_after"),
            at_most(gain.fraction, q("1 1"), label = "passing_after"),
        ],
    ),"#;
    let found = simple_report(tests, &responses);
    let summaries: Vec<(&str, bool)> = found
        .expectations
        .iter()
        .map(|s| (s.label.as_str(), s.passed))
        .collect();
    assert_eq!(
        summaries,
        [
            ("failing_after", false),
            ("passing_after", true),
            ("tail", true),
        ]
    );
    let [error] = found.errors.as_slice() else {
        panic!("one error: {:?}", found.errors);
    };
    assert_eq!(error.test, "test_transitions");
    assert_eq!(error.label, "ref");
    assert_eq!(error.expectation, Some(1));
    assert!(error.group_conditions.is_empty());
    assert!(error.condition.is_set());
    assert!(
        error
            .message
            .contains(r#"gain.tracks["b"].voltages["ref"] isn't set"#),
        "{}",
        error.message
    );
}

/// Multiple erroring expectations at one condition each record their own
/// TestError naming their label and position in `test.expectations` (including
/// across interleaved grouped expectations), a failing shared `derived` entry
/// is cached rather than re-evaluated, an `each(...)` that stops mid-way still
/// lets later sibling expectations run, and a condition where every expectation
/// errors does not add a spurious "made no expectations" error.
#[test]
fn multiple_errored_expectations_report_independently_and_keep_positions() {
    let pool = pool();
    let gains = gains();
    let responses = extracted(&pool, &gains);

    // 1. Interleaved grouped expectation + two erroring expectations sharing a
    // failing `derived` + a passing trailing expectation.
    let spec_text = r#""response": test(
        conditions = corners("tt", "ss"),
        measures = [gain := bench().gain],
        derived = [
            broken := gain.levels["missing"],
            ok := gain.gain,
        ],
        expect = [
            at_most(broken, q("1 V"), label = "first_broken"),
            at_most(peak_to_peak(gain.gain, over = "corner"), q("10 V/V"), label = "spread"),
            at_most(broken * 2, q("2 V"), label = "second_broken"),
            at_least(ok, q("1 V/V"), label = "after_all"),
        ],
    ),"#;
    let found = simple_report(spec_text, &responses);
    // `after_all` evaluated at both conditions, `spread` evaluated at its group.
    assert_eq!(labelled(&found, "after_all").len(), 2);
    assert_eq!(labelled(&found, "spread").len(), 1);
    // Two condition-level errors at each of the two conditions, keeping the
    // exact expectation indices (0 and 2, skipping grouped index 1).
    let errs: Vec<(&str, Option<i32>, bool)> = found
        .errors
        .iter()
        .map(|e| {
            (
                e.label.as_str(),
                e.expectation,
                e.group_conditions.is_empty(),
            )
        })
        .collect();
    assert_eq!(
        errs,
        [
            ("first_broken", Some(0), true),
            ("second_broken", Some(2), true),
            ("first_broken", Some(0), true),
            ("second_broken", Some(2), true),
        ]
    );
    // Verify `broken` was evaluated only once per condition despite two readers.
    let parsed = spec(spec_text);
    let messages = messages(&pool);
    let block = reported();
    let expected = ExpectedResults::new(&parsed, &bench(), &[probe(false)]);
    let extracted_map = Extracted::new(pool.clone(), &expected, &responses).expect("extractions");
    let formulas = crate::tests::no_formulas();
    let eval = Evaluation {
        spec_file: "test.spec",
        formulas: &formulas,
        messages: &messages,
        block: &block,
        extracted: &extracted_map,
        typed: &crate::evaluation::UNTYPED,
    };
    let (rec, counts) = eval.test_counting_derived(&parsed.tests[0], 0, &Condition::default(), 1.8);
    assert_eq!(counts, [1, 1]);
    assert_eq!(rec.errors.len(), 2);
    assert_eq!(rec.measurements.len(), 1);

    // 2. An `each(...)` that stops mid-way still lets later sibling expectations run.
    let after_each = sampled_test(
        r#"at_most(each({"good": q("1 V/V"), "bad": 0 * sigma(gains.gain)}), q("2 V/V"), label = "{}_gain"),
           at_least(q("3 V"), q("1 V"), label = "after_each")"#,
    );
    let labels: Vec<&str> = after_each
        .measurements
        .iter()
        .map(|m| m.label.as_str())
        .collect();
    assert_eq!(labels, ["good_gain", "after_each"]);
    assert_eq!(after_each.errors.len(), 1, "{:?}", after_each.errors);
    assert_eq!(after_each.errors[0].label, "{}_gain");
    assert_eq!(after_each.errors[0].expectation, Some(0));

    // 3. When every expectation errors, "made no expectations" is not emitted.
    let all_failed = sampled_test(
        r#"at_most(0 * sigma(gains.gain), q("1 V/V"), label = "a"),
           at_most(0 * sigma(gains.gain), q("2 V/V"), label = "b")"#,
    );
    assert!(all_failed.measurements.is_empty());
    assert_eq!(all_failed.errors.len(), 2, "{:?}", all_failed.errors);
    assert_eq!(
        all_failed
            .errors
            .iter()
            .map(|e| (e.label.as_str(), e.expectation))
            .collect::<Vec<_>>(),
        [("a", Some(0)), ("b", Some(1))]
    );
    assert!(
        all_failed
            .errors
            .iter()
            .all(|e| !e.message.contains("made no expectations")),
        "{:?}",
        all_failed.errors
    );
}
