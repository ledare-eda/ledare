// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An estimate's arithmetic by kind, in spec.py's words, its bounds kept in
//! order as Python's `min` and `max` kept them, its units carried as a
//! quantity's, and a spread never negated.

use super::*;

fn estimate(estimate: f64, lower: f64, upper: f64, unit: &str) -> Estimate {
    Estimate(Statistic {
        estimate,
        lower,
        upper,
        samples: 10,
        confidence: 0.95,
        unit: unit.to_string(),
        ..Default::default()
    })
}

fn spread(estimate: f64, lower: f64, upper: f64, unit: &str) -> Estimate {
    let mut spread = self::estimate(estimate, lower, upper, unit);
    spread.0.spread = true;
    spread.0.difference = true;
    spread
}

fn quantity(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn figures(estimate: &Estimate) -> (f64, f64, f64) {
    (estimate.0.lower, estimate.0.estimate, estimate.0.upper)
}

fn refused(result: Result<Estimate, Refusal>) -> Refusal {
    match result {
        Ok(estimate) => panic!("refused, not {estimate:?}"),
        Err(refusal) => refusal,
    }
}

#[test]
fn its_kind_is_its_units() {
    assert_eq!(estimate(1.0, 0.8, 1.3, "V").kind(), Ok("linear"));
    assert_eq!(estimate(1.0, 0.8, 1.3, "degC").kind(), Ok("absolute"));
    // Of no unit, as only one made by hand is, and of one that the
    // registry doesn't read, in the crate `quantity`'s words.
    for unit in ["", "furlong"] {
        assert!(
            matches!(
                estimate(1.0, 0.8, 1.3, unit).kind(),
                Err(Refusal::Quantity(_))
            ),
            "{unit}"
        );
    }
}

#[test]
fn a_scale_carries_its_bounds_in_order() {
    let volts = estimate(1.0, 0.8, 1.3, "V");
    assert_eq!(
        figures(&volts.scaled(3.0).unwrap()),
        (0.8 * 3.0, 3.0, 1.3 * 3.0)
    );
    assert_eq!(figures(&volts.scaled(-1.0).unwrap()), (-1.3, -1.0, -0.8));
    assert_eq!(volts.scaled(3.0).unwrap().0.unit, "V");
    // Over a number, as times its reciprocal.
    assert_eq!(
        figures(&volts.over(4.0).unwrap()),
        figures(&volts.scaled(1.0 / 4.0).unwrap())
    );
    assert_eq!(refused(volts.over(0.0)), Refusal::ZeroDivision);
    // A scale that isn't a number gives no statistic, as no limit holds one
    // (`a_statistic_that_isnt_finite_is_refused`).
    assert!(volts.scaled(f64::NAN).is_err());
    // Of 0 and -0, the first of each.
    let zero = estimate(0.0, 0.0, 0.0, "V").scaled(-0.0).unwrap();
    assert_eq!(zero.0.lower.to_bits(), (-0.0f64).to_bits());
    assert_eq!(zero.0.upper.to_bits(), (-0.0f64).to_bits());
}

/// A spread is never negated: its negation, and a negative number or
/// quantity that scales, multiplies or divides it, are refused naming
/// abs(...), as a spread below zero would pass any upper limit. Of a mean,
/// each means what it says.
#[test]
fn a_spread_is_never_negated() {
    let spread = spread(1.0, 0.8, 1.3, "V");
    let words = |what: &str| Refusal::Value(bounds::never_negated(what));
    assert_eq!(refused(spread.negated()), words("its negation"));
    assert_eq!(
        refused(spread.scaled(-2.0)),
        words("a negative number, -2,")
    );
    assert_eq!(refused(spread.over(-2.0)), words("a negative number, -2,"));
    assert_eq!(
        refused(spread.multiplied(&quantity(-2.0, "V/V"))),
        words("a negative quantity, -2 V/V,")
    );
    // The sense of a branch current of -1 mA, which only the run knows.
    let over = refused(spread.divided(&quantity(-1.0, "mA")));
    assert_eq!(over, words("a negative quantity, -1 mA,"));
    assert!(over.to_string().contains("abs(...)"), "{over}");
    // Of its size, abs(...) of the divisor, it is a spread.
    let current = spread.divided(&quantity(1.0, "mA")).unwrap();
    assert!(current.0.spread && current.0.estimate > 0.0);
    // A factor of zero, of either sign, negates nothing.
    assert!(spread.scaled(0.0).is_ok() && spread.scaled(-0.0).is_ok());
    assert!(spread.multiplied(&quantity(-0.0, "V/V")).is_ok());
    // Its absolute value is itself, and a spread shifted is no longer one.
    assert_eq!(spread.absolute().unwrap(), spread);
    let shifted = spread.minus(&quantity(2.0, "V")).unwrap();
    assert_eq!(
        figures(&shifted.negated().unwrap()),
        (-(1.3 + -2.0), -(1.0 + -2.0), -(0.8 + -2.0))
    );
    let mean = estimate(1.0, 0.8, 1.3, "V");
    assert_eq!(figures(&mean.negated().unwrap()), (-1.3, -1.0, -0.8));
    assert!(mean.multiplied(&quantity(-1.0, "V/V")).is_ok());
}

/// No statistic is in dB, a level or a compound unit with a logarithmic
/// part (`bounds::statistic_unit`), so an estimate made by hand in one takes
/// no arithmetic.
#[test]
fn an_estimate_in_db_or_of_a_level_takes_no_arithmetic() {
    for unit in ["dB", "dBm", "dB/K", "dBm/Hz"] {
        let words = format!(
            "an estimate in {unit}, which composes by ratio or takes no arithmetic, is no \
             statistic's: no statistic is in dB, a level or a compound unit with a logarithmic \
             part"
        );
        for result in [
            estimate(40.0, 38.0, 42.0, unit).scaled(2.0),
            spread(1.0, 0.8, 1.3, unit).scaled(3.0),
            estimate(40.0, 38.0, 42.0, unit).absolute(),
            estimate(40.0, 38.0, 42.0, unit).divided(&quantity(2.0, "dB")),
            estimate(40.0, 38.0, 42.0, unit).multiplied(&quantity(2.0, "1")),
            estimate(40.0, 38.0, 42.0, unit).plus(&quantity(3.0, "dB")),
            estimate(40.0, 38.0, 42.0, unit).minus(&quantity(30.0, unit)),
            estimate(40.0, 38.0, 42.0, unit).converted("1"),
        ] {
            assert_eq!(refused(result), Refusal::Value(words.clone()));
        }
    }
}

#[test]
fn an_absolute_temperature_takes_no_scale() {
    assert_eq!(
        refused(estimate(25.0, 24.0, 26.0, "degC").absolute()),
        Refusal::Value(
            "an estimate in degC, an absolute temperature, takes no absolute value: take it of a \
             difference, the estimate less a quantity in degC"
                .to_string()
        )
    );
}

/// A mean of temperatures in degC takes neither a product nor a quotient;
/// their spread, in K, is linear and takes both, and so does a mean less a
/// temperature, a difference in K.
#[test]
fn a_temperature_takes_no_product_or_quotient() {
    let mean = estimate(25.0, 24.0, 26.0, "degC");
    for (result, what) in [
        (mean.multiplied(&quantity(2.0, "1")), "product with"),
        (mean.divided(&quantity(2.0, "K")), "quotient by"),
    ] {
        assert_eq!(
            refused(result),
            Refusal::Value(format!(
                "an estimate in degC, an absolute temperature, takes no {what} a quantity: take \
                 it of a difference, the estimate less a quantity in degC"
            ))
        );
    }
    let per = spread(2.0, 1.8, 2.5, "K")
        .divided(&quantity(100.0, "K"))
        .unwrap();
    assert_eq!(
        (per.0.unit.as_str(), per.0.estimate),
        ("1", 2.0 * (1.0 / 100.0))
    );
    let drift = mean
        .minus(&quantity(20.0, "degC"))
        .and_then(|drift| drift.multiplied(&quantity(2e-3, "1/K")))
        .unwrap();
    assert_eq!(drift.0.unit, "K*(1/K)");
    assert!(quantity::same_dimension(&drift.0.unit, "1").unwrap());
}

/// A sense resistor's current, three sigma of the drops across it over its
/// resistance, is the same whatever the resistance's prefix: in the
/// quotient of their units, which converts to A, 3 mA of 30 uV over 10
/// mohm, where a quotient that read the divisor's figure alone gave 3 uA.
#[test]
fn a_quotient_keeps_its_units() {
    let drops = spread(30e-6, 25e-6, 36e-6, "V");
    let current = |resistance: Quantity| {
        drops
            .divided(&resistance)
            .and_then(|current| current.converted("A"))
            .unwrap()
    };
    let ohms = current(quantity(0.01, "ohm"));
    let milliohms = current(quantity(10.0, "mohm"));
    for (by, other) in [(&ohms, &milliohms), (&milliohms, &ohms)] {
        assert_eq!(by.0.unit, "A");
        assert!(by.0.spread && by.0.difference);
        let (a, b) = (figures(by), figures(other));
        for (x, y) in [(a.0, b.0), (a.1, b.1), (a.2, b.2)] {
            assert!((x - y).abs() <= 1e-15 * x.abs(), "{x} and {y}");
        }
    }
    assert!((ohms.0.estimate - 3e-3).abs() < 1e-15);
    // Before it is converted, in the quotient of the units as written.
    let per = drops.divided(&quantity(10.0, "mohm")).unwrap();
    assert_eq!(
        (per.0.unit.as_str(), per.0.estimate),
        ("V/mohm", 30e-6 * (1.0 / 10.0))
    );
    // Over a quantity of its own dimension, their ratio, in 1, the divisor
    // converted into its unit, as before.
    let ratio = spread(1.0, 0.8, 1.3, "mV")
        .divided(&quantity(2.0, "V"))
        .unwrap();
    assert_eq!(ratio.0.unit, "1");
    assert!(ratio.0.spread && ratio.0.difference);
    assert_eq!(
        figures(&ratio),
        (0.8 * (1.0 / 2000.0), 1.0 / 2000.0, 1.3 * (1.0 / 2000.0))
    );
    // Of a statistic in 1 over a quantity of a dimension, in its unit's
    // reciprocal, as `/` gives it.
    let per_volt = estimate(1.0, 0.8, 1.3, "1")
        .divided(&quantity(2.0, "V"))
        .unwrap();
    assert_eq!(per_volt.0.unit, "1/V");
}

/// Like units cancel, and a statistic still tells a bare number from a
/// quantity in `1`: a spread of ratios over a number keeps its unit, as the
/// voltage divider's over its target does, and over a quantity of no
/// dimension, `1` or `A/A` alike, is their ratio in 1, as the current
/// mirror's over its target is, of the same figures.
#[test]
fn a_bare_number_and_a_quantity_in_one_divide_a_statistic_alike() {
    let spread = spread(0.02, 0.018, 0.025, "1");
    let over_number = spread.over(2.0).unwrap();
    assert_eq!(over_number.0.unit, "1");
    assert!(over_number.0.spread && over_number.0.difference);
    for unit in ["1", "A/A", "V/V"] {
        let over_quantity = spread.divided(&quantity(2.0, unit)).unwrap();
        assert_eq!(over_quantity.0.unit, "1", "{unit}");
        assert!(
            over_quantity.0.spread && over_quantity.0.difference,
            "{unit}"
        );
        assert_eq!(figures(&over_quantity), figures(&over_number), "{unit}");
    }
    // Over a ratio of another scale, by its value converted.
    let over_milli = spread.divided(&quantity(2000.0, "mA/A")).unwrap();
    assert_eq!(figures(&over_milli), figures(&over_number));
}

#[test]
fn a_product_keeps_its_units() {
    // A spread in V by a gain in V/V is in V's dimension, the values
    // multiplied as they stand.
    let spread = spread(1.0, 0.8, 1.3, "V");
    let gained = spread.multiplied(&quantity(20.0, "mV/V")).unwrap();
    assert_eq!(gained.0.unit, "V*(mV/V)");
    assert!(quantity::same_dimension(&gained.0.unit, "V").unwrap());
    assert_eq!(figures(&gained), (0.8 * 20.0, 20.0, 1.3 * 20.0));
    assert!(gained.0.spread && gained.0.difference);
    assert_eq!(
        gained.converted("mV").unwrap().0.estimate,
        quantity::convert(20.0, "V*(mV/V)", "mV").unwrap()
    );
    // A statistic in 1 times a quantity is in its unit.
    let ratio = estimate(0.5, 0.4, 0.6, "1")
        .multiplied(&quantity(2.0, "A"))
        .unwrap();
    assert_eq!((ratio.0.unit.as_str(), ratio.0.estimate), ("A", 1.0));
    assert_eq!(
        spread.multiplied(&quantity(2.0, "A")).unwrap().0.unit,
        "V*A"
    );
}

#[test]
fn a_product_or_a_quotient_that_means_nothing_is_refused() {
    for (unit, by) in [("V", "dBm"), ("V/V", "dB"), ("V", "degC"), ("V", "dB/K")] {
        for (result, what) in [
            (
                estimate(1.0, 0.8, 1.3, unit).divided(&quantity(2.0, by)),
                "quotient by",
            ),
            (
                estimate(1.0, 0.8, 1.3, unit).multiplied(&quantity(2.0, by)),
                "product with",
            ),
        ] {
            assert_eq!(
                refused(result),
                Refusal::Value(format!(
                    "an estimate in {unit} takes no {what} a value in {by}: a statistic \
                     multiplies and divides by a linear quantity alone, not by a value in dB, a \
                     level, a temperature in degC or a compound unit with a logarithmic part"
                ))
            );
        }
    }
    assert_eq!(
        refused(estimate(1.0, 0.8, 1.3, "V").divided(&quantity(0.0, "mV"))),
        Refusal::ZeroDivision
    );
    assert_eq!(
        refused(estimate(1.0, 0.8, 1.3, "V").divided(&quantity(0.0, "ohm"))),
        Refusal::ZeroDivision
    );
    assert_eq!(Refusal::ZeroDivision.to_string(), "float division by zero");
    // A divisor without its value, in the crate `quantity`'s words.
    let unvalued = Quantity {
        unit: Some("V".to_string()),
        ..Default::default()
    };
    assert_eq!(
        refused(estimate(1.0, 0.8, 1.3, "V").divided(&unvalued)),
        Refusal::Quantity("a quantity without its value".to_string())
    );
}

/// `to()` converts a statistic as it converts a quantity: a spread of
/// ratios of 0.02 is 2 %; it refuses a unit of another dimension, and one
/// in dB, a level or a compound unit with a logarithmic part.
#[test]
fn to_converts_as_a_quantity_converts() {
    let spread = spread(0.02, 0.018, 0.025, "1");
    let percent = spread.converted("%").unwrap();
    assert_eq!(percent.0.unit, "%");
    let to = |figure: f64| quantity::convert(figure, "1", "%").unwrap();
    assert_eq!(figures(&percent), (to(0.018), to(0.02), to(0.025)));
    assert!((percent.0.estimate - 2.0).abs() < 1e-12);
    assert!(percent.0.spread && percent.0.difference);
    // Into its own unit's text, as it was, to the bit.
    let volts = estimate(1.5, 0.5, 2.0, "V");
    assert_eq!(volts.converted("V").unwrap(), volts);
    // Of a temperature's spread, into mK; of a mean in degC, into degC
    // alone.
    assert_eq!(
        spread_converted(2.0, "K", "mK"),
        quantity::convert(2.0, "K", "mK").unwrap()
    );
    for (unit, into) in [("V", "A"), ("K", "degC"), ("degC", "K"), ("V", "furlong")] {
        assert!(
            matches!(
                estimate(1.0, 0.8, 1.3, unit).converted(into),
                Err(Refusal::Quantity(_))
            ),
            "{unit} to {into}"
        );
    }
    for (unit, instead) in [
        (
            "dB",
            "convert it to a linear unit, as \"1\" or \"%\"".to_string(),
        ),
        (
            "dB/K",
            "convert it to a linear unit, as \"1\" or \"%\"".to_string(),
        ),
        (
            "dBm",
            "hold it in its linear unit, W, to a limit in dBm, which holds it as it stands"
                .to_string(),
        ),
    ] {
        assert_eq!(
            refused(estimate(1e-3, 0.8e-3, 1.3e-3, "W").converted(unit)),
            Refusal::Value(format!(
                "a statistic is linear, and converts to no unit that composes by ratio or takes \
                 no arithmetic, as {unit}: {instead}"
            ))
        );
    }
}

fn spread_converted(estimate: f64, unit: &str, into: &str) -> f64 {
    spread(estimate, estimate, estimate, unit)
        .converted(into)
        .unwrap()
        .0
        .estimate
}

#[test]
fn a_shift_is_by_a_difference_of_its_unit() {
    let volts = estimate(1.0, 0.8, 1.3, "V");
    let less = volts.minus(&quantity(1.0, "V")).unwrap();
    assert_eq!(figures(&less), (0.8 + -1.0, 1.0 + -1.0, 1.3 + -1.0));
    let more = volts.plus(&quantity(100.0, "mV")).unwrap();
    let by = quantity::convert(100.0, "mV", "V").unwrap();
    assert_eq!(figures(&more), (0.8 + by, 1.0 + by, 1.3 + by));
    // A spread shifted is no longer one.
    let shifted = spread(1.0, 0.8, 1.3, "V")
        .plus(&quantity(0.1, "V"))
        .unwrap();
    assert!(!shifted.0.spread && shifted.0.difference);
    // A temperature by K or mK, keeping degC.
    let warmer = estimate(25.0, 24.0, 26.0, "degC")
        .plus(&quantity(1.0, "K"))
        .unwrap();
    assert_eq!((warmer.0.unit.as_str(), warmer.0.estimate), ("degC", 26.0));
}

#[test]
fn an_absolute_temperature_less_a_value_of_its_unit_is_a_difference() {
    let below = estimate(25.0, 24.0, 26.0, "degC")
        .minus(&quantity(20.0, "degC"))
        .unwrap();
    assert_eq!((below.0.unit.as_str(), below.0.difference), ("K", true));
}

#[test]
fn a_shift_that_means_nothing_is_refused() {
    assert_eq!(
        refused(spread(1.0, 0.8, 1.3, "V/V").plus(&quantity(3.0, "dB"))),
        Refusal::Value(
            "an estimate in V/V, a difference, shifts by a difference of its unit, in V/V, not by \
             a value in dB"
                .to_string()
        )
    );
    assert_eq!(
        refused(estimate(25.0, 24.0, 26.0, "degC").plus(&quantity(20.0, "degC"))),
        Refusal::Value(
            "an estimate in degC shifts by a difference of its unit, in K, or less a value in \
             degC, not by a value in degC"
                .to_string()
        )
    );
    assert_eq!(
        refused(estimate(1.0, 0.8, 1.3, "V").minus(&quantity(1.0, "A"))),
        Refusal::Value(
            "an estimate in V shifts by a difference of its unit, in V, not less a value in A"
                .to_string()
        )
    );
}

/// A number shifts an estimate of no dimension as the quantity that it is
/// in 1, converted into the estimate's unit: a ratio in % less 1 is less
/// 100 %, the relative error; one of a dimension shifts by a quantity.
#[test]
fn a_number_shifts_an_estimate_of_no_dimension_in_its_unit() {
    let ratio = spread(1.02, 1.01, 1.03, "1").plus_number(-1.0).unwrap();
    assert_eq!(figures(&ratio), (1.01 + -1.0, 1.02 + -1.0, 1.03 + -1.0));
    assert!(!ratio.0.spread);
    let percent = estimate(102.0, 101.0, 103.0, "%")
        .plus_number(-1.0)
        .unwrap();
    let by = quantity::convert(-1.0, "1", "%").unwrap();
    assert_eq!(by, -100.0);
    assert_eq!(figures(&percent), (101.0 + by, 102.0 + by, 103.0 + by));
    assert_eq!(percent.0.unit, "%");
    for unit in ["V", "degC"] {
        assert_eq!(
            refused(estimate(1.0, 0.8, 1.3, unit).plus_number(1.0)),
            Refusal::Type(format!(
                "an estimate in {unit} shifts by a quantity, not by a number: a number shifts an \
                 estimate of no dimension"
            ))
        );
    }
}

#[test]
fn an_absolute_value_of_an_interval_about_zero_is_from_zero() {
    let volts = estimate(1.0, 0.8, 1.3, "V");
    assert_eq!(volts.absolute().unwrap(), volts);
    assert_eq!(volts.scaled(-1.0).unwrap().absolute().unwrap(), volts);
    let about = estimate(-0.1, -0.2, 0.3, "V").absolute().unwrap();
    assert_eq!(figures(&about), (0.0, 0.1, 0.3));
    let below = estimate(-0.1, -0.4, 0.3, "V").absolute().unwrap();
    assert_eq!(below.0.upper, 0.4);
    // A NaN bound, as a sample that isn't a number gives, is refused, as no
    // limit holds it.
    assert_eq!(
        refused(estimate(f64::NAN, f64::NAN, f64::NAN, "V").absolute()),
        Refusal::Value(not_finite(
            "the statistic under abs(...)",
            f64::NAN,
            "V",
            f64::NAN,
            f64::NAN
        ))
    );
}

/// A NaN never counts as a pass: a product, a quotient, a conversion or a
/// number's shift that gives a statistic whose estimate or a bound isn't
/// finite is refused, whether it overflows or was of one that isn't, as a
/// NaN would pass or fail a limit by accident and an infinite bound pass a
/// limit on its side.
#[test]
fn a_statistic_that_isnt_finite_is_refused() {
    let why = "which isn't finite: no limit holds a statistic that isn't, as one that isn't a \
               number would pass or fail it by accident, and an infinite bound would pass a \
               limit on its side";
    let words = |what: &str, figures: &str| Refusal::Value(format!("{what} is {figures}, {why}"));
    let spread = spread(2.0, 1.8, 2.5, "V");
    let nan = estimate(f64::NAN, 0.5, 2.0, "V");
    // A product past the doubles' range, and of a statistic that isn't a
    // number.
    assert_eq!(
        refused(spread.multiplied(&quantity(1e308, "1"))),
        words("a statistic times 1e+308 1", "inf V, from inf to inf")
    );
    assert_eq!(
        refused(nan.multiplied(&quantity(2.0, "A"))),
        words("a statistic times 2 A", "nan V*A, from 1 to 4")
    );
    // A quotient past the doubles' range, and by a quantity that isn't a
    // number.
    assert_eq!(
        refused(spread.divided(&quantity(1e-308, "ohm"))),
        words("a statistic over 1e-308 ohm", "inf V/ohm, from inf to inf")
    );
    assert!(matches!(
        refused(spread.divided(&quantity(f64::NAN, "ohm"))),
        Refusal::Value(found) if found.ends_with(why)
    ));
    // A conversion, into another unit and into its own.
    assert_eq!(
        refused(nan.converted("mV")),
        words("a statistic in mV", "nan mV, from 500 to 2000")
    );
    assert_eq!(
        refused(nan.converted("V")),
        words("a statistic in V", "nan V, from 0.5 to 2")
    );
    assert!(
        refused(estimate(1e300, 1e300, 1.5e300, "V").converted("nV"))
            .to_string()
            .contains("isn't finite")
    );
    // A number's shift, past the doubles' range and of one that isn't a
    // number.
    assert_eq!(
        refused(estimate(1.5e308, 1e308, 1.7e308, "1").plus_number(1e308)),
        words("a statistic plus 1e+308", "inf 1, from inf to inf")
    );
    assert_eq!(
        refused(estimate(f64::NAN, 0.5, 2.0, "%").plus_number(-1.0)),
        words("a statistic plus -1", "nan %, from -99.5 to -98")
    );
}

/// Every operation checks its three figures before it orders its bounds,
/// where Python's `min` and `max` would drop a NaN in the second: of an
/// upper bound that isn't a number, a scale, a product, a shift and an
/// absolute value are refused, and so is the review's example, a mean
/// whose bounds are 0.8 V and 1.9 V times 1e308 A, of which the lower bound,
/// 8e307 W, is finite and the upper isn't, which `at_least` would pass.
#[test]
fn a_nan_that_ordering_would_drop_is_refused() {
    let half = estimate(1.5, 1.0, f64::NAN, "V");
    let words = |what: &str, estimate: f64, unit: &str, low: f64, high: f64| {
        Refusal::Value(not_finite(what, estimate, unit, low, high))
    };
    assert_eq!(
        refused(half.scaled(2.0)),
        words("a statistic times 2", 3.0, "V", 2.0, f64::NAN)
    );
    assert_eq!(
        refused(half.multiplied(&quantity(2.0, "A"))),
        words("a statistic times 2 A", 3.0, "V*A", 2.0, f64::NAN)
    );
    assert_eq!(
        refused(half.plus(&quantity(1.0, "V"))),
        words("a statistic plus 1 V", 2.5, "V", 2.0, f64::NAN)
    );
    assert_eq!(
        refused(half.absolute()),
        words("the statistic under abs(...)", 1.5, "V", 1.0, f64::NAN)
    );
    let mean = estimate(1.2, 0.8, 1.9, "V");
    assert_eq!(
        refused(mean.multiplied(&quantity(1e308, "A"))),
        words(
            "a statistic times 1e+308 A",
            1.2 * 1e308,
            "V*A",
            0.8 * 1e308,
            f64::INFINITY
        )
    );
}

/// A bound that isn't a number, as a bound of +inf scaled by 0 gives, or a
/// shift of one, is refused, where Python's `min` and `max` would keep the
/// other bound alone and pass a limit; and so is a factor whose logarithm
/// isn't one, raised.
#[test]
fn a_bound_that_isnt_a_number_is_refused() {
    let wide = estimate(1.0, 0.8, f64::INFINITY, "V");
    assert!(words(refused(wide.scaled(0.0))).contains("isn't finite"));
    let shifted = estimate(1.0, f64::NAN, 1.3, "V").plus(&quantity(1.0, "V"));
    assert!(words(refused(shifted)).contains("isn't finite"));
    let mut factor = geometric(1.01, 1.008, 1.013, "1", true);
    factor.0.log_estimate = 0.01;
    factor.0.log_lower = 0.008;
    factor.0.log_upper = f64::NAN;
    assert!(words(refused(factor.raised(3.0))).starts_with("a geometric sigma to the power 3 is"));
}

fn geometric(estimate: f64, lower: f64, upper: f64, unit: &str, spread: bool) -> Estimate {
    let mut geometric = self::estimate(estimate, lower, upper, unit);
    geometric.0.geometric = true;
    geometric.0.spread = spread;
    geometric
}

fn words(refusal: Refusal) -> String {
    refusal.to_string()
}

/// A geometric sigma takes a power by a positive number, its bounds raised
/// alike: a factor in `1` to the power, one in dB times it, three sigma
/// `** 3`.
#[test]
fn a_geometric_sigma_is_raised_to_a_positive_power() {
    let factor = geometric(1.01, 1.008, 1.013, "1", true);
    let three = factor.raised(3.0).unwrap();
    assert_eq!(
        figures(&three),
        (1.008f64.powf(3.0), 1.01f64.powf(3.0), 1.013f64.powf(3.0))
    );
    assert!(three.0.geometric && three.0.spread);
    assert_eq!(three.0.unit, "1");
    let decibels = geometric(0.1, 0.08, 0.13, "dB", true);
    assert_eq!(
        figures(&decibels.raised(3.0).unwrap()),
        (0.08 * 3.0, 0.1 * 3.0, 0.13 * 3.0)
    );
    for power in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let why = words(refused(factor.raised(power)));
        assert!(
            why.starts_with("a geometric sigma's power is by a positive finite number")
                && why.ends_with(bounds::GEOMETRIC_TAKES),
            "{why}"
        );
    }
    // Neither a geometric mean nor an arithmetic statistic takes a power.
    let mean = geometric(2.0, 1.8, 2.2, "V", false);
    assert!(words(refused(mean.raised(2.0))).starts_with("geometric_mean(...) takes no power"));
    assert!(words(refused(spread(1.0, 0.8, 1.3, "V").raised(2.0))).contains("takes no power"));
}

