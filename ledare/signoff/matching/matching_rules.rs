//! The matching check's rules, each with the lowest level of a matched group
//! that asks for it, and how the check names its groups and figures, as
//! matching_rules.py gives them, for the matching test's verdict
//! (matching_reading.rs; proposals/layout_in_rust.md, step 16i): `RULES`,
//! `level_rules`, `meets`, `group_name`, `normal_name`, `three_digits` and
//! `in_words`. It judges nothing, as matching_rules.py doesn't, so that the
//! check's program may share it with the verdict (decisions/verification.md,
//! "No action's program contains a test's judging code");
//! matching_reading_test.py holds the two's rules alike. A name is the code
//! points of a str, as `encode("utf-8", "surrogatepass")` writes them, as
//! the test's Python gives it (python_str.rs).

use python_str::Bytes;
/// Python's limit of an int's digits by default, which no environment of
/// Ledare's sets otherwise.
pub use signoff_items::DEFAULT_MAX_DIGITS;
use signoff_items::{Digits, Unicode};

/// A matched group's level of geometric matching, lowest first (`LEVELS`).
pub const LEVELS: [&str; 3] = ["minimal", "moderate", "precise"];

/// How a level names the rules that a group is without: "minimal without
/// same well" (`WITHOUT`).
pub const WITHOUT: &str = " without ";

/// The rules, in the order they are reported, each with the rank in
/// `LEVELS` of the lowest level that asks for it (`RULES`).
pub const RULES: [(&str, usize); 18] = [
    ("unit devices", 0),
    ("gate direction", 0),
    ("distance", 0),
    ("current direction", 1),
    ("interdigitation", 1),
    ("dummies", 1),
    ("same diffusion lengths", 1),
    ("same metal", 1),
    ("common centroid", 2),
    ("dispersion", 2),
    ("compactness", 2),
    ("same well edges", 2),
    ("no unrelated conductors", 2),
    ("no MIM above", 1),
    ("non-minimum size", 1),
    ("same well", 0),
    ("same wiring", 1),
    ("same contact positions", 0),
];

/// Whether `rule`, the code points of a str, is one of the check's (`rule
/// in RULES`).
pub fn is_rule(rule: &[u8]) -> bool {
    RULES.iter().any(|&(name, _)| name.as_bytes() == rule)
}

/// The rules of the level of rank `level`: its own and those of the levels
/// below it (`level_rules`).
pub fn level_rules(level: usize) -> Vec<&'static str> {
    RULES
        .iter()
        .filter(|&&(_, lowest)| lowest <= level)
        .map(|&(rule, _)| rule)
        .collect()
}

/// The highest level up to `level` whose rules all pass, `passed` by rule,
/// each once, as a dict holds them, or "none"; a rule of `unmeasured` isn't
/// asked of any level (`meets`). A group that is a preset less some of its
/// rules is held to each level up to its preset less those, and meets one
/// named so; a custom group meets "custom" where all its rules pass.
pub fn meets(passed: &[(&str, bool)], level: &str, unmeasured: &[&str]) -> String {
    let (base, without) = match level.find(WITHOUT) {
        Some(at) => (&level[..at], true),
        None => (level, false),
    };
    let Some(preset) = LEVELS.iter().position(|&l| l == base) else {
        return if passed.iter().all(|&(_, p)| p) {
            "custom"
        } else {
            "none"
        }
        .to_string();
    };
    let of = |rule: &str| passed.iter().find(|&&(r, _)| r == rule).map(|&(_, p)| p);
    let left: Vec<&str> = if without {
        level_rules(preset)
            .into_iter()
            .filter(|rule| of(rule).is_none() && !unmeasured.contains(rule))
            .collect()
    } else {
        Vec::new()
    };
    let mut found = "none".to_string();
    for (rank, candidate) in LEVELS[..=preset].iter().enumerate() {
        let rules: Vec<&str> = level_rules(rank)
            .into_iter()
            .filter(|rule| !unmeasured.contains(rule))
            .collect();
        if !rules.is_empty() && rules.iter().all(|rule| left.contains(rule)) {
            continue;
        }
        if !rules
            .iter()
            .filter(|rule| !left.contains(rule))
            .all(|rule| of(rule).unwrap_or(false))
        {
            break;
        }
        let lacks: Vec<&str> = rules
            .iter()
            .copied()
            .filter(|rule| left.contains(rule))
            .collect();
        found = if lacks.is_empty() {
            (*candidate).to_string()
        } else {
            format!("{candidate}{WITHOUT}{}", in_words(&lacks))
        };
    }
    found
}

/// A part of a name's key (`natural`), as Python's `(int(part), "")` and
/// `(-1, part)` order them: a run of other characters, by its code points,
/// before any number; a number by its digits' count without leading zeros,
/// then its digits, so that two compare as their values.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Text(Vec<u32>),
    Number(usize, Vec<u8>),
}

/// The bytes of `points`, as `encode("utf-8", "surrogatepass")` writes
/// them: a lone surrogate as its three bytes.
fn encode(points: &[u32]) -> Bytes {
    let mut out = Vec::with_capacity(points.len());
    for &p in points {
        match p {
            0..0x80 => out.push(p as u8),
            0x80..0x800 => out.extend([0xC0 | (p >> 6) as u8, 0x80 | (p & 0x3F) as u8]),
            0x800..0x10000 => out.extend([
                0xE0 | (p >> 12) as u8,
                0x80 | ((p >> 6) & 0x3F) as u8,
                0x80 | (p & 0x3F) as u8,
            ]),
            _ => out.extend([
                0xF0 | (p >> 18) as u8,
                0x80 | ((p >> 12) & 0x3F) as u8,
                0x80 | ((p >> 6) & 0x3F) as u8,
                0x80 | (p & 0x3F) as u8,
            ]),
        }
    }
    out
}

