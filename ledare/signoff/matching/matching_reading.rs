// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching test's verdict on its check's report, from the report alone
//! (matching_reading.py; proposals/done/layout_in_rust.md, step 16i): the rules
//! that the target lists for the check, by group and rule (`rules_of`),
//! marked in the report (`mark_known`), the report as the target takes
//! Ledare's estimates (`as_taken`), the report for people (`summary`), and
//! what fails it (`problems`). A judge's crate (decisions/signoff.md,
//! "No action's program contains a test's judging code"), which the tests'
//! program and the sign-off table link; its binding went with
//! matching_reading.py, which gave it (16i-15j).
//!
//! What marks the report comes back as its marks, which the binding gave
//! back for the Python's own message, as the Python marked it, and which a
//! caller in Rust, the sign-off table, sets on its own report by
//! `apply_taking` and `apply_known`, as the Python set them, refusing
//! where the Python raised with its class and words (`Raised`).

use std::collections::{HashMap, HashSet};

use circuit_rust_proto::ledare::match_group::{Electrical, Geometry};
use listing::{Dict, Taken};
use matching_report_rust_proto::ledare::{
    MatchingGroup as Group, MatchingReport as Report, MatchingRule as Rule,
};
use matching_rules::{in_words, is_rule, meets, normal_name, three_digits};
use pool_reading::{Section, decline_item, guideline_decline_snippet};
use python_format::{format_g, is_space};

/// The key that names the check in `known_violations`.
pub const CHECK: &str = "matching";

/// The rules of matched groups that the symmetry test checks, by the check
/// that lists them (`_PARASITIC`).
fn parasitic(rule: &str) -> Option<&'static str> {
    if rule == COUPLING {
        Some("symmetry")
    } else if rule == DROPS {
        Some("drops")
    } else {
        None
    }
}

/// The rules of matched groups that the symmetry test checks: the drops'
/// and the coupling's, their words in the crate `match_properties`.
const DROPS: &str = match_properties::electrical(Electrical::WIRING_DROP_MATCH).word;
const COUPLING: &str = match_properties::electrical(Electrical::EQUAL_COUPLING_PER_UNIT).word;

/// The non-minimum size rule, which every PDK's exceptions validation holds in
/// `guideline_declines` (`ledare/exceptions/validate.rs`, `NON_MINIMUM`).
pub const NON_MINIMUM: &str = match_properties::geometry(Geometry::NON_MINIMUM_SIZE).word;

/// The rules whose figure an estimate may give, each a least that a
/// group's value must reach (`_LEAST`).
const LEAST: [&str; 1] = [NON_MINIMUM];

/// Whether `rule` belongs in `guideline_declines` rather than
/// `known_violations` on a PDK whose `PdkList.guideline_matching_rules` is
/// `guideline_rules` (matching `ledare/exceptions/validate.rs`'s
/// `is_guideline_item`): `non_minimum_size` always, and every rule named in
/// `guideline_rules`.
pub fn is_guideline_rule(rule: &str, guideline_rules: &[String]) -> bool {
    rule == NON_MINIMUM || guideline_rules.iter().any(|r| r == rule)
}

/// The exceptions section that lists matching rule `rule` under
/// `guideline_rules`.
pub fn section_of(rule: &str, guideline_rules: &[String]) -> Section {
    Section::of(is_guideline_rule(rule, guideline_rules))
}

/// The exceptions section for a `report.unknown` entry produced by
/// `mark_known` (`"<group>: <rule> for matching, ..."`).
fn unknown_section(entry: &str, guideline_rules: &[String]) -> Section {
    let suffix = format!(" for {CHECK},");
    let item = entry
        .split_once(&suffix)
        .map_or(entry, |(before, _)| before);
    let rule = item.rsplit_once(": ").map_or("", |(_, rule)| rule);
    section_of(rule, guideline_rules)
}

/// How `known_violations` names a group's rule for the check (`item`):
/// "M1+M2: end_dummies".
pub fn item(group: &str, rule: &str) -> String {
    signoff_checks::item_keys::format_group_rule(group, rule)
}

/// Rules listed, each with why, by group, in the order first listed.
pub type Rules = Vec<(String, Vec<(String, String)>)>;

