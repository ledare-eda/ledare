// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The view holds a line's statistic to the one definition of its
//! arithmetic (decisions/specs.md, "A statistic's arithmetic is defined
//! once, ..."): of the runner's arithmetic_tests.rs's statistics, of linear
//! samples, samples in dB and levels, each step that the definition takes
//! of them, through a derived value, written in place and of a derived
//! statistic, the view puts each line's figures where the checker's typing
//! of it says that they stand on its samples' axis, and writes its margin
//! in dB as the ratio that the word that makes its samples says. A view
//! that read the expression's text, as `sample_axis` did, puts
//! `sigma(x) / 2` off the axis, where `0.5 * sigma(x)` stands. And, by
//! literal expectations that no mapping of the view's makes, the page
//! draws each form's figures where it stands, of samples drawn, a member of
//! `each({...})` too, and a value in dB that a word makes of no field alone
//! has its word's margin; and writes each margin in dB as the ratio that
//! the run records of the line's values (decisions/specs.md, "A value in dB
//! carries the ratio that its word says it is of, ..."), of a reduction
//! over the test's conditions and of arithmetic of two values in dB too,
//! which a view that searched the expression's text for the word missed.

use std::collections::BTreeMap;
use std::sync::Arc;

use buffa::{EnumValue, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::Value as Field;
use spec_fixtures::load::{Block, Text, loaded};
use spec_format::estimates::Found;
use spec_format::{Schema, check_derived, read_bench, read_spec};
use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};
use spec_runner::evaluation::Evaluation;
use spec_runner::figures::{ExpectedResults, Extracted};

use super::*;
use crate::testing::{
    BENCH, Netlist, PARAMETERS, REQUIREMENTS, circuit, descriptors, extracted, made_of_bench,
    message, pdk, probe, probe_result, probe_result_with_outputs, quantity,
};

/// The statistics of the tests' Monte Carlo samples, of the tests' type's
/// result: a mean and a spread of a voltage, a spread of gains in V/V, of
/// no dimension, and a mean of figures of no dimension; a geometric mean
/// and spread of linear samples, of samples in dB, an amplitude's and a
/// power's, and of levels; each with the ratio that a value in dB of it is
/// of, as the word that makes its samples says.
const STATISTICS: &[(&str, Option<Decibels>)] = &[
    ("mean(gains.high)", None),
    ("sigma(gains.high)", None),
    ("sigma(gains.gain)", None),
    ("mean(gains.linearity[0])", None),
    ("geometric_mean(gains.high)", None),
    ("geometric_sigma(gains.high)", None),
    (
        "geometric_mean(amplitude_db(gains.gain))",
        Some(Decibels::Amplitude),
    ),
    (
        "geometric_sigma(amplitude_db(gains.gain))",
        Some(Decibels::Amplitude),
    ),
    (
        "geometric_mean(power_db(gains.gain))",
        Some(Decibels::Power),
    ),
    (
        "geometric_sigma(power_db(gains.gain))",
        Some(Decibels::Power),
    ),
    (
        r#"geometric_mean(to(gains.high, "dBV"))"#,
        Some(Decibels::Amplitude),
    ),
    (
        r#"geometric_sigma(to(gains.high, "dBV"))"#,
        Some(Decibels::Amplitude),
    ),
];

/// The steps of a statistic, `{}`: by a number, written and a formula's,
/// either side and dividing; by a quantity of no dimension and of one,
/// multiplying and dividing; its absolute value and negation; converted;
/// shifted by a quantity and a number; and raised, once and in a chain.
const FORMS: &[&str] = &[
    "{}",
    "3 * {}",
    "{} * 3",
    "{} / 2",
    "{} * k",
    "{} / k",
    r#"{} * q("50 %")"#,
    r#"{} / q("2 V/V")"#,
    r#"{} * q("2 A/V")"#,
    r#"{} / q("2 mV")"#,
    "abs({})",
    "-{}",
    r#"to({}, "mV")"#,
    r#"to({}, "%")"#,
    r#"{} - q("5 mV")"#,
    "{} + 0.5",
    "{} ** 3",
    "({} ** 2) ** 3",
];

