// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A line held at groups of its test's conditions, whose statistic reads a
//! reduction of each sample over its group, draws each group's samples,
//! those that the run computed that group's estimate from, from a report
//! that the runner recorded (`Evaluation::group`): each sample's drift over
//! the group's temperatures, value by value, whose statistic is the group's
//! recorded estimate, in the unit of the line's row, its marks the group's
//! own figures on the samples' axis; of a group that the run failed, the
//! error that it recorded, and nothing drawn, a later key of `each({...})`
//! too; of a group that the run measured and the view can't read again, a
//! note. And a geometric sigma stays a factor where its samples change
//! prefix, at a condition as at a group.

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

/// A test of one group, tt over two temperatures, as the mirror bank's
/// drift is, whose `each({...})` holds three keys' drifts: outa's, which
/// records; flat's, whose samples don't spread, so that its record raises
/// and the run stops; and outb's, after it, which the run never records.
const ONE_GROUP: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "drift": test(
            conditions = corners("tt") * temperatures(-40, 125),
            measures = [gains := monte_carlo(bench().gain, samples = 4)],
            derived = [
                outa_drift := peak_to_peak(gains.outputs["outa"].low, over = "temperature", per = "corner"),
                flat_drift := peak_to_peak(gains.outputs["flat"].low, over = "temperature", per = "corner"),
                outb_drift := peak_to_peak(gains.outputs["outb"].low, over = "temperature", per = "corner"),
            ],
            expect = [
                at_most(
                    each({"outa": 3 * sigma(outa_drift), "flat": 3 * sigma(flat_drift), "outb": 3 * sigma(outb_drift)}),
                    q("10 V"),
                    label = "low_drift_3sigma_{}",
                ),
            ],
        ),
    },
)
"#;

/// The same test's keys held at each of its conditions: `high`'s spread, which
/// records, `flat`'s, whose samples at each condition are one value so its
/// record raises at every condition, and `after`'s, which follows `flat` inside
/// `each(...)` and therefore isn't recorded.
const AT_CONDITIONS: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "drift": test(
            conditions = corners("tt") * temperatures(-40, 125),
            measures = [gains := monte_carlo(bench().gain, samples = 4)],
            expect = [
                at_most(
                    each({
                        "high": 3 * sigma(gains.high),
                        "flat": 3 * sigma(gains.outputs["flat"].low),
                        "after": 3 * sigma(gains.outputs["outb"].low),
                    }),
                    q("10 V"),
                    label = "spread_{}",
                ),
            ],
        ),
    },
)
"#;

/// A test of two corners at two temperatures, each group a corner, whose
/// lines read each sample's drift over temperature: the 3 sigma of the
/// gain's, of each output's low, `each({...})`, as the mirror bank's
/// drifts are, outa's geometric sigma held in `%` and its geometric mean;
/// and, at each condition, the geometric mean of each sample's high.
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
                at_most(geometric_sigma(outa_drift), q("150 %"), label = "outa_drift_factor"),
                at_most(geometric_mean(outa_drift), q("1 V"), label = "outa_drift_typical"),
                at_least(geometric_mean(gains.high), q("1 mV"), label = "high_typical"),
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

/// The cold figures of each corner's first sample: gain, outa's low and
/// outb's low.
const COLD: [(f64, f64, f64); 2] = [(2.0, 0.10, 0.30), (1.9, 0.12, 0.33)];

/// What the pool's results hold.
#[derive(Clone, Copy)]
struct Pool {
    /// The lows' drifts' scale: 1, or after layout less.
    scale: f64,
    /// A call that the pool extracted no result of.
    missing: Option<&'static str>,
    /// Of a corner (0 tt, 1 ss), hot or cold, a sample whose outa's low is
    /// no number.
    no_number: Option<(usize, bool, usize)>,
}

