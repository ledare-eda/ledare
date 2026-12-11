// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checker and the run agree on a statistic's arithmetic
//! (decisions/specs.md, "A statistic's arithmetic is defined once, ..."):
//! every operation that the language writes of a statistic of each kind,
//! against every form of operand, is a derived value of the tests' own
//! block, which the checker types (`spec_format::check_derived`) and the
//! runner evaluates of three Monte Carlo samples (`Evaluation::derived`).
//! Each gives the same statistic, of one kind, unit and difference, or
//! refuses it in the same words, wherever each places them. The checker
//! knows the sign of a value written in place alone, and the operands here
//! are written or are of a figure's that is positive, so that the run
//! refuses nothing that the checker doesn't.

use std::collections::BTreeMap;

use bounds::arithmetic::Operand;
use spec_format::model::{Bench, Spec};
use spec_format::{Diagnostic, Schema, check_derived, read_spec};

use crate::conditions::Condition;
use crate::evaluation::{DerivedCache, Evaluation, Figure};
use crate::figures::{ExpectedResults, Extracted};
use crate::report_tests::{extracted, gains};
use crate::tests::{
    PARAMETERS, REQUIREMENTS, bench, block, descriptors, messages, no_formulas, pool, probe,
    spec_text,
};

/// The statistics of each kind, of the tests' Monte Carlo samples of the
/// tests' type, `gains`: an arithmetic spread and a mean, of a linear
/// figure and of one of no dimension; a mean of temperatures in degC, their
/// spread in K and a difference of their mean, in K; and the geometric
/// mean and spread.
const STATISTICS: &[&str] = &[
    "sigma(gains.errors[0])",
    "mean(gains.errors[0])",
    "sigma(gains.gain)",
    "mean(gains.fraction)",
    r#"mean(condition().temperature + gains.errors[0] * q("1 K/V"))"#,
    r#"sigma(condition().temperature + gains.errors[0] * q("1 K/V"))"#,
    r#"(mean(condition().temperature + gains.errors[0] * q("1 K/V")) - q("25 degC"))"#,
    "geometric_mean(gains.errors[0])",
    "geometric_sigma(gains.errors[0])",
];

/// The operands beside a statistic: a number, a negative one and a field
/// of a number's; a quantity of no dimension in `1` and in `%`; one of the
/// statistics' dimensions and of another, a negative one and a field's; a
/// level, a value in dB, a temperature and a difference of temperatures;
/// and another statistic, of each kind, through a derived value.
const OPERANDS: &[&str] = &[
    "2",
    "-2",
    "p().fraction",
    r#"q("2 1")"#,
    r#"q("2 %")"#,
    r#"q("2 V")"#,
    r#"q("2 mV")"#,
    r#"q("2 A")"#,
    r#"q("-2 V")"#,
    "r().load",
    r#"q("10 dBm")"#,
    r#"q("3 dB")"#,
    r#"q("25 degC")"#,
    r#"q("1 K")"#,
    "other_mean",
    "other_spread",
    "other_factor",
];

/// The units that `to(...)` states a statistic in: of its dimension and of
/// another, of no dimension, a temperature's and its differences', a level,
/// dB and a compound unit with a logarithmic part. A text of no unit the
/// reader refuses, before either reads it.
const UNITS: &[&str] = &[
    "mV", "V", "A", "1", "%", "K", "mK", "degC", "dBm", "dB", "dB/K",
];

/// Every expression of `statistic` that the language writes: each binary
/// operator, either side of each operand, a function of two arguments, the
/// unary operators and functions of one, and `to(...)`.
fn expressions(statistic: &str) -> Vec<String> {
    let mut found = Vec::new();
    for operand in OPERANDS {
        for op in ["+", "-", "*", "/", "**"] {
            found.push(format!("{statistic} {op} {operand}"));
            found.push(format!("{operand} {op} ({statistic})"));
        }
        found.push(format!("max({statistic}, {operand})"));
    }
    for unary in ["-{}", "+{}", "abs({})", "sqrt({})", "amplitude_db({})"] {
        found.push(unary.replace("{}", statistic));
    }
    for unit in UNITS {
        found.push(format!(r#"to({statistic}, "{unit}")"#));
    }
    found
}

/// The tests' spec of one test of the tests' Monte Carlo samples, whose
/// derived values are the other statistics and then `value`, `d`, which no
/// expectation reads; and the line that `d` stands on.
fn spec_of(value: &str) -> (String, u32) {
    let text = spec_text(&format!(
        r#""mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            derived = [
                other_mean := mean(gains.fraction),
                other_spread := sigma(gains.gain),
                other_factor := geometric_sigma(gains.gain),
                d := {value},
            ],
            expect = [
                at_most(other_mean, q("10 1"), label = "mean"),
                at_most(other_spread * 3, q("10 1"), label = "spread"),
                at_most(other_factor ** 2, q("10 1"), label = "factor"),
            ],
        ),"#
    ));
    let line = text
        .lines()
        .position(|line| line.trim_start().starts_with("d := "))
        .expect("d's line");
    (text, u32::try_from(line + 1).expect("a short spec"))
}

