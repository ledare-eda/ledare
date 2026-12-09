// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tests of formulas (formulas.rs; decisions/specs.md, "A bench or a
//! spec binds formulas at its top, ..."): read at a file's top, before its
//! fixtures and its call; each rule of their names, their order, their kinds
//! and their uses refused at its place, in its words, of a file and of a
//! model edited as a proto; and their values evaluated once a condition,
//! the doubles of their expressions written in place.

use std::cell::Cell;
use std::collections::BTreeMap;

use quantity::evaluator::{Value, check, evaluate};

use crate::model::{Axis, Conditions, Expression, Formula, Reference, axis, formula};
use crate::tests::{BENCH, SPEC, diagnostics, replaced, schema};
use crate::{Evaluated, Formulas, Values, check as check_files, read_bench, read_spec};

/// `text` with each `(old, new)` of `edits` made once.
fn edited(text: &str, edits: &[(&str, &str)]) -> String {
    edits.iter().fold(text.to_string(), |text, (old, new)| {
        replaced(&text, old, new)
    })
}

/// The tests' bench, its top `formulas` and `edits` made.
fn bench_of(formulas: &str, edits: &[(&str, &str)]) -> String {
    edited(&format!("{formulas}{BENCH}"), edits)
}

/// The tests' spec, its top `formulas` and `edits` made.
fn spec_of(formulas: &str, edits: &[(&str, &str)]) -> String {
    edited(&format!("{formulas}{SPEC}"), edits)
}

/// `buffer`'s source of half the supply.
const VIN: &str = "\"VIN\": vsource(condition().vdd / 2, ac";

/// The bench with the half supply and a quarter of it as formulas, which
/// `buffer`'s source and `swing`'s fixture read.
fn halved() -> String {
    bench_of(
        "half = condition().vdd / 2\nquarter = half / 2\n\n",
        &[
            (VIN, "\"VIN\": vsource(half, ac"),
            (
                "biased, level = condition().vdd / 2",
                "biased, level = 2 * quarter",
            ),
        ],
    )
}

/// The spec with the reference and a product of conditions as formulas.
fn referenced() -> String {
    spec_of(
        "reference = condition().vdd / 2\npvt = corners(\"tt\", \"ss\") * temperatures(-40, 125)\n\n",
        &[
            (
                "corners(\"tt\", \"ss\") * temperatures(-40, 125) * supplies",
                "pvt * supplies",
            ),
            (
                "condition().vdd / 2, r().max_offset",
                "reference, r().max_offset",
            ),
        ],
    )
}

#[test]
fn a_file_binds_formulas_at_its_top_which_its_expressions_read() {
    assert_eq!(diagnostics(&halved(), &referenced()), Vec::<String>::new());
    let bench = read_bench(&halved()).expect("the bench reads");
    let names: Vec<&str> = bench.formulas.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["half", "quarter"]);
    let half = &bench.formulas[0];
    assert_eq!((half.place.line, half.place.column), (1, 1));
    let Some(formula::Value::Expression(value)) = &half.value else {
        panic!("half is a value");
    };
    assert_eq!(value.text, "condition().vdd / 2");
    assert_eq!((value.place.line, value.place.column), (1, 8));
    let spec = read_spec(&referenced()).expect("the spec reads");
    let Some(formula::Value::Conditions(pvt)) = &spec.formulas[1].value else {
        panic!("pvt is a product of conditions");
    };
    assert_eq!(pvt.axes.len(), 2);
    let Some(axis::Kind::Formula(named)) = &spec.tests[0].conditions[0].kind else {
        panic!("the test's conditions name pvt");
    };
    assert_eq!(named.name, "pvt");
    // A long formula, which the printer parenthesizes, reads as written.
    let long = spec_of(
        "reference = (\n    condition().vdd / 2\n    + condition().vdd / 2\n    - condition().vdd / 2\n)\n",
        &[(
            "condition().vdd / 2, r().max_offset",
            "reference, r().max_offset",
        )],
    );
    assert_eq!(diagnostics(BENCH, &long), Vec::<String>::new());
    let Some(formula::Value::Expression(value)) =
        &read_spec(&long).expect("reads").formulas[0].value
    else {
        panic!("a value");
    };
    assert_eq!((value.place.line, value.place.column), (2, 5));
}

#[test]
fn the_top_binds_formulas_then_fixtures_then_one_call() {
    // Formulas first, then fixtures.
    assert_eq!(
        diagnostics(
            &edited(
                BENCH,
                &[("biased = fixture(", "late = 1\n\nbiased = fixture(")]
            ),
            SPEC
        ),
        [
            "bench:23:1: late is a formula bound below a fixture: a bench binds its formulas first, then its fixtures, so bind it above buffer"
        ]
    );
    assert_eq!(
        diagnostics(&format!("{BENCH}\nlate = 1\n"), SPEC),
        ["bench:70:1: a formula is bound at the top of the file, above bench(...)"]
    );
    assert_eq!(
        diagnostics(BENCH, &format!("{SPEC}\nlate = 1\n")),
        ["spec:53:1: a formula is bound at the top of the file, above spec(...)"]
    );
    // A spec binds no fixture, and a bench no conditions.
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                "x = fixture(ground = \"vss\", elements = {\"DUT\": dut(at = (0, 0))})\n",
                &[]
            )
        ),
        [
            "spec:1:5: x is bound to fixture(...), which its bench binds: a spec binds formulas, as reference = condition().vdd / 2"
        ]
    );
    assert_eq!(
        diagnostics(
            &bench_of("pvt = corners() * temperatures(27)\n\n", &[]),
            SPEC
        ),
        [
            "bench:1:7: pvt binds conditions, which a bench has none of: a spec's tests read conditions"
        ]
    );
    // Each name bound once, a formula's and a fixture's.
    assert_eq!(
        diagnostics(&bench_of("half = 1\nhalf = 2\n\n", &[]), SPEC),
        ["bench:2:1: half is bound twice: a name is bound once"]
    );
    assert_eq!(
        diagnostics(&bench_of("buffer = 1\n\n", &[]), SPEC),
        ["bench:3:1: buffer is bound twice: a name is bound once"]
    );
    // Of one name, which the names' rule holds.
    let one = "a formula is bound to one name, as reference = condition().vdd / 2";
    assert_eq!(
        diagnostics(&bench_of("a, b = 1, 2\n\n", &[]), SPEC),
        [format!("bench:1:1: {one}")]
    );
    assert_eq!(
        diagnostics(&bench_of("a = b = 1\n\n", &[]), SPEC),
        [format!("bench:1:1: {one}")]
    );
    assert_eq!(
        diagnostics(&bench_of("Half = 1\n\n", &[]), SPEC),
        [
            "bench:1:1: \"Half\" is no name of a formula: a name is a lower-case letter, then lower-case letters, digits and underscores, as \"follower\""
        ]
    );
    assert_eq!(
        diagnostics(&bench_of("ｉｆ = 1\n\n", &[]), SPEC),
        [
            "bench:1:1: ｉｆ reads as if, one of Python's own words, which no name can be: name it otherwise"
        ]
    );
    // A formula has neither a doc nor an inline comment.
    assert_eq!(
        diagnostics(
            &bench_of("half = condition().vdd / 2  # the reference\n\n", &[]),
            SPEC
        ),
        [
            "bench:1:29: a comment: `#` lines belong at the top of a bench or spec; a note is a doc = \"...\" on the entry that it describes"
        ]
    );
    // Its expression converts where it is read.
    assert_eq!(
        diagnostics(&bench_of("half = condition().vdd > 2\n\n", &[]), SPEC),
        [
            "bench:1:8: a comparison is outside an expression of quantities: an expression holds numbers, quantities as q(\"0.95 V\"), names, `+ - * / **`, parentheses and calls of the functions"
        ]
    );
}