/// The figures of sample `sample` at the condition of the corner `corner`
/// (0 tt, 1 ss), hot or cold, of `pool`: gain, high, outa's low and outb's
/// low. Each sample's cold figures differ, as its hot ones do, so that only
/// samples paired by their numbers give their drifts.
fn figures(pool: Pool, corner: usize, hot: bool, sample: usize) -> (f64, f64, f64, f64) {
    let (gain, outa, outb) = COLD[corner];
    let step = f64::from(u32::try_from(sample).expect("a sample"));
    let factor = f64::from(u32::try_from(corner + 1).expect("a corner"));
    let cold = (
        gain + 0.003 * step,
        outa + 0.0007 * step * factor,
        outb - 0.0011 * step * factor,
    );
    let high = 0.2 + 0.1 * step;
    let (gain, outa, outb) = if hot {
        (
            cold.0 + GAIN_DRIFT[corner][sample],
            cold.1 + pool.scale * OUTA_DRIFT[corner][sample],
            cold.2 + pool.scale * OUTB_DRIFT[corner][sample],
        )
    } else {
        cold
    };
    let outa = if pool.no_number == Some((corner, hot, sample)) {
        f64::NAN
    } else {
        outa
    };
    (gain, high, outa, outb)
}

/// Each sample's drift that the run reduces of `pool`'s results: their
/// greatest less their least, of `which`, the figure that a line's
/// statistic reads (0 the gain, 1 outa's low, 2 outb's low), at `corner`.
fn drifts(pool: Pool, corner: usize, which: usize) -> Vec<f64> {
    (0..SAMPLES)
        .map(|sample| {
            let pick = |(gain, _, outa, outb): (f64, f64, f64, f64)| [gain, outa, outb][which];
            let cold = pick(figures(pool, corner, false, sample));
            let hot = pick(figures(pool, corner, true, sample));
            hot.max(cold) - hot.min(cold)
        })
        .collect()
}

/// The check of `SPEC` on `netlist` (`checked_of`).
fn checked(netlist: Netlist, pool: Pool, unread: Option<&str>) -> crate::results::Check {
    checked_of(SPEC, netlist, pool, unread)
}

