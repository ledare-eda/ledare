// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Prose: a doc's or a reason's string written as a `"""` block, wrapped to
//! the lines' width, by the user's decision of 2026-11-19
//! (docs/bench_format.md, "Formatting"; decisions/specs.md, "A long prose
//! string is printed as a `"""` block, ..."). The prose strings are an
//! entry's `doc` and a spec's reasons, `no_dc_state`, `no_activity` and
//! `no_steering`; nothing else is, neither a name, a net, a label nor a
//! unit.
//!
//! The rule is the crate `prose_blocks`'s (ledare/file_format/prose), which
//! Stick's `why` follows too: how a block reads, which strings are
//! wrap-safe, and a block's lines. This module lays a block out at the
//! format's [`WIDTH`] and [`INDENT`], and words the reader's refusals.

use prose_blocks::{IS, Lines};

use crate::print::{INDENT, WIDTH};

#[cfg(test)]
pub(crate) use prose_blocks::untidy;
pub(crate) use prose_blocks::{read, wrap_safe};

/// The lines that a block is laid out to.
const LINES: Lines = Lines {
    width: WIDTH,
    step: INDENT,
};

/// `value`'s block at `indent`, after `prefix`, `doc = `, and before
/// `suffix`, `,`, as [`Lines::block`] lays it out at [`WIDTH`], its text
/// one [`INDENT`] deeper. Of a `value` that is [`wrap_safe`].
pub(crate) fn block(value: &str, indent: &str, prefix: &str, suffix: &str) -> Vec<String> {
    LINES.block(value, indent, prefix, suffix)
}

/// What `what`, a string that isn't prose, a name, a net, a label or a
/// unit, is refused with where it is written triple-quoted.
pub(crate) fn not_prose(what: &str) -> String {
    format!(
        "{what} is a string, as \"...\": {IS}, which only a doc and a reason are, no_dc_state, no_activity and no_steering"
    )
}

/// What `what`, a doc or a reason, is refused with where it is written raw
/// and triple-quoted.
pub(crate) fn raw(what: &str) -> String {
    format!(
        "{what} is prose, which r\"\"\"...\"\"\" doesn't write: write \"\"\"...\"\"\", which {IS}, or \"...\", whose whitespace is exact"
    )
}

/// What `what`, a doc or a reason, written as a block, is refused with
/// where it holds `\`.
pub(crate) fn escaped(what: &str) -> String {
    format!(
        "a block of prose holds no `\\`, which a string reads as an escape: write {what} as \"...\", whose escapes are exact"
    )
}