#[test]
fn a_formula_reads_the_words_and_the_formulas_above_it() {
    let reads = |formula: &str| {
        diagnostics(
            &bench_of(
                &format!("x = {formula}\n\n"),
                &[(VIN, "\"VIN\": vsource(x, ac")],
            ),
            SPEC,
        )
    };
    assert_eq!(
        reads("x / 2"),
        ["bench:1:5: x reads itself: a formula reads the formulas bound above it"]
    );
    assert_eq!(
        diagnostics(
            &bench_of(
                "x = y\ny = condition().vdd\n\n",
                &[(VIN, "\"VIN\": vsource(x, ac")]
            ),
            SPEC
        ),
        ["bench:1:5: y is bound below x: a formula reads the formulas bound above it"]
    );
    // No fixture's parameter, which its fixture alone binds.
    assert_eq!(
        reads("level * 1"),
        [
            "bench:1:5: nothing is named level here: an expression reads the fields of p(), r(), condition() and schematic(), as p().bias_current"
        ]
    );
    // A bench's formula reads no figure that a spec's expectations alone
    // read.
    assert_eq!(
        reads("process().threshold_gradient * q(\"1 m\")"),
        [
            "bench:1:5: a spec's expectations alone read process(): a bench measures what is simulated"
        ]
    );
    // No field of a formula, which is a value.
    assert_eq!(
        diagnostics(
            &bench_of(
                "x = condition().vdd\n\n",
                &[(VIN, "\"VIN\": vsource(x.y, ac")]
            ),
            SPEC
        ),
        ["bench:8:24: x is a formula, which has no fields: read it whole, as x"]
    );
    // Of a spec, no measure, statistic or layout, which a test reads in
    // place, but the gradients that every spec assumes.
    let spec_reads = |formula: &str, old: &str, new: &str| {
        diagnostics(
            BENCH,
            &spec_of(&format!("x = {formula}\n\n"), &[(old, new)]),
        )
    };
    let gain = "at_least(response.dc_gain, r().min_gain, label = \"gain\")";
    assert_eq!(
        spec_reads(
            "response.dc_gain",
            gain,
            "at_least(response.dc_gain, x, label = \"gain\")"
        ),
        [
            "spec:1:5: nothing is named response here: an expression reads the fields of p(), r(), condition(), schematic(), process() and pdk(), as p().bias_current"
        ]
    );
    assert_eq!(
        spec_reads(
            "layout().area",
            "at_most(layout().area, r().max_area",
            "at_most(layout().area, x"
        ),
        [
            "spec:1:5: a formula reads no layout(): an expectation reads it in place, so that what a test reads of the drawn layout, which only the check after layout reads, stands in the test"
        ]
    );
    assert_eq!(
        spec_reads(
            "sigma(offsets.offset)",
            "at_most(3 * sigma(offsets.offset)",
            "at_most(x"
        ),
        [
            "spec:1:5: no function is named sigma: the functions are abs, exp, ln, log10, max, min, sqrt"
        ]
    );
    assert_eq!(
        spec_reads(
            "r().max_offset / process().threshold_gradient",
            "r().max_offset\n                    / process().threshold_gradient",
            "x"
        ),
        Vec::<String>::new()
    );
    // One that reads process() is read by an expectation alone, not by an
    // activity's times, which a check of the layout reads.
    let activity = "activities = {\"a\": activity(bench().buffer, stop = t, step = q(\"1 ns\"), period = q(\"1 ns\"))},";
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                "t = q(\"1 us\") * process().threshold_gradient / q(\"1 V/m\")\n\n",
                &[("no_activity = \"biased at DC\",", activity)]
            )
        ),
        [
            "spec:5:56: t reads process(), which a spec's expectations alone read: a bench measures what is simulated"
        ]
    );
}

#[test]
fn one_bare_name_means_one_thing_in_a_file() {
    // A fixture's parameter and a formula, read in the fixture as its
    // parameter.
    assert_eq!(
        diagnostics(&bench_of("level = q(\"1 V\")\n\n", &[]), SPEC),
        [
            "bench:26:19: level is a formula and a parameter of fixture biased: one bare name means one thing in a file, so name them apart"
        ]
    );
    // A test's measure and a formula, read in the test as its measure.
    assert_eq!(
        diagnostics(BENCH, &spec_of("levels = q(\"1 V\")\n\n", &[])),
        [
            "spec:10:55: levels is a formula and a measure of test response: one bare name means one thing in a file, so name them apart"
        ]
    );
    // Neither a bench's formula nor a fixture is a spec's name, nor a
    // spec's formula a bench's.
    assert_eq!(
        diagnostics(
            &halved(),
            &spec_of(
                "half = condition().vdd / 2\n\n",
                &[(
                    "condition().vdd / 2, r().max_offset",
                    "half, r().max_offset"
                )]
            )
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                "half = condition().vdd / 2\n\n",
                &[
                    ("bench().buffer, typical", "bench().half, typical"),
                    (
                        "condition().vdd / 2, r().max_offset",
                        "half, r().max_offset"
                    )
                ]
            )
        ),
        ["spec:4:45: the bench has no fixture half: its fixtures are biased and buffer"]
    );
}

#[test]
fn a_formula_is_read_somewhere() {
    // As Stick refuses a formula that nothing uses.
    assert_eq!(
        diagnostics(&bench_of("unread = condition().vdd\n\n", &[]), SPEC),
        ["bench:1:1: the formula unread is read nowhere: read it, or remove it"]
    );
    // Read by a formula that is read, it is read; by one that isn't, only
    // that one is refused.
    assert_eq!(
        diagnostics(
            &bench_of(
                "a = condition().vdd\nb = a / 2\nc = a * 2\n\n",
                &[(VIN, "\"VIN\": vsource(b, ac")]
            ),
            SPEC
        ),
        ["bench:3:1: the formula c is read nowhere: read it, or remove it"]
    );
    // Read where nothing else checks, by a parameter that its type lacks.
    assert_eq!(
        diagnostics(
            &bench_of(
                "n = 10\n\n",
                &[(
                    "per_decade = 10,",
                    "per_decade = 10,\n            points = n,"
                )]
            ),
            SPEC
        ),
        [
            "bench:58:13: open_loop_response has no parameter points: its parameters are output, source, start, stop and per_decade"
        ]
    );
}

#[test]
fn each_use_is_of_its_formula_s_kind() {
    // A value of its unit, where its use reads one.
    assert_eq!(
        diagnostics(
            &bench_of(
                "half = condition().vdd / 2\n\n",
                &[("\"CL\": capacitor(r().load,", "\"CL\": capacitor(half,")]
            ),
            SPEC
        ),
        ["bench:9:25: CL's capacitance is of dimension F, and this is in V"]
    );
    // A number scales a statistic, as a Python spec's float does; a
    // quantity of 1 doesn't.
    let scaled = |three: &str| {
        diagnostics(
            BENCH,
            &spec_of(
                &format!("three = {three}\n\n"),
                &[("3 * sigma(offsets.offset)", "three * sigma(offsets.offset)")],
            ),
        )
    };
    assert_eq!(scaled("3"), Vec::<String>::new());
    assert_eq!(scaled("condition().supply_scale * 3"), Vec::<String>::new());
    assert_eq!(
        scaled("q(\"3 1\")"),
        [
            "spec:34:25: an estimate scales by a number; no arithmetic carries units, so a product with a quantity is made by hand where the spec computes it"
        ]
    );
    // Conditions where a test's conditions read them, a value where an
    // expression reads it.
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                "pvt = corners()\n\n",
                &[("condition().vdd / 2, r().max_offset", "pvt, r().max_offset")]
            )
        ),
        [
            "spec:25:48: pvt is a formula of conditions, which an expression doesn't read: a test's conditions read it, as conditions = pvt"
        ]
    );
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                "x = q(\"1 V\")\n\n",
                &[("corners(\"tt\", \"ss\") * temperatures", "x * temperatures")]
            )
        ),
        [
            "spec:9:26: x is a formula of a value, not of conditions: a product of conditions reads formulas of conditions, as pvt = corners() * temperatures(-40, 27, 125)"
        ]
    );
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                "",
                &[(
                    "corners(\"tt\", \"ss\") * temperatures",
                    "pvt * temperatures"
                )]
            )
        ),
        [
            "spec:7:26: nothing is named pvt here: conditions are a product of corners(...), passive_corners(...), temperatures(...), supplies(...), sweep(...) and points(...), and of the formulas of conditions bound above"
        ]
    );
    // A formula's kind is what the bindings that it reads make it: an
    // alias of conditions, or a product of formulas of conditions, is
    // conditions, as their axes in place would be.
    let aliased = spec_of(
        "pvt = corners(\"tt\", \"ss\")\nhot = temperatures(-40, 125)\nother = pvt\nboth = other * hot\n\n",
        &[("corners(\"tt\", \"ss\") * temperatures(-40, 125)", "both")],
    );
    assert_eq!(diagnostics(BENCH, &aliased), Vec::<String>::new());
    let read = read_spec(&aliased).expect("reads");
    for (formula, axes) in [(2, 1), (3, 2)] {
        let Some(formula::Value::Conditions(product)) = &read.formulas[formula].value else {
            panic!("{} is conditions", read.formulas[formula].name);
        };
        assert_eq!(product.axes.len(), axes);
    }
    // A product of one with a value is conditions, whose factor that is no
    // axis is refused as one.
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                "pvt = corners()\nother = pvt * 2\n\n",
                &[("corners(\"tt\", \"ss\") * temperatures(-40, 125)", "other")]
            )
        ),
        [
            "spec:2:15: an axis of conditions is corners(...), passive_corners(...), temperatures(...), supplies(...), sweep(...), points(...) or a formula of conditions, by its name"
        ]
    );
}

