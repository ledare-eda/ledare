// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Expressions as text, parsed by Ruff, converted, checked and evaluated:
//! the five limits that specs compute today, each construct that an
//! expression holds, `q` of a string for a quantity, the limits on a text's
//! size, and the refusals, with their places.

use std::collections::BTreeMap;

use quantity::evaluator::{Value, check, evaluate};

use super::*;

/// The scopes of `names`: each name's value and unit.
fn scopes(names: &[(&str, f64, &str)]) -> (BTreeMap<String, String>, BTreeMap<String, Value>) {
    let units = names
        .iter()
        .map(|(name, _, unit)| (name.to_string(), unit.to_string()))
        .collect();
    let values = names
        .iter()
        .map(|(name, value, unit)| (name.to_string(), Value::new(*value, unit)))
        .collect();
    (units, values)
}

/// `text`'s value, given `names`.
#[track_caller]
fn eval(text: &str, names: &[(&str, f64, &str)]) -> Value {
    let expr = parse(text).unwrap_or_else(|errors| panic!("{}", shown(&errors)));
    let (units, values) = scopes(names);
    let checked = check(&expr, &units).unwrap_or_else(|errors| panic!("{}", shown(&errors)));
    evaluate(&checked, &values).unwrap_or_else(|error| panic!("{error}"))
}

/// The errors of parsing and converting `text`.
#[track_caller]
fn refused(text: &str) -> Vec<String> {
    match parse(text) {
        Ok(expr) => panic!("converts: {expr:?}"),
        Err(errors) => errors.iter().map(ToString::to_string).collect(),
    }
}

/// The errors of checking `text`, which converts, given `names`' units.
#[track_caller]
fn mistyped(text: &str, names: &[(&str, f64, &str)]) -> Vec<String> {
    let expr = parse(text).unwrap_or_else(|errors| panic!("{}", shown(&errors)));
    let (units, _) = scopes(names);
    match check(&expr, &units) {
        Ok(checked) => panic!("checks, in {}", checked.unit()),
        Err(errors) => errors.iter().map(ToString::to_string).collect(),
    }
}

