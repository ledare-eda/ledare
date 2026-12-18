// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Formulas read as their expressions written in place (decisions/specs.md,
//! "A bench or a spec binds formulas at its top, ..."): through the reader,
//! the checker and the expectations' evaluation that a check's report runs
//! (`Evaluation::test`), a spec whose expectation reads a formula records
//! what the spec with the formula's expression written in its place
//! records, to the byte, or the checker refuses the formula where it is
//! read, in words that say that it is a formula. Of each case where the
//! evaluator reads a literal otherwise than a name, and of expressions made
//! at random, each with one of its parts bound to a formula.

use buffa::Message;
use spec_format::Values;

use crate::conditions::Condition;
use crate::evaluation::{Evaluation, Recorded};
use crate::figures::{ExpectedResults, Extracted};
use crate::hooks_tests::{loading, loading_of};
use crate::protocol;
use crate::scope::{Scope, evaluated};
use crate::tests::{BENCH, condition, listed_requirements, pdk, pool, spec_text};

/// A spec of `formulas` at its top whose one test expects `expression` at
/// most itself.
fn spec_of(formulas: &str, expression: &str) -> String {
    let test =
        format!(r#""t": test(expect = [at_most({expression}, {expression}, label = "x")]),"#);
    format!("{formulas}\n{}", spec_text(&test))
}

/// What the test of `spec` records at each of `at`, as a check's report
/// records it, the spec read and checked once; or every reason that the
/// spec doesn't read or check.
fn recorded(spec: &str, at: &[Condition]) -> Result<Vec<Recorded>, Vec<String>> {
    let loaded = loading(BENCH, spec)?;
    let responses = protocol::Responses::default();
    let expected = ExpectedResults::from_loaded(&loaded);
    let extracted = Extracted::new(pool(), &expected, &responses).expect("no extractions");
    let evaluation = Evaluation {
        spec_file: "test.spec",
        formulas: &loaded.spec_formulas,
        messages: &loaded.messages,
        block: &loaded.block,
        extracted: &extracted,
        typed: &crate::evaluation::UNTYPED,
    };
    Ok(at
        .iter()
        .map(|at| {
            let vdd = at.vdd(&pdk()).expect("a supply");
            evaluation.test(&loaded.spec.tests[0], 0, at, vdd)
        })
        .collect())
}

/// The conditions that each case is evaluated at: the nominal one, and one
/// hot, of another supply.
fn conditions() -> [Condition; 2] {
    [
        Condition::default(),
        Condition {
            temperature_c: 125.0,
            ..condition("ss", 1.05)
        },
    ]
}

/// What a case records: each measurement's bytes, and whether it failed.
type Bytes = (Vec<Vec<u8>>, bool);

/// What `found` records, as bytes.
fn bytes(found: &Recorded) -> Bytes {
    (
        found
            .measurements
            .iter()
            .map(|measurement| measurement.encode_to_vec())
            .collect(),
        !found.errors.is_empty(),
    )
}

/// How a spec of a formula fared beside its expression written in place.
#[derive(Debug, PartialEq)]
enum Fared {
    /// Both read and checked, and recorded the same bytes.
    Same,
    /// Both were refused.
    Refused,
    /// The formula was refused, for its being one, and its expression in
    /// place read.
    FormulaRefused,
}

/// `outer`, an expression of `f`, with `f = inner` at its top, beside it
/// with `inner` in `f`'s place, parenthesized as written: the same records,
/// or both refused, or the formula refused in words that say why.
fn fares(formulas: &str, outer: &str, in_place: &str) -> Fared {
    let (with, without) = (spec_of(formulas, outer), spec_of("", in_place));
    match (recorded_at_each(&with), recorded_at_each(&without)) {
        (Ok(a), Ok(b)) => {
            assert_eq!(a, b, "{with}\nrecords as\n{without}");
            Fared::Same
        }
        (Err(_), Err(_)) => Fared::Refused,
        (Err(why), Ok(_)) => {
            assert!(
                why.iter().all(|line| line.contains("formula")),
                "{with}\nis refused where its expression in place reads, in words that don't say why: {why:#?}"
            );
            Fared::FormulaRefused
        }
        (Ok(_), Err(why)) => {
            panic!("{with}\nreads, where its expression in place doesn't: {why:#?}")
        }
    }
}

/// What `spec` records at each of `conditions`, as bytes.
fn recorded_at_each(spec: &str) -> Result<Vec<Bytes>, Vec<String>> {
    recorded(spec, &conditions()).map(|found| found.iter().map(bytes).collect())
}

#[test]
fn a_literal_formula_reads_as_its_literal_where_the_evaluator_tells_them_apart() {
    // Each formula and its use, and the use with the formula's expression
    // written in place.
    let same = [
        // A negated literal is a value, where a negated name of degC or of
        // dBm means nothing: so is a formula of a literal, and an alias of
        // one.
        ("temp = q(\"40 degC\")", "-temp", "-q(\"40 degC\")"),
        ("level = q(\"10 dBm\")", "-level", "-q(\"10 dBm\")"),
        ("a = q(\"40 degC\")\nb = a", "-b", "-q(\"40 degC\")"),
        // Offset units in sums and differences.
        (
            "temp = q(\"40 degC\")",
            "temp + q(\"10 K\")",
            "q(\"40 degC\") + q(\"10 K\")",
        ),
        (
            "temp = q(\"40 degC\")",
            "temp - q(\"20 degC\")",
            "q(\"40 degC\") - q(\"20 degC\")",
        ),
        // A level composes with a gain by ratio, and two differ by one.
        (
            "level = q(\"10 dBm\")",
            "level * q(\"3 dB\")",
            "q(\"10 dBm\") * q(\"3 dB\")",
        ),
        (
            "level = q(\"10 dBm\")",
            "level / q(\"7 dBm\")",
            "q(\"10 dBm\") / q(\"7 dBm\")",
        ),
        (
            "t = condition().temperature",
            "t + q(\"10 K\")",
            "condition().temperature + q(\"10 K\")",
        ),
        // `to(...)` of a literal and of a computed value.
        (
            "temp = q(\"40 degC\")",
            "to(temp, \"degC\")",
            "to(q(\"40 degC\"), \"degC\")",
        ),
        (
            "level = q(\"10 dBm\")",
            "to(level, \"mW\")",
            "to(q(\"10 dBm\"), \"mW\")",
        ),
        (
            "v = condition().vdd / 2",
            "to(v, \"mV\")",
            "to(condition().vdd / 2, \"mV\")",
        ),
        // A dimensioned base's exponent, read exactly where it is a
        // literal; a dimensionless base's, evaluated, written or named.
        ("two = 2", "condition().vdd ** two", "condition().vdd ** 2"),
        ("half = 1 / 2", "0.25 ** half", "0.25 ** (1 / 2)"),
        (
            "third = 1 / 3",
            "p().fraction ** third",
            "p().fraction ** (1 / 3)",
        ),
        // A number, written or a number's field, and a quantity of 1.
        ("n = 3", "n * p().fraction", "3 * p().fraction"),
        ("n = -3", "n * condition().vdd", "-3 * condition().vdd"),
        (
            "k = q(\"3 1\")",
            "k * condition().vdd",
            "q(\"3 1\") * condition().vdd",
        ),
        (
            "p = pi()",
            "-p * condition().vdd",
            "-pi() * condition().vdd",
        ),
    ];
    for (formulas, outer, in_place) in same {
        assert_eq!(
            fares(formulas, outer, in_place),
            Fared::Same,
            "{formulas}: {outer}"
        );
    }
    // Refused where the expression in place is refused too: a name of degC
    // negated, a literal negated twice, and an absolute temperature in
    // kelvin, which states none.
    for (formulas, outer, in_place) in [
        (
            "t = condition().temperature",
            "-t",
            "-condition().temperature",
        ),
        ("temp = -q(\"40 degC\")", "-temp", "-(-q(\"40 degC\"))"),
        (
            "temp = q(\"40 degC\")",
            "to(temp, \"K\")",
            "to(q(\"40 degC\"), \"K\")",
        ),
    ] {
        assert_eq!(
            fares(formulas, outer, in_place),
            Fared::Refused,
            "{formulas}: {outer}"
        );
    }
    // A computed exponent of a dimensioned base, read exactly in place, is
    // refused as a formula, which would be read as a double.
    assert_eq!(
        fares(
            "half = 1 / 2",
            "condition().vdd ** half",
            "condition().vdd ** (1 / 2)"
        ),
        Fared::FormulaRefused
    );
}

/// What the test of `spec`, named `mismatch`, of the Monte Carlo samples of
/// the tests' type that report_tests.rs extracts, records at the nominal
/// condition, as bytes; or every reason that the spec doesn't read or check.
fn sampled_at_nominal(spec: &str) -> Result<Bytes, Vec<String>> {
    let loaded = loading(BENCH, spec)?;
    let pool = pool();
    let responses = crate::report_tests::extracted(&pool, &crate::report_tests::gains());
    let expected = ExpectedResults::from_loaded(&loaded);
    let extracted = Extracted::new(pool, &expected, &responses).expect("extractions");
    let evaluation = Evaluation {
        spec_file: "test.spec",
        formulas: &loaded.spec_formulas,
        messages: &loaded.messages,
        block: &loaded.block,
        extracted: &extracted,
        typed: &crate::evaluation::UNTYPED,
    };
    let at = Condition::default();
    let vdd = at.vdd(&pdk()).expect("a supply");
    Ok(bytes(&evaluation.test(&loaded.spec.tests[0], 0, &at, vdd)))
}

#[test]
fn a_literal_formula_reads_as_its_literal_inside_a_statistic() {
    // A statistic's argument is evaluated sample by sample, apart from the
    // expression that holds it, and reads a literal formula as its literal
    // there too, as the checker does: a dimensioned base's exponent among
    // them, which the evaluator reads exactly where it is a literal.
    let test = |value: &str, unit: &str| {
        spec_text(&format!(
            r#""mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 3)],
            expect = [at_most({value}, q("1000 {unit}"), label = "x")],
        ),"#
        ))
    };
    for (formulas, outer, in_place, unit) in [
        (
            "two = 2",
            "sigma(gains.gain ** two)",
            "sigma(gains.gain ** 2)",
            "(V/V)^2",
        ),
        (
            "two = 2",
            "mean(gains.gain ** two)",
            "mean(gains.gain ** 2)",
            "(V/V)^2",
        ),
        (
            "k = q(\"3 1\")",
            "3 * sigma(gains.gain * k)",
            "3 * sigma(gains.gain * q(\"3 1\"))",
            "V/V",
        ),
        (
            "base = q(\"1 V/V\")\nref = base",
            "abs(mean(gains.gain - ref))",
            "abs(mean(gains.gain - q(\"1 V/V\")))",
            "V/V",
        ),
    ] {
        let with = format!("{formulas}\n{}", test(outer, unit));
        let without = test(in_place, unit);
        let (found, expected) = (sampled_at_nominal(&with), sampled_at_nominal(&without));
        let expected = expected.unwrap_or_else(|why| panic!("{without}: {why:#?}"));
        assert!(!expected.1, "{without} records an error");
        assert_eq!(found, Ok(expected), "{with}\nrecords as\n{without}");
    }
}

