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
    let power = Value::Quantity {
        value: -1.0,
        unit: "mW".to_string(),
    };
    assert_eq!(
        power.converted("dBm", None).unwrap_err().to_string(),
        "-1 mW has no level in dBm: a level is of a magnitude"
    );
}

#[test]
fn a_statistic_converts_the_bounds_that_its_limit_checks() {
    // The mean of 1 and 100 mW is at most 363 mW at 95 %, so at most
    // 30 dBm, though its lower bound, -262 mW, has no level.
    let mean = Value::Statistic(statistic(50.5, -262.0, 363.0, "mW"));
    let in_dbm = |figure: f64| quantity::convert(figure, "mW", "dBm").unwrap();
    let Held::Statistic(at_most) = converted(&mean, "dBm", Some(&limits::at_most(30.0))) else {
        panic!("a statistic stays one");
    };
    assert_eq!(
        (at_most.estimate, at_most.lower, at_most.upper),
        (in_dbm(50.5), f64::NEG_INFINITY, in_dbm(363.0))
    );
    assert_eq!(at_most.unit, "dBm");
    assert_eq!(at_most.samples, 2);
    // A limit that checks the lower bound, or no limit, converts it.
    for limit in [
        Some(limits::at_least(0.0)),
        Some(limits::absolute(30.0, 1.0).unwrap()),
        None,
    ] {
        let refused = mean.converted("dBm", limit.as_ref()).unwrap_err();
        assert!(
            refused.to_string().starts_with("-262 mW has no level"),
            "{refused}"
        );
    }
    // A bound that converts is converted, the one that the limit doesn't
    // check too.
    let positive = Value::Statistic(statistic(2.0, 1.0, 3.0, "mW"));
    let Held::Statistic(both) = converted(&positive, "dBm", Some(&limits::at_least(0.0))) else {
        panic!("a statistic stays one");
    };
    assert_eq!((both.lower, both.upper), (in_dbm(1.0), in_dbm(3.0)));
    // The estimate is converted first, and refused first.
    let below = Value::Statistic(statistic(-1.0, 1.0, 3.0, "mW"));
    assert!(
        below
            .converted("dBm", Some(&limits::at_most(0.0)))
            .unwrap_err()
            .to_string()
            .starts_with("-1 mW")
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