fn shown(errors: &[Error<Location>]) -> String {
    errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

#[track_caller]
fn is(value: Value, expected: f64, unit: &str) {
    assert_eq!(value.unit, unit, "{value:?}");
    assert!(
        (value.value - expected).abs() <= 1e-12 * expected.abs().max(1e-300),
        "{} isn't {expected}",
        value.value
    );
}

#[test]
fn the_limits_that_specs_compute() {
    is(eval("0.95 * vdd", &[("vdd", 1.8, "V")]), 1.71, "V");
    is(
        eval(
            "requirements.smallest_input * requirements.max_kickback_per_smallest_input",
            &[
                ("requirements.smallest_input", 1.0, "mV"),
                ("requirements.max_kickback_per_smallest_input", 0.5, "1"),
            ],
        ),
        0.5,
        "mV",
    );
    is(
        eval(
            "requirements.load * vdd ** 2",
            &[("requirements.load", 1.0, "pF"), ("vdd", 1.8, "V")],
        ),
        3.24,
        "pF*V^2",
    );
    let names = [("accuracy", 1.0 / 512.0, "1"), ("beta", 0.5, "1")];
    let gain = 20.0 * 512f64.log10();
    is(
        eval("20 * log10(0.5 / (accuracy * beta))", &names),
        gain,
        "1",
    );
    is(
        eval("amplitude_db(0.5 / (accuracy * beta))", &names),
        gain,
        "dB",
    );
    let frequency = eval(
        "ln(1 / accuracy) / (2 * pi() * beta * requirements.max_settling_time)",
        &[
            names[0],
            names[1],
            ("requirements.max_settling_time", 30.0, "ns"),
        ],
    );
    assert_eq!(frequency.unit, "1/ns");
    let mhz = quantity::convert(frequency.value, &frequency.unit, "MHz").unwrap();
    let expected = 512f64.ln() / (std::f64::consts::PI * 30e-9) / 1e6;
    assert!((mhz - expected).abs() < 1e-9 * expected, "{mhz}");
}

#[test]
fn each_construct() {
    is(eval("2", &[]), 2.0, "1");
    is(eval("1e-9", &[]), 1e-9, "1");
    is(eval("0x10", &[]), 16.0, "1");
    is(eval("-vdd", &[("vdd", 1.8, "V")]), -1.8, "V");
    is(eval("+vdd", &[("vdd", 1.8, "V")]), 1.8, "V");
    is(eval("(1 + 2) * 3", &[]), 9.0, "1");
    is(eval("2 ** 3 ** 2", &[]), 512.0, "1");
    is(eval("6 / 4 - 1", &[]), 0.5, "1");
    is(
        eval("loop.phase_margin", &[("loop.phase_margin", 60.0, "deg")]),
        60.0,
        "deg",
    );
    is(eval("a.b.c", &[("a.b.c", 1.0, "s")]), 1.0, "s");
    is(
        eval("max(q(\"1 V\"), q(\"500 mV\"), q(\"2 mV\"))", &[]),
        1.0,
        "V",
    );
    is(eval("sqrt(q(\"4 V^2\"))", &[]), 2.0, "V");
    is(eval("abs(-q(\"3 V\"))", &[]), 3.0, "V");
    is(
        eval("q(\"10 dB\") * q(\"20 dB\") / q(\"3 dB\")", &[]),
        27.0,
        "dB",
    );
    is(eval("q(\"-20 dBV\") * q(\"20 dB\")", &[]), 0.0, "dBV");
    is(eval("q(\"3 V\") ** 0", &[]), 1.0, "1");
}

#[test]
fn a_quantity_is_q_of_a_string() {
    for (text, value, unit) in [
        ("q(\"0.95 V\")", 0.95, "V"),
        ("q(\"1e-9 F\")", 1e-9, "F"),
        ("q(\"-40 degC\")", -40.0, "degC"),
        ("q(\"40 dB\")", 40.0, "dB"),
        ("q(\"5 %\")", 5.0, "%"),
        ("q(\"5 1/K\")", 5.0, "1/K"),
        ("q(\"10 mV/(%/mm)\")", 10.0, "mV/(%/mm)"),
        ("q('2  uA')", 2.0, "uA"),
        ("q(\"\"\"3 s\"\"\")", 3.0, "s"),
        ("q(r\"3 s\")", 3.0, "s"),
    ] {
        let expr = parse(text).unwrap_or_else(|errors| panic!("{text}: {}", shown(&errors)));
        assert_eq!(
            expr.node,
            Node::Quantity {
                value,
                unit: unit.to_string()
            },
            "{text}"
        );
        // At the call.
        assert_eq!((expr.at.start, expr.at.column), (0, 1), "{text}");
    }
    // The double that the decimal reads as.
    let expr = parse("q(\"37.575 um\")").unwrap();
    let Node::Quantity { value, .. } = &expr.node else {
        panic!("a quantity");
    };
    assert_eq!(*value, "37.575".parse::<f64>().unwrap());
    is(eval("q(\"1 mV\") + q(\"2 V\")", &[]), 2001.0, "mV");
}

#[test]
fn a_quantity_written_otherwise_is_refused_at_its_place() {
    let form = "a quantity is q of a string of a number, a space and a unit, as q(\"0.95 V\")";
    assert_eq!(
        refused("1 + \"0.95 V\""),
        ["1:5: \"0.95 V\" is a bare string: write a quantity as q(\"0.95 V\")"]
    );
    assert_eq!(
        refused("1 + q(\"0.95\")"),
        ["1:7: \"0.95\" has no unit: write the number 0.95 alone, without q"]
    );
    assert_eq!(
        refused("q(\"V\")"),
        [format!("1:3: \"V\" has no number: {form}")]
    );
    assert_eq!(
        refused("q(\"x V\")"),
        [format!("1:3: \"x V\" starts with no number: {form}")]
    );
    assert_eq!(
        refused("q(\"inf V\")"),
        [format!("1:3: \"inf V\" starts with no number: {form}")]
    );
    // An unknown unit, at its place in the string.
    let errors = refused("2 * q(\"0.95 volt\")");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].starts_with("1:13: unit \"volt\""), "{errors:?}");
    let errors = refused("2 * q('''0.95 V/A/s''')");
    assert!(errors[0].starts_with("1:15: unit \"V/A/s\""), "{errors:?}");
    // Where escapes hide the place, at the string.
    let errors = refused("q(\"0.95\\x20volt\")");
    assert!(errors[0].starts_with("1:3: unit \"volt\""), "{errors:?}");
    assert_eq!(
        refused("q(\"0.95\" \"V\")"),
        ["1:3: strings written side by side: a quantity is one string, as q(\"0.95 V\")"]
    );
    let takes = "q takes one string, of a number, a space and a unit, as q(\"0.95 V\")";
    assert_eq!(refused("q(f\"{x} V\")"), [format!("1:3: {takes}")]);
    assert_eq!(refused("q(b\"1 V\")"), [format!("1:3: {takes}")]);
    assert_eq!(refused("q(0.95, \"V\")"), [format!("1:1: {takes}")]);
    assert_eq!(refused("q()"), [format!("1:1: {takes}")]);
    assert_eq!(refused("q(\"1 V\", unit=1)"), [format!("1:1: {takes}")]);
    assert_eq!(refused("q(vdd)"), [format!("1:3: {takes}")]);
    // A word stands before `(` alone: any other name is the file's, a
    // word's too, and pi() is the constant, of no argument.
    is(eval("2 * q", &[("q", 1.5, "V")]), 3.0, "V");
    is(
        eval(
            "q.load + to + pi",
            &[("q.load", 1.0, "V"), ("to", 2.0, "V"), ("pi", 3.0, "V")],
        ),
        6.0,
        "V",
    );
    is(eval("2 * pi()", &[]), 2.0 * std::f64::consts::PI, "1");
    let constant = "pi() is the constant: it takes no argument";
    assert_eq!(refused("pi(2)"), [format!("1:1: {constant}")]);
    assert_eq!(refused("pi(x = 1)"), [format!("1:1: {constant}")]);
    let errors = refused("f\"{x} V\"");
    assert!(
        errors[0].starts_with("1:1: an f-string is outside"),
        "{errors:?}"
    );
    let errors = refused("b\"1 V\"");
    assert!(
        errors[0].starts_with("1:1: a bytes literal is outside"),
        "{errors:?}"
    );
}

