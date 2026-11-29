// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn lines_and_columns_count_characters_from_1() {
    let text = "ab\nµc d\n";
    assert_eq!(line_and_column(text, 0), (1, 1));
    assert_eq!(line_and_column(text, 3), (2, 1));
    // `µ` is two bytes and one character.
    assert_eq!(line_and_column(text, 6), (2, 3));
    assert_eq!(line_and_column(text, text.len()), (3, 1));
}

#[test]
fn the_end_is_past_the_last_byte() {
    assert_eq!(
        Place::end("ab\nµ"),
        Place {
            call: 5..5,
            callers: Vec::new()
        }
    );
}
