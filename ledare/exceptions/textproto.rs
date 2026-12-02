// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Strict single-pass protobuf text-format tokenizer and parser for
//! `ledare.Exceptions` (`ledare/exceptions.proto`).
//!
//! Follows the Protobuf Text Format Language Specification with explicit
//! C++/Python compatibility extensions:
//! - Handles LF, CRLF, and standalone CR line endings consistently for both
//!   line numbers and `#` comments.
//! - Decodes standard text-format string escapes (`\a`, `\b`, `\f`, `\n`,
//!   `\r`, `\t`, `\v`, `\?`, `\\`, `\'`, `\"`, octal `\NNN`, hex `\xHH`,
//!   `\uHHHH`, and `\UHHHHHHHH`), plus compatibility extensions for uppercase
//!   `\XHH` hex escapes and `\uHHHH\uHHHH` UTF-16 surrogate pairs.
//! - Accepts standard `float_lit` forms and extends `SignedNumber` with unary
//!   `+` (matching C++/Python protobuf), while rejecting leading-zero decimal
//!   floats (`012`, `004`, `012f`, `012.5`, `012e0`) and Python-only numeric
//!   spellings (`1_000`, `0o77`).
//! - Captures parsed values, exact 1-based source line numbers, and the exact
//!   raw source slice of `at_most` so counted checks reject non-integer
//!   spellings (`4.0`, `1e1`, `+ 4`, `+ # comment\n 4`, `004`) and integers
//!   beyond IEEE 754 double's exact range.

use std::fmt;

/// A parsed value tagged with its 1-based source line number.
#[derive(Debug, Clone, PartialEq)]
pub struct Located<T> {
    pub value: T,
    pub line: usize,
}

/// Parsed `oneof subject` on `ExceptionEntry`.
#[derive(Debug, Clone, PartialEq)]
pub enum Subject {
    Check(Located<String>),
    Guideline(Located<String>),
}

/// Parsed `at_most` double field on `ExceptionItem`.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedDouble {
    pub value: f64,
    pub raw: Option<String>,
    pub line: usize,
}

/// Parsed `ledare.ExceptionItem` with source lines.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedItem {
    pub line: usize,
    pub name: Option<Located<String>>,
    pub at_most: Option<ParsedDouble>,
    pub targets: Vec<Located<String>>,
}

/// Parsed `ledare.GuidelineOutput` with source lines.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedOutput {
    pub line: usize,
    pub name: Option<Located<String>>,
    pub count: Option<Located<i32>>,
}

/// Parsed `ledare.ExceptionEntry` with source lines.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedEntry {
    pub line: usize,
    pub subject: Option<Subject>,
    pub pdks: Vec<Located<String>>,
    pub targets: Vec<Located<String>>,
    pub why: Option<Located<String>>,
    pub items: Vec<ParsedItem>,
    pub outputs: Vec<ParsedOutput>,
}

/// Parsed `ledare.UncheckedEntry` with source lines.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedUnchecked {
    pub line: usize,
    pub check: Option<Located<String>>,
    pub targets: Vec<Located<String>>,
    pub why: Option<Located<String>>,
}

/// Parsed `ledare.TransientFigureEntry` with source lines.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedTransientFigure {
    pub line: usize,
    pub pdks: Vec<Located<String>>,
    pub targets: Vec<Located<String>>,
    pub device_class: Option<Located<String>>,
    pub peak: Option<ParsedDouble>,
    pub duty: Option<ParsedDouble>,
    pub why: Option<Located<String>>,
}

/// Parsed `ledare.EstimateDeclineEntry` with source lines.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedEstimateDecline {
    pub line: usize,
    pub pdks: Vec<Located<String>>,
    pub targets: Vec<Located<String>>,
    pub estimate: Option<Located<String>>,
    pub why: Option<Located<String>>,
}

/// Parsed `ledare.EstimateFigureEntry` with source lines.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedEstimateFigure {
    pub line: usize,
    pub name: Option<Located<String>>,
    pub value: Option<ParsedDouble>,
}

/// Parsed `ledare.EstimateOverrideEntry` with source lines.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedEstimateOverride {
    pub line: usize,
    pub pdks: Vec<Located<String>>,
    pub targets: Vec<Located<String>>,
    pub estimate: Option<Located<String>>,
    pub value: Option<ParsedDouble>,
    pub figures: Vec<ParsedEstimateFigure>,
    pub why: Option<Located<String>>,
}

/// Parsed `ledare.Exceptions` top-level message with source lines.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParsedFile {
    pub targets: Vec<Located<String>>,
    pub known_violations: Vec<ParsedEntry>,
    pub guideline_declines: Vec<ParsedEntry>,
    pub unchecked: Vec<ParsedUnchecked>,
    pub transient_figures: Vec<ParsedTransientFigure>,
    pub estimate_declines: Vec<ParsedEstimateDecline>,
    pub estimate_overrides: Vec<ParsedEstimateOverride>,
}

/// A syntax error from textproto lexing or parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenKind {
    Ident(String),
    Number(String),
    StringBytes(Vec<u8>),
    Punct(char),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    kind: TokenKind,
    line: usize,
    start: usize,
    end: usize,
}

