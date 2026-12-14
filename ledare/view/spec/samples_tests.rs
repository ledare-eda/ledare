// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A line held at groups of its test's conditions, whose statistic reads a
//! reduction of each sample over its group, draws each group's samples,
//! those that the run computed that group's estimate from: from a report
//! that the runner recorded (`Evaluation::group`), the page's samples of
//! each group are each sample's drift over the group's temperatures, value
//! by value, whose 3 sigma is the group's recorded estimate; a group whose
//! sample the pool extracted no result of says why in the run's words, and
//! draws none.

use std::sync::Arc;

use buffa::{EnumValue, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::Value as Field;
use measurement_rust_proto::ledare::Measurement;
use quantity_rust_proto::ledare::Quantity;
use spec_fixtures::load::{Block, Text, loaded};
use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport, TestError};
use spec_runner::evaluation::{Evaluation, Grouping};
use spec_runner::figures::{ExpectedResults, Extracted};

use crate::proto;
use crate::testing::{
    BENCH, Netlist, PARAMETERS, REQUIREMENTS, circuit, descriptors, extracted, made_of_bench,
    message, pdk, probe, probe_result_with_outputs, quantity,
};

/// A test of two corners at two temperatures, each group a corner, whose
/// lines are the 3 sigma of each sample's drift over temperature: of its
/// gain alone, and of each output's low, `each({...})`, as the mirror
/// bank's drifts are.
const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "drift": test(
            conditions = corners("tt", "ss") * temperatures(-40, 125),
            measures = [gains := monte_carlo(bench().gain, samples = 4)],
            derived = [
                gain_drift := peak_to_peak(gains.gain, over = "temperature", per = "corner"),
                outa_drift := peak_to_peak(gains.outputs["outa"].low, over = "temperature", per = "corner"),
                outb_drift := peak_to_peak(gains.outputs["outb"].low, over = "temperature", per = "corner"),
            ],
            expect = [
                at_most(3 * sigma(gain_drift), q("10 V/V"), label = "gain_drift_3sigma"),
                at_most(
                    each({"outa": 3 * sigma(outa_drift), "outb": 3 * sigma(outb_drift)}),
                    q("10 V"),
                    label = "low_drift_3sigma_{}",
                ),
            ],
        ),
    },
)
"#;

/// The test's Monte Carlo samples.
const SAMPLES: usize = 4;

/// Each sample's drift over temperature, the hot condition's figure less
/// the cold one's, of its gain, in V/V, and of each output's low, in V, at
/// each corner, tt and ss: different of every sample, and of each corner.
const GAIN_DRIFT: [[f64; SAMPLES]; 2] = [[0.01, 0.03, 0.02, 0.05], [0.07, 0.04, 0.09, 0.06]];
const OUTA_DRIFT: [[f64; SAMPLES]; 2] =
    [[0.002, 0.005, 0.001, 0.004], [0.011, 0.008, 0.013, 0.006]];
const OUTB_DRIFT: [[f64; SAMPLES]; 2] =
    [[0.020, 0.012, 0.017, 0.025], [0.031, 0.044, 0.029, 0.038]];

/// The cold figures of each corner, from which each hot one drifts.
const COLD: [(f64, f64, f64); 2] = [(2.0, 0.10, 0.30), (1.9, 0.12, 0.33)];

/// The figures of each condition's sample `sample`, of the condition's
/// corner `corner` (0 tt, 1 ss), hot or cold: gain, outa's low and outb's
/// low.
fn figures(corner: usize, hot: bool, sample: usize) -> (f64, f64, f64) {
    let (gain, outa, outb) = COLD[corner];
    if !hot {
        return (gain, outa, outb);
    }
    (
        gain + GAIN_DRIFT[corner][sample],
        outa + OUTA_DRIFT[corner][sample],
        outb + OUTB_DRIFT[corner][sample],
    )
}

/// Each sample's drift that the run reduces of the pool's results: their
/// greatest less their least, of `which`, the figure that a line's
/// statistic reads (0 the gain, 1 outa's low, 2 outb's low), at `corner`.
fn drifts(corner: usize, which: usize) -> Vec<f64> {
    (0..SAMPLES)
        .map(|sample| {
            let pick = |(gain, outa, outb): (f64, f64, f64)| [gain, outa, outb][which];
            let cold = pick(figures(corner, false, sample));
            let hot = pick(figures(corner, true, sample));
            hot.max(cold) - hot.min(cold)
        })
        .collect()
}