/// The tests' spec of one Monte Carlo test whose derived values are each
/// statistic, `s<j>`, and each form of it, `d<j>_<f>`, of `forms`, by its
/// statistic's position and its own, and whose expectations are `expect`.
fn spec_of(forms: &[(usize, usize)], expect: &str) -> String {
    let mut derived = Vec::new();
    for (j, (statistic, _)) in STATISTICS.iter().enumerate() {
        derived.push(format!("s{j} := {statistic}"));
    }
    for (j, f) in forms {
        derived.push(format!(
            "d{j}_{f} := {}",
            FORMS[*f].replace("{}", &format!("s{j}"))
        ));
    }
    format!(
        r#"
k = 2

spec(
    dc_states = {{
        "follower": dc_state(bench().follower, typical = True),
    }},
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {{
        "mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            derived = [
                {},
            ],
            expect = [
                at_most(s0, q("1e9 V"), label = "s0"),{expect}
            ],
        ),
    }},
)
"#,
        derived.join(",\n                ")
    )
}

/// The checker's schema of the tests' block and type.
fn schema() -> Schema {
    let descriptors = descriptors();
    Schema::new(
        descriptors.clone(),
        PARAMETERS,
        REQUIREMENTS,
        "ledare.Condition",
        vec![probe(&descriptors)],
        &["inp", "out", "vdd", "vss"].map(String::from),
    )
    .expect("the tests' schema")
}

/// What the checker types each derived value of `spec` as, by its name, of
/// those that it takes; and its diagnostics.
fn typing(spec: &str) -> (BTreeMap<String, Found>, Vec<String>) {
    let bench = read_bench(BENCH).expect("the bench reads");
    let spec = read_spec(spec).expect("the spec reads");
    let (diagnostics, derived) = check_derived(&bench, &spec, &schema());
    let found = derived
        .into_iter()
        .map(|((_, name), found)| (name, found))
        .collect();
    (found, diagnostics.into_iter().map(|d| d.message).collect())
}

/// Each Monte Carlo sample's result: gains of 1.9, 2 and 2.1 V/V, highs of
/// 0.2, 0.4 and 0.6 V and linearities of 1, 1.03 and 0.98.
const SAMPLES: [(f64, f64, f64); 3] = [(1.9, 0.2, 1.0), (2.0, 0.4, 1.03), (2.1, 0.6, 0.98)];

/// Each sample's outputs' lows, in V, of `outa` and of `outb`, which differ
/// from each other and from its high, so that each member of `each({...})`
/// that reads one has samples of its own.
const OUTPUT_LOWS: [(f64, f64); 3] = [(0.11, 0.31), (0.13, 0.37), (0.17, 0.29)];

