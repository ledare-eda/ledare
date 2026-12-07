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
use expectations::statistics::{mean, samples, sigma};
use expectations::values::Given;
use measurement_rust_proto::ledare::{Measurement, limit};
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
use crate::tests::{bench, block, message, messages, pdk, pool, probe, q, quantity, spec};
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
                at_most(-sigma(gains.gain) / 2, q("1 V/V"), label = "half"),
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
    let pool = pool();
    let messages = messages(&pool);
    let expected = ExpectedResults::new(spec, &bench(), &[probe(false)]);
    let extracted = Extracted::new(pool, &expected, responses).expect("extractions");
    report(
        &Check {
            spec,
            spec_file: "test.spec",
            messages: &messages,
            block,
            plan,
            extracted: &extracted,
            unsimulated: &[],
            shard,
            defers_layout,
        },
        &stages,
    )
}

fn simple_report(tests: &str, responses: &protocol::Responses) -> SpecReport {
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
    // As spec.py's `each` records its keys in turn and raises at the first
    // whose record does, whose test's recording keeps what came before:
    // the good key's measurement, as the expectation core records it, and
    // its summary; the bad one's refusal, its samples spreading by none,
    // the test's error at its condition; and nothing after it recorded.
    let pool = pool();
    let found = simple_report(
        &TESTS.replace(
            r#"at_most(3 * sigma(gains.gain), q("1 V/V"), label = "spread"),"#,
            r#"at_most(each({"good": q("1 V/V"), "bad": 0 * sigma(gains.gain)}), q("2 V/V"), label = "{}_gain"),"#,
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
        recorded,
        [recorded_at_most(
            "good_gain",
            Given::Quantity(q(1.0, "V/V")),
            q(2.0, "V/V")
        )]
    );
    let summaries: Vec<(&str, i32)> = found
        .expectations
        .iter()
        .filter(|s| s.test == "test_mismatch")
        .map(|s| (s.label.as_str(), s.evaluations))
        .collect();
    assert_eq!(summaries, [("good_gain", 1)]);
    let errors: Vec<&str> = found
        .errors
        .iter()
        .filter(|e| e.test == "test_mismatch")
        .map(|e| e.message.as_str())
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains("bad_gain: its 3 samples don't spread"),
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
fn each_and_every_read_across_a_collection_by_its_keys_in_its_order() {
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
    // every records the one nearest failing, the largest under at_most,
    // with its key and how many it held.
    let pool = pool();
    let found = simple_report(
        &TESTS.replace(
            r#"at_least(gain.gain, q("2 V/V"), label = "gain"),"#,
            r#"at_most(every(gain.errors[1:]), q("10 V"), label = "error"),"#,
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
                r#"at_most(every(3 * sigma(gains.errors[1:])), q("20 V"), label = "errors_3sigma"),"#,
                "\n",
                r#"at_most(every(abs(mean(gains.levels) - q("2 V"))), q("5 V"), label = "levels_mean"),"#,
                "\n",
                r#"at_most(every(3 * sigma(gains.errors * 0)), q("1 V"), label = "unspread_all"),"#,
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
        let est = sigma(&xs, None).unwrap().scaled(3.0).unwrap().0;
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
        let est = mean(&xs, None)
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
            r#"at_most(every(3 * sigma(gains.levels)), q("20 V"), label = "levels_3sigma"),"#,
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
    // least 1; of every(...), the first that is false, by its key, and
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
            r#"is_true(every(gain.steps.settled), label = "settled"),"#,
            (0.0, false, "1", 2, vec![("0", 1.0), ("1", 0.0)]),
        ),
        (
            r#"is_true(every(gain.steps[:1].settled), label = "settled"),"#,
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
        r#"within_relative(each(gain.tracks.voltages["tail"]), each(gain.tracks.voltages["tail"]), 0.1, label = "{}_tail"),"#,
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
    // (target and tolerance), within_relative (target and fraction, plain
    // and in each(...)) — reads a measure's figure through a map's key, a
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
                    gain.steps[0].settling[0],
                    label = "within_nested",
                ),
                within(
                    gain.tracks["b"].voltages["tail"],
                    gain.tracks["a"].voltages["tail"],
                    q("10 V"),
                    label = "within_map",
                ),
                within_relative(
                    gain.levels["tail"],
                    gain.levels["ibias"],
                    gain.fractions[1],
                    label = "within_relative_fraction",
                ),
                within_relative(
                    each(gain.tracks.voltages["tail"]),
                    each(gain.tracks.voltages["tail"]),
                    gain.fractions[0],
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

    let m = at_first("within_relative_fraction");
    assert_eq!(m.value, 3.0);
    assert_eq!(m.unit, "V");
    let Some(limit::Kind::Between(range)) = &m.limit.kind else {
        panic!("within_relative_fraction: a range");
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
    // relative tolerance and records no measurement.
    let bound_cases = [
        r#"at_least(q("1 V/V"), sigma(gains.gain), label = "at_least")"#,
        r#"at_most(q("1 V/V"), mean(gains.gain), label = "at_most")"#,
        r#"between(q("1 V/V"), q("0 V/V"), 3 * sigma(gains.gain), label = "between")"#,
        r#"within(q("1 V/V"), sigma(gains.gain), q("1 V/V"), label = "within_target")"#,
        r#"within(q("1 V/V"), q("1 V/V"), sigma(gains.gain), label = "within_tol")"#,
        r#"within_relative(q("1 V/V"), sigma(gains.gain), 0.1, label = "within_rel_target")"#,
        r#"at_least(each({"a": q("1 V")}), sigma(gains.levels["tail"]), label = "{}_each_bound")"#,
    ];
    for expect in bound_cases {
        let found = sampled_test(expect);
        assert_eq!(found.measurements, Vec::new(), "{expect}");
        let error = found.error.expect("an error");
        assert!(
            error.contains("a limit is a quantity, not a statistic of samples"),
            "{expect}: {error}"
        );
    }
    let fraction_cases = [
        r#"within_relative(q("1 V/V"), q("1 V/V"), sigma(gains.fraction), label = "rel_frac")"#,
        r#"within_relative(each({"a": q("1 V")}), q("1 V"), sigma(gains.fraction), label = "{}_each_frac")"#,
    ];
    for expect in fraction_cases {
        let found = sampled_test(expect);
        assert_eq!(found.measurements, Vec::new(), "{expect}");
        let error = found.error.expect("an error");
        assert!(
            error.contains("a relative tolerance is a number"),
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
    // every records the one nearest failing, with its key.
    let found = report(
        r#"at_most(every(layout().coupling["ibias"]), q("2 F"), label = "coupling")"#,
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
            let spread = sigma(&samples, None).expect("a sigma");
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
    let spread: Estimate = sigma(&samples_of, None).expect("a sigma");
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
                mean(&samples_of, None)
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
                spread
                    .scaled(-1.0)
                    .expect("negated")
                    .scaled(1.0 / 2.0)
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
    // the gradient's.
    let cases = sampled(&gains, "slopes/0/gains", 16);
    let (numbers, stated) = samples(&cases, None, "gradient_sensitivities").expect("numbers");
    let per = sensitivity(&numbers.try_into().expect("sixteen"), &stated)
        .expect("a sensitivity")
        .threshold;
    let slope = found.measurements.last().expect("the slope");
    assert_eq!(per.unit, "(V/V)/(V/m)");
    assert_eq!(slope.unit, per.unit);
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
    };
    let test = Test {
        name: "none".to_string(),
        ..Default::default()
    };
    let found = evaluation.test(&test, 0, &Condition::default(), 1.8);
    assert_eq!(found.measurements, Vec::new());
    assert_eq!(found.error.as_deref(), Some("made no expectations"));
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
    };
    evaluation.test(&spec.tests[0], 0, &Condition::default(), 1.8)
}

#[test]
fn an_estimates_arithmetic_is_python_s_of_numbers_and_quantities() {
    // As spec.py's `Estimate` takes each operator: of a number, written,
    // a number's field or the condition's supply scale; of a quantity, of
    // the unit 1 too; each step the expectation core's, which refuses
    // what means nothing of the estimate's unit in its words.
    let gains = gains();
    let gain = sampled(&gains, "mismatch/0/gains", 3);
    let fraction: Vec<Quantity> = gain
        .iter()
        .map(|g| q(g.value.expect("a value") / 10.0, "1"))
        .collect();
    let s = sigma(&gain, None).expect("a sigma");
    let m = mean(&fraction, None).expect("a mean");
    let refused = |found: Result<Estimate, expectations::estimates::Refusal>| {
        found.expect_err("refused").to_string()
    };
    let nothing_else = spec_format::estimates::NOTHING_ELSE.to_string();
    let by_hand = spec_format::estimates::BY_HAND.to_string();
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
        (r#"q("2 1") * sigma(gains.gain)"#, Err(by_hand.clone())),
        (r#"sigma(gains.gain) * q("2 V")"#, Err(by_hand.clone())),
        ("sigma(gains.gain) * r().load", Err(by_hand)),
        ("sigma(gains.gain) / 2", ok(s.scaled(1.0 / 2.0))),
        (
            r#"to(sigma(gains.gain) / q("2 1"), "V/V")"#,
            ok(s.divided(&q(2.0, "1")).and_then(|e| e.stated("V/V"))),
        ),
        (
            r#"to(sigma(gains.gain) / q("2 V"), "1/V")"#,
            ok(s.divided(&q(2.0, "V")).and_then(|e| e.stated("1/V"))),
        ),
        (
            r#"mean(gains.fraction) + q("0.1 1")"#,
            ok(m.plus(&q(0.1, "1"))),
        ),
        (
            r#"q("0.1 1") + mean(gains.fraction)"#,
            ok(m.plus(&q(0.1, "1"))),
        ),
        (
            "mean(gains.fraction) + 0.1",
            Err(refused(m.plus_number(0.1))),
        ),
        (
            "0.1 + mean(gains.fraction)",
            Err(refused(m.plus_number(0.1))),
        ),
        (
            r#"mean(gains.fraction) + q("0.1 V")"#,
            Err(refused(m.plus(&q(0.1, "V")))),
        ),
        (
            r#"mean(gains.fraction) - q("0.1 1")"#,
            ok(m.minus(&q(0.1, "1"))),
        ),
        (
            "mean(gains.fraction) - 0.1",
            Err(refused(m.plus_number(-0.1))),
        ),
        (
            r#"q("1 1") - mean(gains.fraction)"#,
            Err(nothing_else.clone()),
        ),
        ("1 - mean(gains.fraction)", Err(nothing_else.clone())),
        ("-sigma(gains.gain)", ok(s.scaled(-1.0))),
        ("+sigma(gains.gain)", Err(nothing_else.clone())),
        (
            r#"abs(mean(gains.fraction) - q("1 1"))"#,
            ok(m.minus(&q(1.0, "1")).and_then(|e| e.absolute())),
        ),
        ("sigma(gains.gain) ** 2", Err(nothing_else.clone())),
        ("sigma(gains.gain) * sigma(gains.gain)", Err(nothing_else)),
        (
            r#"to(sigma(gains.gain), "V/V")"#,
            Err(refused(s.stated("V/V"))),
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
                assert_eq!(found.error, None, "{value}");
                let mut x = found.measurements[0].clone();
                x.test.clear();
                x.condition = MessageField::none();
                let made = recorded_at_most("x", Given::Statistic(estimate.0), q(100.0, &unit));
                assert_eq!(x, made, "{value}");
                assert_eq!(found.measurements[1].label, "after", "{value}");
            }
            Err(words) => {
                let error = found.error.expect("an error");
                assert_eq!(found.measurements, Vec::new(), "{value}");
                assert!(error.starts_with("test.spec:"), "{value}: {error}");
                assert!(error.ends_with(&words), "{value}: {error}, not {words}");
            }
        }
    }
}

#[test]
fn an_estimate_over_a_number_of_zero_raises_as_python_does() {
    // At the nominal condition, whose supply scale is 1, after a
    // measurement: Python's `1 / divisor` raises ZeroDivisionError, which
    // fails the test there, where an infinite estimate would pass.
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
    assert_eq!(labels, ["before"]);
    let error = found.error.expect("an error");
    assert!(error.ends_with(": float division by zero"), "{error}");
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
    assert_eq!(found.error, None);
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
    let error = found.error.expect("an error");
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
        assert_eq!(found.error, None, "{field}");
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
    let error = found.error.expect("an error");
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
    let error = found.error.expect("an error");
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
        assert_eq!(found.error, None, "{argument}");
        let mut spread = found.measurements[0].clone();
        spread.test.clear();
        spread.condition = MessageField::none();
        let estimate = sigma(&samples, None)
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
            "level in stated linear field",
            packed(
                "check/0/gain/0",
                RESULT,
                vec![("gain", quantity(&pool, 20.0, "dB"))],
            ),
            "check/0/gain/0: gain (probe): gain is in \"dB\", a level, where its field states \
             \"V/V\": return it in \"V/V\", and let the spec state its limit in \"dB\"",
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
fn a_difference_of_levels_held_to_a_non_db_limit_is_refused_at_run() {
    let pool = pool();
    let responses = protocol::Responses {
        responses: vec![protocol::Response {
            id: "diff/0/gain/0".to_string(),
            outcome: Some(protocol::response::Outcome::Result(Box::new(
                protocol::Packed {
                    type_name: RESULT.to_string(),
                    payload: message(
                        &pool,
                        RESULT,
                        vec![
                            ("gain", quantity(&pool, 100.0, "V/V")),
                            (
                                "levels",
                                Field::Map(MapValue::from_entries(vec![
                                    (MapKey::String("a".to_string()), quantity(&pool, 1.0, "V")),
                                    (MapKey::String("b".to_string()), quantity(&pool, 2.0, "V")),
                                ])),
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
    let run_spec = |spec_src: &str| {
        let parsed = spec_format::read_spec(spec_src).expect("spec");
        report_of(
            &parsed,
            &responses,
            &reported(),
            &Preparation::default(),
            no_stages(),
            Shard::WHOLE,
        )
        .expect("a report")
    };
    let refused_tests = |tests: &str, expected: &str| {
        let found = simple_report(tests, &responses);
        assert!(found.measurements.is_empty(), "{found:?}");
        assert_eq!(found.errors.len(), 1, "{found:?}");
        assert!(
            found.errors[0].message.ends_with(expected),
            "got {:?}, want suffix {:?}",
            found.errors[0].message,
            expected
        );
    };
    // Direct `within(to(a, "dB") - to(b, "dB"), gain.gain, q("100 V/V"), ...)`:
    // refused by the expectation core rather than silently converting 0 dB to 1 V/V.
    refused_tests(
        r#"
            "diff": test(
                measures = [gain := bench().gain],
                expect = [within(to(gain.gain, "dB") - to(gain.gain, "dB"), gain.gain, q("100 V/V"), label = "diff")],
            ),
            "#,
        "diff: a difference of levels, in dB, as a spread of them is, is held to a limit in dB, not in V/V, which would read it as a level",
    );
    // Through a formula, `each`, and `sum`.
    let via_formula = run_spec(
        r#"
drift = q("0.02 dB/K") * (condition().temperature - q("27 degC"))
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "diff": test(
            measures = [gain := bench().gain],
            expect = [at_most(abs(drift), q("10 V/V"), label = "drift")],
        ),
    },
)
"#,
    );
    assert!(via_formula.measurements.is_empty(), "{via_formula:?}");
    assert_eq!(via_formula.errors.len(), 1, "{via_formula:?}");
    assert!(
        via_formula.errors[0].message.ends_with(
            "drift: a difference of levels, in dB, as a spread of them is, is held to a limit in dB, not in V/V, which would read it as a level"
        ),
        "{:?}",
        via_formula.errors
    );
    refused_tests(
        r#"
            "diff": test(
                measures = [gain := bench().gain],
                expect = [at_most(each(to(gain.levels, "dBV") - q("0 dBV")), q("10 V/V"), label = "v_{}")],
            ),
            "#,
        "v_a: a difference of levels, in dB, as a spread of them is, is held to a limit in dB, not in V/V, which would read it as a level",
    );
    refused_tests(
        r#"
            "diff": test(
                measures = [gain := bench().gain],
                expect = [at_most(sum(to(gain.levels, "dBV") - q("0 dBV")), q("10 V/V"), label = "v")],
            ),
            "#,
        "v: a difference of levels, in dB, as a spread of them is, is held to a limit in dB, not in V/V, which would read it as a level",
    );
    // Accepted when held to a limit in `dB`, and a plain gain in `dB` still
    // converts to `V/V`.
    let ok_db = simple_report(
        r#"
            "diff": test(
                measures = [gain := bench().gain],
                expect = [
                    within(to(gain.gain, "dB") - to(gain.gain, "dB"), q("0 dB"), q("1 dB"), label = "diff"),
                    at_least(to(gain.gain, "dB"), q("50 V/V"), label = "gain"),
                ],
            ),
            "#,
        &responses,
    );
    assert!(ok_db.errors.is_empty(), "{:?}", ok_db.errors);
    assert_eq!(ok_db.measurements.len(), 2);
    assert_eq!(
        (
            ok_db.measurements[0].value,
            ok_db.measurements[0].unit.as_str()
        ),
        (0.0, "dB")
    );
    assert_eq!(
        (
            ok_db.measurements[1].value,
            ok_db.measurements[1].unit.as_str()
        ),
        (100.0, "V/V")
    );
    // `min`/`max` over mixed operands carries the winning operand's
    // classification at run time: `max(40 dB, 0 dB - 0 dB)` selects the gain
    // (`100 V/V`), while `min(40 dB, 0 dB - 0 dB)` selects the difference and
    // is refused against `10 V/V` (but accepted against `1 dB`).
    let max_wins_gain = simple_report(
        r#"
            "diff": test(
                expect = [
                    at_least(max(q("40 dB"), q("0 dB") - q("0 dB")), q("10 V/V"), label = "gain"),
                    at_most(min(q("40 dB"), q("0 dB") - q("0 dB")), q("1 dB"), label = "delta"),
                ],
            ),
            "#,
        &responses,
    );
    assert!(
        max_wins_gain.errors.is_empty(),
        "{:?}",
        max_wins_gain.errors
    );
    assert_eq!(max_wins_gain.measurements.len(), 2);
    assert_eq!(
        (
            max_wins_gain.measurements[0].value,
            max_wins_gain.measurements[0].unit.as_str()
        ),
        (100.0, "V/V")
    );
    assert_eq!(
        (
            max_wins_gain.measurements[1].value,
            max_wins_gain.measurements[1].unit.as_str()
        ),
        (0.0, "dB")
    );
    refused_tests(
        r#"
            "diff": test(
                expect = [at_least(min(q("40 dB"), q("0 dB") - q("0 dB")), q("10 V/V"), label = "gain")],
            ),
            "#,
        "gain: a difference of levels, in dB, as a spread of them is, is held to a limit in dB, not in V/V, which would read it as a level",
    );
    // Same selection carried through a formula.
    let via_formula_max = run_spec(
        r#"
picked = max(q("40 dB"), q("0 dB") - q("0 dB"))
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "diff": test(expect = [at_least(picked, q("10 V/V"), label = "gain")]),
    },
)
"#,
    );
    assert!(
        via_formula_max.errors.is_empty(),
        "{:?}",
        via_formula_max.errors
    );
    assert_eq!(via_formula_max.measurements[0].value, 100.0);
    let via_formula_min = run_spec(
        r#"
picked = min(q("40 dB"), q("0 dB") - q("0 dB"))
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "diff": test(expect = [at_least(picked, q("10 V/V"), label = "gain")]),
    },
)
"#,
    );
    assert!(via_formula_min.measurements.is_empty());
    assert_eq!(via_formula_min.errors.len(), 1);
    assert!(
        via_formula_min.errors[0].message.ends_with(
            "gain: a difference of levels, in dB, as a spread of them is, is held to a limit in dB, not in V/V, which would read it as a level"
        ),
        "{:?}",
        via_formula_min.errors
    );
}

/// States the PR's central promise directly: for every spec and set of file /
/// sweep units, the plan-time check (`spec_format::check` + `plan::plan`) and
/// the run (`report` + `summaries::summarize` on conforming synthetic results)
/// agree — either both accept, or both refuse with the same refusal message
/// for the same label and location (with the plan allowed to append a
/// parenthesised provenance note). Cases that cannot agree by design (keys
/// known only from an extraction, or value-dependent mixed `min`/`max`) are
/// stated explicitly in their own commented categories.
#[test]
fn plan_and_run_agree_on_limit_units() {
    use crate::conditions::{gradients as gradient_cases, resolve};
    use crate::plan::{Check as PlanCheck, plan as plan_spec};
    use crate::scope::Messages;
    use crate::tests::{
        PARAMETERS, REQUIREMENTS, descriptors as test_descriptors, pdk as test_pdk, spec_text,
    };
    use spec_format::{Formulas, Schema, model::measure};

    enum Outcome {
        BothAccept,
        BothRefuse {
            message: &'static str,
            expected_plan_errors: usize,
        },
        /// Explicit by-design category: plan accepts because the refusal
        /// depends on runtime data unavailable at plan time (keys known only
        /// from an extraction, or which branch of a mixed `min`/`max` wins).
        RunOnlyRefuses {
            run_message: &'static str,
            why: &'static str,
        },
        /// Explicit by-design category: both refuse the same rule, while plan
        /// names the label template (`v_{}`) because the result map's keys are
        /// known only from an extraction, and run names the first extracted key.
        PlanTemplateRunKeyed {
            plan_message: &'static str,
            run_message: &'static str,
            why: &'static str,
        },
    }

    struct Case {
        name: &'static str,
        spec_src: String,
        requirements: Vec<(&'static str, f64, &'static str)>,
        threshold_gradient: Option<(f64, &'static str)>,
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
        let mut schema = Schema::new(
            test_descriptors(),
            PARAMETERS,
            REQUIREMENTS,
            "ledare.Condition",
            types.to_vec(),
            &ports,
        )
        .expect("schema");
        if let Some(mosfets) = msgs.mosfet_names() {
            schema = schema.with_mosfets(mosfets);
        }
        let static_diags = spec_format::check(&bench, &parsed, &schema);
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
                spec_text: None,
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

        // Path 2: evaluation + summary on conforming synthetic results (bypassing
        // `plan_spec`'s `check_limits` so the run executes even when plan refuses).
        let spec_formulas = Formulas::of(&parsed.formulas, "test.spec").expect("spec formulas");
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
                        Some(measure::Population::Gradients(_)) => gradient_cases(condition).len(),
                        None => 1,
                    };
                    for sample in 0..count {
                        let id = format!("{}/{index}/{}/{sample}", test.name, found.name);
                        let g = 100.0 + sample as f64;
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
                                                quantity(&pool, 1.0 + 0.01 * sample as f64, "1"),
                                            ),
                                            (
                                                "levels",
                                                Field::Map(MapValue::from_entries(vec![
                                                    (
                                                        MapKey::String("a".to_string()),
                                                        quantity(&pool, 1.0, "V"),
                                                    ),
                                                    (
                                                        MapKey::String("b".to_string()),
                                                        quantity(&pool, 2.0, "V"),
                                                    ),
                                                ])),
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
                spec: &parsed,
                spec_file: "test.spec",
                messages: &msgs,
                block: &blk,
                plan: &Preparation::default(),
                extracted: &extracted,
                unsimulated: &[],
                shard: Shard::WHOLE,
                defers_layout: false,
            },
            &no_stages(),
        )
        .expect("report");

        match &case.expect {
            Outcome::BothAccept => {
                assert!(
                    plan_errs.is_empty(),
                    "case {}: expected plan to accept, got {plan_errs:?}",
                    case.name
                );
                assert!(
                    rep.errors.is_empty(),
                    "case {}: expected run to accept, got {:?}",
                    case.name,
                    rep.errors
                );
                assert!(
                    !rep.measurements.is_empty(),
                    "case {}: expected recorded measurements",
                    case.name
                );
            }
            Outcome::BothRefuse {
                message,
                expected_plan_errors,
            } => {
                assert_eq!(
                    plan_errs.len(),
                    *expected_plan_errors,
                    "case {}: unexpected plan error count: {plan_errs:?}",
                    case.name
                );
                assert!(
                    !rep.errors.is_empty(),
                    "case {}: plan refused ({plan_errs:?}) but run accepted!",
                    case.name
                );
                let (plan_line, plan_body) = strip_location(&plan_errs[0]);
                let plan_core = strip_provenance(plan_body);
                let (run_line, run_body) = strip_location(&rep.errors[0].message);
                assert_eq!(
                    plan_core, *message,
                    "case {}: plan message mismatch (full: {:?})",
                    case.name, plan_errs[0]
                );
                assert_eq!(
                    run_body, *message,
                    "case {}: run message mismatch (full: {:?})",
                    case.name, rep.errors[0].message
                );
                if let (Some(pl), Some(rl)) = (plan_line, run_line) {
                    assert_eq!(
                        pl, rl,
                        "case {}: plan line {pl} != run line {rl}",
                        case.name
                    );
                }
            }
            Outcome::RunOnlyRefuses { run_message, why } => {
                assert!(
                    plan_errs.is_empty(),
                    "case {} ({why}): expected plan to accept, got {plan_errs:?}",
                    case.name
                );
                assert!(
                    !rep.errors.is_empty(),
                    "case {} ({why}): expected run to refuse",
                    case.name
                );
                let (_, run_body) = strip_location(&rep.errors[0].message);
                assert_eq!(
                    run_body, *run_message,
                    "case {} ({why}): run message mismatch (full: {:?})",
                    case.name, rep.errors[0].message
                );
            }
            Outcome::PlanTemplateRunKeyed {
                plan_message,
                run_message,
                why,
            } => {
                assert_eq!(
                    plan_errs.len(),
                    1,
                    "case {} ({why}): expected 1 plan error, got {plan_errs:?}",
                    case.name
                );
                assert!(
                    !rep.errors.is_empty(),
                    "case {} ({why}): expected run to refuse",
                    case.name
                );
                let (plan_line, plan_body) = strip_location(&plan_errs[0]);
                let plan_core = strip_provenance(plan_body);
                let (run_line, run_body) = strip_location(&rep.errors[0].message);
                assert_eq!(
                    plan_core, *plan_message,
                    "case {} ({why}): plan message mismatch (full: {:?})",
                    case.name, plan_errs[0]
                );
                assert_eq!(
                    run_body, *run_message,
                    "case {} ({why}): run message mismatch (full: {:?})",
                    case.name, rep.errors[0].message
                );
                if let (Some(pl), Some(rl)) = (plan_line, run_line) {
                    assert_eq!(
                        pl, rl,
                        "case {} ({why}): plan line {pl} != run line {rl}",
                        case.name
                    );
                }
            }
        }
    };

    let cases = vec![
        // --- Finding 1: tables & keyed dicts reading files in mixed kinds ---
        Case {
            name: "table_mixed_file_db_and_linear_held_to_vv_limit",
            spec_src: r#"
target = {0: r().min_dc_gain, 1: q("10 V/V")}[condition()["mode"]]
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            conditions = sweep("mode", q("0 1"), q("1 1")),
            expect = [at_least(target, q("1 V/V"), label = "g")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            expect: Outcome::BothAccept,
        },
        Case {
            name: "table_mixed_file_db_and_linear_as_limit_refused",
            spec_src: r#"
target = {0: r().min_dc_gain, 1: q("10 V/V")}[condition()["mode"]]
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            conditions = sweep("mode", q("0 1"), q("1 1")),
            measures = [m := bench().gain],
            expect = [at_least(m.gain, target, label = "g")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "test_t/g is recorded in dB and in V/V: a label's measurements are in one unit at every condition, its limit's",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "keyed_dict_mixed_file_db_and_linear_per_key_accepted",
            spec_src: r#"
bounds = {"a": r().min_dc_gain, "b": q("10 V/V")}
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            measures = [m := bench().gain],
            expect = [at_least(each(q("100 V/V") * to((m.levels / m.levels) / q("1 V/V"), "1")), each(bounds * to((m.levels / m.levels) / q("1 V/V"), "1")), label = "g_{}")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            expect: Outcome::BothAccept,
        },
        Case {
            name: "keyed_dict_mixed_file_db_and_linear_within_refuses_linear_key",
            spec_src: r#"
bounds = {"a": r().min_dc_gain, "b": q("10 V/V")}
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "t": test(
            measures = [m := bench().gain],
            expect = [within(each(q("100 V/V") * to((m.levels / m.levels) / q("1 V/V"), "1")), each(bounds * to((m.levels / m.levels) / q("1 V/V"), "1")), q("1 dB"), label = "g_{}")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "g_b: a tolerance about a target in V/V is in V/V, the unit of its differences, not in dB",
                expected_plan_errors: 1,
            },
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
            expect = [at_least(each(m.levels), each(bounds + (m.levels - m.levels)), label = "v_{}")],
        ),
    },
)
"#
            .to_string(),
            requirements: vec![("low", 100.0, "mV"), ("high", 1.0, "V")],
            threshold_gradient: None,
            expect: Outcome::BothAccept,
        },
        // --- Finding 2: min/max over mixed operands and differences of levels ---
        Case {
            name: "max_mixed_selects_gain_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [at_least(max(q("40 dB"), q("0 dB") - q("0 dB")), q("10 V/V"), label = "gain")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothAccept,
        },
        Case {
            name: "min_mixed_held_in_db_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [at_most(min(q("40 dB"), q("0 dB") - q("0 dB")), q("1 dB"), label = "gain")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothAccept,
        },
        Case {
            name: "min_mixed_selects_difference_run_only_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [at_least(min(q("40 dB"), q("0 dB") - q("0 dB")), q("10 V/V"), label = "gain")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::RunOnlyRefuses {
                run_message: "gain: a difference of levels, in dB, as a spread of them is, is held to a limit in dB, not in V/V, which would read it as a level",
                why: "mixed min/max is not provably a difference before evaluating values; the run carries the winning operand's classification",
            },
        },
        Case {
            name: "max_all_differences_refused_both",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [at_most(max(q("10 dBV") - q("5 dBV"), q("20 dBV") - q("10 dBV")), q("10 V/V"), label = "diff")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "diff: a difference of levels, in dB, as a spread of them is, is held to a limit in dB, not in V/V, which would read it as a level",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "max_all_differences_held_in_db_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [at_most(max(q("10 dBV") - q("5 dBV"), q("20 dBV") - q("10 dBV")), q("20 dB"), label = "diff")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothAccept,
        },
        Case {
            name: "difference_of_levels_within_vv_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(to(m.gain, "dB") - to(m.gain, "dB"), m.gain, q("100 V/V"), label = "diff")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "diff: a difference of levels, in dB, as a spread of them is, is held to a limit in dB, not in V/V, which would read it as a level",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "difference_of_levels_file_vv_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [at_most(to(m.gain, "dB") - to(m.gain, "dB"), r().min_dc_gain, label = "diff")],
        ),
        "#,
            ),
            requirements: vec![("min_dc_gain", 100.0, "V/V")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "diff: a difference of levels, in dB, as a spread of them is, is held to a limit in dB, not in V/V, which would read it as a level",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "difference_of_levels_file_db_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [at_most(to(m.gain, "dB") - to(m.gain, "dB"), r().min_dc_gain, label = "diff")],
        ),
        "#,
            ),
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            expect: Outcome::BothAccept,
        },
        // --- Finding 3: expanded labels for authored dicts & known coupling keys ---
        Case {
            name: "each_authored_dict_label_collision_refused",
            spec_src: spec_text(
                r#"
        "review": test(
            expect = [
                at_least(each({"a": q("1 V")}), q("1 V"), label = "voltage_{}"),
                at_least(q("1 V"), q("1000 mV"), label = "voltage_a"),
            ],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "test_review/voltage_a is recorded in V and in mV: a label's measurements are in one unit at every condition, its limit's",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "each_authored_dict_tolerance_names_expanded_label",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(each({"a": q("1 V")}), r().target, q("10 mV"), label = "gain_{}")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "gain_a: a tolerance about a target in V is in V, the unit of its differences, not in mV",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "each_authored_dict_reverse_written_order_names_first_written_key",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(each({"b": q("1 V"), "a": q("1 V")}), r().target, q("10 mV"), label = "gain_{}")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "gain_b: a tolerance about a target in V is in V, the unit of its differences, not in mV",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "each_coupling_known_keys_collision_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [
                at_most(each(layout().coupling["ibias"]), q("1e-12 F"), label = "cap_{}"),
                at_most(q("1 fF"), q("10 fF"), label = "cap_a"),
            ],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "test_t/cap_a is recorded in F and in fF: a label's measurements are in one unit at every condition, its limit's",
                expected_plan_errors: 1,
            },
        },
        // --- Finding 4: single diagnostic when a swept limit is refused ---
        Case {
            name: "multi_unit_sweep_within_single_refusal_no_spurious_second",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("iin", q("5 uA"), q("1 mA")),
            expect = [within(q("5 uA"), condition()["iin"], q("1 uA"), label = "current")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "current: a tolerance about a target in mA is in mA, the unit of its differences, not in uA",
                expected_plan_errors: 1,
            },
        },
        // --- Finding 5: statistic of samples without normative unit & recommended fix ---
        Case {
            name: "sigma_of_db_samples_refused_with_spec_valid_guidance",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most(sigma(to(gains.gain, "dB")), q("1 dB"), label = "s")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "sigma: samples in dB establish no normative unit; state them in their linear unit, sigma(to(..., \"V/V\")) or sigma(to(..., \"W/W\"))",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "mean_of_db_samples_refused_with_spec_valid_guidance",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_least(mean(to(gains.gain, "dB")), q("40 dB"), label = "m")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "mean: samples in dB establish no normative unit; state them in their linear unit, mean(to(..., \"V/V\")) or mean(to(..., \"W/W\"))",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "threshold_sensitivity_of_db_samples_refused_with_spec_valid_guidance",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [cases := gradients(bench().gain)],
            expect = [at_most(threshold_sensitivity(to(cases.gain, "dB")), q("1 dB/(V/m)"), label = "ts")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "threshold_sensitivity: samples in dB establish no normative unit; state them in their linear unit, threshold_sensitivity(to(..., \"V/V\")) or threshold_sensitivity(to(..., \"W/W\"))",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "current_factor_sensitivity_of_db_samples_refused_with_spec_valid_guidance",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [cases := gradients(bench().gain)],
            expect = [at_most(current_factor_sensitivity(to(cases.gain, "dB")), q("1 dB/(%/mm)"), label = "cs")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "current_factor_sensitivity: samples in dB establish no normative unit; state them in their linear unit, current_factor_sensitivity(to(..., \"V/V\")) or current_factor_sensitivity(to(..., \"W/W\"))",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "sigma_file_db_refused_with_spec_valid_guidance",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most(sigma(r().min_dc_gain * gains.fraction), q("10 dB"), label = "s")],
        ),
        "#,
            ),
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "sigma: samples in dB establish no normative unit; state them in their linear unit, sigma(to(..., \"V/V\")) or sigma(to(..., \"W/W\"))",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "sigma_recommended_linear_vv_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most(sigma(to(r().min_dc_gain * gains.fraction, "V/V")), q("100 V/V"), label = "s")],
        ),
        "#,
            ),
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            expect: Outcome::BothAccept,
        },
        // --- Multi-unit sweeps with at_least, between, within, within_relative ---
        Case {
            name: "sweep_within_tolerance_mismatch",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("iin", q("5 uA")),
            expect = [within(p().bias_current, condition()["iin"], q("1 mA"), label = "i")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "i: a tolerance about a target in uA is in uA, the unit of its differences, not in mA",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "multi_unit_sweep_at_least_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("iin", q("5 uA"), q("1 mA")),
            expect = [at_least(p().bias_current, condition()["iin"], label = "i")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "test_t/i is recorded in uA and in mA: a label's measurements are in one unit at every condition, its limit's",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "multi_unit_sweep_between_refused_single_diagnostic",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("iin", q("5 uA"), q("1 mA")),
            expect = [between(p().bias_current, condition()["iin"], q("10 uA"), label = "i")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "i: a range's bounds are in one unit, not in mA and uA",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "multi_unit_sweep_within_relative_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = sweep("iin", q("5 uA"), q("1 mA")),
            expect = [within_relative(p().bias_current, condition()["iin"], 0.5, label = "i")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "test_t/i is recorded in uA and in mA: a label's measurements are in one unit at every condition, its limit's",
                expected_plan_errors: 1,
            },
        },
        // --- File-backed requirements, nested to(...), reference levels, process(), at=pvt, sums of products ---
        Case {
            name: "within_relative_file_db_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within_relative(m.gain, r().min_dc_gain, 0.1, label = "g")],
        ),
        "#,
            ),
            requirements: vec![("min_dc_gain", 45.0, "dB")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "g: a tolerance relative to a target in dB means nothing, as 0 dB is no zero of the quantity: state it in dB, within(target, tolerance)",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "between_file_mv_and_v_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [between(m.levels["a"], r().low, r().high, label = "v")],
        ),
        "#,
            ),
            requirements: vec![("low", 100.0, "mV"), ("high", 2.0, "V")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "v: a range's bounds are in one unit, not in mV and V",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "within_file_v_and_mv_tol_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(m.levels["a"], r().target, q("10 mV"), label = "v")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "v: a tolerance about a target in V is in V, the unit of its differences, not in mV",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "within_dbm_target_mw_tolerance_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(q("0 dBm"), q("0 dBm"), q("1 mW"), label = "p")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "p: a tolerance about a target in dBm is in dB, the unit of its differences, not in mW",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "within_dbv_reference_level_tolerance_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(q("1 dBV"), q("2 dBV"), q("1 dBV"), label = "lvl")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "lvl: a tolerance about a target in dBV is in dB, the unit of its differences, not in dBV",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "nested_to_within_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(m.gain, to(r().min_dc_gain, "dB") + q("0 dB"), q("10 V/V"), label = "g")],
        ),
        "#,
            ),
            requirements: vec![("min_dc_gain", 40.0, "dB")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "g: a tolerance about a target in dB is in dB, the unit of its differences, not in V/V",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "at_pvt_limit_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().nominal_gain],
            expect = [within(m.levels["a"], r().target, q("10 mV"), label = "v")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "v: a tolerance about a target in V is in V, the unit of its differences, not in mV",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "sum_of_products_multi_unit_sweep_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            conditions = corners("tt") * sweep("iin", q("5 uA")) + corners("ss") * sweep("iin", q("1 mA")),
            expect = [at_least(p().bias_current, condition()["iin"], label = "i")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "test_t/i is recorded in uA and in mA: a label's measurements are in one unit at every condition, its limit's",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "every_over_result_map_refused_and_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(every(m.levels), r().target, q("10 mV"), label = "v")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            expect: Outcome::BothRefuse {
                message: "v: a tolerance about a target in V is in V, the unit of its differences, not in mV",
                expected_plan_errors: 1,
            },
        },
        Case {
            name: "every_over_result_map_accepted",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(every(m.levels), r().target, q("2000 mV"), label = "v")],
        ),
        "#,
            ),
            requirements: vec![("target", 1000.0, "mV")],
            threshold_gradient: None,
            expect: Outcome::BothAccept,
        },
        Case {
            name: "process_gradient_refused",
            spec_src: spec_text(
                r#"
        "t": test(
            expect = [within(process().threshold_gradient, process().threshold_gradient, q("1 V/m"), label = "g")],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: Some((1.0, "mV/mm")),
            expect: Outcome::BothRefuse {
                message: "g: a tolerance about a target in mV/mm is in mV/mm, the unit of its differences, not in V/m",
                expected_plan_errors: 1,
            },
        },
        // --- Explicit by-design category: keys known only from an extraction ---
        Case {
            name: "extraction_only_map_keys_collision_held_at_run",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [
                at_least(each(m.levels), q("0 V"), label = "voltage_{}"),
                at_least(q("1 V"), q("1000 mV"), label = "voltage_a"),
            ],
        ),
        "#,
            ),
            requirements: vec![],
            threshold_gradient: None,
            expect: Outcome::RunOnlyRefuses {
                run_message: "test_t/voltage_a is recorded in V and in mV: a label's measurements are in one unit at every condition, its limit's",
                why: "m.levels is an unkeyed result map whose keys are known only from an extraction",
            },
        },
        Case {
            name: "extraction_only_map_keys_tolerance_names_template_at_plan_and_key_at_run",
            spec_src: spec_text(
                r#"
        "t": test(
            measures = [m := bench().gain],
            expect = [within(each(m.levels), r().target, q("10 mV"), label = "v_{}")],
        ),
        "#,
            ),
            requirements: vec![("target", 1.0, "V")],
            threshold_gradient: None,
            expect: Outcome::PlanTemplateRunKeyed {
                plan_message: "v_{}: a tolerance about a target in V is in V, the unit of its differences, not in mV",
                run_message: "v_a: a tolerance about a target in V is in V, the unit of its differences, not in mV",
                why: "m.levels is an unkeyed result map whose keys are known only from an extraction",
            },
        },
    ];

    for case in &cases {
        run_case(case);
    }
}
