// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Recording a measurement as spec.py did: an expectation's checks when it
//! is stated, its limit made of quantities, and the measurement that it
//! records, with each refusal's words, which reports record as a test's
//! error. spec_test.py checked the same through `expect`.

use super::*;
use bounds::arithmetic::Operand;
use quantity::evaluator::Ratio;

fn q(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn statistic(estimate: f64, lower: f64, upper: f64, unit: &str) -> Statistic {
    Statistic {
        estimate,
        lower,
        upper,
        samples: 20,
        confidence: 0.95,
        unit: unit.to_string(),
        ..Default::default()
    }
}

fn spread(estimate: f64, lower: f64, upper: f64, unit: &str) -> Statistic {
    Statistic {
        spread: true,
        difference: true,
        ..statistic(estimate, lower, upper, unit)
    }
}

fn holding(holds: Holds) -> EnumValue<Holds> {
    EnumValue::from(holds)
}

fn none() -> EnumValue<Holds> {
    holding(Holds::HOLDS_UNSPECIFIED)
}

fn stated(label: &str, given: Given, holds: EnumValue<Holds>) -> Result<Expectation, Refusal> {
    Expectation::new(label, false, vec![(String::new(), given)], holds)
}

fn of(label: &str, value: f64, unit: &str) -> Expectation {
    stated(label, Given::Quantity(q(value, unit)), none()).unwrap_or_else(|e| panic!("{e}"))
}

fn of_statistic(label: &str, value: Statistic) -> Expectation {
    stated(label, Given::Statistic(value), none()).unwrap_or_else(|e| panic!("{e}"))
}

fn recorded(made: Result<Made, Refusal>) -> Measurement {
    let made = made.unwrap_or_else(|e| panic!("{e}"));
    made.record().unwrap_or_else(|e| panic!("{e}"))
}

/// The words of a refusal that Python raises as its `QuantityError`.
fn of_quantity<T: fmt::Debug>(refused: Result<T, Refusal>) -> String {
    match refused.unwrap_err() {
        Refusal::Quantity(words) => words,
        refusal => panic!("{refusal:?} isn't of a quantity"),
    }
}

/// The words of a refusal that Python raises as a `ValueError`.
fn of_value<T: fmt::Debug>(refused: Result<T, Refusal>) -> String {
    match refused.unwrap_err() {
        Refusal::Value(error) => error.to_string(),
        refusal => panic!("{refusal:?} isn't a ValueError"),
    }
}

fn range_of(limit: &Limit) -> (f64, f64) {
    match &limit.kind {
        Some(Kind::Between(range)) => (range.low, range.high),
        kind => panic!("{kind:?} isn't a range"),
    }
}

#[test]
fn a_quantity_is_checked_whole_when_it_is_stated() {
    let unitless = Quantity {
        value: Some(1.0),
        ..Default::default()
    };
    assert_eq!(
        of_quantity(stated("offset", Given::Quantity(unitless), none())),
        "offset: a quantity without its unit"
    );
    // Of several values, the key of the one meant.
    let values = vec![
        ("0".to_string(), Given::Quantity(q(1.0, "V"))),
        ("3".to_string(), Given::Quantity(Quantity::default())),
    ];
    assert_eq!(
        of_quantity(Expectation::new("dnl", true, values, none())),
        "dnl[3]: a quantity without its value"
    );
    // A bound of its limit is checked whole too.
    let valueless = Quantity {
        unit: Some("V".to_string()),
        ..Default::default()
    };
    assert_eq!(
        of_quantity(of("offset", 1.0, "V").at_most(&valueless)),
        "offset: its limit is a quantity without its value"
    );
}

#[test]
fn a_value_is_converted_into_its_limits_unit_and_recorded_there() {
    // A power in mW held to a limit in dBm, as a level meets a linear value
    // of its dimension in a comparison.
    let power = recorded(of("output_power", 100.0, "mW").at_least(&q(10.0, "dBm")));
    assert_eq!(
        (power.label.as_str(), power.unit.as_str()),
        ("output_power", "dBm")
    );
    let value = quantity::convert(100.0, "mW", "dBm").unwrap();
    assert_eq!((power.value, power.margin), (value, value - 10.0));
    assert_eq!(power.limit.as_option(), Some(&limits::at_least(10.0)));
    assert!(power.passed && power.quantity);
    // 0 dBm is no zero of a power, so it records no relative margin, and
    // says so.
    assert!(power.no_relative_margin);
    assert_eq!(power.relative_margin.to_bits(), 0);
    assert!(power.test.is_empty() && power.condition.is_unset());
    assert!(power.sampled.is_unset() && power.every.is_unset());
    let offset = recorded(of("offset", 0.5, "mV").at_most(&q(1.0, "V")));
    let value = quantity::convert(0.5, "mV", "V").unwrap();
    assert_eq!((offset.value, offset.unit.as_str()), (value, "V"));
    assert_eq!(offset.relative_margin, (1.0 - value) / 1.0);
    assert!(!offset.no_relative_margin);
    // Like units cancel: a ratio of currents held to a limit in V/V, a
    // number to it, and a ratio of milliamperes, each in the limit's unit,
    // its figure unconverted but by its scale.
    for (value, unit, recorded_as) in [(2.0, "A/A", 2.0), (2.0, "1", 2.0), (2000.0, "mA/A", 2.0)] {
        let ratio = recorded(of("ratio", value, unit).at_least(&q(1.5, "V/V")));
        assert_eq!(
            (ratio.value, ratio.unit.as_str(), ratio.passed),
            (recorded_as, "V/V", true),
            "{unit}"
        );
    }
}

#[test]
fn a_value_that_doesnt_convert_is_refused() {
    assert_eq!(
        of_quantity(of("offset", 1.0, "A").at_most(&q(1.0, "V"))),
        "offset: a value in A is held to a limit in V, of another dimension"
    );
    assert_eq!(
        of_quantity(of("output_power", -1.0, "mW").at_least(&q(10.0, "dBm"))),
        "output_power: -1 mW has no level in dBm: a level is of a magnitude"
    );
    // A gain in V/V and a limit in dB share no comparison, and a value in
    // dB and a bare number, or a ratio, none, each refusal saying what
    // converts them.
    assert_eq!(
        of_quantity(of("dc_gain", 100.0, "V/V").at_least(&q(30.0, "dB"))),
        "dc_gain: a value in V/V is held to a limit in dB, of another dimension: a value in dB \
         and a linear value aren't compared: amplitude_db(x) or power_db(x) states a ratio in \
         dB, and amplitude_ratio(g) or power_ratio(g) a value in dB as a ratio, of amplitudes \
         or of powers"
    );
    for unit in ["1", "V/V"] {
        assert_eq!(
            of_quantity(of("dc_gain", 40.0, "dB").at_least(&q(30.0, unit))),
            format!(
                "dc_gain: a value in dB is held to a limit in {unit}, of another dimension: a \
                 number, or any value of no dimension, is linear, which a value in dB isn't \
                 compared with: state the limit in dB, as q(\"60 dB\"), or convert a ratio, as \
                 amplitude_db(x) or power_db(x) states one in dB, of amplitudes or of powers"
            )
        );
    }
}

#[test]
fn a_ranges_upper_bound_converts_into_its_lower_bounds_unit() {
    // The range is made and recorded in its lower bound's unit.
    let swing = recorded(of("swing", 0.5, "V").between(&q(100.0, "mV"), &q(1.0, "V")));
    assert_eq!(swing.unit, "mV");
    assert_eq!(range_of(swing.limit.as_option().unwrap()), (100.0, 1000.0));
    assert_eq!(swing.value, 500.0);
    let level = recorded(of("level", 1.0, "mW").between(&q(-10.0, "dBm"), &q(-20.0, "dBW")));
    assert_eq!(level.unit, "dBm");
    assert_eq!(range_of(level.limit.as_option().unwrap()), (-10.0, 10.0));
    // Units of two kinds, or that no unit relates, are refused.
    for (low, high) in [
        (q(1.0, "V/V"), q(60.0, "dB")),
        (q(1.0, "mW"), q(10.0, "dBm")),
        (q(1.0, "dB/Hz"), q(2.0, "dB/kHz")),
    ] {
        let (low_unit, high_unit) = (low.unit.clone().unwrap(), high.unit.clone().unwrap());
        assert_eq!(
            of_value(of("x", 1.0, &low_unit).between(&low, &high)),
            format!(
                "x: a range's bounds are in units of one kind that convert into each other, not in \
                 {low_unit} and {high_unit}"
            )
        );
    }
    assert_eq!(
        of_value(of("swing", 0.5, "V").between(&q(0.5, "V"), &q(0.4, "V"))),
        "empty range [0.5, 0.4]"
    );
    assert_eq!(
        of_value(of("swing", 0.5, "V").between(&q(500.0, "mV"), &q(0.4, "V"))),
        "empty range [500.0, 400.0]"
    );
}

#[test]
fn an_absolute_tolerance_converts_into_its_targets_differences() {
    let level =
        recorded(of("level", 0.903, "V").within(&q(0.9, "V"), Band::Absolute, &q(5.0, "mV")));
    assert_eq!(level.unit, "V");
    assert_eq!(
        range_of(level.limit.as_option().unwrap()),
        (0.9 - 0.005, 0.9 + 0.005)
    );
    let temperature = recorded(of("temperature", 28.0, "degC").within(
        &q(25.0, "degC"),
        Band::Absolute,
        &q(5000.0, "mK"),
    ));
    assert_eq!(
        range_of(temperature.limit.as_option().unwrap()),
        (20.0, 30.0)
    );
    assert_eq!(
        (temperature.unit.as_str(), temperature.margin),
        ("degC", 2.0)
    );
    assert!(temperature.no_relative_margin);
    for (target, tolerance, words) in [
        (
            q(27.0, "degC"),
            q(5.0, "degC"),
            "x: an absolute tolerance about a target in degC is in a unit of its differences, as \
             K, not in degC",
        ),
        (
            q(1.0, "V/V"),
            q(0.05, "dB"),
            "x: a tolerance in dB bounds a ratio, a factor about a target in dB or a level, not an \
             absolute band about a target in V/V: hold the value and its target in dB, not the \
             tolerance in V/V",
        ),
        (
            q(1.0, "V"),
            q(1.0, "A"),
            "x: an absolute tolerance about a target in V is in a unit of its differences, as V, \
             not in A",
        ),
    ] {
        let unit = target.unit.as_deref().unwrap();
        assert_eq!(
            of_value(of("x", 1.0, unit).within(&target, Band::Absolute, &tolerance)),
            words
        );
    }
}

#[test]
fn a_relative_band_is_a_fraction_of_a_linear_targets_magnitude() {
    let level = recorded(of("level", 1.04, "V").within(&q(1.0, "V"), Band::Relative, &q(5.0, "%")));
    assert_eq!(range_of(level.limit.as_option().unwrap()), (0.95, 1.05));
    let negative =
        recorded(of("current", -1.0, "mA").within(&q(-1.0, "mA"), Band::Relative, &q(0.1, "1")));
    assert_eq!(range_of(negative.limit.as_option().unwrap()), (-1.1, -0.9));
    assert_eq!(
        of_value(of("x", 1.0, "V").within(&q(1.0, "V"), Band::Relative, &q(1.0, "mV"))),
        "x: a relative tolerance is a fraction of its target's magnitude, a number, not a value in \
         mV"
    );
}

#[test]
fn a_factor_band_is_by_ratio_and_in_db_about_a_target_in_db() {
    let gain =
        recorded(of("gain", 95.0, "V/V").within(&q(100.0, "V/V"), Band::Factor, &q(1.1, "1")));
    assert_eq!(
        range_of(gain.limit.as_option().unwrap()),
        (100.0 / 1.1, 100.0 * 1.1)
    );
    // A gain in dB about a target in dB, and a factor in dB is the band
    // that "within 0.05 dB" means; a gain in V/V about one in dB shares no
    // comparison with it.
    let passband = recorded(of("passband_gain", 0.0, "dB").within(
        &q(0.0, "dB"),
        Band::Factor,
        &q(0.05, "dB"),
    ));
    assert_eq!(passband.unit, "dB");
    assert_eq!(range_of(passband.limit.as_option().unwrap()), (-0.05, 0.05));
    assert_eq!(passband.value, 0.0);
    assert!(
        of_quantity(of("passband_gain", 1.0, "V/V").within(
            &q(0.0, "dB"),
            Band::Factor,
            &q(0.05, "dB"),
        ))
        .contains("of another dimension")
    );
    // About a level, the value converted into it.
    let power =
        recorded(of("power", 1.0, "mW").within(&q(0.0, "dBm"), Band::Factor, &q(1.0, "dB")));
    assert_eq!((power.unit.as_str(), power.value), ("dBm", 0.0));
    assert_eq!(range_of(power.limit.as_option().unwrap()), (-1.0, 1.0));
    // A level about a linear target converts into its unit, and takes any
    // band.
    let level =
        recorded(of("level", 0.0, "dBm").within(&q(1.0, "mW"), Band::Relative, &q(0.1, "1")));
    assert_eq!((level.unit.as_str(), level.value), ("mW", 1.0));
}

#[test]
fn a_targets_kind_decides_its_bands() {
    for (target, band, tolerance, words) in [
        (
            q(0.0, "dB"),
            Band::Absolute,
            q(0.05, "dB"),
            "x: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 \
             dB\"), not absolute",
        ),
        (
            q(0.0, "dBm"),
            Band::Relative,
            q(0.1, "1"),
            "x: a band about a target in dBm is a factor, with a tolerance in dB, factor = \
             q(\"0.05 dB\"), not relative",
        ),
        (
            q(25.0, "degC"),
            Band::Relative,
            q(0.1, "1"),
            "x: a band about a target in degC is absolute, with a tolerance in K, absolute = q(\"1 \
             K\"), not relative, as a ratio of temperatures in degC depends on where their zero is",
        ),
        (
            q(25.0, "degC"),
            Band::Factor,
            q(1.1, "1"),
            "x: a band about a target in degC is absolute, with a tolerance in K, absolute = q(\"1 \
             K\"), not factor, as a ratio of temperatures in degC depends on where their zero is",
        ),
        (
            q(0.0, "dB"),
            Band::Factor,
            q(1.1, "1"),
            "x: a factor about a target in dB is in dB, factor = q(\"0.05 dB\"), not in 1",
        ),
        (
            q(1.0, "V/V"),
            Band::Factor,
            q(0.05, "dB"),
            "x: a factor about a target in V/V is a number of at least 1, factor = 1.1, not a value \
             in dB",
        ),
    ] {
        let unit = target.unit.as_deref().unwrap();
        assert_eq!(
            of_value(of("x", 0.0, unit).within(&target, band, &tolerance)),
            words
        );
    }
    // A target of a compound logarithmic unit takes no band, nor a value.
    assert_eq!(
        of_value(of("noise", 1e-18, "W/Hz").within(
            &q(-150.0, "dBm/Hz"),
            Band::Factor,
            &q(1.0, "dB")
        )),
        "noise: a target in dBm/Hz takes no within, as a unit with a logarithmic part over another \
         names no tolerance: state the ends of its range, between(value, low, high)"
    );
    assert_eq!(
        of_value(of("noise", -150.0, "dB/Hz").within(
            &q(-150.0, "dB/Hz"),
            Band::Factor,
            &q(1.0, "dB")
        )),
        "noise: a value in dB/Hz takes no within, as a unit with a logarithmic part over another \
         names no tolerance: state the ends of its range, between(value, low, high)"
    );
}

#[test]
fn a_bands_domain_is_held_before_it_is_formed() {
    for (target, band, tolerance, words) in [
        // About 0 V, a fraction of -10 % would give the band that 10 %
        // does.
        (
            q(0.0, "V"),
            Band::Relative,
            q(-10.0, "%"),
            "x: a relative tolerance is finite and not negative, not -10.0 %",
        ),
        (
            q(0.0, "V"),
            Band::Absolute,
            q(-10.0, "mV"),
            "x: an absolute tolerance is finite and not negative, not -10.0 mV",
        ),
        (
            q(1.0, "V"),
            Band::Absolute,
            q(f64::NAN, "V"),
            "x: an absolute tolerance is finite and not negative, not nan V",
        ),
        (
            q(1.0, "V/V"),
            Band::Factor,
            q(0.9, "1"),
            "x: a factor is finite and at least 1, not 0.9",
        ),
        (
            q(1.0, "V/V"),
            Band::Factor,
            q(f64::INFINITY, "1"),
            "x: a factor is finite and at least 1, not inf",
        ),
        (
            q(0.0, "V/V"),
            Band::Factor,
            q(1.1, "1"),
            "x: a factor's target is finite and positive, not 0.0 V/V",
        ),
        (
            q(-2.0, "V/V"),
            Band::Factor,
            q(1.1, "1"),
            "x: a factor's target is finite and positive, not -2.0 V/V",
        ),
        (
            q(0.0, "dB"),
            Band::Factor,
            q(-0.05, "dB"),
            "x: a factor in dB is finite and at least 0 dB, not -0.05 dB",
        ),
        // A gain of none is -inf dB, about which both edges would be -inf,
        // and a response of no gain would pass.
        (
            q(f64::NEG_INFINITY, "dB"),
            Band::Factor,
            q(1.0, "dB"),
            "x: a factor's target is finite, not -inf dB",
        ),
        (
            q(f64::MAX, "V"),
            Band::Absolute,
            q(f64::MAX, "V"),
            "a band from 0.0 to inf has an infinite edge",
        ),
    ] {
        let unit = target.unit.as_deref().unwrap();
        assert_eq!(
            of_value(of("x", 1.0, unit).within(&target, band, &tolerance)),
            words
        );
    }
    // A factor of exactly 1 and a tolerance of 0 are bands of one value.
    let exact = recorded(of("x", 2.0, "V/V").within(&q(2.0, "V/V"), Band::Factor, &q(1.0, "1")));
    assert!(exact.passed);
    let exact = recorded(of("x", 2.0, "V").within(&q(2.0, "V"), Band::Absolute, &q(-0.0, "V")));
    assert!(exact.passed);
}

#[test]
fn a_statistic_is_checked_by_its_bound_in_the_limits_unit() {
    // The mean of 1 and 100 mW, at most 363 mW at 95 %, so at most 30 dBm,
    // though its lower bound, -262 mW, has no level: a statistic in W held
    // to a limit in dBm, as a level meets a linear value of its dimension in
    // a comparison.
    let mean = of_statistic("power_mean", statistic(50.5, -262.0, 363.0, "mW"));
    let measured = recorded(mean.at_most(&q(30.0, "dBm")));
    assert_eq!(
        measured.value,
        quantity::convert(363.0, "mW", "dBm").unwrap()
    );
    let sampled = measured.sampled.as_option().unwrap();
    let estimate = quantity::convert(50.5, "mW", "dBm").unwrap();
    assert_eq!(
        (sampled.estimate, sampled.samples, sampled.confidence),
        (estimate, 20, 0.95)
    );
    // Its lower bound, below zero, is judged in W, where it fails a lower
    // limit of 0 dBm and the range from it, shown at -inf dBm, under every
    // level, rather than having no level
    // (`a_level_limits_spelling_changes_no_judgement_of_a_statistic`).
    for made in [
        mean.at_least(&q(0.0, "dBm")),
        mean.between(&q(0.0, "dBm"), &q(30.0, "dBm")),
    ] {
        let found = recorded(made);
        assert!(!found.passed, "{found:?}");
        assert_eq!(found.value, f64::NEG_INFINITY);
    }
    // A statistic of gains in V/V and a limit in dB share no comparison, as
    // dB converts to no linear unit.
    let gain_mean = of_statistic("gain_mean", statistic(50.5, 40.0, 60.0, "V/V"));
    assert_eq!(
        of_quantity(gain_mean.at_least(&q(30.0, "dB"))),
        "gain_mean: a value in V/V is held to a limit in dB, of another dimension: a value in dB \
         and a linear value aren't compared: amplitude_db(x) or power_db(x) states a ratio in \
         dB, and amplitude_ratio(g) or power_ratio(g) a value in dB as a ratio, of amplitudes \
         or of powers"
    );
}

#[test]
fn of_several_values_the_one_nearest_failing_is_recorded() {
    let values = [1.0, 3.0, 2.0, 3.0]
        .iter()
        .enumerate()
        .map(|(n, value)| (n.to_string(), Given::Quantity(q(*value, "V"))))
        .collect();
    let every = Expectation::new("swing", true, values, none()).unwrap();
    let measured = recorded(every.at_most(&q(4.0, "V")));
    let which = measured.every.as_option().unwrap();
    assert_eq!((which.key.as_str(), which.count), ("1", 4));
    assert_eq!(
        (measured.value, measured.margin, measured.relative_margin),
        (3.0, 1.0, 0.25)
    );
    let members: Vec<(&str, f64, Option<f64>)> = which
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.value, m.estimate))
        .collect();
    assert_eq!(
        members,
        [
            ("0", 1.0, None),
            ("1", 3.0, None),
            ("2", 2.0, None),
            ("3", 3.0, None),
        ]
    );
    check_every_invariants(&measured);
}