/// The report of a check of `spec`, the runner's records of each of its
/// tests at its one condition, of `SAMPLES` for the test `mismatch`'s
/// population `gains`, and of one call of the test `response`'s measure
/// `gain`, of a gain of 2 V/V, where the spec has it; and the pool's
/// extractions of them.
fn checked(spec: &'static str) -> crate::results::Check {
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
    let spec_loaded = loaded(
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
    let mut ids: Vec<String> = (0..SAMPLES.len())
        .map(|s| format!("mismatch/0/gains/{s}"))
        .collect();
    let mut outcomes: Vec<_> = SAMPLES
        .iter()
        .zip(OUTPUT_LOWS)
        .map(|((gain, high, linearity), (outa, outb))| {
            probe_result_with_outputs(
                *gain,
                *high,
                &[*linearity],
                &[("outa", outa, 3.0), ("outb", outb, 3.0)],
            )
        })
        .collect();
    if spec_loaded
        .spec
        .tests
        .iter()
        .any(|test| test.name == "response")
    {
        ids.push("response/0/gain/0".to_string());
        outcomes.push(probe_result(2.0, 1.0, &[]));
    }
    let responses = extracted(ids.iter().map(String::as_str).zip(outcomes).collect());
    let decoded: spec_fixtures::protocol::Responses = buffa::DecodeOptions::new()
        .decode_from_slice(&responses)
        .expect("responses");
    let expected = ExpectedResults::from_loaded(&spec_loaded);
    let extractions =
        Extracted::new(spec_loaded.pool.clone(), &expected, &decoded).expect("extractions");
    let evaluation = Evaluation {
        spec_file: &spec_loaded.spec_file,
        formulas: &spec_loaded.spec_formulas,
        messages: &spec_loaded.messages,
        block: &spec_loaded.block,
        extracted: &extractions,
        typed: &spec_runner::evaluation::UNTYPED,
    };
    let mut report = SpecReport {
        netlist: EnumValue::from(Netlist::SCHEMATIC),
        module: "amp_0".to_string(),
        ..Default::default()
    };
    for test in &spec_loaded.spec.tests {
        let expanded = spec_loaded
            .spec_formulas
            .expanded(&test.conditions, &test.added, &spec_loaded.spec_file)
            .expect("its conditions");
        let resolved = spec_fixtures::conditions::resolve(&expanded, &pdk).expect("resolved");
        let [condition] = resolved.as_slice() else {
            panic!("one condition, not {}", resolved.len());
        };
        let recorded = evaluation.test(test, 0, condition, condition.vdd(&pdk).expect("vdd"));
        assert_eq!(recorded.error, None, "{}", test.name);
        report.measurements.extend(recorded.measurements);
    }
    for measurement in &report.measurements {
        report.expectations.push(ExpectationSummary {
            test: measurement.test.clone(),
            label: measurement.label.clone(),
            passed: measurement.passed,
            evaluations: 1,
            failures: i32::from(!measurement.passed),
            worst: MessageField::some(measurement.clone()),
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

/// A line of the test: its label, the statistic and the derived value whose
/// typing it is held to.
struct Line {
    label: String,
    statistic: usize,
    derived: String,
}

/// Every step of each statistic that the definition takes, through a
/// derived value (`a`), written in place (`b`) and of a derived statistic
/// (`c`), and those that it refuses, through the checker's typing: the view
/// puts each line's figures where the definition says that they stand on
/// its samples' axis (`axis_word`), and writes a margin in dB as the ratio
/// of its samples' word, or of its level's unit.
#[test]
fn the_views_axis_and_ratio_are_the_definitions() {
    // Which forms the definition takes, as the checker types them.
    let every: Vec<(usize, usize)> = (0..STATISTICS.len())
        .flat_map(|j| (0..FORMS.len()).map(move |f| (j, f)))
        .collect();
    let (all, _) = typing(&spec_of(&every, ""));
    let taken: Vec<(usize, usize)> = every
        .into_iter()
        .filter(|(j, f)| all.contains_key(&format!("d{j}_{f}")))
        .collect();
    // Of each, three lines held to a limit in its own unit, past any figure,
    // of a value in dB one whose margin as a ratio is finite.
    let mut lines: Vec<Line> = Vec::new();
    let mut expect = String::new();
    for &(j, f) in &taken {
        let derived = format!("d{j}_{f}");
        let unit = &all[&derived].typed.unit;
        let limit = if crate::results::difference_unit(unit) == "dB" {
            "40"
        } else {
            "1e9"
        };
        let form = FORMS[f];
        for (place, value) in [
            ("a", derived.clone()),
            ("b", form.replace("{}", &format!("({})", STATISTICS[j].0))),
            ("c", form.replace("{}", &format!("s{j}"))),
        ] {
            let label = format!("{place}{j}_{f}");
            expect.push_str(&format!(
                "\n                at_most({value}, q(\"{limit} {unit}\"), label = \"{label}\"),"
            ));
            lines.push(Line {
                label,
                statistic: j,
                derived: derived.clone(),
            });
        }
    }
    let spec: &'static str = Box::leak(spec_of(&taken, &expect).into_boxed_str());
    let (typed, diagnostics) = typing(spec);
    assert_eq!(diagnostics, Vec::<String>::new());
    let check = checked(spec);
    let recorded = check.reports[0].measurements.clone();
    let view = made_of_bench(BENCH, spec, Some(check), None, Vec::new(), false, false)
        .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")));
    let results = view.schematic.as_option().expect("the check's results");
    let mut disagree: Vec<String> = Vec::new();
    let mut stands: BTreeMap<&str, usize> = BTreeMap::new();
    let mut ratios = 0;
    for line in &lines {
        let found = &typed[&line.derived];
        let expected = axis_word(found.typed.axis, found.typed.operand.geometric());
        *stands.entry(expected).or_default() += 1;
        let samples = results
            .samples
            .iter()
            .find(|samples| samples.label == line.label && samples.condition == 0);
        let shown = samples.map(|samples| samples.axis.as_str());
        if shown != Some(expected) {
            disagree.push(format!(
                "{}: the definition's {expected:?}, the view's {shown:?}",
                line.label
            ));
        }
        // Where its figures stand on the axis, its samples are drawn, which
        // an entry of no values isn't.
        if !expected.is_empty() && samples.is_none_or(|samples| samples.values.is_empty()) {
            disagree.push(format!("{}: no samples to draw its marks on", line.label));
        }
        // A margin in dB, of a level or of a ratio in dB: as its level's
        // unit says, else as its samples' word, else an amplitude's,
        // unwritten.
        let shown_line = results
            .lines
            .iter()
            .find(|shown| shown.label == line.label)
            .unwrap_or_else(|| panic!("{}: a line", line.label));
        let cell = &shown_line.cells[0];
        let measured = recorded
            .iter()
            .find(|measured| measured.label == line.label)
            .unwrap_or_else(|| panic!("{}: a measurement", line.label));
        if measured.no_relative_margin && crate::results::difference_unit(&measured.unit) == "dB" {
            ratios += 1;
            let said = quantity::evaluator::level_decibels(&measured.unit)
                .or(STATISTICS[line.statistic].1);
            let multiplier = said.map_or(20.0, Decibels::multiplier);
            let tightness = 10f64.powf(measured.margin / multiplier) - 1.0;
            if cell.from_decibels != said.is_some() || cell.tightness != tightness {
                disagree.push(format!(
                    "{}: a margin of {} {} is {tightness} by {said:?}, the view's {} ({})",
                    line.label, measured.margin, measured.unit, cell.tightness, cell.from_decibels
                ));
            }
        }
    }
    assert_eq!(disagree, Vec::<String>::new(), "{}", disagree.join("\n"));
    // Each place on the axis and each ratio is exercised, so that a view
    // and a definition that put every line off the axis agreed by accident.
    for word in [
        "",
        "mean",
        "abs",
        "spread",
        "geometric_mean",
        "geometric_spread",
    ] {
        assert!(
            stands.get(word).copied().unwrap_or(0) >= 3,
            "{word:?}: {stands:?}"
        );
    }
    assert!(ratios >= 12, "{ratios} lines in dB");
}

/// A spec of one line of each form whose place on its samples' axis the
/// page draws: a mean, its absolute value, a spread scaled, over a quantity
/// of no dimension and over a number, a geometric mean, a geometric sigma
/// raised, held in `%`, a mean shifted, and the members of `each({...})`
/// of a mean, a spread and an absolute mean, each of samples of its own;
/// and two values in dB that
/// words make of no field alone.
const FORMS_SPEC: &str = r#"
k = 2
target = q("1 V/V") * 2

spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(mean(gains.high), q("1 V"), label = "mean"),
                at_most(abs(mean(gains.high)), q("1 V"), label = "abs"),
                at_most(3 * sigma(gains.high), q("1 V"), label = "scaled"),
                at_most(3 * sigma(gains.high) / target, q("1 V"), label = "over_target"),
                at_most(sigma(gains.high) / k, q("1 V"), label = "over_number"),
                at_least(geometric_mean(gains.high), q("1 mV"), label = "geometric_point"),
                at_most(geometric_sigma(gains.high) ** 3, q("500 %"), label = "geometric_factor"),
                at_most(mean(gains.high) - q("5 mV"), q("1 V"), label = "shifted"),
                at_most(
                    each(
                        {
                            "m": mean(gains.high),
                            "s": 3 * sigma(gains.outputs["outa"].low),
                            "n": abs(mean(gains.outputs["outb"].low)),
                        },
                    ),
                    q("1 V"),
                    label = "keyed_{}",
                ),
            ],
        ),
        "response": test(
            measures = [gain := bench().gain],
            expect = [
                at_least(power_db(gain.gain * 2), q("1 dB"), label = "compound_power"),
                at_least(amplitude_db(gain.gain * 2), q("1 dB"), label = "compound_amplitude"),
            ],
        ),
    },
)
"#;

/// The text of the page's data of the samples of `label` at the test
/// `mismatch`'s condition: its object, from its key to the brace that
/// closes it, strings skipped.
fn page_samples<'p>(page: &'p str, label: &str) -> &'p str {
    let key = format!("\"mismatch/{label}@0\":{{");
    let start = page
        .find(&key)
        .unwrap_or_else(|| panic!("{label}: no samples in the page's data"));
    let body = start + key.len() - 1;
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for (offset, c) in page[body..].char_indices() {
        match (quoted, escaped, c) {
            (true, true, _) => escaped = false,
            (true, false, '\\') => escaped = true,
            (true, false, '"') => quoted = false,
            (true, false, _) => {}
            (false, _, '"') => quoted = true,
            (false, _, '{') => depth += 1,
            (false, _, '}') => {
                depth -= 1;
                if depth == 0 {
                    return &page[start..body + offset + 1];
                }
            }
            _ => {}
        }
    }
    panic!("{label}: its samples' data doesn't close");
}