fn hex_value(b: u8) -> Option<u32> {
    match b {
        b'0'..=b'9' => Some(u32::from(b - b'0')),
        b'a'..=b'f' => Some(u32::from(b - b'a') + 10),
        b'A'..=b'F' => Some(u32::from(b - b'A') + 10),
        _ => None,
    }
}

fn read_exact_hex(
    bytes: &[u8],
    pos: &mut usize,
    count: usize,
    line: usize,
) -> Result<u32, ParseError> {
    if *pos + count > bytes.len() {
        return Err(ParseError {
            line,
            message: format!("truncated Unicode escape: expected {count} hex digits"),
        });
    }
    let mut val = 0u32;
    for _ in 0..count {
        let Some(digit) = hex_value(bytes[*pos]) else {
            return Err(ParseError {
                line,
                message: format!(
                    "invalid hex digit in Unicode escape (expected {count} hex digits)"
                ),
            });
        };
        val = (val << 4) | digit;
        *pos += 1;
    }
    Ok(val)
}

fn tokenize(text: &str) -> Result<Vec<Token>, ParseError> {
    let bytes = text.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    let mut line = 1usize;
    let mut tokens = Vec::new();

    while i < n {
        let b = bytes[i];
        match b {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b'\r' => {
                line += 1;
                i += 1;
                if i < n && bytes[i] == b'\n' {
                    i += 1;
                }
            }
            b' ' | b'\t' | 0x0b | 0x0c => {
                i += 1;
            }
            b'#' => {
                while i < n && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
            }
            b'"' | b'\'' => {
                let quote = b;
                let start = i;
                let start_line = line;
                i += 1;
                let mut out = Vec::new();
                let mut closed = false;
                while i < n {
                    let c = bytes[i];
                    if c == quote {
                        i += 1;
                        closed = true;
                        break;
                    }
                    if c == b'\n' || c == b'\r' {
                        return Err(ParseError {
                            line: start_line,
                            message: "unterminated string literal (unescaped newline)".to_string(),
                        });
                    }
                    if c == b'\\' {
                        i += 1;
                        if i >= n {
                            return Err(ParseError {
                                line: start_line,
                                message: "unterminated escape sequence in string literal"
                                    .to_string(),
                            });
                        }
                        let esc = bytes[i];
                        match esc {
                            b'a' => {
                                out.push(0x07);
                                i += 1;
                            }
                            b'b' => {
                                out.push(0x08);
                                i += 1;
                            }
                            b'f' => {
                                out.push(0x0c);
                                i += 1;
                            }
                            b'n' => {
                                out.push(b'\n');
                                i += 1;
                            }
                            b'r' => {
                                out.push(b'\r');
                                i += 1;
                            }
                            b't' => {
                                out.push(b'\t');
                                i += 1;
                            }
                            b'v' => {
                                out.push(0x0b);
                                i += 1;
                            }
                            b'\\' => {
                                out.push(b'\\');
                                i += 1;
                            }
                            b'?' => {
                                out.push(b'?');
                                i += 1;
                            }
                            b'\'' => {
                                out.push(b'\'');
                                i += 1;
                            }
                            b'"' => {
                                out.push(b'"');
                                i += 1;
                            }
                            b'0'..=b'7' => {
                                let mut val = u32::from(esc - b'0');
                                i += 1;
                                for _ in 0..2 {
                                    if i < n && (b'0'..=b'7').contains(&bytes[i]) {
                                        val = (val << 3) | u32::from(bytes[i] - b'0');
                                        i += 1;
                                    } else {
                                        break;
                                    }
                                }
                                if val > 0xff {
                                    return Err(ParseError {
                                        line: start_line,
                                        message: format!(
                                            "octal escape sequence \\{val:o} exceeds 0377"
                                        ),
                                    });
                                }
                                out.push(val as u8);
                            }
                            b'x' | b'X' => {
                                i += 1;
                                let Some(first) = bytes.get(i).copied().and_then(hex_value) else {
                                    return Err(ParseError {
                                        line: start_line,
                                        message: "hex escape sequence \\x requires at least one hex digit"
                                            .to_string(),
                                    });
                                };
                                i += 1;
                                let mut val = first;
                                if let Some(second) = bytes.get(i).copied().and_then(hex_value) {
                                    val = (val << 4) | second;
                                    i += 1;
                                }
                                out.push(val as u8);
                            }
                            b'u' => {
                                i += 1;
                                let unit = read_exact_hex(bytes, &mut i, 4, start_line)?;
                                let ch = if (0xd800..=0xdbff).contains(&unit) {
                                    if i + 2 > n || bytes[i] != b'\\' || bytes[i + 1] != b'u' {
                                        return Err(ParseError {
                                            line: start_line,
                                            message: format!(
                                                "unpaired UTF-16 high surrogate \\u{unit:04x}"
                                            ),
                                        });
                                    }
                                    i += 2;
                                    let low = read_exact_hex(bytes, &mut i, 4, start_line)?;
                                    if !(0xdc00..=0xdfff).contains(&low) {
                                        return Err(ParseError {
                                            line: start_line,
                                            message: format!(
                                                "expected UTF-16 low surrogate after \\u{unit:04x}, got \\u{low:04x}"
                                            ),
                                        });
                                    }
                                    let cp = 0x10000 + ((unit - 0xd800) << 10) + (low - 0xdc00);
                                    char::from_u32(cp).ok_or_else(|| ParseError {
                                        line: start_line,
                                        message: format!("invalid Unicode scalar U+{cp:04X}"),
                                    })?
                                } else if (0xdc00..=0xdfff).contains(&unit) {
                                    return Err(ParseError {
                                        line: start_line,
                                        message: format!(
                                            "unpaired UTF-16 low surrogate \\u{unit:04x}"
                                        ),
                                    });
                                } else {
                                    char::from_u32(unit).ok_or_else(|| ParseError {
                                        line: start_line,
                                        message: format!("invalid Unicode scalar U+{unit:04X}"),
                                    })?
                                };
                                let mut buf = [0u8; 4];
                                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                            }
                            b'U' => {
                                i += 1;
                                let cp = read_exact_hex(bytes, &mut i, 8, start_line)?;
                                let ch = char::from_u32(cp).ok_or_else(|| ParseError {
                                    line: start_line,
                                    message: format!("invalid Unicode scalar \\U{cp:08x}"),
                                })?;
                                let mut buf = [0u8; 4];
                                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                            }
                            _ => {
                                let ch = text[i..].chars().next().unwrap_or('\u{fffd}');
                                return Err(ParseError {
                                    line: start_line,
                                    message: format!("invalid escape sequence '\\{ch}'"),
                                });
                            }
                        }
                    } else {
                        out.push(c);
                        i += 1;
                    }
                }
                if !closed {
                    return Err(ParseError {
                        line: start_line,
                        message: "unterminated string literal".to_string(),
                    });
                }
                tokens.push(Token {
                    kind: TokenKind::StringBytes(out),
                    line: start_line,
                    start,
                    end: i,
                });
            }
            b':' | b'{' | b'}' | b'<' | b'>' | b'[' | b']' | b',' | b';' | b'-' | b'+' => {
                tokens.push(Token {
                    kind: TokenKind::Punct(b as char),
                    line,
                    start: i,
                    end: i + 1,
                });
                i += 1;
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = i;
                i += 1;
                while i < n && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                tokens.push(Token {
                    kind: TokenKind::Ident(text[start..i].to_string()),
                    line,
                    start,
                    end: i,
                });
            }
            b'0'..=b'9' | b'.' => {
                if b == b'.' && !(i + 1 < n && bytes[i + 1].is_ascii_digit()) {
                    return Err(ParseError {
                        line,
                        message: "unexpected '.'".to_string(),
                    });
                }
                let start = i;
                let is_hex = b == b'0' && i + 1 < n && matches!(bytes[i + 1], b'x' | b'X');
                i += 1;
                while i < n
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
                {
                    let prev = bytes[i];
                    i += 1;
                    if !is_hex
                        && matches!(prev, b'e' | b'E')
                        && i < n
                        && matches!(bytes[i], b'+' | b'-')
                    {
                        i += 1;
                    }
                }
                tokens.push(Token {
                    kind: TokenKind::Number(text[start..i].to_string()),
                    line,
                    start,
                    end: i,
                });
            }
            _ => {
                let ch = text[i..].chars().next().unwrap_or('\u{fffd}');
                return Err(ParseError {
                    line,
                    message: format!("unexpected character {:?}", ch),
                });
            }
        }
    }

    Ok(tokens)
}

