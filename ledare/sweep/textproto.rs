// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A message in protobuf's text format read as Python's protobuf reads it,
//! `text_format.Parse`, into the message's wire bytes, by its descriptor:
//! the spec reports' shards, which the runner writes as Python's protobuf
//! writes them (`reports::text_format`), and a sweep's manifest, which
//! Starlark's `proto.encode_text` writes. A field by its name, a message
//! within braces or angle brackets, its colon optional, a scalar after a
//! colon, a repeated field's elements one a field or in brackets, a map's
//! entry as a message of its `key` and `value`, an enum by its value's
//! name or number, a string of its adjacent literals with C's escapes, and
//! `#` to the line's end a comment. A field unknown to the message, an
//! extension, a group, or a singular field given twice, which Python
//! refuses too, is refused. The bytes are as protobuf's wire format holds
//! them, each repeated scalar unpacked, which every decoder reads.

use std::fmt;

use buffa_descriptor::{DescriptorPool, FieldKind, MessageIndex, ScalarType, SingularKind};

/// Why a text can't be read, with its line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Name(String),
    Number(String),
    Text(Vec<u8>),
    Mark(char),
}

struct Tokens<'a> {
    text: &'a [u8],
    at: usize,
    line: usize,
    peeked: Option<(Token, usize)>,
}