/// The check of `SPEC`: its report, as the runner records each of its
/// groups' cases (`Evaluation::group`), of the groups that it plans
/// (`report::cases`), its errors and a summary of each label, its worst
/// its largest bound; and the pool's extractions of each condition's
/// samples but `missing`.
fn checked(missing: Option<&str>) -> crate::results::Check {
    let descriptors = descriptors();
    let pool = Arc::new(DescriptorPool::new(descriptors.clone()).expect("a pool"));
    let parameters = message(
        &pool,
        PARAMETERS,
        vec![("bias_current", quantity(&pool, 20.0, "uA"))],
    );
    let requirements = message(
        &pool,
        REQUIREMENTS,
        vec![
            ("load", quantity(&pool, 1e-12, "F")),
            ("min_gain", quantity(&pool, 30.0, "dB")),
            ("high_per_supply", Field::F64(0.9)),
        ],
    );
    let pdk = pdk();
    let package = circuit();
    let block = spec_fixtures::BlockUnderTest {
        pdk: MessageField::some(pdk.clone()),
        dut: MessageField::some(spec_fixtures::compile::Fixture {
            testbench: MessageField::some(package.clone()),
            ..Default::default()
        }),
        parameters,
        requirements,
        schematic: MessageField::some(package),
        ..Default::default()
    };
    let spec = loaded(
        Text {
            path: "test.bench",
            text: BENCH,
        },
        Text {
            path: "test.spec",
            text: SPEC,
        },
        Block {
            block,
            descriptors: descriptors.clone(),
            parameters_type: PARAMETERS.to_string(),
            requirements_type: REQUIREMENTS.to_string(),
            types: vec![probe(&descriptors)],
        },
    )
    .unwrap_or_else(|errors| panic!("the spec loads: {errors:?}"));
    let test = &spec.spec.tests[0];
    let expanded = spec
        .spec_formulas
        .expanded(&test.conditions, &test.added, &spec.spec_file)
        .expect("its conditions");
    let resolved = spec_fixtures::conditions::resolve(&expanded, &pdk).expect("resolved");
    // Each condition's samples, by its corner and its temperature.
    let mut calls: Vec<(String, _)> = Vec::new();
    for (index, condition) in resolved.iter().enumerate() {
        let corner = ["tt", "ss"]
            .iter()
            .position(|c| *c == condition.corner)
            .expect("tt or ss");
        let hot = condition.temperature_c > 0.0;
        for sample in 0..SAMPLES {
            let id = format!("drift/{index}/gains/{sample}");
            if Some(id.as_str()) == missing {
                continue;
            }
            let (gain, outa, outb) = figures(corner, hot, sample);
            calls.push((
                id,
                probe_result_with_outputs(
                    gain,
                    1.0,
                    &[],
                    &[("outa", outa, 1.0), ("outb", outb, 1.0)],
                ),
            ));
        }
    }
    let responses = extracted(
        calls
            .iter()
            .map(|(id, o)| (id.as_str(), o.clone()))
            .collect(),
    );
    let decoded: spec_fixtures::protocol::Responses = buffa::DecodeOptions::new()
        .decode_from_slice(&responses)
        .expect("responses");
    let expected = ExpectedResults::from_loaded(&spec);
    let extractions = Extracted::new(spec.pool.clone(), &expected, &decoded).expect("extractions");
    let evaluation = Evaluation {
        spec_file: &spec.spec_file,
        formulas: &spec.spec_formulas,
        messages: &spec.messages,
        block: &spec.block,
        extracted: &extractions,
        typed: &spec_runner::evaluation::UNTYPED,
    };
    let cases = spec_runner::report::cases(test, &resolved, &expanded, &spec.spec_formulas)
        .expect("its cases");
    assert!(!cases.at_conditions, "every expectation is held at groups");
    let points = cases.points.as_ref().expect("its points");
    let vdds: Vec<f64> = resolved
        .iter()
        .map(|condition| condition.vdd(&pdk).expect("vdd"))
        .collect();
    let grouping = Grouping {
        conditions: &resolved,
        vdds: &vdds,
        points,
    };
    let mut report = SpecReport {
        netlist: EnumValue::from(Netlist::SCHEMATIC),
        module: "amp_0".to_string(),
        ..Default::default()
    };
    for case in &cases.grouped {
        assert_eq!(case.groups, [vec![0, 1], vec![2, 3]], "a group a corner");
        for members in &case.groups {
            let recorded = evaluation.group(
                test,
                case.index,
                case.expectation,
                &case.kept,
                members,
                &grouping,
            );
            report.measurements.extend(recorded.measurements);
            if let Some(message) = recorded.error {
                report.errors.push(TestError {
                    test: "test_drift".to_string(),
                    condition: MessageField::some(spec_runner::evaluation::group_condition(
                        &resolved[members[0]],
                        vdds[members[0]],
                        &points.axes,
                        &case.kept,
                    )),
                    message,
                    label: case.expectation.label.clone(),
                    group_conditions: members
                        .iter()
                        .map(|&m| i32::try_from(m).expect("an index"))
                        .collect(),
                    expectation: Some(i32::try_from(case.index).expect("an index")),
                    ..Default::default()
                });
            }
        }
    }
    let mut labels: Vec<String> = Vec::new();
    for measurement in &report.measurements {
        if !labels.contains(&measurement.label) {
            labels.push(measurement.label.clone());
        }
    }
    for label in labels {
        let of: Vec<&Measurement> = report
            .measurements
            .iter()
            .filter(|m| m.label == label)
            .collect();
        let worst = of
            .iter()
            .max_by(|a, b| a.value.total_cmp(&b.value))
            .expect("a measurement");
        report.expectations.push(ExpectationSummary {
            test: "test_drift".to_string(),
            label,
            passed: of.iter().all(|m| m.passed),
            evaluations: i32::try_from(of.len()).expect("a count"),
            failures: i32::try_from(of.iter().filter(|m| !m.passed).count()).expect("a count"),
            worst: MessageField::some((*worst).clone()),
            ..Default::default()
        });
    }
    crate::results::Check {
        reports: vec![report],
        extracted: responses,
        pool: None,
        figures: Vec::new(),
        block_under_test: None,
    }
}

