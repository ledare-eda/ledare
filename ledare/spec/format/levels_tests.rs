// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which values in dB are differences of levels: each rule of `levels.rs`
//! at a run (`found`) and at a check (`certain`), and that a check finds one
//! only where the run does.

use std::collections::BTreeMap;

use quantity::evaluator::{Value, check, chosen, evaluate};
use quantity_from_python::{Location, parse};

use super::*;

/// The tree of `text`.
#[track_caller]
fn tree(text: &str) -> Expr<Location> {
    parse(text).unwrap_or_else(|errors| panic!("{text}: {errors:?}"))
}

/// Whether the run finds `text` a difference of levels, its names'
/// values `names` and those of `differences` differences of levels.
#[track_caller]
fn run(text: &str, names: &[(&str, f64, &str)], differences: &[&str]) -> bool {
    own(text, names, differences).is_some()
}

/// Of `text`, as `run` reads it, the value and the unit of the node whose
/// own value is the difference of levels that it is, where it is one.
#[track_caller]
fn own(text: &str, names: &[(&str, f64, &str)], differences: &[&str]) -> Option<Value> {
    let expr = tree(text);
    let units: BTreeMap<String, String> = names
        .iter()
        .map(|(name, _, unit)| (name.to_string(), unit.to_string()))
        .collect();
    let values: BTreeMap<String, Value> = names
        .iter()
        .map(|(name, value, unit)| (name.to_string(), Value::new(*value, unit)))
        .collect();
    let checked = check(&expr, &units).unwrap_or_else(|errors| panic!("{text}: {errors:?}"));
    evaluate(&checked, &values).unwrap_or_else(|error| panic!("{text}: {error}"));
    found(
        &expr,
        &checked,
        &|path| differences.contains(&path.join(".").as_str()),
        &|call| chosen(call, &values, false).ok().flatten(),
    )
    .map(|node| evaluate(node, &values).unwrap_or_else(|error| panic!("{text}: {error}")))
}

/// Of `text`, as `run` reads it, why the run refuses a difference of
/// levels that `min` or `max` converts into a linear unit and an operation
/// reads, where it does.
#[track_caller]
fn converted_of(text: &str, names: &[(&str, f64, &str)]) -> Option<String> {
    let expr = tree(text);
    let units: BTreeMap<String, String> = names
        .iter()
        .map(|(name, _, unit)| (name.to_string(), unit.to_string()))
        .collect();
    let values: BTreeMap<String, Value> = names
        .iter()
        .map(|(name, value, unit)| (name.to_string(), Value::new(*value, unit)))
        .collect();
    let checked = check(&expr, &units).unwrap_or_else(|errors| panic!("{text}: {errors:?}"));
    converted(&expr, &checked, &|_| false, &|call| {
        chosen(call, &values, false).ok().flatten()
    })
    .map(|(_, why)| why)
}

/// Whether a check finds `text` certainly a difference of levels, its
/// names typed in `units`, those of `differences` certainly differences of
/// levels, and those of `inexact` given in another unit than their typed
/// one by the run, as a file's field may be.
#[track_caller]
fn checked(text: &str, units: &[(&str, &str)], differences: &[&str], inexact: &[&str]) -> bool {
    let expr = tree(text);
    let units: BTreeMap<String, String> = units
        .iter()
        .map(|(name, unit)| (name.to_string(), unit.to_string()))
        .collect();
    let typed = check(&expr, &units).unwrap_or_else(|errors| panic!("{text}: {errors:?}"));
    certain(
        &expr,
        &typed,
        &|path| differences.contains(&path.join(".").as_str()),
        &|operand| exact(operand, inexact),
    )
}

/// Whether the run gives `expr` in its typed unit, as the checker's
/// `expression_exact` reads it: a literal, a statement in a unit, and
/// every name but those of `inexact`.
fn exact(expr: &Expr<Location>, inexact: &[&str]) -> bool {
    match &expr.node {
        Node::Number(_) | Node::Quantity { .. } | Node::Convert(_, _) => true,
        Node::Name(path) => !inexact.contains(&path.join(".").as_str()),
        Node::Unary(_, operand) => exact(operand, inexact),
        Node::Binary(_, left, right) => exact(left, inexact) && exact(right, inexact),
        Node::Call(_, args) => args.iter().all(|arg| exact(arg, inexact)),
    }
}

/// `text` at the run and at a check of its names' units, every name given
/// in its typed unit: both `expected`.
#[track_caller]
fn both(text: &str, names: &[(&str, f64, &str)], differences: &[&str], expected: bool) {
    let units: Vec<(&str, &str)> = names.iter().map(|(name, _, unit)| (*name, *unit)).collect();
    assert_eq!(run(text, names, differences), expected, "{text} at a run");
    assert_eq!(
        checked(text, &units, differences, &[]),
        expected,
        "{text} at a check"
    );
}