impl<'a> Tokens<'a> {
    fn new(text: &'a str) -> Tokens<'a> {
        Tokens {
            text: text.as_bytes(),
            at: 0,
            line: 1,
            peeked: None,
        }
    }

    fn failed(&self, line: usize, said: impl fmt::Display) -> Error {
        Error(format!("{line}: {said}"))
    }

    fn skip(&mut self) {
        while self.at < self.text.len() {
            match self.text[self.at] {
                b'\n' => {
                    self.line += 1;
                    self.at += 1;
                }
                b' ' | b'\t' | b'\r' | b'\x0b' | b'\x0c' => self.at += 1,
                b'#' => {
                    while self.at < self.text.len() && self.text[self.at] != b'\n' {
                        self.at += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Result<Option<&Token>, Error> {
        if self.peeked.is_none()
            && let Some(found) = self.read()?
        {
            self.peeked = Some(found);
        }
        Ok(self.peeked.as_ref().map(|(token, _)| token))
    }

    fn next(&mut self) -> Result<Option<(Token, usize)>, Error> {
        if let Some(found) = self.peeked.take() {
            return Ok(Some(found));
        }
        self.read()
    }

    fn read(&mut self) -> Result<Option<(Token, usize)>, Error> {
        self.skip();
        let Some(&first) = self.text.get(self.at) else {
            return Ok(None);
        };
        let line = self.line;
        let start = self.at;
        if first.is_ascii_alphabetic() || first == b'_' {
            while self
                .text
                .get(self.at)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
            {
                self.at += 1;
            }
            let name = String::from_utf8_lossy(&self.text[start..self.at]).into_owned();
            return Ok(Some((Token::Name(name), line)));
        }
        if first.is_ascii_digit() || first == b'.' || first == b'-' || first == b'+' {
            self.at += 1;
            while let Some(&c) = self.text.get(self.at) {
                let exponent_sign = (c == b'+' || c == b'-')
                    && matches!(self.text[self.at - 1], b'e' | b'E')
                    && !self.text[start..self.at].starts_with(b"0x")
                    && !self.text[start..self.at].starts_with(b"-0x");
                if c.is_ascii_alphanumeric() || c == b'.' || c == b'_' || exponent_sign {
                    self.at += 1;
                } else {
                    break;
                }
            }
            let number = String::from_utf8_lossy(&self.text[start..self.at]).into_owned();
            return Ok(Some((Token::Number(number), line)));
        }
        if first == b'"' || first == b'\'' {
            let mut bytes = Vec::new();
            // Adjacent literals are one string.
            loop {
                self.literal(&mut bytes)?;
                self.skip();
                match self.text.get(self.at) {
                    Some(b'"' | b'\'') => {}
                    _ => break,
                }
            }
            return Ok(Some((Token::Text(bytes), line)));
        }
        self.at += 1;
        match first {
            b'{' | b'}' | b'<' | b'>' | b':' | b'[' | b']' | b',' | b';' => {
                Ok(Some((Token::Mark(first as char), line)))
            }
            other => Err(self.failed(line, format!("unexpected {:?}", other as char))),
        }
    }

    /// A quoted literal at `at`, its escapes decoded, appended to `bytes`.
    fn literal(&mut self, bytes: &mut Vec<u8>) -> Result<(), Error> {
        let quote = self.text[self.at];
        let line = self.line;
        self.at += 1;
        loop {
            let Some(&c) = self.text.get(self.at) else {
                return Err(self.failed(line, "a string that doesn't end"));
            };
            self.at += 1;
            match c {
                b'\n' => return Err(self.failed(line, "a string that doesn't end on its line")),
                _ if c == quote => return Ok(()),
                b'\\' => self.escape(bytes, line)?,
                _ => bytes.push(c),
            }
        }
    }

    fn escape(&mut self, bytes: &mut Vec<u8>, line: usize) -> Result<(), Error> {
        let Some(&c) = self.text.get(self.at) else {
            return Err(self.failed(line, "an escape at the text's end"));
        };
        self.at += 1;
        let simple = match c {
            b'a' => Some(0x07),
            b'b' => Some(0x08),
            b'f' => Some(0x0c),
            b'n' => Some(b'\n'),
            b'r' => Some(b'\r'),
            b't' => Some(b'\t'),
            b'v' => Some(0x0b),
            b'\\' | b'\'' | b'"' | b'?' => Some(c),
            _ => None,
        };
        if let Some(byte) = simple {
            bytes.push(byte);
            return Ok(());
        }
        let digits = |tokens: &mut Tokens<'_>, most: usize, radix: u32| {
            let start = tokens.at;
            while tokens.at - start < most
                && tokens
                    .text
                    .get(tokens.at)
                    .is_some_and(|d| (*d as char).is_digit(radix))
            {
                tokens.at += 1;
            }
            u32::from_str_radix(
                &String::from_utf8_lossy(&tokens.text[start..tokens.at]),
                radix,
            )
            .ok()
        };
        match c {
            b'0'..=b'7' => {
                self.at -= 1;
                let value = digits(self, 3, 8).unwrap_or(0);
                bytes.push((value & 0xff) as u8);
            }
            b'x' | b'X' => {
                let value =
                    digits(self, 2, 16).ok_or_else(|| self.failed(line, "\\x without digits"))?;
                bytes.push(value as u8);
            }
            b'u' | b'U' => {
                // Exactly four hex digits, or eight, and a character, not a
                // surrogate, as Python's protobuf reads them.
                let count = if c == b'u' { 4 } else { 8 };
                let start = self.at;
                self.at += count;
                let written = self
                    .text
                    .get(start..self.at)
                    .filter(|written| written.iter().all(u8::is_ascii_hexdigit))
                    .ok_or_else(|| {
                        self.failed(line, format!("\\{} without {count} hex digits", c as char))
                    })?;
                let code = u32::from_str_radix(&String::from_utf8_lossy(written), 16)
                    .map_err(|_| self.failed(line, "an escape's hex digits"))?;
                let found = char::from_u32(code)
                    .ok_or_else(|| self.failed(line, format!("no character U+{code:X}")))?;
                let mut buffer = [0; 4];
                bytes.extend_from_slice(found.encode_utf8(&mut buffer).as_bytes());
            }
            other => {
                return Err(self.failed(line, format!("an unknown escape \\{}", other as char)));
            }
        }
        Ok(())
    }
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn tag(out: &mut Vec<u8>, number: u32, wire: u8) {
    varint(out, (u64::from(number) << 3) | u64::from(wire));
}

fn delimited(out: &mut Vec<u8>, number: u32, bytes: &[u8]) {
    tag(out, number, 2);
    varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// An integer of the text, decimal, hexadecimal or octal, signed.
fn integer(text: &str) -> Option<i128> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let magnitude = if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        i128::from_str_radix(hex, 16).ok()?
    } else if digits.len() > 1 && digits.starts_with('0') {
        i128::from_str_radix(&digits[1..], 8).ok()?
    } else {
        if !digits.bytes().all(|c| c.is_ascii_digit()) || digits.is_empty() {
            return None;
        }
        digits.parse::<i128>().ok()?
    };
    Some(if negative { -magnitude } else { magnitude })
}

/// A float of the text, as Python's protobuf reads one: a number, with
/// an `f` after it or not, or `inf`, `infinity` or `nan`, any case, signed.
fn float(text: &str) -> Option<f64> {
    let lowered = text.to_ascii_lowercase();
    let (negative, rest) = match lowered.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, lowered.as_str()),
    };
    let value = match rest {
        "inf" | "infinity" | "inff" | "infinityf" => f64::INFINITY,
        "nan" | "nanf" => f64::NAN,
        _ => {
            if let Some(found) = integer(rest).filter(|_| rest.starts_with("0x")) {
                found as f64
            } else {
                let number = rest.strip_suffix('f').unwrap_or(rest);
                if number.is_empty()
                    || !number
                        .bytes()
                        .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'+' | b'-'))
                {
                    return None;
                }
                number.parse::<f64>().ok()?
            }
        }
    };
    Some(if negative { -value } else { value })
}

struct Reader<'p, 't> {
    pool: &'p DescriptorPool,
    tokens: Tokens<'t>,
}

impl Reader<'_, '_> {
    fn expect(&mut self, mark: char) -> Result<(), Error> {
        match self.tokens.next()? {
            Some((Token::Mark(found), _)) if found == mark => Ok(()),
            Some((found, line)) => Err(self
                .tokens
                .failed(line, format!("{mark} expected, not {found:?}"))),
            None => Err(Error(format!("{mark} expected at the text's end"))),
        }
    }

