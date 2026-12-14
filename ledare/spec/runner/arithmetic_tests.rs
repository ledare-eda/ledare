// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checker and the run agree on a statistic's arithmetic
//! (decisions/specs.md, "A statistic's arithmetic is defined once, ..."):
//! every operation that the language writes of a statistic of each kind,
//! against every form of operand, is a derived value of the tests' own
//! block, which the checker types (`spec_format::check_derived`) and the
//! runner evaluates of three Monte Carlo samples (`Evaluation::derived`).
//! Each gives the same statistic, of one kind, difference, unit, place on
//! its samples' axis and, in dB, ratio, the same spelling where the checker
//! says that its unit is the run's and of one dimension and kind where it
//! doesn't, or refuses it in the same
//! words, the checker a value written in place at the value and anything
//! else at its node, where the run places each. So does a limit that holds
//! a guideline of each such statistic, and a reduction over the test's
//! conditions, of numbers a number. The checker knows the value of a number
//! or a quantity written in place alone, and the other operands here are of
//! figures that are positive, so that the run refuses nothing that the
//! checker doesn't. And every form of a value in dB, a word, a level,
//! arithmetic, a derived value, a reduction over a collection and over the
//! test's conditions and a member of several, is of one ratio to the
//! checker and to the run's record (decisions/specs.md, "A value in dB
//! carries the ratio that its word says it is of, ...").

use std::collections::BTreeMap;

use bounds::arithmetic::{Axis, Operand};
use quantity::evaluator::{Decibels, Ratio};
use spec_format::estimates::Found;
use spec_format::model::{Bench, Spec};
use spec_format::{Diagnostic, Schema, check_derived, check_typed, read_spec};

use crate::BlockUnderTest;
use crate::conditions::Condition;
use crate::evaluation::{DerivedCache, Evaluation, Figure};
use crate::figures::{ExpectedResults, Extracted};
use crate::report::Shard;
use crate::report_tests::{extracted, gains, simple_report, typed_report_of};
use crate::scope::Messages;
use crate::tests::{
    PARAMETERS, REQUIREMENTS, bench, block, descriptors, messages, no_formulas, pool, probe,
    spec_text,
};

/// The statistics of each kind, of the tests' Monte Carlo samples of the
/// tests' type, `gains`: an arithmetic spread and a mean, of a voltage, a
/// spread of a current and one of figures of no dimension, and a mean of
/// some; a mean of temperatures in degC, their spread in K and a difference
/// of their mean, in K; the geometric mean and spread of linear samples, of
/// samples in dB and of levels, whose mean is in their first's unit; and a
/// mean of samples in dB and a spread of samples whose unit has no
/// normative unit, which are refused.
const STATISTICS: &[&str] = &[
    "sigma(gains.errors[0])",
    "mean(gains.errors[0])",
    r#"sigma(gains.errors[0] * q("1 mA/V"))"#,
    "sigma(gains.gain)",
    "mean(gains.fraction)",
    r#"mean(condition().temperature + gains.errors[0] * q("1 K/V"))"#,
    r#"sigma(condition().temperature + gains.errors[0] * q("1 K/V"))"#,
    r#"(mean(condition().temperature + gains.errors[0] * q("1 K/V")) - q("25 degC"))"#,
    "geometric_mean(gains.errors[0])",
    "geometric_sigma(gains.errors[0])",
    "geometric_mean(amplitude_db(gains.gain))",
    "geometric_sigma(amplitude_db(gains.gain))",
    "geometric_sigma(power_db(gains.gain))",
    r#"geometric_mean(to(gains.errors[0], "dBV"))"#,
    r#"geometric_sigma(to(gains.errors[0], "dBV"))"#,
    "mean(amplitude_db(gains.gain))",
    r#"sigma(gains.fraction * q("1 g^34"))"#,
];

/// The operands beside a statistic: a number, a negative one, zero and a
/// field of a number's; a quantity of no dimension in `1` and in `%`, and
/// zero; one of the statistics' dimensions and of another, a negative one,
/// zero, a field's, and a field's of a current that its file states in
/// `uA` where its field is of `A`; a level, a value in dB, a temperature
/// and a difference of temperatures; and another statistic, of each kind,
/// through a derived value.
const OPERANDS: &[&str] = &[
    "2",
    "-2",
    "0",
    "p().fraction",
    r#"q("2 1")"#,
    r#"q("2 %")"#,
    r#"q("0 1")"#,
    r#"q("2 V")"#,
    r#"q("2 mV")"#,
    r#"q("2 A")"#,
    r#"q("-2 V")"#,
    r#"q("0 V")"#,
    "r().load",
    "p().bias_current",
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
    "mV", "V", "mA", "A", "1", "%", "K", "mK", "degC", "dBm", "dBV", "dB", "dB/K",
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
/// derived values are the other statistics and then `value`, `d`, which
/// `expect`, more expectations, may read; and the line that `d` stands on.
fn spec_of(value: &str, expect: &str) -> (String, u32) {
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
                at_most(other_factor ** 2, q("10 1"), label = "factor"),{expect}
            ],
        ),"#
    ));
    (text.clone(), line_of(&text, "d := "))
}

/// The line, from 1, of `text` that starts, but for its indent, with
/// `start`.
fn line_of(text: &str, start: &str) -> u32 {
    let line = text
        .lines()
        .position(|line| line.trim_start().starts_with(start))
        .expect("the line");
    u32::try_from(line + 1).expect("a short spec")
}