/// Matching entries, each its item and why, by normalized group name, then
/// rule (`rules_of`): a ValueError's words of an item that isn't a group
/// and a rule, or a group's rule listed twice.
pub fn rules_of(entries: &[(String, String)]) -> Result<Rules, String> {
    let mut known: Rules = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut listed_rules: Vec<HashSet<String>> = Vec::new();
    for (listed, why) in entries {
        let Some((raw_group, rule)) = listed.rsplit_once(": ") else {
            return Err(format!(
                "{CHECK} lists {listed}, which isn't a matched group and a rule"
            ));
        };
        let group = normal_name(raw_group);
        let k = *at.entry(group.clone()).or_insert_with(|| {
            known.push((group.clone(), Vec::new()));
            listed_rules.push(HashSet::new());
            known.len() - 1
        });
        if !listed_rules[k].insert(rule.to_string()) {
            return Err(format!("{CHECK} lists {} twice", item(&group, rule)));
        }
        known[k].1.push((rule.to_string(), why.clone()));
    }
    Ok(known)
}

/// A mark of `mark_known`'s, in the order that the Python made them: an
/// entry that names nothing measured, by its item, for `unknown`; or a
/// listed rule's why, by its group's index and its own.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Unknown(String),
    Known(usize, usize, String),
}

/// Whether `text` is empty or Python's spaces alone: `not text.strip()`.
fn blank(text: &str) -> bool {
    text.chars().all(is_space)
}

/// The rules that `known` lists in `report`, by group, its members in any
/// order, then rule, and the entries that name nothing measured
/// (`mark_known`).
pub fn mark_known(report: &Report, known: &[(String, Vec<(String, String)>)]) -> Vec<Mark> {
    let mut marks = Vec::new();
    // The last group of a name, as a dict of them keeps it.
    let entries: HashMap<&str, usize> = report
        .groups
        .iter()
        .enumerate()
        .map(|(k, g)| (g.name.as_str(), k))
        .collect();
    let mut names: Vec<&(String, Vec<(String, String)>)> = known.iter().collect();
    names.sort_by(|(a, _), (b, _)| a.cmp(b));
    for (name, rules) in names {
        let group = normal_name(name);
        let entry = entries.get(group.as_str()).copied();
        let mut rules: Vec<&(String, String)> = rules.iter().collect();
        rules.sort();
        for (rule, why) in rules {
            let listed = format!("{} for {CHECK}", item(&group, rule));
            let Some(k) = entry else {
                marks.push(Mark::Unknown(format!(
                    "{listed}, but {group} is no matched group of {}",
                    report.cell
                )));
                continue;
            };
            let g = &report.groups[k];
            if !g.unchecked.is_empty() {
                marks.push(Mark::Unknown(format!(
                    "{listed}, but {group} isn't checked: {}",
                    g.unchecked
                )));
            } else if let Some(check) = parasitic(rule) {
                let named = if check == "drops" {
                    format!(" as {group}")
                } else {
                    String::new()
                };
                marks.push(Mark::Unknown(format!(
                    "{listed}, which the symmetry test checks: list it under {check}{named}"
                )));
            } else if !is_rule(rule) {
                marks.push(Mark::Unknown(format!(
                    "{listed}, but {} is no rule of the check's (see matching_rules.RULES)",
                    ledare_literals::quoted(rule)
                )));
            } else if let Some(r) = g.rules.iter().position(|r| r.rule == *rule) {
                let inapplicable = &g.rules[r].inapplicable;
                if !inapplicable.is_empty() {
                    marks.push(Mark::Unknown(format!(
                        "{listed}, which doesn't apply to {group}: {inapplicable}"
                    )));
                } else if blank(why) {
                    marks.push(Mark::Unknown(format!("{listed}, with no reason")));
                } else {
                    marks.push(Mark::Known(k, r, why.clone()));
                }
            } else {
                marks.push(Mark::Unknown(format!(
                    "{listed}, which {group}'s intents don't ask for"
                )));
            }
        }
    }
    marks
}

/// `math.isclose(a, b, rel_tol)`, of no absolute tolerance.
fn is_close(a: f64, b: f64, rel_tol: f64) -> bool {
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    let diff = (b - a).abs();
    diff <= (rel_tol * b).abs() || diff <= (rel_tol * a).abs()
}

/// A rule held to the block's own figure: its index in its group, and its
/// detail, limit and verdict.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub at: usize,
    pub detail: String,
    pub limit: f64,
    pub passed: bool,
}