const HOLDS: &str = "an expression holds numbers, quantities as q(\"0.95 V\"), names, \
                     `+ - * / **`, parentheses and calls of the functions";

#[test]
fn everything_else_is_refused_saying_what_an_expression_holds() {
    for (text, what) in [
        (
            "a < b",
            "1:1: a comparison is outside an expression of quantities: ",
        ),
        ("a and b", "1:1: `and` or `or` is outside"),
        ("not a", "1:1: `not` is outside"),
        ("a[0]", "1:1: a subscript is outside"),
        ("lambda: 1", "1:1: a lambda is outside"),
        ("[x for x in y]", "1:1: a comprehension is outside"),
        ("a // b", "1:1: `//` is outside"),
        ("a % b", "1:1: `%` is outside"),
        ("1 if a else 2", "1:1: a conditional expression is outside"),
        ("(1, 2)", "1:1: a collection is outside"),
        ("True", "1:1: a boolean is outside"),
        ("1j", "1:1: a complex number is outside"),
        ("f(x).y", "1:1: an attribute of anything but a name"),
    ] {
        let errors = refused(text);
        assert_eq!(errors.len(), 1, "{text}: {errors:?}");
        assert!(errors[0].starts_with(what), "{text}: {errors:?}");
    }
    let errors = refused("a < b");
    assert!(errors[0].ends_with(HOLDS), "{errors:?}");
    assert_eq!(
        refused("max(a, b, key=c)"),
        ["1:11: a keyword argument: max takes its arguments by position"]
    );
    assert_eq!(
        refused("2 * log(x)"),
        [
            "1:5: no function is named log: the functions are abs, amplitude_db, amplitude_ratio, exp, ln, log10, max, min, power_db, power_ratio, sqrt"
        ]
    );
    // Each error, on its line; a newline in an expression is within
    // parentheses, as in Python.
    assert_eq!(
        refused("(a +\n  (b < c) *\n  d[0])"),
        [
            format!("2:4: a comparison is outside an expression of quantities: {HOLDS}"),
            format!("3:3: a subscript is outside an expression of quantities: {HOLDS}"),
        ]
    );
    let errors = refused("1 +");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].starts_with("1:4: "), "{errors:?}");
}

#[test]
fn the_checks_errors_point_into_the_text() {
    assert_eq!(
        mistyped("(vdd +\n  q(\"2 A\"))", &[("vdd", 1.8, "V")]),
        [
            "1:2: can't add V (at 1:2) to A (at 2:3): an addition's operands are of one \
             dimension"
        ]
    );
    assert_eq!(
        mistyped("x * (requirements.lod + 1)", &[("x", 1.0, "V")]),
        ["1:6: nothing is named requirements.lod here"]
    );
    assert_eq!(
        mistyped("2 * q(\"10 dBm\")", &[]),
        [
            "1:1: can't multiply 1 (at 1:1) by dBm (at 1:5): a number never scales a level, as \
             2 times 10 dBm isn't 20 dBm: shift it by a gain in dB, level * gain, or scale its \
             value in W, to(x, \"W\")"
        ]
    );
    assert_eq!(
        mistyped("0.9 * r.min_dc_gain", &[("r.min_dc_gain", 45.0, "dB")]),
        [
            "1:1: can't multiply 1 (at 1:1) by dB (at 1:7): a number never scales a value in dB, \
             as 0.9 * x could mean 0.9 of its dB, 90 % of its amplitude or 90 % of its power: \
             write x ** 0.9 for 0.9 of its dB, or amplitude_db(0.9 * amplitude_ratio(x)) or \
             power_db(0.9 * power_ratio(x)) for 90 % of its amplitude or of its power; a ratio r \
             composes with it in dB, amplitude_db(r) * x or power_db(r) * x"
        ]
    );
    let errors = mistyped("q(\"4 V\") ** 0.333", &[]);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("1:1: can't raise V (at 1:1) to the power 333/1000 (at 1:13)"),
        "{errors:?}"
    );
}

