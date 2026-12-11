// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An estimate's arithmetic by kind, in spec.py's words, its bounds kept in
//! order as Python's `min` and `max` kept them.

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
    assert_eq!(estimate(1.0, 0.8, 1.3, "").kind(), Ok(""));
    assert!(matches!(
        estimate(1.0, 0.8, 1.3, "furlong").kind(),
        Err(Refusal::Quantity(_))
    ));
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
    // Python's min and max of a NaN keep the first.
    let nan = volts.scaled(f64::NAN).unwrap();
    assert!(nan.0.lower.is_nan() && nan.0.upper.is_nan());
    // Of 0 and -0, the first of each.
    let zero = estimate(0.0, 0.0, 0.0, "V").scaled(-0.0).unwrap();
    assert_eq!(zero.0.lower.to_bits(), (-0.0f64).to_bits());
    assert_eq!(zero.0.upper.to_bits(), (-0.0f64).to_bits());
}

#[test]
fn a_spread_scaled_by_a_negative_number_is_negated() {
    let spread = spread(1.0, 0.8, 1.3, "V");
    let negated = spread.scaled(-2.0).unwrap();
    assert!(negated.0.spread && negated.0.negated);
    assert!(!negated.scaled(-0.5).unwrap().0.negated);
    assert!(negated.scaled(2.0).unwrap().0.negated);
    assert!(!negated.absolute().unwrap().0.negated);
    // Of a mean, a scale says nothing.
    assert!(!estimate(1.0, 0.8, 1.3, "V").scaled(-2.0).unwrap().0.negated);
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
            estimate(40.0, 38.0, 42.0, unit).plus(&quantity(3.0, "dB")),
            estimate(40.0, 38.0, 42.0, unit).minus(&quantity(30.0, unit)),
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

#[test]
fn a_division_by_a_quantity_is_an_estimate_of_a_number() {
    // Of one dimension, their ratio.
    let ratio = spread(1.0, 0.8, 1.3, "mV")
        .divided(&quantity(2.0, "V"))
        .unwrap();
    assert_eq!(ratio.0.unit, "");
    assert!(ratio.0.spread && !ratio.0.difference);
    assert_eq!(
        figures(&ratio),
        (0.8 * (1.0 / 2000.0), 1.0 / 2000.0, 1.3 * (1.0 / 2000.0))
    );
    // Of another, in the estimate's unit over the quantity's.
    let per = estimate(1.0, 0.8, 1.3, "V")
        .divided(&quantity(2e-3, "mA"))
        .unwrap();
    assert_eq!(per.0.estimate, 1.0 / 2e-3);
    // A negative divisor negates a spread.
    assert!(
        spread(1.0, 0.8, 1.3, "V")
            .divided(&quantity(-1.0, "V"))
            .unwrap()
            .0
            .negated
    );
}

/// Like units cancel, and a statistic still tells a bare number from a
/// quantity in `1`: a spread of ratios over a number keeps its unit, as the
/// voltage divider's over its target does, and over a quantity of no
/// dimension, `1` or `A/A` alike, is an estimate of a number, as the current
/// mirror's over its target is, of the same figures.
#[test]
fn a_bare_number_and_a_quantity_in_one_divide_a_statistic_apart() {
    let spread = spread(0.02, 0.018, 0.025, "1");
    let over_number = spread.scaled(1.0 / 2.0).unwrap();
    assert_eq!(over_number.0.unit, "1");
    assert!(over_number.0.spread && over_number.0.difference);
    for unit in ["1", "A/A", "V/V"] {
        let over_quantity = spread.divided(&quantity(2.0, unit)).unwrap();
        assert_eq!(over_quantity.0.unit, "", "{unit}");
        assert!(
            over_quantity.0.spread && !over_quantity.0.difference,
            "{unit}"
        );
        assert_eq!(figures(&over_quantity), figures(&over_number), "{unit}");
    }
    // Over a ratio of another scale, by its value converted.
    let over_milli = spread.divided(&quantity(2000.0, "mA/A")).unwrap();
    assert_eq!(figures(&over_milli), figures(&over_number));
}

#[test]
fn a_division_that_means_nothing_is_refused() {
    assert_eq!(
        refused(estimate(1.0, 0.8, 1.3, "").divided(&quantity(2.0, "V"))),
        Refusal::Type(
            "an estimate of a number divides by a number: one whose unit isn't known can't be \
             converted to a quantity's unit, so state its unit first, .stated(...), then divide \
             by a quantity in V"
                .to_string()
        )
    );
    for (unit, by) in [("V", "dBm"), ("V/V", "dB"), ("degC", "K")] {
        assert_eq!(
            refused(estimate(1.0, 0.8, 1.3, unit).divided(&quantity(2.0, by))),
            Refusal::Value(format!(
                "an estimate in {unit} has no ratio to a quantity in {by}: only a linear value \
                 divides by a linear one"
            ))
        );
    }
    assert_eq!(
        refused(estimate(1.0, 0.8, 1.3, "V").divided(&quantity(0.0, "mV"))),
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

#[test]
fn a_unit_is_stated_of_an_estimate_of_a_number() {
    let number = estimate(1.0, 0.8, 1.3, "");
    let stated = number.stated("1").unwrap();
    assert_eq!((stated.0.unit.as_str(), stated.0.difference), ("1", false));
    // A spread so stated is a difference, in the unit of its differences.
    let spread = spread(1.0, 0.8, 1.3, "V")
        .divided(&quantity(1.0, "V"))
        .unwrap();
    let volts = spread.stated("V").unwrap();
    assert!(volts.0.difference);
    // An estimate of a number is linear, which no unit in dB, of a level or
    // with a logarithmic part states.
    for (unit, instead) in [
        (
            "dB",
            "state it in a linear unit, as \"1\" or \"%\"".to_string(),
        ),
        (
            "dB/K",
            "state it in a linear unit, as \"1\" or \"%\"".to_string(),
        ),
        (
            "dBm",
            "state it in its linear unit, to(..., \"W\"), which a limit in dBm holds".to_string(),
        ),
    ] {
        assert_eq!(
            refused(spread.stated(unit)),
            Refusal::Value(format!(
                "an estimate of a number is linear, and {unit}, which composes by ratio or takes \
                 no arithmetic, states none: {instead}"
            ))
        );
    }
    assert_eq!(
        refused(spread.stated("degC")),
        Refusal::Value("a spread is a difference, whose unit is K, not degC: state it in K".into())
    );
    assert_eq!(
        refused(estimate(1.0, 0.8, 1.3, "V").stated("it's")),
        Refusal::Value(
            "an estimate in V has its unit, which 'it\\'s' would replace: a unit is stated of an \
             estimate of a number"
                .to_string()
        )
    );
    assert!(matches!(
        number.stated("furlong"),
        Err(Refusal::Quantity(_))
    ));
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
    assert_eq!(
        refused(estimate(1.0, 0.8, 1.3, "").plus(&quantity(1.0, "V"))),
        Refusal::Type(
            "an estimate of a number shifts by a number, not by a quantity: the spec states its \
             unit first (`stated`)"
                .to_string()
        )
    );
}

#[test]
fn a_number_shifts_an_estimate_of_a_number_alone() {
    let number = spread(1.0, 0.8, 1.3, "").plus_number(1.0).unwrap();
    assert_eq!(figures(&number), (0.8 + 1.0, 1.0 + 1.0, 1.3 + 1.0));
    assert!(!number.0.spread);
    assert_eq!(
        refused(estimate(1.0, 0.8, 1.3, "V").plus_number(1.0)),
        Refusal::Type("an estimate in V shifts by a quantity, not by a number".to_string())
    );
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
    // A NaN bound, as a sample that isn't a number gives, stays one, both
    // of them: a lower bound of 0 would pass `at_least` of 0.
    let nan = estimate(f64::NAN, f64::NAN, f64::NAN, "V")
        .absolute()
        .unwrap();
    assert!(nan.0.upper.is_nan() && nan.0.lower.is_nan());
    let one = estimate(1.0, 0.5, f64::NAN, "V").absolute().unwrap();
    assert!(one.0.lower.is_nan() && one.0.upper.is_nan());
}

#[test]
fn a_bound_that_isnt_a_number_makes_both_none() {
    // Python's min and max of a NaN and a number keep the first, so that a
    // bound of +inf scaled by 0, NaN, would leave both bounds 0 and pass any
    // upper limit: both are none instead.
    let wide = estimate(1.0, 0.8, f64::INFINITY, "V");
    let zero = wide.scaled(0.0).unwrap();
    assert!(zero.0.lower.is_nan() && zero.0.upper.is_nan(), "{zero:?}");
    let shifted = estimate(1.0, f64::NAN, 1.3, "V")
        .plus(&quantity(1.0, "V"))
        .unwrap();
    assert!(shifted.0.lower.is_nan() && shifted.0.upper.is_nan());
    // A factor whose logarithm isn't a number raises to bounds of none.
    let mut factor = geometric(1.01, 1.008, 1.013, "1", true);
    factor.0.log_estimate = 0.01;
    factor.0.log_lower = 0.008;
    factor.0.log_upper = f64::NAN;
    let raised = factor.raised(3.0).unwrap();
    assert!(
        raised.0.lower.is_nan() && raised.0.upper.is_nan(),
        "{raised:?}"
    );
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
            refused(mean.stated("W")),
            "geometric_mean(...) takes no to(...)",
        ),
    ] {
        let why = words(refusal);
        assert!(
            why.starts_with(lead) && why.ends_with(bounds::GEOMETRIC_TAKES),
            "{why}"
        );
    }
}