/// A group as the target takes Ledare's estimates: the indices of the rules
/// that it keeps, in order, those held to the block's own figure, and the
/// level that it meets, where it is recomputed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taking {
    pub kept: Vec<usize>,
    pub changes: Vec<Change>,
    pub meets: Option<String>,
}

/// `report` as the target takes Ledare's estimates of the PDK's figures
/// that held its groups, `taken`, and what is wrong with what it takes,
/// each problem once (`as_taken`): a rule whose estimate it declines is
/// dropped; one whose estimate it gives its own figure for is held to it;
/// the level met is recomputed by what is left.
pub fn as_taken(report: &Report, taken: &Taken) -> (Vec<String>, Vec<Taking>) {
    let mut held: Dict<bool> = Dict::new();
    for e in &report.estimated {
        held.set(&e.estimate, e.held != 0);
    }
    let mut problems = listing::stale(taken, &held, CHECK, &report.pdk);
    let mut groups = Vec::with_capacity(report.groups.len());
    for group in &report.groups {
        let mut taking = Taking::default();
        let mut dropped: Vec<&str> = Vec::new();
        for (at, rule) in group.rules.iter().enumerate() {
            if taken.declined.contains(&rule.estimate) {
                dropped.push(&rule.rule);
                continue;
            }
            let figure = taken
                .figures
                .get(&rule.estimate)
                .and_then(|given| given.get(""));
            if let Some(&figure) = figure.filter(|_| LEAST.contains(&rule.rule.as_str())) {
                if is_close(figure, rule.limit, 1e-9) {
                    problems.push(format!(
                        "the target gives {}'s own figure, {}, on {}: a block overrides an \
                         estimate with a figure of its own, or takes it",
                        rule.estimate,
                        format_g(figure),
                        report.pdk
                    ));
                }
                taking.changes.push(Change {
                    at,
                    detail: format!(
                        "{}; held to {} times, the block's own figure, in place of {}'s {}",
                        rule.detail,
                        three_digits(figure),
                        rule.estimate,
                        three_digits(rule.limit)
                    ),
                    limit: figure,
                    passed: rule.value >= figure,
                });
            }
            taking.kept.push(at);
        }
        if (!dropped.is_empty() || !taking.changes.is_empty()) && !group.meets.is_empty() {
            taking.meets = Some(meets(&passed(group, &taking), &group.level, &dropped));
        }
        groups.push(taking);
    }
    let mut seen = HashSet::new();
    problems.retain(|p| seen.insert(p.clone()));
    (problems, groups)
}

/// Python's IndexError's words of a list's index out of its range, as a
/// message's repeated field raises it.
pub const OUT_OF_RANGE: &str = "list index out of range";

/// Python's TypeError's words of an index that doesn't fit a Py_ssize_t,
/// as a message's repeated field raises it (`index`).
pub const NOT_AN_INDEX: &str = "list indices must be integers";

/// The classes of what the Python's replay of the marks raises.
pub const INDEX_ERROR: &str = "IndexError";
pub const TYPE_ERROR: &str = "TypeError";
pub const VALUE_ERROR: &str = "ValueError";

/// What the Python raised: its class and words, in the form of
/// answers_reading's `Raised`, so that a caller writes the last line of
/// Python's traceback, "<class>: <words>", without guessing the class from
/// the words.
#[derive(Clone, Debug, PartialEq)]
pub struct Raised {
    pub class: &'static str,
    pub words: String,
}

impl Raised {
    fn new(class: &'static str, words: impl Into<String>) -> Raised {
        Raised {
            class,
            words: words.into(),
        }
    }

    /// The class and the words that the Python's exception prints, the
    /// last line of its traceback, "<class>: <words>" (every judge crate's
    /// `Raised` gives them by this accessor).
    pub fn python(&self) -> (&'static str, String) {
        (self.class, self.words.clone())
    }
}