/// The string field `field` of a page's data `entry`, or none.
fn page_string<'e>(entry: &'e str, field: &str) -> Option<&'e str> {
    let from = entry.find(&format!("\"{field}\":\""))? + field.len() + 4;
    let to = entry[from..].find('"')?;
    Some(&entry[from..from + to])
}

/// The page draws each form's figures where it stands on its samples'
/// axis, by literal expectations, not by the mapping that makes them: a
/// mean at its point, its absolute value either side of 0, a spread scaled,
/// over a quantity of no dimension and over a number either side of the
/// samples' mean, a geometric mean at its point and a geometric sigma
/// raised, a factor, either side of their geometric mean, its marks
/// converted from `%` to the factor's `1`; a mean shifted nowhere; a member
/// of `each({...})` as its own entry's statistic, through the same reading
/// as its margin; each of samples drawn, as an entry of none draws no
/// marks. A value in dB that `power_db(...)` or `amplitude_db(...)` makes
/// of no field alone has the margin of its word's ratio.
#[test]
fn the_page_draws_each_forms_figures_where_it_stands() {
    let spec: &'static str = FORMS_SPEC;
    let view = made_of_bench(
        BENCH,
        spec,
        Some(checked(spec)),
        None,
        Vec::new(),
        false,
        false,
    )
    .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")));
    let results = view.schematic.as_option().expect("the check's results");
    let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
    for (label, axis) in [
        ("mean", "mean"),
        ("abs", "abs"),
        ("scaled", "spread"),
        ("over_target", "spread"),
        ("over_number", "spread"),
        ("geometric_point", "geometric_mean"),
        ("geometric_factor", "geometric_spread"),
        ("shifted", ""),
        ("keyed_m", "mean"),
        ("keyed_s", "spread"),
        ("keyed_n", "abs"),
    ] {
        let samples = results
            .samples
            .iter()
            .find(|samples| samples.label == label && samples.condition == 0)
            .unwrap_or_else(|| panic!("{label}: no samples"));
        assert_eq!(samples.axis, axis, "{label}");
        assert_eq!(samples.values.len(), 3, "{label}: its samples drawn");
        // A member of `each({...})` reads its own entry's samples.
        let own: Option<Vec<f64>> = match label {
            "keyed_m" => Some(SAMPLES.iter().map(|(_, high, _)| *high).collect()),
            "keyed_s" => Some(OUTPUT_LOWS.iter().map(|(outa, _)| *outa).collect()),
            "keyed_n" => Some(OUTPUT_LOWS.iter().map(|(_, outb)| *outb).collect()),
            _ => None,
        };
        if let Some(own) = own {
            let shown: Vec<f64> = own
                .iter()
                .map(|volts| {
                    quantity::convert(*volts, "V", &samples.unit).expect("in the samples' unit")
                })
                .collect();
            assert!(
                shown
                    .iter()
                    .zip(&samples.values)
                    .all(|(a, b)| (a - b).abs() <= 1e-12 * a.abs().max(1.0)),
                "{label}: its own samples {shown:?} in {}, not {:?}",
                samples.unit,
                samples.values
            );
        }
        let line = results
            .lines
            .iter()
            .find(|line| line.label == label)
            .unwrap_or_else(|| panic!("{label}: a line"));
        assert!(line.cells[0].measured, "{label}: a measured cell");
        assert_eq!(
            page_string(page_samples(&page, label), "ax"),
            Some(axis),
            "{label}"
        );
    }
    // The factor's figures, held in %, stand on the axis in its 1.
    let factor = page_samples(&page, "geometric_factor");
    let marks = factor
        .split("\"mk\":[")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .unwrap_or_else(|| panic!("the factor's marks: {factor}"));
    let marks: Vec<&str> = marks.split(',').collect();
    let cell = &results
        .lines
        .iter()
        .find(|line| line.label == "geometric_factor")
        .expect("a line")
        .cells[0];
    let figure = |text: &str| text.parse::<f64>().unwrap_or(f64::NAN);
    assert_eq!(marks.len(), 4, "{marks:?}");
    assert!(
        (figure(marks[0]) - cell.value / 100.0).abs() < 1e-12,
        "{marks:?}"
    );
    assert_eq!(marks[2], "null", "{marks:?}");
    assert!((figure(marks[3]) - 5.0).abs() < 1e-12, "{marks:?}");
    // No other line's figures are converted onto its axis.
    for label in ["mean", "scaled", "over_target", "keyed_s"] {
        assert!(
            !page_samples(&page, label).contains("\"mk\":"),
            "{label}: its figures are in the samples' unit"
        );
    }
    // A margin in dB of a power's and of an amplitude's ratio, as the word
    // says, of a product of a field.
    for (label, multiplier) in [("compound_power", 10.0), ("compound_amplitude", 20.0)] {
        let cell = &results
            .lines
            .iter()
            .find(|line| line.label == label)
            .unwrap_or_else(|| panic!("{label}: a line"))
            .cells[0];
        assert!(cell.from_decibels, "{label}: its percentage written");
        assert_eq!(
            cell.tightness,
            10f64.powf(cell.margin / multiplier) - 1.0,
            "{label}: {} dB",
            cell.margin
        );
    }
}

