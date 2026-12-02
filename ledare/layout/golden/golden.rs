// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Golden hashes of what layout code draws (golden.proto), for every golden
//! test, of what it read or drew:
//! each entry's facts and hashes (`golden`), the golden file's text
//! (`text`) and its reading (`parse`), how two files' entries differ
//! (`differences`, `tally`), a Drawing written for a diff (`dumped`), and a
//! test's run (`run`), each in the words that golden.py, which they
//! replaced, gave, so that a test's report and its files kept them.
//!
//! A message is hashed as Python's protobuf serializes it deterministically,
//! which is buffa's encoding of the messages of golden.proto and cell.proto,
//! none of which holds a map. The golden file is written in Python's text
//! format, an entry a line (`text_format.MessageToString(as_one_line=True)`),
//! and read in the forms that its writer writes alone (`parse`): its
//! fields in their order, each value as `text` spells it, between
//! whitespace and comments, as Python's `text_format.Parse` reads them.
//! Another form is refused by name, where Python may read it; a refusal
//! that Python shares is in its words and at its place (`ParseError`).
//! Two entries are equal as Python's protobuf compares them, by what
//! their fields hold and the bits of their floats (`same`).

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fmt::{self, Write as _};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use buffa::{DecodeOptions, Message};
use buffa_descriptor::{
    DescriptorPool, DynamicMessage, FieldKind, ReflectMessage, SingularKind, ValueRef,
};
use cell_rust_proto::ledare::{ExternalGds, Geometry, cell};
use golden_rust_proto::ledare::{BoxUm, Drawing, Drawn, Golden, golden};
use sha2::{Digest, Sha256};

#[cfg(test)]
#[path = "golden_tests.rs"]
mod tests;

/// Updates every golden file at once.
pub const UPDATE_ALL: &str = "bazel run //ledare/layout:golden_update";

/// What Python raised: its class's name, as a traceback ends with it, and
/// its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raised {
    pub class: &'static str,
    pub words: String,
}

impl fmt::Display for Raised {
    /// As a traceback's last line: the class alone where Python raised it
    /// of no words.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.words.is_empty() {
            return f.write_str(self.class);
        }
        write!(f, "{}: {}", self.class, self.words)
    }
}

fn raised(class: &'static str, words: impl Into<String>) -> Raised {
    Raised {
        class,
        words: words.into(),
    }
}

/// The OSError that Python raised of the system's `error` at `path`.
pub fn os_raised(error: &std::io::Error, path: &Path) -> Raised {
    let Some(code) = error.raw_os_error() else {
        return raised("OSError", error.to_string());
    };
    let words = std::io::Error::from_raw_os_error(code).to_string();
    let words = words.split(" (os error").next().unwrap_or_default();
    let class = match code {
        1 | 13 => "PermissionError",
        2 => "FileNotFoundError",
        17 => "FileExistsError",
        20 => "NotADirectoryError",
        21 => "IsADirectoryError",
        _ => "OSError",
    };
    raised(
        class,
        format!(
            "[Errno {code}] {words}: {}",
            ledare_literals::quoted(&path.to_string_lossy())
        ),
    )
}

/// What a test read or drew for one entry, by name: a Drawing, or the error
/// that kept it from being drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub drawing: Option<Drawing>,
    pub error: String,
}

/// A Bazel shard's round-robin share of an ordered list of entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shard {
    pub count: usize,
    pub index: usize,
}

impl Default for Shard {
    fn default() -> Shard {
        Shard { count: 1, index: 0 }
    }
}

/// An int of `text`, as Python's `int` of a str reads one in base 10: its
/// sign, its digits, an underscore between two of them, and space around
/// them; the ValueError of another.
fn python_int(text: &str) -> Result<i64, Raised> {
    let refused = || {
        raised(
            "ValueError",
            format!(
                "invalid literal for int() with base 10: {}",
                ledare_literals::quoted(text)
            ),
        )
    };
    let trimmed = text.trim_matches(python_format::is_space);
    let (negative, digits) = match trimmed.as_bytes().first() {
        Some(b'-') => (true, &trimmed[1..]),
        Some(b'+') => (false, &trimmed[1..]),
        _ => (false, trimmed),
    };
    let bytes = digits.as_bytes();
    let well_formed = !bytes.is_empty()
        && bytes.iter().enumerate().all(|(k, &b)| {
            b.is_ascii_digit()
                || (b == b'_'
                    && k > 0
                    && k + 1 < bytes.len()
                    && bytes[k - 1].is_ascii_digit()
                    && bytes[k + 1].is_ascii_digit())
        });
    if !well_formed {
        return Err(refused());
    }
    let value: i64 = digits.replace('_', "").parse().map_err(|_| refused())?;
    Ok(if negative { -value } else { value })
}

impl Shard {
    /// The shard of `count` shards at `index`; the ValueError of another.
    pub fn new(count: i64, index: i64) -> Result<Shard, Raised> {
        if count <= 0 || !(0..count).contains(&index) {
            return Err(raised("ValueError", "invalid test shard coordinates"));
        }
        Ok(Shard {
            count: usize::try_from(count).unwrap_or(usize::MAX),
            index: usize::try_from(index).unwrap_or(0),
        })
    }

    /// Bazel's shard, of `TEST_TOTAL_SHARDS` and `TEST_SHARD_INDEX` as
    /// `variable` gives them, acknowledging that the test shards by
    /// touching `TEST_SHARD_STATUS_FILE` (`Shard.from_env`).
    ///
    /// A variable set empty is read as Python's `int` reads it, refused;
    /// one of digits past ASCII, which Python's `int` reads and Bazel
    /// doesn't write, is refused by name. The status file is touched as
    /// `Path.touch` touches it: made where it isn't, its times made now
    /// where it is.
    pub fn from_env(variable: &dyn Fn(&str) -> Option<String>) -> Result<Shard, Raised> {
        let number = |name: &str, unset: &str| {
            let text = variable(name).unwrap_or_else(|| unset.into());
            if !text.is_ascii() {
                return Err(raised(
                    "ValueError",
                    format!(
                        "{name} is {}, which Bazel writes in ASCII digits",
                        ledare_literals::quoted(&text)
                    ),
                ));
            }
            python_int(&text)
        };
        let count = number("TEST_TOTAL_SHARDS", "1")?;
        let index = number("TEST_SHARD_INDEX", "0")?;
        let shard = Shard::new(count, index)?;
        if let Some(status) = variable("TEST_SHARD_STATUS_FILE").filter(|s| !s.is_empty()) {
            let now = std::time::SystemTime::now();
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&status)
                .and_then(|file| {
                    file.set_times(
                        std::fs::FileTimes::new()
                            .set_accessed(now)
                            .set_modified(now),
                    )
                })
                .map_err(|error| os_raised(&error, Path::new(&status)))?;
        }
        Ok(shard)
    }

    /// This shard's share of `items`, in their order.
    pub fn select<T: Clone>(&self, items: &[T]) -> Vec<T> {
        items
            .iter()
            .skip(self.index)
            .step_by(self.count)
            .cloned()
            .collect()
    }
}