/// Checks every invariant of a measurement's `Every`: member count matches
/// `count`, keys are unique, and the judged member (`Every.key`) holds the
/// exact doubles of `Measurement.value` and (for a statistic) `Sampled.estimate`.
fn check_every_invariants(measurement: &Measurement) {
    let which = measurement.every.as_option().expect("an every measurement");
    assert_eq!(
        usize::try_from(which.count).expect("non-negative count"),
        which.members.len()
    );
    let mut keys = HashSet::new();
    for member in &which.members {
        assert!(
            keys.insert(member.key.as_str()),
            "duplicate key {:?}",
            member.key
        );
    }
    let judged = which
        .members
        .iter()
        .find(|m| m.key == which.key)
        .expect("judged member present");
    assert_eq!(judged.value.to_bits(), measurement.value.to_bits());
    match measurement.sampled.as_option() {
        Some(sampled) => {
            assert_eq!(
                judged.estimate.map(f64::to_bits),
                Some(sampled.estimate.to_bits())
            );
            assert!(which.members.iter().all(|m| m.estimate.is_some()));
        }
        None => {
            assert!(which.members.iter().all(|m| m.estimate.is_none()));
        }
    }
}

#[test]
fn every_keeps_every_members_value_in_the_limits_unit_and_order() {
    // Map keys in their given order, converted from mV into the limit's V.
    let values = vec![
        ("outb".to_string(), Given::Quantity(q(1200.0, "mV"))),
        ("outa".to_string(), Given::Quantity(q(800.0, "mV"))),
        ("outc".to_string(), Given::Quantity(q(1500.0, "mV"))),
    ];
    let every = Expectation::new("headroom", true, values, none()).unwrap();
    let at_least = recorded(every.at_least(&q(0.5, "V")));
    let which = at_least.every.as_option().unwrap();
    assert_eq!((which.key.as_str(), which.count), ("outa", 3));
    let members: Vec<(&str, f64, Option<f64>)> = which
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.value, m.estimate))
        .collect();
    assert_eq!(
        members,
        [
            ("outb", 1.2, None),
            ("outa", 0.8, None),
            ("outc", 1.5, None),
        ]
    );
    check_every_invariants(&at_least);
    // Sliced positions under a range limit keep their keys and order.
    let sliced = vec![
        ("1".to_string(), Given::Quantity(q(0.92, "V"))),
        ("2".to_string(), Given::Quantity(q(1.09, "V"))),
        ("3".to_string(), Given::Quantity(q(1.01, "V"))),
    ];
    let range = Expectation::new("bias", true, sliced, none()).unwrap();
    let within = recorded(range.within(&q(1.0, "V"), Band::Absolute, &q(0.1, "V")));
    let which = within.every.as_option().unwrap();
    assert_eq!((which.key.as_str(), which.count), ("2", 3));
    let keys: Vec<&str> = which.members.iter().map(|m| m.key.as_str()).collect();
    assert_eq!(keys, ["1", "2", "3"]);
    check_every_invariants(&within);
}

