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

/// Whether `text` is an identifier, as Python 3.12's `str.isidentifier`
/// reads one: its first character `_` or one of XID_Start, every other one
/// of XID_Continue, by the interpreter's Unicode, 15.0.0. unicode-ident's
/// tables, of a newer Unicode, answer but for the characters where the two
/// part (`START_PARTS`, `CONTINUE_PARTS`); failure_words_test.py holds the
/// answer to the interpreter's over every character, so that an upgrade of
/// either that changes it fails there.
pub fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c == '_' || xid_start(c)) && chars.all(xid_continue)
}

/// Whether `c` starts an identifier in Python 3.12.
fn xid_start(c: char) -> bool {
    unicode_ident::is_xid_start(c) != within(START_PARTS, c)
}

/// Whether `c` continues an identifier in Python 3.12.
fn xid_continue(c: char) -> bool {
    unicode_ident::is_xid_continue(c) != within(CONTINUE_PARTS, c)
}

/// Whether `c` is in one of `ranges`, sorted, each its first and its last.
fn within(ranges: &[(u32, u32)], c: char) -> bool {
    let c = c as u32;
    let at = ranges.partition_point(|&(first, _)| first <= c);
    at > 0 && c <= ranges[at - 1].1
}

/// The characters whose XID_Start unicode-ident's Unicode and Python 3.12's
/// give otherwise, by their ranges.
#[rustfmt::skip]
const START_PARTS: &[(u32, u32)] = &[
    (0x558, 0x558), (0x58B, 0x58C), (0x88F, 0x88F), (0xC5C, 0xC5C), (0xCDC, 0xCDC),
    (0x1C89, 0x1C8A), (0x208F, 0x208F), (0x209D, 0x209F), (0xA7CB, 0xA7CF), (0xA7D2, 0xA7D2),
    (0xA7D4, 0xA7D4), (0xA7DA, 0xA7DD), (0xA7E2, 0xA7E2), (0xA7F1, 0xA7F1), (0xAB6C, 0xAB6D),
    (0x105C0, 0x105F3), (0x107BB, 0x107BF), (0x10940, 0x10959), (0x10D4A, 0x10D65),
    (0x10D6F, 0x10D85), (0x10EC2, 0x10EC7), (0x10ED9, 0x10EEE), (0x11380, 0x11389),
    (0x1138B, 0x1138B), (0x1138E, 0x1138E), (0x11390, 0x113B5), (0x113B7, 0x113B7),
    (0x113D1, 0x113D1), (0x113D3, 0x113D3), (0x11B0A, 0x11B0A), (0x11BC0, 0x11BE0),
    (0x11DB0, 0x11DDB), (0x11DF1, 0x11DF1), (0x1246F, 0x1246F), (0x12475, 0x1247F),
    (0x12550, 0x12686), (0x13460, 0x143FA), (0x16100, 0x1611D), (0x16D40, 0x16D6C),
    (0x16EA0, 0x16EB8), (0x16EBB, 0x16ED3), (0x16FF2, 0x16FF6), (0x187F8, 0x187FF),
    (0x18CD6, 0x18CDA), (0x18CFF, 0x18CFF), (0x18D09, 0x18D20), (0x18D80, 0x18DF2),
    (0x18E00, 0x19191), (0x191A0, 0x191D2), (0x1B123, 0x1B128), (0x1B168, 0x1B168),
    (0x1D6A6, 0x1D6A6), (0x1DF1F, 0x1DF24), (0x1DF2B, 0x1DF81), (0x1DF90, 0x1DF96),
    (0x1DFCD, 0x1DFFF), (0x1E5D0, 0x1E5ED), (0x1E5F0, 0x1E5F0), (0x1E6C0, 0x1E6DE),
    (0x1E6E0, 0x1E6E2), (0x1E6E4, 0x1E6E5), (0x1E6E7, 0x1E6ED), (0x1E6F0, 0x1E6F4),
    (0x1E6FE, 0x1E6FF), (0x2B73A, 0x2B73F), (0x2B81E, 0x2B81E), (0x2CEA2, 0x2CEAD),
    (0x2EBF0, 0x2EE5D), (0x323B0, 0x33479), (0x3D000, 0x3FC3F),
];