/// The view's results of `check`, and the page that draws them.
fn viewed(check: crate::results::Check) -> (proto::Results, String) {
    let view = made_of_bench(BENCH, SPEC, Some(check), None, Vec::new(), false, false)
        .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")));
    let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
    let results = view
        .schematic
        .as_option()
        .expect("the check's results")
        .clone();
    (results, page)
}

/// The view's samples of the line `label` at its group `group`.
fn group_of<'r>(results: &'r proto::Results, label: &str, group: u32) -> &'r proto::Samples {
    results
        .samples
        .iter()
        .find(|s| s.test == "drift" && s.label == label && s.group == Some(group))
        .unwrap_or_else(|| panic!("{label}: no samples of group {group}"))
}

/// `report`'s measurement of `label` at the group of `conditions`.
fn recorded<'r>(report: &'r SpecReport, label: &str, conditions: &[i32]) -> &'r Measurement {
    report
        .measurements
        .iter()
        .find(|m| m.label == label && m.group.conditions == conditions)
        .unwrap_or_else(|| panic!("{label}: no measurement at {conditions:?}"))
}

/// The text of the page's data of `label`'s samples at its group `group`,
/// from its key to the brace that closes it.
fn page_entry<'p>(page: &'p str, label: &str, group: u32) -> &'p str {
    let key = format!("\"drift/{label}@g{group}\":{{");
    let start = page
        .find(&key)
        .unwrap_or_else(|| panic!("{label}: no samples of group {group} in the page's data"));
    let end = page[start..].find('}').expect("its data closes");
    &page[start..=start + end]
}

/// The figures of the page's data's array `field` of `entry`.
fn page_numbers(entry: &str, field: &str) -> Vec<f64> {
    let from = entry
        .find(&format!("\"{field}\":["))
        .unwrap_or_else(|| panic!("no {field} in {entry}"))
        + field.len()
        + 4;
    let to = entry[from..].find(']').expect("the array closes");
    entry[from..from + to]
        .split(',')
        .filter(|n| !n.is_empty())
        .map(|n| n.parse().expect("a number"))
        .collect()
}

/// The 3 sigma of `values`, in `unit`, as the core computes it.
fn three_sigma(values: &[f64], unit: &str) -> f64 {
    let samples: Vec<Quantity> = values
        .iter()
        .map(|&value| Quantity {
            value: Some(value),
            unit: Some(unit.to_string()),
            ..Default::default()
        })
        .collect();
    3.0 * expectations::statistics::sigma(&samples)
        .expect("a sigma")
        .0
        .estimate
}

