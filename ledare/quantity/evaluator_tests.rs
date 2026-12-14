// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The evaluator's operators and functions, the units that they give, the
//! rules of levels, temperatures and exponents, the check's agreement with
//! evaluation, errors and their locations, and the five limits that specs
//! compute today, as trees that a parser would build.

use super::*;

/// A location, as a parser gives one: a line and a column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct At(u32, u32);

impl fmt::Display for At {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.0, self.1)
    }
}

type E = Expr<At>;

const HERE: At = At(1, 1);

fn n(value: f64) -> E {
    Expr::number(HERE, value)
}

fn q(value: f64, unit: &str) -> E {
    Expr::quantity(HERE, value, unit)
}

fn x(name: &str) -> E {
    Expr::name(HERE, name)
}

fn add(left: E, right: E) -> E {
    Expr::binary(HERE, Binary::Add, left, right)
}

fn sub(left: E, right: E) -> E {
    Expr::binary(HERE, Binary::Subtract, left, right)
}

fn mul(left: E, right: E) -> E {
    Expr::binary(HERE, Binary::Multiply, left, right)
}

fn div(left: E, right: E) -> E {
    Expr::binary(HERE, Binary::Divide, left, right)
}

fn pow(left: E, right: E) -> E {
    Expr::binary(HERE, Binary::Power, left, right)
}

fn neg(operand: E) -> E {
    Expr::unary(HERE, Unary::Minus, operand)
}

fn call(function: &str, args: Vec<E>) -> E {
    Expr::call(HERE, function, args)
}

/// `expr` at `line`:`column`.
fn at(line: u32, column: u32, mut expr: E) -> E {
    expr.at = At(line, column);
    expr
}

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

/// `expr`'s value, checked against `names`' units and evaluated with their
/// values; the checked unit is the value's.
#[track_caller]
fn eval(expr: &E, names: &[(&str, f64, &str)]) -> Value {
    let (units, values) = scopes(names);
    let checked = check(expr, &units).unwrap_or_else(|errors| panic!("{}", shown(&errors)));
    let value = evaluate(&checked, &values).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(value.unit, checked.unit());
    value
}

/// That `found` is `value` in `unit`, of the ratio that `decibels` says, as
/// an evaluation of a value in dB or a level gives it: its ratio held apart,
/// as a value's equality takes none.
#[track_caller]
fn is_of_ratio(found: &Value, value: f64, unit: &str, decibels: Decibels) {
    assert_eq!(*found, Value::new(value, unit));
    assert_eq!(found.ratio, Ratio::Of(decibels), "{found:?}");
}

/// `expr`'s errors of checking against `names`' units.
#[track_caller]
fn refused(expr: &E, names: &[(&str, f64, &str)]) -> Vec<String> {
    let (units, _) = scopes(names);
    match check(expr, &units) {
        Ok(checked) => panic!("checks, in {}", checked.unit()),
        Err(errors) => errors.iter().map(ToString::to_string).collect(),
    }
}

/// The one error of checking `expr`, which contains each of `words`.
#[track_caller]
fn refused_saying(expr: &E, names: &[(&str, f64, &str)], words: &[&str]) {
    let errors = refused(expr, names);
    assert_eq!(errors.len(), 1, "{errors:?}");
    for word in words {
        assert!(
            errors[0].contains(word),
            "{:?} doesn't say {word:?}",
            errors[0]
        );
    }
}

/// The error of evaluating `expr`, which checks.
#[track_caller]
fn failed(expr: &E, names: &[(&str, f64, &str)]) -> String {
    let (units, values) = scopes(names);
    let checked = check(expr, &units).unwrap_or_else(|errors| panic!("{}", shown(&errors)));
    match evaluate(&checked, &values) {
        Ok(value) => panic!("evaluates to {value:?}"),
        Err(error) => error.to_string(),
    }
}

