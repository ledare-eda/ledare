// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The printer's tests (print.rs): the canonical text that it writes, and
//! its two properties, that `print(read(t))` is `t` for every canonical
//! text `t`, and that `read(print(m))` is `m` but for its places and its
//! expressions' texts, whose trees, as Ruff's parser reads them, are equal.
//! They hold on every fixture of the format's tests that reads (tests.rs's
//! `diagnostics` round-trips each), on Ledare's own files, and on models
//! made at random from every message and field of the model, which a walk
//! of their descriptors holds the generator to.

use std::collections::BTreeSet;
use std::sync::Arc;

use buffa::{EnumValue, Inline, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::{DynamicMessage, Value};
use reference_kinds::{Kind, Reach};
use ruff_python_ast::comparable::ComparableExpr;
use ruff_text_size::{TextRange, TextSize};

use crate::model::{
    Activity, AfterLayout, Argument, Axis, AxisNames, Bench, Binding, Case, ConditionOverride,
    Conditions, ConnectionRef, Controlled, DcState, Derived, Driver, Dut, Element, Expectation,
    Expression, Expressions, Fixture, FixtureParameter, FixtureUse, Flag, Formula, Gradients,
    GridPoint, Instance, Keyed, Label, LabelSide, Measure, MonteCarlo, Names, Numbers, Passive,
    PiecewiseLinear, PiecewiseLinearPoint, Place, PointRow, Points, Pulse, Range, Reason,
    Reference, References, RunOnly, Source, SourcesFor, Spec, Sweep, Switch, Table, Test,
    Tolerance, Wire, WireStep, argument, axis, element, expectation, formula, label, measure,
    source, tolerance, wire_step,
};
use crate::model::{
    Altered, Column, Look, NetGroup, Query, Seeds, Simulate, Simulated, Window, WiringAblation,
    monte_carlo, query, simulated,
};
use crate::print::{float, quote};
use crate::{
    File, check_bench, format, print_bench, print_look, print_spec, read_bench, read_look,
    read_spec,
};

// ---------------------------------------------------------------------------
// The properties.
// ---------------------------------------------------------------------------

/// `text` parsed as the reader parses an expression, as if in parentheses.
fn parsed(text: &str) -> ruff_python_parser::Parsed<ruff_python_ast::ModExpression> {
    let range = TextRange::up_to(TextSize::new(u32::try_from(text.len()).expect("short")));
    ruff_python_parser::parse_parenthesized_expression_range(text, range)
        .unwrap_or_else(|error| panic!("{text:?} parses: {error}"))
}

/// That `a` and `b`, two models' expressions' texts in the order of a walk,
/// are of equal trees, but for their places and parentheses.
fn same_trees(a: &[String], b: &[String]) {
    assert_eq!(a.len(), b.len(), "as many expressions: {a:?} and {b:?}");
    for (a, b) in a.iter().zip(b) {
        let (left, right) = (parsed(a), parsed(b));
        assert!(
            ComparableExpr::from(left.expr()) == ComparableExpr::from(right.expr()),
            "{a:?} and {b:?} are of one tree"
        );
    }
}

/// `model`'s expressions' texts, in the order of the model, taken out of it
/// with every place.
fn stripped_bench(model: &Bench) -> (Bench, Vec<String>) {
    let (mut model, mut texts) = (model.clone(), Vec::new());
    crate::walk::bench(&mut model, &mut |e| texts.push(std::mem::take(&mut e.text)));
    (model, texts)
}

fn stripped_spec(model: &Spec) -> (Spec, Vec<String>) {
    let (mut model, mut texts) = (model.clone(), Vec::new());
    crate::walk::spec(&mut model, &mut |e| texts.push(std::mem::take(&mut e.text)));
    (model, texts)
}

fn stripped_look(model: &Look) -> (Look, Vec<String>) {
    let (mut model, mut texts) = (model.clone(), Vec::new());
    crate::walk::look(&mut model, &mut |e| texts.push(std::mem::take(&mut e.text)));
    (model, texts)
}

/// That `model` prints as a text that reads back to it, but for places and
/// expressions' texts, whose trees are equal, and that prints again as
/// itself, as `format` gives it; the text.
pub(crate) fn round_trips_bench(model: &Bench) -> String {
    let printed = print_bench(model);
    let read = read_bench(&printed)
        .unwrap_or_else(|errors| panic!("the printed bench reads: {errors:?}\n{printed}"));
    assert_eq!(
        print_bench(&read),
        printed,
        "the printed bench is canonical"
    );
    assert_eq!(format(&printed, File::Bench), Ok(printed.clone()));
    let ((model, texts), (read, again)) = (stripped_bench(model), stripped_bench(&read));
    assert_eq!(read, model, "the printed bench reads back\n{printed}");
    same_trees(&texts, &again);
    printed
}

/// As [`round_trips_bench`], of a look.
pub(crate) fn round_trips_look(model: &Look) -> String {
    let printed = print_look(model);
    let read = read_look(&printed)
        .unwrap_or_else(|errors| panic!("the printed look reads: {errors:?}\n{printed}"));
    assert_eq!(print_look(&read), printed, "the printed look is canonical");
    assert_eq!(format(&printed, File::Look), Ok(printed.clone()));
    let ((model, texts), (read, again)) = (stripped_look(model), stripped_look(&read));
    assert_eq!(read, model, "the printed look reads back\n{printed}");
    same_trees(&texts, &again);
    printed
}

/// As [`round_trips_bench`], of a spec.
pub(crate) fn round_trips_spec(model: &Spec) -> String {
    let printed = print_spec(model);
    let read = read_spec(&printed)
        .unwrap_or_else(|errors| panic!("the printed spec reads: {errors:?}\n{printed}"));
    assert_eq!(print_spec(&read), printed, "the printed spec is canonical");
    assert_eq!(format(&printed, File::Spec), Ok(printed.clone()));
    let ((model, texts), (read, again)) = (stripped_spec(model), stripped_spec(&read));
    assert_eq!(read, model, "the printed spec reads back\n{printed}");
    same_trees(&texts, &again);
    printed
}

// ---------------------------------------------------------------------------
// The canonical text.
// ---------------------------------------------------------------------------

#[test]
fn the_format_s_fixtures_print_as_texts_that_read_back() {
    let bench = round_trips_bench(&read_bench(crate::tests::BENCH).expect("the bench reads"));
    let spec = round_trips_spec(&read_spec(crate::tests::SPEC).expect("the spec reads"));
    // Their canonical texts are fixed points of formatting.
    assert_eq!(format(&bench, File::Bench), Ok(bench.clone()));
    assert_eq!(format(&spec, File::Spec), Ok(spec.clone()));
    // The spec's limit that its fixture breaks over two lines fits on one.
    assert!(spec.contains("r().max_offset / process().threshold_gradient,"));
}

const UNTIDY_BENCH: &str = r#"follower=fixture(ground=net('vss'),labels=[label(net('vdd'),at=term("VDD.p")),label(net("vdd"),at=port('DUT.vdd')),label(net("vss"),at=term("VDD.n")),label(net("vss"),at=term("VIN.n")),label(net("vss"),at=port("DUT.vss"))],wires=[wire(net('inp'),[term("VIN.p"),port("DUT.inp")]),wire(net("inp"),[port("DUT.out")])],elements={"DUT":dut(at=(16,10),flip=False,turn=0),"VDD":vsource((condition().vdd),at=(6,4)),'VIN':vsource(condition() . vdd/2,ac=q('1 V'),at=(6,14),),},parameters=[common_mode:=parameter( 'V' )],doc='A follower.')
bench(measurements={"offset":amplifier_offset(follower,inp=net("inp"),held=net('out'),at=pvt(supply=1,temperature=27.0,corner="tt")),
"gain":loop_gain(testbench(follower,common_mode=(condition().vdd)/2),currents=[source('VDD')],start=q("1 Hz")*1E0,per_decade=0x14,),})
"#;

const TIDY_BENCH: &str = r#"follower = fixture(
    parameters = [common_mode := parameter("V")],
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": vsource(condition().vdd / 2, ac = q("1 V"), at = (6, 14)),
    },
    wires = [
        wire(net("inp"), [term("VIN.p"), port("DUT.inp")]),
        wire(net("inp"), [port("DUT.out")]),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("DUT.vss")),
    ],
    doc = "A follower.",
)

bench(
    measurements = {
        "offset": amplifier_offset(
            follower,
            inp = net("inp"),
            held = net("out"),
            at = pvt(corner = "tt", temperature = 27, supply = 1.0),
        ),
        "gain": loop_gain(
            testbench(follower, common_mode = condition().vdd / 2),
            currents = [source("VDD")],
            start = q("1 Hz") * 1.0,
            per_decade = 20,
        ),
    },
)
"#;

const UNTIDY_SPEC: &str = r#"spec(tests={"t":test(expect=[at_most(((3*sigma(offsets . offset))),r().max_offset,label='o',),],measures=[offsets:=monte_carlo(bench().offset,samples=50)],
    conditions=(corners()*temperatures(-40,27.5))*supplies(1,0.9),),},no_activity="x",dc_states={"follower":dc_state(bench().follower,typical=True,steered=port("inp"))},activities={},)"#;

const TIDY_SPEC: &str = r#"spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, steered = port("inp")),
    },
    no_activity = "x",
    tests = {
        "t": test(
            conditions = corners() * temperatures(-40, 27.5) * supplies(1.0, 0.9),
            measures = [offsets := monte_carlo(bench().offset, samples = 50)],
            expect = [at_most(3 * sigma(offsets.offset), r().max_offset, label = "o")],
        ),
    },
)
"#;

#[test]
fn bench_and_spec_file_comments_round_trip() {
    let line = "Long file comment. ".repeat(10);
    let line = line.trim_end();
    let written_comment = format!("#\n# hello\n#  hello\n#hello\n# {line}\n\n");
    let canonical_comment = format!("#\n# hello\n#  hello\n# hello\n# {line}\n\n");
    let bench_text = format!("{written_comment}{UNTIDY_BENCH}");
    let bench = read_bench(&bench_text).unwrap();
    assert_eq!(bench.file_comment, ["", "hello", " hello", "hello", line]);
    let expected = format!("{canonical_comment}{TIDY_BENCH}");
    assert_eq!(round_trips_bench(&bench), expected);
    assert_eq!(format(&bench_text, File::Bench), Ok(expected));

    let spec_text = format!("{written_comment}{UNTIDY_SPEC}");
    let spec = read_spec(&spec_text).unwrap();
    assert_eq!(spec.file_comment, bench.file_comment);
    let expected = format!("{canonical_comment}{TIDY_SPEC}");
    assert_eq!(round_trips_spec(&spec), expected);
    assert_eq!(format(&spec_text, File::Spec), Ok(expected));
}

#[test]
fn print_writes_the_canonical_text() {
    // Spacing, line breaks, trailing commas, quotes, the keywords' order,
    // redundant parentheses, numbers' spellings, default flip and turn,
    // an empty dict of a hook, and a product of axes grouped.
    let bench = read_bench(UNTIDY_BENCH).expect("the bench reads");
    assert_eq!(print_bench(&bench), TIDY_BENCH);
    assert_eq!(
        format(UNTIDY_BENCH, File::Bench),
        Ok(TIDY_BENCH.to_string())
    );
    assert_eq!(round_trips_bench(&bench), TIDY_BENCH);
    let spec = read_spec(UNTIDY_SPEC).expect("the spec reads");
    assert_eq!(print_spec(&spec), TIDY_SPEC);
    assert_eq!(format(UNTIDY_SPEC, File::Spec), Ok(TIDY_SPEC.to_string()));
    assert_eq!(round_trips_spec(&spec), TIDY_SPEC);
    // A text that doesn't read is its diagnostics.
    let refused = format("spec(tests = {})  # a note\n", File::Spec).expect_err("a comment");
    assert_eq!(refused.len(), 1);
    assert!(refused[0].message.starts_with("a comment:"));
}

const UNTIDY_PULSE: &str = r#"gate = fixture(ground = net("vss"), elements = {"DUT": dut(at = (16, 10)), "VG": vsource(q("0 V"), transient = pulse(q("0 V"), condition().vdd, period = 2 * q("21e-9 s"), width = (q("11e-9 s") - q("1e-9 s")) - q("100e-12 s"), fall = q("100e-12 s"), rise = q("100e-12 s"), delay = q("1e-9 s")), ac = q("1 V"), at = (6, 4)), "VH": vsource(q("0 V"), transient = pulse(q("0 V"), q("1 V"), delay = q("0 s"), rise = q("0 s"), fall = q("0 s"), width = q("0 s"), period = q("0 s")), at = (6, 14))}, wires = [wire(net("g"), [term("VG.p"), port("DUT.g")])], labels = [label(net("vss"), at = term("VG.n")), label(net("vss"), at = port("DUT.vss"))])

bench(measurements = {})
"#;

const TIDY_PULSE: &str = r#"gate = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VG": vsource(
            q("0 V"),
            ac = q("1 V"),
            transient = pulse(
                q("0 V"),
                condition().vdd,
                delay = q("1e-9 s"),
                rise = q("100e-12 s"),
                fall = q("100e-12 s"),
                width = q("11e-9 s") - q("1e-9 s") - q("100e-12 s"),
                period = 2 * q("21e-9 s"),
            ),
            at = (6, 4),
        ),
        "VH": vsource(
            q("0 V"),
            transient = pulse(
                q("0 V"),
                q("1 V"),
                delay = q("0 s"),
                rise = q("0 s"),
                fall = q("0 s"),
                width = q("0 s"),
                period = q("0 s"),
            ),
            at = (6, 14),
        ),
    },
    wires = [
        wire(net("g"), [term("VG.p"), port("DUT.g")]),
    ],
    labels = [
        label(net("vss"), at = term("VG.n")),
        label(net("vss"), at = port("DUT.vss")),
    ],
)

bench(
    measurements = {},
)
"#;

#[test]
fn a_sources_pulse_prints_after_its_ac_with_its_times_in_order() {
    // Its keywords in its signature's order, `ac` before `transient`, and a
    // pulse's times as SPICE orders them; broken where it doesn't fit.
    let bench = read_bench(UNTIDY_PULSE).expect("the bench reads");
    assert_eq!(print_bench(&bench), TIDY_PULSE);
    assert_eq!(
        format(UNTIDY_PULSE, File::Bench),
        Ok(TIDY_PULSE.to_string())
    );
    assert_eq!(round_trips_bench(&bench), TIDY_PULSE);
}

const UNTIDY_PIECEWISE_LINEAR: &str = r#"gate = fixture(ground = net("vss"), elements = {"DUT": dut(at = (16, 10)), "VG": vsource(q("0 V"), transient = piecewise_linear([ (q("0 s"),q("0 V")) ,(q("1e-9 s"), q("0 V")),  (q("1e-9 s") + q("100e-12 s"), condition().vdd)]), at = (6, 4)), "VH": vsource(q("1 V"), transient = piecewise_linear([(q("0 s"), q("1 V"))]), at = (6, 14))}, wires = [wire(net("g"), [term("VG.p"), port("DUT.g")])], labels = [label(net("vss"), at = term("VG.n")), label(net("vss"), at = port("DUT.vss"))])

bench(measurements = {})
"#;

const TIDY_PIECEWISE_LINEAR: &str = r#"gate = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VG": vsource(
            q("0 V"),
            transient = piecewise_linear(
                [
                    (q("0 s"), q("0 V")),
                    (q("1e-9 s"), q("0 V")),
                    (q("1e-9 s") + q("100e-12 s"), condition().vdd),
                ],
            ),
            at = (6, 4),
        ),
        "VH": vsource(q("1 V"), transient = piecewise_linear([(q("0 s"), q("1 V"))]), at = (6, 14)),
    },
    wires = [
        wire(net("g"), [term("VG.p"), port("DUT.g")]),
    ],
    labels = [
        label(net("vss"), at = term("VG.n")),
        label(net("vss"), at = port("DUT.vss")),
    ],
)

