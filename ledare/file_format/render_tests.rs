// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `render`: lines and columns from 1, columns in characters, and
//! carets under the range on its first line.

use super::*;

const TEXT: &str = "first line\nsecond = µm(2)\nthird\n";

#[test]
fn a_range_is_shown_on_its_line() {
    assert_eq!(
        render("a/b.stk", TEXT, 11..17, "it fails"),
        "a/b.stk:2:1: it fails\nsecond = µm(2)\n^^^^^^\n"
    );
    assert_eq!(
        render("b.stk", TEXT, 6..10, "here"),
        "b.stk:1:7: here\nfirst line\n      ^^^^\n"
    );
}

#[test]
fn columns_and_carets_count_characters() {
    // `µ` is two bytes, one character: `m(2)` starts at byte 22, column 11.
    let start = TEXT.find("m(2)").unwrap();
    assert_eq!(start, 22);
    assert_eq!(
        render("f.stk", TEXT, start..start + 4, "m"),
        "f.stk:2:11: m\nsecond = µm(2)\n          ^^^^\n"
    );
    // `µm`, three bytes, is two carets.
    let start = TEXT.find('µ').unwrap();
    assert_eq!(
        render("f.stk", TEXT, start..start + 3, "µm"),
        "f.stk:2:10: µm\nsecond = µm(2)\n         ^^\n"
    );
    let text = "ä = ö\n";
    assert_eq!(
        render("g.stk", text, 5..7, "ö"),
        "g.stk:1:5: ö\nä = ö\n    ^\n"
    );
}

#[test]
fn an_empty_range_has_one_caret() {
    assert_eq!(
        render("f.stk", TEXT, 28..28, "empty"),
        "f.stk:3:2: empty\nthird\n ^\n"
    );
}

#[test]
fn a_range_over_lines_is_shown_on_its_first() {
    assert_eq!(
        render("f.stk", TEXT, 20..32, "spans"),
        "f.stk:2:10: spans\nsecond = µm(2)\n         ^^^^^\n"
    );
}

/// A range that ends before it starts.
fn reversed() -> std::ops::Range<usize> {
    std::ops::Range { start: 3, end: 1 }
}

#[test]
fn a_range_beyond_the_text_is_at_its_end() {
    assert_eq!(
        render("f.stk", TEXT, 100..200, "beyond"),
        "f.stk:4:1: beyond\n\n^\n"
    );
    assert_eq!(
        render("f.stk", "no newline", reversed(), "reversed"),
        "f.stk:1:4: reversed\nno newline\n   ^\n"
    );
}