fn shown(errors: &[Error<At>]) -> String {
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
fn each_operator() {
    is(eval(&add(n(1.0), n(2.0)), &[]), 3.0, "1");
    is(eval(&sub(n(1.0), n(2.0)), &[]), -1.0, "1");
    is(eval(&mul(n(3.0), n(2.0)), &[]), 6.0, "1");
    is(eval(&div(n(3.0), n(2.0)), &[]), 1.5, "1");
    is(eval(&pow(n(2.0), n(10.0)), &[]), 1024.0, "1");
    is(eval(&neg(q(2.0, "V")), &[]), -2.0, "V");
    is(eval(&neg(x("v")), &[("v", 2.0, "V")]), -2.0, "V");
    is(
        eval(&Expr::unary(HERE, Unary::Plus, x("v")), &[("v", 2.0, "V")]),
        2.0,
        "V",
    );
    // No name is the evaluator's own: `pi` is a scope's name like any other.
    is(eval(&x("pi"), &[("pi", 2.0, "V")]), 2.0, "V");
    // A name is a path.
    is(
        eval(&x("requirements.load"), &[("requirements.load", 1.0, "pF")]),
        1.0,
        "pF",
    );
}

#[test]
fn products_and_quotients_keep_their_units_as_expressions() {
    let names = [("i", 2.0, "A"), ("r", 3.0, "ohm"), ("c", 1.0, "F")];
    is(eval(&mul(x("i"), x("r")), &names), 6.0, "A*ohm");
    is(
        eval(&mul(x("c"), pow(q(2.0, "V"), n(2.0))), &names),
        4.0,
        "F*V^2",
    );
    is(
        eval(
            &div(q(4.0, "V"), pow(q(16.0, "Hz"), div(n(1.0), n(2.0)))),
            &[],
        ),
        1.0,
        "V/Hz^(1/2)",
    );
    // A ratio stays one: V over V is V/V, not 1.
    is(eval(&div(q(2.0, "V"), q(1.0, "V")), &[]), 2.0, "V/V");
    is(eval(&div(q(2.0, "mV"), q(1.0, "V")), &[]), 2.0, "mV/V");
    is(eval(&div(n(1.0), q(4.0, "s")), &[]), 0.25, "1/s");
    // A number scales a value, keeping its unit.
    is(eval(&mul(n(0.95), q(2.0, "V")), &[]), 1.9, "V");
    is(eval(&mul(q(2.0, "V"), n(0.5)), &[]), 1.0, "V");
    is(eval(&div(q(2.0, "V"), n(4.0)), &[]), 0.5, "V");
    // A fraction in % is a unit of its own in a product.
    is(eval(&mul(q(50.0, "%"), q(2.0, "V")), &[]), 100.0, "%*V");
}

#[test]
fn an_addition_converts_its_right_operand_into_its_left_ones_unit() {
    is(eval(&add(q(1.0, "mV"), q(2.0, "V")), &[]), 2001.0, "mV");
    is(eval(&add(q(2.0, "V"), q(1.0, "mV")), &[]), 2.001, "V");
    is(eval(&sub(q(2.0, "V"), q(500.0, "mV")), &[]), 1.5, "V");
    is(eval(&add(n(0.5), q(10.0, "%")), &[]), 0.6, "1");
    // By powers of ten exactly, as the crate converts: 37575 nm in um.
    assert_eq!(
        eval(&add(q(0.0, "um"), q(37575.0, "nm")), &[]).value,
        37.575
    );
    refused_saying(
        &add(at(3, 9, q(1.0, "V")), at(3, 15, q(1.0, "A"))),
        &[],
        &[
            "can't add V (at 3:9) to A (at 3:15)",
            "an addition's operands are of one dimension",
        ],
    );
    refused_saying(
        &sub(q(1.0, "V"), q(1.0, "s")),
        &[],
        &[
            "can't subtract s (at 1:1) from V (at 1:1)",
            "a subtraction's",
        ],
    );
    // A value in dB and a linear value share no arithmetic, and a refusal
    // names the conversions where the linear value is a ratio, of no
    // dimension, whatever its text.
    for expr in [
        add(q(100.0, "V/V"), q(3.0, "dB")),
        sub(q(3.0, "dB"), q(100.0, "V/V")),
        add(q(100.0, "A/A"), q(3.0, "dB")),
        sub(q(3.0, "dB"), n(100.0)),
    ] {
        refused_saying(
            &expr,
            &[],
            &[
                "a value in dB and a linear value share no arithmetic",
                "amplitude_db(x) or power_db(x) states a ratio in dB",
                "amplitude_ratio(g) or power_ratio(g) a value in dB as a ratio",
            ],
        );
    }
    // Nor does a value of no dimension scale one, a ratio's text alike.
    for expr in [
        mul(q(100.0, "V/V"), q(3.0, "dB")),
        div(q(3.0, "dB"), q(2.0, "F/F")),
        mul(n(100.0), q(3.0, "dB")),
    ] {
        refused_saying(
            &expr,
            &[],
            &[
                "a number never scales a value in dB",
                "a ratio r composes with it in dB, amplitude_db(r) * x or power_db(r) * x",
            ],
        );
    }
    refused_saying(
        &add(q(1.0, "V"), q(3.0, "dB")),
        &[],
        &["a value in dB and a linear value share no arithmetic: a value in dB composes"],
    );
}

/// A value in dB is a ratio written as its logarithm, which composes by
/// ratio alone: `*` adds the dB, `/` subtracts them, and `** n` multiplies
/// them by n (decisions/specs.md, "Arithmetic on quantities follows its
/// operands' kinds, ...").
#[test]
fn a_value_in_db_composes_by_ratio() {
    // Two stages in cascade, and 3 dB under a requirement.
    is(eval(&mul(q(10.0, "dB"), q(20.0, "dB")), &[]), 30.0, "dB");
    is(eval(&div(q(45.0, "dB"), q(3.0, "dB")), &[]), 42.0, "dB");
    is(eval(&pow(q(6.0, "dB"), n(2.0)), &[]), 12.0, "dB");
    // 0.9 of its dB, and its square root half of them.
    is(eval(&pow(x("g"), n(0.9)), &[("g", 45.0, "dB")]), 40.5, "dB");
    is(eval(&call("sqrt", vec![q(6.0, "dB")]), &[]), 3.0, "dB");
    is(eval(&pow(q(6.0, "dB"), q(50.0, "%")), &[]), 3.0, "dB");
    // Its exponent is any number, a name's too, as its unit is dB whatever
    // the exponent.
    is(
        eval(&pow(x("g"), x("k")), &[("g", 6.0, "dB"), ("k", 3.0, "1")]),
        18.0,
        "dB",
    );
    // Its inverse, and a negative literal, which is a value.
    is(eval(&div(q(0.0, "dB"), q(6.0, "dB")), &[]), -6.0, "dB");
    is(eval(&neg(q(3.0, "dB")), &[]), -3.0, "dB");
    // No difference's arithmetic, each refusal saying what composes it.
    let names = [("g", 6.0, "dB"), ("h", 3.0, "dB")];
    refused_saying(
        &add(x("g"), x("h")),
        &names,
        &[
            "can't add dB (at 1:1) to dB (at 1:1)",
            "values in dB compose by ratio: write a * b, which adds their dB",
        ],
    );
    refused_saying(
        &sub(x("g"), x("h")),
        &names,
        &["write a / b, which subtracts their dB"],
    );
    refused_saying(
        &neg(x("g")),
        &names,
        &[
            "can't negate dB (at 1:1)",
            "the inverse ratio, of its dB negated, is q(\"0 dB\") / x",
        ],
    );
    refused_saying(
        &call("abs", vec![x("g")]),
        &names,
        &["can't take abs of dB", "max(x, q(\"0 dB\") / x)"],
    );
    // A number never scales it: 0.9 * x has three readings.
    for expr in [
        mul(n(0.9), x("g")),
        mul(x("g"), n(2.0)),
        mul(q(90.0, "%"), x("g")),
        div(x("g"), n(2.0)),
    ] {
        refused_saying(
            &expr,
            &names,
            &[
                "a number never scales a value in dB",
                "write x ** 0.9 for 0.9 of its dB",
                "amplitude_db(0.9 * amplitude_ratio(x))",
                "power_db(0.9 * power_ratio(x))",
            ],
        );
    }
    refused_saying(
        &div(n(1.0), x("g")),
        &names,
        &["a number over a value in dB is nothing", "q(\"0 dB\") / x"],
    );
    // No arithmetic makes a compound unit with a logarithmic part: a gain in
    // dB over a temperature or a frequency.
    for by in ["K", "Hz", "s", "Hz^(1/2)"] {
        refused_saying(
            &div(x("g"), q(100.0, by)),
            &names,
            &[&format!(
                "dB over {by} would be a compound unit with a logarithmic part, a slope or a \
                 density, which no arithmetic makes"
            )],
        );
    }
    refused_saying(
        &call("exp", vec![x("g")]),
        &names,
        &[
            "a value in dB is a ratio's logarithm already",
            "amplitude_ratio(x)",
        ],
    );
}

/// The confirmed bug: a requirement's field in dB, scaled by a number, has
/// three readings, so it is refused when the spec is checked, as the
/// field's dimension says that it is in dB (proposals/done/decibels_and_ratios.md,
/// "Worked examples").
#[test]
fn a_number_scaling_a_requirement_in_db_is_refused() {
    let names = [("requirements.min_dc_gain", 45.0, "dB")];
    refused_saying(
        &mul(n(0.9), x("requirements.min_dc_gain")),
        &names,
        &["a number never scales a value in dB"],
    );
    // Its two readings, each written.
    is(
        eval(&pow(x("requirements.min_dc_gain"), n(0.9)), &names),
        40.5,
        "dB",
    );
    let ninety_percent = call(
        "amplitude_db",
        vec![mul(
            n(0.9),
            call("amplitude_ratio", vec![x("requirements.min_dc_gain")]),
        )],
    );
    is(
        eval(&ninety_percent, &names),
        45.0 + 20.0 * 0.9f64.log10(),
        "dB",
    );
}

/// A level takes three operations, `level * gain` and `level / gain`, each
/// a level, and `level / level`, a gain in dB; two of one dimension against
/// different references convert into the first's unit first.
#[test]
fn a_level_takes_a_gain_and_differs_from_a_level_by_one() {
    is(eval(&mul(q(-20.0, "dBV"), q(20.0, "dB")), &[]), 0.0, "dBV");
    // A product is one product, either way round.
    is(eval(&mul(q(20.0, "dB"), q(-20.0, "dBV")), &[]), 0.0, "dBV");
    is(eval(&div(q(10.0, "dBm"), q(3.0, "dB")), &[]), 7.0, "dBm");
    is(eval(&div(q(-6.0, "dBm"), q(-36.0, "dBm")), &[]), 30.0, "dB");
    // dBW converted into dBm before they compose.
    is(eval(&div(q(10.0, "dBm"), q(0.0, "dBW")), &[]), -20.0, "dB");
    is(eval(&div(q(0.0, "dBW"), q(10.0, "dBm")), &[]), 20.0, "dB");
    // A negative literal is a value.
    is(eval(&neg(q(10.0, "dBm")), &[]), -10.0, "dBm");
    // Nothing else, each refusal saying what composes it.
    refused_saying(
        &add(q(10.0, "dBm"), q(3.0, "dB")),
        &[],
        &["a level composes with a gain by ratio: write level * gain"],
    );
    refused_saying(
        &add(q(3.0, "dB"), q(10.0, "dBm")),
        &[],
        &["write level * gain"],
    );
    refused_saying(
        &sub(q(10.0, "dBm"), q(3.0, "dB")),
        &[],
        &["write level / gain"],
    );
    refused_saying(
        &sub(q(10.0, "dBm"), q(3.0, "dBm")),
        &[],
        &["how two levels differ is their ratio, a gain in dB: write a / b"],
    );
    refused_saying(
        &add(q(10.0, "dBm"), q(3.0, "dBm")),
        &[],
        &["two levels have no sum", "to(a, \"W\") + to(b, \"W\")"],
    );
    refused_saying(
        &mul(q(10.0, "dBm"), q(3.0, "dBm")),
        &[],
        &[
            "a product of two levels is nothing",
            "to(a, \"W\") * to(b, \"W\")",
        ],
    );
    refused_saying(
        &pow(q(0.0, "dBm"), n(2.0)),
        &[],
        &["a level has none", "-60 dBW", "to(x, \"W\") ** n"],
    );
    refused_saying(
        &div(q(3.0, "dB"), q(10.0, "dBm")),
        &[],
        &[
            "a value in dB over a level is nothing",
            "level / gain is a level",
        ],
    );
    refused_saying(
        &div(q(10.0, "dBm"), q(10.0, "dBV")),
        &[],
        &["levels of different dimensions"],
    );
    refused_saying(
        &sub(q(10.0, "dBm"), q(1.0, "mW")),
        &[],
        &[
            "a level composes with a gain in dB alone",
            "meets a linear value of its dimension in a comparison and in to()",
            "to(x, \"W\")",
        ],
    );
}

/// A compound unit with a logarithmic part takes no arithmetic; `min` and
/// `max`, which only order, and `to()` take it.
#[test]
fn a_compound_logarithmic_unit_takes_no_arithmetic() {
    let names = [
        ("s", 0.02, "dB/K"),
        ("d", -150.0, "dBm/Hz"),
        ("r", -3.0, "dB/Hz"),
    ];
    for (name, unit) in [("s", "dB/K"), ("d", "dBm/Hz"), ("r", "dB/Hz")] {
        let words =
            format!("{unit} is a compound unit with a logarithmic part, which takes no arithmetic");
        for expr in [
            add(x(name), x(name)),
            sub(x(name), x(name)),
            mul(n(2.0), x(name)),
            mul(x(name), q(100.0, "K")),
            mul(x(name), q(3.0, "dB")),
            div(x(name), q(3.0, "dB")),
            div(x(name), n(2.0)),
            neg(x(name)),
            call("abs", vec![x(name)]),
            pow(x(name), n(2.0)),
        ] {
            refused_saying(&expr, &names, &[&words]);
        }
    }
    // A negative literal is a value, and min and max order.
    is(eval(&neg(q(0.002, "dB/K")), &[]), -0.002, "dB/K");
    is(
        eval(&call("max", vec![x("s"), q(1.0, "dB/mK")]), &names),
        1000.0,
        "dB/K",
    );
    is(
        eval(&call("min", vec![x("d"), q(1e-20, "W/Hz")]), &names),
        -170.0,
        "dBm/Hz",
    );
    // One against a reference converts to and from its linear unit; one
    // of a ratio converts to none.
    is(
        eval(&Expr::to(HERE, q(-140.0, "dBm/Hz"), "W/Hz"), &[]),
        1e-17,
        "W/Hz",
    );
    refused_saying(
        &Expr::to(HERE, x("r"), "(V/V)/Hz"),
        &names,
        &["can't state dB/Hz (at 1:1) in (V/V)/Hz"],
    );
    refused_saying(
        &Expr::to(HERE, x("r"), "dB/kHz"),
        &names,
        &["converts to no other unit"],
    );
}

#[test]
fn absolute_temperatures_shift_by_kelvins_and_differ_by_them() {
    is(
        eval(&sub(q(125.0, "degC"), q(27.0, "degC")), &[]),
        98.0,
        "K",
    );
    is(eval(&add(q(27.0, "degC"), q(10.0, "K")), &[]), 37.0, "degC");
    is(
        eval(&add(q(27.0, "degC"), q(500.0, "mK")), &[]),
        27.5,
        "degC",
    );
    is(eval(&sub(q(27.0, "degC"), q(2.0, "K")), &[]), 25.0, "degC");
    // A difference is linear.
    is(eval(&mul(n(2.0), q(10.0, "K")), &[]), 20.0, "K");
    is(eval(&add(q(10.0, "K"), q(5.0, "K")), &[]), 15.0, "K");
    refused_saying(
        &add(q(27.0, "degC"), q(27.0, "degC")),
        &[],
        &[
            "two absolute temperatures have no sum",
            "degC - degC is one",
        ],
    );
    // A difference plus a temperature is the temperature shifted, as `+`
    // commutes; less one, it is no temperature.
    is(eval(&add(q(10.0, "K"), q(27.0, "degC")), &[]), 37.0, "degC");
    is(
        eval(&add(q(500.0, "mK"), q(27.0, "degC")), &[]),
        27.5,
        "degC",
    );
    refused_saying(
        &sub(q(10.0, "K"), q(27.0, "degC")),
        &[],
        &["can't subtract"],
    );
    refused_saying(
        &add(q(27.0, "degC"), q(1.0, "V")),
        &[],
        &["an absolute temperature shifts by a difference in K"],
    );
}

#[test]
fn a_level_or_an_absolute_temperature_takes_no_scale_and_no_product() {
    let names = [("p", 10.0, "dBm"), ("t", 27.0, "degC")];
    refused_saying(
        &mul(n(2.0), x("p")),
        &names,
        &[
            "a number never scales a level",
            "level * gain",
            "scale its value in W, to(x, \"W\")",
        ],
    );
    refused_saying(
        &div(x("p"), n(2.0)),
        &names,
        &["a number never scales a level"],
    );
    refused_saying(
        &mul(x("t"), n(2.0)),
        &names,
        &["an absolute temperature takes no scale", "degC - degC"],
    );
    refused_saying(
        &mul(x("p"), q(1.0, "s")),
        &names,
        &["a level composes with a gain in dB alone, level * gain or level / gain"],
    );
    refused_saying(
        &div(q(1.0, "J"), x("p")),
        &names,
        &["a level composes with a gain in dB alone"],
    );
    refused_saying(
        &mul(x("t"), q(1.0, "K")),
        &names,
        &["an absolute temperature stands in no product"],
    );
    refused_saying(&neg(x("p")), &names, &["can't negate dBm (at 1:1)"]);
    refused_saying(&neg(x("t")), &names, &["can't negate degC"]);
    refused_saying(
        &call("abs", vec![x("p")]),
        &names,
        &["a level has no absolute value"],
    );
    refused_saying(
        &call("abs", vec![x("t")]),
        &names,
        &["an absolute temperature has no absolute value", "in K"],
    );
    refused_saying(&pow(x("p"), n(2.0)), &names, &["a level has none"]);
}

#[test]
fn exponents() {
    let names = [("v", 3.0, "V"), ("k", 2.0, "1")];
    is(eval(&pow(x("v"), n(2.0)), &names), 9.0, "V^2");
    // A float exponent is read as the fraction that its decimal writes.
    is(eval(&pow(x("v"), n(0.5)), &names), 3f64.sqrt(), "V^(1/2)");
    is(
        eval(&pow(pow(x("v"), n(2.0)), div(n(1.0), n(2.0))), &names),
        3.0,
        "V",
    );
    is(eval(&pow(q(4.0, "Hz^(1/2)"), n(2.0)), &[]), 16.0, "Hz");
    is(eval(&pow(q(2.0, "V/A"), n(2.0)), &[]), 4.0, "(V/A)^2");
    is(eval(&pow(x("v"), n(-1.0)), &names), 1.0 / 3.0, "1/V");
    is(eval(&pow(x("v"), neg(n(2.0))), &names), 1.0 / 9.0, "1/V^2");
    is(eval(&pow(x("v"), n(0.0)), &names), 1.0, "1");
    is(
        eval(&pow(x("v"), div(n(1.0), n(3.0))), &names),
        3f64.cbrt(),
        "V^(1/3)",
    );
    // A number takes any exponent, a name's too, and a fraction converts.
    is(eval(&pow(n(2.0), x("k")), &names), 4.0, "1");
    is(eval(&pow(n(2.0), n(0.1)), &[]), 2f64.powf(0.1), "1");
    is(eval(&pow(q(50.0, "%"), n(2.0)), &[]), 0.25, "1");
    is(eval(&pow(n(2.0), q(100.0, "%")), &[]), 2.0, "1");
    refused_saying(
        &pow(x("v"), x("k")),
        &names,
        &["which isn't constant", "as 2 or (1/2)"],
    );
    refused_saying(
        &pow(x("v"), n(0.333)),
        &names,
        &["can't raise V (at 1:1) to the power 333/1000", "as (1/3)"],
    );
    refused_saying(&pow(n(2.0), x("v")), &names, &["an exponent is a number"]);
    // A ratio of like units is a number, as an exponent and as a base.
    is(eval(&pow(n(2.0), q(3.0, "V/V")), &[]), 8.0, "1");
    is(eval(&pow(q(3.0, "A/A"), n(2.0)), &[]), 9.0, "1");
    is(eval(&pow(x("v"), q(2.0, "V/V")), &names), 9.0, "V^2");
    // Domain errors at evaluation.
    let error = failed(&pow(q(-8.0, "V"), div(n(1.0), n(3.0))), &[]);
    assert!(
        error.contains("a negative value has no fractional power"),
        "{error}"
    );
    let error = failed(&pow(q(0.0, "V"), n(-1.0)), &[]);
    assert!(error.contains("a negative power of 0"), "{error}");
}

#[test]
fn each_function() {
    is(eval(&call("log10", vec![n(100.0)]), &[]), 2.0, "1");
    is(
        eval(&call("ln", vec![call("exp", vec![n(2.0)])]), &[]),
        2.0,
        "1",
    );
    is(eval(&call("exp", vec![n(0.0)]), &[]), 1.0, "1");
    is(eval(&call("log10", vec![q(1000.0, "ppm")]), &[]), -3.0, "1");
    is(eval(&call("sqrt", vec![n(16.0)]), &[]), 4.0, "1");
    is(
        eval(&call("sqrt", vec![q(16.0, "V^2/Hz")]), &[]),
        4.0,
        "(V^2/Hz)^(1/2)",
    );
    is(eval(&call("sqrt", vec![q(4.0, "V^2")]), &[]), 2.0, "V");
    is(eval(&call("abs", vec![q(-2.0, "V")]), &[]), 2.0, "V");
    is(
        eval(&call("min", vec![q(1.0, "V"), q(500.0, "mV")]), &[]),
        0.5,
        "V",
    );
    is(
        eval(
            &call("max", vec![q(500.0, "mV"), q(1.0, "V"), q(2.0, "mV")]),
            &[],
        ),
        1000.0,
        "mV",
    );
    // Of levels too, as their order holds in every unit.
    is(
        eval(&call("max", vec![q(0.0, "dBm"), q(2.0, "mW")]), &[]),
        10.0 * 2f64.log10(),
        "dBm",
    );
    is(
        eval(&call("min", vec![q(40.0, "dB"), q(6.0, "dB")]), &[]),
        6.0,
        "dB",
    );
    is(
        eval(&call("min", vec![q(25.0, "degC"), q(30.0, "degC")]), &[]),
        25.0,
        "degC",
    );
    refused_saying(
        &call("log10", vec![q(1.0, "V")]),
        &[],
        &["log10 takes a value of no dimension, as 2, 50 % or 2 V/V, not V (at 1:1)"],
    );
    // A ratio of like units is a number, whose logarithm and exponential
    // are numbers, as of any other.
    is(
        eval(&call("ln", vec![q(100.0, "V/V")]), &[]),
        100f64.ln(),
        "1",
    );
    is(eval(&call("log10", vec![q(100.0, "F/F")]), &[]), 2.0, "1");
    is(
        eval(&call("exp", vec![q(2.0, "A/A")]), &[]),
        2f64.exp(),
        "1",
    );
    is(eval(&call("sqrt", vec![q(4.0, "W/W")]), &[]), 2.0, "1");
    refused_saying(
        &call("exp", vec![q(1.0, "dB")]),
        &[],
        &[
            "exp takes a value of no dimension",
            "amplitude_ratio(x) or power_ratio(x) states its ratio",
        ],
    );
    // A value in dB beside a ratio or a number: what converts them.
    for other in [q(2.0, "V/V"), n(2.0)] {
        refused_saying(
            &call("max", vec![q(3.0, "dB"), other]),
            &[],
            &[
                "can't take max of dB (at 1:1)",
                "a value in dB and a linear value aren't ordered: amplitude_db(x) or \
                 power_db(x) states a ratio in dB, and amplitude_ratio(g) or power_ratio(g) a \
                 value in dB as a ratio",
            ],
        );
    }
    refused_saying(
        &call("min", vec![q(1.0, "V"), q(1.0, "A")]),
        &[],
        &[
            "can't take min of V (at 1:1) and A (at 1:1)",
            "one dimension",
        ],
    );
    refused_saying(
        &call("max", vec![q(1.0, "degC"), q(1.0, "K")]),
        &[],
        &["can't take max of degC"],
    );
    refused_saying(&call("sqrt", vec![q(1.0, "degC")]), &[], &["has none"]);
    refused_saying(
        &call("log", vec![n(1.0)]),
        &[],
        &[
            "no function is named log: the functions are abs, amplitude_db, amplitude_ratio, exp, \
             ln, log10, max, min, power_db, power_ratio, sqrt",
        ],
    );
    refused_saying(
        &call("log10", vec![n(1.0), n(2.0)]),
        &[],
        &["log10 takes one argument, not 2"],
    );
    refused_saying(
        &call("max", vec![n(1.0)]),
        &[],
        &["max takes two arguments or more, not 1"],
    );
    for (function, value) in [("log10", 0.0), ("ln", -1.0)] {
        let error = failed(&call(function, vec![n(value)]), &[]);
        assert!(
            error.contains("a logarithm is of a positive value"),
            "{error}"
        );
    }
    let error = failed(&call("sqrt", vec![q(-4.0, "V^2")]), &[]);
    assert!(error.contains("no fractional power"), "{error}");
    let error = failed(&call("exp", vec![n(1000.0)]), &[]);
    assert!(error.contains("isn't finite"), "{error}");
}

#[test]
fn domain_errors_name_where_they_are() {
    let error = failed(&div(q(1.0, "V"), at(2, 7, q(0.0, "s"))), &[]);
    assert!(
        error.contains("can't divide by s (at 2:7), which is 0"),
        "{error}"
    );
    // A value that a level can't hold: -1 mW in dBm.
    let error = failed(
        &call("max", vec![q(0.0, "dBm"), at(4, 2, q(-1.0, "mW"))]),
        &[],
    );
    assert!(
        error.starts_with("4:2: -1 mW has no level: a level is of a magnitude"),
        "{error}"
    );
    let error = failed(&Expr::to(HERE, at(5, 3, q(-1.0, "mW")), "dBm"), &[]);
    assert!(error.starts_with("5:3: -1 mW has no level"), "{error}");
    // 0 mW is a level of no magnitude, -inf, which orders as the least.
    is(
        eval(&call("max", vec![q(0.0, "dBm"), q(0.0, "mW")]), &[]),
        0.0,
        "dBm",
    );
}

#[test]
fn errors_are_collected_once_each_where_they_are() {
    // Two independent mismatches: both, each at its operator.
    let expr = mul(
        at(1, 2, add(at(1, 1, q(1.0, "V")), at(1, 5, q(1.0, "A")))),
        at(2, 2, add(at(2, 1, q(1.0, "dBm")), at(2, 5, q(1.0, "dBm")))),
    );
    let errors = refused(&expr, &[]);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].starts_with("1:2: can't add V (at 1:1) to A (at 1:5)"));
    assert!(errors[1].starts_with("2:2: can't add dBm (at 2:1) to dBm (at 2:5)"));
    // A node whose operand fails reports nothing of its own.
    let expr = add(add(q(1.0, "V"), q(1.0, "A")), q(1.0, "s"));
    assert_eq!(refused(&expr, &[]).len(), 1);
    let expr = call("log10", vec![add(q(1.0, "V"), q(1.0, "A"))]);
    assert_eq!(refused(&expr, &[]).len(), 1);
    // Unknown names, each at its place, and the arguments of an unknown
    // function too.
    let expr = call(
        "foo",
        vec![at(3, 1, x("requirements.lod")), at(3, 9, x("vdd"))],
    );
    let errors = refused(&expr, &[]);
    assert_eq!(
        errors,
        [
            "3:1: nothing is named requirements.lod here",
            "3:9: nothing is named vdd here",
            "1:1: no function is named foo: the functions are abs, amplitude_db, amplitude_ratio, exp, ln, log10, max, min, power_db, power_ratio, sqrt",
        ]
    );
    // A literal's or a scope's unit that the grammar doesn't read.
    let errors = refused(
        &add(at(1, 1, q(1.0, "volt")), x("v")),
        &[("v", 1.0, "V/A/s")],
    );
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(
        errors[0].starts_with("1:1: 1 volt is no quantity"),
        "{errors:?}"
    );
    assert!(
        errors[1].contains("v's unit, as its scope gives it, is none"),
        "{errors:?}"
    );
    refused_saying(&n(f64::NAN), &[], &["a number is finite"]);
}