#[test]
fn every_statistic_keeps_each_members_bound_and_estimate() {
    // Spread statistics (`k * sigma`), converted from mV into V, including an
    // unspread end code (0.0 estimate and bound, as the CDAC's endpoint INL).
    let values = vec![
        (
            "0".to_string(),
            Given::Statistic(spread(0.0, 0.0, 0.0, "mV")),
        ),
        (
            "1".to_string(),
            Given::Statistic(spread(12.0, 9.5, 14.5, "mV")),
        ),
        (
            "2".to_string(),
            Given::Statistic(spread(18.0, 14.0, 22.0, "mV")),
        ),
        (
            "3".to_string(),
            Given::Statistic(spread(0.0, 0.0, 0.0, "mV")),
        ),
    ];
    let every = Expectation::new("inl_3sigma", true, values, none()).unwrap();
    let measured = recorded(every.at_most(&q(0.025, "V")));
    let which = measured.every.as_option().unwrap();
    assert_eq!((which.key.as_str(), which.count), ("2", 4));
    assert_eq!(measured.value, quantity::convert(22.0, "mV", "V").unwrap());
    let members: Vec<(&str, f64, Option<f64>)> = which
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.value, m.estimate))
        .collect();
    assert_eq!(
        members,
        [
            ("0", 0.0, Some(0.0)),
            (
                "1",
                quantity::convert(14.5, "mV", "V").unwrap(),
                Some(quantity::convert(12.0, "mV", "V").unwrap()),
            ),
            (
                "2",
                quantity::convert(22.0, "mV", "V").unwrap(),
                Some(quantity::convert(18.0, "mV", "V").unwrap()),
            ),
            ("3", 0.0, Some(0.0)),
        ]
    );
    check_every_invariants(&measured);

    // Under a range limit (`between`), each member's value is its own bound
    // towards whichever end applies: member "a" uses its lower bound, "b" its
    // upper bound.
    let ranged = vec![
        (
            "a".to_string(),
            Given::Statistic(statistic(0.95, 0.91, 0.99, "V")),
        ),
        (
            "b".to_string(),
            Given::Statistic(statistic(1.06, 1.02, 1.12, "V")),
        ),
    ];
    let every = Expectation::new("mean_level", true, ranged, none()).unwrap();
    let measured = recorded(every.between(&q(0.9, "V"), &q(1.1, "V")));
    let which = measured.every.as_option().unwrap();
    assert_eq!((which.key.as_str(), which.count), ("b", 2));
    assert!(!measured.passed);
    let members: Vec<(&str, f64, Option<f64>)> = which
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.value, m.estimate))
        .collect();
    assert_eq!(members, [("a", 0.91, Some(0.95)), ("b", 1.12, Some(1.06))]);
    check_every_invariants(&measured);
}