#[test]
fn a_formula_and_an_expectation_read_an_element_of_the_blocks_lists_and_maps() {
    // Of the requirements' lists and maps (`listed_requirements`), a
    // formula of an element records what the element in place records, and
    // two paths whose parts joined by dots would be one each read their own
    // load.
    let requirements = listed_requirements(&pool());
    let records = |spec: &str| -> Vec<(f64, String)> {
        let loaded = loading_of(BENCH, spec, &requirements).expect("the spec checks");
        let responses = protocol::Responses::default();
        let expected = ExpectedResults::from_loaded(&loaded);
        let extracted = Extracted::new(pool(), &expected, &responses).expect("no extractions");
        let evaluation = Evaluation {
            spec_file: "test.spec",
            formulas: &loaded.spec_formulas,
            messages: &loaded.messages,
            block: &loaded.block,
            extracted: &extracted,
            typed: &crate::evaluation::UNTYPED,
        };
        let at = Condition::default();
        let vdd = at.vdd(&pdk()).expect("a supply");
        let found = evaluation.test(&loaded.spec.tests[0], 0, &at, vdd);
        assert_eq!(found.errors, Vec::new(), "{spec}");
        found
            .measurements
            .iter()
            .map(|measurement| (measurement.value, measurement.unit.clone()))
            .collect()
    };
    let a = r#"r().load_groups["a"].loads["b].loads.[c"]"#;
    let b = r#"r().load_groups["a].loads.[b"].loads["c"]"#;
    for (element, value, unit) in [
        ("r().loads[1]", 2e-12, "F"),
        ("r().loads[-1]", 3.0, "pF"),
        (r#"r().named_loads["heavy"]"#, 5.0, "pF"),
        (a, 1e-12, "F"),
        (b, 2e-12, "F"),
        (&format!("{a} + {b}"), 1e-12 + 2e-12, "F"),
        ("r().lengths[-1]", 250.0, "nm"),
    ] {
        let in_place = records(&spec_of("", element));
        assert_eq!(in_place, [(value, unit.to_string())], "{element}");
        assert_eq!(
            records(&spec_of(&format!("f = {element}"), "f")),
            in_place,
            "{element}"
        );
    }
}

#[test]
fn a_table_reads_the_case_of_its_axis_value_at_each_condition() {
    // The case whose key is the axis's value in 1 at the condition; and at
    // a value that it has no case of, which the checker refuses of every
    // test's sweep, refused here too, naming its keys.
    let tests = r#""t": test(
        conditions = sweep("case", q("0 1"), q("1 1")),
        expect = [at_most(limit, q("10 V"), label = "x")],
    ),"#;
    let spec = format!(
        "limit = {{0: q(\"1 V\"), 1: condition().vdd * 2}}[condition()[\"case\"]]\n{}",
        spec_text(tests)
    );
    let at = |case: f64| Condition {
        values: vec![("case".to_string(), case, "1".to_string())],
        ..Condition::default()
    };
    let found = recorded(&spec, &[at(0.0), at(1.0)]).expect("the spec checks");
    let values: Vec<(f64, &str)> = found
        .iter()
        .map(|recorded| {
            let measurement = &recorded.measurements[0];
            (measurement.value, measurement.unit.as_str())
        })
        .collect();
    let vdd = at(1.0).vdd(&pdk()).expect("a supply");
    assert_eq!(values, [(1.0, "V"), (vdd * 2.0, "V")]);
    let refused = recorded(&spec, &[at(2.0)]).expect("the spec checks");
    let error = refused[0]
        .errors
        .first()
        .map(|e| e.message.as_str())
        .expect("an error");
    assert!(
        error.contains("limit has no case of 2, its key's value here: its keys are 0, 1"),
        "{error}"
    );
    // A test that sweeps the axis to one of its keys checks, and reads that
    // case alone.
    let one = spec.replace(
        "sweep(\"case\", q(\"0 1\"), q(\"1 1\"))",
        "sweep(\"case\", q(\"1 1\"))",
    );
    assert_ne!(one, spec);
    let found = recorded(&one, &[at(1.0)]).expect("the spec checks");
    let measurement = &found[0].measurements[0];
    assert_eq!(
        (measurement.value, measurement.unit.as_str()),
        (vdd * 2.0, "V")
    );
}