/// A text file's bytes as Python's `Path.read_text` reads them: UTF-8,
/// strictly, each "\r\n" and then each "\r" made "\n"; the
/// UnicodeDecodeError of bytes that aren't UTF-8, in CPython's words.
pub fn read_text(bytes: Vec<u8>) -> Result<String, Raised> {
    let text = String::from_utf8(bytes).map_err(|error| {
        let bytes = error.as_bytes();
        let at = error.utf8_error().valid_up_to();
        let (end, reason) = match error.utf8_error().error_len() {
            Some(length) if (0xC2..=0xF4).contains(&bytes[at]) => {
                (at + length, "invalid continuation byte")
            }
            Some(length) => (at + length, "invalid start byte"),
            None => (bytes.len(), "unexpected end of data"),
        };
        let words = if end - at == 1 {
            format!(
                "'utf-8' codec can't decode byte 0x{:02x} in position {at}: {reason}",
                bytes[at]
            )
        } else {
            format!(
                "'utf-8' codec can't decode bytes in position {at}-{}: {reason}",
                end - 1
            )
        };
        raised("UnicodeDecodeError", words)
    })?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// The hashes of a Drawing's pins, its geometry and the rest of what it
/// holds, each projection of it (`components`): each in the
/// cells' order and hierarchy, the placements in both the pins' and the
/// geometry's, a cell drawn elsewhere's GDS opaque geometry and its pins
/// hashed as a drawn cell's are.
fn components(drawn: &Drawing) -> (String, String, String) {
    let mut pins = Drawing {
        cells: drawn.cells.clone(),
        ..Default::default()
    };
    let mut shapes = pins.clone();
    let mut other = drawn.clone();
    for ((pin_cell, shape_cell), other_cell) in pins
        .cells
        .iter_mut()
        .zip(shapes.cells.iter_mut())
        .zip(other.cells.iter_mut())
    {
        match (
            &mut pin_cell.body,
            &mut shape_cell.body,
            &mut other_cell.body,
        ) {
            (
                Some(cell::Body::Geometry(p)),
                Some(cell::Body::Geometry(s)),
                Some(cell::Body::Geometry(o)),
            ) => {
                **p = Geometry {
                    pins: p.pins.clone(),
                    placements: p.placements.clone(),
                    ..Default::default()
                };
                **s = Geometry {
                    shapes: s.shapes.clone(),
                    placements: s.placements.clone(),
                    ..Default::default()
                };
                o.pins.clear();
                o.shapes.clear();
                o.placements.clear();
            }
            (
                Some(cell::Body::ExternalGds(p)),
                Some(cell::Body::ExternalGds(s)),
                Some(cell::Body::ExternalGds(o)),
            ) => {
                **p = ExternalGds {
                    pins: p.pins.clone(),
                    ..Default::default()
                };
                s.pins.clear();
                o.pins.clear();
                o.gds = Default::default();
                o.cell.clear();
            }
            _ => {}
        }
    }
    (
        sha256(&pins.encode_to_vec()),
        sha256(&shapes.encode_to_vec()),
        sha256(&other.encode_to_vec()),
    )
}

/// `entry` as its golden file has it: the hashes of
/// what its Drawing draws, whole and in its parts, and of its description,
/// and facts about what it draws; or its error.
pub fn golden(entry: &Entry) -> Golden {
    let Some(drawing) = &entry.drawing else {
        return Golden {
            name: entry.name.clone(),
            result: Some(golden::Result::Error(entry.error.clone())),
            ..Default::default()
        };
    };
    let mut drawn = drawing.clone();
    drawn.description.clear();
    let (pins_sha256, shapes_sha256, other_sha256) = components(&drawn);
    let geometries: Vec<&Geometry> = (drawing.cells.iter())
        .filter_map(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(&**g),
            _ => None,
        })
        .collect();
    let external_pins: usize = (drawing.cells.iter())
        .map(|c| match &c.body {
            Some(cell::Body::ExternalGds(e)) => e.pins.len(),
            _ => 0,
        })
        .sum();
    let count = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
    let bbox = drawing.bbox.as_option().cloned().unwrap_or_default();
    let um = |nm: i64| python_format::true_divide(nm, 1000);
    let facts = Drawn {
        sha256: sha256(&drawn.encode_to_vec()),
        pins_sha256,
        shapes_sha256,
        other_sha256,
        shapes: Some(count(geometries.iter().map(|g| g.shapes.len()).sum())),
        pins: Some(count(
            external_pins + geometries.iter().map(|g| g.pins.len()).sum::<usize>(),
        )),
        cells: Some(count(drawing.cells.len())),
        bbox: buffa::MessageField::some(BoxUm {
            x0: Some(um(bbox.x0)),
            y0: Some(um(bbox.y0)),
            x1: Some(um(bbox.x1)),
            y1: Some(um(bbox.y1)),
            ..Default::default()
        }),
        description_sha256: if drawing.description.is_empty() {
            String::new()
        } else {
            sha256(drawing.description.as_bytes())
        },
        ..Default::default()
    };
    Golden {
        name: entry.name.clone(),
        result: Some(golden::Result::Drawn(Box::new(facts))),
        ..Default::default()
    }
}

/// An ASCII byte as Python's text format escapes it in a string
/// (text_encoding.py's `_str_escapes`): a control character or DEL in
/// octal, a tab, a line feed, a return, a quote, an apostrophe and a
/// backslash by their letters; none else.
fn escape_ascii(written: &mut String, byte: u8) {
    match byte {
        b'\t' => written.push_str("\\t"),
        b'\n' => written.push_str("\\n"),
        b'\r' => written.push_str("\\r"),
        b'"' => written.push_str("\\\""),
        b'\'' => written.push_str("\\'"),
        b'\\' => written.push_str("\\\\"),
        b' '..=b'~' => written.push(char::from(byte)),
        _ => {
            let _ = write!(written, "\\{byte:03o}");
        }
    }
}

/// A string as Python's text format writes it, by protobuf 6's default,
/// `as_utf8=True` (text_encoding.py's `CEscape`): its ASCII escaped, every
/// other character as it is.
fn escaped(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for c in text.chars() {
        match u8::try_from(c) {
            Ok(byte) if byte.is_ascii() => escape_ascii(&mut written, byte),
            _ => written.push(c),
        }
    }
    written
}

/// A bytes field as Python's text format writes it, whatever `as_utf8`
/// says: each byte past ASCII in octal too.
fn escaped_bytes(bytes: &[u8]) -> String {
    let mut written = String::with_capacity(bytes.len());
    for &byte in bytes {
        if byte.is_ascii() {
            escape_ascii(&mut written, byte);
        } else {
            let _ = write!(written, "\\{byte:03o}");
        }
    }
    written
}

/// A golden entry on one line, as Python's `text_format.MessageToString(
/// as_one_line=True)` writes it: each field that it holds, in the order of
/// their numbers, `name: value` or a message's fields within braces.
pub fn one_line(entry: &Golden) -> String {
    let mut out = String::new();
    let string = |out: &mut String, name: &str, value: &str, kept: bool| {
        if kept {
            let _ = write!(out, "{name}: \"{}\" ", escaped(value));
        }
    };
    string(&mut out, "name", &entry.name, !entry.name.is_empty());
    match &entry.result {
        Some(golden::Result::Drawn(d)) => {
            out.push_str("drawn { ");
            string(&mut out, "sha256", &d.sha256, !d.sha256.is_empty());
            for (name, value) in [("shapes", d.shapes), ("pins", d.pins), ("cells", d.cells)] {
                if let Some(value) = value {
                    let _ = write!(out, "{name}: {value} ");
                }
            }
            if let Some(b) = d.bbox.as_option() {
                out.push_str("bbox { ");
                for (name, value) in [("x0", b.x0), ("y0", b.y0), ("x1", b.x1), ("y1", b.y1)] {
                    if let Some(value) = value {
                        let _ = write!(out, "{name}: {} ", ledare_literals::float(value));
                    }
                }
                out.push_str("} ");
            }
            for (name, value) in [
                ("description_sha256", &d.description_sha256),
                ("pins_sha256", &d.pins_sha256),
                ("shapes_sha256", &d.shapes_sha256),
                ("other_sha256", &d.other_sha256),
            ] {
                string(&mut out, name, value, !value.is_empty());
            }
            out.push_str("} ");
        }
        Some(golden::Result::Error(error)) => string(&mut out, "error", error, true),
        None => {}
    }
    out.trim_end_matches(python_format::is_space).to_string()
}