#[test]
fn a_scope_value_converts_to_the_unit_that_its_name_was_checked_in() {
    let units = BTreeMap::from([("vdd".to_string(), "V".to_string())]);
    let checked = check(&mul(n(2.0), x("vdd")), &units).unwrap();
    assert_eq!(checked.unit(), "V");
    let given = |value: f64, unit: &str| {
        evaluate(
            &checked,
            &BTreeMap::from([("vdd".to_string(), Value::new(value, unit))]),
        )
    };
    is(given(1800.0, "mV").unwrap(), 3.6, "V");
    let error = given(1.0, "A").unwrap_err().to_string();
    assert!(
        error.contains("vdd is 1 A, which doesn't convert to V, its unit as checked"),
        "{error}"
    );
    let error = evaluate(&checked, &BTreeMap::<String, Value>::new())
        .unwrap_err()
        .to_string();
    assert!(error.contains("no value is named vdd here"), "{error}");
    // A name checked as a level whose value is linear converts to it.
    let units = BTreeMap::from([("p".to_string(), "dBm".to_string())]);
    let checked = check(&mul(x("p"), q(3.0, "dB")), &units).unwrap();
    let values = BTreeMap::from([("p".to_string(), Value::new(1.0, "mW"))]);
    is(evaluate(&checked, &values).unwrap(), 3.0, "dBm");
    let values = BTreeMap::from([("p".to_string(), Value::new(-1.0, "mW"))]);
    let error = evaluate(&checked, &values).unwrap_err().to_string();
    assert!(
        error.contains("p is -1 mW, which has no level in dBm"),
        "{error}"
    );
}