fn parse_i32_literal(sign: Option<char>, raw_num: &str, line: usize) -> Result<i32, ParseError> {
    let negative = sign == Some('-');
    let (radix, digits) = if let Some(rest) = raw_num
        .strip_prefix("0x")
        .or_else(|| raw_num.strip_prefix("0X"))
    {
        if rest.is_empty() {
            return Err(ParseError {
                line,
                message: format!("invalid integer literal {raw_num:?}"),
            });
        }
        (16, rest)
    } else if raw_num.starts_with('0') && raw_num.len() > 1 {
        (8, &raw_num[1..])
    } else {
        (10, raw_num)
    };

    if !digits.bytes().all(|b| match radix {
        8 => (b'0'..=b'7').contains(&b),
        10 => b.is_ascii_digit(),
        16 => b.is_ascii_hexdigit(),
        _ => false,
    }) {
        return Err(ParseError {
            line,
            message: format!("invalid integer literal {raw_num:?}"),
        });
    }

    let magnitude = u64::from_str_radix(digits, radix).map_err(|_| ParseError {
        line,
        message: format!("integer literal out of 32-bit signed range: {raw_num}"),
    })?;

    if negative {
        let max_neg = (i32::MAX as u64) + 1;
        if magnitude > max_neg {
            return Err(ParseError {
                line,
                message: format!("integer literal out of 32-bit signed range: -{raw_num}"),
            });
        }
        if magnitude == max_neg {
            Ok(i32::MIN)
        } else {
            Ok(-(magnitude as i32))
        }
    } else if magnitude > i32::MAX as u64 {
        Err(ParseError {
            line,
            message: format!("integer literal out of 32-bit signed range: {raw_num}"),
        })
    } else {
        Ok(magnitude as i32)
    }
}

