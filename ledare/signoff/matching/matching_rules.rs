//! The matching check's rules, each with the lowest level of a matched group
//! that asks for it, and how the check names its groups and figures, as
//! matching_rules.py gives them, for the matching test's verdict
//! (matching_reading.rs; proposals/layout_in_rust.md, step 16i): `RULES`,
//! `level_rules`, `meets`, `group_name`, `normal_name`, `three_digits` and
//! `in_words`. It judges nothing, as matching_rules.py doesn't, so that the
//! check's program may share it with the verdict (decisions/verification.md,
//! "No action's program contains a test's judging code");
//! matching_rules_test.py holds the two's rules alike. A name is the code
//! points of a str, as `encode("utf-8", "surrogatepass")` writes them, as
//! the test's Python gives it (python_str.rs).

use python_str::Bytes;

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

/// Whether the code point `p` is an ASCII digit (`'0'..='9'`).
fn ascii_digit(p: u32) -> bool {
    (b'0' as u32..=b'9' as u32).contains(&p)
}

/// `name`'s key by its non-digit runs and ASCII digit runs (M9 before M10),
/// comparing digit runs by numeric value with no digit cap (`natural`).
pub fn natural(name: &[u8]) -> Vec<Part> {
    let points = python_str::code_points(name);
    let mut parts = Vec::new();
    let mut at = 0;
    while at < points.len() {
        let digits = ascii_digit(points[at]);
        let end = at
            + points[at..]
                .iter()
                .take_while(|&&p| ascii_digit(p) == digits)
                .count();
        let run = &points[at..end];
        if digits {
            let value: Vec<u8> = run
                .iter()
                .map(|&p| p as u8)
                .skip_while(|&d| d == b'0')
                .collect();
            parts.push(Part::Number(value.len(), value));
        } else {
            parts.push(Part::Text(run.to_vec()));
        }
        at = end;
    }
    parts
}

/// A group's name: its members joined by "/", in the order of their names'
/// letters and ASCII numbers, after its instance's path and ":" for a group of
/// a placed block (`group_name`), each the code points of a str.
pub fn group_name(path: &[u8], members: &[&[u8]]) -> Bytes {
    let mut keyed: Vec<(Vec<Part>, &[u8])> = members.iter().map(|&m| (natural(m), m)).collect();
    // Stable, as `sorted` is.
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let joined = keyed
        .iter()
        .map(|&(_, m)| m)
        .collect::<Vec<_>>()
        .join(&b'/');
    if path.is_empty() {
        joined
    } else {
        [path, b":", &joined].concat()
    }
}

/// The name of the group that `name` names, its members in any order:
/// "M6/M5" is "M5/M6", "X1:M2/M1" is "X1:M1/M2" (`normal_name`).
pub fn normal_name(name: &[u8]) -> Bytes {
    let (path, members) = match name.iter().rposition(|&b| b == b':') {
        Some(at) => (&name[..at], &name[at + 1..]),
        None => (&name[..0], name),
    };
    group_name(path, &members.split(|&b| b == b'/').collect::<Vec<_>>())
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