#[test]
fn what_checks_evaluates_in_its_checked_unit() {
    // Every pair of operands and every operator: where the check passes,
    // evaluation gives a value in the checked unit, with nothing to fail of
    // units; where it doesn't, the error is the check's.
    let operands = [
        ("1", 2.0),
        ("%", 50.0),
        ("V", 1.5),
        ("mV", 20.0),
        ("A", 0.5),
        ("V/V", 100.0),
        ("dB", 3.0),
        ("dBm", 10.0),
        ("mW", 2.0),
        ("degC", 27.0),
        ("K", 5.0),
        ("mK", 5.0),
        ("dB/K", 0.1),
        ("s", 1e-9),
        ("Hz^(1/2)", 4.0),
    ];
    let ops = [
        Binary::Add,
        Binary::Subtract,
        Binary::Multiply,
        Binary::Divide,
        Binary::Power,
    ];
    let mut checked_count = 0;
    for (a, va) in operands {
        for (b, vb) in operands {
            let names = [("a", va, a), ("b", vb, b)];
            let (units, values) = scopes(&names);
            let mut exprs: Vec<E> = ops
                .iter()
                .map(|op| Expr::binary(HERE, *op, x("a"), x("b")))
                .collect();
            exprs.push(pow(x("a"), n(2.0)));
            for function in ["log10", "ln", "exp", "sqrt", "abs"] {
                exprs.push(call(function, vec![x("a")]));
            }
            for function in ["min", "max"] {
                exprs.push(call(function, vec![x("a"), x("b")]));
            }
            for expr in exprs {
                match check(&expr, &units) {
                    Ok(checked) => {
                        checked_count += 1;
                        match evaluate(&checked, &values) {
                            Ok(value) => {
                                assert_eq!(value.unit, checked.unit());
                                crate::check_unit(&value.unit).unwrap();
                            }
                            Err(error) => assert!(
                                !error.message.contains("convert")
                                    && !error.message.contains("dimension"),
                                "{a} and {b}: {error}"
                            ),
                        }
                    }
                    Err(errors) => assert_eq!(errors.len(), 1, "{a} and {b}: {errors:?}"),
                }
            }
        }
    }
    assert!(checked_count > 300, "{checked_count}");
}

#[test]
fn the_checked_tree_gives_each_nodes_unit() {
    let units = BTreeMap::from([
        ("requirements.load".to_string(), "pF".to_string()),
        ("vdd".to_string(), "V".to_string()),
    ]);
    let checked = check(&mul(x("requirements.load"), pow(x("vdd"), n(2.0))), &units).unwrap();
    assert_eq!(checked.unit(), "pF*V^2");
    let operands: Vec<&str> = checked.operands().iter().map(|o| o.unit()).collect();
    assert_eq!(operands, ["pF", "V^2"]);
    assert_eq!(checked.operands()[1].operands()[0].unit(), "V");
    assert_eq!(*checked.at(), HERE);
}

