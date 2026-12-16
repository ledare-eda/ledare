// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_name_is_an_identifier() {
    for name in ["M1", "_x", "a_b_9", "Z"] {
        assert!(is_name(name), "{name:?}");
    }
    for name in ["", "1M", "M-1", "M.d", "d[3]", "M 1", "é", "M1é"] {
        assert!(!is_name(name), "{name:?}");
    }
}

#[test]
fn a_module_name_starts_with_a_letter() {
    assert!(is_module_name("inverter_0123abcd"));
    assert!(!is_module_name("_chain"));
    assert!(!is_module_name("9ota"));
    assert!(!is_module_name(""));
}

#[test]
fn a_net_name_may_hold_dots_and_brackets() {
    for name in ["M1.d", "d[3]", "_n", "a.b[0].c"] {
        assert!(is_net_name(name), "{name:?}");
    }
    for name in [".d", "[3]", "a-b", "", "a b"] {
        assert!(!is_net_name(name), "{name:?}");
    }
}

#[test]
fn the_end_is_also_before_a_final_newline() {
    // As Python's `$` matches.
    for check in [is_name, is_module_name, is_net_name] {
        assert!(check("M1\n"));
        assert!(!check("M1\n\n"));
        assert!(!check("M\n1"));
        assert!(!check("\n"));
        assert!(!check("M1\r\n"));
    }
}

#[test]
fn names_in_their_natural_order() {
    let mut names = vec!["M10", "M9", "X1/X2/M3", "X1/M3", "a", "M", "M01b", "M1a"];
    names.sort_by_cached_key(|n| natural(n));
    assert_eq!(
        names,
        ["M", "M1a", "M01b", "M9", "M10", "X1/M3", "X1/X2/M3", "a"]
    );
    // Letters before numbers at the same place, as Python's (-1, text)
    // before (n, ""), and a number by its value.
    assert!(natural("a") < natural("1a"));
    assert!(natural("M1") < natural("Ma"));
    assert_eq!(natural("M007"), natural("M7"));
}

#[test]
fn a_group_s_members_in_one_order() {
    assert_eq!(
        in_order(&["M10", "M9", "Ma2", "M7", "M007", "Mb"]),
        ["M007", "M7", "M9", "M10", "Ma2", "Mb"]
    );
    // Names that number alike in the order of their bytes, whatever the
    // order that they come in.
    assert_eq!(in_order(&["M007", "M7"]), in_order(&["M7", "M007"]));
    assert_eq!(in_order(&["M01", "M1"]), ["M01", "M1"]);
    // Long ASCII digit runs have no 4300-digit cap, as Python's int has,
    // and non-ASCII digits and superscripts are plain text, not numbers.
    let long = |digit: char| format!("M{}", digit.to_string().repeat(4301));
    let (zeros, ones) = (long('0'), long('1'));
    assert_eq!(
        in_order(&[ones.as_str(), "M2", zeros.as_str()]),
        [zeros.as_str(), "M2", ones.as_str()]
    );
    assert_eq!(in_order(&["M2", "M1\u{b2}2"]), ["M1\u{b2}2", "M2"]);
    assert_eq!(
        in_order(&["M\u{663}", "M2", "M\u{b9}\u{b2}"]),
        ["M2", "M\u{b9}\u{b2}", "M\u{663}"]
    );
    assert_eq!(in_order(&["M\u{663}", "M9"]), ["M9", "M\u{663}"]);
}
