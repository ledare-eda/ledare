// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The row walk of a checked expression, a look's column: real rows, complex
//! rows and the three words of a complex value's, a value that every row
//! reads alike, each row's domain left to IEEE arithmetic, and what the
//! checker refuses of a complex value (proposals/done/looks.md, step 13).

use super::*;
use crate::evaluator::{Expr, Node, check, evaluate};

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

fn op(op: Binary, left: E, right: E) -> E {
    Expr::binary(HERE, op, left, right)
}

fn call(function: &str, args: Vec<E>) -> E {
    Expr::call(HERE, function, args)
}

fn real(name: &str, values: &[f64], unit: &str) -> (Vec<String>, Given) {
    (
        vec![name.to_string()],
        Given::Rows {
            series: Series::Real(values.to_vec()),
            unit: unit.to_string(),
        },
    )
}

fn complex(name: &str, values: &[(f64, f64)], unit: &str) -> (Vec<String>, Given) {
    (
        vec![name.to_string()],
        Given::Rows {
            series: Series::Complex {
                real: values.iter().map(|(re, _)| *re).collect(),
                imaginary: values.iter().map(|(_, im)| *im).collect(),
            },
            unit: unit.to_string(),
        },
    )
}

fn value(name: &str, value: f64, unit: &str) -> (Vec<String>, Given) {
    (
        vec![name.to_string()],
        Given::Value(Value::new(value, unit)),
    )
}

/// `expr`'s rows and their unit, checked and evaluated over `names`.
#[track_caller]
fn rows_of(expr: &E, names: &[(Vec<String>, Given)], rows: usize) -> (Series, String) {
    let names: Names = names.iter().cloned().collect();
    let checked = check(expr, &names).unwrap_or_else(|errors| panic!("{errors:?}"));
    let series = evaluate_rows(&checked, &names, rows).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(series.is_complex(), checked.complex());
    (series, checked.unit().to_string())
}

/// That `series` is real and each of its rows within 1e-12 of `expected`'s.
#[track_caller]
fn close(series: &Series, expected: &[f64]) {
    let Series::Real(values) = series else {
        panic!("{series:?} is complex")
    };
    assert_eq!(values.len(), expected.len());
    for (found, wanted) in values.iter().zip(expected) {
        assert!((found - wanted).abs() < 1e-12, "{values:?} != {expected:?}");
    }
}

/// The one error of checking `expr` against `names`.
#[track_caller]
fn refusal(expr: &E, names: &[(Vec<String>, Given)]) -> String {
    let names: Names = names.iter().cloned().collect();
    match check(expr, &names) {
        Ok(checked) => panic!("checks, in {}", checked.unit()),
        Err(errors) => {
            assert_eq!(errors.len(), 1, "{errors:?}");
            errors[0].to_string()
        }
    }
}

#[test]
fn a_difference_and_a_power_of_real_rows() {
    // The StrongARM's leg 4: vod and the power drawn from the supply.
    let names = [
        real("outp", &[3.3, 1.0, 0.0], "V"),
        real("outn", &[3.3, 2.5, 3.3], "V"),
        real("vdd", &[3.3, 3.3, 3.3], "V"),
        real("VDD", &[0.0, -1e-3, -2e-6], "A"),
    ];
    let (vod, unit) = rows_of(&op(Binary::Subtract, x("outp"), x("outn")), &names, 3);
    assert_eq!(vod, Series::Real(vec![0.0, 1.0 - 2.5, -3.3]));
    assert_eq!(unit, "V");
    let drawn = op(
        Binary::Multiply,
        Expr::unary(HERE, crate::evaluator::Unary::Minus, x("vdd")),
        x("VDD"),
    );
    let (power, unit) = rows_of(&drawn, &names, 3);
    assert_eq!(
        power,
        Series::Real(vec![-3.3 * 0.0, -3.3 * -1e-3, -3.3 * -2e-6])
    );
    assert_eq!(unit, "V*A");
}