#[test]
fn every_handles_unspread_judged_nan_and_duplicate_keys() {
    // If the judged member does not spread, record() refuses it (no measurement).
    let unspread = vec![
        (
            "0".to_string(),
            Given::Statistic(spread(0.0, 0.0, 0.0, "V")),
        ),
        (
            "1".to_string(),
            Given::Statistic(spread(0.0, 0.0, 0.0, "V")),
        ),
    ];
    let refused = Expectation::new("inl_3sigma", true, unspread, none())
        .unwrap()
        .at_most(&q(0.25, "V"))
        .unwrap()
        .record()
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .starts_with("inl_3sigma[0]: its 20 samples")
    );

    // A NaN member is refused, naming it, as no limit holds a statistic
    // that isn't finite, though its siblings are.
    let with_nan = vec![
        (
            "0".to_string(),
            Given::Statistic(spread(0.05, 0.04, 0.06, "V")),
        ),
        (
            "1".to_string(),
            Given::Statistic(spread(0.1, f64::NAN, f64::NAN, "V")),
        ),
        (
            "2".to_string(),
            Given::Statistic(spread(0.08, 0.07, 0.1, "V")),
        ),
    ];
    assert_eq!(
        of_value(Expectation::new("inl_3sigma", true, with_nan, none())),
        crate::estimates::not_finite("inl_3sigma[1]: its statistic", 0.1, "V", f64::NAN, f64::NAN)
    );

    // Duplicate keys are refused for both expectations and functional checks.
    let duplicate = vec![
        ("a".to_string(), Given::Quantity(q(1.0, "V"))),
        ("a".to_string(), Given::Quantity(q(2.0, "V"))),
    ];
    let err = Expectation::new("dup", true, duplicate, none())
        .unwrap()
        .at_most(&q(3.0, "V"))
        .unwrap()
        .record()
        .unwrap_err();
    assert_eq!(err.to_string(), "dup: duplicate key \"a\" in `worst`");
    let err = Made::functional(
        "dup_ok",
        true,
        vec![("0".to_string(), 1.0), ("0".to_string(), 0.0)],
    )
    .record()
    .unwrap_err();
    assert_eq!(err.to_string(), "dup_ok: duplicate key \"0\" in `worst`");
}

