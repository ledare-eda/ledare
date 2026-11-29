// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where a host's record or an error stands in the script: the call that
//! made it, and the calls of the script's own functions that made that call.

use std::ops::Range;

use starlark::codemap::FileSpan;
use starlark::eval::CallStack;

/// A place in the script, as byte ranges of its text: the call, and its
/// callers, the innermost first; none for a call at the top level, or in a
/// `for` or an `if` there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The call.
    pub call: Range<usize>,
    /// The calls of the script's own functions that made it, the innermost
    /// first.
    pub callers: Vec<Range<usize>>,
}

/// The bytes of the script that `span` covers.
fn range(span: &FileSpan) -> Range<usize> {
    span.span.begin().get() as usize..span.span.end().get() as usize
}

impl Place {
    /// Where it stands in the text, then its callers', each by its first
    /// byte and its end, by which places are ordered.
    fn key(&self) -> (usize, usize, Vec<(usize, usize)>) {
        let at = |range: &Range<usize>| (range.start, range.end);
        (
            self.call.start,
            self.call.end,
            self.callers.iter().map(at).collect(),
        )
    }

    /// The place of a word's call, from the evaluator's stack as the word
    /// runs: its top frame is the word's own, located at its call, and the
    /// frames below it, but the module's, are the calls that made it. A
    /// frame without a location, a call from a function of Starlark's in
    /// Rust, is passed over, so that the place is the call that holds it.
    pub fn of_call(stack: &CallStack) -> Place {
        let mut located = stack
            .frames
            .iter()
            .rev()
            .filter_map(|frame| frame.location.as_ref())
            .map(range);
        let call = located.next().unwrap_or(0..0);
        Place {
            call,
            callers: located.collect(),
        }
    }

    /// The place of an error that the crate raised, or `None` where it has
    /// none: its span, and the calls of its stack below it. The stack's top
    /// frame is the failing function's own where a function failed, located
    /// at the span itself, which is no caller.
    pub fn of_error(error: &starlark::Error) -> Option<Place> {
        let call = range(error.span()?);
        let mut callers: Vec<Range<usize>> = error
            .call_stack()
            .frames
            .iter()
            .rev()
            .filter_map(|frame| frame.location.as_ref())
            .map(range)
            .collect();
        if callers.first() == Some(&call) {
            callers.remove(0);
        }
        Some(Place { call, callers })
    }

    /// The place at the end of `text`.
    pub fn end(text: &str) -> Place {
        Place {
            call: text.len()..text.len(),
            callers: Vec::new(),
        }
    }
}

/// Places are ordered as they stand in the text, a call by its first byte,
/// then its end, then its callers, as a host orders what it refuses, the
/// rules of a call tree of subcells among it (the crate `cuts`).
impl Ord for Place {
    fn cmp(&self, other: &Place) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

impl PartialOrd for Place {
    fn partial_cmp(&self, other: &Place) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The line, from 1, and the column, from 1 in characters, of the byte
/// `offset` of `text`.
pub fn line_and_column(text: &str, offset: usize) -> (u32, u32) {
    let offset = offset.min(text.len());
    let line_start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let line = text[..offset].matches('\n').count() + 1;
    let column = text[line_start..offset].chars().count() + 1;
    (line as u32, column as u32)
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
