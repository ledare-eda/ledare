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

/// The connectivity of `text`, a drawing whose lines end at `\n`, its
/// elements' pins named by `pins`; or why it is refused, at the parser's
/// line and column, from 1, or 0 for its first character: past
/// [`MOST_CELLS`], before it is parsed, or where its parser stops.
fn parse(text: &str, pins: &PinNames) -> Result<Connectivity, (usize, usize, String)> {
    let width = text.split('\n').map(str::len).max().unwrap_or(0);
    let height = text.split('\n').count();
    let cells = width.saturating_mul(height);
    if cells > MOST_CELLS {
        return Err((
            0,
            0,
            format!(
                "a drawing is at most {MOST_CELLS} cells, its widest line's width times its lines, and this is {width} by {height}: draw it smaller"
            ),
        ));
    }
    schematic_parser::parse(text, pins).map_err(|error| {
        (
            error.line,
            error.column,
            format!("the drawing doesn't parse: {}", error.message),
        )
    })
}

impl Drawing<'_> {
    /// The connectivity of the drawing, its elements' pins named by `pins`;
    /// or why it is refused: past [`MOST_CELLS`], before it is parsed, at
    /// its first character, or where its parser stops.
    pub fn parse(&self, pins: &PinNames) -> Result<Connectivity, Refusal> {
        // The parser reads lines that `\n` ends: a file's `\r\n` and `\r`
        // end them too, and places map back to the text as it is written.
        parse(&lines(self.text), pins).map_err(|(line, column, message)| Refusal {
            at: self.at(line, column, 1),
            message,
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

/// Drawings of one file that make one drawing together, as a drawn
/// schematic's sheets (proposals/done/schematic_format.md, "The drawing"): their
/// texts joined in order, each on lines of its own, and an empty line
/// between two, so that nothing of one touches another; parsed as one, so
/// that a net's label names one net across them; and each of the parser's
/// places mapped back to the drawing that holds it.
#[derive(Clone, Debug)]
pub struct Sheets<'a> {
    drawings: Vec<Drawing<'a>>,
    /// The joined text, its lines ending at `\n`.
    text: String,
    /// The line, from 1, of the joined text that each drawing's first is,
    /// and the number of its lines.
    lines: Vec<(usize, usize)>,
}

impl<'a> Sheets<'a> {
    /// The drawings `drawings` joined, in their order.
    pub fn new(drawings: Vec<Drawing<'a>>) -> Sheets<'a> {
        let mut text = String::new();
        let mut placed = Vec::new();
        let mut line = 1;
        for (index, drawing) in drawings.iter().enumerate() {
            if index > 0 {
                // The first ends the last line of the drawing before; the
                // second is the empty line between.
                text.push_str("\n\n");
            }
            let own = lines(drawing.text);
            let count = own.matches('\n').count() + 1;
            text.push_str(&own);
            placed.push((line, count));
            line += count + 1;
        }
        Sheets {
            drawings,
            text,
            lines: placed,
        }
    }

    /// The joined text, its lines ending at `\n`, as the parser reads it.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The connectivity of the joined drawing, its elements' pins named by
    /// `pins`; or why it is refused, as [`Drawing::parse`] refuses one, at
    /// its place in the drawing that holds it.
    pub fn parse(&self, pins: &PinNames) -> Result<Connectivity, Refusal> {
        parse(&self.text, pins).map_err(|(line, column, message)| Refusal {
            at: self.at(line, column, 1),
            message,
        })
    }

    /// Where `element`'s name stands in the file.
    pub fn element(&self, element: &Element) -> Option<At> {
        self.at(element.line, element.column, element.name.len())
    }

    /// The index of the drawing that holds the joined text's `line`, from 1,
    /// and that line's number among its own; none for an empty line between
    /// two.
    pub fn drawing_of(&self, line: usize) -> Option<(usize, usize)> {
        self.lines
            .iter()
            .enumerate()
            .find(|(_, (first, count))| (*first..first + count).contains(&line))
            .map(|(index, (first, _))| (index, line - first + 1))
    }

    /// Where the joined text's `line` and `column`, from 1, the column in
    /// characters, as the parser counts both, stand in the file, for
    /// `length` characters, as [`Drawing::at`] places them in the drawing
    /// that holds them; the first drawing's first character where the
    /// parser gives no place, 0, and none on an empty line between two.
    pub fn at(&self, line: usize, column: usize, length: usize) -> Option<At> {
        if line == 0 {
            return self.drawings.first()?.at(0, 0, length);
        }
        let (index, own) = self.drawing_of(line)?;
        self.drawings[index].at(own, column, length)
    }
}
