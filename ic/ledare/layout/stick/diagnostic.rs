//! Diagnostics: what fails, and where in the text.

use std::fmt::Write;

use crate::document::Span;

/// A failure at a place in the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Where it stands.
    pub range: Span,
    /// What fails.
    pub message: String,
    /// The variants that it holds in, by their callers' names; empty for one
    /// of reading, which holds in every variant.
    pub variants: Vec<String>,
}

impl Diagnostic {
    /// A diagnostic of reading at `range`.
    pub fn new(range: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            range,
            message: message.into(),
            variants: Vec::new(),
        }
    }

    /// The diagnostic as a reader sees it: `path:line:column: message`, then
    /// the line of `text` where it starts, with carets under its range there.
    /// Lines and columns count from 1, and columns in characters.
    pub fn render(&self, path: &str, text: &str) -> String {
        let start = (self.range.start as usize).min(text.len());
        let end = (self.range.end as usize).clamp(start, text.len());
        let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let line_number = text[..start].matches('\n').count() + 1;
        let column = text[line_start..start].chars().count() + 1;
        let mut out = format!("{path}:{line_number}:{column}: {}", self.message);
        if !self.variants.is_empty() {
            let _ = write!(out, " (in {})", self.variants.join(", "));
        }
        out.push('\n');
        let line = &text[line_start..line_end];
        out.push_str(line);
        out.push('\n');
        let width = text[start..end.min(line_end)].chars().count().max(1);
        out.push_str(&" ".repeat(column - 1));
        out.push_str(&"^".repeat(width));
        out.push('\n');
        out
    }
}