#[test]
fn each_groups_samples_are_those_that_the_run_computed_its_estimate_from() {
    let check = checked(None);
    let report = check.reports[0].clone();
    let (results, page) = viewed(check);
    // Each line's groups, tt and ss, each its own samples: each sample's
    // drift over the group's temperatures, value by value, in the unit that
    // the line is drawn in, whose 3 sigma is the group's recorded estimate.
    for (label, which, unit, shown) in [
        ("gain_drift_3sigma", 0, "V/V", "V/V"),
        ("low_drift_3sigma_outa", 1, "V", "mV"),
        ("low_drift_3sigma_outb", 2, "V", "mV"),
    ] {
        let line = results
            .lines
            .iter()
            .find(|l| l.test == "drift" && l.label == label)
            .unwrap_or_else(|| panic!("{label}: a line"));
        let names: Vec<&str> = line.groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(
            names,
            ["tt, over temperature", "ss, over temperature"],
            "{label}"
        );
        let mut drawn_of = Vec::new();
        for (group, conditions) in [(0u32, [0, 1]), (1, [2, 3])] {
            let at = format!("{label}@g{group}");
            let samples = group_of(&results, label, group);
            assert_eq!(
                (samples.error.as_str(), samples.note.as_str()),
                ("", ""),
                "{at}"
            );
            // What the run computed the group's estimate from: each sample's
            // drift, of the pool's results, whose 3 sigma it recorded.
            let expected = drifts(group as usize, which);
            let measured = recorded(&report, label, &conditions);
            let estimate = quantity::convert(
                measured.sampled.as_option().expect("sampled").estimate,
                &measured.unit,
                unit,
            )
            .expect("the estimate in the samples' unit");
            let from = three_sigma(&expected, unit);
            assert!(
                (from - estimate).abs() <= 1e-12 * estimate.abs(),
                "{at}: the drifts' 3 sigma {from}, the run's estimate {estimate}"
            );
            // The view draws them, value by value, in the line's unit.
            assert_eq!(samples.unit, shown, "{at}");
            let in_shown: Vec<f64> = expected
                .iter()
                .map(|value| quantity::convert(*value, unit, shown).expect("converts"))
                .collect();
            assert_eq!(samples.values, in_shown, "{at}: its samples");
            assert_eq!(samples.axis, "spread", "{at}");
            assert_eq!(samples.condition, 0, "{at}");
            assert_eq!(
                samples.statistic,
                format!(
                    "3 * sigma({})",
                    ["gain_drift", "outa_drift", "outb_drift"][which]
                ),
                "{at}"
            );
            // The page's data draws them, at the group, of its own axis.
            let entry = page_entry(&page, label, group);
            assert_eq!(page_numbers(entry, "v"), in_shown, "{at}: {entry}");
            assert!(entry.contains("\"ax\":\"spread\""), "{at}: {entry}");
            drawn_of.push(samples.values.clone());
        }
        assert_ne!(
            drawn_of[0], drawn_of[1],
            "{label}: the groups' samples differ"
        );
    }
}

#[test]
fn a_groups_sample_that_the_pool_extracted_no_result_of_says_why_in_the_runs_words() {
    // ss at 125 degC, sample 2: the group ss has no samples, and says why as
    // the run recorded its error at the group; tt draws its own.
    let check = checked(Some("drift/3/gains/2"));
    let report = check.reports[0].clone();
    let (results, page) = viewed(check);
    let erred = report
        .errors
        .iter()
        .find(|e| e.label == "gain_drift_3sigma" && e.group_conditions == [2, 3])
        .expect("the run's error at ss");
    assert!(
        erred
            .message
            .contains("drift/3/gains/2: the pool extracted no result of it"),
        "{}",
        erred.message
    );
    let ss = group_of(&results, "gain_drift_3sigma", 1);
    assert_eq!(ss.error, erred.message);
    assert!(ss.values.is_empty(), "{:?}", ss.values);
    let entry = page_entry(&page, "gain_drift_3sigma", 1);
    assert_eq!(page_numbers(entry, "v"), Vec::<f64>::new(), "{entry}");
    // Each key of each({...}) says its own drift's error.
    for label in ["low_drift_3sigma_outa", "low_drift_3sigma_outb"] {
        let ss = group_of(&results, label, 1);
        assert!(ss.values.is_empty(), "{label}");
        assert!(
            ss.error.contains("gives no value of sample 2")
                && ss
                    .error
                    .contains("drift/3/gains/2: the pool extracted no result of it"),
            "{label}: {}",
            ss.error
        );
    }
    let tt = group_of(&results, "gain_drift_3sigma", 0);
    assert_eq!(tt.values, drifts(0, 0));
}