#[test]
fn a_location_counts_characters_and_lines_as_ruff_does() {
    let expr = parse("µ + v").unwrap();
    let Node::Binary(_, _, right) = &expr.node else {
        panic!("a sum");
    };
    assert_eq!(
        right.at,
        Location {
            start: 5,
            end: 6,
            line: 1,
            column: 5
        }
    );
    // A line ends at \n, \r\n or \r alone.
    for (text, line, column) in [
        ("(a +\n  b)", 2, 3),
        ("(a +\r\n  b)", 2, 3),
        ("(a +\r  b)", 2, 3),
        ("(a +\r\r\n  b)", 3, 3),
    ] {
        let expr = parse(text).unwrap();
        let Node::Binary(_, _, right) = &expr.node else {
            panic!("a sum");
        };
        assert_eq!((right.at.line, right.at.column), (line, column), "{text:?}");
    }
}

#[test]
fn a_text_too_long_or_too_deep_is_refused_without_recursing() {
    let chain = format!("{}1", "1+".repeat(100_000));
    assert_eq!(
        refused(&chain),
        ["1:1: an expression is at most 1000 bytes long: compute a part of it apart"]
    );
    let nested = format!("{}1{}", "(".repeat(40), ")".repeat(40));
    assert_eq!(
        refused(&nested),
        ["1:33: an expression nests at most 32 brackets: compute a part of it apart"]
    );
    // Within the length, as deep as Ruff's tree goes: refused at the
    // evaluator's depth, once, with nothing deeper converted.
    for text in [
        format!("{}1", "1+".repeat(499)),
        format!("{}1", "-".repeat(999)),
        format!("{}1", "1**".repeat(333)),
        format!("{}1", "+-".repeat(499)),
    ] {
        assert!(text.len() <= MOST_LENGTH);
        let errors = refused(&text);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].contains(&format!("nests at most {MOST_DEPTH} operations deep")),
            "{errors:?}"
        );
    }
    // An ordinary expression is unaffected, and as many brackets as it
    // may nest.
    is(eval(&format!("{}1", "1+".repeat(60)), &[]), 61.0, "1");
    let nested = format!("{}-1{}", "abs(".repeat(32), ")".repeat(32));
    is(eval(&nested, &[]), 1.0, "1");
}

#[test]
fn to_states_a_value_in_a_unit() {
    let names = [("budget", 0.000161, "V"), ("gradient", 10.0, "V/m")];
    let length = eval("to(budget / gradient, \"m\")", &names);
    assert_eq!((length.value, length.unit.as_str()), (0.000161 / 10.0, "m"));
    let power = eval("to(q(\"100 mW\"), \"dBm\")", &[]);
    assert_eq!((power.value, power.unit.as_str()), (20.0, "dBm"));
    assert_eq!(
        refused("to(x, \"Vx\")"),
        [
            "1:8: unit \"Vx\": \"Vx\" is no unit of the registry's, nor one with a prefix: to takes an expression and a string of a unit, as to(x, \"m\")"
        ]
    );
    assert_eq!(
        refused("to(x)"),
        ["1:1: to takes an expression and a string of a unit, as to(x, \"m\")"]
    );
    assert_eq!(
        refused("to(x, m)"),
        ["1:7: to takes an expression and a string of a unit, as to(x, \"m\")"]
    );
    // A bare `to` is a name, as any word is where no `(` follows it.
    is(eval("2 * to", &[("to", 1.5, "V")]), 3.0, "V");
    assert_eq!(
        mistyped("to(x, \"A\")", &[("x", 1.0, "V")]),
        [
            "1:1: can't state V (at 1:4) in A: \"V\" doesn't convert to \"A\": they are of different dimensions; to(...) states a value in a unit of its own dimension"
        ]
    );
}