#[test]
fn samples_that_dont_spread_are_refused_where_recorded() {
    let refused = of_statistic("equal", spread(1.5e-3, 1.5e-3, 1.5e-3, "V"))
        .at_most(&q(1e-3, "V"))
        .unwrap()
        .record()
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "equal: its 20 samples don't spread, so they measure no mismatch, and a check of them \
         would pass measuring nothing: the models vary none of the devices that it depends on, \
         or how it is computed fixes it, as a line through two codes does their errors. Give \
         those devices a mismatch, or leave the statistic out (decisions/specs.md, \"A \
         statistic of samples that don't spread is refused\")"
    );
    // A range's ends give the scale too, and of several the key is named.
    let values = vec![(
        "4".to_string(),
        Given::Statistic(spread(0.5e-17, 0.0, 1e-17, "V")),
    )];
    let range = Expectation::new("inl", true, values, none()).unwrap();
    let refused = range
        .within(&q(0.0, "V"), Band::Absolute, &q(0.25, "V"))
        .unwrap()
        .record();
    assert!(
        refused
            .unwrap_err()
            .to_string()
            .starts_with("inl[4]: its 20 samples")
    );
    // A spread of 2e-8 of its limit is measured; a bound that isn't a
    // number is refused, as no limit holds it.
    assert!(
        recorded(of_statistic("small", spread(1e-8, 0.9e-8, 1.2e-8, "V")).at_most(&q(1.0, "V")))
            .passed
    );
    assert!(
        of_value(stated(
            "nan",
            Given::Statistic(spread(1.0, f64::NAN, f64::NAN, "V")),
            none()
        ))
        .ends_with("which isn't finite: no limit holds a statistic that isn't, as one that isn't a number would pass or fail it by accident, and an infinite bound would pass a limit on its side")
    );
    // Powers that don't spread, whose bounds of 0 W are -inf dBm: refused
    // held to a limit in dBm as held to the same limit in W, as the samples
    // spread or don't in their own unit, whatever the limit's.
    for limit in [q(-60.0, "dBm"), q(1.0, "nW")] {
        let refused = of_statistic("spread", spread(0.0, 0.0, 0.0, "W"))
            .at_most(&limit)
            .unwrap()
            .record()
            .unwrap_err();
        assert!(
            refused
                .to_string()
                .starts_with("spread: its 20 samples don't spread"),
            "{limit:?}: {refused}"
        );
    }
    // A statistic made by hand in a level, a difference of dBm, as no
    // statistic is, is refused where it is held, so that it reads as no
    // level of a reference.
    let by_hand = stated(
        "spread",
        Given::Statistic(spread(1.0, 0.5, 2.0, "dBm")),
        none(),
    );
    assert_eq!(
        of_value(by_hand),
        "spread: a statistic in dBm, which composes by ratio or takes no arithmetic, is no \
         statistic's: no statistic is in dB, a level or a compound unit with a logarithmic \
         part; take it of the samples' values in their linear unit"
    );
    // Powers that spread, held to a limit in dBm, are measured there.
    let measured = recorded(
        of_statistic("spread", spread(1e-10, 0.5e-10, 2e-10, "W")).at_most(&q(-60.0, "dBm")),
    );
    assert!(measured.passed);
    assert_eq!(measured.unit, "dBm");
}

#[test]
fn what_a_limit_holds_is_checked_when_it_is_stated() {
    let wiring = holding(Holds::SUPPLY_WIRING);
    let drop = stated("drop_budget", Given::Quantity(q(50.0, "mV")), wiring).unwrap();
    let measured = recorded(drop.at_most(&q(0.1, "V")));
    assert_eq!((measured.unit.as_str(), measured.value), ("V", 0.05));
    assert_eq!(measured.holds, Holds::SUPPLY_WIRING);
    // What a value's kind can't hold, in the words that the checker says
    // too (`bounds::arithmetic::holds`).
    assert_eq!(
        of_value(stated("drop_budget", Given::Quantity(q(1.0, "mA")), wiring)),
        bounds::arithmetic::holds("drop_budget", "SUPPLY_WIRING", Operand::Quantity, "mA")
            .unwrap_err()
    );
    assert_eq!(
        of_value(stated("drop_budget", Given::Quantity(q(1.0, "mA")), wiring)),
        "drop_budget holds a supply's wiring, which only a drop of a supply or ground holds, in \
         V, and this is in mA"
    );
    assert_eq!(
        of_value(stated(
            "drop_budget",
            Given::Quantity(q(-5.0, "mV")),
            wiring
        )),
        "drop_budget: a drop that holds a supply's wiring (holds=SUPPLY_WIRING) isn't \
         negative, as its limit's upper bound bounds it, and this is -0.005 V, below zero by \
         more than the simulator's noise, 2e-06 V: state it from the supply's side, its port \
         above the load's"
    );
    // A drop below zero by the simulator's noise is a drop of zero.
    assert!(stated("drop", Given::Quantity(q(-2e-6, "V")), wiring).is_ok());
    let past = Given::Quantity(q(-2.000_000_1e-6, "V"));
    assert!(stated("drop", past, wiring).is_err());
    let size = holding(Holds::RESISTOR_SIZE);
    assert_eq!(
        of_value(stated("ratio_3sigma", Given::Quantity(q(1.0, "V")), size)),
        "ratio_3sigma holds resistors' size, which only a spread of Monte Carlo samples holds, \
         a standard deviation's bound, sigma(...), scaled, multiplied, divided, converted or its \
         absolute value, and not shifted"
    );
    let mean = statistic(1.0, 0.8, 1.3, "V");
    assert!(stated("ratio_3sigma", Given::Statistic(mean), size).is_err());
    let held = stated(
        "ratio_3sigma",
        Given::Statistic(spread(3.0, 2.4, 3.9, "mV")),
        size,
    )
    .unwrap();
    assert_eq!(
        recorded(held.at_most(&q(10.0, "mV"))).holds,
        Holds::RESISTOR_SIZE
    );
}