/// The digit that the code point `p` is, of Unicode's decimal digits
/// (`Nd`), which `re`'s `\d` matches and `int` reads; None of any other
/// character and of a lone surrogate.
fn decimal(p: u32) -> Option<u8> {
    let c = char::from_u32(p)?;
    if c.is_ascii() {
        c.to_digit(10).map(|d| d as u8)
    } else {
        Unicode.decimal(c)
    }
}

/// Whether the code point `p`, of no decimal digit, is a digit as
/// `str.isdigit` reads it ("²").
fn other_digit(p: u32) -> bool {
    char::from_u32(p).is_some_and(|c| !c.is_ascii() && Unicode.digit(c))
}

/// `name`'s key by its letters and numbers, M9 before M10, as
/// `[(int(part), "") if part.isdigit() else (-1, part) for part in
/// re.split(r"(\d+)", name) if part]` keys the str of its code points
/// (`natural`): the words of the ValueError that `int` raises of a run of
/// decimal digits past `max_digits`, Python's limit
/// (`sys.get_int_max_str_digits()`, 0 for none), or of a run of other
/// characters that are all digits, whose `repr` CPython writes to 200
/// characters (`%.200R`).
pub fn natural(name: &[u8], max_digits: usize) -> Result<Vec<Part>, Bytes> {
    let points = python_str::code_points(name);
    let mut parts = Vec::new();
    let mut at = 0;
    while at < points.len() {
        let digits = decimal(points[at]).is_some();
        let end = at
            + points[at..]
                .iter()
                .take_while(|&&p| decimal(p).is_some() == digits)
                .count();
        let run = &points[at..end];
        if digits {
            if max_digits > 0 && run.len() > max_digits {
                return Err(format!(
                    "Exceeds the limit ({max_digits} digits) for integer string conversion: value \
                     has {} digits; use sys.set_int_max_str_digits() to increase the limit",
                    run.len()
                )
                .into_bytes());
            }
            let value: Vec<u8> = run
                .iter()
                .map(|&p| b'0' + decimal(p).expect("a decimal digit"))
                .skip_while(|&d| d == b'0')
                .collect();
            parts.push(Part::Number(value.len(), value));
        } else if run.iter().all(|&p| other_digit(p)) {
            let shown: String = python_str::repr(&encode(run)).chars().take(200).collect();
            return Err(format!("invalid literal for int() with base 10: {shown}").into_bytes());
        } else {
            parts.push(Part::Text(run.to_vec()));
        }
        at = end;
    }
    Ok(parts)
}

/// A group's name: its members joined by "/", in the order of their names'
/// letters and numbers, after its instance's path and ":" for a group of a
/// placed block (`group_name`), each the code points of a str; a
/// ValueError's words of the first member, in their order, whose key
/// Python's `int` refuses, of `max_digits` (`natural`), as `sorted` keys
/// them all first.
pub fn group_name(path: &[u8], members: &[&[u8]], max_digits: usize) -> Result<Bytes, Bytes> {
    let mut keyed = members
        .iter()
        .map(|&m| Ok((natural(m, max_digits)?, m)))
        .collect::<Result<Vec<_>, Bytes>>()?;
    // Stable, as `sorted` is.
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let joined = keyed
        .iter()
        .map(|&(_, m)| m)
        .collect::<Vec<_>>()
        .join(&b'/');
    Ok(if path.is_empty() {
        joined
    } else {
        [path, b":", &joined].concat()
    })
}

/// The name of the group that `name` names, its members in any order:
/// "M6/M5" is "M5/M6", "X1:M2/M1" is "X1:M1/M2" (`normal_name`), of
/// `max_digits` (`natural`).
pub fn normal_name(name: &[u8], max_digits: usize) -> Result<Bytes, Bytes> {
    let (path, members) = match name.iter().rposition(|&b| b == b':') {
        Some(at) => (&name[..at], &name[at + 1..]),
        None => (&name[..0], name),
    };
    group_name(
        path,
        &members.split(|&b| b == b'/').collect::<Vec<_>>(),
        max_digits,
    )
}

/// `value` to three significant digits, without an exponent or trailing
/// zeros: 4.6412 is "4.64", 0.5 "0.5", 160.2 "160" (`three_digits`).
pub fn three_digits(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return python_format::format_g(value);
    }
    let digits = (2 - value.abs().log10().floor() as i64).max(0);
    let text = python_format::format_fixed(value, digits as usize);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

/// `items` as a list in words: "a", "a and b", "a, b and c" (`in_words`).
pub fn in_words<S: AsRef<str>>(items: &[S]) -> String {
    match items {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [rest @ .., last] => {
            let rest: Vec<&str> = rest.iter().map(AsRef::as_ref).collect();
            format!("{} and {}", rest.join(", "), last.as_ref())
        }
    }
}

#[cfg(test)]
#[path = "matching_rules_tests.rs"]
mod tests;