/// Two levels in dBV and two voltages.
const LEVELS: &[(&str, f64, &str)] = &[
    ("a", 0.0, "dBV"),
    ("b", -6.0, "dBV"),
    ("v", 1.0, "V"),
    ("w", 0.5, "V"),
];

#[test]
fn a_unit_in_decibels_is_the_level_of_a_ratio() {
    assert!(in_decibels("dB"));
    for unit in [
        "dBm", "dBV", "dB/Hz", "dBm/Hz", "dB/K", "V/V", "W/W", "1", "V",
    ] {
        assert!(!in_decibels(unit), "{unit}");
    }
    for unit in ["dB", "dBm", "dBV", "dBm/Hz"] {
        assert!(spread_of_levels(unit), "{unit}");
    }
    for unit in ["dB/K", "V/V", "V", "degC"] {
        assert!(!spread_of_levels(unit), "{unit}");
    }
}

#[test]
fn a_subtraction_in_decibels_is_one() {
    // A level less a level, or less a value of its dimension.
    both("a - b", LEVELS, &[], true);
    both("to(v, \"dBV\") - to(w, \"dBV\")", LEVELS, &[], true);
    both("a - v", LEVELS, &[], true);
    both("q(\"10 dBm\") - q(\"1 mW\")", &[], &[], true);
    // A difference less one, as a gain less a gain.
    both("g - h", &[("g", 40.0, "dB"), ("h", 38.0, "dB")], &[], true);
    both("g - q(\"3 dB\")", &[("g", 40.0, "dB")], &[], true);
    // A level shifted down by a difference is a level, not in dB.
    both("a - q(\"3 dB\")", LEVELS, &[], false);
    // A subtraction in another unit is none.
    both("v - w", LEVELS, &[], false);
    both("to(v - w, \"V\")", LEVELS, &[], false);
}

#[test]
fn a_sum_negation_absolute_value_and_statement_in_db_keep_their_operands() {
    both("(a - b) + q(\"3 dB\")", LEVELS, &[], true);
    both("q(\"3 dB\") + (a - b)", LEVELS, &[], true);
    both("q(\"3 dB\") + q(\"3 dB\")", &[], &[], false);
    both("g + h", &[("g", 40.0, "dB"), ("h", 6.0, "dB")], &[], false);
    both("-(a - b)", LEVELS, &[], true);
    both("+(a - b)", LEVELS, &[], true);
    both("abs(a - b)", LEVELS, &[], true);
    both("abs(q(\"-3 dB\"))", &[], &[], false);
    both("to(a - b, \"dB\")", LEVELS, &[], true);
    // A gain stated as its level is a gain.
    both("to(g, \"dB\")", &[("g", 100.0, "V/V")], &[], false);
    // Stated in another unit, it is in dB no more.
    both("to(a - b, \"V/V\")", LEVELS, &[], false);
    // A level shifted by a difference is a level.
    both("a + (a - b)", LEVELS, &[], false);
}

#[test]
fn a_scale_keeps_its_operand_and_a_slope_times_its_denominator_is_one() {
    both("2 * (a - b)", LEVELS, &[], true);
    both("(a - b) * 2", LEVELS, &[], true);
    both("(a - b) / 2", LEVELS, &[], true);
    both("(a - b) * q(\"50 %\")", LEVELS, &[], true);
    // A number of decibels times 1 dB is a gain.
    both(
        "20 * log10(x) * q(\"1 dB\")",
        &[("x", 100.0, "1")],
        &[],
        false,
    );
    both("q(\"1 dB\") * 20", &[], &[], false);
    // Of two differences, a number; of one over a unit, a slope.
    both("(a - b) / (a - b)", LEVELS, &[], false);
    both("(a - b) / q(\"100 K\")", LEVELS, &[], false);
    // A slope times its denominator's dimension.
    let slope = &[("s", 0.02, "dB/K"), ("t", 100.0, "K")];
    both("s * t", slope, &[], true);
    both("t * s", slope, &[], true);
    both("q(\"0.02 dB/K\") * q(\"100 mK\")", &[], &[], true);
    both("((a - b) / q(\"100 K\")) * q(\"100 K\")", LEVELS, &[], true);
    // A slope scaled stays a slope.
    both("s * 2", slope, &[], false);
}

