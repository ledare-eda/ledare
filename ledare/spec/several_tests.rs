// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Several values in one statement as spec.py stated them: their keys,
//! their checks in spec.py's order and their words, which reports record as
//! a test's error, a limit by key, and a functional check's conditions.
//! spec_test.py checked the same through `every`, `each` and `expect_true`.

use buffa::Enumeration;
use expectations_rust_proto::ledare::Statistic;
use measurement_rust_proto::ledare::Measurement;

use super::*;

fn q(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn v(value: f64) -> Offered {
    Offered::Given(Given::Quantity(q(value, "V")))
}

fn spread(estimate: f64, lower: f64, upper: f64) -> Offered {
    Offered::Given(Given::Statistic(Statistic {
        estimate,
        lower,
        upper,
        samples: 20,
        confidence: 0.95,
        spread: true,
        unit: "V".to_string(),
        difference: true,
        ..Default::default()
    }))
}

fn none() -> EnumValue<Holds> {
    EnumValue::from(Holds::HOLDS_UNSPECIFIED)
}

fn names(names: &[&str]) -> Option<Vec<String>> {
    Some(names.iter().map(|name| name.to_string()).collect())
}

fn every(values: Vec<Offered>) -> Every {
    Every::new(None, 0, values).unwrap_or_else(|e| panic!("{e}"))
}

fn each(keys: &[&str], values: Vec<Stated>) -> Each {
    Each::new(names(keys), 0, values).unwrap_or_else(|e| panic!("{e}"))
}

fn same(bound: Quantity) -> PerKey<Bound> {
    PerKey::Same(Bound::Quantity(bound))
}

fn own(bounds: &[(&str, Quantity)]) -> PerKey<Bound> {
    PerKey::Own(
        bounds
            .iter()
            .map(|(name, bound)| (name.to_string(), Bound::Quantity(bound.clone())))
            .collect(),
    )
}

fn recorded(made: Result<Vec<Made>, Fault>) -> Vec<Measurement> {
    let made = made.unwrap_or_else(|e| panic!("{e}"));
    made.iter()
        .map(|made| made.record().unwrap_or_else(|e| panic!("{e}")))
        .collect()
}

/// The words of a fault that Python raises as a TypeError.
fn of_type<T: fmt::Debug>(faulted: Result<T, Fault>) -> String {
    match faulted.unwrap_err() {
        Fault::Type(words) => words,
        fault => panic!("{fault:?} isn't a TypeError"),
    }
}

/// The words of a fault that Python raises as a ValueError.
fn of_value<T: fmt::Debug>(faulted: Result<T, Fault>) -> String {
    match faulted.unwrap_err() {
        Fault::Refused(Refusal::Value(error)) => error.to_string(),
        fault => panic!("{fault:?} isn't a ValueError"),
    }
}

/// The words of a fault that Python raises as its QuantityError.
fn of_quantity<T: fmt::Debug>(faulted: Result<T, Fault>) -> String {
    match faulted.unwrap_err() {
        Fault::Refused(Refusal::Quantity(words)) => words,
        fault => panic!("{fault:?} isn't of a quantity"),
    }
}

fn keys_of(every: &Every) -> Vec<&str> {
    every.keys.iter().map(String::as_str).collect()
}

#[test]
fn values_are_named_by_their_keys_or_their_positions_from_start() {
    let keyed = Every::new(names(&["outa", "outb"]), 0, vec![v(1.0), v(2.0)]).unwrap();
    assert_eq!(keys_of(&keyed), ["outa", "outb"]);
    assert_eq!(keys_of(&every(vec![v(1.0), v(2.0)])), ["0", "1"]);
    let later = Every::new(None, 1, vec![v(1.0), v(2.0)]).unwrap();
    assert_eq!(keys_of(&later), ["1", "2"]);
    let before = Every::new(None, -1, vec![v(1.0), v(2.0)]).unwrap();
    assert_eq!(keys_of(&before), ["-1", "0"]);
    // Past the end of an i64, as Python's ints count on.
    let past = Every::new(None, i64::MAX, vec![v(1.0), v(2.0)]).unwrap();
    assert_eq!(
        keys_of(&past),
        ["9223372036854775807", "9223372036854775808"]
    );
}

#[test]
fn a_mapping_takes_no_start_and_none_are_no_values() {
    for what in ["worst", "each"] {
        let words = format!(
            "{what}: a mapping's keys name its values, and `start` numbers the positions of \
             other values"
        );
        let none = format!("{what}: no values, and a check of none would pass measuring nothing");
        let (with_start, empty) = if what == "worst" {
            (
                of_type(Every::new(names(&["a"]), 1, vec![v(1.0)])),
                of_value(Every::new(None, 3, vec![])),
            )
        } else {
            (
                of_type(Each::new(names(&["a"]), 1, vec![Stated::One(v(1.0))])),
                of_value(Each::new(None, 3, vec![])),
            )
        };
        assert_eq!((with_start, empty), (words, none));
    }
    // A mapping with `start` is refused before it is found empty.
    assert!(of_type(Every::new(names(&[]), 2, vec![])).contains("`start`"));
}

#[test]
fn every_is_of_conditions_or_of_values_and_names_a_refused_one_by_its_key() {
    assert_eq!(
        of_type(Every::new(None, 0, vec![Offered::Condition(true), v(1.0)])),
        "worst: the values are all conditions, or none is"
    );
    // The conditions are checked before what the caller refused.
    assert_eq!(
        of_type(Every::new(
            None,
            0,
            vec![Offered::Refused("not a V".into()), Offered::Condition(true)]
        )),
        "worst: the values are all conditions, or none is"
    );
    let refused = Every::new(
        None,
        1,
        vec![
            v(1.0),
            Offered::Refused("the value is a quantity, not a number".into()),
        ],
    );
    assert_eq!(
        of_type(refused),
        "worst [2]: the value is a quantity, not a number"
    );
    // What was refused, before statistics mixed with quantities.
    let mixed = vec![
        spread(1.0, 0.5, 1.5),
        v(1.0),
        Offered::Refused("not a V".into()),
    ];
    assert_eq!(of_type(Every::new(None, 0, mixed)), "worst [2]: not a V");
    assert_eq!(
        of_type(Every::new(None, 0, vec![spread(1.0, 0.5, 1.5), v(1.0)])),
        "worst: the values are all statistics of Monte Carlo samples (`sigma`, `mean`), or none \
         is"
    );
    // Duplicate keys are refused for both values and conditions.
    assert_eq!(
        of_value(Every::new(names(&["a", "a"]), 0, vec![v(1.0), v(2.0)])),
        "worst: duplicate key \"a\""
    );
    assert_eq!(
        of_value(Every::new(
            names(&["c", "c"]),
            0,
            vec![Offered::Condition(true), Offered::Condition(false)]
        )),
        "worst: duplicate key \"c\""
    );
}

#[test]
fn each_refuses_a_condition_and_what_was_refused_by_its_key() {
    let condition = Each::new(
        None,
        0,
        vec![Stated::One(v(1.0)), Stated::One(Offered::Condition(false))],
    );
    assert_eq!(
        of_type(condition),
        "each [1]: a functional check holds conditions every one, is_true(worst(...)), not \
         each"
    );
    let refused = Each::new(
        names(&["dnl"]),
        0,
        vec![Stated::One(Offered::Refused("not a number".into()))],
    );
    assert_eq!(of_type(refused), "each [dnl]: not a number");
    // Several conditions are a key's value until an expectation holds
    // them to a limit.
    let conditions = every(vec![Offered::Condition(true)]);
    let several = each(&["ok"], vec![Stated::Every(conditions)]);
    assert_eq!(
        of_type(Expectations::new(&several, "x_{}", none())),
        "x_ok[0]: a condition is checked by expect_true, not held to a limit"
    );
}

#[test]
fn an_expectation_holds_values_and_refuses_conditions_and_what_was_refused() {
    assert_eq!(
        of_type(expectation(
            "x",
            Stated::One(Offered::Condition(true)),
            none()
        )),
        "x: a condition is checked by expect_true, not held to a limit"
    );
    let conditions = Every::new(None, 2, vec![Offered::Condition(true)]).unwrap();
    assert_eq!(
        of_type(expectation("x", Stated::Every(conditions), none())),
        "x[2]: a condition is checked by expect_true, not held to a limit"
    );
    assert_eq!(
        of_type(expectation(
            "x",
            Stated::One(Offered::Refused("not a V".into())),
            none()
        )),
        "x: not a V"
    );
    // A quantity's own refusals are the recording's.
    let unitless = Offered::Given(Given::Quantity(Quantity {
        value: Some(1.0),
        ..Default::default()
    }));
    assert_eq!(
        of_quantity(expectation("x", Stated::One(unitless), none())),
        "x: a quantity without its unit"
    );
    let swings = Every::new(None, 0, vec![v(1.0), v(3.0), v(2.0)]).unwrap();
    let made = expectation("swing", Stated::Every(swings), none())
        .and_then(|expectation| Ok(expectation.at_most(&q(4.0, "V"))?));
    let measured = made.unwrap().record().unwrap();
    assert_eq!(
        (
            measured.value,
            measured.every.key.as_str(),
            measured.every.count
        ),
        (3.0, "1", 3)
    );
    let members: Vec<(&str, f64, Option<f64>)> = measured
        .every
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.value, m.estimate))
        .collect();
    assert_eq!(
        members,
        [("0", 1.0, None), ("1", 3.0, None), ("2", 2.0, None)]
    );
}

