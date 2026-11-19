//! Diagnostics: what fails, in which file, and where in it.

use std::fmt::Write;

use crate::model::Place;

/// The file that a diagnostic is of: a check reads a bench and a spec.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum File {
    /// The bench file.
    Bench,
    /// The spec file.
    Spec,
}

/// Where a diagnostic stands: the line and the column, from 1, the column in
/// characters, where it starts, and its range in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct At {
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1, in characters.
    pub column: u32,
    /// Where it starts, in bytes.
    pub start: u32,
    /// Where it ends, in bytes.
    pub end: u32,
}

impl At {
    /// Where `place` stands, if the model was read from a file.
    pub fn of(place: &Place) -> Option<At> {
        (place.line > 0).then_some(At {
            line: place.line,
            column: place.column,
            start: place.start,
            end: place.end,
        })
    }

    /// The model's place of it.
    pub(crate) fn place(self) -> Place {
        Place {
            line: self.line,
            column: self.column,
            start: self.start,
            end: self.end,
            ..Default::default()
        }
    }
}

/// Where a drawing's place stands (`file_drawing`), and back.
impl From<file_drawing::At> for At {
    fn from(at: file_drawing::At) -> At {
        At {
            line: at.line,
            column: at.column,
            start: at.start,
            end: at.end,
        }
    }
}

impl From<At> for file_drawing::At {
    fn from(at: At) -> file_drawing::At {
        file_drawing::At {
            line: at.line,
            column: at.column,
            start: at.start,
            end: at.end,
        }
    }
}

/// A failure, in a file, at a place in it where the model was read from one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The file that it is of.
    pub file: File,
    /// Where it stands; none in a model that no file was read into.
    pub at: Option<At>,
    /// What fails, and what to write instead.
    pub message: String,
}

impl Diagnostic {
    pub(crate) fn new(file: File, at: Option<At>, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            file,
            at,
            message: message.into(),
        }
    }

    /// The diagnostic as a reader sees it: `path:line:column: message`, then
    /// the line of `text`, the file's, where it starts, with carets under
    /// its range there; `path: message` where it has no place.
    pub fn render(&self, path: &str, text: &str) -> String {
        let Some(at) = self.at else {
            return format!("{path}: {}\n", self.message);
        };
        let mut out = format!("{path}:{}:{}: {}\n", at.line, at.column, self.message);
        // Any range is rendered, on the characters' boundaries around it.
        let start = floor(text, at.start as usize);
        let end = ceil(text, (at.end as usize).max(start));
        let line_start = text[..start].rfind(['\n', '\r']).map_or(0, |i| i + 1);
        let line_end = text[start..]
            .find(['\n', '\r'])
            .map_or(text.len(), |i| start + i);
        let line = &text[line_start..line_end];
        let _ = writeln!(out, "{line}");
        let column = text[line_start..start].chars().count();
        let width = text[start..end.min(line_end)].chars().count().max(1);
        let _ = writeln!(out, "{}{}", " ".repeat(column), "^".repeat(width));
        out
    }
}

/// The boundary of a character at `index` in `text`, or the nearest
/// before it, within the text.
fn floor(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// The boundary of a character at `index` in `text`, or the nearest after
/// it, within the text.
fn ceil(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while !text.is_char_boundary(index) {
        index += 1;
    }
    index
}

/// Where each line of a text starts, which a place's line and column count
/// from: after `\n`, `\r\n` and a `\r` alone, as Ruff's lexer ends lines and
/// `quantity_from_python`'s locations count them.
pub(crate) struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    pub(crate) fn new(text: &'a str) -> Lines<'a> {
        let mut starts = vec![0];
        let bytes = text.as_bytes();
        for (i, byte) in bytes.iter().enumerate() {
            let ends = match byte {
                b'\n' => true,
                b'\r' => bytes.get(i + 1) != Some(&b'\n'),
                _ => false,
            };
            if ends {
                starts.push(i + 1);
            }
        }
        Lines { text, starts }
    }

    /// Where the range from `start` to `end`, in bytes, stands.
    pub(crate) fn at(&self, start: usize, end: usize) -> At {
        let start = start.min(self.text.len());
        let line = self.starts.partition_point(|&s| s <= start);
        let line_start = self.starts[line - 1];
        let column = self
            .text
            .get(line_start..start)
            .map_or(0, |s| s.chars().count());
        At {
            line: to_u32(line),
            column: to_u32(column + 1),
            start: to_u32(start),
            end: to_u32(end.max(start)),
        }
    }
}

pub(crate) fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// `items` joined for a message: "a", "a and b", "a, b and c".
pub(crate) fn listed<S: AsRef<str>>(items: &[S]) -> String {
    match items {
        [] => "none".to_string(),
        [one] => one.as_ref().to_string(),
        [rest @ .., last] => format!(
            "{} and {}",
            rest.iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(", "),
            last.as_ref()
        ),
    }
}
