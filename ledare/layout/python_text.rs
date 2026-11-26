//! Python's text, as a Rust program that takes the place of a Python one
//! reads its arguments and writes its words: an argument as Python holds
//! it, decoded from its bytes with "surrogateescape" (`os.fsdecode`), each
//! byte of no UTF-8 a lone surrogate; that text written to stderr as
//! `sys.stderr` writes it, "backslashreplace"; its repr; whether `int()`
//! reads it; the words of a UTF-8 decoding's error; and a path as
//! `pathlib` holds and writes it. The text is given as its bytes, as an
//! argument comes, so that an argument of no UTF-8 reads as the Python
//! read it and nothing panics.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};

#[cfg(test)]
#[path = "python_text_tests.rs"]
mod tests;

#[path = "python_words.rs"]
mod words;

/// Whether a regular expression's `\w` matches `c` in Python, a str's
/// pattern's: a character that `str.isalnum` counts, or `_`.
pub fn is_word(c: char) -> bool {
    words::word(c)
}

/// `text` written as Python writes the str of its bytes to stderr: each
/// byte of no UTF-8, a lone surrogate to Python, as "backslashreplace"
/// writes it, `\udcXX`; the rest as it is.
pub fn printed(text: &[u8]) -> String {
    let mut written = String::with_capacity(text.len());
    for chunk in text.utf8_chunks() {
        written.push_str(chunk.valid());
        for byte in chunk.invalid() {
            written.push_str(&format!("\\udc{byte:02x}"));
        }
    }
    written
}

/// `printed` of an OS string, an argument or a path.
pub fn printed_os(text: &OsStr) -> String {
    printed(text.as_bytes())
}

/// Python's repr of the str of `text`'s bytes: `python_format::repr`'s of
/// each run of UTF-8, in the quote that the whole text takes, and each
/// byte of none as its lone surrogate, `\udcXX`.
pub fn repr(text: &[u8]) -> String {
    let chunks: Vec<_> = text.utf8_chunks().collect();
    let has = |quote: char| chunks.iter().any(|chunk| chunk.valid().contains(quote));
    let quote = if has('\'') && !has('"') { '"' } else { '\'' };
    let mut written = String::with_capacity(text.len() + 2);
    written.push(quote);
    for chunk in chunks {
        if !chunk.valid().is_empty() {
            let run = python_format::repr(chunk.valid());
            let inner = &run[1..run.len() - 1];
            // A run that holds a single quote and no double one is quoted
            // in double quotes alone, its single quotes as they are; in the
            // whole text's single quotes they are escaped. (A run quoted in
            // single quotes, of a text quoted in double ones, holds none.)
            if run.starts_with('"') && quote == '\'' {
                written.push_str(&inner.replace('\'', "\\'"));
            } else {
                written.push_str(inner);
            }
        }
        for byte in chunk.invalid() {
            written.push_str(&format!("\\udc{byte:02x}"));
        }
    }
    written.push(quote);
    written
}

/// The first of each run of ten of Unicode's decimal digits (`str.isdecimal`,
/// general category Nd), digit 0 to 9, in order: Python 3.12's, of Unicode
/// 15.0.0, which the hermetic interpreter holds. Its 68 runs are every one
/// of its 680 decimal digits; draw_test.py holds the table to the
/// interpreter's, so that an upgrade of either that changes it fails there.
#[rustfmt::skip]
const DECIMAL_RUNS: [u32; 68] = [
    0x30, 0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66,
    0xDE6, 0xE50, 0xED0, 0xF20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90,
    0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0,
    0xFF10, 0x104A0, 0x10D30, 0x11066, 0x110F0, 0x11136, 0x111D0, 0x112F0, 0x11450, 0x114D0,
    0x11650, 0x116C0, 0x11730, 0x118E0, 0x11950, 0x11C50, 0x11D50, 0x11DA0, 0x11F50, 0x16A60,
    0x16AC0, 0x16B50, 0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E4F0,
    0x1E950, 0x1FBF0,
];

/// The digit that `c` is, of Unicode's decimal digits (`unicodedata.decimal`),
/// as `int()` and a regular expression's `\d` read them: None for any other
/// character.
pub fn decimal(c: char) -> Option<u32> {
    let c = c as u32;
    let at = DECIMAL_RUNS.partition_point(|&first| first <= c);
    let first = *DECIMAL_RUNS.get(at.checked_sub(1)?)?;
    (c - first < 10).then_some(c - first)
}

/// The most digits that `int()` reads of a str, `sys.get_int_max_str_digits()`
/// as the interpreter starts: past it, a ValueError.
const MOST_DIGITS: usize = 4300;