#[test]
fn the_scope_reads_a_formula_as_an_expectation_does() {
    // The scope's evaluation, through which a bench's expressions and a
    // spec's hooks read, gives a formula's use what its expression in place
    // gives, a literal's too.
    let tests = r#""t": test(expect = [
        at_most(v * 2, v * 2, label = "v"),
        at_most(-level, -level, label = "level"),
    ]),"#;
    let spec = format!(
        "v = condition().vdd / 3\nlevel = q(\"10 dBm\")\n{}",
        spec_text(tests)
    );
    let loaded = loading(BENCH, &spec).expect("the spec checks");
    for at in conditions() {
        let values = Values::new(&loaded.spec_formulas, "test.spec");
        let none = Default::default();
        let scope = Scope {
            messages: &loaded.messages,
            condition: &at,
            vdd: at.vdd(&pdk()).expect("a supply"),
            local: &none,
            formulas: &values,
            block: None,
        };
        let value = |text: &str| {
            let expression = spec_format::model::Expression {
                text: text.to_string(),
                ..Default::default()
            };
            evaluated(&expression, &scope, "test.spec")
        };
        assert_eq!(value("v * 2"), value("condition().vdd / 3 * 2"));
        assert_eq!(value("-level"), value("-q(\"10 dBm\")"));
        assert!(value("-level").is_ok());
    }
}

