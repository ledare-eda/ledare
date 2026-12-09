// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A value checked whole and converted into its limit's unit, as spec.py's
//! `value_in` and `_converted` did, in the crate `quantity`'s words.

use super::*;

use crate::limits;

fn quantity(value: Option<f64>, unit: Option<&str>) -> Quantity {
    Quantity {
        value,
        unit: unit.map(str::to_string),
        ..Default::default()
    }
}

fn statistic(estimate: f64, lower: f64, upper: f64, unit: &str) -> Statistic {
    Statistic {
        estimate,
        lower,
        upper,
        samples: 2,
        confidence: 0.95,
        unit: unit.to_string(),
        ..Default::default()
    }
}

fn converted(value: &Value, unit: &str, limit: Option<&Limit>) -> Held {
    value
        .converted(unit, limit)
        .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_quantity_is_whole() {
    assert_eq!(
        whole(&quantity(Some(-0.0), Some("mV"))),
        Ok((-0.0, "mV".to_string()))
    );
    for (unwhole, words) in [
        (quantity(Some(1.0), None), "a quantity without its unit"),
        (quantity(None, Some("V")), "a quantity without its value"),
        // Without both, its value is missed first.
        (quantity(None, None), "a quantity without its value"),
    ] {
        assert_eq!(whole(&unwhole).unwrap_err().to_string(), words);
    }
    let unread = whole(&quantity(Some(1.0), Some("parsec"))).unwrap_err();
    assert!(
        unread.to_string().starts_with("unit \"parsec\""),
        "{unread}"
    );
}

#[test]
fn a_quantity_is_converted_into_its_limits_unit() {
    let value = Value::of(Given::Quantity(quantity(Some(0.5), Some("mV")))).unwrap();
    assert_eq!(value.unit(), "mV");
    assert_eq!(value.held(), Held::Number(0.5));
    assert_eq!(
        converted(&value, "V", None),
        Held::Number(quantity::convert(0.5, "mV", "V").unwrap())
    );
    let gain = Value::Quantity {
        value: -1.0,
        unit: "V/V".to_string(),
        difference: false,
    };
    assert_eq!(
        gain.converted("dB", None).unwrap_err().to_string(),
        "-1 V/V has no level in dB: a level is of a magnitude"
    );
}

#[test]
fn a_statistic_converts_the_bounds_that_its_limit_checks() {
    // The mean of 1 and 100 V/V is at most 363 V/V at 95 %, so at most
    // 60 dB, though its lower bound, -262 V/V, has no level.
    let mean = Value::Statistic(statistic(50.5, -262.0, 363.0, "V/V"));
    let in_db = |figure: f64| quantity::convert(figure, "V/V", "dB").unwrap();
    let Held::Statistic(at_most) = converted(&mean, "dB", Some(&limits::at_most(60.0))) else {
        panic!("a statistic stays one");
    };
    assert_eq!(
        (at_most.estimate, at_most.lower, at_most.upper),
        (in_db(50.5), f64::NEG_INFINITY, in_db(363.0))
    );
    assert_eq!(at_most.unit, "dB");
    assert_eq!(at_most.samples, 2);
    // A limit that checks the lower bound, or no limit, converts it.
    for limit in [
        Some(limits::at_least(0.0)),
        Some(limits::within(30.0, 1.0).unwrap()),
        None,
    ] {
        let refused = mean.converted("dB", limit.as_ref()).unwrap_err();
        assert!(
            refused.to_string().starts_with("-262 V/V has no level"),
            "{refused}"
        );
    }
    // A bound that converts is converted, the one that the limit doesn't
    // check too.
    let positive = Value::Statistic(statistic(2.0, 1.0, 3.0, "V/V"));
    let Held::Statistic(both) = converted(&positive, "dB", Some(&limits::at_least(0.0))) else {
        panic!("a statistic stays one");
    };
    assert_eq!((both.lower, both.upper), (in_db(1.0), in_db(3.0)));
    // The estimate is converted first, and refused first.
    let below = Value::Statistic(statistic(-1.0, 1.0, 3.0, "V/V"));
    assert!(
        below
            .converted("dB", Some(&limits::at_most(0.0)))
            .unwrap_err()
            .to_string()
            .starts_with("-1 V/V")
    );
}

#[test]
fn a_spread_in_db_is_a_difference_of_levels() {
    let spread = Statistic {
        difference: true,
        ..statistic(1.0, 0.8, 1.3, "dB")
    };
    assert_eq!(
        Value::Statistic(spread.clone()).is_difference_of_levels(),
        Ok(true)
    );
    // A mean of levels is a level, not a difference.
    let mean = statistic(40.0, 39.0, 41.0, "dB");
    assert_eq!(Value::Statistic(mean).is_difference_of_levels(), Ok(false));
    // A spread in a linear unit is a value of it.
    let linear = Statistic {
        difference: true,
        ..statistic(1.0, 0.8, 1.3, "V")
    };
    assert_eq!(
        Value::Statistic(linear).is_difference_of_levels(),
        Ok(false)
    );
    let gain = Value::of(Given::Quantity(quantity(Some(40.0), Some("dB")))).unwrap();
    assert_eq!(gain.is_difference_of_levels(), Ok(false));
}

#[test]
fn a_quantity_given_as_a_difference_in_db_is_one() {
    let difference = Value::of(Given::Difference(quantity(Some(6.0), Some("dB")))).unwrap();
    assert_eq!(
        difference,
        Value::Quantity {
            value: 6.0,
            unit: "dB".to_string(),
            difference: true,
        }
    );
    assert_eq!(difference.is_difference_of_levels(), Ok(true));
    assert_eq!(difference.held(), Held::Number(6.0));
    // In a linear unit, or a slope's, a difference is a value of it.
    for unit in ["V", "dB/K"] {
        let linear = Value::of(Given::Difference(quantity(Some(1.0), Some(unit)))).unwrap();
        assert_eq!(linear.is_difference_of_levels(), Ok(false), "{unit}");
    }
    // Checked whole, as a quantity is.
    assert_eq!(
        Value::of(Given::Difference(quantity(None, Some("dB"))))
            .unwrap_err()
            .to_string(),
        "a quantity without its value"
    );
}

#[test]
fn a_limit_checks_a_number_or_a_statistics_bounds() {
    assert_eq!(Held::Number(1.5).figure(), Figure::Value(1.5));
    assert_eq!(
        Held::Statistic(statistic(1.0, 0.8, 1.3, "V")).figure(),
        Figure::Bounds {
            lower: 0.8,
            upper: 1.3
        }
    );
}