/// Whether `int(text)` reads the str of `text`'s bytes, in base 10, as
/// CPython 3.12 does: each character but ASCII's a decimal digit, read as
/// its ASCII digit, or a Unicode space, read as ' '
/// (`_PyUnicode_TransformDecimalAndSpaceToASCII`), any other refused; then
/// ASCII's spaces around a sign and digits, single underscores between the
/// digits (PEP 515), and no more than `MOST_DIGITS` digits. A lone
/// surrogate is no digit nor space.
pub fn int_literal(text: &[u8]) -> bool {
    let mut ascii = Vec::with_capacity(text.len());
    for chunk in text.utf8_chunks() {
        for c in chunk.valid().chars() {
            if (c as u32) < 127 {
                ascii.push(c as u8);
            } else if python_format::is_space(c) {
                ascii.push(b' ');
            } else if let Some(digit) = decimal(c) {
                ascii.push(b'0' + digit as u8);
            } else {
                return false;
            }
        }
        if !chunk.invalid().is_empty() {
            return false;
        }
    }
    // `Py_ISSPACE`, which strips ASCII's six spaces, not U+001C to U+001F,
    // which the transform keeps as they are.
    let space = |byte: u8| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c');
    let mut at = 0;
    while ascii.get(at).copied().is_some_and(space) {
        at += 1;
    }
    if matches!(ascii.get(at), Some(b'+' | b'-')) {
        at += 1;
    }
    if ascii.get(at) == Some(&b'_') {
        return false;
    }
    let (mut digits, mut underscore) = (0usize, false);
    while let Some(&byte) = ascii.get(at) {
        if byte.is_ascii_digit() {
            digits += 1;
            underscore = false;
        } else if byte == b'_' {
            if underscore {
                return false;
            }
            underscore = true;
        } else {
            break;
        }
        at += 1;
    }
    if digits == 0 || underscore {
        return false;
    }
    while ascii.get(at).copied().is_some_and(space) {
        at += 1;
    }
    at == ascii.len() && digits <= MOST_DIGITS
}

/// Whether the str of `text`'s bytes matches `^-\d+$|^-\d*\.\d+$`, as
/// `argparse` finds a negative number, which it takes as an argument
/// rather than a flag: `\d` any of Unicode's decimal digits, and `$` the
/// text's end or a newline that ends it.
pub fn negative_number(text: &[u8]) -> bool {
    let Some(body) = text.strip_prefix(b"-") else {
        return false;
    };
    let body = body.strip_suffix(b"\n").unwrap_or(body);
    let Ok(body) = std::str::from_utf8(body) else {
        return false;
    };
    let digits = |part: &str| part.chars().all(|c| decimal(c).is_some());
    match body.split_once('.') {
        None => !body.is_empty() && digits(body),
        Some((whole, fraction)) => digits(whole) && !fraction.is_empty() && digits(fraction),
    }
}

/// The words of a UnicodeDecodeError of decoding `bytes` as UTF-8, as
/// Python's codec writes them, None where they decode: the first error's
/// bytes, as its position or its range, and why, an invalid start byte, an
/// invalid continuation byte, or data that ends a sequence unfinished.
pub fn decode_error(bytes: &[u8]) -> Option<String> {
    let error = std::str::from_utf8(bytes).err()?;
    let start = error.valid_up_to();
    let (end, reason) = match error.error_len() {
        None => (bytes.len(), "unexpected end of data"),
        // A byte that may start a sequence of two to four, whose next
        // isn't one that continues it, or one that starts none.
        Some(length) if matches!(bytes[start], 0xC2..=0xF4) => {
            (start + length, "invalid continuation byte")
        }
        Some(length) => (start + length, "invalid start byte"),
    };
    Some(if end - start == 1 {
        format!(
            "'utf-8' codec can't decode byte 0x{:02x} in position {start}: {reason}",
            bytes[start]
        )
    } else {
        format!(
            "'utf-8' codec can't decode bytes in position {start}-{}: {reason}",
            end - 1
        )
    })
}

/// The path `given`, as `pathlib.PurePosixPath` holds it: its root, `/`,
/// or `//` where it starts with exactly two, then its parts, no empty one
/// nor `.`; `.` where it has neither. What Python opened of `Path(given)`
/// and wrote of `str(Path(given))`.
pub fn path(given: &OsStr) -> OsString {
    let bytes = given.as_bytes();
    let root: &[u8] = if !bytes.starts_with(b"/") {
        b""
    } else if bytes.starts_with(b"//") && !bytes.starts_with(b"///") {
        b"//"
    } else {
        b"/"
    };
    let parts: Vec<&[u8]> = bytes[root.len()..]
        .split(|&byte| byte == b'/')
        .filter(|part| !part.is_empty() && *part != b".")
        .collect();
    let mut written = root.to_vec();
    written.extend_from_slice(&parts.join(&b'/'));
    if written.is_empty() {
        written.push(b'.');
    }
    OsString::from_vec(written)
}

/// The name of the path `given`, `pathlib`'s `Path(given).name`: its last
/// part, empty where it has none.
pub fn name(given: &OsStr) -> OsString {
    let normal = path(given);
    let bytes = normal.as_bytes();
    if bytes == b"." || bytes.iter().all(|&byte| byte == b'/') {
        return OsString::new();
    }
    let last = bytes
        .rsplit(|&byte| byte == b'/')
        .next()
        .unwrap_or_default();
    OsString::from_vec(last.to_vec())
}
