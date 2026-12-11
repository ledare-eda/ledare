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
//! `sigma(x) / 2` off the axis, where `0.5 * sigma(x)` stands.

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
    message, pdk, probe, probe_result, quantity,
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

/// The report of a check of `spec`, the runner's records of its test at its
/// one condition, of `SAMPLES`, and the pool's extractions of them.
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
    let ids: Vec<String> = (0..SAMPLES.len())
        .map(|s| format!("mismatch/0/gains/{s}"))
        .collect();
    let responses = extracted(
        ids.iter()
            .zip(SAMPLES)
            .map(|(id, (gain, high, linearity))| {
                (id.as_str(), probe_result(gain, high, &[linearity]))
            })
            .collect(),
    );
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
    let test = &spec_loaded.spec.tests[0];
    let expanded = spec_loaded
        .spec_formulas
        .expanded(&test.conditions, &test.added, &spec_loaded.spec_file)
        .expect("its conditions");
    let resolved = spec_fixtures::conditions::resolve(&expanded, &pdk).expect("resolved");
    let [condition] = resolved.as_slice() else {
        panic!("one condition, not {}", resolved.len());
    };
    let recorded = evaluation.test(test, 0, condition, condition.vdd(&pdk).expect("vdd"));
    assert_eq!(recorded.error, None);
    let mut report = SpecReport {
        netlist: EnumValue::from(Netlist::SCHEMATIC),
        module: "amp_0".to_string(),
        measurements: recorded.measurements,
        ..Default::default()
    };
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
            let said = level_decibels(&measured.unit).or(STATISTICS[line.statistic].1);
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

/// A line's statistic is found through each alias and each derived value
/// that it names, once; the word that makes a value in dB through each
/// plain derived value that it reads alone.
#[test]
fn a_lines_statistic_and_its_word_are_found_through_derived_values() {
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
                level := power_db(gains.gain),
                again := level,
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
    let word = |text: &str| {
        let converted = spec_format::tree(&expression(text), true).expect("a tree");
        decibels(test, &converted.tree)
    };
    assert_eq!(word("again"), Some(Decibels::Power));
    assert_eq!(
        word("amplitude_db(gains.gain * 2)"),
        Some(Decibels::Amplitude)
    );
    assert_eq!(word(r#"to(gains.high, "dBm")"#), Some(Decibels::Power));
    assert_eq!(word(r#"to(gains.high, "dB")"#), None);
    assert_eq!(word("gains.gain"), None);
    assert_eq!(word("most"), None);
}