/// A golden file of `entries`, one a line, from the test `target`, as
/// Python's `text_format` writes each.
pub fn text(entries: &[Golden], target: &str) -> String {
    let mut lines: Vec<String> = [
        "# proto-file: ledare/layout/golden.proto",
        "# proto-message: ledare.GoldenFile",
        "#",
        "# Golden hashes of what layout code draws, an entry per line: the",
        "# SHA-256 of the whole drawing and its pins, shapes and other data,",
        "# facts about it,",
        "# and the SHA-256 of its rows' description; or why it can't be",
        "# drawn. Written by",
    ]
    .iter()
    .map(|line| (*line).to_string())
    .collect();
    lines.push(format!("#   {target}"));
    lines.push("# After a change to what layout code draws, update every golden".into());
    lines.push("# file with".into());
    lines.push(format!("#   {UPDATE_ALL}"));
    lines.push("# See \"Changing what layout code draws\" in docs/layout.md.".into());
    // A blank line between the header and the entries; none after a header
    // without entries.
    if !entries.is_empty() {
        lines.push(String::new());
        lines.extend(
            entries
                .iter()
                .map(|e| format!("entries {{ {} }}", one_line(e))),
        );
    }
    lines.join("\n") + "\n"
}

/// Why a golden file can't be parsed, as Python's `text_format.ParseError`
/// says: its line and column and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The tokens of a text, as Python's protobuf's `text_format.Tokenizer`
/// reads its lines: an identifier, a number, a quoted string, or a
/// character, between whitespace and comments, each at its line and column,
/// in characters.
struct Tokenizer {
    lines: Vec<Vec<char>>,
    next: usize,
    current: Vec<char>,
    line: i64,
    column: usize,
    previous_line: i64,
    previous_column: usize,
    more: bool,
    token: String,
}

impl Tokenizer {
    fn new(text: &str) -> Tokenizer {
        let mut tokenizer = Tokenizer {
            lines: text
                .split('\n')
                .map(|line| line.chars().collect())
                .collect(),
            next: 0,
            current: Vec::new(),
            line: -1,
            column: 0,
            previous_line: 0,
            previous_column: 0,
            more: true,
            token: String::new(),
        };
        tokenizer.skip_whitespace();
        tokenizer.next_token();
        tokenizer
    }

    fn pop_line(&mut self) {
        while self.current.len() <= self.column {
            if self.next >= self.lines.len() {
                self.current.clear();
                self.more = false;
                return;
            }
            self.current = std::mem::take(&mut self.lines[self.next]);
            self.next += 1;
            self.line += 1;
            self.column = 0;
        }
    }

    /// Whitespace and comments, `(\s|(#.*$))+`, after a line is popped.
    fn skip_whitespace(&mut self) {
        loop {
            self.pop_line();
            let start = self.column;
            while self.column < self.current.len() {
                let c = self.current[self.column];
                if python_format::is_space(c) {
                    self.column += 1;
                } else if c == '#' {
                    self.column = self.current.len();
                } else {
                    break;
                }
            }
            if self.column == start {
                break;
            }
        }
    }

    /// The token at the column, as `_TOKEN` matches one: an identifier, a
    /// number, a string in double or single quotes to its closing quote or
    /// the line's end; none.
    fn matched(&self) -> Option<usize> {
        let line = &self.current;
        let at = self.column;
        let c = *line.get(at)?;
        let rest = |from: usize, keep: &dyn Fn(char) -> bool| {
            let mut end = from;
            while end < line.len() && keep(line[end]) {
                end += 1;
            }
            end
        };
        if c.is_ascii_alphabetic() || c == '_' {
            return Some(rest(at + 1, &|c| {
                c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-')
            }));
        }
        let number_tail = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '-');
        if c.is_ascii_digit() || c == '+' || c == '-' {
            return Some(rest(at + 1, &number_tail));
        }
        if c == '.' && line.get(at + 1).is_some_and(char::is_ascii_digit) {
            return Some(rest(at + 2, &number_tail));
        }
        if c == '"' || c == '\'' {
            let mut end = at + 1;
            while end < line.len() {
                match line[end] {
                    q if q == c => return Some(end + 1),
                    '\\' if end + 1 < line.len() => end += 2,
                    '\\' => return Some(end + 1),
                    _ => end += 1,
                }
            }
            return Some(end);
        }
        None
    }

    fn next_token(&mut self) {
        self.previous_line = self.line;
        self.previous_column = self.column;
        self.column += self.token.chars().count();
        self.skip_whitespace();
        if !self.more {
            self.token.clear();
            return;
        }
        let end = self.matched().unwrap_or(self.column + 1);
        self.token = self.current[self.column..end].iter().collect();
    }

    fn at_end(&self) -> bool {
        self.token.is_empty()
    }

    fn try_consume(&mut self, token: &str) -> bool {
        if self.token == token {
            self.next_token();
            return true;
        }
        false
    }

    /// The ParseError of the current token, its line quoted before its
    /// words, as Python's `Tokenizer.ParseError` gives it: the line where
    /// the token stands, none past the text's end.
    fn error(&self, words: impl fmt::Display) -> ParseError {
        let line: String = self.current.iter().collect();
        ParseError(format!(
            "{}:{} : '{line}': {words}",
            self.line + 1,
            self.column + 1
        ))
    }

    fn error_before(&self, words: impl fmt::Display) -> ParseError {
        ParseError(format!(
            "{}:{} : {words}",
            self.previous_line + 1,
            self.previous_column + 1
        ))
    }

    /// The refusal, at the current token, of `what`, a form that no golden
    /// file holds, which the reader doesn't read, whether Python would.
    fn unwritten(&self, what: impl fmt::Display) -> ParseError {
        self.error(format!("a golden file doesn't hold {what}"))
    }

    fn consume(&mut self, token: &str) -> Result<(), ParseError> {
        if self.try_consume(token) {
            Ok(())
        } else {
            Err(self.error(format!("Expected \"{token}\".")))
        }
    }

    fn identifier_or_number(&mut self) -> Result<String, ParseError> {
        let token = self.token.clone();
        if !token
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            return Err(self.error(format!("Expected identifier or number, got {token}.")));
        }
        self.next_token();
        Ok(token)
    }

    /// A string, in one pair of double quotes, as `text` writes it
    /// (`written_text`).
    fn string(&mut self) -> Result<String, ParseError> {
        let text: Vec<char> = self.token.chars().collect();
        if text.is_empty() || !matches!(text[0], '"' | '\'') {
            return Err(self.error(format!(
                "Expected string but found: {}",
                ledare_literals::quoted(&self.token)
            )));
        }
        if text[0] == '\'' {
            return Err(self.unwritten(format!(
                "the string {}: it holds a string in double quotes",
                self.token
            )));
        }
        if text.len() < 2 || text[text.len() - 1] != text[0] {
            return Err(self.error(format!(
                "String missing ending quote: {}",
                ledare_literals::quoted(&self.token)
            )));
        }
        let inner: String = text[1..text.len() - 1].iter().collect();
        let value = written_text(&inner).map_err(|what| self.unwritten(what))?;
        self.next_token();
        if self.token.starts_with(['"', '\'']) {
            return Err(self.unwritten(
                "a string in parts, one after another: it holds a string in one pair of quotes",
            ));
        }
        Ok(value)
    }

    /// An int32 as `text` writes one, in decimal as Python's `str`
    /// writes it; one past 32 bits refused in Python's words, which its
    /// decimal is.
    fn integer(&mut self) -> Result<i32, ParseError> {
        let token = self.token.clone();
        let digits = token.strip_prefix('-').unwrap_or(&token);
        let decimal = token == "0"
            || (!digits.is_empty()
                && !digits.starts_with('0')
                && digits.bytes().all(|b| b.is_ascii_digit()));
        if !decimal {
            return Err(self.unwritten(format!(
                "the integer {token}: it holds one in decimal, as Python's str writes it"
            )));
        }
        let value = token
            .parse::<i32>()
            .map_err(|_| self.error(format!("Value out of range: {token}")))?;
        self.next_token();
        Ok(value)
    }

    /// A double as `text` writes one, as Python's `repr` writes it: the
    /// token that `repr` writes of the value that it reads as, which Python
    /// reads as the same.
    fn float(&mut self) -> Result<f64, ParseError> {
        let Some(value) = (self.token.parse::<f64>().ok())
            .filter(|value| ledare_literals::float(*value) == self.token)
        else {
            return Err(self.unwritten(format!(
                "the float {}: it holds one as Python's repr writes it",
                self.token
            )));
        };
        self.next_token();
        Ok(value)
    }
}

