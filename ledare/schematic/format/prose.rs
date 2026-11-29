// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Prose: a `.schi` file's prose strings, every `doc`, a `require`'s `why`
//! and `forward_biased`'s `why`, written as a `"""` block wrapped to the
//! lines' width where that is lossless, by the rule that benches, specs and
//! Stick share (docs/bench_format.md, "Prose"; the crate `prose_blocks`).
//! Nothing else is prose: a name, a net, a class and an edge are `"..."`
//! strings, and symbol `art` is a raw block.
//!
//! This module lays a block out at the format's width and indent, and words
//! the reader's refusals of prose.

use prose_blocks::{IS, Lines};

use crate::print::{INDENT, WIDTH};

pub(crate) use prose_blocks::{read, wrap_safe};

/// The lines that a block is laid out to.
const LINES: Lines = Lines {
    width: WIDTH,
    step: INDENT,
};

/// `value`'s block at `indent`, after `prefix`, `doc = `, and before
/// `suffix`, `,`, of a `value` that is [`wrap_safe`].
pub(crate) fn block(value: &str, indent: &str, prefix: &str, suffix: &str) -> Vec<String> {
    LINES.block(value, indent, prefix, suffix)
}

/// What `what`, a string that isn't prose, is refused with where it is
/// written triple-quoted.
pub(crate) fn not_prose(what: &str) -> String {
    format!(
        "{what} is a string literal, `\"...\"`: {IS}, which only a `doc` and a `why` are, and \
         symbol `art` is raw, r\"\"\"...\"\"\""
    )
}

/// What `what`, prose, is refused with where it is written raw and
/// triple-quoted, as symbol `art` is.
pub(crate) fn raw(what: &str) -> String {
    format!(
        "{what} is prose, which r\"\"\"...\"\"\", symbol `art`'s form, doesn't write: write \
         \"\"\"...\"\"\", which {IS}, or \"...\", whose whitespace is exact"
    )
}

/// What `what`, prose written as a block, is refused with where it holds
/// `\`.
pub(crate) fn escaped(what: &str) -> String {
    format!(
        "a block of prose holds no `\\`, which a string reads as an escape: write {what} as \
         \"...\", whose escapes are exact"
    )
}
