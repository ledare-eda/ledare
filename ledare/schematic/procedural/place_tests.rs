// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_span_ends_past_its_last_character() {
    let span = span("ab\nµc d\n", &(3..6));
    assert_eq!(
        (span.line, span.column, span.end_line, span.end_column),
        (2, 1, 2, 3)
    );
}

#[test]
fn a_place_holds_its_callers_innermost_first() {
    let text = "a\nbc\nd\n";
    let place = Place {
        call: 2..4,
        callers: vec![5..6, 0..1],
    };
    let proto = to_proto(&place, text);
    let at = |span: &proto::Span| (span.line, span.column);
    assert_eq!(proto.call.as_option().map(at), Some((2, 1)));
    assert_eq!(
        proto.callers.iter().map(at).collect::<Vec<_>>(),
        [(3, 1), (1, 1)]
    );
}