/// A string's text, between its quotes, as `text` writes it (`escaped`),
/// each character as `escaped` writes it: as it is, or a tab, a line feed
/// and a return as `\t`, `\n` and `\r`, another control character or DEL
/// in three octal digits, and a quote, an apostrophe and a backslash after
/// a backslash; the words that name another form, which Python may read.
fn written_text(inner: &str) -> Result<String, String> {
    let chars: Vec<char> = inner.chars().collect();
    let mut text = String::with_capacity(inner.len());
    let mut k = 0;
    while k < chars.len() {
        let start = k;
        let c = if chars[k] == '\\' {
            k += 1;
            match chars.get(k) {
                None => {
                    return Err(
                        "a backslash at a string's end: it holds a backslash as \\\\".to_string(),
                    );
                }
                Some('t') => '\t',
                Some('n') => '\n',
                Some('r') => '\r',
                Some(&c @ ('"' | '\'' | '\\')) => c,
                Some('0'..='7') => {
                    let mut code = 0u32;
                    while k < chars.len() && k - start <= 3 && chars[k].is_digit(8) {
                        code = code * 8 + chars[k].to_digit(8).unwrap_or(0);
                        k += 1;
                    }
                    k -= 1;
                    char::from_u32(code).unwrap_or('\0')
                }
                Some(other) => {
                    return Err(format!(
                        "the escape \\{other}: it holds a tab, a line feed and a return as \
                         \\t, \\n and \\r, another control character in three octal digits, and \
                         a quote, an apostrophe and a backslash after a backslash"
                    ));
                }
            }
        } else {
            chars[k]
        };
        k += 1;
        let spelled: String = chars[start..k].iter().collect();
        let written = escaped(&c.to_string());
        if spelled != written {
            let character = ledare_literals::quoted(&c.to_string());
            return Err(if k - start == 1 {
                format!("{character} unescaped: it holds it as {written}")
            } else {
                format!("{spelled} for {character}: it holds it as {written}")
            });
        }
        text.push(c);
    }
    Ok(text)
}

/// What a message's field is, for the parser: its name, its message's
/// full name, its oneof, whether it is a message, whether it holds its
/// presence, and how its value is read.
enum Kind {
    Message,
    Text,
    Int,
    Double,
}

/// The fields that a message of golden.proto declares, as the parser reads
/// them: its name, its kind, its oneof, whether it has presence, and
/// whether it repeats.
struct Field {
    name: &'static str,
    kind: Kind,
    oneof: Option<&'static str>,
    presence: bool,
    repeated: bool,
}

const fn field(name: &'static str, kind: Kind) -> Field {
    Field {
        name,
        kind,
        oneof: None,
        presence: false,
        repeated: false,
    }
}

fn fields(message: &str) -> Vec<Field> {
    match message {
        "ledare.GoldenFile" => vec![Field {
            repeated: true,
            ..field("entries", Kind::Message)
        }],
        "ledare.Golden" => vec![
            field("name", Kind::Text),
            Field {
                oneof: Some("result"),
                presence: true,
                ..field("drawn", Kind::Message)
            },
            Field {
                oneof: Some("result"),
                presence: true,
                ..field("error", Kind::Text)
            },
        ],
        "ledare.Drawn" => vec![
            field("sha256", Kind::Text),
            Field {
                oneof: Some("_shapes"),
                presence: true,
                ..field("shapes", Kind::Int)
            },
            Field {
                oneof: Some("_pins"),
                presence: true,
                ..field("pins", Kind::Int)
            },
            Field {
                oneof: Some("_cells"),
                presence: true,
                ..field("cells", Kind::Int)
            },
            Field {
                presence: true,
                ..field("bbox", Kind::Message)
            },
            field("description_sha256", Kind::Text),
            field("pins_sha256", Kind::Text),
            field("shapes_sha256", Kind::Text),
            field("other_sha256", Kind::Text),
        ],
        _ => ["x0", "y0", "x1", "y1"]
            .into_iter()
            .map(|name| Field {
                oneof: Some(match name {
                    "x0" => "_x0",
                    "y0" => "_y0",
                    "x1" => "_x1",
                    _ => "_y1",
                }),
                presence: true,
                ..field(name, Kind::Double)
            })
            .collect(),
    }
}

/// A message being parsed: its type, its fields' values, by name, each
/// set once but a repeated one's, and the place in its fields' order of
/// the last that it read.
#[derive(Default)]
struct Parsed {
    full_name: &'static str,
    texts: HashMap<&'static str, String>,
    ints: HashMap<&'static str, i32>,
    doubles: HashMap<&'static str, f64>,
    messages: HashMap<&'static str, Vec<Parsed>>,
    last: Option<usize>,
}

impl Parsed {
    fn of(full_name: &'static str) -> Parsed {
        Parsed {
            full_name,
            ..Default::default()
        }
    }

    fn holds(&self, name: &str) -> bool {
        self.texts.contains_key(name)
            || self.ints.contains_key(name)
            || self.doubles.contains_key(name)
            || self.messages.contains_key(name)
    }

    /// Whether Python's parser holds `field` set, and so refuses it again:
    /// a string without presence held and not empty; another field that
    /// isn't repeated, held.
    fn set(&self, field: &Field) -> bool {
        match field.kind {
            Kind::Text if !field.presence => {
                self.texts.get(field.name).is_some_and(|v| !v.is_empty())
            }
            _ => !field.repeated && self.holds(field.name),
        }
    }

    /// The oneof's field that the message holds, where it holds one.
    fn which(&self, oneof: &str) -> Option<&'static str> {
        fields(self.full_name)
            .into_iter()
            .find(|f| f.oneof == Some(oneof) && self.holds(f.name))
            .map(|f| f.name)
    }
}

/// The type of a message field `name` of `full_name`.
fn message_type(full_name: &str, name: &str) -> &'static str {
    match (full_name, name) {
        ("ledare.GoldenFile", _) => "ledare.Golden",
        ("ledare.Golden", _) => "ledare.Drawn",
        _ => "ledare.BoxUm",
    }
}