#[test]
fn a_value_is_read_alike_at_every_row_in_its_checked_unit() {
    let names = [real("out", &[1.0, 2.0], "V"), value("half", 1650.0, "mV")];
    let (rows, unit) = rows_of(&op(Binary::Subtract, x("out"), x("half")), &names, 2);
    assert_eq!(unit, "V");
    assert_eq!(rows, Series::Real(vec![1.0 - 1.65, 2.0 - 1.65]));
    let (rows, _) = rows_of(&q(2.0, "V"), &[], 3);
    assert_eq!(rows, Series::Real(vec![2.0; 3]));
}

#[test]
fn a_row_out_of_a_domain_is_what_ieee_arithmetic_gives() {
    // A transient's first row from rest: the ratio is NaN there, not an
    // error of the whole column.
    let names = [
        real("out", &[0.0, 1.0, -1.0], "V"),
        real("inp", &[0.0, 2.0, 0.0], "V"),
    ];
    let (ratio, unit) = rows_of(&op(Binary::Divide, x("out"), x("inp")), &names, 3);
    assert_eq!(unit, "V/V");
    let Series::Real(values) = ratio else {
        panic!("real")
    };
    assert!(values[0].is_nan());
    assert_eq!(values[1], 0.5);
    assert_eq!(values[2], f64::NEG_INFINITY);
    let level = call(
        "amplitude_db",
        vec![op(Binary::Divide, x("out"), q(1.0, "V"))],
    );
    let (levels, unit) = rows_of(&level, &names, 3);
    assert_eq!(unit, "dB");
    let Series::Real(values) = levels else {
        panic!("real")
    };
    assert_eq!(values[0], f64::NEG_INFINITY);
    assert_eq!(values[1], 0.0);
    assert!(values[2].is_nan(), "a negative ratio has no level");
}

#[test]
fn complex_arithmetic_is_of_both_parts() {
    let names = [
        complex("out", &[(1.0, 1.0), (0.0, 2.0)], "V"),
        complex("inp", &[(1.0, 0.0), (0.0, 1.0)], "V"),
    ];
    let (sum, _) = rows_of(&op(Binary::Add, x("out"), x("inp")), &names, 2);
    assert_eq!(
        sum,
        Series::Complex {
            real: vec![2.0, 0.0],
            imaginary: vec![1.0, 3.0]
        }
    );
    let (ratio, unit) = rows_of(&op(Binary::Divide, x("out"), x("inp")), &names, 2);
    assert_eq!(unit, "V/V");
    assert_eq!(
        ratio,
        Series::Complex {
            real: vec![1.0, 2.0],
            imaginary: vec![1.0, 0.0]
        }
    );
    let (product, unit) = rows_of(&op(Binary::Multiply, x("out"), x("inp")), &names, 2);
    assert_eq!(unit, "V*V");
    assert_eq!(
        product,
        Series::Complex {
            real: vec![1.0, -2.0],
            imaginary: vec![1.0, 0.0]
        }
    );
    // A real value is a complex one of no imaginary part: 1 - (1 + i).
    let less = op(Binary::Subtract, q(1.0, "V"), x("out"));
    let (rows, _) = rows_of(&less, &names, 2);
    assert_eq!(
        rows,
        Series::Complex {
            real: vec![0.0, 1.0],
            imaginary: vec![-1.0, -2.0]
        }
    );
}