#[test]
fn a_label_names_each_value_by_its_key_once() {
    let ratios = each(
        &["outa", "outb"],
        vec![Stated::One(v(1.0)), Stated::One(v(2.0))],
    );
    for label in ["ratio", "ratio_{}_{}", "{{}}{}"] {
        assert_eq!(
            of_value(Expectations::new(&ratios, label, none())),
            format!(
                "{label}: a label of several values' expectations (`each`) names each by its key \
                 in `{{}}`, once"
            )
        );
    }
    let measured = recorded(
        Expectations::new(&ratios, "ratio_{}", none())
            .unwrap()
            .at_most(&same(q(1.5, "V"))),
    );
    let labels: Vec<_> = measured.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, ["ratio_outa", "ratio_outb"]);
    assert!(measured.iter().all(|m| m.every.is_unset()));
    // "{" and "}" apart are no key's place.
    let braced = recorded(
        Expectations::new(&ratios, "{x}_{}", none())
            .unwrap()
            .at_most(&same(q(1.5, "V"))),
    );
    assert_eq!(braced[1].label, "{x}_outb");
}

#[test]
fn two_keys_that_name_one_measurement_are_refused_in_pythons_words() {
    let values = vec![Stated::One(v(1.0)), Stated::One(v(2.0))];
    let twice = each(&["1", "1"], values.clone());
    assert_eq!(
        of_value(Expectations::new(&twice, "x_{}", none())),
        "x_{}: two keys name one measurement, of ['x_1', 'x_1']"
    );
    // A label as Python's repr writes a str in a list.
    let quoted = each(&["it's", "it's"], values.clone());
    assert_eq!(
        of_value(Expectations::new(&quoted, "{}", none())),
        "{}: two keys name one measurement, of ['it\\'s', 'it\\'s']"
    );
    let escaped = each(&["\n\u{7f}é", "\n\u{7f}é"], values);
    assert_eq!(
        of_value(Expectations::new(&escaped, "{}", none())),
        "{}: two keys name one measurement, of ['\\n\\x7fé', '\\n\\x7fé']"
    );
}