/// A line's statistic is found through each alias and each derived value
/// that it names, once.
#[test]
fn a_lines_statistic_is_found_through_derived_values() {
    let spec = read_spec(
        r#"
spec(
    dc_states = {"follower": dc_state(bench().follower, typical = True)},
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            derived = [
                spread := sigma(gains.high),
                three := 3 * spread,
                alias := three,
                most := greatest(gains.gain, over = "temperature"),
            ],
            expect = [at_most(alias, q("1 V"), label = "a")],
        ),
    },
)
"#,
    )
    .expect("the spec reads");
    let test = &spec.tests[0];
    let expression = |text: &str| spec_format::model::Expression {
        text: text.to_string(),
        ..Default::default()
    };
    let alias = expression("alias");
    let line = line_statistic(test, &alias).expect("a statistic");
    assert_eq!(crate::fill::written(line.value), "3 * spread");
    assert_eq!(line.read.statistic.name, "sigma");
    let inline = expression("abs(spread + q(\"1 mV\"))");
    assert_eq!(
        line_statistic(test, &inline)
            .expect("a statistic")
            .read
            .statistic
            .name,
        "sigma"
    );
    // A reduction is no alias, nor a statistic.
    assert!(line_statistic(test, &expression("most")).is_none());
}

/// A spec of lines in dB at each corner and temperature: a word's value
/// through a derived value, a literal beside a word, two of one word and
/// one of each, multiplied, and the greatest of a word's values over the
/// temperatures, read through a derived value, and their spread by ratio,
/// written in place, each at its corner's group.
const DECIBELS_SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "response": test(
            conditions = corners("tt", "ss") * temperatures(-40, 125),
            measures = [gain := bench().gain],
            derived = [
                amp := amplitude_db(gain.gain),
                pow := power_db(gain.gain),
                top := greatest(power_db(gain.gain), over = "temperature", per = "corner"),
            ],
            expect = [
                at_least(amp, q("1 dB"), label = "alias"),
                at_least(amp / q("1 dB"), q("1 dB"), label = "down"),
                at_least(pow * pow, q("1 dB"), label = "same"),
                at_least(amp * pow, q("1 dB"), label = "mixed"),
                at_least(top, q("1 dB"), label = "top"),
                at_most(greatest_to_least_ratio(power_db(gain.gain), over = "temperature", per = "corner"), q("10 dB"), label = "spread"),
            ],
        ),
    },
)
"#;