/// What a side says of an expression: the statistic that it gives, of its
/// kind, unit, difference, place on its samples' axis and, in dB, ratio,
/// and whether that unit is the run's, which the run's always is; or its
/// refusal's words.
#[derive(Debug)]
enum Said {
    Gives(Operand, String, bool, Axis, Ratio, bool),
    Refuses(String),
}

/// The fields that an operand reads whose file states another unit of
/// their dimension than the field's declared one, which the checker types
/// them in, each with that declared unit and the file's: so that the
/// checker knows their unit's dimension and kind alone.
const RESTATED: &[(&str, &str, &str)] = &[("p().bias_current", "A", "uA")];

/// The field of `RESTATED` that `value` reads, if any.
fn restated(value: &str) -> Option<(&'static str, &'static str)> {
    RESTATED
        .iter()
        .find(|(field, _, _)| value.contains(field))
        .map(|(_, declared, stated)| (*declared, *stated))
}

/// Whether the words `checker` and `run` say the same, byte for byte, but
/// where the value reads a field of `RESTATED`, `restated`, its declared
/// unit and the file's: each word the same, or the checker's the field's
/// declared unit where the run's is the file's, as a refusal names the
/// field's unit, before what ends the word.
fn same_words(checker: &str, run: &str, restated: Option<(&str, &str)>) -> bool {
    if checker == run {
        return true;
    }
    let Some((declared, stated)) = restated else {
        return false;
    };
    let (a, b): (Vec<&str>, Vec<&str>) = (checker.split(' ').collect(), run.split(' ').collect());
    a.len() == b.len()
        && a.iter().zip(&b).all(|(a, b)| {
            a == b || {
                let ends = a.trim_start_matches(declared);
                a.starts_with(declared)
                    && ends.chars().all(|c| matches!(c, ',' | ':' | ';'))
                    && *b == format!("{stated}{ends}")
            }
        })
}

impl Said {
    /// Whether `self`, the checker's, of a value that reads a field of
    /// `RESTATED`, `restated`, if any, says what `run`, the run's, says: the
    /// same refusal (`same_words`); or a statistic of one kind, difference,
    /// place on its samples' axis and ratio and of the run's unit, its
    /// spelling, which, where the
    /// checker's isn't exact and the value reads a field restated, may
    /// differ in it alone, of its dimension and kind.
    fn agrees(&self, run: &Said, restated: Option<(&str, &str)>) -> bool {
        match (self, run) {
            (Said::Refuses(a), Said::Refuses(b)) => same_words(a, b, restated),
            (
                Said::Gives(kind, unit, difference, axis, ratio, exact),
                Said::Gives(of, its, differs, stands, said, _),
            ) => {
                kind == of
                    && difference == differs
                    && axis == stands
                    && ratio == said
                    && (unit == its
                        || (!exact
                            && restated.is_some()
                            && bounds::converts_within_kind(unit, its) == Ok(true)))
            }
            _ => false,
        }
    }
}

/// What the checker types each test's derived value as, by the test's
/// name and the value's.
type Derived = BTreeMap<(String, String), Found>;

/// The checker's diagnostics of `spec` on `line`, but that `d` is read
/// nowhere, each with its column; and what it types the test's derived
/// values as. It holds that no other line has one.
fn diagnosed(
    schema: &Schema,
    bench: &Bench,
    spec: &Spec,
    line: u32,
) -> (Vec<(u32, String)>, Derived) {
    let (diagnostics, derived) = check_derived(bench, spec, schema);
    // That `d` is read nowhere, which no test reads, says nothing of it.
    let said: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|diagnostic| {
            !diagnostic
                .message
                .starts_with("the derived value d of test")
        })
        .collect();
    let others: Vec<&&Diagnostic> = said
        .iter()
        .filter(|diagnostic| diagnostic.at.is_none_or(|at| at.line != line))
        .collect();
    assert_eq!(others, Vec::<&&Diagnostic>::new(), "{spec:?}");
    let on_line = said
        .iter()
        .filter_map(|diagnostic| {
            diagnostic
                .at
                .map(|at| (at.column, diagnostic.message.clone()))
        })
        .collect();
    (on_line, derived)
}

/// What the checker says of `d`: its diagnostic on `d`'s line, or what it
/// types it as.
fn checked(schema: &Schema, bench: &Bench, spec: &Spec, line: u32) -> Said {
    let (on_line, derived) = diagnosed(schema, bench, spec, line);
    match on_line.as_slice() {
        [] => {
            let found = &derived[&("mismatch".to_string(), "d".to_string())];
            Said::Gives(
                found.typed.operand,
                found.typed.unit.clone(),
                found.typed.difference,
                found.typed.axis,
                found.typed.ratio,
                found.exact,
            )
        }
        [(_, one)] => Said::Refuses(one.clone()),
        more => Said::Refuses(format!("{} refusals: {more:?}", more.len())),
    }
}

/// A runner's error, `test.spec:<line>:<column>: <words>`, as its place and
/// its words.
fn placed(why: &str) -> (Option<(u32, u32)>, String) {
    let mut parts = why.splitn(4, ':');
    let (_, line, column, words) = (parts.next(), parts.next(), parts.next(), parts.next());
    match (
        line.and_then(|line| line.parse().ok()),
        column.and_then(|column| column.parse().ok()),
        words,
    ) {
        (Some(line), Some(column), Some(words)) => {
            (Some((line, column)), words.trim_start().to_string())
        }
        _ => (None, why.to_string()),
    }
}