    fn take_mark(&mut self, mark: char) -> Result<bool, Error> {
        if self.tokens.peek()? == Some(&Token::Mark(mark)) {
            self.tokens.next()?;
            return Ok(true);
        }
        Ok(false)
    }

    /// The fields of message `index` up to `end` (a closing mark, or None
    /// for the text's end), as wire bytes.
    fn message(&mut self, index: MessageIndex, end: Option<char>) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        let mut seen: Vec<u32> = Vec::new();
        loop {
            let Some((token, line)) = self.tokens.next()? else {
                return match end {
                    None => Ok(out),
                    Some(mark) => Err(Error(format!("{mark} expected at the text's end"))),
                };
            };
            let name = match token {
                Token::Mark(mark) if Some(mark) == end => return Ok(out),
                Token::Name(name) => name,
                other => {
                    return Err(self
                        .tokens
                        .failed(line, format!("a field's name expected, not {other:?}")));
                }
            };
            let descriptor = self.pool.message(index);
            let Some(field) = descriptor.field_by_name(&name) else {
                return Err(self.tokens.failed(
                    line,
                    format!(
                        "Message type \"{}\" has no field named \"{name}\".",
                        descriptor.full_name()
                    ),
                ));
            };
            let (number, kind, delimited_group) =
                (field.number(), field.kind(), field.is_delimited());
            if delimited_group
                && matches!(
                    kind,
                    FieldKind::Singular(SingularKind::Message(_))
                        | FieldKind::List(SingularKind::Message(_))
                )
            {
                return Err(self.tokens.failed(
                    line,
                    format!("{name}: a group, which no message of Ledare's has"),
                ));
            }
            if let FieldKind::Singular(_) = kind {
                if seen.contains(&number) {
                    return Err(self.tokens.failed(
                        line,
                        format!(
                            "Message type \"{}\" should not have multiple \"{name}\" fields.",
                            descriptor.full_name()
                        ),
                    ));
                }
                seen.push(number);
            }
            match kind {
                FieldKind::Singular(element) => self.value(&mut out, number, element, line)?,
                FieldKind::List(element) => {
                    let message = matches!(element, SingularKind::Message(_));
                    let colon = self.take_mark(':')?;
                    if (colon || message) && self.take_mark('[')? {
                        if !self.take_mark(']')? {
                            loop {
                                self.element(&mut out, number, element, line)?;
                                if self.take_mark(']')? {
                                    break;
                                }
                                self.expect(',')?;
                            }
                        }
                    } else {
                        self.element(&mut out, number, element, line)?;
                    }
                }
                FieldKind::Map { key, value } => {
                    self.take_mark(':')?;
                    let close = self.open()?;
                    let entry = self.entry(key, value, close)?;
                    delimited(&mut out, number, &entry);
                }
            }
            // A field's separator.
            if !self.take_mark(',')? {
                self.take_mark(';')?;
            }
        }
    }