#[test]
fn the_limits_that_specs_compute() {
    // The inverter's and the buffer's output high: 0.95 * vdd.
    is(
        eval(&mul(n(0.95), x("vdd")), &[("vdd", 1.8, "V")]),
        1.71,
        "V",
    );
    // The double tail's kickback.
    let kickback = mul(
        x("requirements.smallest_input"),
        x("requirements.max_kickback_per_smallest_input"),
    );
    is(
        eval(
            &kickback,
            &[
                ("requirements.smallest_input", 1.0, "mV"),
                ("requirements.max_kickback_per_smallest_input", 0.5, "1"),
            ],
        ),
        0.5,
        "mV",
    );
    // An energy: a capacitance times a square of volts.
    let energy = eval(
        &mul(x("requirements.load"), pow(x("vdd"), n(2.0))),
        &[("requirements.load", 1.0, "pF"), ("vdd", 1.8, "V")],
    );
    is(energy.clone(), 3.24, "pF*V^2");
    let joules = crate::convert(energy.value, &energy.unit, "J").unwrap();
    assert!((joules - 3.24e-12).abs() < 1e-24, "{joules}");
    // The OTAs' least gain, 20 log10 of 1/(2 accuracy beta), a number of
    // decibels, which no number makes a gain in dB: a number never scales
    // one.
    let accuracy = ("accuracy", 1.0 / 512.0, "1");
    let beta = ("beta", 0.5, "1");
    let decibels = mul(
        n(20.0),
        call("log10", vec![div(n(0.5), mul(x("accuracy"), x("beta")))]),
    );
    let gain = 20.0 * 512f64.log10();
    is(eval(&decibels, &[accuracy, beta]), gain, "1");
    refused_saying(
        &mul(decibels, q(1.0, "dB")),
        &[accuracy, beta],
        &["a number never scales a value in dB"],
    );
    // As the amplifiers' specs write it, the ratio's level of amplitudes.
    let ratio = div(n(0.5), mul(x("accuracy"), x("beta")));
    let least = eval(&call("amplitude_db", vec![ratio]), &[accuracy, beta]);
    is(least, gain, "dB");
    // The OTAs' least unity-gain frequency.
    let unity = div(
        call("ln", vec![div(n(1.0), x("accuracy"))]),
        mul(
            mul(mul(n(2.0), n(std::f64::consts::PI)), x("beta")),
            x("requirements.max_settling_time"),
        ),
    );
    let names = [
        accuracy,
        beta,
        ("requirements.max_settling_time", 30.0, "ns"),
    ];
    let frequency = eval(&unity, &names);
    assert_eq!(frequency.unit, "1/ns");
    let hertz = crate::convert(frequency.value, &frequency.unit, "MHz").unwrap();
    let expected = 512f64.ln() / (std::f64::consts::PI * 30e-9) / 1e6;
    assert!((hertz - expected).abs() < 1e-9 * expected, "{hertz}");
}

#[test]
fn a_power_of_a_temperature_difference_stays_a_difference() {
    is(eval(&call("sqrt", vec![q(4.0, "degC^2")]), &[]), 2.0, "K");
    is(
        eval(
            &add(q(25.0, "degC"), call("sqrt", vec![q(4.0, "degC^2")])),
            &[],
        ),
        27.0,
        "degC",
    );
    is(eval(&call("sqrt", vec![q(4.0, "K^2")]), &[]), 2.0, "K");
    is(eval(&pow(q(4.0, "degC^2"), n(-0.5)), &[]), 0.5, "1/K");
    refused_saying(
        &pow(q(2.0, "degC"), n(2.0)),
        &[],
        &["can't raise degC (at 1:1) to a power: an absolute temperature has none"],
    );
}

#[test]
fn a_value_in_db_over_a_unit_is_refused() {
    refused_saying(
        &div(at(1, 1, q(6.0, "dB")), at(1, 10, q(2.0, "Hz"))),
        &[],
        &[
            "can't divide dB (at 1:1) by Hz (at 1:10)",
            "dB over Hz would be a compound unit with a logarithmic part",
        ],
    );
    // A drift of a gain over temperature, as its dB less its dB over a
    // temperature's difference, is refused at its subtraction.
    let drift = div(
        sub(q(40.0, "dB"), q(38.0, "dB")),
        sub(q(125.0, "degC"), q(25.0, "degC")),
    );
    refused_saying(&drift, &[], &["write a / b, which subtracts their dB"]);
    refused_saying(
        &div(div(q(40.0, "dB"), q(38.0, "dB")), q(100.0, "K")),
        &[],
        &["dB over K would be a compound unit with a logarithmic part"],
    );
}

#[test]
fn a_constant_exponent_in_a_unit_of_no_dimension_is_exact() {
    is(eval(&pow(q(4.0, "V"), q(50.0, "%")), &[]), 2.0, "V^(1/2)");
    is(
        eval(&pow(q(4.0, "V"), mul(n(2.0), q(25.0, "%"))), &[]),
        2.0,
        "V^(1/2)",
    );
    refused_saying(
        &pow(at(1, 1, q(4.0, "V")), at(1, 9, n(0.333))),
        &[],
        &["can't raise V (at 1:1) to the power 333/1000 (at 1:9)"],
    );
}

#[test]
fn min_and_max_take_arguments_of_one_dimension_pairwise() {
    for args in [
        vec![q(3.0, "dB"), q(2.0, "V/V")],
        vec![q(2.0, "V/V"), q(3.0, "dB")],
        vec![q(3.0, "dB"), q(-10.0, "dBm")],
    ] {
        let errors = refused(&call("min", args), &[]);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].contains("its arguments are of one dimension"),
            "{errors:?}"
        );
    }
    // Ratios of like units, of one dimension, in the first's unit.
    is(
        eval(&call("min", vec![q(2.0, "V/V"), q(1500.0, "mA/A")]), &[]),
        1.5,
        "V/V",
    );
    // A level and a linear value of its dimension, in the first's unit.
    is(
        eval(&call("min", vec![q(2.0, "mW"), q(0.0, "dBm")]), &[]),
        1.0,
        "mW",
    );
    is(
        eval(&call("max", vec![q(0.0, "dBm"), q(-30.0, "dBW")]), &[]),
        0.0,
        "dBm",
    );
}

/// A chain of `n` additions, `1 + 1 + ... + 1`, as a left-associated
/// parser builds it.
fn chain(count: usize) -> E {
    let mut expr = n(1.0);
    for _ in 0..count {
        expr = add(expr, n(1.0));
    }
    expr
}

#[test]
fn a_deep_tree_is_refused_and_dropped_without_recursing() {
    // As deep as a check takes: 63 additions below the root's depth.
    is(eval(&chain(MOST_DEPTH - 1), &[]), MOST_DEPTH as f64, "1");
    let errors = refused(&chain(MOST_DEPTH), &[]);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains("an expression nests at most 64 operations deep"),
        "{errors:?}"
    );
    let deep = chain(100_000);
    let errors = refused(&deep, &[]);
    assert_eq!(errors.len(), 1, "{errors:?}");
    drop(deep);
    let mut negated = n(1.0);
    for _ in 0..100_000 {
        negated = neg(negated);
    }
    assert_eq!(refused(&negated, &[]).len(), 1);
}

#[test]
fn to_states_a_value_in_a_unit_of_its_dimension() {
    let to = |operand: E, unit: &str| Expr::to(HERE, operand, unit);
    // A voltage over a gradient in V/m is a length, written V/(V/m).
    let budget = div(x("budget"), x("gradient"));
    let names = [("budget", 0.000161, "V"), ("gradient", 10.0, "V/m")];
    is(eval(&budget, &names), 1.61e-5, "V/(V/m)");
    let length = eval(&to(div(x("budget"), x("gradient")), "m"), &names);
    assert_eq!(length.unit, "m");
    // V/(V/m) to m is a factor of exactly 1: the same double.
    assert_eq!(length.value, 0.000161 / 10.0);
    is(eval(&to(q(1.5, "V"), "mV"), &[]), 1500.0, "mV");
    // A level to its linear unit and back, as convert does; and a ratio to
    // no level, nor a value in dB to a ratio, which a conversion that names
    // amplitudes or powers states.
    is(eval(&to(q(20.0, "dBm"), "mW"), &[]), 100.0, "mW");
    is(eval(&to(q(100.0, "mW"), "dBm"), &[]), 20.0, "dBm");
    refused_saying(
        &to(q(100.0, "V/V"), "dB"),
        &[],
        &[
            "can't state V/V (at 1:1) in dB",
            "amplitude_db(x) or power_db(x) states a ratio in dB",
        ],
    );
    // A conversion gives a ratio in 1, of V/V's dimension, as like units
    // cancel, which it is stated in as it is.
    refused_saying(
        &to(q(40.0, "dB"), "V/V"),
        &[],
        &["; amplitude_ratio(x) or power_ratio(x) states a value in dB as a ratio"],
    );
    is(
        eval(
            &to(call("amplitude_ratio", vec![q(40.0, "dB")]), "V/V"),
            &[],
        ),
        100.0,
        "V/V",
    );
    refused_saying(
        &to(q(1.0, "V"), "A"),
        &[],
        &["can't state V (at 1:1) in A", "a unit of its own dimension"],
    );
    refused_saying(&to(q(1.0, "V"), "Vx"), &[], &["\"Vx\" is none"]);
    // The operand's own error, once.
    refused_saying(
        &to(add(q(1.0, "V"), q(1.0, "A")), "V"),
        &[],
        &["can't add V"],
    );
    assert!(failed(&to(q(-1.0, "mW"), "dBm"), &[]).contains("has no level"));
    // 0 is a level of no magnitude, -inf.
    is_of_ratio(
        &eval(&to(q(0.0, "mW"), "dBm"), &[]),
        f64::NEG_INFINITY,
        "dBm",
        Decibels::Power,
    );
}