// ---------------------------------------------------------------------------
// Expressions made at random.
// ---------------------------------------------------------------------------

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// Leaves of every kind that the evaluator tells apart: numbers, written
/// and of fields, quantities linear, of levels and of absolute
/// temperatures, and names of each.
const LEAVES: &[&str] = &[
    "2",
    "3",
    "0.5",
    "1.5",
    "pi()",
    "q(\"40 degC\")",
    "q(\"10 dBm\")",
    "q(\"3 dB\")",
    "q(\"10 K\")",
    "q(\"2 V\")",
    "q(\"1 mV\")",
    "q(\"50 %\")",
    "q(\"2 1\")",
    "q(\"1 uA\")",
    "p().bias_current",
    "p().ratio",
    "p().fraction",
    "r().load",
    "condition().vdd",
    "condition().temperature",
    "condition().supply_scale",
];

const UNITS: &[&str] = &[
    "\"K\"", "\"degC\"", "\"mV\"", "\"V\"", "\"1\"", "\"%\"", "\"dBm\"", "\"mW\"", "\"dB\"",
    "\"uA\"",
];

/// An expression's text, each composite part in parentheses, and the spans
/// of its parts, each a subexpression that a formula may bind.
fn made(random: &mut Random, depth: usize, text: &mut String, spans: &mut Vec<(usize, usize)>) {
    let start = text.len();
    if depth == 0 || random.below(10) < 3 {
        text.push_str(random.pick(LEAVES));
        spans.push((start, text.len()));
        return;
    }
    let mut part = |random: &mut Random, text: &mut String| made(random, depth - 1, text, spans);
    match random.below(8) {
        0..=2 => {
            text.push('(');
            part(random, text);
            text.push_str(random.pick(&[" + ", " - ", " * ", " / "]));
            part(random, text);
            text.push(')');
        }
        3 => {
            text.push('(');
            part(random, text);
            text.push_str(" ** ");
            // A written exponent, which a formula may bind alone, or one
            // computed.
            if random.below(2) == 0 {
                let exponent = random.pick(&["2", "3", "(1 / 2)", "(1 / 3)", "(-1)"]);
                let at = text.len();
                text.push_str(exponent);
                spans.push((at, text.len()));
            } else {
                part(random, text);
            }
            text.push(')');
        }
        4 => {
            text.push_str(random.pick(&["(-", "(+"]));
            part(random, text);
            text.push(')');
        }
        5 => {
            text.push_str(random.pick(&["abs(", "sqrt(", "exp(", "ln(", "log10("]));
            part(random, text);
            text.push(')');
        }
        6 => {
            text.push_str(random.pick(&["min(", "max("]));
            part(random, text);
            text.push_str(", ");
            part(random, text);
            text.push(')');
        }
        _ => {
            text.push_str("to(");
            part(random, text);
            text.push_str(", ");
            text.push_str(random.pick(UNITS));
            text.push(')');
        }
    }
    spans.push((start, text.len()));
}

