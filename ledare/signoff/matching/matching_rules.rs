// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching check's rules, each with the lowest level of a matched group
//! that asks for it, and how the check names its groups and figures, as
//! matching_rules.py gives them, for the matching test's verdict
//! (matching_reading.rs; proposals/done/layout_in_rust.md, step 16i): `RULES`,
//! `level_rules`, `meets`, `group_name`, `normal_name`, `three_digits` and
//! `in_words`. It judges nothing, as matching_rules.py doesn't, so that the
//! check's program may share it with the verdict (decisions/signoff.md,
//! "No action's program contains a test's judging code");
//! matching_rules_test.py holds the two's rules alike. Names are UTF-8 strings.

use match_properties::{GEOMETRY, PRESETS, lowest};

pub use match_properties::{WITHOUT, in_words};

/// A matched group's level of geometric matching, lowest first (`LEVELS`),
/// the presets' names.
pub const LEVELS: [&str; 3] = [PRESETS[0].0, PRESETS[1].0, PRESETS[2].0];

/// The rules, in the order they are reported, each with the rank in
/// `LEVELS` of the lowest level that asks for it (`RULES`): each geometric
/// property's word in the crate `match_properties`, in the order of their
/// numbers, and its preset.
pub const RULES: [(&str, usize); 18] = {
    let mut found = [("", 0); 18];
    let mut at = 0;
    while at < GEOMETRY.len() {
        found[at] = (GEOMETRY[at].word, lowest(GEOMETRY[at].property));
        at += 1;
    }
    found
};

/// Whether `rule` is one of the check's (`rule in RULES`).
pub fn is_rule(rule: &str) -> bool {
    RULES.iter().any(|&(name, _)| name == rule)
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

/// The labels of `rules`, as a level's label names them: "same well" of
/// `same_well`, a rule that names no property itself.
fn labels<'r>(rules: &[&'r str]) -> Vec<&'r str> {
    (rules.iter())
        .map(|&rule| match_properties::label_of(rule).unwrap_or(rule))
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
            format!("{candidate}{WITHOUT}{}", in_words(&labels(&lacks)))
        };
    }
    found
}

/// A part of a name's key (`natural`), as Python's `(int(part), "")` and
/// `(-1, part)` order them: a run of other characters, in UTF-8 / scalar-value
/// order, before any number; a number by its digits' count without leading
/// zeros, then its digits, so that two compare as their values.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Text(String),
    Number(usize, String),
}

/// `name`'s key by its non-digit runs and ASCII digit runs (M9 before M10),
/// comparing digit runs by numeric value with no digit cap (`natural`).
pub fn natural(name: &str) -> Vec<Part> {
    let bytes = name.as_bytes();
    let mut parts = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let digits = bytes[at].is_ascii_digit();
        let mut end = at + 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() == digits {
            end += 1;
        }
        // Every ASCII digit is a single-byte UTF-8 code point, so `at` and
        // `end` always fall on UTF-8 character boundaries.
        let run = &name[at..end];
        if digits {
            let value = run.trim_start_matches('0');
            parts.push(Part::Number(value.len(), value.to_owned()));
        } else {
            parts.push(Part::Text(run.to_owned()));
        }
        at = end;
    }
    parts
}

/// A group's name, as a reference names a group: its members joined by
/// "+", in the order of their names' letters and ASCII numbers, and of
/// names that number alike (`M007`, `M7`) in the order of their bytes, so
/// that every order of the same members has one name, after its instance's
/// path and "/" for a group of a placed block, "M1+M2", "X1/X3/M1+M2"
/// (`group_name`).
pub fn group_name(path: &str, members: &[&str]) -> String {
    let mut keyed: Vec<(Vec<Part>, &str)> = members.iter().map(|&m| (natural(m), m)).collect();
    keyed.sort();
    let joined = circuit_references::group(keyed.iter().map(|&(_, m)| m));
    if path.is_empty() {
        joined
    } else {
        circuit_references::join([path, joined.as_str()])
    }
}

/// The name of the group that `name` names, its members in any order:
/// "M6+M5" is "M5+M6", "X1/M2+M1" is "X1/M1+M2" (`normal_name`), read as a
/// reference: its path, and its leaf split at each `+`, whatever its
/// members' form.
pub fn normal_name(name: &str) -> String {
    let reference = circuit_references::Reference::split(name);
    let members: Vec<&str> = reference.leaf.split(circuit_references::MEMBERS).collect();
    group_name(&circuit_references::join(&reference.path), &members)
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

#[cfg(test)]
#[path = "matching_rules_tests.rs"]
mod tests;