#[test]
fn evaluate_allowing_nonfinite_propagates_nan_and_infinities_and_refuses_domain_errors() {
    let eval_nf = |expr: &E, bound: &[(&str, f64, &str)]| -> Result<Value, Error<At>> {
        let (units, values) = scopes(bound);
        let checked = check(expr, &units).expect("expression checks");
        evaluate_allowing_nonfinite(&checked, &values)
    };
    let to = |expr: E, unit: &str| Expr::to(HERE, expr, unit);
    assert!(
        eval_nf(&x("a"), &[("a", f64::NAN, "V")])
            .unwrap()
            .value
            .is_nan()
    );
    assert_eq!(
        eval_nf(&x("a"), &[("a", f64::INFINITY, "V")])
            .unwrap()
            .value,
        f64::INFINITY
    );
    assert_eq!(
        eval_nf(&call("abs", vec![x("a")]), &[("a", f64::NEG_INFINITY, "V")])
            .unwrap()
            .value,
        f64::INFINITY
    );
    assert!(
        eval_nf(
            &call("min", vec![x("a"), q(1.0, "V")]),
            &[("a", f64::NAN, "V")]
        )
        .unwrap()
        .value
        .is_nan()
    );
    assert!(
        eval_nf(
            &call("max", vec![x("a"), q(1.0, "V")]),
            &[("a", f64::NAN, "V")]
        )
        .unwrap()
        .value
        .is_nan()
    );
    assert!(
        eval_nf(&pow(x("a"), n(0.5)), &[("a", f64::NAN, "1")])
            .unwrap()
            .value
            .is_nan()
    );
    assert_eq!(
        eval_nf(&to(q(0.0, "mW"), "dBm"), &[]).unwrap().value,
        f64::NEG_INFINITY
    );
    // Domain errors stay refused.
    assert!(
        eval_nf(&div(x("a"), n(0.0)), &[("a", 1.0, "V")])
            .unwrap_err()
            .message
            .contains("can't divide by")
    );
    assert!(
        eval_nf(&to(q(-1.0, "mW"), "dBm"), &[])
            .unwrap_err()
            .message
            .contains("has no level")
    );
    assert!(
        eval_nf(
            &div(q(3.0, "dB"), call("amplitude_db", vec![x("g")])),
            &[("g", 0.0, "V/V")]
        )
        .unwrap_err()
        .message
        .contains("a division by 0")
    );
    assert!(
        eval_nf(&pow(q(-1.0, "1"), n(0.5)), &[])
            .unwrap_err()
            .message
            .contains("has no power")
    );
    // A conversion carries a figure that is no number, as every function
    // does here, and gives a ratio of 0's -inf dB. A negative ratio stays
    // refused.
    let level = |unit: &str| call("amplitude_db", vec![x(unit)]);
    let zero = [("g", 0.0, "V/V")];
    assert!(
        eval_nf(&level("g"), &[("g", f64::NAN, "V/V")])
            .unwrap()
            .value
            .is_nan()
    );
    assert_eq!(
        eval_nf(&level("g"), &zero).unwrap().value,
        f64::NEG_INFINITY
    );
    // It composes as the 0 that it is here too, and orders as the least.
    assert_eq!(
        eval_nf(&div(level("g"), q(3.0, "dB")), &zero)
            .unwrap()
            .value,
        f64::NEG_INFINITY
    );
    assert_eq!(
        eval_nf(&call("min", vec![level("g"), q(3.0, "dB")]), &zero)
            .unwrap()
            .value,
        f64::NEG_INFINITY
    );
    assert_eq!(
        eval_nf(&call("max", vec![level("g"), q(3.0, "dB")]), &zero)
            .unwrap()
            .value,
        3.0
    );
    // A quotient by it is a division by 0 here too, so that a reduction's
    // member over a dead reference's level is refused, where their dB
    // subtracted would be +inf, over any floor.
    let error = eval_nf(&div(q(3.0, "dB"), level("g")), &zero)
        .unwrap_err()
        .message;
    assert!(error.contains("a division by 0"), "{error}");
    // An inverse conversion gives no infinity of a finite value here
    // either, where -inf dB still gives 0.
    for function in ["amplitude_ratio", "power_ratio"] {
        let error = eval_nf(&call(function, vec![q(7000.0, "dB")]), &[])
            .unwrap_err()
            .message;
        assert!(error.contains("past the doubles' range"), "{error}");
        assert_eq!(
            eval_nf(&call(function, vec![level("g")]), &zero)
                .unwrap()
                .value,
            0.0
        );
    }
    // What isn't finite of another unit still carries.
    assert_eq!(
        eval_nf(&sub(x("v"), q(1.0, "V")), &[("v", f64::NEG_INFINITY, "V")])
            .unwrap()
            .value,
        f64::NEG_INFINITY
    );
    assert!(
        eval_nf(&level("g"), &[("g", -1.0, "V/V")])
            .unwrap_err()
            .message
            .contains("a negative ratio has none")
    );
}

/// Like units cancel (decisions/specs.md, "Two units are of one dimension
/// where a value converts from one to the other, ..."): a ratio of them
/// scales a quantity into its own dimension, and a product keeps the text
/// that it is made of.
#[test]
fn a_ratio_of_like_units_scales_a_quantity_into_its_dimension() {
    // V*(V/V) is of V's dimension, written as it is made.
    is(eval(&mul(q(2.0, "V"), q(3.0, "V/V")), &[]), 6.0, "V*(V/V)");
    is(
        eval(&add(q(1.0, "V"), mul(q(2.0, "V"), q(3.0, "V/V"))), &[]),
        7.0,
        "V",
    );
    is(
        eval(&Expr::to(HERE, mul(q(2.0, "mV"), q(3.0, "V/V")), "V"), &[]),
        0.006,
        "V",
    );
    // A feedback factor, a ratio of capacitances, scales a gain, which a
    // limit in V/V holds, and a ratio of currents compares with it.
    let names = [("cf", 1.0, "pF"), ("cs", 3.0, "pF"), ("a", 1000.0, "V/V")];
    let beta = div(x("cf"), add(x("cs"), x("cf")));
    is(eval(&beta, &names), 0.25, "pF/pF");
    is(
        eval(&mul(x("a"), beta.clone()), &names),
        250.0,
        "(V/V)*(pF/pF)",
    );
    is(
        eval(
            &call("min", vec![mul(x("a"), beta), q(300.0, "A/A")]),
            &names,
        ),
        250.0,
        "(V/V)*(pF/pF)",
    );
    is(eval(&sub(q(2.0, "V/V"), q(500.0, "mA/A")), &[]), 1.5, "V/V");
    // A number shifts a ratio as the quantity in 1 that it is.
    is(eval(&add(q(2.0, "V/V"), n(1.0)), &[]), 3.0, "V/V");
    is(eval(&add(n(1.0), q(50.0, "%")), &[]), 1.5, "1");
}

#[test]
fn a_ratio_converts_to_its_level_in_db_and_back() {
    // Of amplitudes 20 log10, of powers 10 log10, of a number or of any
    // quantity of no dimension, whatever its unit is written as.
    let db = |function: &str, arg: E| eval(&call(function, vec![arg]), &[]);
    is(db("amplitude_db", n(100.0)), 40.0, "dB");
    is(db("power_db", n(100.0)), 20.0, "dB");
    is(db("amplitude_db", q(1000.0, "%")), 20.0, "dB");
    is(db("power_db", q(1e5, "ppm")), -10.0, "dB");
    is(db("amplitude_db", q(10000.0, "mV/V")), 20.0, "dB");
    is(db("amplitude_db", q(10.0, "F/F")), 20.0, "dB");
    // A ratio of currents, as of any like units.
    is(db("amplitude_db", q(100.0, "A/A")), 40.0, "dB");
    is(db("power_db", q(100.0, "A/A")), 20.0, "dB");
    is(db("amplitude_db", q(10000.0, "mA/A")), 20.0, "dB");
    is(
        db("amplitude_db", div(q(2.0, "mA"), q(20.0, "uA"))),
        40.0,
        "dB",
    );
    // A product of a gain and a ratio of capacitances, a feedback factor.
    is(
        db("amplitude_db", mul(q(1000.0, "V/V"), q(0.1, "F/F"))),
        40.0,
        "dB",
    );
    is(
        db("amplitude_db", div(q(2.0, "A"), q(20.0, "mA"))),
        40.0,
        "dB",
    );
    // Nothing checks the choice against the unit's text.
    is(db("amplitude_db", q(10.0, "W/W")), 20.0, "dB");
    is(db("power_db", q(10.0, "V/V")), 10.0, "dB");
    is(db("amplitude_ratio", q(40.0, "dB")), 100.0, "1");
    is(db("power_ratio", q(20.0, "dB")), 100.0, "1");
    is(db("amplitude_ratio", q(-6.0, "dB")), 10f64.powf(-0.3), "1");
    // To the bit, the figure that a level against a reference of 1 converts
    // its magnitude to, as a gain held to a limit in dB was before a spec
    // converted it, and back.
    for gain in [1.0, 2.0, 0.37, 513.0, 1234.5678, 1e-300, 7e300] {
        let of = |function: &str, unit: &str| {
            eval(&call(function, vec![x("g")]), &[("g", gain, unit)]).value
        };
        assert_eq!(
            of("amplitude_db", "V/V"),
            crate::convert(gain, "V", "dBV").unwrap()
        );
        assert_eq!(
            of("power_db", "W/W"),
            crate::convert(gain, "W", "dBW").unwrap()
        );
        assert_eq!(
            of("amplitude_db", "mV/V"),
            crate::convert(gain, "mV", "dBV").unwrap()
        );
        let decibels = crate::convert(gain, "V", "dBV").unwrap();
        let back = eval(
            &call("amplitude_ratio", vec![x("d")]),
            &[("d", decibels, "dB")],
        );
        assert_eq!(back.value, crate::convert(decibels, "dBV", "V").unwrap());
        assert_eq!(back.unit, "1");
    }
}