#[test]
fn a_limit_that_holds_a_guideline_bounds_it_from_above() {
    let held = stated(
        "ratio_3sigma",
        Given::Statistic(spread(3.0, 2.4, 3.9, "mV")),
        holding(Holds::RESISTOR_SIZE),
    )
    .unwrap();
    let refused = held.at_least(&q(1.0, "mV")).unwrap().record().unwrap_err();
    assert_eq!(
        refused.to_string(),
        "ratio_3sigma: a limit that holds RESISTOR_SIZE bounds it from above (`at_most`, \
         `between`, `within`), as a budget does"
    );
    // A number that the enum doesn't name, as protobuf's Python refuses it.
    let unknown = stated("x", Given::Quantity(q(1.0, "V")), EnumValue::from(5)).unwrap();
    assert_eq!(
        unknown
            .at_least(&q(0.0, "V"))
            .unwrap()
            .record()
            .unwrap_err()
            .to_string(),
        "Enum Holds has no name defined for value 5"
    );
}

#[test]
fn a_functional_check_records_one_or_zero_against_at_least_one() {
    let passed = Made::functional("ready", false, vec![(String::new(), 1.0)])
        .record()
        .unwrap();
    assert_eq!(passed.limit.as_option(), Some(&limits::at_least(1.0)));
    assert!(passed.passed && !passed.quantity && !passed.no_relative_margin);
    assert_eq!(
        (passed.value, passed.margin, passed.unit.as_str()),
        (1.0, 0.0, "")
    );
    let values = vec![
        ("0".to_string(), 1.0),
        ("1".to_string(), 0.0),
        ("2".to_string(), 0.0),
    ];
    let failed = Made::functional("correct", true, values).record().unwrap();
    assert!(!failed.passed);
    let which = failed.every.as_option().unwrap();
    assert_eq!((which.key.as_str(), which.count), ("1", 3));
    let members: Vec<(&str, f64, Option<f64>)> = which
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.value, m.estimate))
        .collect();
    assert_eq!(
        members,
        [("0", 1.0, None), ("1", 0.0, None), ("2", 0.0, None)]
    );
    check_every_invariants(&failed);
    assert_eq!((failed.margin, failed.relative_margin), (-1.0, -1.0));
    assert_eq!(
        Made::functional("none", true, vec![])
            .record()
            .unwrap_err()
            .to_string(),
        "no figures to measure"
    );
}

#[test]
fn a_limit_of_no_size_is_relative_to_its_dimensions_normative_unit() {
    // 1 mV against at most 0 V, beside 1.125 V against at most 1 V, under
    // one label: the first's relative margin is -0.001 whether its bound is
    // written in V or in mV, so that the second stays the label's worst.
    let at_zero = |unit: &str, value: f64| recorded(of("v", value, unit).at_most(&q(0.0, unit)));
    let volts = at_zero("V", 0.001);
    let millivolts = at_zero("mV", 1.0);
    assert_eq!(volts.relative_margin, -0.001);
    assert_eq!(millivolts.relative_margin, -0.001);
    assert_eq!(millivolts.margin, -1.0);
    let over = recorded(of("v", 1.125, "V").at_most(&q(1.0, "V")));
    assert_eq!(over.relative_margin, -0.125);
    assert!(over.relative_margin < millivolts.relative_margin);
    // A range of one value alike, and a number's own, which has no prefix.
    let range = recorded(of("v", 1.0, "mV").between(&q(0.0, "mV"), &q(0.0, "mV")));
    assert_eq!(range.relative_margin, -0.001);
    let percent = recorded(of("e", 1.0, "%").at_most(&q(0.0, "%")));
    assert_eq!(percent.relative_margin, -0.01);
}

fn geometric(estimate: f64, lower: f64, upper: f64, unit: &str, spread: bool) -> Statistic {
    Statistic {
        geometric: true,
        spread,
        ..statistic(estimate, lower, upper, unit)
    }
}

/// A geometric statistic is held as any value: one in dB or a level, which
/// no arithmetic statistic is, too; a factor, a geometric sigma, records no
/// relative margin, as a factor of 1 is no spread; and its record says that
/// it is geometric.
#[test]
fn a_geometric_statistic_is_recorded_and_says_so() {
    let factor = recorded(
        of_statistic("gain_3sigma", geometric(0.2, 0.18, 0.24, "dB", true)).at_most(&q(0.3, "dB")),
    );
    assert_eq!((factor.value, factor.unit.as_str()), (0.24, "dB"));
    assert!(factor.passed && factor.no_relative_margin);
    assert!(factor.sampled.as_option().unwrap().geometric);
    let linear = recorded(
        of_statistic("match", geometric(1.01, 1.008, 1.013, "1", true)).at_most(&q(1.05, "1")),
    );
    assert!(linear.no_relative_margin && linear.relative_margin == 0.0);
    assert!((linear.margin - (1.05 - 1.013)).abs() < 1e-15);
    // A factor in `1` held to a limit in `%` is converted as any value.
    let percent = recorded(
        of_statistic("match", geometric(1.01, 1.008, 1.013, "1", true)).at_most(&q(105.0, "%")),
    );
    assert!((percent.value - 101.3).abs() < 1e-12 && percent.no_relative_margin);
    // A geometric mean of linear samples records a relative margin, as its
    // unit has a zero; one of levels, none, as any level.
    let mean = recorded(
        of_statistic("current", geometric(2e-6, 1.9e-6, 2.1e-6, "A", false))
            .at_least(&q(1.0, "uA")),
    );
    assert!(!mean.no_relative_margin && mean.relative_margin > 0.0);
    assert!(mean.sampled.as_option().unwrap().geometric);
    let level = recorded(
        of_statistic("level", geometric(-10.0, -10.2, -9.8, "dBm", false))
            .at_least(&q(-12.0, "dBm")),
    );
    assert!(level.no_relative_margin && level.passed);
    // An arithmetic statistic records none of it.
    let plain =
        recorded(of_statistic("spread", spread(1.0, 0.8, 1.3, "mV")).at_most(&q(2.0, "mV")));
    assert!(!plain.sampled.as_option().unwrap().geometric);
    // A statistic in dB that isn't geometric is refused, as before.
    assert!(
        of_value(stated(
            "made",
            Given::Statistic(spread(1.0, 0.5, 2.0, "dB")),
            none()
        ))
        .contains("no statistic is in dB")
    );
}

/// A geometric spread holds no guideline, of either kind.
#[test]
fn a_geometric_spread_holds_no_guideline() {
    for holds in [Holds::RESISTOR_SIZE, Holds::SUPPLY_WIRING] {
        let why = of_value(stated(
            "mismatch",
            Given::Statistic(geometric(1.01, 1.008, 1.013, "1", true)),
            holding(holds),
        ));
        assert!(
            why.starts_with(&format!(
                "mismatch holds {}, and a geometric spread, geometric_sigma(...), holds no \
                 guideline",
                holds.proto_name()
            )),
            "{why}"
        );
    }
}

fn of_samples(values: &[f64], unit: &str) -> Vec<Quantity> {
    values.iter().map(|value| q(*value, unit)).collect()
}

/// Whether `statistic`, held at most `limit`, is refused as samples that
/// don't spread.
fn refused_unspread(statistic: Statistic, limit: Quantity) -> bool {
    of_statistic("figure", statistic)
        .at_most(&limit)
        .unwrap()
        .record()
        .is_err_and(|e| e.0.contains("samples don't spread"))
}

