//! A drawing's text where it stands in its file: parsed, bounded, and the
//! parser's places as places in the file.

use schematic_parser::{Connectivity, Element, PinNames};

/// The most cells that a drawing's grid holds, its widest line's width
/// times its lines, refused before its parser allocates eight connection
/// points a cell: a fixture's drawing is a thousand cells or so, the OTA's
/// 54 by 11.
pub const MOST_CELLS: usize = 100_000;

/// Where something stands in a file: the line and the column, from 1, the
/// column in characters, where it starts, and its range in bytes.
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

/// Why a drawing is refused, and where in its file; nowhere where its
/// drawing has no place, as a model's that no file was read into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// Where it stands.
    pub at: Option<At>,
    /// What fails, and what to write instead.
    pub message: String,
}

/// `text` with its lines ending at `\n`, as the parser reads them: a
/// file's `\r\n` and `\r` alone end them too.
pub fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// A drawing's text as its file writes it, between its quotes, and where
/// that text starts: its first character's line and column, and its range
/// in bytes, `start` its first character's. `place` is none where no file
/// was read, and then nothing of it has a place.
#[derive(Clone, Copy, Debug)]
pub struct Drawing<'a> {
    /// The text, its lines ending as written.
    pub text: &'a str,
    /// Where it stands in its file.
    pub place: Option<At>,
}

impl Drawing<'_> {
    /// The connectivity of the drawing, its elements' pins named by `pins`;
    /// or why it is refused: past [`MOST_CELLS`], before it is parsed, at
    /// its first character, or where its parser stops.
    pub fn parse(&self, pins: &PinNames) -> Result<Connectivity, Refusal> {
        // The parser reads lines that `\n` ends: a file's `\r\n` and `\r`
        // end them too, and places map back to the text as it is written.
        let text = lines(self.text);
        let width = text.split('\n').map(str::len).max().unwrap_or(0);
        let height = text.split('\n').count();
        let cells = width.saturating_mul(height);
        if cells > MOST_CELLS {
            return Err(Refusal {
                at: self.at(0, 0, 1),
                message: format!(
                    "a drawing is at most {MOST_CELLS} cells, its widest line's width times its lines, and this is {width} by {height}: draw it smaller"
                ),
            });
        }
        schematic_parser::parse(&text, pins).map_err(|error| Refusal {
            at: self.at(error.line, error.column, 1),
            message: format!("the drawing doesn't parse: {}", error.message),
        })
    }

    /// Where `element`'s name stands in the file.
    pub fn element(&self, element: &Element) -> Option<At> {
        self.at(element.line, element.column, element.name.len())
    }

    /// Where the drawing's `line` and `column`, from 1, the column in
    /// characters, as its parser counts both, stand in its file, for
    /// `length` characters; its first character where the parser gives no
    /// place, 0. The drawing's lines end at `\n`, `\r\n` and a `\r` alone,
    /// as the parser reads them once they are `\n`, and every range stands
    /// on characters' boundaries.
    pub fn at(&self, line: usize, column: usize, length: usize) -> Option<At> {
        let place = self.place?;
        let text = self.text;
        let char_end = |from: usize, count: usize, limit: usize| {
            text[from..limit]
                .char_indices()
                .nth(count)
                .map_or(limit, |(offset, _)| from + offset)
        };
        if line == 0 {
            let end = char_end(0, 1, text.len());
            return Some(At {
                end: place.start + to_u32(end.max(1)),
                ..place
            });
        }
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
        let line_start = starts.get(line - 1).copied().unwrap_or(text.len());
        let line_end = text[line_start..]
            .find(['\r', '\n'])
            .map_or(text.len(), |end| line_start + end);
        let start = char_end(line_start, column.saturating_sub(1), line_end);
        let end = char_end(start, length.max(1), line_end).max(start);
        Some(At {
            line: place.line + to_u32(line) - 1,
            column: if line == 1 {
                (place.column + to_u32(column)).saturating_sub(1)
            } else {
                to_u32(column)
            },
            start: place.start + to_u32(start),
            end: place.start + to_u32(end),
        })
    }
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