/// Every other operation of a geometric statistic is refused, with its
/// list: `3 * geometric_sigma(x)` naming its power, and of a geometric mean
/// any arithmetic, `abs` and `to()`.
#[test]
fn a_geometric_statistic_takes_nothing_else() {
    let factor = geometric(1.01, 1.008, 1.013, "1", true);
    let mean = geometric(-10.0, -10.2, -9.8, "dBm", false);
    let scaled = words(refused(factor.scaled(3.0)));
    assert!(
        scaled.starts_with("a geometric sigma is a factor, and n sigma of it is its power by n")
            && scaled.contains("geometric_sigma(x) ** 3 for three sigma"),
        "{scaled}"
    );
    for (refusal, lead) in [
        (
            refused(factor.divided(&quantity(2.0, "dB"))),
            "a geometric sigma takes no product",
        ),
        (
            refused(factor.plus(&quantity(1.0, "1"))),
            "a geometric sigma takes no sum",
        ),
        (
            refused(factor.plus_number(1.0)),
            "a geometric sigma takes no sum",
        ),
        (refused(factor.negated()), "a geometric sigma isn't negated"),
        (
            refused(factor.absolute()),
            "a geometric sigma takes no absolute value",
        ),
        (
            refused(mean.scaled(2.0)),
            "geometric_mean(...) takes no product",
        ),
        (
            refused(mean.minus(&quantity(1.0, "dB"))),
            "geometric_mean(...) takes no sum",
        ),
        (
            refused(mean.absolute()),
            "geometric_mean(...) takes no absolute value",
        ),
        (
            refused(mean.converted("W")),
            "geometric_mean(...) takes no to(...)",
        ),
        (
            refused(factor.multiplied(&quantity(2.0, "1"))),
            "a geometric sigma takes no product",
        ),
        (
            refused(mean.divided(&quantity(2.0, "V"))),
            "geometric_mean(...) takes no product",
        ),
        (refused(factor.over(2.0)), "a geometric sigma is a factor"),
    ] {
        let why = words(refusal);
        assert!(
            why.starts_with(lead) && why.ends_with(bounds::GEOMETRIC_TAKES),
            "{why}"
        );
    }
}