#[test]
fn a_conversion_refuses_what_it_doesnt_convert_naming_what_does() {
    let conversion = |function: &str, arg: E| call(function, vec![at(1, 14, arg)]);
    refused_saying(
        &conversion("amplitude_db", q(6.0, "dB")),
        &[],
        &["can't take amplitude_db of dB (at 1:14): it is in dB already"],
    );
    refused_saying(
        &conversion("power_db", q(-10.0, "dBm")),
        &[],
        &[
            "can't take power_db of dBm (at 1:14): a level, against a reference, is no ratio",
            "to(x, \"W\")",
        ],
    );
    refused_saying(
        &conversion("amplitude_db", q(1.0, "mV")),
        &[],
        &[
            "amplitude_db takes a ratio, a number or a quantity of no dimension",
            "to(x, \"dBV\") states a value of mV's dimension as a level",
        ],
    );
    for unit in ["A", "degC", "dB/K", "dBm/Hz", "dB/Hz"] {
        let errors = refused(&conversion("amplitude_db", q(1.0, unit)), &[]);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].contains("amplitude_db takes a ratio") && !errors[0].contains("to(x"),
            "{errors:?}"
        );
    }
    refused_saying(
        &conversion("amplitude_ratio", n(6.0)),
        &[],
        &[
            "can't take amplitude_ratio of 1 (at 1:14): it takes a value in dB, as q(\"6 dB\"), \
             and a number or a quantity of no dimension is a ratio already",
        ],
    );
    for unit in ["V/V", "A/A"] {
        refused_saying(
            &conversion("power_ratio", q(2.0, unit)),
            &[],
            &["is a ratio already"],
        );
    }
    refused_saying(
        &conversion("amplitude_ratio", q(-10.0, "dBm")),
        &[],
        &[
            "a level, against a reference, is no ratio's level",
            "to(x, \"W\")",
        ],
    );
    for unit in ["V", "degC", "dB/K", "dB/Hz"] {
        refused_saying(
            &conversion("power_ratio", q(1.0, unit)),
            &[],
            &["it takes a value in dB, as q(\"6 dB\")"],
        );
    }
    refused_saying(
        &call("amplitude_db", vec![n(1.0), n(2.0)]),
        &[],
        &["amplitude_db takes one argument, not 2"],
    );
    // to(...) of a ratio in dB, or of dB as a number, names them.
    refused_saying(
        &Expr::to(HERE, n(2.0), "dB"),
        &[],
        &["amplitude_db(x) or power_db(x) states a ratio in dB"],
    );
    refused_saying(
        &Expr::to(HERE, q(6.0, "dB"), "%"),
        &[],
        &["amplitude_ratio(x) or power_ratio(x) states a value in dB as a ratio"],
    );
}

/// -inf dB, a ratio of 0's level, and a level of no magnitude compare, and
/// compose as the 0 that they are (decisions/specs.md, "Arithmetic on
/// quantities follows its operands' kinds, ...").
#[test]
fn a_density_of_zero_is_minus_infinity_of_its_level_which_compares_and_orders() {
    // A noise density of 0 W/Hz is -inf dBm/Hz, the level of 0, which a
    // comparison takes and an ordering orders as the least, in either
    // evaluation, as a level's is; it converts back to 0 W/Hz. A density
    // takes no arithmetic, so nothing composes it.
    let names = [("n", 0.0, "W/Hz"), ("s", f64::NEG_INFINITY, "dB/K")];
    let level = || Expr::to(HERE, x("n"), "dBm/Hz");
    is_of_ratio(
        &eval(&level(), &names),
        f64::NEG_INFINITY,
        "dBm/Hz",
        Decibels::Power,
    );
    is_of_ratio(
        &eval(&call("min", vec![level(), q(-120.0, "dBm/Hz")]), &names),
        f64::NEG_INFINITY,
        "dBm/Hz",
        Decibels::Power,
    );
    is(
        eval(&call("max", vec![level(), q(-120.0, "dBm/Hz")]), &names),
        -120.0,
        "dBm/Hz",
    );
    assert_eq!(
        eval(&Expr::to(HERE, level(), "W/Hz"), &names),
        Value::new(0.0, "W/Hz")
    );
    let (units, values) = scopes(&names);
    let checked = check(&level(), &units).expect("checks");
    assert_eq!(
        evaluate_allowing_nonfinite(&checked, &values)
            .unwrap()
            .value,
        f64::NEG_INFINITY
    );
    refused_saying(
        &mul(level(), q(3.0, "dB")),
        &names,
        &["dBm/Hz", "takes no arithmetic"],
    );
    // A slope's -inf is no level of 0, and isn't finite, in either
    // evaluation: a reduction's member of it would be the least of any.
    let error = failed(&x("s"), &names);
    assert!(error.contains("isn't finite"), "{error}");
    let checked = check(&x("s"), &units).expect("checks");
    let error = evaluate_allowing_nonfinite(&checked, &values)
        .unwrap_err()
        .message;
    assert!(error.contains("-inf dB/K, which isn't finite"), "{error}");
}

#[test]
fn a_ratio_of_zero_is_minus_infinity_db_which_composes_as_zero() {
    let names = [
        ("g", 0.0, "V/V"),
        ("d", f64::NEG_INFINITY, "dB"),
        ("p", f64::NEG_INFINITY, "dBm"),
    ];
    let level = || call("amplitude_db", vec![x("g")]);
    let zero = eval(&level(), &names);
    is_of_ratio(&zero, f64::NEG_INFINITY, "dB", Decibels::Amplitude);
    assert_eq!(
        eval(&call("power_db", vec![q(-0.0, "1")]), &[]).value,
        f64::NEG_INFINITY
    );
    // A name of a value in dB or of a level holds one, as a derived value
    // does, and its ratio is 0, its magnitude 0 W.
    assert_eq!(eval(&x("d"), &names).value, f64::NEG_INFINITY);
    for of in [level(), x("d")] {
        let ratio = eval(&call("amplitude_ratio", vec![of]), &names);
        assert_eq!(ratio, Value::new(0.0, "1"));
    }
    assert_eq!(
        eval(&Expr::to(HERE, x("p"), "mW"), &names),
        Value::new(0.0, "mW")
    );
    // Times or over a finite value, or to a positive power, -inf still;
    // and it orders as the least.
    for (expr, unit) in [
        (mul(level(), q(3.0, "dB")), "dB"),
        (mul(q(3.0, "dB"), x("d")), "dB"),
        (mul(x("d"), x("d")), "dB"),
        (div(level(), q(3.0, "dB")), "dB"),
        (pow(level(), n(2.0)), "dB"),
        (pow(x("d"), n(0.5)), "dB"),
        (call("sqrt", vec![x("d")]), "dB"),
        (call("min", vec![level(), q(3.0, "dB")]), "dB"),
        (mul(x("p"), q(20.0, "dB")), "dBm"),
        (mul(level(), q(-10.0, "dBm")), "dBm"),
        (div(x("p"), q(20.0, "dB")), "dBm"),
        (div(x("p"), q(-10.0, "dBm")), "dB"),
        (Expr::to(HERE, x("p"), "dBW"), "dBW"),
        (Expr::to(HERE, q(0.0, "W"), "dBm"), "dBm"),
    ] {
        let found = eval(&expr, &names);
        assert_eq!(
            (found.value, found.unit.as_str()),
            (f64::NEG_INFINITY, unit),
            "{expr:?}"
        );
    }
    is(
        eval(&call("max", vec![level(), q(3.0, "dB")]), &names),
        3.0,
        "dB",
    );
    // A quotient by one is a division by 0, so that a gain over a dead
    // reference's stops, where their dB subtracted would be +inf, over any
    // floor.
    let error = failed(
        &div(
            call("amplitude_db", vec![x("out")]),
            at(1, 30, call("amplitude_db", vec![x("ref")])),
        ),
        &[("out", 10.0, "V/V"), ("ref", 0.0, "V/V")],
    );
    assert!(
        error.contains(
            "can't divide by dB (at 1:30), which is -inf dB, the level of 0: a division by 0"
        ),
        "{error}"
    );
    for expr in [
        div(q(3.0, "dB"), x("d")),
        div(x("d"), x("d")),
        div(q(-10.0, "dBm"), x("p")),
        div(q(-10.0, "dBm"), Expr::to(HERE, q(0.0, "W"), "dBm")),
        div(x("p"), mul(x("d"), q(3.0, "dB"))),
    ] {
        let error = failed(&expr, &names);
        assert!(error.contains("a division by 0"), "{expr:?}: {error}");
    }
    // To a power of 0 or less, none.
    for exponent in [0.0, -1.0, -0.5] {
        let error = failed(&pow(x("d"), n(exponent)), &names);
        assert!(
            error.contains("which has no power") && error.contains("0 to a power of 0 or less"),
            "{error}"
        );
    }
    // Nothing else that isn't finite is given: +inf dB, -inf of a linear
    // unit, nor a ratio past the doubles' range.
    let error = failed(&x("d"), &[("d", f64::INFINITY, "dB")]);
    assert!(error.contains("isn't finite"), "{error}");
    let error = failed(&x("v"), &[("v", f64::NEG_INFINITY, "V")]);
    assert!(error.contains("isn't finite"), "{error}");
    let error = failed(&call("amplitude_ratio", vec![q(7000.0, "dB")]), &[]);
    assert!(
        error.contains(
            "can't take amplitude_ratio of 7000 dB (at 1:1): its ratio is past the doubles' range"
        ),
        "{error}"
    );
    // A negative ratio has no level.
    let error = failed(
        &call("amplitude_db", vec![at(1, 14, x("g"))]),
        &[("g", -2.0, "V/V")],
    );
    assert!(
        error.contains(
            "can't take amplitude_db of -2 V/V (at 1:14): a ratio's level is of its magnitude, \
             and a negative ratio has none; take amplitude_db(abs(...))"
        ),
        "{error}"
    );
}