/// What a side says of an expression: the statistic that it gives, of its
/// kind, unit and difference, or its refusal's words.
#[derive(Debug, PartialEq)]
enum Said {
    Gives(Operand, String, bool),
    Refuses(String),
}

/// What the checker says of `d`: its diagnostics on `d`'s line, but that it
/// is read nowhere, or what it types it as.
fn checked(schema: &Schema, bench: &Bench, spec: &Spec, line: u32) -> Said {
    let (diagnostics, derived) = check_derived(bench, spec, schema);
    let on_line: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.at.is_some_and(|at| at.line == line))
        .filter(|diagnostic| {
            !diagnostic
                .message
                .starts_with("the derived value d of test")
        })
        .collect();
    let others: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.at.is_none_or(|at| at.line != line))
        .collect();
    assert_eq!(others, Vec::<&Diagnostic>::new(), "{spec:?}");
    match on_line.as_slice() {
        [] => {
            let typed = &derived[&("mismatch".to_string(), "d".to_string())];
            Said::Gives(typed.operand, typed.unit.clone(), typed.difference)
        }
        [one] => Said::Refuses(one.message.clone()),
        more => Said::Refuses(format!("{} refusals: {more:?}", more.len())),
    }
}

/// What the run says of `d`, the test's derived value at `index`: the
/// statistic that it evaluates, or its refusal's words, after its place.
fn evaluated(evaluation: &Evaluation, spec: &Spec, index: usize) -> Said {
    let test = &spec.tests[0];
    let mut cache = DerivedCache::new(test.derived.len());
    match evaluation.derived(test, 0, &Condition::default(), 1.8, index, &mut cache) {
        Ok(Figure::Estimate(estimate)) => Said::Gives(
            estimate.operand(),
            estimate.0.unit.clone(),
            estimate.0.difference,
        ),
        Ok(Figure::Quantity(value)) => Said::Gives(Operand::Quantity, value.unit, false),
        Ok(Figure::Number(_)) => Said::Gives(Operand::Number, "1".to_string(), false),
        Err(why) => {
            // test.spec:<line>:<column>: <words>
            let words = why
                .splitn(4, ':')
                .nth(3)
                .map_or(why.as_str(), str::trim_start);
            Said::Refuses(words.to_string())
        }
    }
}

/// Every operation of a statistic of each kind with every operand, through
/// the checker and through the run: each gives the same statistic, or
/// refuses it in the same words. The checker's and the run's disagreements
/// before the one definition, each of which this holds, were a spread
/// shifted, held as one by the checker; a difference in `K` added to a mean
/// in degC on its left, which the checker refused; a statistic converted to
/// a level, which the checker took; and a spread of temperatures in `degC`,
/// which the checker typed in `degC`.
#[test]
fn the_checker_and_the_run_agree_on_a_statistics_arithmetic() {
    let pool = pool();
    let messages = messages(&pool);
    let block = block();
    let bench = bench();
    let formulas = no_formulas();
    let schema = Schema::new(
        descriptors(),
        PARAMETERS,
        REQUIREMENTS,
        "ledare.Condition",
        vec![probe(false)],
        &["inp", "out", "vdd", "vss"].map(String::from),
    )
    .expect("the runner tests' schema");
    // The samples' extractions, the same of every expression, which reads
    // the same measure.
    let (base, _) = spec_of("sigma(gains.gain)");
    let base = read_spec(&base).expect("the spec reads");
    let expected = ExpectedResults::new(&base, &bench, &[probe(false)]);
    let extracted =
        Extracted::new(pool.clone(), &expected, &extracted(&pool, &gains())).expect("extractions");
    let evaluation = Evaluation {
        spec_file: "test.spec",
        formulas: &formulas,
        messages: &messages,
        block: &block,
        extracted: &extracted,
        typed: &crate::evaluation::UNTYPED,
    };
    let d = base.tests[0]
        .derived
        .iter()
        .position(|entry| entry.name == "d")
        .expect("d");
    let mut disagree: Vec<String> = Vec::new();
    let mut said: BTreeMap<&str, usize> = BTreeMap::new();
    for statistic in STATISTICS {
        for value in expressions(statistic) {
            let (text, line) = spec_of(&value);
            let spec = read_spec(&text).expect("the spec reads");
            let checker = checked(&schema, &bench, &spec, line);
            let run = evaluated(&evaluation, &spec, d);
            *said
                .entry(match checker {
                    Said::Gives(..) => "gives",
                    Said::Refuses(_) => "refuses",
                })
                .or_default() += 1;
            if checker != run {
                disagree.push(format!(
                    "{value}\n  checker: {checker:?}\n  run:     {run:?}"
                ));
            }
        }
    }
    assert_eq!(disagree, Vec::<String>::new(), "{}", disagree.join("\n"));
    // Both sides are exercised, so that a fixture that refused everything
    // agreed by accident.
    assert!(said["gives"] > 100 && said["refuses"] > 100, "{said:?}");
}