#[test]
fn a_limit_by_key_is_each_keys_own_by_its_name() {
    let ratios = each(
        &["outa", "outb"],
        vec![Stated::One(v(1.0)), Stated::One(v(1.0))],
    );
    let expectations = Expectations::new(&ratios, "ratio_{}", none()).unwrap();
    // In any order.
    let measured =
        recorded(expectations.at_most(&own(&[("outb", q(0.5, "V")), ("outa", q(2.0, "V"))])));
    let passed: Vec<_> = measured
        .iter()
        .map(|m| (m.label.as_str(), m.passed))
        .collect();
    assert_eq!(passed, [("ratio_outa", true), ("ratio_outb", false)]);
    for (bounds, keys) in [
        (own(&[("outa", q(2.0, "V"))]), "['outa']"),
        (
            own(&[
                ("outc", q(2.0, "V")),
                ("outa", q(2.0, "V")),
                ("outb", q(2.0, "V")),
            ]),
            "['outa', 'outb', 'outc']",
        ),
        (
            own(&[("outa", q(2.0, "V")), ("outa", q(2.0, "V"))]),
            "['outa', 'outa']",
        ),
    ] {
        assert_eq!(
            of_value(expectations.at_most(&bounds)),
            format!("ratio_{{}}: a limit's keys {keys} aren't the values' ['outa', 'outb']")
        );
    }
}