/// The check of `spec`, of the test `drift`, on `netlist`: its report, as
/// the runner records each case at its conditions (`Evaluation::test`) and
/// each of its groups' (`Evaluation::group`), of the groups that it plans
/// (`report::cases`), of the results of `pool`, its errors and a summary of
/// each label, its worst its largest bound; and the pool's extractions of
/// them, but of `unread`, which the view alone lacks. Each call's outputs
/// are outa's, outb's and flat's, whose low is 0.2 V cold and 0.21 V hot of
/// every sample, so that its drifts don't spread.
fn checked_of(
    spec: &'static str,
    netlist: Netlist,
    pool: Pool,
    unread: Option<&str>,
) -> crate::results::Check {
    let descriptors = descriptors();
    let descriptor_pool = Arc::new(DescriptorPool::new(descriptors.clone()).expect("a pool"));
    let parameters = message(
        &descriptor_pool,
        PARAMETERS,
        vec![("bias_current", quantity(&descriptor_pool, 20.0, "uA"))],
    );
    let requirements = message(
        &descriptor_pool,
        REQUIREMENTS,
        vec![
            ("load", quantity(&descriptor_pool, 1e-12, "F")),
            ("min_gain", quantity(&descriptor_pool, 30.0, "dB")),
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
            text: spec,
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
            if Some(id.as_str()) == pool.missing {
                continue;
            }
            let (gain, high, outa, outb) = figures(pool, corner, hot, sample);
            calls.push((
                id,
                probe_result_with_outputs(
                    gain,
                    high,
                    &[],
                    &[
                        ("outa", outa, 1.0),
                        ("outb", outb, 1.0),
                        ("flat", if hot { 0.21 } else { 0.2 }, 1.0),
                    ],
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
    let vdds: Vec<f64> = resolved
        .iter()
        .map(|condition| condition.vdd(&pdk).expect("vdd"))
        .collect();
    // Its conditions' points, of a test that holds an expectation at groups.
    let points = cases.points.as_ref();
    let grouping = points.map(|points| Grouping {
        conditions: &resolved,
        vdds: &vdds,
        points,
    });
    let mut report = SpecReport {
        netlist: EnumValue::from(netlist),
        module: "amp_0".to_string(),
        ..Default::default()
    };
    for (index, condition) in resolved.iter().enumerate() {
        if !cases.at_conditions {
            break;
        }
        let recorded = evaluation.test(test, index, condition, vdds[index]);
        report.measurements.extend(recorded.measurements);
        for error in recorded.errors {
            report.errors.push(TestError {
                test: "test_drift".to_string(),
                condition: MessageField::some(condition.recorded(vdds[index])),
                message: error.message,
                label: error.label,
                expectation: error
                    .expectation
                    .map(|at| i32::try_from(at).expect("an index")),
                ..Default::default()
            });
        }
    }
    for case in &cases.grouped {
        let (Some(points), Some(grouping)) = (points, grouping.as_ref()) else {
            panic!("a test that holds an expectation at groups has its points");
        };
        for members in &case.groups {
            let recorded = evaluation.group(
                test,
                case.index,
                case.expectation,
                &case.kept,
                members,
                grouping,
            );
            report.measurements.extend(recorded.measurements);
            for error in recorded.errors {
                report.errors.push(TestError {
                    test: "test_drift".to_string(),
                    condition: MessageField::some(spec_runner::evaluation::group_condition(
                        &resolved[members[0]],
                        vdds[members[0]],
                        &points.axes,
                        &case.kept,
                    )),
                    message: error.message,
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
    let shown = extracted(
        calls
            .iter()
            .filter(|(id, _)| Some(id.as_str()) != unread)
            .map(|(id, o)| (id.as_str(), o.clone()))
            .collect(),
    );
    crate::results::Check {
        reports: vec![report],
        extracted: shown,
        pool: None,
        figures: Vec::new(),
        block_under_test: None,
    }
}

/// The pool's results of a check before layout.
const BEFORE: Pool = Pool {
    scale: 1.0,
    missing: None,
    no_number: None,
};

/// The view of `SPEC` (`viewed_of`).
fn viewed(
    before: crate::results::Check,
    after: Option<crate::results::Check>,
) -> (proto::Results, Option<proto::Results>, String) {
    viewed_of(SPEC, before, after)
}

/// The view of `spec` of `before`, and of `after` where given.
fn made_view(
    spec: &'static str,
    before: crate::results::Check,
    after: Option<crate::results::Check>,
) -> proto::BenchView {
    made_of_bench(BENCH, spec, Some(before), after, Vec::new(), false, false)
        .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")))
}

/// The view of `spec` of `before`, and of `after` where given, its results
/// before layout and after it, and the page's data.
fn viewed_of(
    spec: &'static str,
    before: crate::results::Check,
    after: Option<crate::results::Check>,
) -> (proto::Results, Option<proto::Results>, String) {
    let view = made_view(spec, before, after);
    let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
    let results = view
        .schematic
        .as_option()
        .expect("the check's results")
        .clone();
    let extracted = view.extracted.as_option().cloned();
    (results, extracted, page)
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

/// `report`'s error of the expectation labelled `label` at the group of
/// `conditions`.
fn recorded_error<'r>(report: &'r SpecReport, label: &str, conditions: &[i32]) -> &'r str {
    &report
        .errors
        .iter()
        .find(|e| e.label == label && e.group_conditions == conditions)
        .unwrap_or_else(|| panic!("{label}: no error at {conditions:?}"))
        .message
}

/// The text of the page's data of the samples `key` (`drift/<row>@<place>`)
/// of the check `check` (`s` before layout, `x` after it), found in that
/// check's samples alone, from its key to the brace that closes it.
fn page_entry<'p>(page: &'p str, check: &str, key: &str) -> &'p str {
    let checks = page.find("\"results\":{").expect("the page's results");
    let from = checks
        + page[checks..]
            .find(&format!("\"{check}\":{{\"lines\":["))
            .unwrap_or_else(|| panic!("no check {check} in the page's data"));
    // The check's object ends at its errors, which follow its samples.
    let to = from
        + page[from..]
            .find("},\"err\":[")
            .unwrap_or_else(|| panic!("the check {check}'s data doesn't close"));
    let quoted = format!("\"{key}\":{{");
    let start = from
        + page[from..to]
            .find(&quoted)
            .unwrap_or_else(|| panic!("{key}: no samples in the page's data of {check}"));
    let end = page[start..].find('}').expect("its data closes");
    &page[start..=start + end]
}

/// The figures of the page's data's array `field` of `entry`, `null` none.
fn page_numbers(entry: &str, field: &str) -> Option<Vec<Option<f64>>> {
    let from = entry.find(&format!("\"{field}\":["))? + field.len() + 4;
    let to = entry[from..].find(']').expect("the array closes");
    Some(
        entry[from..from + to]
            .split(',')
            .filter(|n| !n.is_empty())
            .map(|n| (n != "null").then(|| n.parse().expect("a number")))
            .collect(),
    )
}

/// The number or the string of the page's data's field `field` of `entry`.
fn page_field<'e>(entry: &'e str, field: &str) -> Option<&'e str> {
    let from = entry.find(&format!("\"{field}\":"))? + field.len() + 3;
    let rest = &entry[from..];
    if let Some(quoted) = rest.strip_prefix('"') {
        return Some(&quoted[..quoted.find('"')?]);
    }
    let to = rest.find([',', '}'])?;
    Some(&rest[..to])
}

/// The figures of `values`, each in `unit`.
fn quantities(values: &[f64], unit: &str) -> Vec<Quantity> {
    values
        .iter()
        .map(|&value| Quantity {
            value: Some(value),
            unit: Some(unit.to_string()),
            ..Default::default()
        })
        .collect()
}

/// The geometric sigma of `values`, a factor, as the core computes it.
fn factor(values: &[f64], unit: &str) -> f64 {
    expectations::statistics::geometric_sigma(&quantities(values, unit))
        .expect("a geometric sigma")
        .0
        .estimate
}

/// The sample standard deviation of the natural logarithms of `values`,
/// exponentiated: the factor that the page draws a geometric statistic's
/// samples by.
fn drawn_factor(values: &[f64]) -> f64 {
    let logs: Vec<f64> = values.iter().map(|v| v.ln()).collect();
    let count = f64::from(u32::try_from(logs.len()).expect("a count"));
    let mean = logs.iter().sum::<f64>() / count;
    let variance = logs.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / (count - 1.0);
    variance.sqrt().exp()
}

/// Whether `a` is `b` to `within` of its size.
fn near(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() <= within * b.abs()
}

#[test]
fn each_groups_samples_are_those_that_the_run_computed_its_estimate_from() {
    let check = checked(Netlist::SCHEMATIC, BEFORE, None);
    let report = check.reports[0].clone();
    let (results, _, page) = viewed(check, None);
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
            let expected = drifts(BEFORE, group as usize, which);
            let measured = recorded(&report, label, &conditions);
            let estimate = quantity::convert(
                measured.sampled.as_option().expect("sampled").estimate,
                &measured.unit,
                unit,
            )
            .expect("the estimate in the samples' unit");
            let from = 3.0
                * expectations::statistics::sigma(&quantities(&expected, unit))
                    .expect("a sigma")
                    .0
                    .estimate;
            assert!(
                near(from, estimate, 1e-12),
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
            let entry = page_entry(&page, "s", &format!("drift/{label}@g{group}"));
            let drawn: Vec<Option<f64>> = in_shown.iter().copied().map(Some).collect();
            assert_eq!(page_numbers(entry, "v"), Some(drawn), "{at}: {entry}");
            assert_eq!(page_field(entry, "ax"), Some("spread"), "{at}: {entry}");
            assert_eq!(page_field(entry, "u"), Some(shown), "{at}: {entry}");
            drawn_of.push(samples.values.clone());
        }
        assert_ne!(
            drawn_of[0], drawn_of[1],
            "{label}: the groups' samples differ"
        );
    }
}

#[test]
fn a_geometric_spread_held_in_percent_draws_its_groups_marks_as_factors() {
    // outa's drift's geometric sigma, a factor, held at most 150 %: each
    // group's marks, its bound, its estimate and its limit, are its own
    // figures as factors, 1.5 of 150 %, beside its samples in V.
    let check = checked(Netlist::SCHEMATIC, BEFORE, None);
    let report = check.reports[0].clone();
    let (results, _, page) = viewed(check, None);
    for (group, conditions) in [(0u32, [0, 1]), (1, [2, 3])] {
        let at = format!("outa_drift_factor@g{group}");
        let samples = group_of(&results, "outa_drift_factor", group);
        let expected = drifts(BEFORE, group as usize, 1);
        assert_eq!(samples.values, expected, "{at}");
        assert_eq!(samples.axis, "geometric_spread", "{at}");
        let measured = recorded(&report, "outa_drift_factor", &conditions);
        let in_one = |value: f64| quantity::convert(value, &measured.unit, "1").expect("a factor");
        let bound = in_one(measured.value);
        let estimate = in_one(measured.sampled.as_option().expect("sampled").estimate);
        assert!(
            near(estimate, factor(&expected, "V"), 1e-12),
            "{at}: the run's estimate {estimate} of these samples"
        );
        let entry = page_entry(&page, "s", &format!("drift/outa_drift_factor@g{group}"));
        assert_eq!(page_field(entry, "u"), Some("V"), "{at}: {entry}");
        assert_eq!(page_field(entry, "g"), Some("1"), "{at}: {entry}");
        let marks = page_numbers(entry, "mk").unwrap_or_else(|| panic!("{at}: no marks: {entry}"));
        let [Some(drawn_bound), Some(drawn_estimate), None, Some(limit)] = marks[..] else {
            panic!("{at}: marks {marks:?}");
        };
        assert!(near(drawn_bound, bound, 1e-5), "{at}: {entry}");
        assert!(near(drawn_estimate, estimate, 1e-5), "{at}: {entry}");
        assert!(near(limit, 1.5, 1e-12), "{at}: {entry}");
        // Its sigma, a factor, as the samples give it.
        let sd: f64 = page_field(entry, "sd")
            .expect("sd")
            .parse()
            .expect("a number");
        assert!(near(sd, drawn_factor(&expected), 1e-12), "{at}: {entry}");
    }
}

#[test]
fn a_spread_at_groups_after_layout_is_drawn_in_its_rows_unit_before_layout() {
    // The lows' drifts in mV before layout and in µV after it: after layout
    // the line's figures are written in mV, the unit of its row before
    // layout, and so are its groups' samples, on which they stand.
    let after = Pool {
        scale: 1e-3,
        ..BEFORE
    };
    let (_, extracted, page) = viewed(
        checked(Netlist::SCHEMATIC, BEFORE, None),
        Some(checked(Netlist::EXTRACTED, after, None)),
    );
    let extracted = extracted.expect("the results after layout");
    for key in ["outa", "outb"] {
        let label = format!("low_drift_3sigma_{key}");
        let line = extracted
            .lines
            .iter()
            .find(|l| l.label == label)
            .expect("the line after layout");
        assert_eq!(line.unit, "uV", "{label}");
        for group in [0u32, 1] {
            let at = format!("{label}@g{group} after layout");
            let expected: Vec<Option<f64>> =
                drifts(after, group as usize, 1 + usize::from(key == "outb"))
                    .into_iter()
                    .map(|v| Some(quantity::convert(v, "V", "mV").expect("converts")))
                    .collect();
            let entry = page_entry(&page, "x", &format!("drift/{label}@g{group}"));
            assert_eq!(page_field(entry, "u"), Some("mV"), "{at}: {entry}");
            let drawn = page_numbers(entry, "v").expect("values");
            assert_eq!(drawn.len(), SAMPLES, "{at}: {entry}");
            for (drawn, expected) in drawn.iter().zip(&expected) {
                assert!(
                    near(drawn.expect("a value"), expected.expect("a value"), 1e-12),
                    "{at}: {entry}"
                );
            }
            // Its figures stand where the line writes them, in mV: no marks
            // of another unit.
            assert_eq!(page_numbers(entry, "mk"), None, "{at}: {entry}");
            let before = page_entry(&page, "s", &format!("drift/{label}@g{group}"));
            assert_eq!(
                page_field(before, "u"),
                Some("mV"),
                "{label}@g{group}: {before}"
            );
        }
    }
}

#[test]
fn a_group_that_the_run_failed_shows_the_error_that_it_recorded_and_draws_nothing() {
    // ss at 125 degC, sample 2, of no result: the run fails each line's
    // group ss, and the view shows what it recorded there; tt draws its own.
    let pool = Pool {
        missing: Some("drift/3/gains/2"),
        ..BEFORE
    };
    let check = checked(Netlist::SCHEMATIC, pool, None);
    let report = check.reports[0].clone();
    let (results, _, page) = viewed(check, None);
    let gain = recorded_error(&report, "gain_drift_3sigma", &[2, 3]);
    assert!(
        gain.contains("drift/3/gains/2: the pool extracted no result of it"),
        "{gain}"
    );
    let ss = group_of(&results, "gain_drift_3sigma", 1);
    assert_eq!(ss.error, gain);
    assert!(ss.values.is_empty(), "{:?}", ss.values);
    let entry = page_entry(&page, "s", "drift/gain_drift_3sigma@g1");
    assert_eq!(page_numbers(entry, "v"), Some(Vec::new()), "{entry}");
    // Each key of each({...}): the error that the run recorded of the
    // expectation at the group.
    let keyed = recorded_error(&report, "low_drift_3sigma_{}", &[2, 3]);
    for label in ["low_drift_3sigma_outa", "low_drift_3sigma_outb"] {
        let ss = group_of(&results, label, 1);
        assert_eq!(ss.error, keyed, "{label}");
        assert!(ss.values.is_empty(), "{label}");
    }
    let tt = group_of(&results, "gain_drift_3sigma", 0);
    assert_eq!(tt.values, drifts(pool, 0, 0));
}

#[test]
fn a_member_of_no_number_fails_its_group_and_a_later_key_shows_the_runs_error_alone() {
    // outa's low of no number at tt, 125 degC, sample 1: the run refuses
    // the member and stops each({...}) at tt at its first key, outa,
    // recording nothing of outb, whose own reading would give its drifts;
    // both keys show the run's error, and draw nothing. The gain's line,
    // which reads no low, draws its own, and ss draws.
    let pool = Pool {
        no_number: Some((0, true, 1)),
        ..BEFORE
    };
    let check = checked(Netlist::SCHEMATIC, pool, None);
    let report = check.reports[0].clone();
    let (results, _, _) = viewed(check, None);
    let keyed = recorded_error(&report, "low_drift_3sigma_{}", &[0, 1]);
    assert!(keyed.contains("is no number of sample 1"), "{keyed}");
    for label in [
        "low_drift_3sigma_outb",
        "low_drift_3sigma_outa",
        "outa_drift_factor",
    ] {
        let tt = group_of(&results, label, 0);
        assert!(tt.values.is_empty(), "{label}: {:?}", tt.values);
        assert_eq!(tt.note, "", "{label}");
        let own = if label.starts_with("low") {
            keyed
        } else {
            recorded_error(&report, label, &[0, 1])
        };
        assert_eq!(tt.error, own, "{label}");
        let ss = group_of(&results, label, 1);
        assert!(
            ss.error.is_empty() && !ss.values.is_empty(),
            "{label}: {ss:?}"
        );
    }
    let gain = group_of(&results, "gain_drift_3sigma", 0);
    assert_eq!(gain.values, drifts(pool, 0, 0));
}

#[test]
fn a_measured_groups_samples_that_the_view_cant_read_again_are_a_note() {
    // The run had every call; the view lacks ss at 125 degC, sample 2: the
    // group measured, so the view's own reading's failure is a note, never
    // shown as the run's error.
    let check = checked(Netlist::SCHEMATIC, BEFORE, Some("drift/3/gains/2"));
    assert!(check.reports[0].errors.is_empty());
    let (results, _, _) = viewed(check, None);
    for label in ["gain_drift_3sigma", "low_drift_3sigma_outb"] {
        let ss = group_of(&results, label, 1);
        assert_eq!(ss.error, "", "{label}");
        assert!(ss.values.is_empty(), "{label}");
        assert!(
            ss.note.starts_with(
                "The view cannot read this group's samples again, so no histogram is shown; its reading said: "
            ) && ss.note.contains("drift/3/gains/2: the pool extracted no result of it"),
            "{label}: {}",
            ss.note
        );
    }
}

#[test]
fn a_change_of_prefix_keeps_a_geometric_sigma_a_factor() {
    // Highs of 0.2 to 0.5 V at each condition, and outa's drifts at each
    // group, each drawn in its line's mV: the values and the geometric mean
    // scale, the geometric sigma, a factor, doesn't.
    let check = checked(Netlist::SCHEMATIC, BEFORE, None);
    let (results, _, page) = viewed(check, None);
    let highs: Vec<f64> = (0..SAMPLES)
        .map(|sample| figures(BEFORE, 0, false, sample).1)
        .collect();
    let at_condition = results
        .samples
        .iter()
        .find(|s| s.label == "high_typical" && s.condition == 0 && s.group.is_none())
        .expect("high_typical's samples");
    let typical = drifts(BEFORE, 0, 1);
    let at_group = group_of(&results, "outa_drift_typical", 0);
    for (samples, values, key) in [
        (at_condition, &highs, "drift/high_typical@0"),
        (at_group, &typical, "drift/outa_drift_typical@g0"),
    ] {
        assert_eq!(samples.unit, "mV", "{key}");
        let in_mv: Vec<f64> = values
            .iter()
            .map(|v| quantity::convert(*v, "V", "mV").expect("converts"))
            .collect();
        assert_eq!(samples.values, in_mv, "{key}");
        assert!(
            near(samples.sigma, drawn_factor(values), 1e-12),
            "{key}: sigma {}, the factor {}",
            samples.sigma,
            drawn_factor(values)
        );
        let entry = page_entry(&page, "s", key);
        let sd: f64 = page_field(entry, "sd")
            .expect("sd")
            .parse()
            .expect("a number");
        assert!(near(sd, drawn_factor(values), 1e-12), "{key}: {entry}");
    }
}

#[test]
fn keys_after_one_whose_record_raised_have_rows_of_the_runs_error() {
    // One group: the run records outa's spread, flat's record raises as its
    // drifts don't spread, and the run stops there, recording nothing of
    // outb. outa keeps its row and its histogram; flat and outb each have a
    // row, which shows the error that the run recorded at the group and
    // draws nothing; and the headline doesn't say that every line passes.
    let check = checked_of(ONE_GROUP, Netlist::SCHEMATIC, BEFORE, None);
    let report = check.reports[0].clone();
    let recorded: Vec<&str> = report
        .measurements
        .iter()
        .map(|m| m.label.as_str())
        .collect();
    assert_eq!(recorded, ["low_drift_3sigma_outa"]);
    let error = recorded_error(&report, "low_drift_3sigma_{}", &[0, 1]);
    let view = made_view(ONE_GROUP, check, None);
    let results = view.schematic.as_option().expect("the check's results");
    let outa = group_of(results, "low_drift_3sigma_outa", 0);
    assert_eq!(
        (outa.error.as_str(), outa.note.as_str()),
        ("", ""),
        "{outa:?}"
    );
    let in_mv: Vec<f64> = drifts(BEFORE, 0, 1)
        .iter()
        .map(|v| quantity::convert(*v, "V", &outa.unit).expect("converts"))
        .collect();
    assert_eq!(outa.values, in_mv);
    for label in ["low_drift_3sigma_flat", "low_drift_3sigma_outb"] {
        let line = results
            .lines
            .iter()
            .find(|l| l.test == "drift" && l.label == label)
            .unwrap_or_else(|| panic!("{label}: no row"));
        let cell = line.groups[0].cell.as_option().expect("a cell");
        assert!(!cell.measured, "{label}");
        assert_eq!(cell.error, error, "{label}");
        assert!(!line.passed, "{label}");
        let samples = group_of(results, label, 0);
        assert_eq!(samples.error, error, "{label}");
        assert!(samples.values.is_empty(), "{label}");
    }
    let words = crate::summary::render(&view);
    assert!(
        words.contains("1 of 3 expectations pass"),
        "{}",
        words
            .lines()
            .find(|l| l.starts_with("Results"))
            .unwrap_or(&words)
    );
}

#[test]
fn a_key_whose_record_raised_at_every_condition_has_a_row_of_the_tests_errors() {
    // At each condition the run records `high`'s spread, `flat`'s record raises
    // and the `each(...)` stops before `after`: `high` stays measured and passes
    // on its own row, while `flat` and `after` each have a row whose cells show
    // the run's error at each condition.
    let check = checked_of(AT_CONDITIONS, Netlist::SCHEMATIC, BEFORE, None);
    let report = check.reports[0].clone();
    assert!(
        report.measurements.iter().all(|m| m.label == "spread_high"),
        "{:?}",
        report.measurements
    );
    let errors: Vec<&str> = report.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(errors.len(), 2, "{errors:?}");
    let view = made_view(AT_CONDITIONS, check, None);
    let results = view.schematic.as_option().expect("the check's results");
    let high = results
        .lines
        .iter()
        .find(|l| l.test == "drift" && l.label == "spread_high")
        .expect("high's row");
    assert!(high.cells.iter().all(|c| c.measured), "{:?}", high.cells);
    assert!(high.passed);
    for label in ["spread_flat", "spread_after"] {
        let line = results
            .lines
            .iter()
            .find(|l| l.test == "drift" && l.label == label)
            .unwrap_or_else(|| panic!("{label}: no row"));
        let shown: Vec<(&str, bool)> = line
            .cells
            .iter()
            .map(|c| (c.error.as_str(), c.measured))
            .collect();
        assert_eq!(shown, [(errors[0], false), (errors[1], false)], "{label}");
        assert!(!line.passed, "{label}");
    }
    let words = crate::summary::render(&view);
    assert!(
        words
            .lines()
            .find(|l| l.starts_with("  drift/spread_high: "))
            .is_some_and(|l| l.ends_with("; pass")),
        "{words}"
    );
    let headline = words
        .lines()
        .find(|l| l.starts_with("Results"))
        .expect("the headline");
    assert!(headline.contains("1 of 3 expectations pass"), "{headline}");
}

#[test]
fn rows_of_one_label_keep_their_own_samples_by_their_ids() {
    // Two rows of one label, as a key that only the run knows may give one
    // beside a literal label: each row's samples name its row as the line
    // does (`assign_rows`), and the page's data keys each by its row's id,
    // with its own values, or its own error.
    let view = made_view(SPEC, checked(Netlist::SCHEMATIC, BEFORE, None), None);
    let mut results = view.schematic.as_option().expect("results").clone();
    // Each line's id as `results` leaves it, before `assign_rows` names it:
    // of the expectations that it is of.
    let at = results
        .lines
        .iter()
        .position(|l| l.label == "gain_drift_3sigma")
        .expect("the line");
    results.lines[at].row = "0".into();
    let mut other = results.lines[at].clone();
    other.row = "9".into();
    results.lines.push(other);
    let mut theirs: Vec<proto::Samples> = Vec::new();
    for samples in results
        .samples
        .iter_mut()
        .filter(|s| s.label == "gain_drift_3sigma")
    {
        samples.row = "0".into();
        let mut copy = samples.clone();
        copy.row = "9".into();
        if copy.group == Some(1) {
            copy.values.clear();
            copy.error = "the other row's error".into();
        } else {
            copy.values = copy.values.iter().map(|v| v * 2.0).collect();
        }
        theirs.push(copy);
    }
    results.samples.extend(theirs);
    crate::results::assign_rows(&view.tests, Some(&mut results), None);
    let rows: Vec<&str> = results
        .lines
        .iter()
        .filter(|l| l.label == "gain_drift_3sigma")
        .map(|l| l.row.as_str())
        .collect();
    assert_eq!(rows, ["#0", "#9"]);
    let mut named: Vec<(&str, Option<u32>)> = results
        .samples
        .iter()
        .filter(|s| s.label == "gain_drift_3sigma")
        .map(|s| (s.row.as_str(), s.group))
        .collect();
    named.sort_unstable();
    assert_eq!(
        named,
        [
            ("#0", Some(0)),
            ("#0", Some(1)),
            ("#9", Some(0)),
            ("#9", Some(1))
        ]
    );
    let mut shared = view.clone();
    shared.schematic = MessageField::some(results);
    let mut data = String::new();
    crate::results_html::json(&shared, &mut data, false);
    let values = |key: &str| -> Vec<f64> {
        page_numbers(page_entry(&data, "s", key), "v")
            .expect("values")
            .into_iter()
            .map(|v| v.expect("a value"))
            .collect()
    };
    let own = |group: usize| drifts(BEFORE, group, 0);
    assert_eq!(values("drift/#0@g0"), own(0));
    assert_eq!(values("drift/#0@g1"), own(1));
    let doubled: Vec<f64> = own(0).iter().map(|v| v * 2.0).collect();
    assert_eq!(values("drift/#9@g0"), doubled);
    let erred = page_entry(&data, "s", "drift/#9@g1");
    assert_eq!(
        page_field(erred, "e"),
        Some("the other row's error"),
        "{erred}"
    );
    assert_eq!(values("drift/#9@g1"), Vec::<f64>::new());
    assert!(
        !data.contains("\"drift/gain_drift_3sigma@"),
        "no entry by the label"
    );
}
