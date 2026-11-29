// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Diagnostics: what fails, and where in the text: in reading, typing or
//! evaluating a formula, and in whatever else a front end checks of its file.

use std::fmt::Write;

use crate::tree::Span;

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

    /// The diagnostic in the variant that the caller calls `name`.
    pub fn in_variant(mut self, name: &str) -> Diagnostic {
        self.variants = vec![name.to_string()];
        self
    }

    /// `diagnostics` of several variants, those of one range and message as
    /// one, which holds in each of their variants, in the order of the text.
    pub fn merge(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
        let mut merged: Vec<Diagnostic> = Vec::new();
        for diagnostic in diagnostics {
            match merged
                .iter_mut()
                .find(|m| m.range == diagnostic.range && m.message == diagnostic.message)
            {
                Some(m) => {
                    for variant in diagnostic.variants {
                        if !m.variants.contains(&variant) {
                            m.variants.push(variant);
                        }
                    }
                }
                None => merged.push(diagnostic),
            }
        }
        merged.sort_by_key(|d| (d.range.start, d.range.end));
        merged
    }

    /// The diagnostic as a reader sees it: `path:line:column: message`, its
    /// variants after the message, then the line of `text` where it starts,
    /// with carets under its range there, as `file_format::render` writes it.
    /// Lines and columns count from 1, and columns in characters.
    pub fn render(&self, path: &str, text: &str) -> String {
        let mut message = self.message.clone();
        if !self.variants.is_empty() {
            let _ = write!(message, " (in {})", self.variants.join(", "));
        }
        let range = self.range.start as usize..self.range.end as usize;
        file_format::render(path, text, range, &message)
    }
}