bench(
    measurements = {},
)
"#;

#[test]
fn a_sources_piecewise_linear_waveform_prints_its_points_in_order_as_pairs() {
    // Its one argument a list of its points, each a pair in parentheses,
    // broken where it doesn't fit, a point to a line.
    let bench = read_bench(UNTIDY_PIECEWISE_LINEAR).expect("the bench reads");
    assert_eq!(print_bench(&bench), TIDY_PIECEWISE_LINEAR);
    assert_eq!(
        format(UNTIDY_PIECEWISE_LINEAR, File::Bench),
        Ok(TIDY_PIECEWISE_LINEAR.to_string())
    );
    assert_eq!(round_trips_bench(&bench), TIDY_PIECEWISE_LINEAR);
}

#[test]
fn formulas_print_first_one_to_a_line_and_a_blank_line_after_them() {
    // As Stick's printer writes a diagram's formulas: one to a line, as
    // their expressions print, then a blank line; a bench's fixtures after
    // them; a product of conditions as a test's.
    let untidy_bench = format!(
        "half=(condition().vdd)/2\nquarter =half/ 2\n{}",
        UNTIDY_BENCH.replace("common_mode=(condition().vdd)/2", "common_mode=quarter")
    );
    let tidy_bench = format!(
        "half = condition().vdd / 2\nquarter = half / 2\n\n{}",
        TIDY_BENCH.replace("common_mode = condition().vdd / 2", "common_mode = quarter")
    );
    assert_eq!(format(&untidy_bench, File::Bench), Ok(tidy_bench.clone()));
    round_trips_bench(&read_bench(&tidy_bench).expect("reads"));
    let untidy_spec = format!(
        "pvt=(corners()*temperatures(-40,27.5))\nhigh=r().max_offset*2\n{}",
        UNTIDY_SPEC
            .replace(
                "(corners()*temperatures(-40,27.5))*supplies",
                "pvt*supplies"
            )
            .replace("r().max_offset,label", "high,label")
    );
    let tidy_spec = format!(
        "pvt = corners() * temperatures(-40, 27.5)\nhigh = r().max_offset * 2\n\n{}",
        TIDY_SPEC
            .replace(
                "corners() * temperatures(-40, 27.5) * supplies",
                "pvt * supplies"
            )
            .replace("r().max_offset, label", "high, label")
    );
    assert_eq!(format(&untidy_spec, File::Spec), Ok(tidy_spec.clone()));
    round_trips_spec(&read_spec(&tidy_spec).expect("reads"));
    // A formula that doesn't fit is broken before its operators in the
    // parentheses that a statement at the top needs, as Stick's is; a call,
    // which its own bracket continues, needs none.
    let long = "r().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa * r().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb / 2";
    let call = format!("to({long}, \"m\")");
    let spec = format!(
        "budget = {long}\nlimit = {call}\n\nspec(tests = {{\"t\": test(expect = [at_most(budget, limit, label = \"x\")])}})\n"
    );
    let expected = r#"budget = (
    r().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa * r().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
    / 2
)
limit = to(
    r().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa * r().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
    / 2,
    "m",
)

spec(
    tests = {
        "t": test(
            expect = [at_most(budget, limit, label = "x")],
        ),
    },
)
"#;
    let model = read_spec(&spec).expect("reads");
    assert_eq!(print_spec(&model), expected);
    assert_eq!(round_trips_spec(&model), expected);
    // Its place is its first character's, inside the parentheses.
    let read = read_spec(expected).expect("reads");
    let Some(formula::Value::Expression(budget)) = &read.formulas[0].value else {
        panic!("a value");
    };
    assert_eq!((budget.place.line, budget.place.column), (2, 5));
    // One that fits, 97 characters, stays on its line.
    let fits = format!("x = {}", ["p().y"; 12].join(" + "));
    assert!(fits.len() <= crate::WIDTH);
    let text = format!(
        "{fits}\n\nspec(tests = {{\"t\": test(expect = [at_most(x, x, label = \"x\")])}})\n"
    );
    assert!(
        format(&text, File::Spec)
            .expect("formats")
            .starts_with(&format!("{fits}\n\n"))
    );
}

#[test]
fn a_formula_is_charged_its_binding_and_the_parentheses_that_break_it() {
    // 36 operands and `signs` signs, 251 and the signs alone as the format
    // writes them, and 2 more as a formula's, its `=` and the parentheses
    // that break it: 3 signs, 256, read and format; 4, 257, are refused at
    // the formula's expression, whose text as written reads alone.
    let spec = |signs: usize| {
        format!(
            "x = {}\n\nspec(tests = {{\"t\": test(expect = [at_most(x, x, label = \"x\")])}})\n",
            grouped(36, signs)
        )
    };
    let formatted = format(&spec(3), File::Spec).expect("256 formats");
    assert!(formatted.starts_with("x = (\n"), "{formatted}");
    assert_eq!(format(&formatted, File::Spec), Ok(formatted.clone()));
    let refused = read_spec(&spec(4)).expect_err("257 is refused");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0]
            .message
            .starts_with("as the format writes it, without the parentheses that its tree doesn't need, more than 256"),
        "{refused:?}"
    );
    assert_eq!(refused[0].at.map(|at| (at.line, at.column)), Some((1, 5)));
}

/// A spec whose one test expects `expectation`.
fn spec_expecting(expectation: &str) -> String {
    format!("spec(tests = {{\"t\": test(expect = [{expectation}])}})")
}