/// A field of `message` in the forms that `text` writes: after the
/// fields before it in the message's order, a repeated one again;
/// `name: value`, or a message's `name { ... }`; and nothing between it and
/// the next but whitespace and comments. Python's refusals of a field that
/// the message hasn't, of a oneof's second member, of a field set twice
/// and of a missing colon are in its words.
fn merge_field(tokenizer: &mut Tokenizer, message: &mut Parsed) -> Result<(), ParseError> {
    if tokenizer.token == "[" {
        return Err(tokenizer
            .unwritten("an extension's field, [...]: golden.proto's messages have no extensions"));
    }
    let name = tokenizer.identifier_or_number()?;
    let declared = fields(message.full_name);
    let Some(index) = declared.iter().position(|f| f.name == name) else {
        return Err(tokenizer.error_before(format!(
            "Message type \"{}\" has no field named \"{name}\".",
            message.full_name
        )));
    };
    let field = &declared[index];
    if let Some(oneof) = field.oneof
        && let Some(which) = message.which(oneof)
        && which != field.name
    {
        return Err(tokenizer.error_before(format!(
            "Field \"{}\" is specified along with field \"{which}\", another member of oneof \
             \"{oneof}\" for message type \"{}\".",
            field.name, message.full_name
        )));
    }
    // A field set again is Python's refusal (`merge_value`).
    if let Some(last) = message.last
        && (last > index || (last == index && !field.repeated))
        && !message.set(field)
    {
        return Err(tokenizer.error_before(format!(
            "a golden file doesn't hold {name} after {}: it holds {}'s fields in their order, \
             each once",
            declared[last].name, message.full_name
        )));
    }
    message.last = Some(index);
    if matches!(field.kind, Kind::Message) {
        if tokenizer.token == ":" {
            return Err(tokenizer.unwritten(format!(
                "a colon after {name}: it holds a message's fields after its name, in braces"
            )));
        }
    } else {
        tokenizer.consume(":")?;
    }
    merge_value(tokenizer, message, field)?;
    if matches!(tokenizer.token.as_str(), "," | ";") {
        return Err(tokenizer.unwritten(format!(
            "{} after a field: it parts fields by whitespace alone",
            tokenizer.token
        )));
    }
    Ok(())
}

fn merge_value(
    tokenizer: &mut Tokenizer,
    message: &mut Parsed,
    field: &Field,
) -> Result<(), ParseError> {
    let duplicate = |tokenizer: &Tokenizer| {
        tokenizer.error_before(format!(
            "Message type \"{}\" should not have multiple \"{}\" fields.",
            message.full_name, field.name
        ))
    };
    match field.kind {
        Kind::Message => {
            if tokenizer.token == "<" {
                return Err(tokenizer.unwritten(format!(
                    "< after {}: it holds a message's fields in braces",
                    field.name
                )));
            }
            tokenizer.consume("{")?;
            if message.set(field) {
                return Err(duplicate(tokenizer));
            }
            let mut sub = Parsed::of(message_type(message.full_name, field.name));
            while !tokenizer.try_consume("}") {
                if tokenizer.at_end() {
                    return Err(tokenizer.error_before("Expected \"}\"."));
                }
                merge_field(tokenizer, &mut sub)?;
            }
            message.messages.entry(field.name).or_default().push(sub);
        }
        Kind::Text => {
            let value = tokenizer.string()?;
            if message.set(field) {
                return Err(duplicate(tokenizer));
            }
            message.texts.insert(field.name, value);
        }
        Kind::Int => {
            let value = tokenizer.integer()?;
            if message.set(field) {
                return Err(duplicate(tokenizer));
            }
            message.ints.insert(field.name, value);
        }
        Kind::Double => {
            let value = tokenizer.float()?;
            if message.set(field) {
                return Err(duplicate(tokenizer));
            }
            message.doubles.insert(field.name, value);
        }
    }
    Ok(())
}

fn built_golden(parsed: &Parsed) -> Golden {
    let text = |name: &str| parsed.texts.get(name).cloned().unwrap_or_default();
    let result = if let Some(drawn) = parsed.messages.get("drawn").and_then(|v| v.last()) {
        let text = |name: &str| drawn.texts.get(name).cloned().unwrap_or_default();
        let bbox = drawn
            .messages
            .get("bbox")
            .and_then(|v| v.last())
            .map(|b| BoxUm {
                x0: b.doubles.get("x0").copied(),
                y0: b.doubles.get("y0").copied(),
                x1: b.doubles.get("x1").copied(),
                y1: b.doubles.get("y1").copied(),
                ..Default::default()
            });
        Some(golden::Result::Drawn(Box::new(Drawn {
            sha256: text("sha256"),
            shapes: drawn.ints.get("shapes").copied(),
            pins: drawn.ints.get("pins").copied(),
            cells: drawn.ints.get("cells").copied(),
            bbox: bbox.map_or_else(buffa::MessageField::none, buffa::MessageField::some),
            description_sha256: text("description_sha256"),
            pins_sha256: text("pins_sha256"),
            shapes_sha256: text("shapes_sha256"),
            other_sha256: text("other_sha256"),
            ..Default::default()
        })))
    } else {
        parsed
            .texts
            .get("error")
            .map(|error| golden::Result::Error(error.clone()))
    };
    Golden {
        name: text("name"),
        result,
        ..Default::default()
    }
}

/// The entries of a golden file's text, in the forms that `text` writes,
/// each field of each entry where it may be absent, as one that older
/// versions of golden.py, which wrote the files first, didn't write, and
/// read as Python's `text_format.Parse` reads a `GoldenFile` of them; the
/// ParseError of another form, by name, or in Python's words where Python
/// refuses it too.
pub fn parse(content: &str) -> Result<Vec<Golden>, ParseError> {
    let mut tokenizer = Tokenizer::new(content);
    let mut file = Parsed::of("ledare.GoldenFile");
    while !tokenizer.at_end() {
        merge_field(&mut tokenizer, &mut file)?;
    }
    Ok(file
        .messages
        .get("entries")
        .map(|entries| entries.iter().map(built_golden).collect())
        .unwrap_or_default())
}

/// The most characters of an error that a line about it shows.
const LIMIT: usize = 160;

fn shortened(text: &str) -> String {
    if text.chars().count() <= LIMIT {
        return text.to_string();
    }
    text.chars().take(LIMIT - 3).collect::<String>() + "..."
}

/// `error` on one line, its line breaks as "\\n", shortened.
fn shown(error: &str) -> String {
    shortened(&error.replace('\n', "\\n"))
}

/// How error `new` differs from `old`.
fn errors(old: &str, new: &str) -> String {
    let (a, b) = (shown(old), shown(new));
    if a != b {
        return format!("another error: {b} (was: {a})");
    }
    let alike = old
        .chars()
        .zip(new.chars())
        .take_while(|(x, y)| x == y)
        .count();
    let start = alike.saturating_sub(40);
    let rest = |error: &str| {
        let cut = if start > 0 { "..." } else { "" };
        let tail: String = error.chars().skip(start).collect();
        format!("{cut}{}", shown(&tail))
    };
    format!(
        "another error, alike in its first {alike} characters: {} (was: {})",
        rest(new),
        rest(old)
    )
}

/// Whether `a` and `b` are equal as Python's protobuf compares two
/// messages: each field that either holds, its presence too, held by both,
/// alike, a float by its bits, so that -0.0 isn't 0.0 and a NaN is itself;
/// which their encodings' bytes are, of golden.proto's messages, which hold
/// no map and no unknown field. A message field that neither holds is an
/// empty message, which equals another empty one, as Python's field of it
/// does.
fn same<M: Message>(a: &M, b: &M) -> bool {
    a.encode_to_vec() == b.encode_to_vec()
}

fn drawn_of(entry: &Golden) -> Option<&Drawn> {
    match &entry.result {
        Some(golden::Result::Drawn(d)) => Some(d),
        _ => None,
    }
}

fn error_of(entry: &Golden) -> &str {
    match &entry.result {
        Some(golden::Result::Error(e)) => e,
        _ => "",
    }
}

fn box_text(b: &BoxUm) -> String {
    let g = |v: Option<f64>| python_format::format_g(v.unwrap_or(0.0));
    format!(
        "({}, {}) to ({}, {}) um",
        g(b.x0),
        g(b.y0),
        g(b.x1),
        g(b.y1)
    )
}

