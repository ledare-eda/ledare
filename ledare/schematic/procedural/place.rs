// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A place as the declarations hold it: the host's place
//! (`procedural_host::Place`) in lines and columns of the script's text.

use std::ops::Range;

use declarations_rust_proto::ledare::procedural as proto;
use procedural_host::{Place, line_and_column};

/// `place` as the declarations hold it, in lines and columns of `text`.
pub(crate) fn to_proto(place: &Place, text: &str) -> proto::Place {
    proto::Place {
        call: buffa::MessageField::some(span(text, &place.call)),
        callers: place
            .callers
            .iter()
            .map(|caller| span(text, caller))
            .collect(),
        ..Default::default()
    }
}

/// `range` of `text` as a span: lines and columns from 1, columns in
/// characters, the end past its last character.
pub(crate) fn span(text: &str, range: &Range<usize>) -> proto::Span {
    let (line, column) = line_and_column(text, range.start);
    let (end_line, end_column) = line_and_column(text, range.end);
    proto::Span {
        line,
        column,
        end_line,
        end_column,
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