/// The characters whose XID_Continue unicode-ident's Unicode and Python
/// 3.12's give otherwise, by their ranges.
#[rustfmt::skip]
const CONTINUE_PARTS: &[(u32, u32)] = &[
    (0x558, 0x558), (0x58B, 0x58C), (0x5C8, 0x5C9), (0x88F, 0x88F), (0x897, 0x897), (0xB53, 0xB54),
    (0xC5C, 0xC5C), (0xCDC, 0xCDC), (0x1ACF, 0x1AF0), (0x1C89, 0x1C8A), (0x200C, 0x200D),
    (0x208F, 0x208F), (0x209D, 0x209F), (0x30FB, 0x30FB), (0xA7CB, 0xA7CF), (0xA7D2, 0xA7D2),
    (0xA7D4, 0xA7D4), (0xA7DA, 0xA7DD), (0xA7E2, 0xA7E2), (0xA7F1, 0xA7F1), (0xAB6C, 0xAB6D),
    (0xFF65, 0xFF65), (0x105C0, 0x105F3), (0x107BB, 0x107BF), (0x10940, 0x10959),
    (0x10D40, 0x10D65), (0x10D69, 0x10D6D), (0x10D6F, 0x10D85), (0x10EC2, 0x10EC7),
    (0x10ECB, 0x10ECF), (0x10ED9, 0x10EEE), (0x10EF0, 0x10EFC), (0x11380, 0x11389),
    (0x1138B, 0x1138B), (0x1138E, 0x1138E), (0x11390, 0x113B5), (0x113B7, 0x113C0),
    (0x113C2, 0x113C2), (0x113C5, 0x113C5), (0x113C7, 0x113CA), (0x113CC, 0x113D3),
    (0x113E1, 0x113E2), (0x116D0, 0x116E3), (0x11B0A, 0x11B0A), (0x11B60, 0x11B67),
    (0x11BC0, 0x11BE0), (0x11BF0, 0x11BF9), (0x11DB0, 0x11DDB), (0x11DE0, 0x11DE9),
    (0x11DF0, 0x11DF1), (0x11F5A, 0x11F5A), (0x1246F, 0x1246F), (0x12475, 0x1247F),
    (0x12550, 0x12686), (0x13460, 0x143FA), (0x16100, 0x16139), (0x16D40, 0x16D6C),
    (0x16D70, 0x16D79), (0x16EA0, 0x16EB8), (0x16EBB, 0x16ED3), (0x16FF2, 0x16FF6),
    (0x187F8, 0x187FF), (0x18CD6, 0x18CDA), (0x18CFF, 0x18CFF), (0x18D09, 0x18D20),
    (0x18D80, 0x18DF2), (0x18E00, 0x19191), (0x191A0, 0x191D2), (0x1B123, 0x1B128),
    (0x1B168, 0x1B168), (0x1CCF0, 0x1CCF9), (0x1D127, 0x1D128), (0x1D250, 0x1D252),
    (0x1D25B, 0x1D25C), (0x1D25F, 0x1D25F), (0x1D280, 0x1D281), (0x1D6A6, 0x1D6A6),
    (0x1DF1F, 0x1DF24), (0x1DF2B, 0x1DF81), (0x1DF90, 0x1DF96), (0x1DFCD, 0x1DFFF),
    (0x1E5D0, 0x1E5FA), (0x1E6C0, 0x1E6DE), (0x1E6E0, 0x1E6F5), (0x1E6FE, 0x1E6FF),
    (0x2B73A, 0x2B73F), (0x2B81E, 0x2B81E), (0x2CEA2, 0x2CEAD), (0x2EBF0, 0x2EE5D),
    (0x323B0, 0x33479), (0x3D000, 0x3FC3F),
];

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

/// `int_literal_within` of the limit with which the interpreter starts,
/// 4300 digits.
pub fn int_literal(text: &[u8]) -> bool {
    int_literal_within(text, MOST_DIGITS)
}

/// Whether `int(text)` reads the str of `text`'s bytes, in base 10, as
/// CPython 3.12 does, under a limit of its digits, `most`, 0 for none
/// (`sys.set_int_max_str_digits`, PYTHONINTMAXSTRDIGITS): each character but ASCII's a decimal digit, read as
/// its ASCII digit, or a Unicode space, read as ' '
/// (`_PyUnicode_TransformDecimalAndSpaceToASCII`), any other refused; then
/// ASCII's spaces around a sign and digits, single underscores between the
/// digits (PEP 515), and no more digits than `most`, which CPython judges
/// past 640 digits alone, below every limit but none. A lone surrogate is
/// no digit nor space.
pub fn int_literal_within(text: &[u8], most: usize) -> bool {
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
    at == ascii.len() && (most == 0 || digits <= most)
}