#[test]
fn a_loop_gain_of_a_closed_response_and_its_magnitude_phase_and_parts() {
    // T / (1 - T) of a follower's response T, as LoopGain computes it: at
    // T = 0.5 the loop gain is 1, and at T = i it is (i - 1) / 2.
    let names = [
        complex("out", &[(0.5, 0.0), (0.0, 1.0)], "V"),
        complex("inp", &[(1.0, 0.0), (1.0, 0.0)], "V"),
    ];
    let t = || op(Binary::Divide, x("out"), x("inp"));
    let looped = op(
        Binary::Divide,
        t(),
        op(Binary::Subtract, q(1.0, "V/V"), t()),
    );
    // In the formula language's units, which don't cancel like units yet
    // (proposals/done/decibels_and_ratios.md, step 5).
    let (rows, unit) = rows_of(&looped, &names, 2);
    assert_eq!(unit, "(V/V)/(V/V)");
    assert_eq!(
        rows,
        Series::Complex {
            real: vec![1.0, -0.5],
            imaginary: vec![0.0, 0.5]
        }
    );
    let (magnitude, unit) = rows_of(&call("abs", vec![looped.clone()]), &names, 2);
    assert_eq!(unit, "(V/V)/(V/V)");
    assert_eq!(magnitude, Series::Real(vec![1.0, 0.5f64.hypot(0.5)]));
    let (phase, unit) = rows_of(&call("phase", vec![looped.clone()]), &names, 2);
    assert_eq!(unit, "deg");
    close(&phase, &[0.0, 135.0]);
    let (part, unit) = rows_of(&call("real", vec![looped.clone()]), &names, 2);
    assert_eq!(
        (part, unit.as_str()),
        (Series::Real(vec![1.0, -0.5]), "(V/V)/(V/V)")
    );
    let (part, _) = rows_of(&call("imag", vec![looped.clone()]), &names, 2);
    assert_eq!(part, Series::Real(vec![0.0, 0.5]));
    // In dB, of its magnitude, a ratio of amplitudes.
    let level = call("amplitude_db", vec![call("abs", vec![looped])]);
    let (db, unit) = rows_of(&level, &names, 2);
    assert_eq!(unit, "dB");
    let Series::Real(db) = db else { panic!("real") };
    assert_eq!(db[0], 0.0);
    assert!((db[1] - 20.0 * 0.5f64.hypot(0.5).log10()).abs() < 1e-12);
}

#[test]
fn a_phase_is_within_minus_180_and_180() {
    let names = [complex(
        "z",
        &[(-1.0, 0.0), (-1.0, -1e-300), (0.0, -1.0), (1.0, 1.0)],
        "V",
    )];
    let (phase, _) = rows_of(&call("phase", vec![x("z")]), &names, 4);
    close(&phase, &[180.0, -180.0, -90.0, 45.0]);
    // Of a real value, 0 or 180, and its parts are itself and 0.
    let names = [real("v", &[2.0, -2.0], "V")];
    let (phase, _) = rows_of(&call("phase", vec![x("v")]), &names, 2);
    close(&phase, &[0.0, 180.0]);
    let (part, _) = rows_of(&call("imag", vec![x("v")]), &names, 2);
    assert_eq!(part, Series::Real(vec![0.0, 0.0]));
}

#[test]
fn a_complex_value_takes_a_whole_power() {
    let names = [complex("z", &[(0.0, 1.0), (2.0, 0.0)], "V")];
    let (square, unit) = rows_of(&op(Binary::Power, x("z"), n(2.0)), &names, 2);
    assert_eq!(unit, "V^2");
    assert_eq!(
        square,
        Series::Complex {
            real: vec![-1.0, 4.0],
            imaginary: vec![0.0, 0.0]
        }
    );
    let inverse = op(
        Binary::Power,
        x("z"),
        Expr::unary(HERE, crate::evaluator::Unary::Minus, n(1.0)),
    );
    let (rows, unit) = rows_of(&inverse, &names, 2);
    assert_eq!(unit, "1/V");
    assert_eq!(
        rows,
        Series::Complex {
            real: vec![0.0, 0.5],
            imaginary: vec![-1.0, 0.0]
        }
    );
    let refused = refusal(&op(Binary::Power, x("z"), n(0.5)), &names);
    assert!(
        refused.contains("a complex value takes a whole power"),
        "{refused}"
    );
}