    /// The opening of a message's fields, `{` or `<`, and its closing mark.
    fn open(&mut self) -> Result<char, Error> {
        match self.tokens.next()? {
            Some((Token::Mark('{'), _)) => Ok('}'),
            Some((Token::Mark('<'), _)) => Ok('>'),
            Some((found, line)) => Err(self
                .tokens
                .failed(line, format!("{{ expected, not {found:?}"))),
            None => Err(Error("{ expected at the text's end".to_owned())),
        }
    }

    /// A singular field's value, after its name: its colon, then its value.
    fn value(
        &mut self,
        out: &mut Vec<u8>,
        number: u32,
        element: SingularKind,
        line: usize,
    ) -> Result<(), Error> {
        let colon = self.take_mark(':')?;
        if !colon && !matches!(element, SingularKind::Message(_)) {
            return Err(self.tokens.failed(line, "':' expected"));
        }
        self.element(out, number, element, line)
    }

    /// One value of a field, of a repeated one's elements too.
    fn element(
        &mut self,
        out: &mut Vec<u8>,
        number: u32,
        element: SingularKind,
        line: usize,
    ) -> Result<(), Error> {
        match element {
            SingularKind::Message(index) => {
                let close = self.open()?;
                let bytes = self.message(index, Some(close))?;
                delimited(out, number, &bytes);
                Ok(())
            }
            SingularKind::Enum(index) => {
                let (token, at) = self
                    .tokens
                    .next()?
                    .ok_or_else(|| Error("a value expected at the text's end".to_owned()))?;
                let enumeration = self.pool.enumeration(index);
                let value = match &token {
                    Token::Name(name) => enumeration
                        .value_by_name(name)
                        .map(|found| found.number())
                        .ok_or_else(|| {
                            self.tokens.failed(
                                at,
                                format!(
                                    "Enum type \"{}\" has no value named {name}.",
                                    enumeration.full_name()
                                ),
                            )
                        })?,
                    Token::Number(text) => integer(text)
                        .and_then(|found| i32::try_from(found).ok())
                        .ok_or_else(|| {
                            self.tokens
                                .failed(at, format!("{text}: not an enum's number"))
                        })?,
                    other => {
                        return Err(self
                            .tokens
                            .failed(at, format!("an enum's value expected, not {other:?}")));
                    }
                };
                tag(out, number, 0);
                varint(out, i64::from(value) as u64);
                Ok(())
            }
            SingularKind::Scalar(scalar) => self.scalar(out, number, scalar, line),
        }
    }

