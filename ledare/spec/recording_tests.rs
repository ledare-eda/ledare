// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Recording a measurement as spec.py did: an expectation's checks when it
//! is stated, its limit made of quantities, and the measurement that it
//! records, with each refusal's words, which reports record as a test's
//! error. spec_test.py checked the same through `expect`.

use super::*;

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
    let gain = recorded(of("dc_gain", 100.0, "V/V").at_least(&q(30.0, "dB")));
    assert_eq!((gain.label.as_str(), gain.unit.as_str()), ("dc_gain", "dB"));
    let value = quantity::convert(100.0, "V/V", "dB").unwrap();
    assert_eq!((gain.value, gain.margin), (value, value - 30.0));
    assert_eq!(gain.limit.as_option(), Some(&limits::at_least(30.0)));
    assert!(gain.passed && gain.quantity);
    // 0 dB is no zero of a gain, so it records no relative margin, and
    // says so.
    assert!(gain.no_relative_margin);
    assert_eq!(gain.relative_margin.to_bits(), 0);
    assert!(gain.test.is_empty() && gain.condition.is_unset());
    assert!(gain.sampled.is_unset() && gain.every.is_unset());
    let offset = recorded(of("offset", 0.5, "mV").at_most(&q(1.0, "V")));
    let value = quantity::convert(0.5, "mV", "V").unwrap();
    assert_eq!((offset.value, offset.unit.as_str()), (value, "V"));
    assert_eq!(offset.relative_margin, (1.0 - value) / 1.0);
    assert!(!offset.no_relative_margin);
}

#[test]
fn a_value_that_doesnt_convert_is_refused() {
    assert_eq!(
        of_quantity(of("offset", 1.0, "A").at_most(&q(1.0, "V"))),
        "offset: a value in A is held to a limit in V, of another dimension"
    );
    assert_eq!(
        of_quantity(of("dc_gain", -1.0, "V/V").at_least(&q(30.0, "dB"))),
        "dc_gain: -1 V/V has no level in dB: a level is of a magnitude"
    );
}

#[test]
fn a_range_is_in_one_unit_and_not_empty() {
    assert_eq!(
        of_value(of("swing", 0.5, "V").between(&q(100.0, "mV"), &q(1.0, "V"))),
        "swing: a range's bounds are in one unit, not in mV and V"
    );
    assert_eq!(
        of_value(of("swing", 0.5, "V").between(&q(0.5, "V"), &q(0.4, "V"))),
        "empty range [0.5, 0.4]"
    );
    let swing = recorded(of("swing", 0.5, "V").between(&q(0.25, "V"), &q(1.0, "V")));
    assert_eq!(range_of(swing.limit.as_option().unwrap()), (0.25, 1.0));
}

#[test]
fn a_tolerance_is_in_its_targets_differences() {
    for (target, tolerance, difference) in [
        (q(27.0, "degC"), q(5.0, "degC"), "K"),
        (q(40.0, "dB"), q(1.0, "V/V"), "dB"),
        (q(1.0, "V"), q(10.0, "mV"), "V"),
    ] {
        let unit = target.unit.as_deref().unwrap();
        let by = tolerance.unit.as_deref().unwrap();
        assert_eq!(
            of_value(of("x", 1.0, unit).within(&target, &tolerance)),
            format!(
                "x: a tolerance about a target in {unit} is in {difference}, the unit of its \
                 differences, not in {by}"
            )
        );
    }
    let temperature =
        recorded(of("temperature", 28.0, "degC").within(&q(25.0, "degC"), &q(5.0, "K")));
    assert_eq!(
        range_of(temperature.limit.as_option().unwrap()),
        (20.0, 30.0)
    );
    assert_eq!(
        (temperature.unit.as_str(), temperature.margin),
        ("degC", 2.0)
    );
    assert!(temperature.no_relative_margin);
}

#[test]
fn a_relative_tolerance_is_about_a_true_zero() {
    for (unit, difference) in [("dB", "dB"), ("degC", "K")] {
        assert_eq!(
            of_value(of("x", 40.0, unit).within_relative(&q(40.0, unit), 0.05)),
            format!(
                "x: a tolerance relative to a target in {unit} means nothing, as 0 {unit} is no \
                 zero of the quantity: state it in {difference}, within(target, tolerance)"
            )
        );
    }
    let level = recorded(of("level", 1.04, "V").within_relative(&q(1.0, "V"), 0.05));
    assert_eq!(
        range_of(level.limit.as_option().unwrap()),
        (1.0 - 0.05, 1.0 + 0.05)
    );
}

#[test]
fn a_statistic_is_checked_by_its_bound_in_the_limits_unit() {
    // The mean of 1 and 100 V/V, at most 363 V/V at 95 %, so at most 60 dB,
    // though its lower bound, -262 V/V, has no level.
    let mean = of_statistic("gain_mean", statistic(50.5, -262.0, 363.0, "V/V"));
    let measured = recorded(mean.at_most(&q(60.0, "dB")));
    assert_eq!(
        measured.value,
        quantity::convert(363.0, "V/V", "dB").unwrap()
    );
    let sampled = measured.sampled.as_option().unwrap();
    let estimate = quantity::convert(50.5, "V/V", "dB").unwrap();
    assert_eq!(
        (sampled.estimate, sampled.samples, sampled.confidence),
        (estimate, 20, 0.95)
    );
    for refused in [
        mean.at_least(&q(0.0, "dB")),
        mean.between(&q(0.0, "dB"), &q(60.0, "dB")),
    ] {
        let words = of_quantity(refused);
        assert!(
            words.starts_with("gain_mean: -262 V/V has no level"),
            "{words}"
        );
    }
    // A difference of levels is held in its own unit alone.
    let spread_db = of_statistic("gain_3sigma", spread(1.0, 0.8, 1.3, "dB"));
    assert_eq!(
        of_quantity(spread_db.at_most(&q(1.2, "V/V"))),
        "gain_3sigma: a difference of levels, in dB, as a spread of them is, is held to a \
         limit in dB, not in V/V, which would read it as a level"
    );
    assert!(spread_db.at_most(&q(2.0, "dB")).is_ok());
}