/// A spec whose formulas of conditions chain `count` deep, each the one
/// above it twice and an axis, 2, 5, 11, ... axes, and whose test reads
/// the last `times` times.
fn chained(count: usize, times: usize) -> String {
    let mut formulas = String::from("a1 = corners() * corners()\n");
    for k in 2..=count {
        formulas.push_str(&format!("a{k} = a{0} * a{0} * corners()\n", k - 1));
    }
    formulas.push('\n');
    let read = vec![format!("a{count}"); times].join(" * ");
    spec_of(
        &formulas,
        &[("corners(\"tt\", \"ss\") * temperatures(-40, 125)", &read)],
    )
}

#[test]
fn a_product_of_conditions_expands_to_at_most_its_bound() {
    // 95 axes, and 191, past 128.
    assert_eq!(diagnostics(BENCH, &chained(6, 1)), Vec::<String>::new());
    assert_eq!(
        diagnostics(BENCH, &chained(7, 1)),
        [
            "spec:7:1: a product of conditions expands to at most 128 axes, its formulas' axes in place of their names, and this to 191: name fewer"
        ]
    );
    // A test's own product too, 95 twice and its two axes.
    assert_eq!(
        diagnostics(BENCH, &chained(6, 2)),
        [
            "spec:14:26: a product of conditions expands to at most 128 axes, its formulas' axes in place of their names, and this to 192: name fewer"
        ]
    );
    // A formula of conditions reads those above it.
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                "a = b * corners()\nb = temperatures(27)\n\n",
                &[("corners(\"tt\", \"ss\") * temperatures(-40, 125)", "a")]
            )
        ),
        ["spec:1:5: b is bound below a: a formula reads the formulas bound above it"]
    );
}

#[test]
fn a_dimensioned_value_s_exponent_reads_no_computed_formula() {
    let raised = |formulas: &str, value: &str| {
        diagnostics(
            &bench_of(formulas, &[(VIN, &format!("\"VIN\": vsource({value}, ac"))]),
            SPEC,
        )
    };
    // A dimensioned value's constant exponent is read exactly, as the
    // fraction that its written numbers make, 1/2, which a formula's
    // computed value of 0.5 isn't: refused, saying so, where the evaluator
    // would refuse it as no constant.
    assert_eq!(
        raised("half = 1 / 2\n\n", "q(\"4 V^2\") ** half"),
        [
            "bench:8:38: a dimensioned value's exponent is read exactly, as the fraction that its written numbers make, and a formula's computed value isn't: write the exponent in place, or bind a formula to a number alone"
        ]
    );
    assert_eq!(raised("", "q(\"4 V^2\") ** (1 / 2)"), Vec::<String>::new());
    // A formula of a number alone stands for it, read exactly.
    assert_eq!(
        raised("half = 0.5\n\n", "q(\"4 V^2\") ** half"),
        Vec::<String>::new()
    );
    // A dimensionless value's exponent is evaluated, written or a formula.
    assert_eq!(
        raised("half = 1 / 2\n\n", "condition().vdd * 0.25 ** half"),
        Vec::<String>::new()
    );
}

#[test]
fn a_literal_s_formula_is_checked_as_the_literal_in_place() {
    // A negated literal is a value, where a negated name of a level or of
    // an absolute temperature means nothing: a formula of a literal, and
    // an alias of one, are the literal's.
    let negated = |formulas: &str, value: &str| {
        diagnostics(
            BENCH,
            &spec_of(
                formulas,
                &[(
                    "at_most(layout().area, r().max_area, label = \"area\")",
                    &format!("at_most({value}, {value}, label = \"area\")"),
                )],
            ),
        )
    };
    for (formulas, value) in [
        ("temp = q(\"40 degC\")\n\n", "-temp"),
        ("level = q(\"10 dBm\")\n\n", "-level"),
        ("a = q(\"40 degC\")\nb = a\n\n", "-b"),
        ("", "-q(\"40 degC\")"),
    ] {
        assert_eq!(
            negated(formulas, value),
            Vec::<String>::new(),
            "{formulas}{value}"
        );
    }
    // A formula of a name is no literal, as the name in place isn't.
    let refused = negated("t = condition().temperature\n\n", "-t");
    assert_eq!(refused.len(), 2, "{refused:?}");
    assert!(refused[0].contains("can't negate degC"), "{refused:?}");
    let in_place = negated("", "-condition().temperature");
    assert!(in_place[0].contains("can't negate degC"), "{in_place:?}");
}

#[test]
fn an_integer_parameter_is_held_to_its_range_through_a_formula_of_a_constant() {
    // As the constant written in place is, when the file is checked.
    let decades = |formulas: &str, value: &str| {
        diagnostics(
            &bench_of(
                formulas,
                &[("per_decade = 10,", &format!("per_decade = {value},"))],
            ),
            SPEC,
        )
    };
    let refusal = |at: &str| {
        vec![format!(
            "bench:{at}: per_decade is an int32, a whole number, not 20.5"
        )]
    };
    assert_eq!(decades("", "20.5"), refusal("55:26"));
    assert_eq!(decades("n = 20.5\n\n", "n"), refusal("57:26"));
    assert_eq!(decades("n = 41 / 2\n\n", "n"), refusal("57:26"));
    assert_eq!(decades("a = 41\nn = a / 2\n\n", "n"), refusal("58:26"));
    assert_eq!(decades("n = 10 * 2\n\n", "n"), Vec::<String>::new());
    // A formula that reads a parameter is no constant, held by the runner
    // where it binds it, as the parameter in place is.
    assert_eq!(
        decades("n = 2 * p().tail_ratio\n\n", "n"),
        Vec::<String>::new()
    );
}

#[test]
fn a_number_written_in_place_reads_no_formula() {
    // Where an expression stands no more than a formula does.
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                "t = 27\n\n",
                &[("temperatures(-40, 125)", "temperatures(-40, t)")]
            )
        ),
        [
            "spec:9:66: a temperature, in degC, is a number, as 27 or 0.9, written in place: t is a name, and a formula stands where an expression does, which this isn't"
        ]
    );
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of("n = 30\n\n", &[("samples = 30", "samples = n")])
        ),
        [
            "spec:30:66: samples is a whole number of samples, at least 2, as 50, written in place: n is a name, and a formula stands where an expression does, which this isn't"
        ]
    );
}

fn value(text: &str) -> Option<formula::Value> {
    Some(formula::Value::Expression(Box::new(Expression {
        text: text.to_string(),
        ..Default::default()
    })))
}