fn bbox_of(d: &Drawn) -> BoxUm {
    d.bbox.as_option().cloned().unwrap_or_default()
}

fn summary(entry: &Golden) -> String {
    match drawn_of(entry) {
        Some(d) => format!(
            "{} shapes, {}",
            d.shapes.unwrap_or(0),
            box_text(&bbox_of(d))
        ),
        None => format!("fails: {}", shown(error_of(entry))),
    }
}

fn components_change(a: &Drawn, b: &Drawn) -> String {
    let old = [&a.pins_sha256, &a.shapes_sha256, &a.other_sha256];
    let new = [&b.pins_sha256, &b.shapes_sha256, &b.other_sha256];
    if old == new {
        return String::new();
    }
    if old.iter().any(|h| h.is_empty()) || new.iter().any(|h| h.is_empty()) {
        let drawing = if a.sha256 != b.sha256 {
            "the drawing differs; "
        } else {
            ""
        };
        return format!("{drawing}component hashes missing or added: update the golden file");
    }
    if a.sha256 == b.sha256 {
        return "component hashes differ, the whole drawing doesn't".into();
    }
    let changed: Vec<&str> = ["pins", "shapes/geometry", "other drawing data"]
        .into_iter()
        .zip(old.iter().zip(new.iter()))
        .filter(|(_, (before, after))| before != after)
        .map(|(name, _)| name)
        .collect();
    let only = if changed.len() == 1 { "only " } else { "" };
    format!("{only}{} differ", changed.join(" and "))
}

/// How `new` differs from `old`, for people.
fn change(old: &Golden, new: &Golden) -> String {
    match (drawn_of(old), drawn_of(new)) {
        (Some(a), Some(b)) => {
            let mut changes: Vec<String> = [
                ("shapes", a.shapes, b.shapes),
                ("pins", a.pins, b.pins),
                ("cells", a.cells, b.cells),
            ]
            .into_iter()
            .filter(|(_, x, y)| x.unwrap_or(0) != y.unwrap_or(0))
            .map(|(fact, x, y)| format!("{fact} {} -> {}", x.unwrap_or(0), y.unwrap_or(0)))
            .collect();
            if !same(&bbox_of(a), &bbox_of(b)) {
                changes.push(format!(
                    "bbox {} -> {}",
                    box_text(&bbox_of(a)),
                    box_text(&bbox_of(b))
                ));
            }
            let drawing = a.sha256 != b.sha256;
            let components = components_change(a, b);
            if !components.is_empty() {
                changes.push(components);
            } else if drawing && changes.is_empty() {
                changes.push("the drawing differs, its facts don't".into());
            }
            if a.description_sha256 != b.description_sha256 {
                changes.push(if drawing {
                    "the description differs too".into()
                } else {
                    "only the description differs, not the drawing".into()
                });
            }
            changes.join("; ")
        }
        (Some(_), None) => format!("drawn before ({}), now {}", summary(old), summary(new)),
        (None, Some(_)) => format!(
            "failed before ({}), now drawn: {}",
            shown(error_of(old)),
            summary(new)
        ),
        (None, None) => errors(error_of(old), error_of(new)),
    }
}

/// Each entry that differs between `old` and `new`, and how; that they
/// are in another order, where none does.
pub fn differences(old: &[Golden], new: &[Golden]) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for e in old {
        *counts.entry(e.name.as_str()).or_default() += 1;
    }
    let mut repeated: Vec<&str> = counts
        .iter()
        .filter(|(_, n)| **n > 1)
        .map(|(name, _)| *name)
        .collect();
    repeated.sort_unstable();
    let mut found: Vec<String> = repeated
        .into_iter()
        .map(|name| format!("{name}: more than once in the golden file"))
        .collect();
    let before: HashMap<&str, &Golden> = old.iter().map(|e| (e.name.as_str(), e)).collect();
    let after: HashSet<&str> = new.iter().map(|e| e.name.as_str()).collect();
    for entry in new {
        match before.get(entry.name.as_str()) {
            None => found.push(format!("{}: new, {}", entry.name, summary(entry))),
            Some(known) if !same(*known, entry) => {
                found.push(format!("{}: {}", entry.name, change(known, entry)));
            }
            Some(_) => {}
        }
    }
    found.extend(
        old.iter()
            .filter(|e| !after.contains(e.name.as_str()))
            .map(|e| format!("{}: no longer drawn", e.name)),
    );
    if found.is_empty() && (old.len() != new.len() || old.iter().zip(new).any(|(a, b)| !same(a, b)))
    {
        found.push("the entries are in another order".into());
    }
    found
}

/// How many of the entries `new` are new or differ from `old`'s.
pub fn changed(old: &[Golden], new: &[Golden]) -> usize {
    let before: HashMap<&str, &Golden> = old.iter().map(|e| (e.name.as_str(), e)).collect();
    new.iter()
        .filter(|e| {
            before
                .get(e.name.as_str())
                .is_none_or(|known| !same(*known, e))
        })
        .count()
}

fn entries_text(count: usize) -> String {
    format!("{count} entr{}", if count == 1 { "y" } else { "ies" })
}

/// How many of the entries `new` are new or changed, of how many, which
/// stopped drawing, and how many are no longer drawn.
pub fn tally(old: &[Golden], new: &[Golden]) -> String {
    let new_names: HashSet<&str> = new.iter().map(|e| e.name.as_str()).collect();
    let gone = old
        .iter()
        .map(|e| e.name.as_str())
        .collect::<HashSet<_>>()
        .difference(&new_names)
        .count();
    let mut counted = format!(
        "{} of {} new or changed",
        changed(old, new),
        entries_text(new.len())
    );
    let drawn: HashSet<&str> = (old.iter())
        .filter(|e| drawn_of(e).is_some())
        .map(|e| e.name.as_str())
        .collect();
    let stopped: Vec<&str> = (new.iter())
        .filter(|e| {
            drawn.contains(e.name.as_str()) && matches!(e.result, Some(golden::Result::Error(_)))
        })
        .map(|e| e.name.as_str())
        .collect();
    if !stopped.is_empty() {
        let _ = write!(
            counted,
            ", {} stopped drawing ({})",
            stopped.len(),
            stopped.join(", ")
        );
    }
    if gone > 0 {
        let _ = write!(counted, ", {gone} no longer drawn");
    }
    counted
}

/// The descriptors of golden.proto and of the files that it imports, which
/// the build writes (BUILD.bazel's `golden_descriptors`).
static DESCRIPTORS: &[u8] = include_bytes!(env!("GOLDEN_DESCRIPTORS"));

static POOL: LazyLock<Arc<DescriptorPool>> = LazyLock::new(|| {
    Arc::new(DescriptorPool::decode(DESCRIPTORS).expect("golden.proto's descriptors decode"))
});

/// `drawing` in Python's text format, for a diff of two (`--dump`): a
/// field a line, each message that holds no repeated message, at any depth,
/// on a line of its own, so that a diff of two shows each
/// shape, pin, placement, device and rectangle that changed whole.
pub fn dumped(drawing: &Drawing) -> String {
    let pool = Arc::clone(&POOL);
    let index = pool
        .message_index("ledare.Drawing")
        .expect("golden.proto's descriptors hold ledare.Drawing");
    let options = DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .with_unknown_field_limit(usize::MAX);
    let message =
        DynamicMessage::decode_with_options(pool, index, &drawing.encode_to_vec(), &options)
            .expect("a Drawing's own bytes decode");
    let mut out = String::new();
    printed(&message, 0, &mut out);
    out
}