#[test]
fn a_quantity_that_is_a_difference_of_levels_is_held_in_db_alone() {
    // A difference of two levels in dBV, 0 dB, which a limit in V/V would
    // read as a gain of 1 V/V.
    let difference = || {
        stated("gain", Given::Difference(q(0.0, "dB")), none()).unwrap_or_else(|e| panic!("{e}"))
    };
    let refused = "gain: a difference of levels, in dB, as a spread of them is, is held to a \
                   limit in dB, not in V/V, which would read it as a level";
    assert_eq!(
        of_quantity(difference().at_least(&q(100.0, "V/V"))),
        refused
    );
    assert_eq!(
        of_quantity(difference().within(&q(100.0, "V/V"), &q(1.0, "V/V"))),
        refused
    );
    assert_eq!(
        of_quantity(difference().between(&q(1.0, "V/V"), &q(100.0, "V/V"))),
        refused
    );
    let measured = recorded(difference().within(&q(0.0, "dB"), &q(0.5, "dB")));
    assert_eq!((measured.value, measured.unit.as_str()), (0.0, "dB"));
    // A gain in dB is converted, as a measured one is: 40 dB is 100 V/V.
    let gain = recorded(of("gain", 40.0, "dB").at_least(&q(50.0, "V/V")));
    assert_eq!((gain.value, gain.unit.as_str()), (100.0, "V/V"));
    // Of several, each is held so, by its key.
    let several = Expectation::new(
        "gains",
        true,
        vec![
            ("low".to_string(), Given::Quantity(q(40.0, "dB"))),
            ("high".to_string(), Given::Difference(q(6.0, "dB"))),
        ],
        none(),
    )
    .unwrap();
    assert_eq!(
        of_quantity(several.at_least(&q(1.0, "V/V"))),
        "gains[high]: a difference of levels, in dB, as a spread of them is, is held to a \
         limit in dB, not in V/V, which would read it as a level"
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
    let within = recorded(range.within(&q(1.0, "V"), &q(0.1, "V")));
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

    // A NaN member is judged as failing; finite siblings keep their values.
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
    let failed = recorded(
        Expectation::new("inl_3sigma", true, with_nan, none())
            .unwrap()
            .at_most(&q(0.25, "V")),
    );
    assert!(!failed.passed && failed.value.is_nan());
    let which = failed.every.as_option().unwrap();
    assert_eq!((which.key.as_str(), which.count), ("1", 3));
    assert_eq!(which.members[0].value, 0.06);
    assert_eq!(which.members[0].estimate, Some(0.05));
    assert!(which.members[1].value.is_nan());
    assert_eq!(which.members[1].estimate, Some(0.1));
    assert_eq!(which.members[2].value, 0.1);
    assert_eq!(which.members[2].estimate, Some(0.08));
    check_every_invariants(&failed);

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
    let refused = range.within(&q(0.0, "V"), &q(0.25, "V")).unwrap().record();
    assert!(
        refused
            .unwrap_err()
            .to_string()
            .starts_with("inl[4]: its 20 samples")
    );
    // A spread of 2e-8 of its limit is measured, and so is a bound that
    // isn't a number, which fails.
    assert!(
        recorded(of_statistic("small", spread(1e-8, 0.9e-8, 1.2e-8, "V")).at_most(&q(1.0, "V")))
            .passed
    );
    let failed =
        recorded(of_statistic("nan", spread(1.0, f64::NAN, f64::NAN, "V")).at_most(&q(1.0, "V")));
    assert!(!failed.passed && failed.value.is_nan());
}

#[test]
fn what_a_limit_holds_is_checked_when_it_is_stated() {
    let wiring = holding(Holds::SUPPLY_WIRING);
    let drop = stated("drop_budget", Given::Quantity(q(50.0, "mV")), wiring).unwrap();
    let measured = recorded(drop.at_most(&q(0.1, "V")));
    assert_eq!((measured.unit.as_str(), measured.value), ("V", 0.05));
    assert_eq!(measured.holds, Holds::SUPPLY_WIRING);
    assert_eq!(
        of_value(stated("drop_budget", Given::Quantity(q(1.0, "mA")), wiring)),
        "drop_budget: only a drop of a supply or ground, in V, may hold a supply's wiring \
         (holds=SUPPLY_WIRING), not a value in mA"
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
        "ratio_3sigma: only a spread of Monte Carlo samples, a standard deviation's bound \
         (`sigma`, scaled or its absolute value), may hold resistors' size \
         (holds=RESISTOR_SIZE), not a mean, a shifted statistic or a plain value, as it says \
         that the limit bounds the spread that the resistors' mismatch gives \
         (decisions/signoff.md, \"A guideline of the PDK's that only a limit of the \
         block's spec can hold ...\")"
    );
    let mean = statistic(1.0, 0.8, 1.3, "V");
    assert!(stated("ratio_3sigma", Given::Statistic(mean), size).is_err());
    let negated = Statistic {
        negated: true,
        ..spread(-3.0, -3.9, -2.4, "V")
    };
    assert_eq!(
        of_value(stated("ratio_3sigma", Given::Statistic(negated), size)),
        "ratio_3sigma: a spread that holds resistors' size (holds=RESISTOR_SIZE) isn't \
         negated, as its limit's upper bound bounds it, where one scaled by a negative number, \
         as by a negative target, would pass it however large: take its size, abs(...)"
    );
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