fn bound(name: &str, value: Option<formula::Value>) -> Formula {
    Formula {
        name: name.to_string(),
        value,
        ..Default::default()
    }
}

fn named(name: &str) -> Axis {
    Axis {
        kind: Some(axis::Kind::Formula(Box::new(Reference {
            name: name.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn product(axes: Vec<Axis>) -> Option<formula::Value> {
    Some(formula::Value::Conditions(Box::new(Conditions {
        axes,
        ..Default::default()
    })))
}

/// The checker's diagnostics of a model, without their places.
fn faults(bench: &crate::model::Bench, spec: &crate::model::Spec) -> Vec<String> {
    check_files(bench, spec, &schema())
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn a_model_s_formulas_are_held_to_the_reader_s_rules() {
    let (mut bench, mut spec) = (
        read_bench(&halved()).expect("reads"),
        read_spec(&referenced()).expect("reads"),
    );
    for each in [&mut bench.formulas[..], &mut spec.formulas[..]] {
        for found in each {
            found.place = Default::default();
        }
    }
    let mut edited = bench.clone();
    edited.formulas[1].value = None;
    edited
        .formulas
        .push(bound("pvt", product(vec![named("x")])));
    edited.formulas.push(bound("buffer", value("1")));
    edited.formulas.push(bound("half", value("2")));
    let found = faults(&edited, &spec);
    for expected in [
        "formula quarter binds nothing",
        "pvt binds conditions, which a bench has none of: a spec's tests read conditions",
        "formulas has half twice",
        "buffer is bound twice: a name is bound once",
    ] {
        assert!(
            found.iter().any(|f| f == expected),
            "{expected:?} in {found:#?}"
        );
    }
    let mut edited = spec.clone();
    edited
        .formulas
        .push(bound("other", product(vec![named("reference")])));
    edited
        .formulas
        .push(bound("aliased", product(vec![named("pvt")])));
    edited.formulas.push(bound("valued", value("pvt * 1")));
    edited.tests[0].conditions.push(named("if"));
    let found = faults(&bench, &edited);
    for expected in [
        "a formula of conditions calls an axis or names a formula of conditions above it, as pvt = corners() * temperatures(-40, 27, 125): other does neither, and would read as a formula of a value",
        "valued names pvt, a formula of conditions above it, as a factor or a term, so its file reads it as conditions: bind it as conditions",
        "if is one of Python's own words, which no name can be: name it otherwise",
    ] {
        assert!(
            found.iter().any(|f| f == expected),
            "{expected:?} in {found:#?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Values.
// ---------------------------------------------------------------------------

/// `text` evaluated with `names`' values, as a use reads it: the quantity
/// crate's double.
fn in_place(text: &str, names: &BTreeMap<String, Value>) -> Value {
    let converted = crate::expression::tree(
        &Expression {
            text: text.to_string(),
            ..Default::default()
        },
        false,
    )
    .unwrap_or_else(|_| panic!("{text} converts"));
    let units: BTreeMap<String, String> = names
        .iter()
        .map(|(name, value)| (name.clone(), value.unit.clone()))
        .collect();
    let checked = check(&converted.tree, &units).expect("checks");
    evaluate(&checked, names).expect("evaluates")
}

/// A formula's `value`, a number where `number` is, and no difference of
/// levels.
fn plain(value: Value, number: bool) -> Evaluated {
    Evaluated {
        value,
        number,
        difference: false,
    }
}

#[test]
fn a_formula_s_value_is_its_expression_s_in_place_evaluated_once() {
    let formulas = [
        bound("reference", value("condition().vdd / 2")),
        bound("budget", value("0.1 * r().max * reference")),
        bound("scale", value("condition().supply_scale * 2")),
    ];
    let (found, faults) = Formulas::new(&formulas);
    assert_eq!(faults, Vec::new());
    let reads = Cell::new(0);
    let figures = BTreeMap::from([
        ("condition().vdd".to_string(), Value::new(1.8 * 1.1, "V")),
        ("r().max".to_string(), Value::new(0.003, "1")),
        ("condition().supply_scale".to_string(), Value::new(1.1, "1")),
    ]);
    let named = |path: &[String]| {
        reads.set(reads.get() + 1);
        let number = path[0] == "condition()" && path[1] == "supply_scale";
        figures
            .get(&path.join("."))
            .cloned()
            .map(|value| (value, number))
            .ok_or_else(|| format!("no {}", path.join(".")))
    };
    let values = Values::new(&found, "test.spec");
    let budget = values.get("budget", &named).expect("a formula");
    // The doubles of its expression written in place, in its order.
    let written = in_place("0.1 * r().max * (condition().vdd / 2)", &figures);
    assert_eq!(budget, Ok(plain(written, false)));
    // Each name read once, each formula evaluated once: read again, and
    // the formula that it reads, nothing is read.
    assert_eq!(reads.get(), 2);
    assert!(values.get("budget", &named).is_some());
    assert!(values.get("reference", &named).is_some());
    assert_eq!(reads.get(), 2);
    // A number where its expression is one, as a Python spec's float.
    assert_eq!(
        values.get("scale", &named),
        Some(Ok(plain(Value::new(1.1 * 2.0, "1"), true)))
    );
    assert_eq!(values.get("nothing", &named), None);
}

#[test]
fn a_chain_of_formulas_costs_its_own_texts_alone() {
    // Each the one above it twice: as a text in place, 2^n operands; as
    // formulas, each evaluated once, with no recursion along the chain.
    let mut formulas = vec![bound("f0", value("condition().vdd"))];
    for k in 1..20_000 {
        formulas.push(bound(
            &format!("f{k}"),
            value(&format!("(f{0} + f{0}) / 2", k - 1)),
        ));
    }
    let (found, faults) = Formulas::new(&formulas);
    assert_eq!(faults, Vec::new());
    let named = |_: &[String]| Ok((Value::new(1.8, "V"), false));
    let values = Values::new(&found, "test.spec");
    assert_eq!(
        values.get("f19999", &named),
        Some(Ok(plain(Value::new(1.8, "V"), false)))
    );
}

#[test]
fn a_formula_that_fails_fails_at_its_place() {
    let formula = Formula {
        place: crate::model::Place {
            line: 3,
            column: 1,
            start: 40,
            end: 45,
            ..Default::default()
        }
        .into(),
        ..bound(
            "ratio",
            Some(formula::Value::Expression(Box::new(Expression {
                text: "q(\"1 V\") / condition().vdd".to_string(),
                place: crate::model::Place {
                    line: 3,
                    column: 9,
                    start: 48,
                    end: 74,
                    ..Default::default()
                }
                .into(),
                ..Default::default()
            }))),
        )
    };
    let (found, _) = Formulas::new(&[formula]);
    let values = Values::new(&found, "test.spec");
    let zero = |_: &[String]| Ok((Value::new(0.0, "V"), false));
    assert_eq!(
        values.get("ratio", &zero),
        Some(Err(
            "test.spec:3:9: can't divide by V (at 3:20), which is 0".to_string()
        ))
    );
}

#[test]
fn a_formula_is_a_difference_of_levels_where_its_expression_makes_one() {
    let spec = read_spec(&spec_of(
        "drop = to(r().high, \"dBV\") - to(r().low, \"dBV\")\n\
         shifted = drop + q(\"1 dB\")\n\
         gain = to(r().ratio, \"dB\")\n\
         picked = {0: drop, 1: gain}[condition()[\"case\"]]\n\
         weights = {\"a\": drop, \"b\": gain}\n\
         capped = min(q(\"4 V/V\"), q(\"12 dBV\") - q(\"10 dBV\"))\n\
         doubled = 2 * min(q(\"4 V/V\"), q(\"12 dBV\") - q(\"10 dBV\"))\n\n",
        &[],
    ))
    .expect("reads");
    let (found, _) = Formulas::new(&spec.formulas);
    let at_case = |case: f64| {
        move |path: &[String]| {
            let joined = path.join(".");
            Ok(match joined.as_str() {
                "r().high" => (Value::new(2.0, "V"), false),
                "r().low" => (Value::new(1.0, "V"), false),
                "r().ratio" => (Value::new(100.0, "V/V"), false),
                _ if joined.contains("case") => (Value::new(case, "1"), false),
                other => return Err(format!("no {other}")),
            })
        }
    };
    type Named<'a> = &'a dyn Fn(&[String]) -> Result<(Value, bool), String>;
    let difference = |values: &Values, name: &str, named: Named| {
        values
            .get(name, named)
            .expect("a formula")
            .expect("evaluates")
            .difference
    };
    let first = at_case(0.0);
    let values = Values::new(&found, "test.spec");
    let drop = values
        .get("drop", &first)
        .expect("a formula")
        .expect("evaluates");
    assert_eq!(drop.value.unit, "dB");
    assert!(drop.difference);
    // A formula that reads one, as its expression makes it.
    assert!(difference(&values, "shifted", &first));
    assert!(!difference(&values, "gain", &first));
    // A table's case, that its key chooses.
    assert!(difference(&values, "picked", &first));
    let second = at_case(1.0);
    assert!(!difference(
        &Values::new(&found, "test.spec"),
        "picked",
        &second
    ));
    // A dict by key's entry.
    let entry = |key: &str| {
        values
            .keyed("weights", key, &first)
            .expect("a dict by key")
            .expect("evaluates")
            .difference
    };
    assert!(entry("a"));
    assert!(!entry("b"));
    // Of min, that converts the difference into its first argument's unit,
    // its own value, in dB; and refused where an operation reads it in V/V.
    let capped = values
        .get("capped", &first)
        .expect("a formula")
        .expect("evaluates");
    assert_eq!(
        (capped.value.value, capped.value.unit.as_str()),
        (2.0, "dB")
    );
    assert!(capped.difference);
    let doubled = values
        .get("doubled", &first)
        .expect("a formula")
        .unwrap_err();
    assert!(
        doubled.contains("min(...) gives a difference of levels, in dB, in V/V"),
        "{doubled}"
    );
}

/// The tests' spec with `table` bound as `limit`, the `level`
/// expectation's tolerance, and the `response` test's conditions sweeping
/// `case` to `values`.
fn tabled(table: &str, values: &str) -> String {
    spec_of(
        &format!("limit = {table}\n\n"),
        &[
            (
                "supplies(0.9, 1.1) * passive_corners(),",
                &format!("supplies(0.9, 1.1) * passive_corners() * sweep(\"case\", {values}),"),
            ),
            (
                "condition().vdd / 2, r().max_offset",
                "condition().vdd / 2, limit",
            ),
        ],
    )
}

#[test]
fn a_table_chooses_its_case_by_an_axis_of_the_blocks_own() {
    let table = "{0: r().max_offset, 1: r().max_offset / 2}[condition()[\"case\"]]";
    let both = "q(\"0 1\"), q(\"1 1\")";
    // A test that sweeps the axis to some of its keys reads their cases
    // alone, and leaves the others unread.
    for values in [both, "q(\"0 1\")", "q(\"1 1\")"] {
        assert_eq!(
            diagnostics(BENCH, &tabled(table, values)),
            Vec::<String>::new(),
            "{values}"
        );
    }
    for (table, values, why) in [
        // It has a case of each swept value, with no default.
        (
            table,
            "q(\"0 1\"), q(\"1 1\"), q(\"2 1\")",
            "spec:25:69: limit, a table of case, has no case of 2, to which test response's conditions sweep it: a table has a case of each value of its axis, and no default",
        ),
        (
            table,
            "q(\"1 1\"), q(\"2 1\"), q(\"3 1\")",
            "spec:25:69: limit, a table of case, has no case of 2 and 3, to which test response's conditions sweep it: a table has a case of each value of its axis, and no default",
        ),
        // Its key is an axis of the block's own, in 1, that a test sweeps.
        (
            "{0: r().max_offset, 1: r().max_offset / 2}[p().tail_ratio]",
            both,
            "spec:1:52: a table's key is an axis of the block's own swept in 1, read alone, as condition()[\"output_case\"] of sweep(\"output_case\", q(\"0 1\"), q(\"1 1\"))",
        ),
        (
            table,
            "q(\"0 V\"), q(\"1 V\")",
            "spec:1:52: a table's key is an axis of the block's own swept in 1, read alone, as condition()[\"output_case\"] of sweep(\"output_case\", q(\"0 1\"), q(\"1 1\")), and case is swept in V",
        ),
        (
            "{0: r().max_offset, 1: r().max_offset / 2}[condition()[\"other\"]]",
            both,
            "spec:1:52: condition()[\"other\"] reads an axis of the block's own, which no test of the spec sweeps: they sweep case; sweep it in the conditions of the tests that read it, as sweep(\"other\", q(\"5 uA\"), q(\"20 uA\"))",
        ),
        // Its cases are of one dimension, each key a number, once.
        (
            "{0: r().max_offset, 1: q(\"1 A\")}[condition()[\"case\"]]",
            both,
            "spec:1:32: limit's cases are of one dimension, as each use reads one: its case 0 is in V and its case 1 in A",
        ),
        // All numbers or all quantities, as each use reads one kind, which
        // a case of the other would be refused at.
        (
            "{0: 1, 1: q(\"1 1\")}[condition()[\"case\"]]",
            both,
            "spec:1:19: limit's cases are all numbers or all quantities, as each use reads one: its case 0 is a number and its case 1 a quantity in 1",
        ),
        (
            "{0: r().max_offset, 0: r().max_offset / 2}[condition()[\"case\"]]",
            both,
            "spec:1:29: a table has one case of each key, and this has 0 twice",
        ),
        (
            "{}[condition()[\"case\"]]",
            both,
            "spec:1:9: a table has a case for each value of its axis, at least one, as {0: lowest, 1: middle}[condition()[\"output_case\"]]: it is empty",
        ),
        (
            "{\"a\": r().max_offset}[condition()[\"case\"]]",
            both,
            "spec:1:10: a table's key is a number, as 27 or 0.9",
        ),
    ] {
        assert_eq!(
            diagnostics(BENCH, &tabled(table, values)),
            [why],
            "{table}, {values}"
        );
    }
    // Each two cases of one dimension and one kind, as an axis's units, not
    // each against the first: dB is of the dimension of V/V and of W/W,
    // which aren't of one, and a level's arithmetic isn't a linear value's.
    assert_eq!(
        diagnostics(
            BENCH,
            &tabled(
                "{0: q(\"1 dB\"), 1: q(\"2 V/V\"), 2: q(\"2 W/W\")}[condition()[\"case\"]]",
                "q(\"0 1\"), q(\"1 1\"), q(\"2 1\")"
            )
        ),
        [
            "spec:1:27: limit's cases are of one kind, as each use is typed in one unit: its case 0 is in dB, a level, and its case 1 in V/V, linear, of one dimension, whose arithmetic differs: state every case in dB, or every one in V/V",
            "spec:1:42: limit's cases are of one dimension, as each use reads one: its case 1 is in V/V and its case 2 in W/W",
        ]
    );
    // A bench's table, which an instance reads, held to each test that
    // measures the instance, at the measure.
    let bench = bench_of(
        "held = {0: condition().vdd / 4, 1: condition().vdd / 2}[condition()[\"case\"]]\n\n",
        &[(
            "biased, level = condition().vdd / 2",
            "biased, level = held",
        )],
    );
    let measured = |values: &str| {
        spec_of(
            "",
            &[
                (
                    "supplies(0.9, 1.1) * passive_corners(),",
                    &format!("supplies(0.9, 1.1) * passive_corners() * sweep(\"case\", {values}),"),
                ),
                (
                    "levels := bench().levels]",
                    "levels := bench().levels, swing := bench().swing]",
                ),
            ],
        )
    };
    assert_eq!(diagnostics(&bench, &measured(both)), Vec::<String>::new());
    assert_eq!(
        diagnostics(&bench, &measured("q(\"1 1\")")),
        Vec::<String>::new()
    );
    assert_eq!(
        diagnostics(&bench, &measured("q(\"1 1\"), q(\"2 1\")")),
        [
            "spec:8:98: held, a table of case, has no case of 2, to which test response's conditions sweep it: a table has a case of each value of its axis, and no default"
        ]
    );
    // It prints as its file writes it, whole keys without a point, broken
    // where it doesn't fit, and reads back.
    let long = "{0: r().max_offset, 1: r().max_offset / 2, 2: r().max_offset / 3, 3: r().max_offset / 4}[condition()[\"case\"]]";
    let formatted = crate::format(
        &tabled(long, "q(\"0 1\"), q(\"1 1\"), q(\"2 1\"), q(\"3 1\")"),
        crate::File::Spec,
    )
    .expect("formats");
    assert!(
        formatted.starts_with(
            "limit = {\n    0: r().max_offset,\n    1: r().max_offset / 2,\n    2: r().max_offset / 3,\n    3: r().max_offset / 4,\n}[condition()[\"case\"]]\n"
        ),
        "{formatted}"
    );
    let read = read_spec(&formatted).expect("reads");
    let Some(formula::Value::Table(read_table)) = &read.formulas[0].value else {
        panic!("limit is a table");
    };
    let keys: Vec<f64> = read_table.cases.iter().map(|case| case.key).collect();
    assert_eq!(keys, [0.0, 1.0, 2.0, 3.0]);
    // A model, as a GUI edits the proto: its keys once, and at least one.
    let mut twice = read.clone();
    let Some(formula::Value::Table(edited)) = &mut twice.formulas[0].value else {
        panic!("limit is a table");
    };
    edited.cases[1].key = 0.0;
    let mut none = read.clone();
    let Some(formula::Value::Table(emptied)) = &mut none.formulas[0].value else {
        panic!("limit is a table");
    };
    emptied.cases.clear();
    let messages = |spec: &crate::model::Spec| -> Vec<String> {
        crate::structure::spec(spec)
            .iter()
            .map(|d| d.message.clone())
            .collect()
    };
    assert_eq!(
        messages(&twice),
        ["a table has one case of each key, and this has 0 twice"]
    );
    assert_eq!(
        messages(&none),
        [
            "a table has a case for each value of its axis, at least one, as {0: lowest, 1: middle}[condition()[\"output_case\"]]: it is empty"
        ]
    );
}

#[test]
fn a_test_reads_a_table_at_some_of_its_cases() {
    // The bench's table, which the swing's instance reads, and the response
    // test, which measures it at `conditions` alone.
    let read = |table: &str, conditions: &str| {
        let bench = bench_of(
            &format!("{table}\n\n"),
            &[(
                "biased, level = condition().vdd / 2",
                "biased, level = condition().vdd * (1 + chosen) / 4",
            )],
        );
        let spec = spec_of(
            "",
            &[
                (
                    "corners(\"tt\", \"ss\") * temperatures(-40, 125) * supplies(0.9, 1.1) * passive_corners(),",
                    &format!("{conditions},"),
                ),
                (
                    "levels := bench().levels]",
                    "levels := bench().levels, swing := bench().swing]",
                ),
            ],
        );
        diagnostics(&bench, &spec)
    };
    // A table of two cases, which a test sweeps to one of.
    let two = "chosen = {0: 0, 1: 1}[condition()[\"k\"]]";
    assert_eq!(read(two, "sweep(\"k\", q(\"1 1\"))"), Vec::<String>::new());
    // A bit of a code of eight, at the top code alone, at four of them, and
    // at some of them in each product of a sum.
    let bit = "chosen = {0: 0, 1: 0, 2: 0, 3: 0, 4: 1, 5: 1, 6: 1, 7: 1}[condition()[\"code\"]]";
    for conditions in [
        "sweep(\"code\", q(\"7 1\"))",
        "sweep(\"code\", q(\"3 1\"), q(\"4 1\"), q(\"5 1\"), q(\"7 1\"))",
        "corners(\"tt\") * sweep(\"code\", q(\"3 1\"), q(\"4 1\")) + corners(\"ss\") * sweep(\"code\", q(\"7 1\"))",
    ] {
        assert_eq!(read(bit, conditions), Vec::<String>::new(), "{conditions}");
    }
    // A value that it has no case of is refused all the same, at the
    // measure whose instance reads it, of a sum where any of its products
    // sweeps it there.
    for conditions in [
        "sweep(\"code\", q(\"7 1\"), q(\"8 1\"))",
        "corners(\"tt\") * sweep(\"code\", q(\"3 1\")) + corners(\"ss\") * sweep(\"code\", q(\"8 1\"))",
    ] {
        assert_eq!(
            read(bit, conditions),
            [
                "spec:8:98: chosen, a table of code, has no case of 8, to which test response's conditions sweep it: a table has a case of each value of its axis, and no default"
            ],
            "{conditions}"
        );
    }
}

/// A spec of `formulas` and `tests`, of a bench that measures nothing, each
/// test reading `bias`, at `conditions`.
fn calibrated(formulas: &str, tests: &[(&str, &str)]) -> Vec<String> {
    let tests: String = tests
        .iter()
        .map(|(name, conditions)| {
            format!(
                "        \"{name}\": test(\n            conditions = {conditions},\n            expect = [at_most(bias, q(\"2 V\"), label = \"value\")],\n        ),\n"
            )
        })
        .collect();
    let spec = format!(
        "{formulas}\nspec(\n    no_dc_state = \"probe\",\n    no_activity = \"probe\",\n    no_steering = \"probe\",\n    tests = {{\n{tests}    }},\n)\n"
    );
    diagnostics("bench(measurements = {})\n", &spec)
}

#[test]
fn a_test_reads_what_a_tables_case_reads_where_it_reaches_the_case() {
    // The trimmed case reads trim, which the calibration alone sweeps: a
    // test whose conditions don't reach the case doesn't read it.
    let bias = "bias = {0: q(\"100 mV\"), 1: condition()[\"trim\"]}[condition()[\"mode\"]]\n";
    let normal = "sweep(\"mode\", q(\"0 1\"))";
    let calibration = "sweep(\"mode\", q(\"1 1\")) * sweep(\"trim\", q(\"80 mV\"), q(\"120 mV\"))";
    assert_eq!(
        calibrated(bias, &[("normal", normal), ("calibration", calibration)]),
        Vec::<String>::new()
    );
    // Both modes as products of one test, of which the calibration's alone
    // reaches the case.
    assert_eq!(
        calibrated(bias, &[("both", &format!("{normal} + {calibration}"))]),
        Vec::<String>::new()
    );
    // A condition that reaches the case and doesn't sweep trim is refused,
    // of a test alone or of a product of a sum.
    let refused = |test: &str| {
        [format!(
            "spec:10:31: bias, which reads condition()[\"trim\"], reads an axis of the block's own that test {test}'s conditions don't sweep, which they do as sweep(\"trim\", ...)"
        )]
    };
    assert_eq!(
        calibrated(
            bias,
            &[
                ("normal", "sweep(\"mode\", q(\"0 1\"), q(\"1 1\"))"),
                ("calibration", calibration)
            ]
        ),
        refused("normal")
    );
    assert_eq!(
        calibrated(
            bias,
            &[(
                "both",
                &format!("{calibration} + corners(\"ss\") * sweep(\"mode\", q(\"1 1\"))")
            )]
        ),
        refused("both")
    );
    // A table in the case, whose keys are held to the trim codes of the
    // conditions that reach the case alone.
    let nested = "trim_bias = {0: q(\"80 mV\"), 1: q(\"120 mV\")}[condition()[\"trim_code\"]]\nbias = {0: q(\"100 mV\"), 1: trim_bias}[condition()[\"mode\"]]\n";
    let trimmed = "sweep(\"mode\", q(\"1 1\")) * sweep(\"trim_code\", q(\"0 1\"), q(\"1 1\"))";
    assert_eq!(
        calibrated(
            nested,
            &[
                (
                    "normal",
                    "sweep(\"mode\", q(\"0 1\")) * sweep(\"trim_code\", q(\"2 1\"))"
                ),
                ("calibration", trimmed)
            ]
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        calibrated(
            nested,
            &[
                (
                    "normal",
                    "sweep(\"mode\", q(\"1 1\")) * sweep(\"trim_code\", q(\"2 1\"))"
                ),
                ("calibration", trimmed)
            ]
        ),
        [
            "spec:11:31: trim_bias, a table of trim_code, has no case of 2, to which test normal's conditions sweep it: a table has a case of each value of its axis, and no default"
        ]
    );
    // A bench's table, which an instance reads, held at the measure to the
    // conditions of the test that reach its case alone.
    let bench = bench_of(
        "held = {0: condition().vdd / 2, 1: condition()[\"trim\"]}[condition()[\"mode\"]]\n\n",
        &[(
            "biased, level = condition().vdd / 2",
            "biased, level = held",
        )],
    );
    let measured = |conditions: &str| {
        let spec = spec_of(
            "",
            &[
                (
                    "corners(\"tt\", \"ss\") * temperatures(-40, 125) * supplies(0.9, 1.1) * passive_corners(),",
                    &format!("{conditions},"),
                ),
                (
                    "levels := bench().levels]",
                    "levels := bench().levels, swing := bench().swing]",
                ),
            ],
        );
        diagnostics(&bench, &spec)
    };
    let trimmed = "corners(\"ss\") * sweep(\"mode\", q(\"1 1\")) * sweep(\"trim\", q(\"0.4 V\"), q(\"0.6 V\"))";
    assert_eq!(
        measured(&format!(
            "corners(\"tt\") * sweep(\"mode\", q(\"0 1\")) + {trimmed}"
        )),
        Vec::<String>::new()
    );
    assert_eq!(
        measured(&format!(
            "corners(\"tt\") * sweep(\"mode\", q(\"1 1\")) + {trimmed}"
        )),
        [
            "spec:8:98: test response measures bench().swing, which reads held, which reads condition()[\"trim\"], at the bench's 61:39, and its conditions don't sweep trim: sweep it in them, as sweep(\"trim\", ...), or measure an instance that reads none"
        ]
    );
}

#[test]
fn a_column_of_points_is_refused_as_a_key_where_its_conditions_reach_the_table() {
    // The trim codes' table, in the trimmed case alone, and a normal mode
    // whose conditions assign trim_code as a column of points.
    let nested = "trim_bias = {0: q(\"80 mV\"), 1: q(\"120 mV\")}[condition()[\"trim_code\"]]\nbias = {0: q(\"100 mV\"), 1: trim_bias}[condition()[\"mode\"]]\n";
    let pointed = |mode: &str| {
        format!(
            "sweep(\"mode\", q(\"{mode} 1\")) * points(\"transition\", columns = [\"trim_code\", \"after\"], rows = [[q(\"2 1\"), q(\"3 1\")]])"
        )
    };
    let trimmed = "sweep(\"mode\", q(\"1 1\")) * sweep(\"trim_code\", q(\"0 1\"))";
    // A condition that doesn't reach the table, of a test of its own or of a
    // product of a sum.
    assert_eq!(
        calibrated(nested, &[("normal", &pointed("0")), ("trimmed", trimmed)]),
        Vec::<String>::new()
    );
    assert_eq!(
        calibrated(
            nested,
            &[("both", &format!("{} + {trimmed}", pointed("0")))]
        ),
        Vec::<String>::new()
    );
    // One that reaches it is refused.
    assert_eq!(
        calibrated(
            nested,
            &[("both", &format!("{} + {trimmed}", pointed("1")))]
        ),
        [
            "spec:11:31: trim_bias, a table of trim_code, is read by test both, whose conditions assign trim_code as a column of points(\"transition\", ...): a table's key is an axis swept with sweep(...), not a column of points"
        ]
    );
}

#[test]
fn a_chain_of_tables_over_one_axis_reads_each_once() {
    // Each stage a table over mode of two formulas of the stage before it:
    // a read through the chain stands in a case of each stage, and the
    // checker keeps it once for all of them, not once for each of the
    // chain's 2^16 paths through their cases, which it took over 30 s of an
    // optimized build to check.
    let mut formulas = String::from("stage_0 = condition()[\"trim\"]\n");
    for stage in 1..=16 {
        let before = stage - 1;
        formulas.push_str(&format!(
            "low_{stage} = stage_{before} + q(\"1 mV\")\nhigh_{stage} = stage_{before} + q(\"2 mV\")\nstage_{stage} = {{0: low_{stage}, 1: high_{stage}}}[condition()[\"mode\"]]\n"
        ));
    }
    let tests = "        \"probe\": test(\n            conditions = sweep(\"mode\", q(\"0 1\"), q(\"1 1\")) * sweep(\"trim\", q(\"80 mV\")),\n            expect = [at_most(stage_16, q(\"2 V\"), label = \"value\")],\n        ),\n";
    let spec = format!(
        "{formulas}\nspec(\n    no_dc_state = \"probe\",\n    no_activity = \"probe\",\n    no_steering = \"probe\",\n    tests = {{\n{tests}    }},\n)\n"
    );
    let started = std::time::Instant::now();
    assert_eq!(
        diagnostics("bench(measurements = {})\n", &spec),
        Vec::<String>::new()
    );
    let took = started.elapsed();
    assert!(
        took < std::time::Duration::from_secs(10),
        "the chain took {took:?}"
    );
}

/// The tests' spec with `swings` bound as its top formula and the `kick`
/// expectation of its `settled` test replaced by `expectation`.
fn weighed(swings: &str, expectation: &str) -> String {
    spec_of(
        &format!("swings = {swings}\n\n"),
        &[(
            "at_most(step.kick, r().max_offset, label = \"kick\")",
            expectation,
        )],
    )
}

#[test]
fn a_dict_by_key_weighs_each_key_of_a_collection_by_its_own() {
    let swings = "{\"outa\": condition().vdd * 0.05, \"outb\": q(\"0.0225 V\")}";
    let coupled = "at_most(sum(abs(layout().coupling[\"ibias\"]) * swings), q(\"1 fC\"), label = \"ibias_coupling\")";
    // Read across a collection, in sum(...), each(...) and worst(...) and a
    // limit of each key's own, each element's figure by its key's own
    // value: F times V, a charge.
    for taken in [
        coupled,
        "at_most(each(abs(layout().coupling[\"ibias\"]) * swings), q(\"1 fC\"), label = \"{}_coupling\")",
        "at_most(worst(abs(layout().coupling[\"ibias\"]) * swings), q(\"1 fC\"), label = \"coupling\")",
        "at_most(sum(step.levels / swings), q(\"2 V/V\"), label = \"levels\")",
        "at_most(greatest(abs(layout().coupling[\"ibias\"]) * swings), q(\"1 fC\"), label = \"max_coupling\")",
        "at_least(least(step.levels / swings), q(\"0.5 V/V\"), label = \"min_level\")",
        "at_most(peak_to_peak(step.levels / swings), q(\"1 V/V\"), label = \"spread_level\")",
        "at_most(each(abs(layout().coupling[\"ibias\"]) * swings), each(abs(layout().coupling[\"ibias\"]) * swings * 2), label = \"{}_coupling\")",
    ] {
        assert_eq!(
            diagnostics(BENCH, &weighed(swings, taken)),
            Vec::<String>::new(),
            "{taken}"
        );
    }
    let refused = [
        // A quantity of each key, of one dimension, each key a map's key,
        // once, and at least one.
        (
            "{\"outa\": 0.05}",
            coupled,
            "spec:1:19: swings's \"outa\" is a number, and a dict by key holds quantities, each weighing a figure: write it as one, as q(\"0.5 1\")",
        ),
        (
            "{\"outa\": q(\"1 V\"), \"outb\": q(\"1 A\")}",
            coupled,
            "spec:1:37: swings's values are of one dimension, as each use reads one: its \"outa\" is in V and its \"outb\" in A",
        ),
        // Of one kind, as each use is typed in one unit: a level's
        // arithmetic isn't a linear value's, F times dBV meaning nothing.
        (
            "{\"outa\": q(\"1 V\"), \"outb\": q(\"0.0225 dBV\")}",
            coupled,
            "spec:1:37: swings's values are of one kind, as each use is typed in one unit: its \"outa\" is in V, linear, and its \"outb\" in dBV, a level, of one dimension, whose arithmetic differs: state every value in V, or every one in dBV",
        ),
        (
            "{\"outa\": q(\"1 V\"), \"outa\": q(\"2 V\")}",
            coupled,
            "spec:1:29: a dict by key has outa twice",
        ),
        (
            "{\"\": q(\"1 V\")}",
            coupled,
            "spec:1:11: \"\" is no name of a dict by key: a name is a map's key, a string of no control character, as \"outp\" or \"VDD\"",
        ),
        // A key that the file escapes is written as the printer writes it,
        // so that it reads back, not as Rust's Debug, `"bad\u{7}"`.
        (
            "{\"bad\\x07\": q(\"1 V\")}",
            coupled,
            "spec:1:11: \"bad\\u0007\" is no name of a dict by key: a name is a map's key, a string of no control character, as \"outp\" or \"VDD\"",
        ),
        (
            "{}",
            coupled,
            "spec:1:10: a dict by key has a value for each key of the collection that it weighs, at least one, as swings = {\"outp\": output_swing, \"clk\": clock_swing}: it is empty",
        ),
        // Read across a collection alone, whole.
        (
            swings,
            "at_most(swings, q(\"1 V\"), label = \"kick\")",
            "spec:50:31: swings is a dict by key, which an expectation's value across a collection reads at each of its keys, inside each(...), worst(...), sum(...), greatest(...), least(...) or peak_to_peak(...), as sum(abs(layout().coupling[\"inp\"]) * swings)",
        ),
        (
            swings,
            "at_most(swings[\"outa\"], q(\"1 V\"), label = \"kick\")",
            "spec:50:31: swings is a dict by key, which has no fields: swings is a dict by key, which an expectation's value across a collection reads at each of its keys, inside each(...), worst(...), sum(...), greatest(...), least(...) or peak_to_peak(...), as sum(abs(layout().coupling[\"inp\"]) * swings)",
        ),
        (
            swings,
            "at_most(each({\"a\": swings}), q(\"1 V\"), label = \"{}_kick\")",
            "spec:50:42: swings is a dict by key, which an expectation's value across a collection reads at each of its keys, inside each(...), worst(...), sum(...), greatest(...), least(...) or peak_to_peak(...), as sum(abs(layout().coupling[\"inp\"]) * swings)",
        ),
        (
            swings,
            "at_most(sum(swings), q(\"1 V\"), label = \"kick\")",
            "spec:50:35: sum(...) adds several figures: a path across a map's or a list's elements, of a measure's result or of the layout's coupling into a net, as sum(abs(layout().coupling[\"ibias\"])) or sum(curve.current_budget), each element's figure, or an expression of it",
        ),
        // Of its dimension, which the product carries.
        (
            swings,
            "at_most(sum(abs(layout().coupling[\"ibias\"]) * swings), q(\"1 fF\"), label = \"ibias_coupling\")",
            "spec:50:78: ibias_coupling's value is in F*V and its limit in fF, two dimensions: hold a figure to a limit of its own dimension",
        ),
    ];
    for (swings, expectation, why) in refused {
        assert_eq!(
            diagnostics(BENCH, &weighed(swings, expectation)),
            [why],
            "{swings}, {expectation}"
        );
    }
    // Each use typed at every entry's unit, as the runner reads each key's,
    // as a table's at every case's: a power past a unit expression's
    // bounds at a later entry's, yV^20 a power of ten of -480, which the
    // first's V doesn't reach.
    let powered = "at_most(sum(abs(layout().coupling[\"ibias\"]) * swings ** 20), q(\"1 F*V^20\"), label = \"ibias_coupling\")";
    assert_eq!(
        diagnostics(
            BENCH,
            &weighed(
                "{\"outa\": q(\"1 V\"), \"outb\": to(q(\"1 V\"), \"yV\")}",
                powered
            )
        ),
        [
            "spec:50:69: where swings is at its key \"outb\", in yV: can't raise yV (at 50:69) to the power 20 (at 50:79): unit \"yV^20\": an exponent or a power of ten past range; an exponent of a dimensioned value is a fraction of whole numbers up to 99, as (1/3)"
        ]
    );
    // Every dict that a value names is read at one key, the collection's,
    // so the dicts take their entries of one key together: a yV beside a V
    // at each key, never two, whose product would be past the bounds.
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                "low = {\"outa\": to(q(\"1 V\"), \"yV\"), \"outb\": q(\"1 V\")}\nhigh = {\"outa\": q(\"1 V\"), \"outb\": to(q(\"1 V\"), \"yV\")}\n\n",
                &[(
                    "at_most(step.kick, r().max_offset, label = \"kick\")",
                    "at_most(sum(abs(layout().coupling[\"ibias\"]) * low ** 10 * high ** 10), q(\"1 F*V^20\"), label = \"ibias_coupling\")",
                )],
            )
        ),
        Vec::<String>::new()
    );
    // No other formula reads it, nor a bench binds one.
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_of(
                &format!("swings = {swings}\ntwice = swings * 2\n\n"),
                &[(
                    "at_most(step.kick, r().max_offset, label = \"kick\")",
                    &coupled.replace("* swings", "* twice"),
                )],
            )
        ),
        [
            "spec:2:9: swings is a dict by key, which an expectation's value across a collection reads at each of its keys, inside each(...), worst(...), sum(...), greatest(...), least(...) or peak_to_peak(...), as sum(abs(layout().coupling[\"inp\"]) * swings)"
        ]
    );
    assert_eq!(
        diagnostics(&bench_of(&format!("swings = {swings}\n\n"), &[]), SPEC),
        [
            "bench:1:10: swings binds a dict by key, which a spec's expectations read across a collection: a bench has no expectations"
        ]
    );
    // It prints as its file writes it, keys in their order, broken where it
    // doesn't fit, and reads back.
    let long = "{\"outp\": condition().vdd * 0.05, \"outn\": condition().vdd * 0.05, \"clk\": condition().vdd, \"clkb\": condition().vdd}";
    let formatted = crate::format(&weighed(long, coupled), crate::File::Spec).expect("formats");
    assert!(
        formatted.starts_with(
            "swings = {\n    \"outp\": condition().vdd * 0.05,\n    \"outn\": condition().vdd * 0.05,\n    \"clk\": condition().vdd,\n    \"clkb\": condition().vdd,\n}\n"
        ),
        "{formatted}"
    );
    let read = read_spec(&formatted).expect("reads");
    let Some(formula::Value::Keyed(keyed)) = &read.formulas[0].value else {
        panic!("swings is a dict by key");
    };
    let keys: Vec<&str> = keyed.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(keys, ["outp", "outn", "clk", "clkb"]);
    // A model, as a GUI edits the proto: its keys each a map's, once, at
    // least one, and of a spec alone.
    let mut twice = read.clone();
    let Some(formula::Value::Keyed(edited)) = &mut twice.formulas[0].value else {
        panic!("swings is a dict by key");
    };
    edited.entries[1].name = "outp".to_string();
    let mut none = read.clone();
    let Some(formula::Value::Keyed(emptied)) = &mut none.formulas[0].value else {
        panic!("swings is a dict by key");
    };
    emptied.entries.clear();
    let messages = |spec: &crate::model::Spec| -> Vec<String> {
        crate::structure::spec(spec)
            .iter()
            .map(|d| d.message.clone())
            .collect()
    };
    assert_eq!(messages(&twice), ["a dict by key has outp twice"]);
    assert_eq!(messages(&none), [crate::names::KEYED_EMPTY]);
    let mut bench = read_bench(BENCH).expect("the bench reads");
    bench.formulas.push(read.formulas[0].clone());
    let faults: Vec<String> = crate::structure::bench(&bench)
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(
        faults,
        [
            "swings binds a dict by key, which a spec's expectations read across a collection: a bench has no expectations"
        ]
    );
}