/// A number's subtraction is its own step, its negation the figures': the
/// same statistic as plus its negative, to the bit, and refused alike.
#[test]
fn a_numbers_subtraction_is_plus_its_negative() {
    let ratio = spread(1.02, 1.01, 1.03, "%");
    assert_eq!(ratio.minus_number(1.0), ratio.plus_number(-1.0));
    assert_eq!(
        refused(estimate(1.0, 0.8, 1.3, "V").minus_number(1.0)),
        refused(estimate(1.0, 0.8, 1.3, "V").plus_number(-1.0))
    );
}

/// A quantity whose message lacks its value, as one built by hand may, is
/// refused for that before what its kind or the statistic's means, as the
/// core reads an operand's value before it takes the step: of an absolute
/// temperature, whose product with any quantity is refused, the missing
/// value is said first.
#[test]
fn a_quantity_without_its_value_is_refused_first() {
    let unvalued = Quantity {
        unit: Some("V".to_string()),
        ..Default::default()
    };
    let warm = estimate(25.0, 24.0, 26.0, "degC");
    assert_eq!(
        refused(warm.multiplied(&unvalued)),
        Refusal::Quantity("a quantity without its value".to_string())
    );
    assert!(warm.multiplied(&quantity(2.0, "V")).is_err());
}

