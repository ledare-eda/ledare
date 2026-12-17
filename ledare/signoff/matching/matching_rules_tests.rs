// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The copy of matching_rules.py held to its words; matching_rules_test.py
//! holds its rules, levels met and names to the Python's own.

use super::*;

fn name(text: &str) -> String {
    normal_name(text)
}

#[test]
fn members_are_in_the_order_of_their_letters_and_ascii_numbers() {
    assert_eq!(name("M10+M9"), "M9+M10");
    assert_eq!(name("X1/X3/M2+M1"), "X1/X3/M1+M2");
    // Text before numbers, numbers by numeric value.
    assert_eq!(name("10+M+9+010"), "M+9+010+10");
    // Non-ASCII digits and superscripts are plain text, not numbers.
    assert_eq!(name("M٣+M9"), "M9+M٣");
    assert_eq!(name("2+٣"), "٣+2");
    assert_eq!(name("M1٣+M2"), "M1٣+M2");
    assert_eq!(name("M1+²"), "M1+²");
    assert_eq!(name("³+²"), "²+³");
    assert_eq!(name("a²+b³"), "a²+b³");
    // Names that number alike in the order of their bytes, in either
    // order.
    assert_eq!(name("M01+M1"), "M01+M1");
    assert_eq!(name("M1+M01"), "M01+M1");
    // No 4300-digit cap: arbitrarily long ASCII numbers sort by value.
    let long = format!("M{}", "1".repeat(4301));
    assert_eq!(name(&format!("{long}+M2")), format!("M2+{long}"));
}

#[test]
fn non_ascii_utf8_sorts_by_scalar_value() {
    assert_eq!(name("Mα+M1"), "M1+Mα");
    assert_eq!(name("M\u{1f600}+Mα"), "Mα+M\u{1f600}");
}

#[test]
fn the_level_met() {
    let all = |level: usize| -> Vec<(&str, bool)> {
        level_rules(level).into_iter().map(|r| (r, true)).collect()
    };
    assert_eq!(meets(&all(1), "moderate", &[]), "moderate");
    let mut short = all(1);
    short.retain(|(r, _)| *r != "end_dummies");
    short.push(("end_dummies", false));
    assert_eq!(meets(&short, "moderate", &[]), "minimal");
    assert_eq!(meets(&short, "moderate", &["end_dummies"]), "moderate");
    let mut without = all(0);
    without.retain(|(r, _)| *r != "same_well");
    assert_eq!(
        meets(&without, "minimal without same well", &[]),
        "minimal without same well"
    );
    assert_eq!(meets(&[("x", true)], "custom", &[]), "custom");
    assert_eq!(meets(&[("x", false)], "custom", &[]), "none");
}

#[test]
fn figures_and_lists_in_words() {
    assert_eq!(three_digits(4.6412), "4.64");
    assert_eq!(three_digits(0.5), "0.5");
    assert_eq!(three_digits(160.2), "160");
    assert_eq!(three_digits(0.0), "0");
    assert_eq!(three_digits(f64::NEG_INFINITY), "-inf");
    assert_eq!(in_words(&["a", "b", "c"]), "a, b and c");
    assert_eq!(in_words::<&str>(&[]), "");
}
