// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An error of a script, at its place, as a host reports it.

use std::ops::Range;

use crate::place::Place;

/// An error of a script: the range of the text where it stands, its message,
/// and the calls of the script's own functions that made the call that
/// failed, the innermost first. The step bound's error has no range: the
/// crate raises it with no place ("The bounds").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Where it stands, bytes of the script's text, or `None` for an error
    /// of the whole run.
    pub range: Option<Range<usize>>,
    /// What fails, in the host's words or the crate's.
    pub message: String,
    /// The calls that made the failing call, the innermost first.
    pub callers: Vec<Range<usize>>,
}

impl Diagnostic {
    /// An error at `place`.
    pub fn at(place: &Place, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            range: Some(place.call.clone()),
            message: message.into(),
            callers: place.callers.clone(),
        }
    }

    /// An error of the whole run, at no place.
    pub fn nowhere(message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            range: None,
            message: message.into(),
            callers: Vec::new(),
        }
    }

    /// The error as the host prints it, for the script `text` that `path`
    /// names: `path:line:column:`, the message, the line and carets under
    /// the range, then each caller's place, line and carets with the message
    /// `called here` (`file_format::render`); or `path:` and the message where
    /// the error has no place.
    pub fn render(&self, path: &str, text: &str) -> String {
        let Some(range) = &self.range else {
            return format!("{path}: {}\n", self.message);
        };
        let mut out = file_format::render(path, text, range.clone(), &self.message);
        for caller in &self.callers {
            out.push_str(&file_format::render(
                path,
                text,
                caller.clone(),
                "called here",
            ));
        }
        out
    }
}

#[cfg(test)]
#[path = "diagnostic_tests.rs"]
mod tests;