    fn scalar(
        &mut self,
        out: &mut Vec<u8>,
        number: u32,
        scalar: ScalarType,
        line: usize,
    ) -> Result<(), Error> {
        let (token, at) = self.tokens.next()?.ok_or_else(|| {
            self.tokens
                .failed(line, "a value expected at the text's end")
        })?;
        let wrong = |what: &str| {
            self.tokens
                .failed(at, format!("{what} expected, not {token:?}"))
        };
        match scalar {
            ScalarType::String | ScalarType::Bytes => {
                let Token::Text(bytes) = &token else {
                    return Err(wrong("a string"));
                };
                if scalar == ScalarType::String && std::str::from_utf8(bytes).is_err() {
                    return Err(self.tokens.failed(at, "a string that isn't UTF-8"));
                }
                delimited(out, number, bytes);
            }
            ScalarType::Double | ScalarType::Float => {
                let value = match &token {
                    Token::Number(text) => float(text),
                    Token::Name(text) => float(text),
                    _ => None,
                }
                .ok_or_else(|| wrong("a float"))?;
                if scalar == ScalarType::Double {
                    tag(out, number, 1);
                    out.extend_from_slice(&value.to_le_bytes());
                } else {
                    tag(out, number, 5);
                    out.extend_from_slice(&(value as f32).to_le_bytes());
                }
            }
            ScalarType::Bool => {
                let value = match &token {
                    Token::Name(text) => match text.as_str() {
                        "true" | "True" | "t" => true,
                        "false" | "False" | "f" => false,
                        _ => return Err(wrong("a bool")),
                    },
                    Token::Number(text) => match integer(text) {
                        Some(1) => true,
                        Some(0) => false,
                        _ => return Err(wrong("a bool")),
                    },
                    _ => return Err(wrong("a bool")),
                };
                tag(out, number, 0);
                varint(out, u64::from(value));
            }
            _ => {
                let Token::Number(text) = &token else {
                    return Err(wrong("an integer"));
                };
                let value = integer(text).ok_or_else(|| wrong("an integer"))?;
                let (least, most) = match scalar {
                    ScalarType::Int32 | ScalarType::Sint32 | ScalarType::Sfixed32 => {
                        (i128::from(i32::MIN), i128::from(i32::MAX))
                    }
                    ScalarType::Uint32 | ScalarType::Fixed32 => (0, i128::from(u32::MAX)),
                    ScalarType::Uint64 | ScalarType::Fixed64 => (0, i128::from(u64::MAX)),
                    _ => (i128::from(i64::MIN), i128::from(i64::MAX)),
                };
                if value < least || value > most {
                    return Err(self
                        .tokens
                        .failed(at, format!("{text}: out of the field's range")));
                }
                match scalar {
                    ScalarType::Sint32 | ScalarType::Sint64 => {
                        let signed = value as i64;
                        tag(out, number, 0);
                        varint(out, ((signed << 1) ^ (signed >> 63)) as u64);
                    }
                    ScalarType::Fixed32 | ScalarType::Sfixed32 => {
                        tag(out, number, 5);
                        out.extend_from_slice(&(value as u32).to_le_bytes());
                    }
                    ScalarType::Fixed64 | ScalarType::Sfixed64 => {
                        tag(out, number, 1);
                        out.extend_from_slice(&(value as u64).to_le_bytes());
                    }
                    _ => {
                        tag(out, number, 0);
                        varint(out, value as u64);
                    }
                }
            }
        }
        Ok(())
    }

    /// A map's entry, `key` and `value`, up to `close`, as its message's
    /// bytes.
    fn entry(
        &mut self,
        key: ScalarType,
        value: SingularKind,
        close: char,
    ) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        loop {
            let Some((token, line)) = self.tokens.next()? else {
                return Err(Error(format!("{close} expected at the text's end")));
            };
            match token {
                Token::Mark(mark) if mark == close => return Ok(out),
                Token::Name(name) if name == "key" => {
                    self.expect(':')?;
                    self.scalar(&mut out, 1, key, line)?;
                }
                Token::Name(name) if name == "value" => self.value(&mut out, 2, value, line)?,
                other => {
                    return Err(self.tokens.failed(
                        line,
                        format!("a map entry's key or value expected, not {other:?}"),
                    ));
                }
            }
            if !self.take_mark(',')? {
                self.take_mark(';')?;
            }
        }
    }
}

/// `text`, a `name` message in the text format, as the wire bytes of the
/// message, by the descriptors of `pool`.
pub fn wire(pool: &DescriptorPool, name: &str, text: &str) -> Result<Vec<u8>, Error> {
    let index = pool
        .message_index(name)
        .ok_or_else(|| Error(format!("no message {name} in the descriptors")))?;
    let mut reader = Reader {
        pool,
        tokens: Tokens::new(text),
    };
    reader.message(index, None)
}