#[test]
fn every_keys_limit_is_made_before_any_is_recorded() {
    let ratios = each(
        &["outa", "outb"],
        vec![Stated::One(v(1.0)), Stated::One(v(1.0))],
    );
    let expectations = Expectations::new(&ratios, "ratio_{}", none()).unwrap();
    // A key's empty range refuses the statement whole.
    let high = own(&[("outa", q(2.0, "V")), ("outb", q(0.4, "V"))]);
    assert_eq!(
        of_value(expectations.between(&same(q(0.5, "V")), &high)),
        "empty range [0.5, 0.4]"
    );
    // So does a limit of another unit.
    assert_eq!(
        of_quantity(expectations.at_most(&own(&[("outa", q(2.0, "V")), ("outb", q(1.0, "A"))]))),
        "ratio_outb: a value in V is held to a limit in A, of another dimension"
    );
    // A key's bound that the caller refused is refused before its limit is
    // made, and after the keys before it.
    let refused = |first: f64| {
        PerKey::Own(vec![
            ("outa".to_string(), Bound::Quantity(q(first, "V"))),
            (
                "outb".to_string(),
                Bound::Refused("a limit is a quantity, not a number".into()),
            ),
        ])
    };
    assert_eq!(
        of_value(expectations.between(&same(q(0.5, "V")), &refused(0.4))),
        "empty range [0.5, 0.4]"
    );
    assert_eq!(
        of_type(expectations.between(&same(q(0.5, "V")), &refused(2.0))),
        "ratio_outb: a limit is a quantity, not a number"
    );
}

#[test]
fn a_bands_tolerance_is_a_keys_own_and_read_where_its_limit_is_made() {
    let currents = each(
        &["3", "4"],
        vec![
            Stated::One(Offered::Given(Given::Quantity(q(1.0, "A")))),
            Stated::One(Offered::Given(Given::Quantity(q(2.0, "A")))),
        ],
    );
    let expectations = Expectations::new(&currents, "current_code{}", none()).unwrap();
    let fraction = |value: f64| Bound::Quantity(q(value, "1"));
    let fractions = PerKey::Own(vec![
        ("4".to_string(), fraction(0.1)),
        ("3".to_string(), fraction(0.0)),
    ]);
    let measured = recorded(expectations.within(&same(q(1.0, "A")), Band::Relative, &fractions));
    let passed: Vec<_> = measured.iter().map(|m| m.passed).collect();
    assert_eq!(passed, [true, false]);
    // A fraction out of its domain is refused at its key, after the keys
    // before it.
    let wide = PerKey::Same(Bound::Quantity(q(1.0, "A")));
    let late = PerKey::Own(vec![
        ("3".to_string(), fraction(0.5)),
        ("4".to_string(), fraction(-1.0)),
    ]);
    assert_eq!(
        of_value(expectations.within(&wide, Band::Relative, &late)),
        "current_code4: a relative tolerance is finite and not negative, not -1.0"
    );
    // After its target's refusal.
    let target = PerKey::Same(Bound::Refused("a limit is a quantity, not a number".into()));
    assert_eq!(
        of_type(expectations.within(&target, Band::Relative, &late)),
        "current_code3: a limit is a quantity, not a number"
    );
}