/// Whether a geometric statistic's samples spread is decided once, of their
/// logarithms about their mean, when the core computes it, before any
/// conversion or power (`Statistic.unspread`): no power and no limit moves
/// it, nor which of two references comes first.
#[test]
fn a_geometric_statistics_samples_spread_as_their_logarithms_decide_once() {
    use crate::statistics::{geometric_mean, geometric_sigma};
    // Values in dB of rounding about 0 dB don't spread, and a power of 100
    // that would pass a 0.3 dB ceiling refuses them still.
    let rounding = of_samples(&[0.0, 1e-13, 0.0, 1e-13], "dB");
    let flat = geometric_sigma(&rounding, Ratio::Unsaid).unwrap();
    assert!(flat.0.unspread);
    for power in [1.0, 100.0, 1e6] {
        let raised = flat.raised(power).unwrap().0;
        assert!(raised.unspread);
        assert!(refused_unspread(raised, q(0.3, "dB")), "** {power}");
    }
    // Samples that spread, 1, 1.02 and 1.04 V, spread to any power, a
    // power of 1e-12 too, whose bounds stand within a rounding of 1.
    let volts = of_samples(&[1.0, 1.02, 1.04], "V");
    let spread = geometric_sigma(&volts, Ratio::Unsaid).unwrap();
    assert!(!spread.0.unspread);
    for power in [1e-12, 1.0, 3.0] {
        let raised = spread.raised(power).unwrap().0;
        assert!(!refused_unspread(raised, q(2.0, "1")), "** {power}");
    }
    // A factor of exactly 1, and the mean of samples equal to a rounding,
    // at any scale, don't spread.
    assert!(refused_unspread(
        geometric_sigma(&of_samples(&[2.0, 2.0, 2.0], "A"), Ratio::Unsaid)
            .unwrap()
            .0,
        q(1.05, "1")
    ));
    for size in [1e-12f64, 1.0, 1e6] {
        let next = f64::from_bits(size.to_bits() + 1);
        let mean = geometric_mean(&of_samples(&[size, next, size], "A"), Ratio::Unsaid)
            .unwrap()
            .0;
        assert!(refused_unspread(mean, q(2.0 * size, "A")), "{size}");
    }
    // Two powers, written in dBm and in dBW in either order: their mean is
    // in the first's unit, and whether they spread is the same of both
    // orders, of one power, of powers a rounding or 1e-12 dB apart, whose
    // logarithms' deviation is within 1e-12 nepers, and of powers 1e-11 dB
    // apart and more, whose is past it.
    for (difference, flat) in [
        (0.0, true),
        (1e-14, true),
        (1e-12, true),
        (1e-11, false),
        (1e-10, false),
        (1e-6, false),
        (0.5, false),
    ] {
        let dbm = q(-100.0, "dBm");
        let dbw = q(-130.0 + difference, "dBW");
        let one = geometric_mean(&[dbm.clone(), dbw.clone()], Ratio::Unsaid)
            .unwrap()
            .0;
        let other = geometric_mean(&[dbw, dbm], Ratio::Unsaid).unwrap().0;
        assert_eq!((one.unit.as_str(), other.unit.as_str()), ("dBm", "dBW"));
        assert_eq!(one.unspread, other.unspread, "{difference} dB");
        assert_eq!(one.unspread, flat, "{difference} dB");
    }
}

/// A NaN never counts as a pass: levels far below their reference, whose
/// linear values underflow to 0, are of their figures in dB, so that equal
/// ones don't spread, in either order of their references; a statistic
/// whose logarithms' deviation or figures aren't finite is refused; and so
/// is one whose bound isn't a number, where an expectation takes it.
#[test]
fn a_nan_is_never_a_pass() {
    use crate::statistics::{geometric_mean, geometric_sigma};
    for samples in [
        vec![q(-4000.0, "dBm"), q(-4000.0, "dBm"), q(-4000.0, "dBm")],
        vec![q(-4000.0, "dBm"), q(-4030.0, "dBW")],
        vec![q(-4030.0, "dBW"), q(-4000.0, "dBm")],
    ] {
        let mean = geometric_mean(&samples, Ratio::Unsaid).unwrap().0;
        assert!(mean.unspread, "{samples:?}");
        assert!(refused_unspread(mean, q(0.0, "dBm")), "{samples:?}");
        let spread = geometric_sigma(&samples, Ratio::Unsaid).unwrap().0;
        assert!(spread.unspread, "{samples:?}");
        assert!(refused_unspread(spread, q(0.3, "dB")), "{samples:?}");
    }
    // Levels that do spread, far below their reference, spread.
    let apart = [q(-4000.0, "dBm"), q(-4001.0, "dBm")];
    assert!(!geometric_sigma(&apart, Ratio::Unsaid).unwrap().0.unspread);
    // Figures past the doubles' range: no deviation, no mean.
    for samples in [
        of_samples(&[1e308, -1e308], "dB"),
        of_samples(&[1e308, 1e308, 1e308], "dB"),
    ] {
        for found in [
            geometric_mean(&samples, Ratio::Unsaid),
            geometric_sigma(&samples, Ratio::Unsaid),
        ] {
            let why = match found {
                Err(why) => why.to_string(),
                Ok(found) => panic!("refused, not {found:?}"),
            };
            assert!(why.contains("of these samples is no number"), "{why}");
        }
    }
    // A factor, or a mean, whose bound isn't a number is refused where an
    // expectation takes it, rather than passing its limit or its domain
    // (`a_statistic_that_isnt_finite_is_refused_where_an_expectation_takes_it`).
    let refused =
        |statistic: Statistic| of_value(stated("figure", Given::Statistic(statistic), none()));
    for statistic in [
        geometric(1.01, 1.008, f64::NAN, "1", true),
        geometric(1.01, f64::NAN, f64::NAN, "1", true),
        geometric(0.1, 0.08, f64::NAN, "dB", true),
        geometric(-10.0, -10.2, f64::NAN, "dBm", false),
        geometric(1.015, f64::NAN, 1.02, "1", true),
    ] {
        let why = refused(statistic.clone());
        assert!(why.contains("which isn't finite"), "{statistic:?}: {why}");
    }
}

/// A geometric sigma of linear samples is raised in its logarithms: a
/// factor past the doubles' range to a small power is one within it.
#[test]
fn a_factor_is_raised_in_its_logarithms() {
    use crate::statistics::geometric_sigma;
    let wide = geometric_sigma(&of_samples(&[1e-300, 1e300], "V"), Ratio::Unsaid).unwrap();
    assert_eq!(wide.0.upper, f64::INFINITY);
    let small = wide.raised(0.01).unwrap().0;
    assert!(small.upper.is_finite() && small.upper > 4.5e67 && small.upper < 4.6e67);
    assert!((small.log_upper - wide.0.log_upper * 0.01).abs() < 1e-9);
    let held = recorded(of_statistic("wide", small).at_most(&q(1e68, "1")));
    assert!(held.passed, "{held:?}");
}

