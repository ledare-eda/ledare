// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A message at its place in a text, as a reader sees it.

use std::ops::Range;

/// `message` at `range` of `text`, bytes of it, which the file at `path`
/// holds: `path:line:column: message`, then the line of `text` where the range
/// starts, with carets under the range there, at least one. Lines and columns
/// count from 1, and columns in characters. A range beyond the text is taken
/// as its end.
pub fn render(path: &str, text: &str, range: Range<usize>, message: &str) -> String {
    let start = range.start.min(text.len());
    let end = range.end.clamp(start, text.len());
    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let line_end = text[start..].find('\n').map_or(text.len(), |i| start + i);
    let line_number = text[..start].matches('\n').count() + 1;
    let column = text[line_start..start].chars().count() + 1;
    let mut out = format!("{path}:{line_number}:{column}: {message}\n");
    out.push_str(&text[line_start..line_end]);
    out.push('\n');
    let width = text[start..end.min(line_end)].chars().count().max(1);
    out.push_str(&" ".repeat(column - 1));
    out.push_str(&"^".repeat(width));
    out.push('\n');
    out
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