/// What the run says of `d`, the test's derived value at `index`: the
/// statistic that it evaluates, or its refusal's words, and its place.
fn evaluated(evaluation: &Evaluation, spec: &Spec, index: usize) -> (Said, Option<(u32, u32)>) {
    let test = &spec.tests[0];
    let mut cache = DerivedCache::new(test.derived.len());
    let said = match evaluation.derived(test, 0, &Condition::default(), 1.8, index, &mut cache) {
        Ok(Figure::Estimate(estimate)) => Said::Gives(
            estimate.operand(),
            estimate.0.unit.clone(),
            estimate.0.difference,
            estimate.axis(),
            estimate.ratio(),
            true,
        ),
        Ok(Figure::Quantity(value)) => Said::Gives(
            Operand::Quantity,
            value.unit,
            false,
            Axis::Off,
            value.ratio,
            true,
        ),
        Ok(Figure::Number(_)) => Said::Gives(
            Operand::Number,
            "1".to_string(),
            false,
            Axis::Off,
            Ratio::Unsaid,
            true,
        ),
        Err(why) => {
            let (at, words) = placed(&why);
            return (Said::Refuses(words), at);
        }
    };
    (said, None)
}

/// The tests' fixture, once: the checker's schema, the bench, and the
/// run's evaluation of the samples' extractions, the same of every
/// expression, which reads the same measure.
struct Fixture {
    schema: Schema,
    bench: Bench,
    messages: Messages,
    block: BlockUnderTest,
    formulas: spec_format::Formulas,
    extracted: Extracted,
    d: usize,
}

impl Fixture {
    fn new() -> Fixture {
        let pool = pool();
        let schema = Schema::new(
            descriptors(),
            PARAMETERS,
            REQUIREMENTS,
            "ledare.Condition",
            vec![probe(false)],
            &["inp", "out", "vdd", "vss"].map(String::from),
        )
        .expect("the runner tests' schema");
        let bench = bench();
        let (base, _) = spec_of("sigma(gains.gain)", "");
        let base = read_spec(&base).expect("the spec reads");
        let expected = ExpectedResults::new(&base, &bench, &[probe(false)]);
        let extracted = Extracted::new(pool.clone(), &expected, &extracted(&pool, &gains()))
            .expect("extractions");
        let d = base.tests[0]
            .derived
            .iter()
            .position(|entry| entry.name == "d")
            .expect("d");
        Fixture {
            schema,
            bench,
            messages: messages(&pool),
            block: block(),
            formulas: no_formulas(),
            extracted,
            d,
        }
    }

    fn evaluation(&self) -> Evaluation<'_> {
        Evaluation {
            spec_file: "test.spec",
            formulas: &self.formulas,
            messages: &self.messages,
            block: &self.block,
            extracted: &self.extracted,
            typed: &crate::evaluation::UNTYPED,
        }
    }

    /// What the checker and the run say of `value` as `d`.
    fn said(&self, value: &str) -> (Said, Said) {
        let (text, line) = spec_of(value, "");
        let spec = read_spec(&text).expect("the spec reads");
        let checker = checked(&self.schema, &self.bench, &spec, line);
        let (run, _) = evaluated(&self.evaluation(), &spec, self.d);
        (checker, run)
    }
}

/// Every operation of a statistic of each kind with every operand, through
/// the checker and through the run: each gives the same statistic, or
/// refuses it in the same words. The checker's and the run's disagreements
/// before the one definition, each of which this holds, were a spread
/// shifted, held as one by the checker; a difference in `K` added to a mean
/// in degC on its left, which the checker refused; a statistic converted to
/// a level, which the checker took; a spread of temperatures in `degC`,
/// which the checker typed in `degC`; a difference plus a temperature,
/// which the checker typed as a temperature; and a divisor of zero written
/// in place, which the checker took.
#[test]
fn the_checker_and_the_run_agree_on_a_statistics_arithmetic() {
    let fixture = Fixture::new();
    let mut disagree: Vec<String> = Vec::new();
    let mut said: BTreeMap<&str, usize> = BTreeMap::new();
    let mut stands: BTreeMap<String, usize> = BTreeMap::new();
    let mut ratios: BTreeMap<String, usize> = BTreeMap::new();
    for statistic in STATISTICS {
        for value in expressions(statistic) {
            let (checker, run) = fixture.said(&value);
            let answer = match &checker {
                Said::Gives(.., true) => "gives exactly",
                Said::Gives(..) => "gives a dimension",
                Said::Refuses(words) if words == "float division by zero" => "divides by zero",
                Said::Refuses(_) => "refuses",
            };
            *said.entry(answer).or_default() += 1;
            if let Said::Gives(_, _, _, axis, ratio, _) = &checker {
                *stands.entry(format!("{axis:?}")).or_default() += 1;
                *ratios.entry(format!("{ratio:?}")).or_default() += 1;
            }
            if !checker.agrees(&run, restated(&value)) {
                disagree.push(format!(
                    "{value}\n  checker: {checker:?}\n  run:     {run:?}"
                ));
            }
        }
    }
    assert_eq!(disagree, Vec::<String>::new(), "{}", disagree.join("\n"));
    // Each answer is exercised, so that a fixture that refused everything,
    // or typed nothing exactly, agreed by accident.
    for (answer, least) in [
        ("gives exactly", 200),
        ("gives a dimension", 4),
        ("divides by zero", 10),
        ("refuses", 200),
    ] {
        assert!(
            said.get(answer).copied().unwrap_or(0) >= least,
            "{answer}: {said:?}"
        );
    }
    // And each place on the samples' axis, so that two sides that put
    // every statistic off it agreed by accident.
    for axis in [
        Axis::Off,
        Axis::Point,
        Axis::Mirrored,
        Axis::Distance,
        Axis::Factor,
    ] {
        assert!(
            stands.get(&format!("{axis:?}")).copied().unwrap_or(0) >= 2,
            "{axis:?}: {stands:?}"
        );
    }
    // And each ratio of a statistic in dB, its samples', which a power
    // keeps, so that two sides that said none agreed by accident.
    for ratio in [
        Ratio::Unsaid,
        Ratio::Of(Decibels::Amplitude),
        Ratio::Of(Decibels::Power),
    ] {
        assert!(
            ratios.get(&format!("{ratio:?}")).copied().unwrap_or(0) >= 2,
            "{ratio:?}: {ratios:?}"
        );
    }
}