/// A geometric spread is a factor: one made by hand in another unit, or
/// with a figure under 1 or under 0 dB, which would pass any limit that a
/// factor passes, is refused where an expectation takes it.
#[test]
fn a_geometric_spread_is_held_to_a_factors_domain() {
    let refused =
        |statistic: Statistic| of_value(stated("factor", Given::Statistic(statistic), none()));
    let under = refused(geometric(0.75, 0.7, 0.8, "1", true));
    assert!(
        under.starts_with("factor: a geometric spread is a factor of at least 1"),
        "{under}"
    );
    let below = refused(geometric(-0.1, -0.2, 0.1, "dB", true));
    assert!(below.contains("a factor of at least 0 dB"), "{below}");
    let volts = refused(geometric(1.1, 1.05, 1.2, "V", true));
    assert!(volts.contains("not a statistic in V"), "{volts}");
    // A factor in % of at least 100 % is one; a geometric mean is no factor.
    recorded(
        of_statistic("factor", geometric(102.0, 101.0, 104.0, "%", true)).at_most(&q(105.0, "%")),
    );
    recorded(of_statistic("mean", geometric(0.75, 0.7, 0.8, "V", false)).at_most(&q(1.0, "V")));
}

/// A NaN never counts as a pass: a statistic whose estimate or a bound
/// isn't finite, in its own unit, is refused where an expectation takes it,
/// alone or among several, before any is ranked; one whose bound converts
/// to -inf of a level, as 0 W does to dBm, is finite in its own unit and is
/// held, as a comparison takes it.
#[test]
fn a_statistic_that_isnt_finite_is_refused_where_an_expectation_takes_it() {
    let words = |named: &str, statistic: &Statistic| {
        crate::estimates::not_finite(
            &format!("{named}: its statistic"),
            statistic.estimate,
            &statistic.unit,
            statistic.lower,
            statistic.upper,
        )
    };
    // The review's example: a lower bound of 8e307 W, finite, and an upper
    // one that isn't, which `at_least` alone would read and pass.
    let infinite = statistic(1.2e308, 8e307, f64::INFINITY, "W");
    assert_eq!(
        of_value(stated("power", Given::Statistic(infinite.clone()), none())),
        words("power", &infinite)
    );
    let nan_estimate = statistic(f64::NAN, 1.0, 2.0, "W");
    assert_eq!(
        of_value(stated(
            "power",
            Given::Statistic(nan_estimate.clone()),
            none()
        )),
        words("power", &nan_estimate)
    );
    // Among several, as `worst(...)` and `each(...)` hold them, naming the
    // member, whatever the others are.
    let members = vec![
        (
            "a".to_string(),
            Given::Statistic(statistic(1.0, 0.8, 1.2, "W")),
        ),
        ("b".to_string(), Given::Statistic(infinite.clone())),
    ];
    assert_eq!(
        of_value(Expectation::new("power", true, members, none())),
        words("power[b]", &infinite)
    );
    // A finite power whose lower bound is 0 W, -inf dBm, held to a limit in
    // dBm: compared, and failed, as a level of 0 is under any.
    let none_below = statistic(1e-3, 0.0, 2e-3, "W");
    let low = recorded(of_statistic("power", none_below.clone()).at_least(&q(-100.0, "dBm")));
    assert!(!low.passed && low.value == f64::NEG_INFINITY);
    assert!(recorded(of_statistic("power", none_below).at_most(&q(10.0, "dBm"))).passed);
}

/// A linear statistic held to a limit in a level is judged in the level's
/// linear unit, so that the limit's spelling changes nothing: the mean of 1
/// and 2 mW, whose lower bound is below zero, fails `at_least` of `1 mW` and
/// of `0 dBm` alike, its bound shown at -inf dBm, which no level is under,
/// rather than having no level; and `worst(...)` chooses its member alike,
/// in `mW` and in `dBm`.
#[test]
fn a_level_limits_spelling_changes_no_judgement_of_a_statistic() {
    use crate::statistics::mean;
    let power = mean(&[q(1e-3, "W"), q(2e-3, "W")]).unwrap().0;
    assert!(power.lower < 0.0, "{power:?}");
    let linear = recorded(of_statistic("power", power.clone()).at_least(&q(1.0, "mW")));
    assert!(!linear.passed, "{linear:?}");
    assert_eq!(linear.unit, "mW");
    let level = recorded(of_statistic("power", power.clone()).at_least(&q(0.0, "dBm")));
    assert!(!level.passed, "{level:?}");
    assert_eq!(level.unit, "dBm");
    assert_eq!(level.value, f64::NEG_INFINITY);
    assert_eq!(level.margin, f64::NEG_INFINITY);
    // Under an upper limit, the same bound passes in either spelling.
    for limit in [q(10.0, "mW"), q(10.0, "dBm")] {
        assert!(recorded(of_statistic("power", power.clone()).at_most(&limit)).passed);
    }
    // In a range of 1 to 100 mW, of 0 to 20 dBm, the member nearer failing
    // in mW, 3 mW, is the one recorded in either spelling, not the one whose
    // upper bound is nearer 20 dBm, as a ranking in dB would choose.
    let members = || {
        vec![
            (
                "flat".to_string(),
                Given::Statistic(statistic(3e-3, 2.9e-3, 3.1e-3, "W")),
            ),
            (
                "wide".to_string(),
                Given::Statistic(statistic(52.5e-3, 11.46e-3, 93.54e-3, "W")),
            ),
        ]
    };
    for (low, high) in [
        (q(1.0, "mW"), q(100.0, "mW")),
        (q(0.0, "dBm"), q(20.0, "dBm")),
    ] {
        let unit = low.unit.clone().unwrap_or_default();
        let found = recorded(
            Expectation::new("power", true, members(), none())
                .unwrap()
                .between(&low, &high),
        );
        let every = found.every.as_option().unwrap();
        assert_eq!(every.key, "flat", "{unit}");
        let shown = quantity::convert(2.9e-3, "W", &unit).unwrap();
        assert!(
            (found.value - shown).abs() <= 1e-12 * shown.abs(),
            "{unit}: {found:?}"
        );
        // The wide member shows its upper bound, the side that its
        // judgement in W checks.
        let upper = quantity::convert(93.54e-3, "W", &unit).unwrap();
        assert!(
            (every.members[1].value - upper).abs() <= 1e-12 * upper,
            "{unit}"
        );
        check_every_invariants(&found);
    }
    // A flat member, whose samples don't spread, is the one refused in
    // either spelling.
    for (low, high) in [
        (q(1.0, "mW"), q(100.0, "mW")),
        (q(0.0, "dBm"), q(20.0, "dBm")),
    ] {
        let flat = vec![
            (
                "flat".to_string(),
                Given::Statistic(statistic(3e-3, 3e-3, 3e-3, "W")),
            ),
            (
                "wide".to_string(),
                Given::Statistic(statistic(52.5e-3, 11.46e-3, 93.54e-3, "W")),
            ),
        ];
        let refused = Expectation::new("power", true, flat, none())
            .unwrap()
            .between(&low, &high)
            .unwrap()
            .record()
            .unwrap_err()
            .to_string();
        assert!(refused.starts_with("power[flat]: its"), "{refused}");
    }
}