/// The C library's `isspace` of the C locale, which `strtol` skips.
fn c_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Python 3.12's limit of the digits that `int` reads of a str,
/// `sys.get_int_max_str_digits()`, 0 for none, of `PYTHONINTMAXSTRDIGITS`'s
/// value, `given`, as CPython reads it when it starts
/// (`config_init_int_max_str_digits`, `_Py_str_to_int`): unset or empty,
/// 4300; else a C `int` as `strtol` reads it in base 10, after spaces and
/// of a sign, nothing after its digits, of 0 or at least 640. Else Python
/// refuses to start of it (`startup_of`).
pub fn int_max_str_digits_of(given: Option<&[u8]>) -> Option<usize> {
    let Some(given) = given.filter(|given| !given.is_empty()) else {
        return Some(MOST_DIGITS);
    };
    let refused = || None;
    let start = given
        .iter()
        .position(|&b| !c_space(b))
        .unwrap_or(given.len());
    let rest = &given[start..];
    let (negative, digits) = match rest.split_first() {
        Some((b'-', digits)) => (true, digits),
        Some((b'+', digits)) => (false, digits),
        _ => (false, rest),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return refused();
    }
    let mut value: i64 = 0;
    for &digit in digits {
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'));
    }
    let value = if negative { -value } else { value };
    match usize::try_from(value) {
        Ok(limit) if limit == 0 || (640..=i32::MAX as usize).contains(&limit) => Some(limit),
        _ => refused(),
    }
}

/// What CPython 3.12 writes to stderr of a `PYTHONUTF8` that it refuses to
/// start of, exiting 1 (`preconfig_init_utf8_mode`).
pub const UTF8_MODE_REFUSED: &str = "Fatal Python error: preconfig_init_utf8_mode: invalid \
                                     PYTHONUTF8 environment variable value\nPython runtime \
                                     state: preinitializing\n\n";

/// What CPython 3.12 writes to stderr of a `PYTHONINTMAXSTRDIGITS` that it
/// refuses to start of, exiting 1 (`config_init_int_max_str_digits`).
pub const DIGITS_REFUSED: &str = "Fatal Python error: config_init_int_max_str_digits: \
                                  PYTHONINTMAXSTRDIGITS: invalid limit; must be >= 640 or 0 \
                                  for unlimited.\nPython runtime state: preinitialized\n\n";

/// The refusal, in CPython 3.12's words, of an environment that it refuses
/// to start of, exiting 1, `variable` giving each variable's bytes, in its
/// order: a `PYTHONUTF8` but empty, 0 or 1 (`UTF8_MODE_REFUSED`); then a
/// `PYTHONINTMAXSTRDIGITS` that it reads no limit of
/// (`int_max_str_digits_of`, `DIGITS_REFUSED`). None where it starts.
pub fn startup_refusal(variable: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<&'static str> {
    if variable("PYTHONUTF8").is_some_and(|mode| !matches!(mode.as_slice(), b"" | b"0" | b"1")) {
        return Some(UTF8_MODE_REFUSED);
    }
    if int_max_str_digits_of(variable("PYTHONINTMAXSTRDIGITS").as_deref()).is_none() {
        return Some(DIGITS_REFUSED);
    }
    None
}

/// Whether `name`, a codec's name, is UTF-8's, as CPython 3.12's codecs
/// look it up (`_Py_normalize_encoding`, then `encodings.search_function`):
/// its ASCII letters and digits and `.`s, lower-cased, each run of other
/// bytes between them one `_`, is `utf_8`, or an alias of it, so or with
/// its `.`s made `_` (`encodings.aliases`).
pub fn is_utf8(name: &[u8]) -> bool {
    const ALIASES: [&str; 6] = ["u8", "utf", "utf8", "utf8_ucs2", "utf8_ucs4", "cp65001"];
    let mut normal = String::new();
    let mut gap = false;
    for &byte in name {
        if byte.is_ascii_alphanumeric() || byte == b'.' {
            if gap && !normal.is_empty() {
                normal.push('_');
            }
            gap = false;
            normal.push(char::from(byte.to_ascii_lowercase()));
        } else {
            gap = true;
        }
    }
    normal == "utf_8"
        || ALIASES.contains(&normal.as_str())
        || ALIASES.contains(&normal.replace('.', "_").as_str())
}

/// Python's limit of the digits that `int` reads of a str, of the process's
/// environment (`int_max_str_digits_of`), the default of a value that
/// Python refuses to start of, which a program refuses first
/// (`startup_refusal`).
pub fn int_max_str_digits() -> usize {
    int_max_str_digits_of(
        std::env::var_os("PYTHONINTMAXSTRDIGITS")
            .as_deref()
            .map(OsStr::as_bytes),
    )
    .unwrap_or(MOST_DIGITS)
}

/// The code points of the str of `text`'s bytes, as Python decodes an
/// argument or a file's name (`os.fsdecode`, "surrogateescape"): each byte
/// of no UTF-8 its lone surrogate, U+DC80 to U+DCFF, by which `sorted`
/// orders strs.
pub fn code_points(text: &[u8]) -> Vec<u32> {
    let mut found = Vec::with_capacity(text.len());
    for chunk in text.utf8_chunks() {
        found.extend(chunk.valid().chars().map(u32::from));
        found.extend(chunk.invalid().iter().map(|&byte| 0xdc00 + u32::from(byte)));
    }
    found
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