/// The gain of each condition of `DECIBELS_SPEC`, in its order: tt at -40
/// and 125 degC, then ss's.
const GAINS: [f64; 4] = [10.0, 20.0, 4.0, 5.0];

/// The report of a check of `spec`, as the runner writes it of each
/// condition of its test `response`, of `GAINS`, and of each group of its
/// reductions over the test's conditions; and the pool's extractions.
fn reported(spec: &'static str) -> crate::results::Check {
    let descriptors = descriptors();
    let pdk = pdk();
    let package = circuit();
    let block = spec_fixtures::BlockUnderTest {
        pdk: MessageField::some(pdk),
        dut: MessageField::some(spec_fixtures::compile::Fixture {
            testbench: MessageField::some(package.clone()),
            ..Default::default()
        }),
        schematic: MessageField::some(package),
        // The records of its report that its Python writes.
        report: MessageField::some(SpecReport {
            block: "//test:amp".to_string(),
            pdk: "test".to_string(),
            module: "amp_0".to_string(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let spec_loaded = loaded(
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
    let ids: Vec<String> = (0..GAINS.len())
        .map(|index| format!("response/{index}/gain/0"))
        .collect();
    let outcomes = GAINS.iter().map(|gain| probe_result(*gain, 1.0, &[]));
    let responses = extracted(ids.iter().map(String::as_str).zip(outcomes).collect());
    let decoded: spec_fixtures::protocol::Responses = buffa::DecodeOptions::new()
        .decode_from_slice(&responses)
        .expect("responses");
    let expected = ExpectedResults::from_loaded(&spec_loaded);
    let extractions =
        Extracted::new(spec_loaded.pool.clone(), &expected, &decoded).expect("extractions");
    // SAFETY: no directory, which nothing writes.
    let stages = unsafe { spec_runner::stages::Stages::new(Vec::new(), Vec::new(), Vec::new()) }
        .expect("no stages");
    let mut report = spec_runner::report::report(
        &spec_runner::report::Check {
            spec: &spec_loaded.spec,
            spec_file: &spec_loaded.spec_file,
            messages: &spec_loaded.messages,
            block: &spec_loaded.block,
            plan: &Default::default(),
            extracted: &extractions,
            unsimulated: &[],
            defers_layout: false,
            shard: spec_runner::report::Shard::WHOLE,
            typed: &spec_runner::evaluation::UNTYPED,
        },
        &stages,
    )
    .unwrap_or_else(|why| panic!("the report: {why}"));
    assert_eq!(report.errors, Vec::new());
    report.netlist = EnumValue::from(Netlist::SCHEMATIC);
    report.module = "amp_0".to_string();
    crate::results::Check {
        reports: vec![report],
        extracted: responses,
        pool: None,
        figures: Vec::new(),
        block_under_test: None,
    }
}

/// The page writes each margin in dB as the ratio that the run records of
/// its line's values, by literal expectations: of a word read through a
/// derived value, its word's; of a literal beside a word, the word's; of
/// two of one word multiplied, their word's; of an amplitude's times a
/// power's, neither, unwritten and ranked as an amplitude's; of the greatest
/// of `power_db` values over the temperatures, read through a derived
/// value, and of their spread by ratio, a power's, at each corner's group.
/// A view that searched the expression's text for the word found the alias
/// and the spread alone: `amp / q("1 dB")`, `pow * pow` and the derived
/// reduction `top` hide it.
#[test]
fn the_page_writes_each_margin_in_db_as_the_ratio_that_the_run_records() {
    let spec: &'static str = DECIBELS_SPEC;
    let view = made_of_bench(
        BENCH,
        spec,
        Some(reported(spec)),
        None,
        Vec::new(),
        false,
        false,
    )
    .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")));
    let results = view.schematic.as_option().expect("the check's results");
    let amplitude = |margin: f64| 10f64.powf(margin / 20.0) - 1.0;
    let power = |margin: f64| 10f64.powf(margin / 10.0) - 1.0;
    // Each line's word, whether its percentage is written, and each measured
    // cell's or group's margin in dB and tightness.
    let db = |gain: f64, of: f64| of * gain.log10();
    let mut disagree: Vec<String> = Vec::new();
    for (label, word, written, expected) in [
        (
            "alias",
            "amplitude",
            true,
            GAINS
                .map(|g| (db(g, 20.0) - 1.0, amplitude(db(g, 20.0) - 1.0)))
                .to_vec(),
        ),
        (
            "down",
            "amplitude",
            true,
            GAINS
                .map(|g| (db(g, 20.0) - 2.0, amplitude(db(g, 20.0) - 2.0)))
                .to_vec(),
        ),
        (
            "same",
            "power",
            true,
            GAINS
                .map(|g| (db(g, 20.0) - 1.0, power(db(g, 20.0) - 1.0)))
                .to_vec(),
        ),
        (
            "mixed",
            "",
            false,
            GAINS
                .map(|g| (db(g, 30.0) - 1.0, amplitude(db(g, 30.0) - 1.0)))
                .to_vec(),
        ),
        (
            "top",
            "power",
            true,
            vec![
                (db(20.0, 10.0) - 1.0, power(db(20.0, 10.0) - 1.0)),
                (db(5.0, 10.0) - 1.0, power(db(5.0, 10.0) - 1.0)),
            ],
        ),
        (
            "spread",
            "power",
            true,
            vec![
                (10.0 - db(2.0, 10.0), power(10.0 - db(2.0, 10.0))),
                (10.0 - db(1.25, 10.0), power(10.0 - db(1.25, 10.0))),
            ],
        ),
    ] {
        let line = results
            .lines
            .iter()
            .find(|line| line.label == label)
            .unwrap_or_else(|| panic!("{label}: a line"));
        if line.decibels != word {
            disagree.push(format!(
                "{label}: the line's word {:?}, not {word:?}",
                line.decibels
            ));
        }
        let cells: Vec<&crate::proto::Cell> = if line.groups.is_empty() {
            line.cells.iter().collect()
        } else {
            line.groups
                .iter()
                .filter_map(|group| group.cell.as_option())
                .collect()
        };
        assert_eq!(cells.len(), expected.len(), "{label}: {cells:?}");
        for (cell, (margin, tightness)) in cells.iter().zip(&expected) {
            assert!(cell.measured && cell.ranked, "{label}: {cell:?}");
            assert!(
                (cell.margin - margin).abs() < 1e-9,
                "{label}: a margin of {} dB, not {margin}",
                cell.margin
            );
            // Finite and near, a NaN failing too.
            let near = cell.tightness.is_finite() && (cell.tightness - tightness).abs() < 1e-9;
            if cell.from_decibels != written || !near {
                disagree.push(format!(
                    "{label}: a margin of {margin} dB is {tightness}, written {written}, the \
                     view's {} ({})",
                    cell.tightness, cell.from_decibels
                ));
            }
        }
    }
    assert_eq!(disagree, Vec::<String>::new(), "{}", disagree.join("\n"));
}

/// A line writes its margin in dB as a percentage only where every one of
/// its measurements records the same ratio: of measurements of an
/// amplitude's, written as an amplitude's; where one records a power's,
/// words that disagree or none, in dB alone and ranked as an amplitude's,
/// so that no percentage stands for a ratio that one of them isn't of.
#[test]
fn a_line_writes_a_percentage_only_where_every_measurement_records_one_ratio() {
    use measurement_rust_proto::ledare::DecibelRatio;
    let amplitude = |margin: f64| 10f64.powf(margin / 20.0) - 1.0;
    for (second, written, word) in [
        (DecibelRatio::AMPLITUDE_RATIO, true, "amplitude"),
        (DecibelRatio::POWER_RATIO, false, ""),
        (DecibelRatio::CONFLICTING_RATIOS, false, ""),
        (DecibelRatio::DECIBEL_RATIO_UNSPECIFIED, false, ""),
    ] {
        // The gain line at its three measured conditions, an amplitude's,
        // but its second as `second`.
        let mut check = crate::testing::check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        check.reports[0].measurements[1].decibels = EnumValue::from(second);
        let view = crate::testing::made_of(crate::testing::SPEC, Some(check), None)
            .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")));
        let line = view
            .schematic
            .as_option()
            .expect("results")
            .lines
            .iter()
            .find(|line| line.label == "gain")
            .expect("the gain's line")
            .clone();
        assert_eq!(line.decibels, word, "{second:?}");
        let measured: Vec<&crate::proto::Cell> =
            line.cells.iter().filter(|cell| cell.measured).collect();
        assert_eq!(measured.len(), 3, "{second:?}");
        for cell in measured {
            assert_eq!(cell.from_decibels, written, "{second:?}");
            assert!(
                cell.tightness.is_finite()
                    && (cell.tightness - amplitude(cell.margin)).abs() < 1e-12,
                "{second:?}: {} for a margin of {}",
                cell.tightness,
                cell.margin
            );
        }
    }
}