#[test]
fn a_functional_check_takes_conditions() {
    let one = functional("ready", Checked::One(false))
        .unwrap()
        .record()
        .unwrap();
    assert_eq!((one.value, one.passed, one.quantity), (0.0, false, false));
    assert!(one.every.is_unset());
    let conditions = Every::new(
        None,
        1,
        vec![
            Offered::Condition(true),
            Offered::Condition(false),
            Offered::Condition(false),
        ],
    )
    .unwrap();
    let several = functional("some", Checked::Every(conditions))
        .unwrap()
        .record()
        .unwrap();
    assert_eq!(
        (
            several.value,
            several.every.key.as_str(),
            several.every.count
        ),
        (0.0, "2", 3)
    );
    let members: Vec<(&str, f64, Option<f64>)> = several
        .every
        .members
        .iter()
        .map(|m| (m.key.as_str(), m.value, m.estimate))
        .collect();
    assert_eq!(
        members,
        [("1", 1.0, None), ("2", 0.0, None), ("3", 0.0, None)]
    );
    assert_eq!(
        of_type(functional("correct", Checked::Every(every(vec![v(1.0)])))),
        "correct: a functional check takes conditions, not quantities or statistics of Monte \
         Carlo samples, which `expect` holds to a limit"
    );
    assert_eq!(
        of_type(functional("ports", Checked::Each)),
        "ports: a functional check holds conditions every one (`worst`), not each a measurement \
         (`each`)"
    );
}

#[test]
fn what_a_limit_holds_is_every_keys() {
    let drops = each(
        &["vdd", "vss"],
        vec![Stated::One(v(0.01)), Stated::One(v(0.02))],
    );
    let wiring = EnumValue::from(Holds::SUPPLY_WIRING);
    let measured = recorded(
        Expectations::new(&drops, "{}_drop", wiring)
            .unwrap()
            .at_most(&same(q(0.05, "V"))),
    );
    let holds: Vec<_> = measured.iter().map(|m| m.holds.to_i32()).collect();
    assert_eq!(holds, [Holds::SUPPLY_WIRING.to_i32(); 2]);
    // Each key's value checked against it as its expectation is made.
    let negative = each(&["vdd"], vec![Stated::One(v(-1.0))]);
    assert!(
        of_value(Expectations::new(&negative, "{}_drop", wiring))
            .starts_with("vdd_drop: a drop that holds a supply's wiring")
    );
}

/// A NaN never counts as a pass: of several values' expectations
/// (`each`), one whose statistic isn't finite is refused, naming it by its
/// key, and of one of several values (`worst`), its member, before any is
/// ranked.
#[test]
fn a_statistic_that_isnt_finite_is_refused_in_each_and_in_worst() {
    let words = |named: &str, upper: f64| {
        crate::estimates::not_finite(&format!("{named}: its statistic"), 1.0, "V", 0.8, upper)
    };
    let ratios = each(
        &["outa", "outb"],
        vec![
            Stated::One(spread(1.0, 0.8, 1.2)),
            Stated::One(spread(1.0, 0.8, f64::INFINITY)),
        ],
    );
    assert_eq!(
        of_value(Expectations::new(&ratios, "ratio_{}", none())),
        words("ratio_outb", f64::INFINITY)
    );
    let members = Stated::Every(every(vec![
        spread(1.0, 0.8, 1.2),
        spread(1.0, 0.8, f64::NAN),
    ]));
    assert_eq!(
        of_value(expectation("ratio", members, none())),
        words("ratio[1]", f64::NAN)
    );
}
