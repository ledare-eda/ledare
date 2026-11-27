//! A Python str as Ledare's crates read it from Python and its arguments,
//! its code points as `str.encode("utf-8", "surrogatepass")` writes them,
//! and what of Python's they need of one: its code points, by which
//! Python's `sorted` orders strs, its text and its `repr`. It judges and
//! measures nothing, so that a judge's crate (listing.rs) and the check's
//! program that shares its rules with a judge (matching_rules.rs) read
//! names alike (decisions/verification.md, "No action's program contains a
//! test's judging code").

/// A str's code points, as `encode("utf-8", "surrogatepass")` writes them.
pub type Bytes = Vec<u8>;

/// The code points of `bytes`, a str as `encode("utf-8", "surrogatepass")`
/// writes it, by which Python's `sorted` orders strs: UTF-8 whose lone
/// surrogates are their three bytes. A byte of no code point, which no str
/// writes, is read as U+DC00 plus it.
pub fn code_points(bytes: &[u8]) -> Vec<u32> {
    let continued = |at: usize| bytes.get(at).is_some_and(|b| b & 0xC0 == 0x80);
    let low = |at: usize| u32::from(bytes[at] & 0x3F);
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let lead = bytes[at];
        let found = match lead {
            0x00..=0x7F => Some((u32::from(lead), 1)),
            0xC2..=0xDF if continued(at + 1) => {
                Some(((u32::from(lead & 0x1F) << 6) | low(at + 1), 2))
            }
            0xE0..=0xEF if continued(at + 1) && continued(at + 2) => {
                let point = (u32::from(lead & 0x0F) << 12) | (low(at + 1) << 6) | low(at + 2);
                (point >= 0x800).then_some((point, 3))
            }
            0xF0..=0xF4 if continued(at + 1) && continued(at + 2) && continued(at + 3) => {
                let point = (u32::from(lead & 0x07) << 18)
                    | (low(at + 1) << 12)
                    | (low(at + 2) << 6)
                    | low(at + 3);
                (0x10000..=0x10FFFF).contains(&point).then_some((point, 4))
            }
            _ => None,
        };
        let (point, length) = found.unwrap_or((0xDC00 + u32::from(lead), 1));
        out.push(point);
        at += length;
    }
    out
}

/// The str of `bytes`, written as `code_points` reads them, where it holds
/// no lone surrogate.
pub fn text(bytes: &[u8]) -> Option<String> {
    code_points(bytes).into_iter().map(char::from_u32).collect()
}

/// Python's `repr` of the str of `bytes` (`code_points`): quoted in single
/// quotes unless it holds one and no double one, the backslash and the
/// quote escaped, and every other character as `python_format::repr`
/// writes it, a lone surrogate as `\udXXX`.
pub fn repr(bytes: &[u8]) -> String {
    let points = code_points(bytes);
    let has = |c: char| points.contains(&u32::from(c));
    let quote = if has('\'') && !has('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push(quote);
    for point in points {
        match char::from_u32(point) {
            None => out.push_str(&format!("\\u{point:04x}")),
            Some(c) if c == quote || c == '\\' => {
                out.push('\\');
                out.push(c);
            }
            Some(c @ ('\'' | '"')) => out.push(c),
            Some(c) => {
                let shown = python_format::repr(&c.to_string());
                out.push_str(&shown[1..shown.len() - 1]);
            }
        }
    }
    out.push(quote);
    out
}

#[cfg(test)]
#[path = "python_str_tests.rs"]
mod tests;