#[test]
fn a_literal_a_power_and_a_logarithm_are_none() {
    both("q(\"40 dB\")", &[], &[], false);
    both("-q(\"40 dB\")", &[], &[], false);
    both("log10(x)", &[("x", 100.0, "1")], &[], false);
    both("sqrt(x) * q(\"1 dB\")", &[("x", 4.0, "1")], &[], false);
    both("x ** 2 * q(\"1 dB\")", &[("x", 4.0, "1")], &[], false);
    both("exp(x) * q(\"1 dB\")", &[("x", 1.0, "1")], &[], false);
}

#[test]
fn a_name_is_one_where_what_it_names_is() {
    let named = &[("f", 6.0, "dB"), ("g", 40.0, "dB")];
    both("f", named, &["f"], true);
    both("g", named, &["f"], false);
    both("2 * f + g", named, &["f"], true);
    both("g + f", named, &["f"], true);
    both("g * 2", named, &["f"], false);
    // A name that is one in another unit than dB is none.
    both("v", LEVELS, &["v"], false);
}

#[test]
fn min_and_max_read_the_argument_that_they_give() {
    // The run carries the chosen argument's: a gain of 40 dB, as main
    // records it, 100 V/V.
    let gain = "max(q(\"40 dB\"), q(\"0 dB\") - q(\"0 dB\"))";
    assert!(!run(gain, &[], &[]));
    assert!(!checked(gain, &[], &[], &[]));
    // The difference chosen: the run's is one, which a check, where some
    // argument isn't, leaves to it.
    let difference = "max(q(\"-40 dB\"), q(\"0 dB\") - q(\"0 dB\"))";
    assert!(run(difference, &[], &[]));
    assert!(!checked(difference, &[], &[], &[]));
    let least = "min(q(\"40 dB\"), q(\"0 dB\") - q(\"0 dB\"))";
    assert!(run(least, &[], &[]));
    assert!(!checked(least, &[], &[], &[]));
    assert!(!run(
        "min(q(\"-40 dB\"), q(\"0 dB\") - q(\"0 dB\"))",
        &[],
        &[]
    ));
    // Of a tie, the first.
    assert!(!run(
        "max(q(\"0 dB\"), q(\"0 dB\") - q(\"0 dB\"))",
        &[],
        &[]
    ));
    assert!(run("max(q(\"0 dB\") - q(\"0 dB\"), q(\"0 dB\"))", &[], &[]));
    // Every argument one: one at a check too.
    both("max(a - b, b - a)", LEVELS, &[], true);
    both(
        "min(a - b, b - a, q(\"1 dB\") - q(\"1 dB\"))",
        LEVELS,
        &[],
        true,
    );
    // In another unit than dB, none.
    both("max(q(\"1 V/V\"), q(\"2 V/V\"))", &[], &[], false);
}

#[test]
fn of_min_and_max_that_choose_no_argument_every_argument_is_read() {
    let expr = tree("max(x, y)");
    let units: BTreeMap<String, String> = [("x", "dB"), ("y", "dB")]
        .map(|(n, u)| (n.to_string(), u.to_string()))
        .into();
    let typed = check(&expr, &units).unwrap();
    let none = |_: &Checked<Location>| None;
    assert!(found(&expr, &typed, &|_| true, &none).is_some());
    assert!(found(&expr, &typed, &|path| path[0] == "x", &none).is_none());
}

#[test]
fn a_check_leaves_to_the_run_what_a_unit_it_doesnt_type_would_change() {
    // The left operand's unit, which the run may give otherwise: a level
    // in mW where its typing is in dBm, whose difference is in mW.
    let units = &[("p", "dBm"), ("r", "dBm")];
    assert!(checked("p - r", units, &[], &[]));
    assert!(!checked("p - r", units, &[], &["p"]));
    assert!(checked("p - r", units, &[], &["r"]));
    assert!(!run("p - r", &[("p", 1.0, "mW"), ("r", 2.0, "mW")], &[]));
    // Stated in a unit, the operand is in it, whatever the run gives.
    assert!(checked(
        "to(p, \"dBm\") - to(r, \"dBm\")",
        units,
        &[],
        &["p", "r"]
    ));
    // A gain typed in V/V that a file states in dB: a difference at the
    // run alone.
    let gains = &[("g", "V/V"), ("h", "V/V")];
    assert!(!checked("to(g - h, \"dB\")", gains, &[], &[]));
    assert!(run(
        "to(g - h, \"dB\")",
        &[("g", 40.0, "dB"), ("h", 38.0, "dB")],
        &[]
    ));
    // A sum by its right operand where its left may be in another unit.
    let sum = &[("g", "dB"), ("a", "dBV"), ("b", "dBV")];
    assert!(checked("g + (a - b)", sum, &[], &[]));
    assert!(!checked("g + (a - b)", sum, &[], &["g"]));
    assert!(checked("(a - b) + g", sum, &[], &["g"]));
}