/// A statistic carries where its figures stand on its samples' axis through
/// each step, as the one definition says, of a mean's absolute value either
/// side of 0 and a spread over a number a distance still; and one that
/// records none, as spec.py's make, records none after any step, so that
/// no record of an axis is made up.
#[test]
fn a_statistic_carries_its_place_on_its_samples_axis() {
    let mut mean = estimate(1.0, 0.5, 1.5, "V");
    mean.0.axis = recorded_axis(Axis::Point);
    assert_eq!(mean.absolute().expect("abs").axis(), Axis::Mirrored);
    assert_eq!(mean.scaled(2.0).expect("scaled").axis(), Axis::Off);
    assert_eq!(mean.converted("mV").expect("in mV").axis(), Axis::Point);
    let mut sigma = spread(1.0, 0.8, 1.3, "V");
    sigma.0.axis = recorded_axis(Axis::Distance);
    let halved = sigma.over(2.0).expect("halved");
    assert_eq!(halved.0.axis, recorded_axis(Axis::Distance));
    assert_eq!(
        sigma
            .multiplied(&quantity(2.0, "A/V"))
            .expect("a product")
            .axis(),
        Axis::Off
    );
    let unrecorded = estimate(1.0, 0.5, 1.5, "V");
    for found in [
        unrecorded.absolute().expect("abs"),
        unrecorded.scaled(2.0).expect("scaled"),
        unrecorded.converted("V").expect("in V"),
    ] {
        assert_eq!(
            found.0.axis.as_known(),
            Some(SampleAxis::SAMPLE_AXIS_UNSPECIFIED)
        );
    }
}

/// A statistic's ratio is said of it, never part of it: two estimates that
/// differ in it alone are equal, as two values are, and differ in any
/// figure.
#[test]
fn an_estimates_ratio_takes_no_part_in_its_equality() {
    use quantity::evaluator::{Decibels, Ratio};
    let unsaid = estimate(1.0, 0.5, 1.5, "dB");
    let mut said = unsaid.clone();
    said.0.decibels = recorded_ratio(Ratio::Of(Decibels::Power));
    assert_eq!(said.ratio(), Ratio::Of(Decibels::Power));
    assert_eq!(unsaid, said);
    let mut conflict = unsaid.clone();
    conflict.0.decibels = recorded_ratio(Ratio::Conflict);
    assert_eq!(unsaid, conflict);
    assert_ne!(unsaid, estimate(1.0, 0.5, 1.6, "dB"));
}