/// Whether `message` holds no repeated message, at any depth (`_flat`).
fn flat(message: &dyn ReflectMessage) -> bool {
    let mut kept = true;
    message.for_each_set(&mut |field, value| match (field.kind(), value) {
        (FieldKind::List(SingularKind::Message(_)) | FieldKind::Map { .. }, _) => kept = false,
        (FieldKind::Singular(SingularKind::Message(_)), ValueRef::Message(sub)) => {
            kept &= flat(&*sub);
        }
        _ => {}
    });
    kept
}

/// `message`, indented by `indent`, as Python's printer prints it with a
/// formatter of flat messages: on one line where it is flat, else a field
/// a line.
fn printed(message: &dyn ReflectMessage, indent: usize, out: &mut String) {
    if flat(message) {
        let _ = writeln!(out, "{:indent$}{}", "", one_line_of(message).trim_end());
        return;
    }
    message.for_each_set(&mut |field, value| {
        let name = field.name().to_string();
        match (field.kind(), value) {
            (FieldKind::Singular(kind), value) => printed_field(&name, kind, value, indent, out),
            (FieldKind::List(kind), ValueRef::List(list)) => {
                list.for_each(&mut |element| printed_field(&name, kind, element, indent, out));
            }
            (kind, value) => unreachable!("a field of {kind:?} of golden.proto holds {value:?}"),
        }
    });
}

fn printed_field(
    name: &str,
    kind: SingularKind,
    value: ValueRef<'_>,
    indent: usize,
    out: &mut String,
) {
    match value {
        ValueRef::Message(sub) => {
            let _ = writeln!(out, "{:indent$}{name} {{", "");
            printed(&*sub, indent + 2, out);
            let _ = writeln!(out, "{:indent$}}}", "");
        }
        value => {
            let _ = writeln!(out, "{:indent$}{name}: {}", "", scalar(kind, value));
        }
    }
}

/// `message`'s fields on one line, each followed by a space, as
/// `MessageToString(as_one_line=True)` writes them before it strips the
/// last.
fn one_line_of(message: &dyn ReflectMessage) -> String {
    let mut out = String::new();
    message.for_each_set(&mut |field, value| {
        let name = field.name().to_string();
        let mut element = |kind: SingularKind, value: ValueRef<'_>| match value {
            ValueRef::Message(sub) => {
                let _ = write!(out, "{name} {{ {}}} ", one_line_of(&*sub));
            }
            value => {
                let _ = write!(out, "{name}: {} ", scalar(kind, value));
            }
        };
        match (field.kind(), value) {
            (FieldKind::Singular(kind), value) => element(kind, value),
            (FieldKind::List(kind), ValueRef::List(list)) => {
                list.for_each(&mut |item| element(kind, item));
            }
            (kind, value) => unreachable!("a field of {kind:?} of golden.proto holds {value:?}"),
        }
    });
    out
}

/// A value that isn't a message, as Python's `PrintFieldValue` writes it,
/// a string as the bytes of its UTF-8 (`as_utf8=False`).
fn scalar(kind: SingularKind, value: ValueRef<'_>) -> String {
    match value {
        ValueRef::Bool(value) => String::from(if value { "true" } else { "false" }),
        ValueRef::I32(value) => value.to_string(),
        ValueRef::I64(value) => value.to_string(),
        ValueRef::U32(value) => value.to_string(),
        ValueRef::U64(value) => value.to_string(),
        ValueRef::F64(value) => ledare_literals::float(value),
        ValueRef::F32(value) => {
            if value.is_nan() {
                return "nan".to_owned();
            }
            let shortest = (6..)
                .map(|precision| {
                    python_format::format_general(f64::from(value), precision)
                        .parse::<f64>()
                        .expect("Python's \"g\" of a float reads as a double")
                })
                .find(|rounded| *rounded as f32 == value)
                .expect("nine significant digits read back as any float");
            ledare_literals::float(shortest)
        }
        ValueRef::String(value) => format!("\"{}\"", escaped(value)),
        ValueRef::Bytes(value) => format!("\"{}\"", escaped_bytes(value)),
        ValueRef::EnumNumber(number) => match kind {
            SingularKind::Enum(index) => match POOL.enumeration(index).value(number) {
                Some(value) => value.name().to_owned(),
                None => number.to_string(),
            },
            kind => unreachable!("an enum's number in a field of {kind:?}"),
        },
        value => unreachable!("{value:?} isn't a scalar"),
    }
}

/// The arguments that every golden test takes (block_golden.py's `parser`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Args {
    pub golden: String,
    pub source: String,
    pub target: String,
    /// The canonical name of the repository whose source holds the golden
    /// file, of a block of another module than the main one; empty for the
    /// main repository's, whose workspace `bazel run` runs in.
    pub repository: String,
    pub spdx_header: String,
    pub update: bool,
    pub written: PathBuf,
    pub dump: PathBuf,
}

/// The variables of where a test runs that `run` reads: `bazel run`'s
/// workspace and working directory, and the test's outputs' directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    pub workspace: Option<String>,
    pub working: Option<String>,
    pub outputs: Option<String>,
}

/// `path` joined to `directory`, as a `Path` joins and keeps them, preserving
/// raw non-UTF-8 path bytes.
fn joined_os(directory: &OsStr, path: &OsStr) -> PathBuf {
    let dir_bytes = directory.as_bytes();
    let path_bytes = path.as_bytes();
    let whole: Vec<u8> = if path_bytes.starts_with(b"/") {
        path_bytes.to_vec()
    } else {
        let mut combined = Vec::with_capacity(dir_bytes.len() + 1 + path_bytes.len());
        combined.extend_from_slice(dir_bytes);
        combined.push(b'/');
        combined.extend_from_slice(path_bytes);
        combined
    };
    let root: &[u8] = if whole.starts_with(b"//") && !whole.starts_with(b"///") {
        b"//"
    } else if whole.starts_with(b"/") {
        b"/"
    } else {
        b""
    };
    let mut kept = root.to_vec();
    let mut first = true;
    for part in whole.split(|&b| b == b'/') {
        if part.is_empty() || part == b"." {
            continue;
        }
        if !first {
            kept.push(b'/');
        }
        kept.extend_from_slice(part);
        first = false;
    }
    if kept.is_empty() {
        PathBuf::from(".")
    } else {
        PathBuf::from(OsString::from_vec(kept))
    }
}

/// `path` joined to `directory`, as a `Path` joins and keeps them.
fn joined(directory: &str, path: &str) -> PathBuf {
    joined_os(OsStr::new(directory), OsStr::new(path))
}

fn written(path: &Path, content: &str) -> Result<(), Raised> {
    std::fs::write(path, content).map_err(|error| os_raised(&error, path))
}

fn made(path: &Path) -> Result<(), Raised> {
    std::fs::create_dir_all(path).map_err(|error| os_raised(&error, path))
}

/// Writes each drawn entry's Drawing into `directory`, a textproto named
/// after the entry; the ValueError of two entries
/// whose names give one file.
fn dump(entries: &[Entry], directory: &Path, out: &mut String) -> Result<(), Raised> {
    let mut files: Vec<(String, &Entry)> = Vec::new();
    for entry in entries {
        if entry.drawing.is_none() {
            continue;
        }
        let file: String = entry
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '_' | '.' | '+' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>()
            + ".txtpb";
        match files.iter().find(|(name, _)| *name == file) {
            Some((_, known)) => {
                return Err(raised(
                    "ValueError",
                    format!(
                        "{} and {} would both be {file}",
                        ledare_literals::quoted(&known.name),
                        ledare_literals::quoted(&entry.name)
                    ),
                ));
            }
            None => files.push((file, entry)),
        }
    }
    made(directory)?;
    for (file, entry) in &files {
        let drawing = entry.drawing.as_ref().expect("a drawn entry");
        written(&directory.join(file), &dumped(drawing))?;
    }
    let _ = writeln!(
        out,
        "Wrote the Drawings of {} to {}",
        entries_text(files.len()),
        directory.display()
    );
    Ok(())
}