fn is_valid_decimal_float_body(s: &str) -> bool {
    let bytes = s.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    let mut saw_digits_before_dot = false;
    while i < n && bytes[i].is_ascii_digit() {
        saw_digits_before_dot = true;
        i += 1;
    }
    let int_part_len = i;
    if int_part_len > 1 && bytes[0] == b'0' {
        return false;
    }
    let mut saw_digits_after_dot = false;
    if i < n && bytes[i] == b'.' {
        i += 1;
        while i < n && bytes[i].is_ascii_digit() {
            saw_digits_after_dot = true;
            i += 1;
        }
    }
    if !saw_digits_before_dot && !saw_digits_after_dot {
        return false;
    }
    if i < n && matches!(bytes[i], b'e' | b'E') {
        i += 1;
        if i < n && matches!(bytes[i], b'+' | b'-') {
            i += 1;
        }
        let exp_start = i;
        while i < n && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == exp_start {
            return false;
        }
    }
    i == n
}

fn parse_double_number(
    sign: Option<char>,
    raw_num: &str,
    raw_slice: &str,
    line: usize,
) -> Result<ParsedDouble, ParseError> {
    let body = raw_num
        .strip_suffix('f')
        .or_else(|| raw_num.strip_suffix('F'))
        .unwrap_or(raw_num);
    if !is_valid_decimal_float_body(body) {
        return Err(ParseError {
            line,
            message: format!("invalid floating-point literal {raw_num:?}"),
        });
    }
    let mut full = String::with_capacity(body.len() + 1);
    if let Some(s) = sign {
        full.push(s);
    }
    full.push_str(body);

    let value = full.parse::<f64>().map_err(|_| ParseError {
        line,
        message: format!("invalid floating-point literal {raw_slice:?}"),
    })?;
    Ok(ParsedDouble {
        value,
        raw: Some(raw_slice.to_string()),
        line,
    })
}

fn parse_double_ident(
    sign: Option<char>,
    ident: &str,
    raw_slice: &str,
    line: usize,
) -> Result<ParsedDouble, ParseError> {
    let lower = ident.to_ascii_lowercase();
    let base = match lower.as_str() {
        "inf" | "infinity" => f64::INFINITY,
        "nan" => f64::NAN,
        _ => {
            return Err(ParseError {
                line,
                message: format!("expected floating-point number, got identifier {ident:?}"),
            });
        }
    };
    let value = if sign == Some('-') { -base } else { base };
    Ok(ParsedDouble {
        value,
        raw: Some(raw_slice.to_string()),
        line,
    })
}

