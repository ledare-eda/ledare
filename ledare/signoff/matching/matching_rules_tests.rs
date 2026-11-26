//! The copy of matching_rules.py held to its words; matching_reading_test.py
//! holds its rules, levels met and names to the Python's own.

use super::*;

fn name_within(text: &str, max_digits: usize) -> Result<String, String> {
    normal_name(text.as_bytes(), max_digits)
        .map(|b| String::from_utf8(b).unwrap())
        .map_err(|b| String::from_utf8(b).unwrap())
}

fn name(text: &str) -> Result<String, String> {
    name_within(text, DEFAULT_MAX_DIGITS)
}

#[test]
fn members_are_in_the_order_of_their_letters_and_numbers() {
    assert_eq!(name("M10/M9").as_deref(), Ok("M9/M10"));
    assert_eq!(name("X1/X3:M2/M1").as_deref(), Ok("X1/X3:M1/M2"));
    // A letter before a number, and a number by its value, as `int` reads
    // Unicode's digits.
    assert_eq!(name("10/M/9/010").as_deref(), Ok("M/9/10/010"));
    assert_eq!(name("M٣/M2").as_deref(), Ok("M2/M٣"));
    // Equal keys keep their order, as `sorted` does.
    assert_eq!(name("M01/M1").as_deref(), Ok("M01/M1"));
}

#[test]
fn a_part_that_int_refuses_is_its_value_error() {
    assert_eq!(
        name("M1/²").unwrap_err(),
        ("invalid literal for int() with base 10: '²'")
    );
    let long = format!("M{}", "1".repeat(4301));
    assert_eq!(
        name(&long).unwrap_err(),
        ("Exceeds the limit (4300 digits) for integer string conversion: value has 4301 \
             digits; use sys.set_int_max_str_digits() to increase the limit")
    );
    assert!(name(&format!("M{}", "1".repeat(4300))).is_ok());
    // The first member's in their order, as `sorted` keys them all first.
    assert_eq!(
        name("³/²").unwrap_err(),
        ("invalid literal for int() with base 10: '³'")
    );
    // A run with a letter in it is no number.
    assert_eq!(name("a²/b³").as_deref(), Ok("a²/b³"));
}

/// The limit is the one that Python is set to (`sys.set_int_max_str_digits`):
/// its least, 640, refuses 641 digits; 0 refuses none.
#[test]
fn the_limit_is_python_s_as_set() {
    assert!(name_within(&format!("M{}", "1".repeat(640)), 640).is_ok());
    assert_eq!(
        name_within(&format!("M{}", "1".repeat(641)), 640).unwrap_err(),
        "Exceeds the limit (640 digits) for integer string conversion: value has 641 digits; \
         use sys.set_int_max_str_digits() to increase the limit"
    );
    assert_eq!(
        name_within(&format!("M{}/M2", "1".repeat(4301)), 0).as_deref(),
        Ok(format!("M2/M{}", "1".repeat(4301)).as_str())
    );
}

#[test]
fn a_lone_surrogate_is_a_letter() {
    // "M\udc80" after "M1", as its code point is after any digit's.
    assert_eq!(
        normal_name(b"M\xed\xb2\x80/M1", DEFAULT_MAX_DIGITS),
        Ok(b"M1/M\xed\xb2\x80".to_vec())
    );
}

#[test]
fn the_level_met() {
    let all = |level: usize| -> Vec<(&str, bool)> {
        level_rules(level).into_iter().map(|r| (r, true)).collect()
    };
    assert_eq!(meets(&all(1), "moderate", &[]), "moderate");
    let mut short = all(1);
    short.retain(|(r, _)| *r != "dummies");
    short.push(("dummies", false));
    assert_eq!(meets(&short, "moderate", &[]), "minimal");
    assert_eq!(meets(&short, "moderate", &["dummies"]), "moderate");
    let mut without = all(0);
    without.retain(|(r, _)| *r != "same well");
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