/// Where Bazel keeps the outputs of the test `target`, in the workspace.
fn test_outputs(target: &str, shard: &Shard) -> String {
    let label = target.strip_prefix("//").unwrap_or(target);
    let (package, name) = label.split_once(':').unwrap_or((label, ""));
    let mut directory = format!("bazel-testlogs/{package}/{name}");
    if shard.count > 1 {
        let _ = write!(directory, "/shard_{}_of_{}", shard.index + 1, shard.count);
    }
    directory + "/test.outputs"
}

/// Why `--update` refuses a golden file of another module's repository:
/// it writes `source` into the workspace that `bazel run` runs in, the main
/// repository's, where that module's sources aren't, so it would write
/// another file there.
pub fn other_repository(args: &Args) -> String {
    format!(
        "--update writes {} into the workspace that bazel run runs in, but {} is \
         of another module, @@{}, whose sources aren't there: update its golden \
         file in that module's own workspace",
        args.source, args.target, args.repository
    )
}

/// A test's run: compares the entries that `entries` makes with the
/// golden file, whose text `golden_text` reads, or writes it with
/// `--update`, wording each into `out`; the exit status.
/// A golden file that can't be parsed fails the test, and `--update` writes
/// it anew. Of a shard, the entries are its own, and so are the golden
/// file's that they are compared with.
pub fn run(
    args: &Args,
    entries: &mut dyn FnMut() -> Result<Vec<Entry>, Raised>,
    shard: &Shard,
    golden_text: &mut dyn FnMut() -> Result<Option<String>, Raised>,
    place: &Place,
    out: &mut String,
) -> Result<i32, Raised> {
    if args.update && !args.repository.is_empty() {
        let _ = writeln!(out, "{}", other_repository(args));
        return Ok(2);
    }
    if args.update && shard.count > 1 {
        let _ = writeln!(
            out,
            "--update needs every entry: run it unsharded, with bazel run \
             --test_sharding_strategy=disabled"
        );
        return Ok(2);
    }
    let entries = entries()?;
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for e in &entries {
        *seen.entry(e.name.as_str()).or_default() += 1;
    }
    let mut repeated: Vec<&str> = seen
        .iter()
        .filter(|(_, n)| **n > 1)
        .map(|(n, _)| *n)
        .collect();
    if !repeated.is_empty() {
        repeated.sort_unstable();
        return Err(raised(
            "ValueError",
            format!("entries named more than once: {}", repeated.join(", ")),
        ));
    }
    if !args.dump.as_os_str().is_empty() {
        let directory = joined_os(
            OsStr::new(place.working.as_deref().unwrap_or(".")),
            args.dump.as_os_str(),
        );
        dump(&entries, &directory, out)?;
    }
    let new: Vec<Golden> = entries.iter().map(golden).collect();
    let (old, unreadable) = match golden_text()? {
        None => (None, String::new()),
        Some(content) => match parse(&content) {
            Ok(old) => (Some(old), String::new()),
            Err(error) => (None, format!("{} can't be parsed: {error}", args.source)),
        },
    };
    let old = old.map(|old| shard.select(&old));
    let none: Vec<Golden> = Vec::new();
    let found = differences(old.as_ref().unwrap_or(&none), &new);
    let count = tally(old.as_ref().unwrap_or(&none), &new);
    let mut content = args.spdx_header.clone();
    content.push_str(&text(&new, &args.target));
    if args.update {
        let Some(workspace) = place.workspace.as_deref().filter(|w| !w.is_empty()) else {
            let _ = writeln!(
                out,
                "--update writes into the source tree: run it with bazel run"
            );
            return Ok(2);
        };
        let destination = joined(workspace, &args.source);
        if let Some(parent) = destination.parent() {
            made(parent)?;
        }
        written(&destination, &content)?;
        if !args.written.as_os_str().is_empty() {
            use std::io::Write as _;
            // As Python's `Path` keeps it, without a trailing slash.
            let path = joined_os(OsStr::new("."), args.written.as_os_str());
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .and_then(|mut file| file.write_all(format!("{}\n", args.source).as_bytes()))
                .map_err(|error| os_raised(&error, &path))?;
        }
        if !unreadable.is_empty() {
            let _ = writeln!(out, "{unreadable}");
            let _ = writeln!(
                out,
                "Wrote {} anew: {}",
                args.source,
                entries_text(new.len())
            );
            return Ok(0);
        }
        if old.is_none() {
            let _ = writeln!(out, "Wrote {}: {}", args.source, entries_text(new.len()));
            return Ok(0);
        }
        let _ = writeln!(out, "Wrote {}: {count}", args.source);
        for line in &found {
            let _ = writeln!(out, "  {line}");
        }
        return Ok(0);
    }
    if old.is_some() && found.is_empty() {
        let _ = writeln!(out, "{}, as in {}", entries_text(new.len()), args.source);
        return Ok(0);
    }
    let unsharded = if shard.count > 1 {
        " --test_sharding_strategy=disabled"
    } else {
        ""
    };
    // Another module's target is run in that module's own workspace, by the
    // label that it has there, `//pkg:target`, not this one's `@@repo//...`.
    let target = if args.repository.is_empty() {
        args.target.as_str()
    } else {
        args.target
            .find("//")
            .map_or(args.target.as_str(), |at| &args.target[at..])
    };
    let command = format!("bazel run{unsharded} {target}");
    let source = Path::new(&args.source);
    let mut file = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if shard.count > 1 {
        let stem = source
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let suffix = source
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        file = format!(
            "{stem}.shard_{}_of_{}{suffix}",
            shard.index + 1,
            shard.count
        );
    }
    let outputs = place.outputs.as_deref().filter(|o| !o.is_empty());
    if let Some(outputs) = outputs {
        written(&joined(outputs, &file), &content)?;
    }
    if !unreadable.is_empty() {
        let _ = writeln!(out, "{unreadable}");
        let _ = writeln!(out, "If a merge left conflicts in it, write it anew with");
    } else if old.is_none() {
        let _ = writeln!(out, "{} doesn't exist yet: create it with", args.source);
    } else {
        let _ = writeln!(
            out,
            "{} differs from what was drawn ({count}):",
            args.source
        );
        for line in &found {
            let _ = writeln!(out, "  {line}");
        }
        let _ = writeln!(
            out,
            "To see which shapes changed, write each entry's Drawing to a"
        );
        let _ = writeln!(out, "directory before and after the change, and diff them:");
        let _ = writeln!(out, "  {command} -- --dump=<directory>");
        if outputs.is_some() {
            if shard.count > 1 {
                let _ = writeln!(out, "This shard's partial golden file, with every error in");
            } else {
                let _ = writeln!(
                    out,
                    "The golden file this test would write, with every error in"
                );
            }
            let _ = writeln!(out, "full, is {}/{file}", test_outputs(&args.target, shard));
        }
        let _ = writeln!(
            out,
            "If the change is intended, update every golden file with"
        );
    }
    let _ = writeln!(out, "  {UPDATE_ALL}");
    let _ = writeln!(out, "or this one with\n  {command} -- --update");
    // Another module's golden file is written in that module's workspace,
    // as `--update` refuses it in this one (`other_repository`).
    if !args.repository.is_empty() {
        let _ = writeln!(
            out,
            "in the workspace of @@{}, another module's, whose golden file --update \
             refuses to write here",
            args.repository
        );
    }
    Ok(1)
}
