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
fn a_span_ends_past_its_last_character() {
    let span = span("ab\nµc d\n", &(3..6));
    assert_eq!(
        (span.line, span.column, span.end_line, span.end_column),
        (2, 1, 2, 3)
    );
}