/// `at` as an index of a message's repeated field of `len` items, as
/// Python's protobuf (upb, `PyUpb_IndexToRange` in its python/protobuf.c,
/// protobuf 33.4) reads the Python int that the binding gave: by
/// `PyNumber_AsSsize_t`, so that one past `isize::MAX`, a Py_ssize_t's
/// most, of the pointer's width as `isize` is, raises a TypeError,
/// `NOT_AN_INDEX`; then one past the field's items an IndexError,
/// `OUT_OF_RANGE`. (A negative index, which counts from the end, a usize
/// can't be.)
fn index(at: usize, len: usize) -> Result<usize, Raised> {
    if isize::try_from(at).is_err() {
        Err(Raised::new(TYPE_ERROR, NOT_AN_INDEX))
    } else if at >= len {
        Err(Raised::new(INDEX_ERROR, OUT_OF_RANGE))
    } else {
        Ok(at)
    }
}

/// Sets `as_taken`'s takings, `groups`, one for each of `report`'s groups,
/// on `report`, as matching_reading.py's `as_taken` sets them on its
/// caller's message, group by group: each rule held to the block's own
/// figure its detail, limit and verdict, in the changes' order; then the
/// group's rules those kept, in their order, an index kept twice a rule
/// twice; and its level met where it is recomputed. For a caller in Rust,
/// the sign-off table, which keeps its own copy of the report; the binding
/// gave the takings to the Python instead.
///
/// Refused where the Python raises, its class and words, with what it set
/// before left set and nothing after:
///
/// - a change's index past `isize::MAX`: a TypeError, `NOT_AN_INDEX`
///   (`index`); else past its group's rules: an IndexError,
///   `OUT_OF_RANGE`; either way every group before it taken, and of its own
///   group the changes before it set, its rules not replaced and its level
///   not set;
/// - a kept index past `isize::MAX`: a TypeError, `NOT_AN_INDEX`; else
///   past its group's rules: an IndexError, `OUT_OF_RANGE`; the first such
///   of the kept in their order; either way every group before it taken,
///   and of its own group every change set, its rules not replaced and its
///   level not set;
/// - takings of other than one a group: `zip(..., strict=True)`'s
///   ValueError, "zip() argument 2 is shorter than argument 1" or "...
///   longer than ...", after every pair of a group and its taking is
///   taken, as `zip` finds the shorter at its end.
pub fn apply_taking(report: &mut Report, groups: &[Taking]) -> Result<(), Raised> {
    for (group, taking) in report.groups.iter_mut().zip(groups) {
        for change in &taking.changes {
            let at = index(change.at, group.rules.len())?;
            let rule = &mut group.rules[at];
            rule.detail = change.detail.clone();
            rule.limit = change.limit;
            rule.passed = change.passed;
        }
        let kept = taking
            .kept
            .iter()
            .map(|&at| Ok(group.rules[index(at, group.rules.len())?].clone()))
            .collect::<Result<Vec<_>, Raised>>()?;
        group.rules = kept;
        if let Some(meets) = &taking.meets {
            group.meets = meets.clone();
        }
    }
    let zip = |words: &str| Err(Raised::new(VALUE_ERROR, words));
    match groups.len().cmp(&report.groups.len()) {
        std::cmp::Ordering::Less => zip("zip() argument 2 is shorter than argument 1"),
        std::cmp::Ordering::Greater => zip("zip() argument 2 is longer than argument 1"),
        std::cmp::Ordering::Equal => Ok(()),
    }
}

/// Sets `mark_known`'s marks on `report`, one at a time in their order, as
/// matching_reading.py's `mark_known` sets them on its caller's message: an
/// entry that names nothing measured appended to its `unknown`, a listed
/// rule's why its `known`. For a caller in Rust, the sign-off table; the
/// binding gave the marks to the Python instead.
///
/// Refused where the Python raises, its class and words, with the marks
/// before it set and none after:
///
/// - a mark of a group's index past `isize::MAX`: a TypeError,
///   `NOT_AN_INDEX` (`index`); else past the report's groups: an
///   IndexError, `OUT_OF_RANGE`; then, of its group, a rule's index alike,
///   past `isize::MAX` a TypeError, past the group's rules an IndexError,
///   as the Python indexes the groups before the rules; that mark not set.
pub fn apply_known(report: &mut Report, marks: &[Mark]) -> Result<(), Raised> {
    for mark in marks {
        match mark {
            Mark::Unknown(words) => report.unknown.push(words.clone()),
            Mark::Known(group, rule, why) => {
                let at = index(*group, report.groups.len())?;
                let group = &mut report.groups[at];
                let at = index(*rule, group.rules.len())?;
                let rule = &mut group.rules[at];
                rule.known = why.clone();
            }
        }
    }
    Ok(())
}