/// How many expressions the test makes, each with a part bound to a
/// formula: each kind of leaf and operation hundreds of times.
const CASES: usize = 1000;

#[test]
fn a_part_of_any_expression_bound_to_a_formula_reads_as_it_does_in_place() {
    let mut random = Random(20_261_119);
    let mut fared = std::collections::BTreeMap::new();
    for _ in 0..CASES {
        let (mut text, mut spans) = (String::new(), Vec::new());
        made(&mut random, 3, &mut text, &mut spans);
        let (start, end) = spans[random.below(spans.len())];
        let inner = &text[start..end];
        let outer = format!("{}f{}", &text[..start], &text[end..]);
        let found = fares(&format!("f = {inner}"), &outer, &text);
        *fared.entry(format!("{found:?}")).or_insert(0) += 1;
    }
    // Many are refused both ways, of units that don't combine; at this
    // seed, of 1000, 433 record alike, 566 are refused both ways, and 1 is
    // refused as a formula's computed exponent of a dimensioned value. The
    // test fails where a literal's formula doesn't stand in its place, as
    // `-temp` of a formula of degC was refused. About 10 s at a load of 8,
    // each case's two specs read and checked once and evaluated at two
    // conditions: its own target's, runner_formulas_test (BUILD.bazel).
    let count = |name: &str| fared.get(name).copied().unwrap_or(0);
    assert!(count("Same") > CASES / 3, "{fared:?}");
    assert!(count("FormulaRefused") > 0, "{fared:?}");
}