/// A limit that holds a guideline of the PDK's, of a statistic of each kind
/// as it stands, scaled, its absolute value, converted and shifted: the
/// checker and the run hold it alike, by its kind (`arithmetic::holds`), or
/// refuse it in the same words.
#[test]
fn the_checker_and_the_run_agree_on_what_holds_a_guideline() {
    let fixture = Fixture::new();
    let forms = [
        "{}",
        "2 * ({})",
        "abs({})",
        r#"to({}, "%")"#,
        r#"{} - q("1 mV")"#,
        r#"{} - q("1 mK")"#,
        r#"{} - q("1 uA")"#,
        "{} - 0.001",
    ];
    let mut disagree: Vec<String> = Vec::new();
    let mut said: BTreeMap<&str, usize> = BTreeMap::new();
    for statistic in STATISTICS {
        for form in forms {
            let value = form.replace("{}", statistic);
            // Of a value that both take, which the arithmetic's own test
            // holds otherwise.
            let (Said::Gives(..), Said::Gives(_, unit, ..)) = fixture.said(&value) else {
                continue;
            };
            for guideline in ["RESISTOR_SIZE", "SUPPLY_WIRING"] {
                let expect = format!(
                    "\n                at_most(d, q(\"1e9 {unit}\"), label = \"held\", holds = \"{guideline}\"),"
                );
                let (text, _) = spec_of(&value, &expect);
                let spec = read_spec(&text).expect("the spec reads");
                let line = line_of(&text, "at_most(d,");
                let (on_line, _) = diagnosed(&fixture.schema, &fixture.bench, &spec, line);
                let checker = match on_line.as_slice() {
                    [] => None,
                    [(_, one)] => Some(one.clone()),
                    more => Some(format!("{} refusals: {more:?}", more.len())),
                };
                let recorded =
                    fixture
                        .evaluation()
                        .test(&spec.tests[0], 0, &Condition::default(), 1.8);
                let run = recorded.error.map(|why| placed(&why).1);
                let answer = if checker.is_some() { "refused" } else { "held" };
                *said.entry(answer).or_default() += 1;
                if checker != run {
                    disagree.push(format!(
                        "{value}, holds {guideline}\n  checker: {checker:?}\n  run:     {run:?}"
                    ));
                }
            }
        }
    }
    assert_eq!(disagree, Vec::<String>::new(), "{}", disagree.join("\n"));
    assert!(
        said.get("held").copied().unwrap_or(0) >= 10
            && said.get("refused").copied().unwrap_or(0) >= 10,
        "{said:?}"
    );
}

/// A reduction over the test's conditions is a number to the checker where
/// the run reduces numbers to a number, its record's unit empty, and a
/// quantity in its unit where the run's is one.
#[test]
fn the_checker_and_the_run_agree_on_what_a_reduction_over_conditions_is() {
    let tests = r#"
        "response": test(
            conditions = corners("tt", "ss") * supplies(1.0, 1.1, 1.2),
            measures = [gain := bench().gain],
            derived = [
                scale := greatest(condition().supply_scale, over = "supply"),
                swing := peak_to_peak(condition().supply_scale, over = "supply"),
                most := greatest(gain.gain, over = "supply", per = "corner"),
            ],
            expect = [
                at_most(scale, 2, label = "scale"),
                at_most(swing, 1, label = "swing"),
                at_most(most, q("10 V/V"), label = "most"),
            ],
        ),
"#;
    let fixture = Fixture::new();
    let spec = read_spec(&spec_text(tests)).expect("the spec reads");
    let (diagnostics, derived) = check_derived(&fixture.bench, &spec, &fixture.schema);
    assert_eq!(diagnostics, Vec::new());
    let report = simple_report(tests, &extracted(&pool(), &gains()));
    assert_eq!(report.errors, Vec::new());
    for name in ["scale", "swing", "most"] {
        let found = &derived[&("response".to_string(), name.to_string())];
        let recorded: Vec<(Operand, String)> = report
            .measurements
            .iter()
            .flat_map(|m| m.group.reductions.iter())
            .filter(|reduction| reduction.derived == name)
            .map(|reduction| {
                if reduction.unit.is_empty() {
                    (Operand::Number, "1".to_string())
                } else {
                    (Operand::Quantity, reduction.unit.clone())
                }
            })
            .collect();
        assert!(!recorded.is_empty(), "{name}: {:?}", report.measurements);
        for run in recorded {
            assert_eq!(
                (found.typed.operand, found.typed.unit.clone()),
                run,
                "{name}"
            );
        }
    }
}