/// Whether each kept rule of `group` passes, as `taking` holds it, by rule,
/// each once, the last of a rule's, as a dict of them keeps it.
fn passed<'g>(group: &'g Group, taking: &Taking) -> Vec<(&'g str, bool)> {
    let changed: HashMap<usize, bool> = taking.changes.iter().map(|c| (c.at, c.passed)).collect();
    let mut out: Vec<(&str, bool)> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for &k in &taking.kept {
        let rule = group.rules[k].rule.as_str();
        let pass = changed.get(&k).copied().unwrap_or(group.rules[k].passed);
        match at.get(rule) {
            Some(&j) => out[j].1 = pass,
            None => {
                at.insert(rule, out.len());
                out.push((rule, pass));
            }
        }
    }
    out
}

/// The rules of `group` that the layout measured falls short of, by index:
/// not a placed block's group's that are its cell's own (`shortfalls`).
pub fn shortfalls(group: &Group) -> Vec<usize> {
    group
        .rules
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.passed && !r.inner)
        .map(|(k, _)| k)
        .collect()
}

/// The instance that holds a placed block's group: "X1" of "X1/X3/M1+M2"
/// (`_holder`).
fn holder(group: &Group) -> &str {
    let name = group.name.as_str();
    circuit_references::Reference::split(name)
        .path
        .first()
        .copied()
        .unwrap_or(name)
}

fn limit(rule: &Rule) -> String {
    if rule.unit.is_empty() {
        three_digits(rule.limit)
    } else {
        format!("{} {}", three_digits(rule.limit), rule.unit)
    }
}

/// Wraps the matching summary in the Python report's format.
pub fn fill(text: &str) -> String {
    cpython_textwrap::fill(text, is_space)
}

/// `text` with the space between an ASCII digit and "um" or "%" no-break,
/// "\xa0", so that a number keeps its unit on its line.
fn keep_units(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if c.is_ascii_digit() && chars.get(at + 1) == Some(&' ') {
            let unit = if chars[at + 2..].starts_with(&['u', 'm']) {
                Some("um")
            } else if chars.get(at + 2) == Some(&'%') {
                Some("%")
            } else {
                None
            };
            if let Some(unit) = unit {
                out.push(c);
                out.push('\u{a0}');
                out.push_str(unit);
                at += 2 + unit.len();
                continue;
            }
        }
        out.push(c);
        at += 1;
    }
    out
}

/// What `report` says, for people (`summary`): each group's shortfalls,
/// the groups that weren't checked, and the cells placed that no test of
/// their own draws.
pub fn summary(report: &Report) -> String {
    let untested: String = report
        .untested
        .iter()
        .map(|entry| {
            format!(
                "\n{}",
                fill(&format!(
                    "placed as a cell that no test of its own checks: {entry}"
                ))
            )
        })
        .collect();
    if !report.error.is_empty() {
        return format!(
            "Matching of {} on {}: its devices couldn't be recognised:\n{}{untested}",
            report.cell, report.pdk, report.error
        );
    }
    if report.groups.is_empty() {
        return format!(
            "{} has no geometric matching intents, so nothing to measure{untested}",
            report.cell
        );
    }
    let checked: Vec<&Group> = report
        .groups
        .iter()
        .filter(|g| g.unchecked.is_empty())
        .collect();
    let short = checked.iter().filter(|g| !shortfalls(g).is_empty()).count();
    let verdict = if checked.is_empty() {
        "no group is checked".to_string()
    } else {
        format!(
            "{short} of {} groups fall short of their level",
            checked.len()
        )
    };
    let mut lines = vec![format!(
        "Matching of {} on {}: {verdict}",
        report.cell, report.pdk
    )];
    for g in &report.groups {
        let head = format!("{} ({}): ", g.name, g.level);
        let text = if !g.unchecked.is_empty() {
            format!("{head}not checked: {}", g.unchecked)
        } else if g.rules.iter().all(|r| r.passed) {
            let meets = if g.level == "custom" {
                "meets its intents"
            } else {
                "meets its level"
            };
            format!("{head}{meets}")
        } else {
            let mut parts: Vec<String> = shortfalls(g)
                .into_iter()
                .map(|k| {
                    let r = &g.rules[k];
                    let mut part = format!("{}: {} (limit {})", r.rule, r.detail, limit(r));
                    if !r.known.is_empty() {
                        part += &format!(", known: {}", r.known);
                    }
                    part
                })
                .collect();
            let inner: Vec<&str> = g
                .rules
                .iter()
                .filter(|r| !r.passed && r.inner)
                .map(|r| r.rule.as_str())
                .collect();
            if !inner.is_empty() {
                parts.push(format!(
                    "as in {}'s cell by itself, which its block's own test checks: {}",
                    holder(g),
                    in_words(&inner)
                ));
            }
            format!("{head}meets {}; {}", g.meets, parts.join("; "))
        };
        lines.push(fill(&keep_units(&text)).replace('\u{a0}', " "));
    }
    lines.join("\n") + &untested
}