#[test]
fn a_check_finds_one_only_where_the_run_does() {
    // Each expression, with its names' values in their typed units, at a
    // check and at a run: certain only where found.
    let names: &[(&str, f64, &str)] = &[
        ("a", 0.0, "dBV"),
        ("b", -6.0, "dBV"),
        ("g", 40.0, "dB"),
        ("h", -3.0, "dB"),
        ("s", 0.02, "dB/K"),
        ("t", 100.0, "K"),
        ("x", 100.0, "1"),
        ("v", 1.0, "V"),
    ];
    let texts = [
        "a - b",
        "g - h",
        "a - v",
        "g + h",
        "g + (a - b)",
        "(a - b) + g",
        "-(a - b)",
        "abs(g - h)",
        "to(a - b, \"dB\")",
        "to(g, \"V/V\")",
        "2 * (a - b)",
        "(a - b) / 4",
        "s * t",
        "20 * log10(x) * q(\"1 dB\")",
        "max(g, a - b)",
        "max(h, a - b)",
        "min(g, a - b)",
        "max(a - b, g - h)",
        "min(a - b, g - h)",
        "a - h",
        "abs(max(g - h, a - b)) * 3",
    ];
    let units: Vec<(&str, &str)> = names.iter().map(|(name, _, unit)| (*name, *unit)).collect();
    for text in texts {
        for differences in [&[][..], &["g"][..], &["h"][..], &["g", "h"][..]] {
            let at_check = checked(text, &units, differences, &[]);
            let at_run = run(text, names, differences);
            assert!(
                !at_check || at_run,
                "{text} with {differences:?}: certain at a check, but not found at the run"
            );
        }
    }
}

#[test]
fn min_and_max_carry_a_difference_that_they_convert_into_a_linear_unit() {
    // The call is in its first argument's unit, V/V, and gives the
    // difference, 2 dB, converted: the run reads it as the difference, its
    // own value in dB, whichever argument comes first.
    let differs = "q(\"12 dBV\") - q(\"10 dBV\")";
    for text in [
        format!("min(q(\"4 V/V\"), {differs})"),
        format!("min({differs}, q(\"4 V/V\"))"),
        format!("max(q(\"1 V/V\"), {differs})"),
        format!("+min(q(\"4 V/V\"), {differs})"),
        format!("max(q(\"1 V/V\"), min(q(\"4 V/V\"), {differs}))"),
    ] {
        let found = own(&text, &[], &[]).unwrap_or_else(|| panic!("{text}: none"));
        assert_eq!((found.value, found.unit.as_str()), (2.0, "dB"), "{text}");
        assert_eq!(converted_of(&text, &[]), None, "{text}");
        // The check, where one argument isn't one, leaves it to the run.
        assert!(!checked(&text, &[], &[], &[]), "{text}");
    }
    // The gain chosen, it is none.
    assert_eq!(
        own(&format!("max(q(\"4 V/V\"), {differs})"), &[], &[]),
        None
    );
    assert_eq!(
        own(&format!("min({differs}, q(\"1 V/V\"))"), &[], &[]),
        None
    );
    // Stated in dB again, it is one; stated in V/V, its writer reads it as
    // a gain.
    let restated = own(
        &format!("to(min(q(\"4 V/V\"), {differs}), \"dB\")"),
        &[],
        &[],
    )
    .expect("a difference");
    assert_eq!(restated.unit, "dB");
    assert!((restated.value - 2.0).abs() < 1e-12);
    assert_eq!(
        own(
            &format!("to(min(q(\"4 V/V\"), {differs}), \"V/V\")"),
            &[],
            &[]
        ),
        None
    );
    assert_eq!(
        converted_of(
            &format!("to(min(q(\"4 V/V\"), {differs}), \"V/V\") * 2"),
            &[]
        ),
        None
    );
    // An operation that reads it as a value of V/V, as a gain, is refused.
    for text in [
        format!("2 * min(q(\"4 V/V\"), {differs})"),
        format!("min(q(\"4 V/V\"), {differs}) + q(\"1 V/V\")"),
        format!("abs(min(q(\"4 V/V\"), {differs}))"),
        format!("-max(q(\"1 V/V\"), {differs})"),
    ] {
        let why = converted_of(&text, &[]).unwrap_or_else(|| panic!("{text}: accepted"));
        assert!(
            why.contains("gives a difference of levels, in dB, in V/V, its first argument's unit"),
            "{text}: {why}"
        );
    }
    // Of a gain chosen, nothing is refused.
    assert_eq!(
        converted_of(&format!("2 * max(q(\"4 V/V\"), {differs})"), &[]),
        None
    );
}