struct Parser<'a> {
    source: &'a str,
    tokens: Vec<Token>,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str, tokens: Vec<Token>) -> Self {
        Self {
            source,
            tokens,
            pos: 0,
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let tok = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn last_line(&self) -> usize {
        self.tokens.last().map_or(1, |t| t.line)
    }

    fn current_line(&self) -> usize {
        self.peek().map_or_else(|| self.last_line(), |t| t.line)
    }

    fn consume_punct(&mut self, ch: char) -> bool {
        if matches!(self.peek(), Some(Token { kind: TokenKind::Punct(c), .. }) if *c == ch) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_punct(&mut self, ch: char) -> Result<usize, ParseError> {
        match self.next() {
            Some(Token {
                kind: TokenKind::Punct(c),
                line,
                ..
            }) if c == ch => Ok(line),
            Some(tok) => Err(ParseError {
                line: tok.line,
                message: format!("expected '{ch}', got {}", describe_token(&tok.kind)),
            }),
            None => Err(ParseError {
                line: self.last_line(),
                message: format!("expected '{ch}', reached end of file"),
            }),
        }
    }

    fn consume_field_separator(&mut self) {
        if matches!(
            self.peek(),
            Some(Token {
                kind: TokenKind::Punct(',' | ';'),
                ..
            })
        ) {
            self.pos += 1;
        }
    }

    fn read_string(&mut self) -> Result<Located<String>, ParseError> {
        let first = self.next().ok_or_else(|| ParseError {
            line: self.last_line(),
            message: "expected string literal, reached end of file".to_string(),
        })?;
        let line = first.line;
        let TokenKind::StringBytes(mut bytes) = first.kind else {
            return Err(ParseError {
                line,
                message: format!(
                    "expected string literal, got {}",
                    describe_token(&first.kind)
                ),
            });
        };
        while let Some(Token {
            kind: TokenKind::StringBytes(_),
            ..
        }) = self.peek()
        {
            if let Some(Token {
                kind: TokenKind::StringBytes(more),
                ..
            }) = self.next()
            {
                bytes.extend_from_slice(&more);
            }
        }
        let value = String::from_utf8(bytes).map_err(|err| ParseError {
            line,
            message: format!("invalid UTF-8 in string literal: {err}"),
        })?;
        Ok(Located { value, line })
    }

    fn read_repeated_strings(&mut self) -> Result<Vec<Located<String>>, ParseError> {
        self.expect_punct(':')?;
        if self.consume_punct('[') {
            let mut out = Vec::new();
            if self.consume_punct(']') {
                return Ok(out);
            }
            loop {
                out.push(self.read_string()?);
                if self.consume_punct(',') {
                    continue;
                }
                self.expect_punct(']')?;
                break;
            }
            Ok(out)
        } else {
            Ok(vec![self.read_string()?])
        }
    }

    fn read_i32(&mut self) -> Result<Located<i32>, ParseError> {
        let first = self.next().ok_or_else(|| ParseError {
            line: self.last_line(),
            message: "expected integer, reached end of file".to_string(),
        })?;
        let line = first.line;
        let (sign, num_tok) = match first.kind {
            TokenKind::Punct(s @ ('-' | '+')) => {
                let next = self.next().ok_or_else(|| ParseError {
                    line,
                    message: format!("expected integer after '{s}', reached end of file"),
                })?;
                (Some(s), next)
            }
            _ => (None, first),
        };
        let TokenKind::Number(raw_num) = num_tok.kind else {
            return Err(ParseError {
                line: num_tok.line,
                message: format!("expected integer, got {}", describe_token(&num_tok.kind)),
            });
        };
        let value = parse_i32_literal(sign, &raw_num, line)?;
        Ok(Located { value, line })
    }

    fn read_double(&mut self) -> Result<ParsedDouble, ParseError> {
        let first = self.next().ok_or_else(|| ParseError {
            line: self.last_line(),
            message: "expected number, reached end of file".to_string(),
        })?;
        let line = first.line;
        let span_start = first.start;
        let (sign, val_tok) = match first.kind {
            TokenKind::Punct(s @ ('-' | '+')) => {
                let next = self.next().ok_or_else(|| ParseError {
                    line,
                    message: format!("expected number after '{s}', reached end of file"),
                })?;
                (Some(s), next)
            }
            _ => (None, first),
        };
        let raw_slice = &self.source[span_start..val_tok.end];
        match val_tok.kind {
            TokenKind::Number(raw_num) => parse_double_number(sign, &raw_num, raw_slice, line),
            TokenKind::Ident(ident) => parse_double_ident(sign, &ident, raw_slice, line),
            other => Err(ParseError {
                line: val_tok.line,
                message: format!("expected number, got {}", describe_token(&other)),
            }),
        }
    }

    fn open_submessage(&mut self) -> Result<(usize, char), ParseError> {
        match self.next() {
            Some(Token {
                kind: TokenKind::Punct('{'),
                line,
                ..
            }) => Ok((line, '}')),
            Some(Token {
                kind: TokenKind::Punct('<'),
                line,
                ..
            }) => Ok((line, '>')),
            Some(tok) => Err(ParseError {
                line: tok.line,
                message: format!("expected '{{' or '<', got {}", describe_token(&tok.kind)),
            }),
            None => Err(ParseError {
                line: self.last_line(),
                message: "expected '{' or '<', reached end of file".to_string(),
            }),
        }
    }

    fn read_repeated_messages<T, F>(
        &mut self,
        field_line: usize,
        mut parse_one: F,
    ) -> Result<Vec<T>, ParseError>
    where
        F: FnMut(&mut Self, usize, char) -> Result<T, ParseError>,
    {
        self.consume_punct(':');
        if self.consume_punct('[') {
            let mut out = Vec::new();
            if self.consume_punct(']') {
                return Ok(out);
            }
            loop {
                let (open_line, end_punct) = self.open_submessage()?;
                out.push(parse_one(self, open_line, end_punct)?);
                if self.consume_punct(',') {
                    continue;
                }
                self.expect_punct(']')?;
                break;
            }
            Ok(out)
        } else {
            let (_, end_punct) = self.open_submessage()?;
            Ok(vec![parse_one(self, field_line, end_punct)?])
        }
    }

    fn parse_message_fields<F>(
        &mut self,
        end_punct: Option<char>,
        message_name: &str,
        mut handle_field: F,
    ) -> Result<(), ParseError>
    where
        F: FnMut(&mut Self, &str, usize) -> Result<(), ParseError>,
    {
        loop {
            match self.peek() {
                None => {
                    if let Some(end) = end_punct {
                        return Err(ParseError {
                            line: self.last_line(),
                            message: format!(
                                "unterminated {message_name}: expected '{end}', reached end of file"
                            ),
                        });
                    }
                    return Ok(());
                }
                Some(Token {
                    kind: TokenKind::Punct(c),
                    ..
                }) if end_punct == Some(*c) => {
                    self.pos += 1;
                    return Ok(());
                }
                Some(_) => {
                    let field_tok = self.next().expect("peeked token exists");
                    let field_line = field_tok.line;
                    let TokenKind::Ident(field_name) = field_tok.kind else {
                        return Err(ParseError {
                            line: field_line,
                            message: format!(
                                "expected field name in {message_name}, got {}",
                                describe_token(&field_tok.kind)
                            ),
                        });
                    };
                    handle_field(self, &field_name, field_line)?;
                    self.consume_field_separator();
                }
            }
        }
    }

    fn parse_item(&mut self, start_line: usize, end_punct: char) -> Result<ParsedItem, ParseError> {
        let mut item = ParsedItem {
            line: start_line,
            name: None,
            at_most: None,
            targets: Vec::new(),
        };
        self.parse_message_fields(Some(end_punct), "ledare.ExceptionItem", |p, field, line| {
            match field {
                "name" => {
                    if item.name.is_some() {
                        return Err(ParseError {
                            line,
                            message: "Message type \"ledare.ExceptionItem\" should not have multiple \"name\" fields.".to_string(),
                        });
                    }
                    p.expect_punct(':')?;
                    item.name = Some(p.read_string()?);
                }
                "at_most" => {
                    if item.at_most.is_some() {
                        return Err(ParseError {
                            line,
                            message: "Message type \"ledare.ExceptionItem\" should not have multiple \"at_most\" fields.".to_string(),
                        });
                    }
                    p.expect_punct(':')?;
                    item.at_most = Some(p.read_double()?);
                }
                "target" => {
                    item.targets.extend(p.read_repeated_strings()?);
                }
                other => {
                    return Err(ParseError {
                        line,
                        message: format!(
                            "Message type \"ledare.ExceptionItem\" has no field named \"{other}\"."
                        ),
                    });
                }
            }
            Ok(())
        })?;
        Ok(item)
    }

    fn parse_output(
        &mut self,
        start_line: usize,
        end_punct: char,
    ) -> Result<ParsedOutput, ParseError> {
        let mut output = ParsedOutput {
            line: start_line,
            name: None,
            count: None,
        };
        self.parse_message_fields(
            Some(end_punct),
            "ledare.GuidelineOutput",
            |p, field, line| {
                match field {
                    "name" => {
                        if output.name.is_some() {
                            return Err(ParseError {
                                line,
                                message: "Message type \"ledare.GuidelineOutput\" should not have multiple \"name\" fields.".to_string(),
                            });
                        }
                        p.expect_punct(':')?;
                        output.name = Some(p.read_string()?);
                    }
                    "count" => {
                        if output.count.is_some() {
                            return Err(ParseError {
                                line,
                                message: "Message type \"ledare.GuidelineOutput\" should not have multiple \"count\" fields.".to_string(),
                            });
                        }
                        p.expect_punct(':')?;
                        output.count = Some(p.read_i32()?);
                    }
                    other => {
                        return Err(ParseError {
                            line,
                            message: format!(
                                "Message type \"ledare.GuidelineOutput\" has no field named \"{other}\"."
                            ),
                        });
                    }
                }
                Ok(())
            },
        )?;
        Ok(output)
    }

    fn parse_entry(
        &mut self,
        start_line: usize,
        end_punct: char,
    ) -> Result<ParsedEntry, ParseError> {
        let mut entry = ParsedEntry {
            line: start_line,
            subject: None,
            pdks: Vec::new(),
            targets: Vec::new(),
            why: None,
            items: Vec::new(),
            outputs: Vec::new(),
        };
        self.parse_message_fields(
            Some(end_punct),
            "ledare.ExceptionEntry",
            |p, field, line| {
                match field {
                    "check" => {
                        match &entry.subject {
                            Some(Subject::Check(_)) => {
                                return Err(ParseError {
                                    line,
                                    message: "Message type \"ledare.ExceptionEntry\" should not have multiple \"check\" fields.".to_string(),
                                });
                            }
                            Some(Subject::Guideline(_)) => {
                                return Err(ParseError {
                                    line,
                                    message: "Field \"check\" is specified along with field \"guideline\", another member of oneof \"subject\" for message type \"ledare.ExceptionEntry\".".to_string(),
                                });
                            }
                            None => {}
                        }
                        p.expect_punct(':')?;
                        entry.subject = Some(Subject::Check(p.read_string()?));
                    }
                    "guideline" => {
                        match &entry.subject {
                            Some(Subject::Guideline(_)) => {
                                return Err(ParseError {
                                    line,
                                    message: "Message type \"ledare.ExceptionEntry\" should not have multiple \"guideline\" fields.".to_string(),
                                });
                            }
                            Some(Subject::Check(_)) => {
                                return Err(ParseError {
                                    line,
                                    message: "Field \"guideline\" is specified along with field \"check\", another member of oneof \"subject\" for message type \"ledare.ExceptionEntry\".".to_string(),
                                });
                            }
                            None => {}
                        }
                        p.expect_punct(':')?;
                        entry.subject = Some(Subject::Guideline(p.read_string()?));
                    }
                    "pdk" => {
                        entry.pdks.extend(p.read_repeated_strings()?);
                    }
                    "target" => {
                        entry.targets.extend(p.read_repeated_strings()?);
                    }
                    "why" => {
                        if entry.why.is_some() {
                            return Err(ParseError {
                                line,
                                message: "Message type \"ledare.ExceptionEntry\" should not have multiple \"why\" fields.".to_string(),
                            });
                        }
                        p.expect_punct(':')?;
                        let value = p.read_string()?.value;
                        // Match `ledare/exceptions.py`: record the `why` field line.
                        entry.why = Some(Located { value, line });
                    }
                    "item" => {
                        let parsed = p.read_repeated_messages(line, Self::parse_item)?;
                        entry.items.extend(parsed);
                    }
                    "output" => {
                        let parsed = p.read_repeated_messages(line, Self::parse_output)?;
                        entry.outputs.extend(parsed);
                    }
                    other => {
                        return Err(ParseError {
                            line,
                            message: format!(
                                "Message type \"ledare.ExceptionEntry\" has no field named \"{other}\"."
                            ),
                        });
                    }
                }
                Ok(())
            },
        )?;
        Ok(entry)
    }

    fn parse_unchecked(
        &mut self,
        start_line: usize,
        end_punct: char,
    ) -> Result<ParsedUnchecked, ParseError> {
        let mut entry = ParsedUnchecked {
            line: start_line,
            check: None,
            targets: Vec::new(),
            why: None,
        };
        self.parse_message_fields(
            Some(end_punct),
            "ledare.UncheckedEntry",
            |p, field, line| {
                match field {
                    "check" => {
                        if entry.check.is_some() {
                            return Err(ParseError {
                                line,
                                message: "Message type \"ledare.UncheckedEntry\" should not have multiple \"check\" fields.".to_string(),
                            });
                        }
                        p.expect_punct(':')?;
                        entry.check = Some(p.read_string()?);
                    }
                    "target" => {
                        entry.targets.extend(p.read_repeated_strings()?);
                    }
                    "why" => {
                        if entry.why.is_some() {
                            return Err(ParseError {
                                line,
                                message: "Message type \"ledare.UncheckedEntry\" should not have multiple \"why\" fields.".to_string(),
                            });
                        }
                        p.expect_punct(':')?;
                        let value = p.read_string()?.value;
                        entry.why = Some(Located { value, line });
                    }
                    other => {
                        return Err(ParseError {
                            line,
                            message: format!(
                                "Message type \"ledare.UncheckedEntry\" has no field named \"{other}\"."
                            ),
                        });
                    }
                }
                Ok(())
            },
        )?;
        Ok(entry)
    }

    fn parse_transient_figure(
        &mut self,
        start_line: usize,
        end_punct: char,
    ) -> Result<ParsedTransientFigure, ParseError> {
        let mut entry = ParsedTransientFigure {
            line: start_line,
            pdks: Vec::new(),
            targets: Vec::new(),
            device_class: None,
            peak: None,
            duty: None,
            why: None,
        };
        self.parse_message_fields(
            Some(end_punct),
            "ledare.TransientFigureEntry",
            |p, field, line| {
                match field {
                    "pdk" => {
                        entry.pdks.extend(p.read_repeated_strings()?);
                    }
                    "target" => {
                        entry.targets.extend(p.read_repeated_strings()?);
                    }
                    "device_class" => {
                        if entry.device_class.is_some() {
                            return Err(ParseError {
                                line,
                                message: "Message type \"ledare.TransientFigureEntry\" should not have multiple \"device_class\" fields.".to_string(),
                            });
                        }
                        p.expect_punct(':')?;
                        entry.device_class = Some(p.read_string()?);
                    }
                    "peak" => {
                        if entry.peak.is_some() {
                            return Err(ParseError {
                                line,
                                message: "Message type \"ledare.TransientFigureEntry\" should not have multiple \"peak\" fields.".to_string(),
                            });
                        }
                        p.expect_punct(':')?;
                        entry.peak = Some(p.read_double()?);
                    }
                    "duty" => {
                        if entry.duty.is_some() {
                            return Err(ParseError {
                                line,
                                message: "Message type \"ledare.TransientFigureEntry\" should not have multiple \"duty\" fields.".to_string(),
                            });
                        }
                        p.expect_punct(':')?;
                        entry.duty = Some(p.read_double()?);
                    }
                    "why" => {
                        if entry.why.is_some() {
                            return Err(ParseError {
                                line,
                                message: "Message type \"ledare.TransientFigureEntry\" should not have multiple \"why\" fields.".to_string(),
                            });
                        }
                        p.expect_punct(':')?;
                        let value = p.read_string()?.value;
                        entry.why = Some(Located { value, line });
                    }
                    other => {
                        return Err(ParseError {
                            line,
                            message: format!(
                                "Message type \"ledare.TransientFigureEntry\" has no field named \"{other}\"."
                            ),
                        });
                    }
                }
                Ok(())
            },
        )?;
        Ok(entry)
    }

    /// A singular field's second occurrence in `message`, refused as
    /// protobuf's text format refuses it.
    fn repeated_singular(line: usize, message: &str, field: &str) -> ParseError {
        ParseError {
            line,
            message: format!(
                "Message type \"{message}\" should not have multiple \"{field}\" fields."
            ),
        }
    }

    /// A field that `message` doesn't have, refused as protobuf's text
    /// format refuses it.
    fn unknown_field(line: usize, message: &str, field: &str) -> ParseError {
        ParseError {
            line,
            message: format!("Message type \"{message}\" has no field named \"{field}\"."),
        }
    }

    fn parse_estimate_decline(
        &mut self,
        start_line: usize,
        end_punct: char,
    ) -> Result<ParsedEstimateDecline, ParseError> {
        const MESSAGE: &str = "ledare.EstimateDeclineEntry";
        let mut entry = ParsedEstimateDecline {
            line: start_line,
            pdks: Vec::new(),
            targets: Vec::new(),
            estimate: None,
            why: None,
        };
        self.parse_message_fields(Some(end_punct), MESSAGE, |p, field, line| {
            match field {
                "pdk" => entry.pdks.extend(p.read_repeated_strings()?),
                "target" => entry.targets.extend(p.read_repeated_strings()?),
                "estimate" => {
                    if entry.estimate.is_some() {
                        return Err(Self::repeated_singular(line, MESSAGE, field));
                    }
                    p.expect_punct(':')?;
                    entry.estimate = Some(p.read_string()?);
                }
                "why" => {
                    if entry.why.is_some() {
                        return Err(Self::repeated_singular(line, MESSAGE, field));
                    }
                    p.expect_punct(':')?;
                    let value = p.read_string()?.value;
                    entry.why = Some(Located { value, line });
                }
                other => return Err(Self::unknown_field(line, MESSAGE, other)),
            }
            Ok(())
        })?;
        Ok(entry)
    }

    fn parse_estimate_figure(
        &mut self,
        start_line: usize,
        end_punct: char,
    ) -> Result<ParsedEstimateFigure, ParseError> {
        const MESSAGE: &str = "ledare.EstimateFigureEntry";
        let mut figure = ParsedEstimateFigure {
            line: start_line,
            name: None,
            value: None,
        };
        self.parse_message_fields(Some(end_punct), MESSAGE, |p, field, line| {
            match field {
                "name" => {
                    if figure.name.is_some() {
                        return Err(Self::repeated_singular(line, MESSAGE, field));
                    }
                    p.expect_punct(':')?;
                    figure.name = Some(p.read_string()?);
                }
                "value" => {
                    if figure.value.is_some() {
                        return Err(Self::repeated_singular(line, MESSAGE, field));
                    }
                    p.expect_punct(':')?;
                    figure.value = Some(p.read_double()?);
                }
                other => return Err(Self::unknown_field(line, MESSAGE, other)),
            }
            Ok(())
        })?;
        Ok(figure)
    }

    fn parse_estimate_override(
        &mut self,
        start_line: usize,
        end_punct: char,
    ) -> Result<ParsedEstimateOverride, ParseError> {
        const MESSAGE: &str = "ledare.EstimateOverrideEntry";
        let mut entry = ParsedEstimateOverride {
            line: start_line,
            pdks: Vec::new(),
            targets: Vec::new(),
            estimate: None,
            value: None,
            figures: Vec::new(),
            why: None,
        };
        self.parse_message_fields(Some(end_punct), MESSAGE, |p, field, line| {
            match field {
                "pdk" => entry.pdks.extend(p.read_repeated_strings()?),
                "target" => entry.targets.extend(p.read_repeated_strings()?),
                "estimate" => {
                    if entry.estimate.is_some() {
                        return Err(Self::repeated_singular(line, MESSAGE, field));
                    }
                    p.expect_punct(':')?;
                    entry.estimate = Some(p.read_string()?);
                }
                "value" => {
                    if entry.value.is_some() {
                        return Err(Self::repeated_singular(line, MESSAGE, field));
                    }
                    p.expect_punct(':')?;
                    entry.value = Some(p.read_double()?);
                }
                "figure" => {
                    let parsed = p.read_repeated_messages(line, Self::parse_estimate_figure)?;
                    entry.figures.extend(parsed);
                }
                "why" => {
                    if entry.why.is_some() {
                        return Err(Self::repeated_singular(line, MESSAGE, field));
                    }
                    p.expect_punct(':')?;
                    let value = p.read_string()?.value;
                    entry.why = Some(Located { value, line });
                }
                other => return Err(Self::unknown_field(line, MESSAGE, other)),
            }
            Ok(())
        })?;
        Ok(entry)
    }

    fn parse_file(&mut self) -> Result<ParsedFile, ParseError> {
        let mut file = ParsedFile::default();
        self.parse_message_fields(None, "ledare.Exceptions", |p, field, line| {
            match field {
                "target" => {
                    file.targets.extend(p.read_repeated_strings()?);
                }
                "known_violation" => {
                    let parsed = p.read_repeated_messages(line, Self::parse_entry)?;
                    file.known_violations.extend(parsed);
                }
                "guideline_decline" => {
                    let parsed = p.read_repeated_messages(line, Self::parse_entry)?;
                    file.guideline_declines.extend(parsed);
                }
                "unchecked" => {
                    let parsed = p.read_repeated_messages(line, Self::parse_unchecked)?;
                    file.unchecked.extend(parsed);
                }
                "transient_figure" => {
                    let parsed = p.read_repeated_messages(line, Self::parse_transient_figure)?;
                    file.transient_figures.extend(parsed);
                }
                "estimate_decline" => {
                    let parsed = p.read_repeated_messages(line, Self::parse_estimate_decline)?;
                    file.estimate_declines.extend(parsed);
                }
                "estimate_override" => {
                    let parsed = p.read_repeated_messages(line, Self::parse_estimate_override)?;
                    file.estimate_overrides.extend(parsed);
                }
                other => {
                    return Err(ParseError {
                        line,
                        message: format!(
                            "Message type \"ledare.Exceptions\" has no field named \"{other}\"."
                        ),
                    });
                }
            }
            Ok(())
        })?;
        if let Some(tok) = self.peek() {
            return Err(ParseError {
                line: self.current_line(),
                message: format!("unexpected trailing token {}", describe_token(&tok.kind)),
            });
        }
        Ok(file)
    }
}

fn describe_token(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Ident(s) => format!("identifier {s:?}"),
        TokenKind::Number(s) => format!("number {s:?}"),
        TokenKind::StringBytes(_) => "string literal".to_string(),
        TokenKind::Punct(c) => format!("'{c}'"),
    }
}

/// Parses a `ledare.Exceptions` textproto document into its AST with 1-based
/// line numbers.
pub fn parse_exceptions(text: &str) -> Result<ParsedFile, ParseError> {
    let tokens = tokenize(text)?;
    let mut parser = Parser::new(text, tokens);
    parser.parse_file()
}

#[cfg(test)]
#[path = "textproto_tests.rs"]
mod tests;