/// Where each refusal stands: the checker places one that a value written
/// in place makes at the value, and any other at its node, where the run
/// places every one, in the same words.
#[test]
fn a_refusal_of_a_written_value_stands_at_the_value() {
    let fixture = Fixture::new();
    for (value, at_value) in [
        ("sigma(gains.errors[0]) * -2", Some("-2")),
        ("sigma(gains.errors[0]) / 0", Some("0")),
        (r#"sigma(gains.errors[0]) / q("0 V")"#, Some(r#"q("0 V")"#)),
        ("geometric_sigma(gains.errors[0]) ** -1", Some("-1")),
        (r#"sigma(gains.errors[0]) * q("3 dB")"#, None),
        ("-sigma(gains.errors[0])", None),
    ] {
        let (text, line) = spec_of(value, "");
        let spec = read_spec(&text).expect("the spec reads");
        let row = text
            .lines()
            .nth(usize::try_from(line - 1).expect("a line"))
            .expect("d's line");
        let node = u32::try_from(row.find(value).expect("the value") + 1).expect("a column");
        let (on_line, _) = diagnosed(&fixture.schema, &fixture.bench, &spec, line);
        let [(column, words)] = on_line.as_slice() else {
            panic!("{value}: one refusal, not {on_line:?}");
        };
        let expected = match at_value {
            Some(written) => {
                let offset = value.rfind(written).expect("the written value");
                node + u32::try_from(offset).expect("a column")
            }
            None => node,
        };
        assert_eq!(*column, expected, "{value}: {words}");
        let (run, at) = evaluated(&fixture.evaluation(), &spec, fixture.d);
        assert!(
            matches!(&run, Said::Refuses(run) if run == words),
            "{value}: {run:?}"
        );
        assert_eq!(at, Some((line, node)), "{value}");
    }
}

/// What the checker knows of a statistic's unit, case by case: the run's
/// own spelling where what the unit is made of is (`Found::exact`), as a
/// ratio over a divisor of its own dimension is in `1` whatever the
/// divisor's spelling, and a statistic of samples that read a restated field
/// is in their normative unit; else of its dimension and kind, as a
/// quotient by a field stated in `uA` where it is declared in `A`.
#[test]
fn the_checker_knows_a_units_spelling_where_it_is_the_runs() {
    let fixture = Fixture::new();
    for (value, exact, checker_unit, run_unit) in [
        (
            r#"sigma(gains.errors[0] * q("1 mA/V")) / p().bias_current"#,
            true,
            "1",
            "1",
        ),
        (
            "sigma(gains.errors[0]) / p().bias_current",
            false,
            "V/A",
            "V/uA",
        ),
        (
            "mean(gains.errors[0]) * p().bias_current",
            false,
            "V*A",
            "V*uA",
        ),
        (
            r#"to(sigma(gains.errors[0]) * p().bias_current, "mW")"#,
            true,
            "mW",
            "mW",
        ),
        (
            r#"sigma(gains.errors[0] * q("1 mA/V")) + p().bias_current"#,
            true,
            "A",
            "A",
        ),
        (
            r#"mean(gains.errors[0] * p().bias_current / q("1 V"))"#,
            true,
            "A",
            "A",
        ),
        (r#"sigma(gains.errors[0]) / q("2 mV")"#, true, "1", "1"),
        ("mean(gains.errors[0]) * r().load", false, "V*F", "V*F"),
        (
            r#"geometric_mean(to(gains.errors[0], "dBV"))"#,
            true,
            "dBV",
            "dBV",
        ),
        ("geometric_sigma(gains.errors[0]) ** 2", true, "1", "1"),
        ("geometric_mean(amplitude_db(gains.gain))", true, "dB", "dB"),
    ] {
        let (checker, run) = fixture.said(value);
        assert!(
            matches!(&checker, Said::Gives(_, unit, _, _, _, found) if unit == checker_unit && *found == exact),
            "{value}: {checker:?}"
        );
        assert!(
            matches!(&run, Said::Gives(_, unit, ..) if unit == run_unit),
            "{value}: {run:?}"
        );
    }
}

/// A member of `each({...})` that can't hold its limit's guideline is
/// refused by the checker and the run alike, named by its key in the label,
/// `held_b` of `held_{}`, each member held in its own unit.
#[test]
fn a_keyed_members_guideline_is_named_by_its_key() {
    let fixture = Fixture::new();
    for (entries, limit, guideline, refused) in [
        (
            r#"{"a": 3 * sigma(gains.errors[0]), "b": mean(gains.errors[0])}"#,
            "1e9 V",
            "RESISTOR_SIZE",
            Some("held_b holds resistors' size"),
        ),
        (
            r#"{"a": sigma(gains.gain), "b": geometric_sigma(gains.errors[0])}"#,
            "1e9 1",
            "RESISTOR_SIZE",
            Some("held_b holds RESISTOR_SIZE, and a geometric spread"),
        ),
        (
            r#"{"a": mean(gains.errors[0]), "b": to(mean(gains.errors[0]), "mV")}"#,
            "1e9 V",
            "SUPPLY_WIRING",
            None,
        ),
        (
            r#"{"a": to(mean(gains.fraction), "%"), "b": mean(gains.fraction)}"#,
            "1e9 1",
            "SUPPLY_WIRING",
            Some(
                "held_a holds a supply's wiring, which only a drop of a supply or ground holds, in V, and this is in %",
            ),
        ),
    ] {
        let expect = format!(
            "\n                at_most(each({entries}), q(\"{limit}\"), label = \"held_{{}}\", holds = \"{guideline}\"),"
        );
        let (text, _) = spec_of("sigma(gains.gain)", &expect);
        let spec = read_spec(&text).expect("the spec reads");
        let line = line_of(&text, "at_most(each(");
        let (on_line, _) = diagnosed(&fixture.schema, &fixture.bench, &spec, line);
        let checker = match on_line.as_slice() {
            [] => None,
            [(_, one)] => Some(one.clone()),
            more => panic!("{entries}: one refusal, not {more:?}"),
        };
        let recorded = fixture
            .evaluation()
            .test(&spec.tests[0], 0, &Condition::default(), 1.8);
        let run = recorded.error.map(|why| placed(&why).1);
        assert_eq!(checker, run, "{entries}");
        match refused {
            Some(words) => assert!(
                checker
                    .as_deref()
                    .is_some_and(|found| found.starts_with(words)),
                "{entries}: {checker:?}"
            ),
            None => assert_eq!(checker, None, "{entries}"),
        }
    }
}

/// A refusal of a value that reads a restated field may name its declared
/// unit where the run names the file's, and differ in nothing else: not in
/// the statistic's own unit beside it, nor at a word that is no unit of the
/// field's.
#[test]
fn a_restated_fields_unit_alone_may_differ_in_a_refusal() {
    let restated = Some(("A", "uA"));
    let words = |statistic: &str, field: &str| {
        format!(
            "an estimate in {statistic}, a difference, shifts by a difference of its unit, in \
             {statistic}, not by a value in {field}"
        )
    };
    assert!(same_words(&words("V", "A"), &words("V", "uA"), restated));
    assert!(!same_words(&words("mV", "A"), &words("V", "uA"), restated));
    assert!(!same_words(&words("V", "A"), &words("V", "mA"), restated));
    assert!(!same_words(&words("V", "A"), &words("V", "uA"), None));
    assert!(same_words("in A, as", "in uA, as", restated));
    assert!(!same_words("in V*A", "in V*uA", restated));
}

/// Each form of a value in dB or a level that a test's derived value is,
/// with the ratio that it is of, by its name: a word's; a literal's,
/// none; a literal beside a word, the word's; arithmetic of one word, its
/// ratio, and of two, neither; an order, a power, a square root and a
/// conversion of one, its; an alias; a level's, by its unit, and two
/// levels' ratio; a reduction across a collection; a reduction over the
/// test's conditions, of a word and of levels, and arithmetic of those; and
/// a ratio back from dB, none. Each is held by an expectation of its own
/// name, in its unit.
const DECIBEL_FORMS: &[(&str, &str, &str, Ratio)] = &[
    (
        "amp",
        "amplitude_db(gain.gain)",
        "dB",
        Ratio::Of(Decibels::Amplitude),
    ),
    (
        "pow",
        "power_db(gain.gain)",
        "dB",
        Ratio::Of(Decibels::Power),
    ),
    ("literal", r#"q("3 dB")"#, "dB", Ratio::Unsaid),
    (
        "down",
        r#"amp / q("3 dB")"#,
        "dB",
        Ratio::Of(Decibels::Amplitude),
    ),
    ("same", "pow * pow", "dB", Ratio::Of(Decibels::Power)),
    ("cross", "amp * pow", "dB", Ratio::Conflict),
    ("left", "(amp * pow) * pow", "dB", Ratio::Conflict),
    ("right", "amp * (pow * pow)", "dB", Ratio::Conflict),
    (
        "nested",
        r#"max(max(amp, pow), pow)"#,
        "dB",
        Ratio::Conflict,
    ),
    ("crossed_alias", "cross", "dB", Ratio::Conflict),
    (
        "crossed_floor",
        r#"max(cross, q("-100 dB"))"#,
        "dB",
        Ratio::Conflict,
    ),
    (
        "floor",
        r#"max(pow, q("-100 dB"))"#,
        "dB",
        Ratio::Of(Decibels::Power),
    ),
    ("squared", "amp ** 2", "dB", Ratio::Of(Decibels::Amplitude)),
    ("root", "sqrt(pow)", "dB", Ratio::Of(Decibels::Power)),
    (
        "stated",
        r#"to(pow, "dB")"#,
        "dB",
        Ratio::Of(Decibels::Power),
    ),
    ("alias", "amp", "dB", Ratio::Of(Decibels::Amplitude)),
    (
        "level",
        r#"to(gain.levels["tail"], "dBV")"#,
        "dBV",
        Ratio::Of(Decibels::Amplitude),
    ),
    (
        "relative",
        r#"level / to(gain.levels["ref"], "dBV")"#,
        "dB",
        Ratio::Of(Decibels::Amplitude),
    ),
    (
        "power",
        r#"to(gain.levels["tail"] * gain.levels["ref"] / q("1 ohm"), "dBm")"#,
        "dBm",
        Ratio::Of(Decibels::Power),
    ),
    (
        "widest",
        "greatest(power_db(gain.fractions))",
        "dB",
        Ratio::Of(Decibels::Power),
    ),
    (
        "ratio",
        "greatest_to_least_ratio(amplitude_db(gain.fractions))",
        "dB",
        Ratio::Of(Decibels::Amplitude),
    ),
    (
        "levels_ratio",
        r#"greatest_to_least_ratio(to(gain.levels, "dBV"))"#,
        "dB",
        Ratio::Of(Decibels::Amplitude),
    ),
    (
        "top",
        r#"greatest(power_db(gain.gain), over = "temperature", per = ["corner", "supply"])"#,
        "dB",
        Ratio::Of(Decibels::Power),
    ),
    (
        "spread",
        r#"greatest_to_least_ratio(power_db(gain.gain), over = "temperature", per = ["corner", "supply"])"#,
        "dB",
        Ratio::Of(Decibels::Power),
    ),
    (
        "level_spread",
        r#"greatest_to_least_ratio(to(gain.levels["tail"], "dBV"), over = "temperature", per = ["corner", "supply"])"#,
        "dB",
        Ratio::Of(Decibels::Amplitude),
    ),
    (
        "least_power",
        r#"least(to(gain.levels["tail"] * gain.levels["ref"] / q("1 ohm"), "dBm"), over = "temperature", per = ["corner", "supply"])"#,
        "dBm",
        Ratio::Of(Decibels::Power),
    ),
    (
        "top_twice",
        "top * spread",
        "dB",
        Ratio::Of(Decibels::Power),
    ),
    ("mixed", "top * level_spread", "dB", Ratio::Conflict),
    ("ratio_back", "amplitude_ratio(pow)", "1", Ratio::Unsaid),
];

/// The tables over the axis `mode` and the dicts by key of a spec in dB:
/// a table of a literal and a word, of two words that disagree, of one word
/// twice and of literals, and a table whose one case reads another table,
/// `split`, at the mode that chooses its amplitude's case alone; and a dict
/// of two words that disagree beside a literal, and one of one word beside
/// a literal.
const DECIBEL_FORMULAS: &str = r#"
cal = {0: q("0 dB"), 1: amplitude_db(2)}[condition()["mode"]]
split = {0: amplitude_db(2), 1: power_db(2)}[condition()["mode"]]
powers = {0: power_db(2), 1: power_db(3)}[condition()["mode"]]
quiet = {0: q("0 dB"), 1: q("1 dB")}[condition()["mode"]]
deep = {0: split, 1: amplitude_db(3)}[condition()["mode"]]
weights = {"tail": amplitude_db(2), "ref": q("0 dB"), "ibias": power_db(2)}
amps = {"tail": amplitude_db(2), "ref": q("0 dB"), "ibias": amplitude_db(3)}
"#;

/// The forms of a read of a table or a dict by key, of the test `moded`,
/// at each value of its axis `mode`, as `DECIBEL_FORMS`: each read is of
/// what the table's cases or the dict's entries say together, whatever case
/// a condition chooses, so that the checker and the run say one ratio at
/// every condition; a literal beside a word is the word's, and a case of
/// one word beside a case of another a conflict. So a table typed whole errs
/// towards saying no ratio, never a wrong one: `deep`'s every reachable
/// value is an amplitude's, its case 0 reading `split` at mode 0 alone, yet
/// it reads as `split`'s conflict, of a case that no condition reaches; and
/// `cal`'s literal, at mode 0, takes its sibling's word, as a literal beside
/// a word does.
const TABLE_FORMS: &[(&str, &str, &str, Ratio)] = &[
    ("table", "cal", "dB", Ratio::Of(Decibels::Amplitude)),
    ("deep_read", "deep", "dB", Ratio::Conflict),
    (
        "deep_word",
        "deep * amplitude_db(gain.gain)",
        "dB",
        Ratio::Conflict,
    ),
    ("scaled", "power_db(gain.gain) * cal", "dB", Ratio::Conflict),
    (
        "of_one",
        "amplitude_db(gain.gain) * cal",
        "dB",
        Ratio::Of(Decibels::Amplitude),
    ),
    ("split_read", "split", "dB", Ratio::Conflict),
    (
        "split_floor",
        r#"max(split, q("-100 dB"))"#,
        "dB",
        Ratio::Conflict,
    ),
    (
        "agreeing",
        "powers * power_db(gain.gain)",
        "dB",
        Ratio::Of(Decibels::Power),
    ),
    ("quiet_read", "quiet", "dB", Ratio::Unsaid),
    (
        "quiet_word",
        "quiet * amplitude_db(gain.gain)",
        "dB",
        Ratio::Of(Decibels::Amplitude),
    ),
    (
        "weighted",
        r#"greatest(amplitude_db(gain.levels / q("1 V")) * weights)"#,
        "dB",
        Ratio::Conflict,
    ),
    (
        "amped",
        r#"greatest(amplitude_db(gain.levels / q("1 V")) * amps)"#,
        "dB",
        Ratio::Of(Decibels::Amplitude),
    ),
];

/// The spec of `DECIBEL_FORMS`, of the test `response` at each corner and
/// temperature, with three expectations of several: each of a dict of two
/// words, each of a collection's levels and the worst of a collection's
/// figures in dB; and of `TABLE_FORMS`, of the test `moded` at each value
/// of its axis `mode`, with each of a collection weighed by each dict, the
/// spec's formulas `DECIBEL_FORMULAS`: its tests.
fn decibel_tests() -> String {
    let derived: Vec<String> = DECIBEL_FORMS
        .iter()
        .map(|(name, value, _, _)| format!("{name} := {value},"))
        .collect();
    let expect: Vec<String> = DECIBEL_FORMS
        .iter()
        .map(|(name, _, unit, _)| {
            format!(r#"at_most({name}, q("1000 {unit}"), label = "{name}"),"#)
        })
        .collect();
    let tables: Vec<String> = TABLE_FORMS
        .iter()
        .map(|(name, value, _, _)| format!("{name} := {value},"))
        .collect();
    let held: Vec<String> = TABLE_FORMS
        .iter()
        .map(|(name, _, unit, _)| {
            format!(r#"at_most({name}, q("1000 {unit}"), label = "{name}"),"#)
        })
        .collect();
    format!(
        r#"
        "response": test(
            conditions = corners("tt", "ss") * temperatures(-40, 27, 125) * supplies(1.0),
            measures = [gain := bench().gain],
            derived = [
                {}
            ],
            expect = [
                {}
                at_most(each({{"a": amplitude_db(gain.gain), "p": power_db(gain.gain), "q": q("1 dB")}}), q("1000 dB"), label = "each_{{}}"),
                at_most(each(to(gain.levels, "dBV")), q("1000 dBV"), label = "levels_{{}}"),
                at_most(worst(power_db(gain.fractions)), q("1000 dB"), label = "worst"),
                at_most(greatest_to_least_ratio(amplitude_db(gain.gain), over = "temperature", per = ["corner", "supply"]), q("1000 dB"), label = "inline"),
            ],
        ),
        "moded": test(
            conditions = sweep("mode", q("0 1"), q("1 1")),
            measures = [gain := bench().gain],
            derived = [
                {}
            ],
            expect = [
                {}
                at_most(each(amplitude_db(gain.levels / q("1 V")) * weights), q("1000 dB"), label = "weights_{{}}"),
                at_most(each(amplitude_db(gain.levels / q("1 V")) * amps), q("1000 dB"), label = "amps_{{}}"),
            ],
        ),
"#,
        derived.join("\n                "),
        expect.join("\n                "),
        tables.join("\n                "),
        held.join("\n                ")
    )
}

/// The checker's typing and the run's record of each form of a value in dB
/// say one ratio (`DECIBEL_FORMS`, `TABLE_FORMS`), and the right one: each
/// derived value's as the checker types it is the one that the run, of a
/// spec that the checker typed, as a check runs one, records of every
/// measurement of it, at each condition and at each group of them, a read
/// of a table at each of its cases too; and each expectation of several
/// records each member's own, a dict's read at each of its keys what its
/// entries say together.
#[test]
fn the_checker_and_the_run_agree_on_the_ratio_of_a_value_in_db() {
    use measurement_rust_proto::ledare::Measurement;
    let fixture = Fixture::new();
    let tests = decibel_tests();
    let spec =
        read_spec(&format!("{DECIBEL_FORMULAS}{}", spec_text(&tests))).expect("the spec reads");
    let (diagnostics, derived) = check_derived(&fixture.bench, &spec, &fixture.schema);
    assert_eq!(diagnostics, Vec::new());
    let (_, typed) = check_typed(&fixture.bench, &spec, &fixture.schema);
    // Gains of 10 to 10.2, by condition, and of 2 and 3 at each mode.
    let gains: BTreeMap<String, f64> = [10.012, 10.006, 10.0, 10.0, 10.1, 10.2]
        .into_iter()
        .enumerate()
        .map(|(index, gain)| (format!("response/{index}/gain/0"), gain))
        .chain(
            [2.0, 3.0]
                .into_iter()
                .enumerate()
                .map(|(index, gain)| (format!("moded/{index}/gain/0"), gain)),
        )
        .collect();
    let report = typed_report_of(
        DECIBEL_FORMULAS,
        &tests,
        &[],
        &extracted(&crate::tests::pool(), &gains),
        Shard::WHOLE,
    );
    assert_eq!(report.errors, Vec::new());
    let recorded = |test: &str, label: &str| -> Vec<Ratio> {
        report
            .measurements
            .iter()
            .filter(|m: &&Measurement| m.test == format!("test_{test}") && m.label == label)
            .map(|m| expectations::estimates::ratio_of(&m.decibels))
            .collect()
    };
    let mut disagree = Vec::new();
    let forms = DECIBEL_FORMS
        .iter()
        .map(|form| ("response", form))
        .chain(TABLE_FORMS.iter().map(|form| ("moded", form)));
    // Each measured: of `moded`, at both of its modes, a table's read at
    // both of its cases.
    let measured = |test: &str, run: &[Ratio]| match test {
        "moded" => run.len() == 2,
        _ => !run.is_empty(),
    };
    for (test, (name, value, _, expected)) in forms {
        let checker = derived[&(test.to_string(), name.to_string())].typed.ratio;
        let run = recorded(test, name);
        if !measured(test, &run) || checker != *expected || run.iter().any(|said| said != expected)
        {
            disagree.push(format!(
                "{name} := {value}\n  expected: {expected:?}\n  checker:  {checker:?}\n  run:      {run:?}"
            ));
        }
    }
    // The checker's ratio of each table and dict, which the run takes.
    for (name, expected) in [
        ("cal", Ratio::Of(Decibels::Amplitude)),
        ("split", Ratio::Conflict),
        ("powers", Ratio::Of(Decibels::Power)),
        ("quiet", Ratio::Unsaid),
        ("deep", Ratio::Conflict),
        ("weights", Ratio::Conflict),
        ("amps", Ratio::Of(Decibels::Amplitude)),
    ] {
        assert_eq!(typed.ratios.get(name), Some(&expected), "{name}");
    }
    // The members of several, each its own word's, and each key of a dict's
    // read what the dict's entries say together.
    for (test, label, expected) in [
        ("response", "each_a", Ratio::Of(Decibels::Amplitude)),
        ("response", "each_p", Ratio::Of(Decibels::Power)),
        ("response", "each_q", Ratio::Unsaid),
        ("response", "levels_tail", Ratio::Of(Decibels::Amplitude)),
        ("response", "levels_ref", Ratio::Of(Decibels::Amplitude)),
        ("response", "worst", Ratio::Of(Decibels::Power)),
        ("response", "inline", Ratio::Of(Decibels::Amplitude)),
        ("moded", "weights_tail", Ratio::Conflict),
        ("moded", "weights_ref", Ratio::Conflict),
        ("moded", "weights_ibias", Ratio::Conflict),
        ("moded", "amps_tail", Ratio::Of(Decibels::Amplitude)),
        ("moded", "amps_ref", Ratio::Of(Decibels::Amplitude)),
        ("moded", "amps_ibias", Ratio::Of(Decibels::Amplitude)),
    ] {
        let run = recorded(test, label);
        if !measured(test, &run) || run.iter().any(|said| *said != expected) {
            disagree.push(format!(
                "{label}\n  expected: {expected:?}\n  run:      {run:?}"
            ));
        }
    }
    assert_eq!(disagree, Vec::<String>::new(), "{}", disagree.join("\n"));
}