/// Which ratio a value in dB is of is decided once, of each node, by its
/// operation (decisions/specs.md, "A value in dB carries the ratio that its
/// word says it is of, ..."): the word that converts a ratio says it; a
/// level's unit says it, by its linear unit's power degree; a product, a
/// quotient, `min` and `max` say what their operands say together, a literal
/// saying nothing and two words that disagree a conflict, which nothing
/// after resolves, however the operands are grouped; a power, a square
/// root, a sign and a conversion keep their operand's; a name's is its
/// scope's; and a linear value is of none. Nothing that is computed
/// changes: each value is the one that it was.
#[test]
fn a_value_in_db_is_of_the_ratio_that_its_word_says() {
    use Decibels::{Amplitude, Power};
    use Ratio::{Conflict, Of, Unsaid};
    let names = [
        ("g", 4.0, "V/V"),
        ("p", 2.0, "W/W"),
        ("r", 3.0, "W/W"),
        ("db", 6.0, "dB"),
        ("w", 1e-3, "W"),
        ("v", 1.0, "V"),
    ];
    let (units, values) = scopes(&names);
    // A scope that says what `said` and `crossed` are of, as derived
    // values' would: a power's, and words that disagree.
    let said = BTreeMap::from([
        (vec!["said".to_string()], Of(Power)),
        (vec!["crossed".to_string()], Conflict),
    ]);
    let mut units: BTreeMap<Vec<String>, String> = units
        .into_iter()
        .map(|(name, unit)| (vec![name], unit))
        .collect();
    let mut values: BTreeMap<Vec<String>, Value> = values
        .into_iter()
        .map(|(name, value)| (vec![name], value))
        .collect();
    for name in ["said", "crossed"] {
        units.insert(vec![name.to_string()], "dB".to_string());
        values.insert(vec![name.to_string()], Value::new(3.0, "dB"));
    }
    let to = |operand: E, unit: &str| Expr::to(HERE, operand, unit);
    let amp = || call("amplitude_db", vec![x("g")]);
    let pow = || call("power_db", vec![x("p")]);
    let other = || call("power_db", vec![x("r")]);
    let max = |a: E, b: E| call("max", vec![a, b]);
    for (expr, expected) in [
        (amp(), Of(Amplitude)),
        (pow(), Of(Power)),
        // A literal and a requirement in dB say nothing.
        (q(3.0, "dB"), Unsaid),
        (x("db"), Unsaid),
        (mul(q(3.0, "dB"), x("db")), Unsaid),
        // A literal leaves a gain what its word says, and makes no
        // conflict.
        (div(amp(), q(3.0, "dB")), Of(Amplitude)),
        (mul(q(3.0, "dB"), pow()), Of(Power)),
        (mul(amp(), x("db")), Of(Amplitude)),
        // Of one word, its ratio; of two that disagree, a conflict.
        (mul(amp(), amp()), Of(Amplitude)),
        (div(pow(), pow()), Of(Power)),
        (mul(amp(), pow()), Conflict),
        (div(pow(), amp()), Conflict),
        (max(amp(), q(-100.0, "dB")), Of(Amplitude)),
        (call("min", vec![pow(), pow()]), Of(Power)),
        (max(amp(), pow()), Conflict),
        // A conflict, grouped either way, of a product and of nested
        // `max`, and a literal beside one, stays one.
        (mul(mul(amp(), pow()), other()), Conflict),
        (mul(amp(), mul(pow(), other())), Conflict),
        (max(max(amp(), pow()), other()), Conflict),
        (max(amp(), max(pow(), other())), Conflict),
        (div(mul(amp(), pow()), q(1.0, "dB")), Conflict),
        // A power, a square root, a sign and a conversion keep it.
        (pow_of(amp(), 2.0), Of(Amplitude)),
        (call("sqrt", vec![pow()]), Of(Power)),
        (Expr::unary(HERE, Unary::Plus, amp()), Of(Amplitude)),
        (to(pow(), "dB"), Of(Power)),
        (pow_of(mul(amp(), pow()), 2.0), Conflict),
        // A scope's name, what the scope says, a conflict too, which an
        // alias carries.
        (x("said"), Of(Power)),
        (mul(x("said"), q(1.0, "dB")), Of(Power)),
        (x("crossed"), Conflict),
        (mul(x("crossed"), amp()), Conflict),
        (max(x("crossed"), q(-100.0, "dB")), Conflict),
        // A level, its unit's, whatever made it.
        (to(x("w"), "dBm"), Of(Power)),
        (to(x("v"), "dBV"), Of(Amplitude)),
        (mul(to(x("w"), "dBm"), amp()), Of(Power)),
        (q(-10.0, "dBV"), Of(Amplitude)),
        // A level over a level of its dimension, a gain of their ratio.
        (div(to(x("w"), "dBm"), q(0.0, "dBW")), Of(Power)),
        (div(to(x("v"), "dBV"), q(-6.0, "dBV")), Of(Amplitude)),
        // A linear value, and a ratio back from dB, of none.
        (call("amplitude_ratio", vec![amp()]), Unsaid),
        (call("amplitude_ratio", vec![mul(amp(), pow())]), Unsaid),
        (x("g"), Unsaid),
        (to(to(x("w"), "dBm"), "W"), Unsaid),
    ] {
        let checked = check(
            &expr,
            &Said {
                units: &units,
                ratios: &said,
            },
        )
        .unwrap_or_else(|errors| panic!("{expr:?}: {}", shown(&errors)));
        assert_eq!(checked.ratio(), expected, "{expr:?}");
        let value = evaluate(&checked, &values).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(value.ratio, expected, "{expr:?}");
    }
    // Saying it changes nothing that is computed, nor what is refused:
    // amplitude_ratio of a power's dB is the ratio that it always was.
    let crossed = call("amplitude_ratio", vec![pow()]);
    let value = eval(&crossed, &names);
    assert!((value.value - 2f64.sqrt()).abs() < 1e-12, "{value:?}");
}

/// What values say together is the same however they are grouped and
/// ordered, of every three, as `(a * p) * r` and `a * (p * r)` are one
/// value: a literal says nothing and makes no conflict, and a conflict
/// absorbs what comes after it. The language refuses a sum of values in dB,
/// so a sum's operands are held here, as the evaluator takes every binary
/// operation's.
#[test]
fn what_values_say_together_is_the_same_however_they_are_grouped() {
    use Decibels::{Amplitude, Power};
    use Ratio::{Conflict, Of, Unsaid};
    let every = [Unsaid, Of(Amplitude), Of(Power), Conflict];
    for a in every {
        assert_eq!(a.with(Unsaid), a, "{a:?}");
        assert_eq!(a.with(Conflict), Conflict, "{a:?}");
        for b in every {
            assert_eq!(a.with(b), b.with(a), "{a:?} {b:?}");
            for c in every {
                assert_eq!(a.with(b).with(c), a.with(b.with(c)), "{a:?} {b:?} {c:?}");
                assert_eq!(agreed([a, b, c]), a.with(b).with(c), "{a:?} {b:?} {c:?}");
            }
        }
    }
    assert_eq!(Of(Amplitude).with(Of(Power)).with(Of(Power)), Conflict);
    assert_eq!(Of(Amplitude).with(Of(Power).with(Of(Power))), Conflict);
    assert_eq!(Conflict.decibels(), None);
    assert_eq!(Unsaid.decibels(), None);
    assert_eq!(Of(Power).decibels(), Some(Power));
}

/// A value's ratio is said of it, never part of it: two values of one number
/// and unit are equal whatever each says, so that a limit of `q("0 dB")` at
/// one condition and `amplitude_db(1)` at another is one figure.
#[test]
fn a_values_ratio_takes_no_part_in_its_equality() {
    let literal = eval(&q(0.0, "dB"), &[]);
    let word = eval(&call("amplitude_db", vec![n(1.0)]), &[]);
    assert_eq!(literal.ratio, Ratio::Unsaid);
    assert_eq!(word.ratio, Ratio::Of(Decibels::Amplitude));
    assert_eq!(literal, word);
    assert_ne!(literal, Value::new(0.0, "dBm"));
    assert_ne!(literal, Value::new(1.0, "dB"));
}

/// `base` to the power `exponent`, a number.
fn pow_of(base: E, exponent: f64) -> E {
    pow(base, n(exponent))
}

/// The one rule of a level's ratio, by its linear unit's power degree.
#[test]
fn a_levels_ratio_is_its_linear_units() {
    use Decibels::{Amplitude, Power};
    for (unit, expected) in [
        ("dBm", Some(Power)),
        ("dBW", Some(Power)),
        ("dBV", Some(Amplitude)),
        ("dBu", Some(Amplitude)),
        ("dBm/Hz", Some(Power)),
        ("dB", None),
        ("dB/Hz", None),
        ("dB/K", None),
        ("V", None),
        ("", None),
        ("nonsense", None),
    ] {
        assert_eq!(level_decibels(unit), expected, "{unit}");
    }
    assert_eq!(Decibels::Amplitude.multiplier(), 20.0);
    assert_eq!(Decibels::Power.multiplier(), 10.0);
}