#[test]
fn a_complex_value_is_refused_by_every_other_function() {
    let names = [complex("z", &[(1.0, 1.0)], "V"), real("v", &[1.0], "V")];
    for function in ["min", "max"] {
        let refused = refusal(&call(function, vec![x("v"), x("z")]), &names);
        assert!(refused.contains("is complex"), "{refused}");
    }
    let ratio = || op(Binary::Divide, x("z"), q(1.0, "V"));
    for function in ["exp", "ln", "log10", "amplitude_db", "power_db"] {
        let refused = refusal(&call(function, vec![ratio()]), &names);
        assert!(
            refused.contains(&format!("{function} takes a real value"))
                && refused.contains("abs(x)"),
            "{refused}"
        );
    }
    // sqrt refuses it before it is lowered to a power.
    let refused = refusal(&call("sqrt", vec![x("z")]), &names);
    assert!(refused.contains("sqrt takes a real value"), "{refused}");
    // A level of it, and a conversion that isn't a scale.
    let refused = refusal(&Expr::to(HERE, x("z"), "dBV"), &names);
    assert!(refused.contains("converts by a scale alone"), "{refused}");
    let (rows, unit) = rows_of(&Expr::to(HERE, x("z"), "mV"), &names, 1);
    assert_eq!(unit, "mV");
    assert_eq!(
        rows,
        Series::Complex {
            real: vec![1000.0],
            imaginary: vec![1000.0]
        }
    );
    let refused = refusal(&op(Binary::Add, x("z"), q(3.0, "dB")), &names);
    assert!(refused.contains("linear values alone"), "{refused}");
}

#[test]
fn a_value_evaluation_refuses_a_complex_name() {
    let names: Names = [complex("z", &[(1.0, 1.0)], "V")].into_iter().collect();
    let checked = check(&call("abs", vec![x("z")]), &names).unwrap();
    let values: BTreeMap<Vec<String>, Value> = BTreeMap::new();
    let error = evaluate(&checked, &values).unwrap_err();
    assert!(error.message.contains("is complex"), "{}", error.message);
}

#[test]
fn a_name_of_another_length_or_kind_is_refused() {
    let names: Names = [real("v", &[1.0, 2.0], "V")].into_iter().collect();
    let checked = check(&x("v"), &names).unwrap();
    let error = evaluate_rows(&checked, &names, 3).unwrap_err();
    assert!(error.message.contains("has 2 rows, and the plot 3"));
    let complex_names: Names = [complex("v", &[(1.0, 0.0), (2.0, 0.0)], "V")]
        .into_iter()
        .collect();
    let error = evaluate_rows(&checked, &complex_names, 2).unwrap_err();
    assert!(error.message.contains("complex, where it was checked real"));
}

#[test]
fn a_tree_of_no_name_needs_no_scope() {
    // A literal formula put in its place, as the look's columns read one.
    let tree = Expr {
        at: HERE,
        node: Node::Quantity {
            value: 3.0,
            unit: "V".to_string(),
        },
    };
    let (rows, unit) = rows_of(&tree, &[], 2);
    assert_eq!((rows, unit.as_str()), (Series::Real(vec![3.0, 3.0]), "V"));
}

#[test]
fn values_in_db_compose_by_ratio_at_each_row_as_a_value_does() {
    // A gain in dB times another adds their dB, over another subtracts
    // them, and to a power scales them, row by row as the scalar walk
    // composes one value (decibels and ratios, step 4).
    let names = [real("gain", &[0.0, 20.0, -3.0], "dB")];
    let cases = [
        (
            op(Binary::Multiply, x("gain"), q(6.0, "dB")),
            vec![6.0, 26.0, 3.0],
        ),
        (
            op(Binary::Divide, x("gain"), q(6.0, "dB")),
            vec![-6.0, 14.0, -9.0],
        ),
        (op(Binary::Power, x("gain"), n(2.0)), vec![0.0, 40.0, -6.0]),
    ];
    for (expr, expected) in cases {
        let (rows, unit) = rows_of(&expr, &names, 3);
        assert_eq!(unit, "dB");
        assert_eq!(rows, Series::Real(expected.clone()));
        // The scalar walk of each row's value gives the same.
        let checked = check(&expr, &names.iter().cloned().collect::<Names>()).unwrap();
        for (row, value) in [0.0, 20.0, -3.0].into_iter().enumerate() {
            let values: BTreeMap<String, Value> = [("gain".to_string(), Value::new(value, "dB"))]
                .into_iter()
                .collect();
            assert_eq!(evaluate(&checked, &values).unwrap().value, expected[row]);
        }
    }
}