#[test]
fn print_breaks_what_does_not_fit() {
    // A long prose string is a block, a word longer than a line alone on
    // its line (prose_tests.rs).
    let long = "x".repeat(110);
    let spec = format!(
        "spec(no_activity = \"{long}\", tests = {{\"t\": test(expect = [
            at_least(max(r().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, r().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, r().ccccccccccccccc), r().aaaaaaaaaaaaaaaaaaaa * r().bbbbbbbbbbbbbbbbbbbbbbbb * (condition().vdd / 2) / process().threshold_gradient - q(\"1 V\"), label = \"l\", doc = \"{long}\"),
            at_most(-(r().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa + r().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb), q(\"1 V\"), label = \"m\"),
        ], doc = \"short\")}})"
    );
    let expected = format!(
        r#"spec(
    no_activity = """
        {long}
    """,
    tests = {{
        "t": test(
            expect = [
                at_least(
                    max(
                        r().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa,
                        r().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb,
                        r().ccccccccccccccc,
                    ),
                    r().aaaaaaaaaaaaaaaaaaaa * r().bbbbbbbbbbbbbbbbbbbbbbbb * (condition().vdd / 2)
                    / process().threshold_gradient
                    - q("1 V"),
                    label = "l",
                    doc = """
                        {long}
                    """,
                ),
                at_most(
                    -(
                        r().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
                        + r().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
                    ),
                    q("1 V"),
                    label = "m",
                ),
            ],
            doc = "short",
        ),
    }},
)
"#
    );
    let model = read_spec(&spec).expect("the spec reads");
    assert_eq!(print_spec(&model), expected);
    round_trips_spec(&model);
    // A list and a dict that fit stay on one line, in a test, which is
    // always broken.
    let short = "at_least(q(\"1 V\"), q(\"1 V\"), label = \"a\")";
    let printed = print_spec(&read_spec(&spec_expecting(short)).expect("reads"));
    assert_eq!(
        printed,
        format!(
            "spec(\n    tests = {{\n        \"t\": test(\n            expect = [{short}],\n        ),\n    }},\n)\n"
        )
    );
}

#[test]
fn parentheses_stand_where_precedence_needs_them() {
    // Each expression as written, and as it prints.
    let cases = [
        ("(a * b) / c", "a * b / c"),
        ("a * (b / c)", "a * (b / c)"),
        ("a - (b - c)", "a - (b - c)"),
        ("(a - b) - c", "a - b - c"),
        ("a + (b * c)", "a + b * c"),
        ("(a + b) * c", "(a + b) * c"),
        ("-(a ** b)", "-a ** b"),
        ("(-a) ** b", "(-a) ** b"),
        ("a ** (b ** c)", "a ** b ** c"),
        ("(a ** b) ** c", "(a ** b) ** c"),
        ("2 ** -1", "2 ** -1"),
        ("(2) ** (-(1))", "2 ** -1"),
        ("-(-a)", "--a"),
        ("+(-a)", "+-a"),
        ("a * -b", "a * -b"),
        ("-(a * b)", "-(a * b)"),
        ("a - -b", "a - -b"),
        ("((q(\"1 V\")))", "q(\"1 V\")"),
        ("q(\"1 V\")+q(\"2 V\")", "q(\"1 V\") + q(\"2 V\")"),
        ("abs((a + b))", "abs(a + b)"),
        ("to((a / b), 'm')", "to(a / b, \"m\")"),
        ("p ( ) . x", "p().x"),
        ("pi ()", "pi()"),
        (
            "0x10 + 1_000 + 00 + 1E3 + .5 + 5. + 2.50",
            "16 + 1000 + 0 + 1000.0 + 0.5 + 5.0 + 2.5",
        ),
    ];
    for (written, printed) in cases {
        let model = read_spec(&spec_expecting(&format!(
            "at_most({written}, q(\"1 V\"), label = \"x\")"
        )))
        .unwrap_or_else(|errors| panic!("{written} reads: {errors:?}"));
        let text = round_trips_spec(&model);
        assert!(
            text.contains(&format!("at_most({printed}, q(\"1 V\"), label = \"x\")")),
            "{written} prints as {printed}:\n{text}"
        );
    }
    // A statistic and a map's key, which only an expectation reads.
    let model = read_spec(&spec_expecting(
        "at_most(3*sigma( a . b ) + levels . currents [ 'V\"DD' ], q(\"1 V\"), label = \"x\")",
    ))
    .expect("reads");
    assert!(round_trips_spec(&model).contains("3 * sigma(a.b) + levels.currents[\"V\\\"DD\"],"));
}

#[test]
fn strings_print_as_json_writes_them() {
    assert_eq!(
        quote("a\"b\\c\nd\r\t\u{8}\u{c}\u{1}\u{1f}é😀'\u{7f}"),
        "\"a\\\"b\\\\c\\nd\\r\\t\\b\\f\\u0001\\u001fé😀'\u{7f}\""
    );
    // A doc and a label, each read from a string of escapes in single
    // quotes, print in double quotes with JSON's escapes alone.
    let spec = spec_expecting(
        r#"at_most(q("1 V"), q("1 V"), label = '\x41b\x2d', doc = 'it\'s "q" \\ \n\t\x01 é 😀')"#,
    );
    let text = round_trips_spec(&read_spec(&spec).expect("reads"));
    assert!(
        text.contains(r#"label = "Ab-""#),
        "the label prints in JSON's escapes:\n{text}"
    );
    assert!(
        text.contains(r#"doc = "it's \"q\" \\ \n\t\u0001 é 😀""#),
        "the doc prints in JSON's escapes:\n{text}"
    );
}

#[test]
fn numbers_print_as_python_writes_them() {
    // Python's repr of each.
    let floats = [
        (0.1, "0.1"),
        (1.0, "1.0"),
        (1e16, "1e+16"),
        (1e15, "1000000000000000.0"),
        (1e-5, "1e-05"),
        (1e-4, "0.0001"),
        (0.00015, "0.00015"),
        (2.5e-7, "2.5e-07"),
        (1.5e300, "1.5e+300"),
        (5e-324, "5e-324"),
        (f64::MAX, "1.7976931348623157e+308"),
        (123456789.0, "123456789.0"),
        (12345.678, "12345.678"),
        (0.1 + 0.2, "0.30000000000000004"),
        (1e22, "1e+22"),
        (9_007_199_254_740_993.0, "9007199254740992.0"),
        (f64::INFINITY, "1e999"),
        (-0.0, "-0.0"),
    ];
    for (value, written) in floats {
        assert_eq!(float(value), written, "{value:e}");
    }
    // Each reads back to its bits, as many at random do.
    let mut random = Random(7);
    let values = floats
        .iter()
        .map(|(value, _)| value.abs())
        .chain((0..2000).map(|_| f64::from_bits(random.next() >> 1)))
        .filter(|value| !value.is_nan());
    for value in values {
        let written = float(value);
        let parsed = parsed(&written);
        let ruff_python_ast::Expr::NumberLiteral(number) = parsed.expr() else {
            panic!("{written} is a number");
        };
        let ruff_python_ast::Number::Float(read) = number.value else {
            panic!("{written} is a float");
        };
        assert_eq!(read.to_bits(), value.to_bits(), "{written}");
    }
    // A temperature that is whole is an integer; a supply is a float.
    let spec = "spec(tests = {\"t\": test(conditions = temperatures(-40.0, 27, 27.5, 1e20, -0.0) \
                * supplies(1, 0.9, 1e-5), expect = [at_most(q(\"1 V\"), q(\"1 V\"), label = \"x\")])})";
    let text = round_trips_spec(&read_spec(spec).expect("reads"));
    assert!(
        text.contains("temperatures(-40, 27, 27.5, 1e+20, 0) * supplies(1.0, 0.9, 1e-05)"),
        "{text}"
    );
}

#[test]
fn a_list_of_no_expressions_is_refused_and_a_list_of_no_names_round_trips() {
    // The settling instance's samples, a list of expressions, as a GUI
    // could empty it: the printer writes it as [], which reads as a list of
    // no names, so that it wouldn't read back as itself, and the check
    // refuses it, saying which form holds an empty list.
    fn samples(model: &mut Bench) -> &mut argument::Value {
        let settling = model
            .measurements
            .iter_mut()
            .find(|instance| instance.r#type.name == "settling")
            .expect("a settling instance");
        let argument = settling
            .arguments
            .iter_mut()
            .find(|argument| argument.name == "samples")
            .expect("its samples");
        argument.value.as_mut().expect("a value")
    }
    let read = read_bench(crate::tests::BENCH).expect("reads");
    let mut empty = read.clone();
    let argument::Value::Expressions(written) = samples(&mut empty).clone() else {
        panic!("samples is a list of expressions");
    };
    *samples(&mut empty) = argument::Value::Expressions(Box::new(Expressions {
        values: Vec::new(),
        place: written.place.clone(),
        ..Default::default()
    }));
    assert!(print_bench(&empty).contains("samples = []"));
    let messages: Vec<String> = check_bench(&empty, &crate::tests::schema())
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(
        messages,
        [
            "samples is a list of no expressions, which a file writes as [], a list of no names: hold an empty list as References of no names"
        ]
    );
    // As References of no names, it is taken, and round-trips.
    let mut none = read.clone();
    *samples(&mut none) = argument::Value::References(Box::default());
    assert_eq!(
        check_bench(&none, &crate::tests::schema()),
        Vec::new(),
        "an empty list of names is taken"
    );
    let printed = round_trips_bench(&none);
    assert!(printed.contains("samples = []"), "{printed}");
}

/// The text of the runfile that the variable `variable` names.
fn runfile(variable: &str) -> String {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set"));
    let file = runfiles.rlocation(&path).expect("the runfile");
    std::fs::read_to_string(file).expect("the file")
}

#[test]
fn ledare_s_own_files_are_canonical() {
    // The signoff tests' loaded inverter's, which ledare/spec's
    // data_spec_test reads (ledare/tests/data_spec_test).
    for (variable, file) in [("LOADED_BENCH", File::Bench), ("LOADED_SPEC", File::Spec)] {
        let text = runfile(variable);
        assert_eq!(
            format(&text, file),
            Ok(text.clone()),
            "{variable} is canonical: `bazel run //:format` formats it"
        );
    }
}

// ---------------------------------------------------------------------------
// Models made at random.
// ---------------------------------------------------------------------------

/// SplitMix64, seeded, so that a run repeats.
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

    /// True `percent` times in 100.
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// Names that a file may bind, the format's words among them, as no name is
/// reserved.
const NAMES: &[&str] = &[
    "follower",
    "loop",
    "offset",
    "x",
    "layout",
    "max",
    "mean",
    "sigma",
    "q",
    "pi",
    "p",
    "bench",
    "fixture",
    "test",
    "doc",
    "at",
    "condition",
    "match",
];

/// Names that no file can write bare: Python's own words, as written and
/// as their characters normalize, and one that normalizes to another name.
const UNWRITABLE: &[&str] = &["if", "in", "class", "None", "ｉｆ", "ｃｌａｓｓ", "ﬁx"];

/// Characters of strings, each that JSON escapes and brackets among them.
const CHARACTERS: &[char] = &[
    'a', 'b', 'Z', ' ', '"', '\\', '\n', '\t', '\r', '\u{1}', '\u{1f}', '\u{7f}', 'é', '✓', '😀',
    '\'', '#', '{', '}', '\u{8}', '\u{c}', '\u{2028}', '(', ')', '[', ']',
];

const UNITS: &[&str] = &["m", "V", "V/V", "Hz", "s", "1", "A", "%/mm"];

const QUANTITIES: &[&str] = &[
    "1 V",
    "0.95 V",
    "1e9 H",
    "-40 degC",
    "5e-05 V",
    "10 mV/(%/mm)",
    "1  V",
    "0 A",
];

/// Words of prose: plain, unicode, quotes and brackets, and names that no
/// file can write bare, which a string holds as any word.
const PROSE: &[&str] = &[
    "The",
    "offset",
    "of",
    "a",
    "pair,",
    "is",
    "held",
    "to",
    "its",
    "limit.",
    "é",
    "😀",
    "✓",
    "Ω",
    "μV",
    "\"quoted\"",
    "''",
    "x\"\"y",
    "(see",
    "below)",
    "#",
    "{}",
    "[1]",
    "50%",
    "it's",
    "—",
    "ﬁx",
    "ｉｆ",
    "doc",
    "=",
];

/// The kinds of prose string that [`Maker::prose`] makes: wrap-safe, which
/// a block writes exactly, then those that stay a `"..."` string, each for
/// what it holds, and the strings of any characters that a label is.
const PROSE_KINDS: &[&str] = &[
    "wrap-safe",
    "leading or trailing whitespace",
    "two spaces",
    "whitespace but a space",
    "one line break",
    "line breaks but two",
    "a backslash",
    "three quotes",
    "a control character",
    "any characters",
];

/// Makes models at random, every field of each message set or unset.
struct Maker {
    random: Random,
    count: usize,
    /// How many prose strings of each of `PROSE_KINDS` it made.
    kinds: Vec<usize>,
}

/// A number that `drawn` alone gives, by which a maker chooses among names
/// without a draw of its own, so that its seed makes what it made.
fn chosen(drawn: &str) -> usize {
    drawn.bytes().map(usize::from).sum()
}

impl Maker {
    fn chance(&mut self, percent: u64) -> bool {
        self.random.chance(percent)
    }

    fn below(&mut self, n: usize) -> usize {
        self.random.below(n)
    }

    fn place(&mut self) -> MessageField<Place, Inline<Place>> {
        let mut next = || u32::try_from(self.random.below(1000) + 1).expect("small");
        Place {
            line: next(),
            column: next(),
            start: next(),
            end: next(),
            ..Default::default()
        }
        .into()
    }

    /// A name of `NAMES`, or one with a number, not among `used`, but
    /// those of `barred`.
    fn name(&mut self, used: &mut Vec<String>, barred: &[&str]) -> String {
        loop {
            self.count += 1;
            let base = *self.random.pick(NAMES);
            let name = if self.chance(2) {
                self.random.pick(UNWRITABLE).to_string()
            } else if self.chance(50) {
                base.to_string()
            } else {
                format!("{base}{}", self.count)
            };
            if !used.contains(&name) && !barred.contains(&name.as_str()) {
                used.push(name.clone());
                return name;
            }
        }
    }

    fn element_name(&mut self, used: &mut Vec<String>) -> String {
        loop {
            self.count += 1;
            let base = *self.random.pick(&["DUT", "VDD", "VIN", "CL", "R", "LF"]);
            let name = if self.chance(50) {
                base.to_string()
            } else {
                format!("{base}{}", self.count)
            };
            if !used.contains(&name) {
                used.push(name.clone());
                return name;
            }
        }
    }

    /// Any string, an empty one too.
    fn string(&mut self) -> String {
        (0..self.below(10))
            .map(|_| *self.random.pick(CHARACTERS))
            .collect()
    }

    /// A string that isn't blank: a doc's, a reason's or a label's.
    fn words(&mut self) -> String {
        format!(
            "{}{}",
            self.random.pick(&["The", "a", "Its", "x"]),
            self.string()
        )
    }

    fn doc(&mut self) -> String {
        if self.chance(50) {
            self.prose()
        } else {
            String::new()
        }
    }

    /// A prose string, a doc's or a reason's, never blank: wrap-safe, of a
    /// paragraph or several, short or long, now and then a word longer than
    /// a line among it; or of each kind that keeps it a `"..."` string,
    /// short or long; or of any characters (`PROSE_KINDS`).
    fn prose(&mut self) -> String {
        let count = if self.chance(50) {
            1 + self.below(6)
        } else {
            20 + self.below(60)
        };
        let mut words: Vec<String> = (0..count)
            .map(|_| self.random.pick(PROSE).to_string())
            .collect();
        if self.chance(5) {
            let at = self.below(words.len() + 1);
            words.insert(at, "w".repeat(100 + self.below(40)));
        }
        // What stands between the words: a space, or, of a string of
        // paragraphs, now and then a paragraph's break.
        let paragraphs = self.chance(30);
        let mut gaps: Vec<String> = (1..words.len())
            .map(|_| {
                if paragraphs && self.chance(10) {
                    "\n\n"
                } else {
                    " "
                }
                .to_string()
            })
            .collect();
        let kind = if self.chance(50) {
            0
        } else {
            1 + self.below(PROSE_KINDS.len() - 1)
        };
        self.kinds[kind] += 1;
        let (mut before, mut after) = (String::new(), String::new());
        if kind != 0 && gaps.is_empty() {
            words.push("x".to_string());
            gaps.push(" ".to_string());
        }
        let gap = self.below(gaps.len().max(1));
        let word = self.below(words.len());
        match PROSE_KINDS[kind] {
            "wrap-safe" => {}
            "leading or trailing whitespace" => {
                let blank = self
                    .random
                    .pick(&[" ", "\n", "\t", "\n\n", "  ", "\u{3000}"])
                    .to_string();
                if self.chance(50) {
                    before = blank;
                } else {
                    after = blank;
                }
            }
            "two spaces" => gaps[gap] = "  ".to_string(),
            "whitespace but a space" => {
                let blank = *self.random.pick(&[
                    "\t", "\u{a0}", "\u{3000}", "\u{2028}", "\u{c}", "\r", "\u{85}", "\u{b}",
                ]);
                if self.chance(50) {
                    gaps[gap] = blank.to_string();
                } else {
                    words[word].push_str(blank);
                    words[word].push('x');
                }
            }
            "one line break" => gaps[gap] = "\n".to_string(),
            "line breaks but two" => {
                gaps[gap] = self
                    .random
                    .pick(&["\n\n\n", "\n\n\n\n", "\n \n", "\r\n\r\n"])
                    .to_string();
            }
            "a backslash" => {
                let escape = *self.random.pick(&["\\", "\\n", "\\\""]);
                words[word].push_str(escape);
            }
            "three quotes" => words[word].push_str("\"\"\""),
            "a control character" => {
                let control = *self.random.pick(&["\u{1}", "\u{7f}", "\u{1b}", "\u{0}"]);
                words[word].push_str(control);
            }
            _ => return self.words(),
        }
        let mut text = before;
        for (index, word) in words.iter().enumerate() {
            if index > 0 {
                text.push_str(&gaps[index - 1]);
            }
            text.push_str(word);
        }
        text.push_str(&after);
        text
    }

    fn reference(&mut self, name: String) -> Reference {
        Reference {
            name,
            place: self.place(),
            ..Default::default()
        }
    }

    /// A reference of `kind`, by a name of its form that `drawn` chooses, as
    /// the reader takes no other.
    fn referred(&mut self, kind: Kind, drawn: &str) -> Reference {
        let names: &[&str] = match kind {
            Kind::Net => &["inp", "out", "vdd", "d[3]", "M1.d", "DUT/X1/mid"],
            Kind::Terminal => &["VDD.p", "DUT/M1.g", "DUT/X1/M2.d"],
            Kind::PartPort => &["DUT.inp", "DUT/X1.out", "DUT/X1/X2.out"],
            Kind::Part => &["X1", "M_2"],
            Kind::OwnPort | Kind::PortGroup | Kind::DutPortGroup => &["inp", "outputs"],
            Kind::Source => &["VDD", "VIN"],
            Kind::ExtractedNet => &["DUT/bias.t1", "DUT/a_12_30#"],
        };
        Reference {
            kind: crate::references::held(kind),
            ..self.reference(names[chosen(drawn) % names.len()].to_string())
        }
    }

    /// A reference of the kind that `drawn` chooses, or `drawn` as a string.
    fn named(&mut self, drawn: String) -> Reference {
        match Kind::ALL.get(chosen(&drawn) % (Kind::ALL.len() + 3)) {
            Some(kind) => self.referred(*kind, &drawn),
            None => self.reference(drawn),
        }
    }

    /// A net of the file's own scope, by its name.
    fn net(&mut self) -> String {
        let drawn = if self.chance(80) {
            (*self
                .random
                .pick(&["inp", "out", "vdd", "vss", "n1", "DUT.y"]))
            .to_string()
        } else {
            self.string()
        };
        match Kind::Net.check(&drawn, Reach::Local) {
            Ok(()) => drawn,
            Err(_) => "d[3]".to_string(),
        }
    }

    /// A string as Python writes one, in either quotes, raw or not, or each
    /// character an escape, `\x28` for `(`.
    fn literal(&mut self, value: &str) -> String {
        if self.chance(20) {
            let escaped: String = value
                .chars()
                .map(|c| match c as u32 {
                    code @ 0..=0xff => format!("\\x{code:02x}"),
                    code @ 0x100..=0xffff => format!("\\u{code:04x}"),
                    code => format!("\\U{code:08x}"),
                })
                .collect();
            format!("\"{escaped}\"")
        } else if !value.contains(['\\', '\'', '"', '\n', '\r']) && self.chance(50) {
            let prefix = if self.chance(30) { "r" } else { "" };
            format!("{prefix}'{value}'")
        } else {
            quote(value)
        }
    }

    /// An expression at one of the reader's limits, or one past it: a sum
    /// whose canonical text is about 1000 bytes long, calls about 32
    /// deep, signs about 64 deep, and, of a spec's, a key of escaped
    /// brackets.
    fn boundary(&mut self, statistics: bool) -> String {
        match self.below(if statistics { 7 } else { 6 }) {
            3 => grouped(33 + self.below(6), self.below(6)),
            4 => {
                // Groups nested to the left, which the format leaves out.
                let deep = 29 + self.below(6);
                format!("{}x{}", "(".repeat(deep), "+x)".repeat(deep))
            }
            5 => {
                // Groups side by side, of signs.
                let signs = 1 + self.below(8);
                vec![format!("({}x)", "-".repeat(signs)); 20 + self.below(20)].join("*")
            }
            0 => vec!["1e15"; 46 + self.below(4)].join("+"),
            1 => {
                let deep = 31 + self.below(3);
                format!("{}x{}", "abs(".repeat(deep), ")".repeat(deep))
            }
            2 => format!("{}x", "-".repeat(61 + self.below(6))),
            _ => format!(
                "levels.currents[\"{}\"]",
                "\\x28".repeat(30 + self.below(40))
            ),
        }
    }

    /// Whitespace between tokens, which an expression's parentheses allow
    /// over lines.
    fn space(&mut self) -> &'static str {
        self.random.pick(&["", " ", " ", "  ", "\n", "\n\t "])
    }

    fn leaf(&mut self, statistics: bool) -> String {
        let path = |maker: &mut Maker| {
            let root = *maker.random.pick(&[
                "p()",
                "r()",
                "condition()",
                "layout()",
                "process()",
                "loop",
                "offsets",
            ]);
            let field = *maker.random.pick(NAMES);
            format!("{root}{}.{}{field}", maker.space(), maker.space())
        };
        if self.chance(1) {
            return self.boundary(statistics);
        }
        match self.below(if statistics { 10 } else { 8 }) {
            0 => self
                .random
                .pick(&[
                    "0",
                    "7",
                    "42",
                    "1_000",
                    "0x1F",
                    "0o17",
                    "0b101",
                    "00",
                    "9223372036854775807",
                ])
                .to_string(),
            1 => {
                let exponent = self.below(600) as i32 - 300;
                let value = (self.random.next() >> 11) as f64 / (1u64 << 53) as f64;
                let written = format!("{:e}", value * 10f64.powi(exponent));
                self.random
                    .pick(&[
                        written.as_str(),
                        "0.5",
                        ".5",
                        "5.",
                        "1e9",
                        "1E-3",
                        "2.50",
                        "1e999",
                    ])
                    .to_string()
            }
            2 => {
                let quantity = *self.random.pick(QUANTITIES);
                format!("q({})", self.literal(quantity))
            }
            3 => self.random.pick(NAMES).to_string(),
            4 | 5 => path(self),
            6 => "pi()".to_string(),
            7 => format!("{}()", self.random.pick(&["p", "condition"])) + ".vdd",
            8 => {
                let key = self.string();
                let key = self.literal(&key);
                format!("{}[{}{key}{}]", path(self), self.space(), self.space())
            }
            _ => {
                let statistic = *self.random.pick(&[
                    "sigma",
                    "mean",
                    "threshold_sensitivity",
                    "current_factor_sensitivity",
                ]);
                format!("{statistic}({})", path(self))
            }
        }
    }

    /// An expression's text, untidy: spaces, lines, redundant
    /// parentheses, numbers spelled in each of Python's ways.
    fn text(&mut self, depth: usize, statistics: bool) -> String {
        if depth == 0 || self.chance(30) {
            return self.leaf(statistics);
        }
        let operand = |maker: &mut Maker| maker.text(depth - 1, statistics);
        match self.below(6) {
            0 | 1 => {
                let op = *self.random.pick(&["+", "-", "*", "/", "**"]);
                let (left, right) = (operand(self), operand(self));
                format!("{left}{}{op}{}{right}", self.space(), self.space())
            }
            2 => format!("{}{}", self.random.pick(&["-", "+"]), operand(self)),
            3 => {
                let function = *self.random.pick(&["abs", "exp", "ln", "log10", "sqrt"]);
                format!("{function}({}{})", self.space(), operand(self))
            }
            4 => {
                let function = *self.random.pick(&["max", "min", "to"]);
                let first = operand(self);
                let second = if function == "to" {
                    let unit = *self.random.pick(UNITS);
                    self.literal(unit)
                } else {
                    operand(self)
                };
                let comma = if self.chance(30) { "," } else { "" };
                format!("{function}({first},{}{second}{comma})", self.space())
            }
            _ => format!("({}{}{})", self.space(), operand(self), self.space()),
        }
    }

    fn expression(&mut self, statistics: bool) -> Expression {
        Expression {
            text: self.text(3, statistics),
            place: self.place(),
            ..Default::default()
        }
    }

    fn expressions(&mut self) -> MessageField<Expression, Inline<Expression>> {
        self.expression(false).into()
    }

    /// A finite double, whole or not, small or large, of either sign.
    fn number(&mut self) -> f64 {
        match self.below(4) {
            0 => self.below(400) as f64 - 200.0,
            1 => *self
                .random
                .pick(&[0.9, 1.0, 1.1, -0.0, 27.5, 1e20, 1e-300, 1e300]),
            _ => {
                let value = f64::from_bits(self.random.next());
                if value.is_finite() { value } else { 1.5 }
            }
        }
    }

    fn fixture_use(&mut self, fixtures: &[String]) -> MessageField<FixtureUse, Inline<FixtureUse>> {
        let mut bound = Vec::new();
        let name = fixtures[self.below(fixtures.len())].clone();
        let parameters = (0..self.below(3))
            .map(|_| Binding {
                name: self.name(&mut bound, &[]),
                place: self.place(),
                value: self.expressions(),
                ..Default::default()
            })
            .collect();
        FixtureUse {
            fixture: self.reference(name).into(),
            parameters,
            ..Default::default()
        }
        .into()
    }

    /// A product of conditions' axes, each a formula's name now and then.
    fn axes(&mut self, count: usize, formulas: &[String]) -> Vec<Axis> {
        (0..count)
            .map(|_| {
                let names = |maker: &mut Maker| Names {
                    names: (0..maker.below(3))
                        .map(|_| {
                            let corner = maker.string();
                            maker.reference(corner)
                        })
                        .collect(),
                    ..Default::default()
                };
                let numbers = |maker: &mut Maker| Numbers {
                    values: (0..maker.below(3) + 1).map(|_| maker.number()).collect(),
                    ..Default::default()
                };
                let kind = match self.below(7) {
                    0 => axis::Kind::Corners(Box::new(names(self))),
                    1 => axis::Kind::PassiveCorners(Box::new(names(self))),
                    2 => axis::Kind::Temperatures(Box::new(numbers(self))),
                    3 => axis::Kind::Supplies(Box::new(numbers(self))),
                    4 => {
                        // An axis of the block's own, of any name, the
                        // condition's own now and then, and its values
                        // quantities written in place, or any expression.
                        let name = if self.chance(10) {
                            self.random.pick(crate::names::CONDITION_OWN).to_string()
                        } else {
                            self.name(&mut Vec::new(), &[])
                        };
                        let values = (0..self.below(3) + 1)
                            .map(|_| {
                                if self.chance(80) {
                                    let unit = *self.random.pick(&["A", "uA", "1", "V", "mV/V"]);
                                    Expression {
                                        text: format!(
                                            "q(\"{} {unit}\")",
                                            crate::print::float(self.number())
                                        ),
                                        place: self.place(),
                                        ..Default::default()
                                    }
                                } else {
                                    self.expression(false)
                                }
                            })
                            .collect();
                        axis::Kind::Sweep(Box::new(Sweep {
                            name: self.reference(name).into(),
                            values,
                            ..Default::default()
                        }))
                    }
                    5 => {
                        // A table of points, valid most of the time so random
                        // specs with `points(...)` round-trip, with occasional
                        // structural faults (reserved name, ragged row, or a
                        // non-quantity expression).
                        let valid = self.chance(85);
                        let name = if !valid && self.chance(30) {
                            self.random.pick(crate::names::CONDITION_OWN).to_string()
                        } else {
                            self.name(&mut Vec::new(), &[])
                        };
                        let col_count = self.below(3) + 1;
                        let mut used_cols = Vec::new();
                        let columns: Vec<Reference> = (0..col_count)
                            .map(|_| {
                                let col = if !valid && self.chance(25) {
                                    self.random.pick(crate::names::CONDITION_OWN).to_string()
                                } else {
                                    self.name(&mut used_cols, &[])
                                };
                                self.reference(col)
                            })
                            .collect();
                        let row_count = self.below(3) + 1;
                        let rows: Vec<PointRow> = (0..row_count)
                            .map(|_| {
                                let len = if !valid && self.chance(25) {
                                    col_count + 1
                                } else {
                                    col_count
                                };
                                let values = (0..len)
                                    .map(|_| {
                                        if valid || self.chance(70) {
                                            let unit =
                                                *self.random.pick(&["A", "uA", "1", "V", "mV/V"]);
                                            Expression {
                                                text: format!(
                                                    "q(\"{} {unit}\")",
                                                    crate::print::float(self.number())
                                                ),
                                                place: self.place(),
                                                ..Default::default()
                                            }
                                        } else {
                                            self.expression(false)
                                        }
                                    })
                                    .collect();
                                PointRow {
                                    values,
                                    place: self.place(),
                                    ..Default::default()
                                }
                            })
                            .collect();
                        axis::Kind::Points(Box::new(Points {
                            name: self.reference(name).into(),
                            columns,
                            rows,
                            ..Default::default()
                        }))
                    }
                    _ => {
                        // A formula's of the file's, or any name, an
                        // unwritable one too.
                        let name = if !formulas.is_empty() && self.chance(70) {
                            self.random.pick(formulas).clone()
                        } else {
                            self.name(&mut Vec::new(), &[])
                        };
                        axis::Kind::Formula(Box::new(self.reference(name)))
                    }
                };
                Axis {
                    place: self.place(),
                    kind: Some(kind),
                    ..Default::default()
                }
            })
            .collect()
    }

    /// A formula's value at one of the printer's boundaries: a sum that
    /// fits on its line or just doesn't, which the printer parenthesizes,
    /// or one at the guard's charge, which the parentheses raise by one.
    fn formula_boundary(&mut self, name: &str) -> String {
        if self.chance(50) {
            // `name = ` and `p().x + ` an operand, the last without ` + `,
            // from 3 short of the line's width to 3 past it.
            let room = crate::print::WIDTH - name.len() - 3;
            let width = room - 3 + self.below(7);
            let mut operands = vec!["p().x".to_string()];
            while operands.join(" + ").len() + 8 <= width {
                operands.push("p().x".to_string());
            }
            let short = width.saturating_sub(operands.join(" + ").len());
            if let Some(last) = operands.last_mut() {
                last.push_str(&"x".repeat(short));
            }
            operands.join(" + ")
        } else {
            // 7n - 1 + signs as the format writes it, and 2 more as a
            // formula's, its `=` and its parentheses: 255 to 259, of which
            // 255 and 256 read.
            grouped(36, 2 + self.below(5))
        }
    }

    /// The formulas of a file, of `names` bound so far, each a value's, or
    /// a product of conditions where `conditions`, as a spec's are, and now
    /// and then a bench's too, which its structure refuses.
    fn formulas(&mut self, names: &mut Vec<String>, conditions: bool) -> Vec<Formula> {
        let mut bound: Vec<String> = Vec::new();
        (0..self.below(4))
            .map(|_| {
                let name = self.name(names, &[]);
                let value = if self.chance(if conditions { 30 } else { 3 }) {
                    let count = self.below(4);
                    let axes = self.axes(count, &bound);
                    formula::Value::Conditions(Box::new(Conditions {
                        axes,
                        ..Default::default()
                    }))
                } else if self.chance(10) {
                    formula::Value::Expression(Box::new(Expression {
                        text: self.formula_boundary(&name),
                        place: self.place(),
                        ..Default::default()
                    }))
                } else {
                    let mut text = self.text(3, false);
                    if !bound.is_empty() && self.chance(50) {
                        text = format!("{text} * {}", self.random.pick(&bound));
                    }
                    formula::Value::Expression(Box::new(Expression {
                        text,
                        place: self.place(),
                        ..Default::default()
                    }))
                };
                bound.push(name.clone());
                // After every other draw of the formula's, so that the
                // models before it are as they were: now and then a table
                // in place of its value, of an axis's key and number keys,
                // whole or not.
                let value = if self.chance(15) {
                    let count = self.below(3) + 1;
                    let cases = (0..count)
                        .map(|key| Case {
                            key: if self.chance(20) {
                                key as f64 + 0.5
                            } else {
                                key as f64
                            },
                            place: self.place(),
                            value: self.expression(false).into(),
                            ..Default::default()
                        })
                        .collect();
                    formula::Value::Table(Box::new(Table {
                        key: Expression {
                            text: "condition()[\"case\"]".to_string(),
                            place: self.place(),
                            ..Default::default()
                        }
                        .into(),
                        cases,
                        place: self.place(),
                        ..Default::default()
                    }))
                } else {
                    value
                };
                // And after it, of a formula of conditions, now and then a
                // sum, the products that it adds, each of one axis or more.
                let value = match value {
                    formula::Value::Conditions(mut conditions) if self.chance(25) => {
                        let above = bound[..bound.len() - 1].to_vec();
                        for _ in 0..self.below(2) + 1 {
                            let count = self.below(3) + 1;
                            conditions.added.push(Conditions {
                                axes: self.axes(count, &above),
                                ..Default::default()
                            });
                        }
                        formula::Value::Conditions(conditions)
                    }
                    other => other,
                };
                // And after it, now and then a dict by key in place of its
                // value, a spec's, and rarely a bench's, which its
                // structure refuses: of a map's keys, an element's name or
                // any string, which may be empty, of control characters or
                // twice, which it refuses too.
                let value = if self.chance(if conditions { 20 } else { 1 }) {
                    let mut keys = Vec::new();
                    let entries = (0..self.below(3) + 1)
                        .map(|_| Binding {
                            name: if self.chance(85) {
                                self.element_name(&mut keys)
                            } else {
                                self.string()
                            },
                            place: self.place(),
                            value: self.expression(false).into(),
                            ..Default::default()
                        })
                        .collect();
                    formula::Value::Keyed(Box::new(Keyed {
                        entries,
                        place: self.place(),
                        ..Default::default()
                    }))
                } else {
                    value
                };
                // And after it, now and then a list of axes' names in place
                // of its value, a spec's, and rarely a bench's, which its
                // structure refuses, as it refuses one of none.
                let value = if !matches!(value, formula::Value::Conditions(_))
                    && self.chance(if conditions { 10 } else { 0 })
                {
                    let count = if self.chance(2) { 0 } else { self.below(3) + 1 };
                    formula::Value::Axes(Box::new(Names {
                        names: (0..count).map(|_| self.axis_name()).collect(),
                        ..Default::default()
                    }))
                } else {
                    value
                };
                Formula {
                    name,
                    place: self.place(),
                    value: Some(value),
                    ..Default::default()
                }
            })
            .collect()
    }

    fn bench(&mut self) -> Bench {
        // A fixture and a formula are named apart but now and then, which
        // the structure refuses.
        let mut names = Vec::new();
        let mut formula_names = Vec::new();
        let formulas = self.formulas(&mut formula_names, false);
        if self.chance(80) {
            names.extend(formula_names);
        }
        let fixtures: Vec<Fixture> = (0..self.below(3))
            .map(|_| self.fixture(&mut names))
            .collect();
        let mut used: Vec<String> = fixtures.iter().map(|f| f.name.clone()).collect();
        let fixture_names = if used.is_empty() {
            vec!["follower".to_string()]
        } else {
            used.clone()
        };
        let measurements = (0..self.below(4))
            .map(|_| self.instance(&mut used, &fixture_names))
            .collect();
        Bench {
            file_comment: vec!["A generated bench.".to_string()],
            formulas,
            fixtures,
            measurements,
            ..Default::default()
        }
    }

    fn grid_point(&mut self) -> GridPoint {
        GridPoint {
            x: self.below(80) as i32,
            y: self.below(80) as i32,
            place: self.place(),
            ..Default::default()
        }
    }

    fn connection_ref(&mut self, elements: &[Element]) -> ConnectionRef {
        let part = if !elements.is_empty() && self.chance(80) {
            self.random.pick(elements).name.clone()
        } else {
            (*self.random.pick(&["DUT", "VDD", "VIN", "CL", "R1"])).to_string()
        };
        let name = (*self
            .random
            .pick(&["a", "b", "p", "n", "y", "inp", "out", "vdd", "vss"]))
        .to_string();
        let kind = Kind::connection(part == "DUT");
        ConnectionRef {
            part,
            name,
            kind: crate::references::held(kind),
            place: self.place(),
            ..Default::default()
        }
    }

    fn fixture(&mut self, names: &mut Vec<String>) -> Fixture {
        let mut parameter_names = Vec::new();
        let parameters = (0..self.below(3))
            .map(|_| FixtureParameter {
                name: self.name(&mut parameter_names, &[]),
                place: self.place(),
                dimension: self
                    .random
                    .pick(&["V", "A", "s", "Hz", "1", "V/m", "ohm"])
                    .to_string(),
                ..Default::default()
            })
            .collect();
        let mut element_names = Vec::new();
        let elem_count = 1 + self.below(4);
        let elements: Vec<Element> = (0..elem_count)
            .map(|_| self.element(&mut element_names))
            .collect();
        let wires = (0..self.below(4))
            .map(|_| {
                let net = self.net();
                let steps = (0..self.below(5))
                    .map(|_| {
                        let kind = match self.below(4) {
                            0 => wire_step::Kind::Connection(Box::new(
                                self.connection_ref(&elements),
                            )),
                            1 => wire_step::Kind::Point(Box::new(self.grid_point())),
                            2 => wire_step::Kind::TrackX(self.below(80) as i32),
                            _ => wire_step::Kind::TrackY(self.below(80) as i32),
                        };
                        WireStep {
                            place: self.place(),
                            kind: Some(kind),
                            ..Default::default()
                        }
                    })
                    .collect();
                Wire {
                    net,
                    place: self.place(),
                    steps,
                    doc: self.doc(),
                    ..Default::default()
                }
            })
            .collect();
        let labels = (0..self.below(4))
            .map(|_| {
                let net = self.net();
                let at = if self.chance(50) {
                    label::At::Connection(Box::new(self.connection_ref(&elements)))
                } else {
                    label::At::Point(Box::new(self.grid_point()))
                };
                let side_kind = *self.random.pick(&[
                    LabelSide::LABEL_SIDE_UNSPECIFIED,
                    LabelSide::TOP,
                    LabelSide::BOTTOM,
                    LabelSide::LEFT,
                    LabelSide::RIGHT,
                ]);
                let side_place = if side_kind == LabelSide::LABEL_SIDE_UNSPECIFIED {
                    MessageField::none()
                } else {
                    self.place()
                };
                Label {
                    net,
                    place: self.place(),
                    at: Some(at),
                    side: EnumValue::from(side_kind),
                    side_place,
                    doc: self.doc(),
                    ..Default::default()
                }
            })
            .collect();
        Fixture {
            name: self.name(names, &[]),
            place: self.place(),
            parameters,
            ground: {
                let net = self.string();
                let net = match Kind::Net.check(&net, Reach::Local) {
                    Ok(()) => net,
                    Err(_) => "vss".to_string(),
                };
                Reference {
                    kind: crate::references::held(Kind::Net),
                    ..self.reference(net)
                }
                .into()
            },
            elements,
            wires,
            labels,
            doc: self.doc(),
            ..Default::default()
        }
    }

    fn element(&mut self, names: &mut Vec<String>) -> Element {
        let source = |maker: &mut Maker| {
            let dc = maker.expressions();
            let ac = if maker.chance(50) {
                maker.expressions()
            } else {
                MessageField::none()
            };
            let transient = maker.chance(50).then(|| {
                if maker.chance(50) {
                    source::Transient::Pulse(Box::new(Pulse {
                        initial: maker.expressions(),
                        pulsed: maker.expressions(),
                        delay: maker.expressions(),
                        rise: maker.expressions(),
                        fall: maker.expressions(),
                        width: maker.expressions(),
                        period: maker.expressions(),
                        ..Default::default()
                    }))
                } else {
                    // One point or more, as the reader takes.
                    let points = (0..=maker.below(3))
                        .map(|_| PiecewiseLinearPoint {
                            time: maker.expressions(),
                            value: maker.expressions(),
                            ..Default::default()
                        })
                        .collect();
                    source::Transient::PiecewiseLinear(Box::new(PiecewiseLinear {
                        points,
                        ..Default::default()
                    }))
                }
            });
            let ac_phase = if ac.is_set() && maker.chance(50) {
                maker.expressions()
            } else {
                MessageField::none()
            };
            Source {
                dc,
                ac,
                ac_phase,
                transient,
                ..Default::default()
            }
        };
        let passive = |maker: &mut Maker| Passive {
            value: maker.expressions(),
            ..Default::default()
        };
        let controlled = |maker: &mut Maker| Controlled {
            value: maker.expressions(),
            ..Default::default()
        };
        // Each of its four values, which the reader requires.
        let switch = |maker: &mut Maker| Switch {
            on: maker.expressions(),
            off: maker.expressions(),
            threshold: maker.expressions(),
            width: maker.expressions(),
            ..Default::default()
        };
        let kind = match self.below(10) {
            0 => element::Kind::Dut(Box::default()),
            1 => element::Kind::VoltageSource(Box::new(source(self))),
            2 => element::Kind::CurrentSource(Box::new(source(self))),
            3 => element::Kind::Resistor(Box::new(passive(self))),
            4 => element::Kind::Capacitor(Box::new(passive(self))),
            5 => element::Kind::Inductor(Box::new(passive(self))),
            6 => element::Kind::Switch(Box::new(switch(self))),
            7 => element::Kind::Vcvs(Box::new(controlled(self))),
            8 => element::Kind::Vccs(Box::new(controlled(self))),
            _ => element::Kind::Driver(Box::new(Driver {
                gate: MessageField::some(Dut::default()),
                child: if self.chance(50) {
                    let child = self.element_name(names);
                    MessageField::some(self.referred(Kind::Part, &child))
                } else {
                    MessageField::none()
                },
                input: if self.chance(50) {
                    let port = self.string();
                    MessageField::some(self.reference(port))
                } else {
                    MessageField::none()
                },
                ..Default::default()
            })),
        };
        let at = MessageField::some(self.grid_point());
        let flip = self.chance(40);
        let turn = *self.random.pick(&[0, 90, 180, 270]);
        Element {
            name: self.element_name(names),
            place: self.place(),
            kind: Some(kind),
            doc: self.doc(),
            at,
            flip,
            turn,
            ..Default::default()
        }
    }

    fn instance(&mut self, names: &mut Vec<String>, fixtures: &[String]) -> Instance {
        let arguments = self.arguments();
        let at = self.condition_override();
        let mut types = Vec::new();
        let type_name = self.name(&mut types, &[]);
        Instance {
            name: self.name(names, &[]),
            place: self.place(),
            r#type: self.reference(type_name).into(),
            fixture: self.fixture_use(fixtures),
            arguments,
            at,
            doc: self.doc(),
            ..Default::default()
        }
    }

    /// An instance's arguments, each of a kind, none named `at` or `doc`,
    /// which are the format's keywords.
    fn arguments(&mut self) -> Vec<Argument> {
        self.arguments_with(false)
    }

    fn arguments_with(&mut self, include_sources_for: bool) -> Vec<Argument> {
        let mut keywords = Vec::new();
        let choices = if include_sources_for { 6 } else { 5 };
        (0..self.below(5))
            .map(|_| {
                let name = self.name(&mut keywords, &["at", "doc"]);
                let value = match self.below(choices) {
                    0 => argument::Value::Expression(Box::new(self.expression(false))),
                    // Of none too, which the structure refuses, as a file
                    // writes it as a list of no names.
                    4 => argument::Value::Expressions(Box::new(Expressions {
                        values: (0..self.below(3)).map(|_| self.expression(false)).collect(),
                        place: self.place(),
                        ..Default::default()
                    })),
                    1 => {
                        let name = self.string();
                        argument::Value::Reference(Box::new(self.named(name)))
                    }
                    2 => argument::Value::References(Box::new(References {
                        names: (0..self.below(3))
                            .map(|_| {
                                let name = self.string();
                                self.named(name)
                            })
                            .collect(),
                        place: self.place(),
                        ..Default::default()
                    })),
                    5 => {
                        let group = self.string();
                        let terminal = if self.chance(50) { "p" } else { "n" }.to_string();
                        argument::Value::SourcesFor(Box::new(SourcesFor {
                            group: MessageField::some(self.referred(Kind::DutPortGroup, &group)),
                            sources: (0..self.below(3))
                                .map(|_| {
                                    let source = self.string();
                                    self.referred(Kind::Source, &source)
                                })
                                .collect(),
                            terminal: MessageField::some(self.reference(terminal)),
                            place: self.place(),
                            sources_place: self.place(),
                            ..Default::default()
                        }))
                    }
                    _ => argument::Value::Flag(Box::new(Flag {
                        value: self.chance(50),
                        place: self.place(),
                        ..Default::default()
                    })),
                };
                Argument {
                    name,
                    place: self.place(),
                    value: Some(value),
                    ..Default::default()
                }
            })
            .collect()
    }

    /// An instance's condition of its own, half of the time, which sets
    /// something.
    fn condition_override(&mut self) -> MessageField<ConditionOverride, Inline<ConditionOverride>> {
        if self.chance(50) {
            let corner = self.string();
            let mut over = ConditionOverride {
                place: self.place(),
                corner: if self.chance(50) {
                    self.reference(corner).into()
                } else {
                    MessageField::none()
                },
                temperature: self.chance(50).then(|| self.number()),
                supply: self.chance(50).then(|| self.number()),
                ..Default::default()
            };
            if over.corner.is_unset() && over.temperature.is_none() && over.supply.is_none() {
                over.supply = Some(1.0);
            }
            over.into()
        } else {
            MessageField::none()
        }
    }

    /// A look: its formulas, of values and of conditions, as a spec's, and
    /// its queries, each of a source, now and then of none or of a keyword
    /// that its source doesn't take, which the structure refuses.
    fn look(&mut self) -> Look {
        let mut names = Vec::new();
        let mut formulas = self.formulas(&mut names, true);
        // Now and then a column formula, which reads a plot's vectors
        // (proposals/done/looks.md, step 13).
        if self.chance(30) {
            let name = self.name(&mut names, &[]);
            formulas.push(Formula {
                name,
                place: self.place(),
                value: Some(formula::Value::Expression(Box::new(Expression {
                    text: self.term(),
                    place: self.place(),
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        let conditions: Vec<String> = formulas
            .iter()
            .filter(|f| matches!(f.value, Some(formula::Value::Conditions(_))))
            .map(|f| f.name.clone())
            .collect();
        let values: Vec<String> = formulas
            .iter()
            .filter(|f| matches!(f.value, Some(formula::Value::Expression(_))))
            .map(|f| f.name.clone())
            .collect();
        let mut used = Vec::new();
        let count = self.below(3) + usize::from(!self.chance(3));
        let queries = (0..count)
            .map(|_| self.query(&mut used, &conditions, &values))
            .collect();
        Look {
            file_comment: vec!["A generated look.".to_string()],
            formulas,
            queries,
            ..Default::default()
        }
    }

    /// A product of conditions or a sum of them, a query's `where` or
    /// `conditions`, of the look's formulas of conditions now and then, of
    /// no axis now and then, which the structure refuses.
    fn query_conditions(&mut self, formulas: &[String]) -> Conditions {
        let count = if self.chance(3) { 0 } else { self.below(3) + 1 };
        let axes = self.axes(count, formulas);
        let added = if self.chance(20) {
            let count = self.below(2) + 1;
            vec![Conditions {
                axes: self.axes(count, formulas),
                ..Default::default()
            }]
        } else {
            Vec::new()
        };
        Conditions {
            axes,
            added,
            ..Default::default()
        }
    }

    /// A column's bare term, untidy: `v( net("out") )`, `i(source('VDD'))`, a path
    /// inside the block; now and then a computed one, a difference or a complex
    /// value's phase (proposals/done/looks.md, step 13).
    fn term(&mut self) -> String {
        let word = *self.random.pick(&["v", "i"]);
        let name = if self.chance(90) {
            self.random
                .pick(&[
                    "out",
                    "inp",
                    "VDD",
                    "DUT/tail",
                    "DUT/X1/mid",
                    "DUT/M1.d",
                    "a.b",
                ])
                .to_string()
        } else {
            self.string()
        };
        // Of a kind that the word reads and the name has the form of, of which
        // a random string has none.
        let kinds: &[Kind] = if word == "v" {
            &[
                Kind::Terminal,
                Kind::PartPort,
                Kind::ExtractedNet,
                Kind::Net,
            ]
        } else {
            &[Kind::Terminal, Kind::Source]
        };
        let formed: Vec<Kind> = (kinds.iter().copied())
            .filter(|kind| kind.check(&name, Reach::Inside).is_ok())
            .collect();
        let (kind, name) = match formed.as_slice() {
            [] => (Kind::Terminal, "DUT/M1.d".to_string()),
            several => (several[chosen(&name) % several.len()], name),
        };
        let term = format!(
            "{word}({}{}({}){})",
            self.space(),
            kind.word(),
            self.literal(&name),
            self.space()
        );
        if self.chance(10) {
            format!("{term} - v(net(\"out\"))")
        } else if self.chance(5) {
            format!("phase({term})")
        } else {
            term
        }
    }

    fn query(&mut self, used: &mut Vec<String>, conditions: &[String], values: &[String]) -> Query {
        let name = self.name(used, &[]);
        let kind = self.below(3);
        let source = match kind {
            0 => {
                let test = self.name(&mut Vec::new(), &[]);
                query::Source::Test(Box::new(self.reference(test)))
            }
            1 => {
                let activity = self.string();
                query::Source::Activity(Box::new(self.reference(activity)))
            }
            _ => query::Source::Simulate(Box::new(self.simulate())),
        };
        let source = (!self.chance(2)).then_some(source);
        let chosen = if (kind < 2 && self.chance(50)) || self.chance(2) {
            self.query_conditions(conditions).into()
        } else {
            MessageField::none()
        };
        let planned = if (kind == 2 && self.chance(50)) || self.chance(2) {
            self.query_conditions(conditions).into()
        } else {
            MessageField::none()
        };
        let measure = if (kind == 0 && self.chance(40)) || self.chance(2) {
            let measure = self.string();
            self.reference(measure).into()
        } else {
            MessageField::none()
        };
        // A computed column labelled but now and then, which the structure
        // refuses, and a bare term now and then.
        let columns = (0..self.below(4))
            .map(|_| {
                let text = self.term();
                let computed = !text.starts_with(['v', 'i']) || text.contains(" - ");
                let labelled = if computed {
                    !self.chance(5)
                } else {
                    self.chance(10)
                };
                let (name, place) = if labelled {
                    (format!("column_{}", self.below(1000)), self.place())
                } else {
                    (String::new(), MessageField::none())
                };
                Column {
                    value: Expression {
                        text,
                        place: self.place(),
                        ..Default::default()
                    }
                    .into(),
                    name,
                    place,
                    ..Default::default()
                }
            })
            .collect();
        let window = if self.chance(30) {
            let bound = |maker: &mut Maker| {
                let text = if !values.is_empty() && maker.chance(50) {
                    format!("2 * {}", maker.random.pick(values))
                } else {
                    format!("q({})", maker.literal("100 ns"))
                };
                Expression {
                    text,
                    place: maker.place(),
                    ..Default::default()
                }
            };
            let start = bound(self);
            let stop = if self.chance(2) {
                MessageField::none()
            } else {
                bound(self).into()
            };
            Window {
                start: start.into(),
                stop,
                place: self.place(),
                ..Default::default()
            }
            .into()
        } else {
            MessageField::none()
        };
        let seeds = if self.chance(30) {
            let count = if self.chance(2) { 0 } else { self.below(3) + 1 };
            let mut values: Vec<u32> = Vec::new();
            for _ in 0..count {
                let seed = if self.chance(2) {
                    0
                } else {
                    1 + self.below(40) as u32
                };
                // Twice now and then, which the structure refuses.
                if !values.contains(&seed) || self.chance(5) {
                    values.push(seed);
                }
            }
            Seeds {
                values,
                place: self.place(),
                ..Default::default()
            }
            .into()
        } else {
            MessageField::none()
        };
        let mut names = Vec::new();
        // An activity's query's names but now and then, which its source
        // doesn't take.
        let count = if kind != 1 || self.chance(2) {
            self.below(3)
        } else {
            0
        };
        let named = (0..count)
            .map(|_| {
                let named = if self.chance(90) {
                    loop {
                        let found = format!("code {}", self.below(4096));
                        if !names.contains(&found) {
                            names.push(found.clone());
                            break found;
                        }
                    }
                } else {
                    self.string()
                };
                self.reference(named)
            })
            .collect();
        Query {
            name,
            place: self.place(),
            source,
            r#where: chosen,
            conditions: planned,
            measure,
            columns,
            window,
            keep_bias_point: self.chance(30),
            seeds,
            named,
            doc: self.doc(),
            ..Default::default()
        }
    }

    /// The measures of a query that simulates: each of the bench, altered
    /// or written whole, labelled where it must be but now and then, and
    /// now and then a population.
    fn simulate(&mut self) -> Simulate {
        let mut labels = Vec::new();
        let measures = (0..self.below(3) + usize::from(!self.chance(3)))
            .map(|_| self.simulated(&mut labels))
            .collect();
        Simulate {
            measures,
            place: self.place(),
            ..Default::default()
        }
    }

    /// Now and then a population's `only`, of none or some paths, or its
    /// `without`, of some, each of a device's or an instance's form, in
    /// order and none under another, as the reader reads them.
    fn mask(&mut self) -> Option<monte_carlo::Mask> {
        if self.chance(20) {
            return None;
        }
        let only = self.chance(50);
        let mut paths: Vec<Reference> = Vec::new();
        for path in ["DUT/M1", "DUT/X1/M3", "DUT/XC", "XDRIVER/M2"] {
            if self.chance(50) {
                paths.push(Reference {
                    kind: crate::references::held(Kind::Part),
                    name: path.to_string(),
                    place: self.place(),
                    ..Default::default()
                });
            }
        }
        let paths = if paths.is_empty() && !only {
            vec![Reference {
                kind: crate::references::held(Kind::Part),
                name: "DUT/M1".to_string(),
                place: self.place(),
                ..Default::default()
            }]
        } else {
            paths
        };
        let found = Box::new(References {
            names: paths,
            place: self.place(),
            ..Default::default()
        });
        Some(if only {
            monte_carlo::Mask::Only(found)
        } else {
            monte_carlo::Mask::Without(found)
        })
    }

    /// A wiring ablation's groups, at most two, each of one or two references.
    fn together(&mut self) -> Vec<NetGroup> {
        let mut names = Vec::new();
        (0..self.below(3))
            .map(|_| {
                let first = self.referred(Kind::Net, "DUT/mid");
                let mut nets = vec![first];
                if self.chance(50) {
                    nets.push(self.referred(Kind::Part, "DUT/XD"));
                }
                NetGroup {
                    name: self.name(&mut names, &[]),
                    place: self.place(),
                    nets,
                    ..Default::default()
                }
            })
            .collect()
    }

    fn simulated(&mut self, labels: &mut Vec<String>) -> Simulated {
        let kind = self.below(3);
        let name = if (kind > 0 && !self.chance(2)) || self.chance(20) {
            self.name(labels, &[])
        } else {
            String::new()
        };
        let measure = match kind {
            0 => {
                let instance = self.name(&mut Vec::new(), &[]);
                simulated::Measure::Instance(Box::new(self.reference(instance)))
            }
            1 => {
                let instance = self.name(&mut Vec::new(), &[]);
                let instance = self.reference(instance);
                let mut bound = Vec::new();
                let fixture = (0..self.below(3))
                    .map(|_| Binding {
                        name: self.name(&mut bound, &[]),
                        place: self.place(),
                        value: self.expressions(),
                        ..Default::default()
                    })
                    .collect();
                simulated::Measure::Altered(Box::new(Altered {
                    instance: instance.into(),
                    place: self.place(),
                    arguments: self.arguments_with(true),
                    fixture,
                    at: self.condition_override(),
                    ..Default::default()
                }))
            }
            _ => {
                let mut written = self.instance(&mut Vec::new(), &["follower".to_string()]);
                // Named by its label, but now and then, which the
                // structure refuses; its doc as a bench writes it.
                if !self.chance(2) {
                    written.name = String::new();
                }
                simulated::Measure::Written(Box::new(written))
            }
        };
        let monte_carlo = if self.chance(30) {
            MonteCarlo {
                samples: if self.chance(2) {
                    1
                } else {
                    2 + self.below(60) as u32
                },
                place: self.place(),
                mask: self.mask(),
                ..Default::default()
            }
            .into()
        } else {
            MessageField::none()
        };
        // One population, but now and then two, which the structure refuses.
        let wiring_ablation = if self.chance(if monte_carlo.is_set() { 2 } else { 40 }) {
            WiringAblation {
                place: self.place(),
                largest: self.below(60) as u32,
                together: self.together(),
                ..Default::default()
            }
            .into()
        } else {
            MessageField::none()
        };
        Simulated {
            name,
            place: self.place(),
            measure: Some(measure),
            monte_carlo,
            wiring_ablation,
            ..Default::default()
        }
    }

    fn reason(&mut self) -> MessageField<Reason, Inline<Reason>> {
        if self.chance(50) {
            Reason {
                why: self.prose(),
                place: self.place(),
                ..Default::default()
            }
            .into()
        } else {
            MessageField::none()
        }
    }

    fn spec(&mut self) -> Spec {
        let fixtures = ["follower".to_string(), "open_loop".to_string()];
        let mut formula_names = Vec::new();
        let formulas = self.formulas(&mut formula_names, true);
        let mut hooks = Vec::new();
        let dc_states = (0..self.below(3))
            .map(|_| DcState {
                name: self.name(&mut hooks, &[]),
                place: self.place(),
                fixture: self.fixture_use(&fixtures),
                typical: self.chance(50),
                steered: if self.chance(50) {
                    let port = self.string();
                    self.referred(Kind::OwnPort, &port).into()
                } else {
                    MessageField::none()
                },
                doc: self.doc(),
                ..Default::default()
            })
            .collect();
        let activities = (0..self.below(3))
            .map(|_| Activity {
                name: self.name(&mut hooks, &[]),
                place: self.place(),
                fixture: self.fixture_use(&fixtures),
                stop: self.expressions(),
                step: self.expressions(),
                max_step: if self.chance(50) {
                    self.expressions()
                } else {
                    MessageField::none()
                },
                period: self.expressions(),
                steered: (0..self.below(3))
                    .map(|_| {
                        let port = self.string();
                        self.referred(Kind::OwnPort, &port)
                    })
                    .collect(),
                doc: self.doc(),
                ..Default::default()
            })
            .collect();
        let mut tests = Vec::new();
        Spec {
            file_comment: vec!["A generated spec.".to_string()],
            dc_states,
            no_dc_state: self.reason(),
            activities,
            no_activity: self.reason(),
            no_steering: self.reason(),
            tests: (0..self.below(3))
                .map(|_| self.test(&mut tests, &formula_names))
                .collect(),
            formulas,
            ..Default::default()
        }
    }

    /// An axis's name of a reduction over conditions: of the condition's
    /// own, or of the block's, as the models' sweeps name them.
    fn axis_name(&mut self) -> Reference {
        let name = self
            .random
            .pick(&[
                "corner",
                "passive_corner",
                "temperature",
                "supply",
                "case",
                "input",
            ])
            .to_string();
        self.reference(name)
    }

    /// The axes' names of a reduction over conditions' `over` or `per`: one
    /// or several written in place, now and then a formula's name, of
    /// `formulas`, and rarely none, which the structure refuses.
    fn axis_names(&mut self, formulas: &[String]) -> AxisNames {
        if !formulas.is_empty() && self.chance(20) {
            let name = self.random.pick(formulas).clone();
            return AxisNames {
                formula: self.reference(name).into(),
                ..Default::default()
            };
        }
        let count = if self.chance(2) { 0 } else { self.below(3) + 1 };
        AxisNames {
            names: (0..count).map(|_| self.axis_name()).collect(),
            ..Default::default()
        }
    }

    /// Of a reduction, where `reduced`, now and then its `over` and then
    /// now and then its `per`; and where `misused`, rarely of no
    /// reduction, or `per` alone, which the structure refuses.
    fn over_per(
        &mut self,
        reduced: bool,
        misused: bool,
        formulas: &[String],
    ) -> (Option<AxisNames>, Option<AxisNames>) {
        if !reduced {
            // Rarely, of no reduction, `over` or `per` alone.
            if !(misused && self.chance(1)) {
                return (None, None);
            }
            let names = self.axis_names(formulas);
            return if self.chance(50) {
                (Some(names), None)
            } else {
                (None, Some(names))
            };
        }
        let over = self.chance(40).then(|| self.axis_names(formulas));
        let per = if over.is_some() && self.chance(50) {
            Some(self.axis_names(formulas))
        } else {
            None
        };
        (over, per)
    }

    fn test(&mut self, names: &mut Vec<String>, formulas: &[String]) -> Test {
        let count = self.below(4);
        let conditions = self.axes(count, formulas);
        // A measure named as a formula now and then, which the structure
        // refuses.
        let mut measure_names = if self.chance(80) {
            formulas.to_vec()
        } else {
            Vec::new()
        };
        let measures = (0..self.below(3))
            .map(|_| {
                let instance = {
                    let mut any = Vec::new();
                    let name = self.name(&mut any, &[]);
                    self.reference(name)
                };
                let population = match self.below(3) {
                    0 => Some(measure::Population::MonteCarlo(Box::new(MonteCarlo {
                        samples: *self.random.pick(&[2, 50, 100, u32::MAX]),
                        place: self.place(),
                        ..Default::default()
                    }))),
                    1 => Some(measure::Population::Gradients(Box::new(Gradients {
                        place: self.place(),
                        ..Default::default()
                    }))),
                    _ => None,
                };
                Measure {
                    name: self.name(&mut measure_names, &[]),
                    place: self.place(),
                    instance: instance.into(),
                    population,
                    ..Default::default()
                }
            })
            .collect();
        let expectations = (0..self.below(3) + 1)
            .map(|_| {
                let form = self.below(5);
                let mut limit = || self.expression(true);
                let kind = match form {
                    0 => expectation::Limit::AtLeast(Box::new(limit())),
                    1 => expectation::Limit::AtMost(Box::new(limit())),
                    2 => expectation::Limit::Between(Box::new(Range {
                        low: limit().into(),
                        high: limit().into(),
                        ..Default::default()
                    })),
                    3 => expectation::Limit::Within(Box::new(Tolerance {
                        target: limit().into(),
                        by: Some(tolerance::By::Absolute(Box::new(limit()))),
                        ..Default::default()
                    })),
                    // A relative band or a factor by the drawn tolerance's
                    // text, so that the draws are as they were.
                    _ => {
                        let target = limit().into();
                        let by = Box::new(limit());
                        expectation::Limit::Within(Box::new(Tolerance {
                            target,
                            by: Some(if by.text.len() % 2 == 0 {
                                tolerance::By::Relative(by)
                            } else {
                                tolerance::By::Factor(by)
                            }),
                            ..Default::default()
                        }))
                    }
                };
                let holds = if self.chance(30) {
                    let guideline = self.string();
                    self.reference(guideline).into()
                } else {
                    MessageField::none()
                };
                // Of the words drawn, the characters that a label may hold
                // (`names::label_refusal`), so that the draws are as they
                // were.
                let label: String = self
                    .words()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                let label = if label.is_empty() {
                    "x".to_string()
                } else {
                    label
                };
                let place = self.place();
                let value = self.expression(true);
                let doc = self.doc();
                // After every other draw of the expectation's, so that
                // the models before it are as they were.
                let each = self.chance(10);
                // Whose label holds each key in its `{}`, once, which a
                // model without it the structure refuses, so that each(...)
                // is among the models taken.
                let label = if each { format!("{label}_{{}}") } else { label };
                // And after it, a dict written in the file in place of the
                // value, of figures each under its key.
                let mut keys = Vec::new();
                let entries: Vec<Binding> = if each && self.chance(50) {
                    (0..self.below(3) + 1)
                        .map(|_| Binding {
                            name: self.name(&mut keys, &[]),
                            place: self.place(),
                            value: self.expression(true).into(),
                            ..Default::default()
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                // And after them, worst(...) in place of each(...).
                let every = !each && self.chance(10);
                // And after it, is_true(...), of no limit, in place of
                // the limit drawn.
                let kind = if self.chance(10) {
                    expectation::Limit::IsTrue(true)
                } else {
                    kind
                };
                // And after it, of each(...)'s limit, its bounds each a
                // key's own at times.
                let mut kind = kind;
                if each {
                    let mut own = |bound: &mut Expression| bound.each = self.chance(30);
                    match &mut kind {
                        expectation::Limit::IsTrue(_) => {}
                        expectation::Limit::AtLeast(bound) | expectation::Limit::AtMost(bound) => {
                            own(bound);
                        }
                        expectation::Limit::Between(range) => {
                            own(range.low.get_or_insert_default());
                            own(range.high.get_or_insert_default());
                        }
                        expectation::Limit::Within(tolerance) => {
                            own(tolerance.target.get_or_insert_default());
                            if let Some(by) = crate::band_mut(tolerance) {
                                own(by);
                            }
                        }
                    }
                }
                // And after them, sum(...) in place of each(...) and
                // worst(...).
                let sum = !each && !every && self.chance(10);
                // And after it, greatest(...), least(...), peak_to_peak(...)
                // or greatest_to_least_ratio(...) in place of each(...),
                // worst(...) and sum(...): of one draw, which chooses among
                // the first three as a draw of three did before the fourth,
                // which takes half of peak_to_peak's, so that every other
                // draw is as it was.
                let (greatest, least, peak_to_peak, greatest_to_least_ratio) =
                    if !each && !every && !sum && self.chance(15) {
                        match self.below(6) {
                            0 | 3 => (true, false, false, false),
                            1 | 4 => (false, true, false, false),
                            2 => (false, false, true, false),
                            _ => (false, false, false, true),
                        }
                    } else {
                        (false, false, false, false)
                    };
                // And after them, of a reduction, now and then one over the
                // test's conditions, its over and, now and then, its per.
                let (over, per) = self.over_per(
                    greatest || least || peak_to_peak || greatest_to_least_ratio,
                    true,
                    formulas,
                );
                Expectation {
                    label,
                    place,
                    value: if entries.is_empty() {
                        value.into()
                    } else {
                        MessageField::none()
                    },
                    limit: Some(kind),
                    doc,
                    holds,
                    each,
                    every,
                    sum,
                    greatest,
                    least,
                    peak_to_peak,
                    greatest_to_least_ratio,
                    over: over.into(),
                    per: per.into(),
                    entries,
                    ..Default::default()
                }
            })
            .collect();
        let name = self.name(names, &[]);
        let place = self.place();
        let doc = self.doc();
        // After every other draw of the test's, so that the models before
        // it are as they were: now and then a sum of conditions, the
        // products that it adds after the first, each of one axis or more.
        let mut added = Vec::new();
        if !conditions.is_empty() && self.chance(20) {
            for _ in 0..self.below(2) + 1 {
                let count = self.below(3) + 1;
                added.push(Conditions {
                    axes: self.axes(count, formulas),
                    ..Default::default()
                });
            }
        }
        // And after it, derived values, now and then clashing with a formula
        // or measure (which the structure refuses) and now and then wrapped
        // in one of the five collection reductions, greatest_to_least_ratio
        // taking half of peak_to_peak's draws, as an expectation's does.
        let mut derived_names: Vec<String> = if self.chance(80) {
            formulas
                .iter()
                .chain(measure_names.iter())
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let derived = if self.chance(50) {
            (0..self.below(3) + 1)
                .map(|_| {
                    let (sum, greatest, least, peak_to_peak, greatest_to_least_ratio) =
                        if self.chance(40) {
                            match self.below(8) {
                                0 | 4 => (true, false, false, false, false),
                                1 | 5 => (false, true, false, false, false),
                                2 | 6 => (false, false, true, false, false),
                                3 => (false, false, false, true, false),
                                _ => (false, false, false, false, true),
                            }
                        } else {
                            (false, false, false, false, false)
                        };
                    let name = self.name(&mut derived_names, &[]);
                    let place = self.place();
                    let value = self.expression(true).into();
                    let (over, per) = self.over_per(
                        greatest || least || peak_to_peak || greatest_to_least_ratio,
                        false,
                        formulas,
                    );
                    Derived {
                        name,
                        place,
                        value,
                        sum,
                        greatest,
                        least,
                        peak_to_peak,
                        greatest_to_least_ratio,
                        over: over.into(),
                        per: per.into(),
                        ..Default::default()
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        // And after it, now and then a post-layout subset.
        let after_layout = if self.chance(20) {
            let sub_count = self.below(3);
            let sub_conditions = self.axes(sub_count, formulas);
            let mut sub_added = Vec::new();
            if !sub_conditions.is_empty() && self.chance(30) {
                let count = self.below(2) + 1;
                sub_added.push(Conditions {
                    axes: self.axes(count, formulas),
                    ..Default::default()
                });
            }
            let samples = if sub_conditions.is_empty() || self.chance(50) {
                *self.random.pick(&[2, 20, 50, u32::MAX])
            } else {
                0
            };
            let samples_place = if samples > 0 {
                self.place()
            } else {
                MessageField::none()
            };
            let pdks = if self.chance(50) {
                let mut seen = Vec::new();
                (0..self.below(2) + 1)
                    .map(|_| {
                        let name = self.name(&mut seen, &[]);
                        self.reference(name)
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let why = Reason {
                why: self.prose(),
                place: self.place(),
                ..Default::default()
            }
            .into();
            AfterLayout {
                place: self.place(),
                conditions: sub_conditions,
                added: sub_added,
                samples,
                samples_place,
                pdks,
                why,
                ..Default::default()
            }
            .into()
        } else {
            MessageField::none()
        };
        // Now and then a reading's mark, of the test's own conditions or of
        // none, chosen by the names made so far and drawing nothing from
        // the seed, so that every other model keeps its seed's distribution.
        let run_only = match self.count % 7 {
            0 => RunOnly {
                place: Place {
                    line: 1,
                    column: 1,
                    start: 0,
                    end: 4,
                    ..Default::default()
                }
                .into(),
                ..Default::default()
            }
            .into(),
            1 => RunOnly {
                place: Place {
                    line: 1,
                    column: 1,
                    start: 0,
                    end: 4,
                    ..Default::default()
                }
                .into(),
                conditions: conditions.clone(),
                added: added.clone(),
                ..Default::default()
            }
            .into(),
            _ => MessageField::none(),
        };
        Test {
            name,
            place,
            conditions,
            added,
            measures,
            derived,
            expectations,
            doc,
            after_layout,
            run_only,
            ..Default::default()
        }
    }
}

/// Every field of `message` and of the messages that it holds that is set,
/// by its message's full name and its own.
fn covered(message: &DynamicMessage, seen: &mut BTreeSet<String>) {
    let descriptor = message.pool().message(message.message_index());
    for field in descriptor.fields() {
        let Some(value) = message.field_by_number(field.number()) else {
            continue;
        };
        let values: Vec<&Value> = match value {
            Value::List(items) => items.iter().collect(),
            one => vec![one],
        };
        if values.is_empty() {
            continue;
        }
        seen.insert(format!("{}.{}", descriptor.full_name(), field.name()));
        for value in values {
            if let Value::Message(inner) = value {
                covered(inner, seen);
            }
        }
    }
}

/// How many benches and specs the test makes: each kind of entry, field and
/// form at least a few dozen times, in about 10 s at a load of 15, which
/// format_slow_test runs apart from the crate's other tests (BUILD.bazel).
const MODELS: usize = 200;

#[test]
fn models_made_at_random_print_and_read_back() {
    let pool = Arc::new(
        DescriptorPool::decode(runfile_bytes("FORMAT_DESCRIPTORS").as_slice())
            .expect("the model's descriptors"),
    );
    let mut maker = Maker {
        random: Random(20_261_119),
        count: 0,
        kinds: vec![0; PROSE_KINDS.len()],
    };
    // Of the models taken, their prose strings: those printed as blocks,
    // and of those on one line, the wrap-safe and the rest, which are long,
    // past a line, or not; and the texts as written with a block, which
    // formatted.
    let mut prose = Prose::default();
    let mut seen = BTreeSet::new();
    let (mut taken, mut formatted) = (0, 0);
    // Looks, made by a maker of their own, so that the benches and the specs
    // are those that they were before looks; of them, those taken and the
    // texts formatted.
    let mut looks = Maker {
        random: Random(20_261_210),
        count: 0,
        kinds: vec![0; PROSE_KINDS.len()],
    };
    let (mut looks_taken, mut looks_formatted) = (0, 0);
    // Of the models taken, those with formulas, of conditions, of dicts by
    // key, and those whose formulas the printer parenthesizes; of the
    // texts, those refused as a formula's charge as the format writes it.
    let (mut with_formulas, mut with_conditions, mut with_keyed) = (0, 0, 0);
    let mut with_axes = 0;
    // Of the specs taken, those with a reduction over conditions.
    let mut over_conditions = 0;
    let (mut parenthesized, mut charged) = (0, 0);
    // Of the specs taken, those that sweep an axis of the block's own, or
    // state a table of points.
    let mut swept = 0;
    let mut with_points = 0;
    for _ in 0..MODELS {
        let bench = maker.bench();
        let spec = maker.spec();
        let (bench_taken, spec_taken) = (holds_bench(&bench), holds_spec(&spec));
        taken += usize::from(bench_taken) + usize::from(spec_taken);
        if bench_taken {
            prose.count(&bench_prose(&bench), &print_bench(&bench));
        }
        if spec_taken {
            prose.count(&spec_prose(&spec), &print_spec(&spec));
            swept += usize::from(
                crate::formulas::products(&spec)
                    .into_iter()
                    .flatten()
                    .any(|found| matches!(found.kind, Some(axis::Kind::Sweep(_)))),
            );
            with_points += usize::from(
                crate::formulas::products(&spec)
                    .into_iter()
                    .flatten()
                    .any(|found| matches!(found.kind, Some(axis::Kind::Points(_)))),
            );
            over_conditions +=
                usize::from(spec.tests.iter().any(crate::axes::reduces_over_conditions));
        }
        for (held, formulas, printed) in [
            (bench_taken, &bench.formulas, print_bench(&bench)),
            (spec_taken, &spec.formulas, print_spec(&spec)),
        ] {
            if held && !formulas.is_empty() {
                with_formulas += 1;
                with_conditions += usize::from(
                    formulas
                        .iter()
                        .any(|f| matches!(f.value, Some(formula::Value::Conditions(_)))),
                );
                with_keyed += usize::from(
                    formulas
                        .iter()
                        .any(|f| matches!(f.value, Some(formula::Value::Keyed(_)))),
                );
                with_axes += usize::from(
                    formulas
                        .iter()
                        .any(|f| matches!(f.value, Some(formula::Value::Axes(_)))),
                );
                parenthesized += usize::from(printed.contains(" = (\n"));
            }
        }
        for printed in [
            as_written(|| print_bench(&bench)),
            as_written(|| print_spec(&spec)),
        ] {
            let refused = |errors: Vec<crate::Diagnostic>| {
                errors.iter().any(|e| {
                    e.message
                        .starts_with("as the format writes it, without the parentheses")
                })
            };
            charged += usize::from(
                read_bench(&printed).err().is_some_and(refused)
                    || read_spec(&printed).err().is_some_and(refused),
            );
        }
        for (text, file) in [
            (print_bench(&bench), File::Bench),
            (as_written(|| print_bench(&bench)), File::Bench),
            (print_spec(&spec), File::Spec),
            (as_written(|| print_spec(&spec)), File::Spec),
        ] {
            let took = formats(&text, file);
            formatted += usize::from(took);
            prose.untidy += usize::from(
                took && ["= \"\"\"", "= '''", "= u\"\"\"", "= u'''"]
                    .iter()
                    .any(|opener| text.contains(opener)),
            );
        }
        let look = looks.look();
        let look_taken = holds_look(&look);
        looks_taken += usize::from(look_taken);
        for text in [print_look(&look), as_written(|| print_look(&look))] {
            looks_formatted += usize::from(formats(&text, File::Look));
        }
        // Of the models taken alone, which print and read back, so that
        // every field of every message round-trips.
        for (taken, name, bytes) in [
            (bench_taken, "ledare.format.Bench", bench.encode_to_vec()),
            (spec_taken, "ledare.format.Spec", spec.encode_to_vec()),
            (look_taken, "ledare.format.Look", look.encode_to_vec()),
        ] {
            if !taken {
                continue;
            }
            let index = pool.message_index(name).expect("a message of the model");
            let message = DynamicMessage::decode(Arc::clone(&pool), index, &bytes)
                .expect("the model decodes");
            covered(&message, &mut seen);
        }
    }
    // Benches with `sources_for(...)` arguments, made by a maker of their own
    // so the benches and specs above keep their seed's distribution.
    let mut grouped_benches = Maker {
        random: Random(20_261_218),
        count: 0,
        kinds: vec![0; PROSE_KINDS.len()],
    };
    let mut grouped_taken = 0;
    for _ in 0..40 {
        let mut bench = grouped_benches.bench();
        for inst in &mut bench.measurements {
            inst.arguments = grouped_benches.arguments_with(true);
        }
        if holds_bench(&bench) {
            grouped_taken += 1;
            let index = pool
                .message_index("ledare.format.Bench")
                .expect("a message of the model");
            let message = DynamicMessage::decode(Arc::clone(&pool), index, &bench.encode_to_vec())
                .expect("the model decodes");
            covered(&message, &mut seen);
        }
    }
    assert!(grouped_taken > 10, "{grouped_taken} grouped benches taken");
    // Every field of every message of the model was made in a model taken,
    // which printed and read back, so that none that the printer drops goes
    // unseen.
    let missed: Vec<String> = pool
        .messages()
        .iter()
        .filter(|message| message.full_name().starts_with("ledare.format."))
        .flat_map(|message| {
            message
                .fields()
                .iter()
                .map(|field| format!("{}.{}", message.full_name(), field.name()))
                .collect::<Vec<_>>()
        })
        .filter(|field| !seen.contains(field))
        .collect();
    assert_eq!(missed, Vec::<String>::new(), "fields that no model set");
    // Prose of every kind, which the models taken print in both forms: at
    // this seed, of 1639 strings, 834 wrap-safe and 79 to 99 of each other
    // kind; of the models taken, 244 blocks, 84 of paragraphs, and 205
    // wrap-safe strings that fit on their line, and of those that aren't
    // wrap-safe, each on one line, 196 past it and 209 within it; and 355
    // texts as written, of untidy blocks, formatted.
    let kinds: Vec<(&str, usize)> = PROSE_KINDS
        .iter()
        .copied()
        .zip(maker.kinds.iter().copied())
        .collect();
    assert!(
        kinds.iter().all(|(_, made)| *made > 20)
            && prose.blocks > 100
            && prose.paragraphs > 20
            && prose.blocks - prose.paragraphs > 20
            && prose.safe_one_line > 50
            && prose.long_one_line > 50
            && prose.short_one_line > 50
            && prose.untidy > 100,
        "made of each kind {kinds:?}; of the models taken {prose:?}"
    );
    // Formulas are taken, of values, of conditions and of dicts by key,
    // broken in their parentheses, and refused at the guard's charge that
    // the parentheses raise: 156, 16, 21 and 16 models, and 12 texts, at
    // this seed.
    assert!(
        with_formulas > MODELS / 2
            && with_conditions > 10
            && with_keyed > 10
            && parenthesized > 5
            && charged > 5,
        "{with_formulas} models taken with formulas, {with_conditions} of conditions, {with_keyed} of dicts by key, {parenthesized} parenthesized; {charged} texts refused at a formula's charge"
    );
    // Formulas of lists of axes' names, and reductions over conditions, are
    // taken, which print and read back: 14 and 13 at this seed.
    assert!(
        with_axes > 5 && over_conditions > 5,
        "{with_axes} models taken with a formula of axes' names, {over_conditions} specs with a reduction over conditions"
    );
    // Specs that sweep an axis of the block's own or state a table of points,
    // in any product of their conditions, are taken, which print and read back.
    assert!(swept > 10, "{swept} specs taken that sweep an axis");
    assert!(
        with_points > 5,
        "{with_points} specs taken with a points axis"
    );
    // Looks are taken and formatted, and some refused, as of a query of no
    // source or of a keyword that its source doesn't take: 56 of 200 looks
    // and 134 of 400 texts at this seed.
    assert!(
        (MODELS / 5..MODELS).contains(&looks_taken)
            && (2 * MODELS / 5..2 * MODELS).contains(&looks_formatted),
        "{looks_taken} of {MODELS} looks taken, {looks_formatted} of {} texts formatted",
        2 * MODELS
    );
    // Most models are a checker's to take, and most texts read, and some
    // are refused, past the limits, of names that no file can write or
    // bound twice: 230 of 400 and 512 of 800 at this seed, each(...)'s
    // expectations labelled with their `{}`.
    assert!(
        (MODELS..2 * MODELS).contains(&taken),
        "{taken} of {} models taken",
        2 * MODELS
    );
    assert!(
        (2 * MODELS..4 * MODELS).contains(&formatted),
        "{formatted} of {} texts formatted",
        4 * MODELS
    );
}

/// The prose strings of the models taken, by how the printer writes them.
#[derive(Debug, Default)]
struct Prose {
    /// As a block, and of those, the blocks of paragraphs.
    blocks: usize,
    paragraphs: usize,
    /// On one line: wrap-safe, which fits.
    safe_one_line: usize,
    /// On one line, not wrap-safe: past a line wherever it stands, and
    /// within it.
    long_one_line: usize,
    short_one_line: usize,
    /// The texts as written, of untidy blocks, that formatted.
    untidy: usize,
}

impl Prose {
    /// Counts `strings`, the prose of a model taken, which `printed`, its
    /// canonical text, writes: each block opened ` = """`, which prose
    /// alone is; each that isn't wrap-safe as its `"..."` string; and none
    /// of paragraphs, or past a line, on one line.
    fn count(&mut self, strings: &[String], printed: &str) {
        let opened = printed.matches(" = \"\"\"\n").count();
        let mut blocks = 0;
        for value in strings {
            let quoted = quote(value);
            // Past a line wherever it stands, at 4 columns at least, after
            // `doc = ` and before `,`.
            let long = quoted.chars().count() + 11 > crate::WIDTH;
            if !crate::prose::wrap_safe(value) {
                assert!(
                    printed.contains(&quoted),
                    "{quoted} is on one line:\n{printed}"
                );
                if long {
                    self.long_one_line += 1;
                } else {
                    self.short_one_line += 1;
                }
            } else if long || value.contains("\n\n") {
                assert!(
                    !printed.contains(&quoted),
                    "{quoted} is a block:\n{printed}"
                );
                blocks += 1;
                self.paragraphs += usize::from(value.contains("\n\n"));
            } else if printed.contains(&quoted) {
                self.safe_one_line += 1;
            } else {
                blocks += 1;
            }
        }
        assert_eq!(opened, blocks, "{printed}");
        self.blocks += blocks;
        crate::prose_tests::greedy(printed);
    }
}

/// A bench's prose strings: its entries' docs.
fn bench_prose(bench: &Bench) -> Vec<String> {
    let mut docs: Vec<&str> = Vec::new();
    for fixture in &bench.fixtures {
        docs.push(&fixture.doc);
        docs.extend(fixture.elements.iter().map(|e| e.doc.as_str()));
        docs.extend(fixture.wires.iter().map(|w| w.doc.as_str()));
        docs.extend(fixture.labels.iter().map(|l| l.doc.as_str()));
    }
    docs.extend(bench.measurements.iter().map(|m| m.doc.as_str()));
    docs.into_iter()
        .filter(|doc| !doc.is_empty())
        .map(str::to_string)
        .collect()
}

/// A spec's prose strings: its entries' docs and its reasons.
fn spec_prose(spec: &Spec) -> Vec<String> {
    let mut docs: Vec<&str> = Vec::new();
    docs.extend(spec.dc_states.iter().map(|s| s.doc.as_str()));
    docs.extend(spec.activities.iter().map(|a| a.doc.as_str()));
    for test in &spec.tests {
        docs.push(&test.doc);
        if let Some(reason) = test
            .after_layout
            .as_option()
            .and_then(|after| after.why.as_option())
        {
            docs.push(&reason.why);
        }
        docs.extend(test.expectations.iter().map(|e| e.doc.as_str()));
    }
    for reason in [&spec.no_dc_state, &spec.no_activity, &spec.no_steering] {
        if let Some(reason) = reason.as_option() {
            docs.push(&reason.why);
        }
    }
    docs.into_iter()
        .filter(|doc| !doc.is_empty())
        .map(str::to_string)
        .collect()
}

/// What `print` writes with every expression as its text is, untidy.
fn as_written(print: impl FnOnce() -> String) -> String {
    crate::print::AS_WRITTEN.set(true);
    let text = print();
    crate::print::AS_WRITTEN.set(false);
    text
}

/// Whether a checker takes `texts`' expressions: each reads, a
/// statistic's wherever it stands.
fn expressions_read(texts: &[String]) -> bool {
    texts.iter().all(|text| {
        let expression = Expression {
            text: text.clone(),
            ..Default::default()
        };
        crate::expression::tree(&expression, true).is_ok()
    })
}

/// That `model`, a GUI's, round-trips where the checker's structure takes
/// it and its expressions read, and that a model whose text doesn't read
/// is refused so too: so that a model and a file are refused alike.
/// Whether it was taken.
fn holds_bench(model: &Bench) -> bool {
    let taken =
        crate::structure::bench(model).is_empty() && expressions_read(&stripped_bench(model).1);
    if taken {
        round_trips_bench(model);
    }
    let reads = read_bench(&print_bench(model)).is_ok();
    assert!(reads || !taken, "a model taken prints as what reads");
    taken
}

/// As [`holds_bench`], of a look, whose columns read in the look's mode.
fn holds_look(model: &Look) -> bool {
    let read = stripped_look(model).1.iter().all(|text| {
        let expression = Expression {
            text: text.clone(),
            ..Default::default()
        };
        crate::expression::tree(&expression, true).is_ok()
            || crate::expression::look_tree(&expression).is_ok()
    });
    let taken = crate::structure::look(model).is_empty() && read;
    if taken {
        round_trips_look(model);
    }
    let reads = read_look(&print_look(model)).is_ok();
    assert!(reads || !taken, "a model taken prints as what reads");
    taken
}

/// As [`holds_bench`], of a spec.
fn holds_spec(model: &Spec) -> bool {
    let taken =
        crate::structure::spec(model).is_empty() && expressions_read(&stripped_spec(model).1);
    if taken {
        round_trips_spec(model);
    }
    let reads = read_spec(&print_spec(model)).is_ok();
    assert!(reads || !taken, "a model taken prints as what reads");
    taken
}

/// That `text`, of `file`'s kind, formats where it reads, as a text that
/// reads to its model and formats as itself, and is refused where it
/// doesn't: whether it formatted.
fn formats(text: &str, file: File) -> bool {
    let read = match file {
        File::Bench => read_bench(text).map(|_| ()),
        File::Spec => read_spec(text).map(|_| ()),
        File::Look => read_look(text).map(|_| ()),
    };
    match format(text, file) {
        Ok(formatted) => {
            assert!(read.is_ok(), "a text that doesn't read formats:\n{text}");
            assert_eq!(
                format(&formatted, file),
                Ok(formatted.clone()),
                "format(format(t)) is format(t)"
            );
            match file {
                File::Bench => {
                    let (a, b) = (read_bench(text), read_bench(&formatted));
                    let ((a, at), (b, bt)) =
                        (stripped_bench(&a.unwrap()), stripped_bench(&b.unwrap()));
                    assert_eq!(a, b);
                    same_trees(&at, &bt);
                }
                File::Spec => {
                    let (a, b) = (read_spec(text), read_spec(&formatted));
                    let ((a, at), (b, bt)) =
                        (stripped_spec(&a.unwrap()), stripped_spec(&b.unwrap()));
                    assert_eq!(a, b);
                    same_trees(&at, &bt);
                }
                File::Look => {
                    let (a, b) = (read_look(text), read_look(&formatted));
                    let ((a, at), (b, bt)) =
                        (stripped_look(&a.unwrap()), stripped_look(&b.unwrap()));
                    assert_eq!(a, b);
                    same_trees(&at, &bt);
                }
            }
            true
        }
        Err(diagnostics) => {
            assert!(
                read.is_err(),
                "a text that reads formats, not {diagnostics:?}:\n{text}"
            );
            // Refused by reading, never as the printer's fault: its
            // canonical text always reads back.
            assert!(
                !diagnostics
                    .iter()
                    .any(|d| d.message.contains("a fault of the format's printer")),
                "{diagnostics:?}"
            );
            false
        }
    }
}

// ---------------------------------------------------------------------------
// The reader's limits, which a text and its canonical text are held to
// alike.
// ---------------------------------------------------------------------------

/// A spec whose one limit is the sum of `n` of `1e15`, whose canonical text,
/// `1000000000000000.0 + ...`, is 21 bytes an operand less 3.
fn sum_of(n: usize) -> String {
    spec_expecting(&format!(
        "at_most({}, 1, label = \"x\")",
        vec!["1e15"; n].join("+")
    ))
}

#[test]
fn an_expression_is_bounded_by_its_canonical_text() {
    // 47 operands, 984 bytes as the format writes them; 48, 1005, refused
    // though their text is 239 bytes long.
    let within = sum_of(47);
    let formatted = format(&within, File::Spec).expect("47 operands format");
    assert_eq!(format(&formatted, File::Spec), Ok(formatted.clone()));
    let past = sum_of(48);
    assert_eq!(vec!["1e15"; 48].join("+").len(), 239);
    let refused = read_spec(&past).expect_err("48 operands are refused");
    assert_eq!(refused.len(), 1);
    assert!(
        refused[0].message.starts_with(
            "an expression is at most 1000 bytes long as the format writes it on one line, and this is 1005"
        ),
        "{refused:?}"
    );
    assert!(format(&past, File::Spec).is_err());
}

#[test]
fn a_bracket_in_a_string_is_no_bracket() {
    // Brackets escaped in a key print as brackets, which a guard of tokens
    // doesn't count: past the expression's 32 and the file's 64.
    for count in [32, 33, 64, 65] {
        let key = "\\x28".repeat(count);
        let text = spec_expecting(&format!(
            "at_most(levels.currents[\"{key}\"], 1, label = \"x\")"
        ));
        let formatted = format(&text, File::Spec).unwrap_or_else(|e| panic!("{count}: {e:?}"));
        assert!(formatted.contains(&format!("levels.currents[\"{}\"]", "(".repeat(count))));
        assert_eq!(format(&formatted, File::Spec), Ok(formatted.clone()));
    }
    // Brackets that are tokens are counted: 32 calls deep read, 33 don't.
    let calls = |deep: usize| {
        spec_expecting(&format!(
            "at_most({}x{}, 1, label = \"x\")",
            "abs(".repeat(deep),
            ")".repeat(deep)
        ))
    };
    let formatted = format(&calls(32), File::Spec).expect("32 calls deep format");
    assert_eq!(format(&formatted, File::Spec), Ok(formatted.clone()));
    let refused = read_spec(&calls(33)).expect_err("33 calls deep are refused");
    assert!(
        refused[0]
            .message
            .starts_with("an expression nests at most 32 brackets"),
        "{refused:?}"
    );
}

/// A spec of `k` expectations, each of a sum of 40 operands.
fn expectations(k: usize) -> String {
    let one = format!("at_most({}, 1, label = \"x\")", vec!["1e15"; 40].join("+"));
    spec_expecting(&vec![one; k].join(", "))
}

#[test]
fn a_file_is_bounded_by_its_canonical_text() {
    // The canonical text grows by as many bytes an expectation, whose
    // operands break each to a line.
    let length = |k: usize| print_spec(&read_spec(&expectations(k)).expect("reads")).len();
    let each = length(2) - length(1);
    let most = (crate::MOST_LENGTH - (length(1) - each)) / each;
    let within = expectations(most);
    let formatted = format(&within, File::Spec).expect("the most that fits formats");
    assert!(formatted.len() <= crate::MOST_LENGTH);
    let past = expectations(most + 1);
    assert!(past.len() < crate::MOST_LENGTH / 4, "its text is short");
    let refused = read_spec(&past).expect_err("one more is refused");
    assert_eq!(refused.len(), 1);
    assert!(
        refused[0].message.starts_with(&format!(
            "a file is at most {} bytes long, as it is written and as the format writes it, and this is {}",
            crate::MOST_LENGTH,
            length(1) - each + (most + 1) * each
        )),
        "{refused:?}"
    );
}

/// A sum of `n` operands, each of five signs before `q("1 V")` in
/// parentheses that its tree doesn't need, after `signs` more signs:
/// charged 2 to the brackets around it an operand as written, as each pair
/// closes its operators' charge, and 7 as the format writes it, so
/// `7n - 1 + signs` in all.
fn grouped(n: usize, signs: usize) -> String {
    format!(
        "{}{}",
        "+".repeat(signs),
        vec!["(+++++q(\"1 V\"))"; n].join("+")
    )
}

/// A spec of one activity that stops at `stop`, and of one test that
/// expects `value` at most a volt.
fn activity_and_test(stop: &str, value: &str) -> String {
    format!(
        "spec(activities = {{\"a\": activity(bench().f, stop = {stop}, step = q(\"1 ns\"), period = q(\"1 ns\"))}}, tests = {{\"t\": test(expect = [at_most({value}, q(\"1 V\"), label = \"x\")])}})"
    )
}

#[test]
fn an_expression_is_charged_as_the_format_writes_it() {
    let charged = "more than 256 operators, brackets and keywords in an expression and the brackets around it";
    let printer = "a fault of the format's printer";
    // The review's: 37 operands, 258 alone as the format writes them, 74
    // as written; refused where it is, never as the printer's fault.
    let refused = read_spec(&spec_expecting(&format!(
        "at_most({}, q(\"1 V\"), label = \"x\")",
        grouped(37, 0)
    )))
    .expect_err("37 grouped operands are refused");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].message.contains(charged), "{refused:?}");
    assert_eq!(
        refused[0].at.map(|at| (at.line, at.column)),
        Some((1, 43)),
        "at the expression, after at_most("
    );
    // 36 operands: 251 alone, and 256 among the five brackets around an
    // expectation's value, which format.
    let within = activity_and_test("q(\"1 ns\")", &grouped(36, 0));
    let formatted = format(&within, File::Spec).expect("251 and 5 format");
    assert_eq!(format(&formatted, File::Spec), Ok(formatted.clone()));
    // One sign more: 252 alone, which an activity's stop, among three
    // brackets, takes, and an expectation's value, among five, doesn't.
    let one_more = grouped(36, 1);
    let stop = activity_and_test(&one_more, "q(\"1 V\")");
    let formatted = format(&stop, File::Spec).expect("252 and 3 format");
    assert_eq!(format(&formatted, File::Spec), Ok(formatted.clone()));
    let value = activity_and_test("q(\"1 ns\")", &one_more);
    let refused = format(&value, File::Spec).expect_err("252 and 5 are refused");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0]
            .message
            .starts_with("as the format writes it, without the parentheses that its tree doesn't need, more than 256"),
        "{refused:?}"
    );
    assert!(!refused[0].message.contains(printer));
    let at = refused[0].at.expect("a place");
    assert_eq!(
        &value[at.start as usize..at.start as usize + 3],
        "+(+",
        "at the expression"
    );
    // A model edited so is refused alike, at its expression.
    let mut model = read_spec(&within).expect("reads");
    model.tests[0].expectations[0]
        .value
        .get_or_insert_default()
        .text = one_more;
    let faults: Vec<String> = crate::structure::spec(&model)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].contains(charged), "{faults:?}");
}

#[test]
fn a_unit_is_one_string_which_the_printer_writes() {
    // As `quantity_from_python` refuses it, so that no expression falls
    // back to its text as written.
    let refused = read_spec(&spec_expecting(
        "at_most(to(  p().x , \"m\" \"\"  ), 1, label = \"x\")",
    ))
    .expect_err("strings side by side are refused");
    assert!(
        refused[0]
            .message
            .starts_with("strings written side by side: to takes"),
        "{refused:?}"
    );
}

#[test]
fn a_canonical_text_that_does_not_read_back_is_refused() {
    let refused =
        crate::print::verified(File::Spec, "spec()".to_string(), Ok(false)).expect_err("refused");
    assert_eq!(
        refused[0].message,
        "its canonical text reads back to another model, so it is left as it is: a fault of the format's printer"
    );
    let unread = read_spec("spec()").expect_err("spec() lacks its tests");
    let refused =
        crate::print::verified(File::Spec, "spec()".to_string(), Err(unread)).expect_err("refused");
    assert!(
        refused[0]
            .message
            .starts_with("its canonical text doesn't read at 1:1: spec needs tests"),
        "{refused:?}"
    );
}

fn runfile_bytes(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set"));
    std::fs::read(runfiles.rlocation(&path).expect("the runfile")).expect("the file")
}

#[test]
fn after_layout_format_and_round_trip() {
    let text = r#"sub = corners("tt") * temperatures(27) * supplies(1.0)

spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "slewing": test(
            conditions = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1),
            measures = [up := bench().step_up],
            after_layout = after_layout(
                conditions = sub,
                pdks = ["sky130A"],
                why = "225 extracted corners exceed the budget on sky130A",
            ),
            expect = [at_most(up.settling, q("50 ns"), label = "settling")],
        ),
        "offset": test(
            measures = [offsets := monte_carlo(bench().offset, samples = 50)],
            after_layout = after_layout(samples = 20, why = "fewer samples after layout"),
            expect = [at_most(3 * sigma(offsets.offset), q("10 mV"), label = "offset")],
        ),
    },
)
"#;
    let formatted = format(text, File::Spec).expect("formats");
    assert_eq!(format(&formatted, File::Spec), Ok(formatted.clone()));
    assert!(
        formatted.contains("after_layout = after_layout("),
        "{formatted}"
    );
    assert!(formatted.contains("pdks = [\"sky130A\"]"), "{formatted}");
    assert!(formatted.contains("samples = 20"), "{formatted}");
}

#[test]
fn run_only_prints_first_and_round_trips() {
    // Written last, it prints first in its test, beside the test's name.
    let text = r#"spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "rate": test(
            measures = [up := bench().step_up],
            expect = [at_most(up.settling, q("50 ns"), label = "settling")],
            run_only = True,
        ),
        "rungs": test(
            measures = [up := bench().step_up],
            expect = [at_most(up.settling, q("50 ns"), label = "settling")],
        ),
    },
)
"#;
    let formatted = format(text, File::Spec).expect("formats");
    assert_eq!(format(&formatted, File::Spec), Ok(formatted.clone()));
    assert!(
        formatted.contains("\"rate\": test(\n            run_only = True,\n            measures"),
        "{formatted}"
    );
    assert_eq!(formatted.matches("run_only").count(), 1, "{formatted}");
    // The lint refuses the mark where it stands, which the formatter prints.
    let spec = read_spec(&formatted).expect("reads");
    let marks = crate::run_only_marks(&spec);
    assert_eq!(marks.len(), 1, "{marks:?}");
    assert!(
        marks[0].message.starts_with("test rate is marked run_only"),
        "{}",
        marks[0].message
    );
    let at = marks[0].at.as_ref().expect("placed");
    assert_eq!(&formatted[at.start as usize..at.end as usize], "True");
    // A spec that marks none has nothing for the lint to refuse.
    let unmarked =
        read_spec(&formatted.replace("            run_only = True,\n", "")).expect("reads");
    assert!(crate::run_only_marks(&unmarked).is_empty());
}

#[test]
fn run_only_is_true_or_conditions() {
    for (written, refusal) in [
        ("False", "run_only = False marks nothing"),
        ("1", "run_only is True"),
        ("\"tt\"", "run_only is True"),
        ("corner(\"tt\")", "an axis of conditions is"),
    ] {
        let text = format!(
            "spec(no_activity = \"x\", tests = {{\"t\": test(run_only = {written}, \
             expect = [at_most(q(\"1 V\"), q(\"2 V\"), label = \"l\")])}})\n"
        );
        let errors = read_spec(&text).expect_err("refused");
        assert!(
            errors
                .iter()
                .any(|error| error.message.starts_with(refusal)),
            "{written}: {errors:?}"
        );
    }
    // Conditions print as a test's own do, a sum broken before each `+`
    // where it doesn't fit; a formula by its name.
    let text = r#"reading = corners("tt") * temperatures(27)

spec(
    no_activity = "x",
    tests = {
        "t": test(
            run_only = corners("ff") * supplies(1.1) * temperatures(-20, 120) + corners("tt") * supplies(1.0) * temperatures(-20, 120) + corners("ss") * supplies(0.9) * temperatures(-20, 120),
            expect = [at_most(q("1 V"), q("2 V"), label = "l")],
        ),
        "u": test(run_only = reading, expect = [at_most(q("1 V"), q("2 V"), label = "l")]),
    },
)
"#;
    let formatted = format(text, File::Spec).expect("formats");
    assert_eq!(format(&formatted, File::Spec), Ok(formatted.clone()));
    assert!(
        formatted.contains(
            "            run_only = corners(\"ff\") * supplies(1.1) * temperatures(-20, 120)\n            \
             + corners(\"tt\")"
        ),
        "{formatted}"
    );
    assert!(
        formatted.contains("            run_only = reading,\n"),
        "{formatted}"
    );
    // The lint refuses each where it stands, the whole of its conditions.
    let spec = read_spec(&formatted).expect("reads");
    let marks = crate::run_only_marks(&spec);
    assert_eq!(marks.len(), 2, "{marks:?}");
    let at = marks[1].at.as_ref().expect("placed");
    assert_eq!(&formatted[at.start as usize..at.end as usize], "reading");
}