/// Why the matching test fails, each problem's words (`problems`): a cell
/// placed that no test of its own checks, a rule that falls short that
/// the target doesn't list, a listed one that doesn't fall short or that a
/// placed block's cell falls short of as much by itself, and an entry that
/// names nothing measured; none if it passes. Names `guideline_declines` for
/// `non_minimum_size` and `known_violations` for other rules; use
/// [`problems_with_guidelines`] when the PDK's `guideline_matching_rules` are
/// known.
pub fn problems(report: &Report) -> Vec<String> {
    problems_with_guidelines(report, &[])
}

/// Like [`problems`], naming `guideline_declines` for `non_minimum_size` and
/// every rule in `guideline_rules` (`PdkList.guideline_matching_rules`), and
/// `known_violations` for every other rule, matching
/// `ledare/exceptions/validate.rs`.
pub fn problems_with_guidelines(report: &Report, guideline_rules: &[String]) -> Vec<String> {
    let mut found: Vec<String> = report
        .untested
        .iter()
        .map(|entry| {
            format!(
                "{entry}, is placed as a cell that no test of its own checks, which only a \
                 module of this block's own code may be: place it as a child's target draws \
                 it, at the child's parameters, with its layout (see the children test)"
            )
        })
        .collect();
    if !report.error.is_empty() {
        let mut out = vec![report.error.clone()];
        out.extend(found);
        return out;
    }
    for g in &report.groups {
        for r in &g.rules {
            let listed = format!("{}: {}", g.name, r.rule);
            let section = section_of(&r.rule, guideline_rules).name();
            if !r.passed && !r.inner && r.known.is_empty() {
                found.push(format!(
                    "{listed} falls short, which {section} doesn't list for {CHECK} on {}",
                    report.pdk
                ));
            } else if !r.known.is_empty() && r.passed {
                found.push(format!(
                    "{section} lists {listed} for {CHECK}, which {} meets: remove it \
                     from the list",
                    g.name
                ));
            } else if !r.known.is_empty() && r.inner {
                found.push(format!(
                    "{section} lists {listed} for {CHECK}, which falls short as much in \
                     {}'s cell by itself, which its block's own test checks: list it there, not \
                     in this block's {section}",
                    holder(g)
                ));
            }
        }
    }
    found.extend(report.unknown.iter().map(|entry| {
        format!(
            "{} lists {entry}",
            unknown_section(entry, guideline_rules).name()
        )
    }));
    found
}

/// The pasteable `guideline_decline` entry declining every unlisted non-inner
/// failing guideline rule of `report` under `guideline_rules`
/// (`non_minimum_size` plus `PdkList.guideline_matching_rules`). Returns
/// `None` when `report.error` is non-empty or no unlisted guideline rule
/// falls short.
pub fn guideline_decline_entry(report: &Report, guideline_rules: &[String]) -> Option<String> {
    if !report.error.is_empty() {
        return None;
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut items: Vec<String> = Vec::new();
    for g in &report.groups {
        for r in &g.rules {
            if !r.passed
                && !r.inner
                && r.known.is_empty()
                && is_guideline_rule(&r.rule, guideline_rules)
            {
                let name = item(&g.name, &r.rule);
                if seen.insert(name.clone()) {
                    items.push(decline_item(&name, None));
                }
            }
        }
    }
    guideline_decline_snippet(CHECK, &report.pdk, &items)
}

#[cfg(test)]
#[path = "matching_reading_tests.rs"]
mod tests;
