//! The matching test's verdict on its check's report, from the report alone
//! (matching_reading.py; proposals/layout_in_rust.md, step 16i): the rules
//! that the target lists for the check, by group and rule (`rules_of`),
//! marked in the report (`mark_known`), the report as the target takes
//! Ledare's estimates (`as_taken`), the report for people (`summary`), and
//! what fails it (`problems`). A judge's crate (decisions/verification.md,
//! "No action's program contains a test's judging code"), whose binding,
//! `ledare.signoff.matching._matching_reading`, matching_reading.py gives
//! until the tests' program is Rust (16i-15).
//!
//! What marks the report comes back as its marks, which the binding gives
//! back for the Python's own message, as the Python marked it, and which a
//! caller in Rust, the sign-off table, sets on its own report by
//! `apply_taking` and `apply_known`, as the Python sets them, refusing
//! where the Python raises with its class and words (`Raised`).
//!
//! `fill` is derived from CPython 3.12's Lib/textwrap.py
//! (`TextWrapper._munge_whitespace`, `_split`, `_wrap_chunks`,
//! `_handle_long_word`), Copyright (C) 1999-2001 Gregory P. Ward,
//! Copyright (C) 2002, 2003 Python Software Foundation, as the file says,
//! and Copyright (c) 2001 Python Software Foundation; All Rights Reserved;
//! under the PSF License Agreement, as third_party/licenses/README.md says.

use std::collections::{HashMap, HashSet};

use listing::{Bytes, Dict, Taken};
use matching_report_rust_proto::ledare::{
    MatchingGroup as Group, MatchingReport as Report, MatchingRule as Rule,
};
use matching_rules::{in_words, is_rule, meets, normal_name, three_digits};
use python_format::{format_g, is_space};
use signoff_items::{Digits, Unicode};

/// The key that names the check in `known_violations`.
pub const CHECK: &str = "matching";

/// The rules of matched groups that the symmetry test checks, by the check
/// that lists them (`_PARASITIC`).
fn parasitic(rule: &[u8]) -> Option<&'static str> {
    match rule {
        b"same coupling" => Some("symmetry"),
        b"same drops" => Some("drops"),
        _ => None,
    }
}

/// The rules whose figure an estimate may give, each a least that a
/// group's value must reach (`_LEAST`).
const LEAST: [&str; 1] = ["non-minimum size"];

fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
}

/// How `known_violations` names a group's rule for the check (`item`):
/// "M1/M2: dummies".
pub fn item(group: &[u8], rule: &[u8]) -> Bytes {
    cat(&[group, b": ", rule])
}

/// Rules listed, each with why, by group, in the order first listed.
pub type Rules = Vec<(Bytes, Vec<(Bytes, Bytes)>)>;

/// Where `needle` is last in `haystack`, as `str.rpartition` finds it.
fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

/// Matching entries, each its item and why, by normalized group name, then
/// rule (`rules_of`): a ValueError's words of an item that isn't a group
/// and a rule, a group's rule listed twice, or a member's name whose key
/// Python's `int` refuses, of `max_digits` (`matching_rules::natural`).
pub fn rules_of(entries: &[(Bytes, Bytes)], max_digits: usize) -> Result<Rules, Bytes> {
    let mut known: Rules = Vec::new();
    let mut at: HashMap<Bytes, usize> = HashMap::new();
    let mut listed_rules: Vec<HashSet<Bytes>> = Vec::new();
    for (listed, why) in entries {
        let Some(split) = rfind(listed, b": ") else {
            return Err(cat(&[
                CHECK.as_bytes(),
                b" lists ",
                listed,
                b", which isn't a matched group and a rule",
            ]));
        };
        let rule = &listed[split + 2..];
        let group = normal_name(&listed[..split], max_digits)?;
        let k = *at.entry(group.clone()).or_insert_with(|| {
            known.push((group.clone(), Vec::new()));
            listed_rules.push(HashSet::new());
            known.len() - 1
        });
        if !listed_rules[k].insert(rule.to_vec()) {
            return Err(cat(&[
                CHECK.as_bytes(),
                b" lists ",
                &item(&group, rule),
                b" twice",
            ]));
        }
        known[k].1.push((rule.to_vec(), why.clone()));
    }
    Ok(known)
}

/// A mark of `mark_known`'s, in the order that the Python made them: an
/// entry that names nothing measured, by its item, for `unknown`; or a
/// listed rule's why, by its group's index and its own.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Unknown(Bytes),
    Known(usize, usize, Bytes),
}

/// How `mark_known` marked the report, in order, and a ValueError's words,
/// where a name's key raised it, after the marks made before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub marks: Vec<Mark>,
    pub error: Option<Bytes>,
}

/// Whether the str of `text`'s code points is empty or Python's spaces
/// alone: `not text.strip()`.
fn blank(text: &[u8]) -> bool {
    listing::code_points(text)
        .into_iter()
        .all(|p| char::from_u32(p).is_some_and(is_space))
}

/// The rules that `known` lists in `report`, by group, its members in any
/// order, then rule, each the code points of a str, and the entries that
/// name nothing measured (`mark_known`); `int`'s limit `max_digits`
/// (`matching_rules::natural`).
pub fn mark_known(
    report: &Report,
    known: &[(Bytes, Vec<(Bytes, Bytes)>)],
    max_digits: usize,
) -> Known {
    let mut out = Known::default();
    // The last group of a name, as a dict of them keeps it.
    let entries: HashMap<&[u8], usize> = report
        .groups
        .iter()
        .enumerate()
        .map(|(k, g)| (g.name.as_bytes(), k))
        .collect();
    let mut names: Vec<&(Bytes, Vec<(Bytes, Bytes)>)> = known.iter().collect();
    names.sort_by_cached_key(|(name, _)| listing::code_points(name));
    for (name, rules) in names {
        let group = match normal_name(name, max_digits) {
            Ok(group) => group,
            Err(words) => {
                out.error = Some(words);
                return out;
            }
        };
        let entry = entries.get(group.as_slice()).copied();
        let mut rules: Vec<&(Bytes, Bytes)> = rules.iter().collect();
        rules.sort_by_cached_key(|(rule, why)| {
            (listing::code_points(rule), listing::code_points(why))
        });
        for (rule, why) in rules {
            let listed = cat(&[&item(&group, rule), b" for ", CHECK.as_bytes()]);
            let Some(k) = entry else {
                out.marks.push(Mark::Unknown(cat(&[
                    &listed,
                    b", but ",
                    &group,
                    b" is no matched group of ",
                    report.cell.as_bytes(),
                ])));
                continue;
            };
            let g = &report.groups[k];
            if !g.unchecked.is_empty() {
                out.marks.push(Mark::Unknown(cat(&[
                    &listed,
                    b", but ",
                    &group,
                    b" isn't checked: ",
                    g.unchecked.as_bytes(),
                ])));
            } else if let Some(check) = parasitic(rule) {
                let named: Bytes = if check == "drops" {
                    cat(&[b" as ", &group])
                } else {
                    Vec::new()
                };
                out.marks.push(Mark::Unknown(cat(&[
                    &listed,
                    b", which the symmetry test checks: list it under ",
                    check.as_bytes(),
                    &named,
                ])));
            } else if !is_rule(rule) {
                out.marks.push(Mark::Unknown(cat(&[
                    &listed,
                    b", but ",
                    listing::repr(rule).as_bytes(),
                    b" is no rule of the check's (see matching_rules.RULES)",
                ])));
            } else if let Some(r) = g.rules.iter().position(|r| r.rule.as_bytes() == rule) {
                let inapplicable = &g.rules[r].inapplicable;
                if !inapplicable.is_empty() {
                    out.marks.push(Mark::Unknown(cat(&[
                        &listed,
                        b", which doesn't apply to ",
                        &group,
                        b": ",
                        inapplicable.as_bytes(),
                    ])));
                } else if blank(why) {
                    out.marks
                        .push(Mark::Unknown(cat(&[&listed, b", with no reason"])));
                } else {
                    out.marks.push(Mark::Known(k, r, why.clone()));
                }
            } else {
                out.marks.push(Mark::Unknown(cat(&[
                    &listed,
                    b", which ",
                    &group,
                    b"'s intents don't ask for",
                ])));
            }
        }
    }
    out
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
pub fn as_taken(report: &Report, taken: &Taken) -> (Vec<Bytes>, Vec<Taking>) {
    let mut held: Dict<bool> = Dict::new();
    for e in &report.estimated {
        held.set(e.estimate.as_bytes(), e.held != 0);
    }
    let mut problems = listing::stale(taken, &held, CHECK.as_bytes(), report.pdk.as_bytes());
    let mut groups = Vec::with_capacity(report.groups.len());
    for group in &report.groups {
        let mut taking = Taking::default();
        let mut dropped: Vec<&str> = Vec::new();
        for (at, rule) in group.rules.iter().enumerate() {
            if taken.declined.contains(rule.estimate.as_bytes()) {
                dropped.push(&rule.rule);
                continue;
            }
            let figure = taken
                .figures
                .get(rule.estimate.as_bytes())
                .and_then(|given| given.get(b""));
            if let Some(&figure) = figure.filter(|_| LEAST.contains(&rule.rule.as_str())) {
                if is_close(figure, rule.limit, 1e-9) {
                    problems.push(
                        format!(
                            "the target gives {}'s own figure, {}, on {}: a block overrides an \
                             estimate with a figure of its own, or takes it",
                            rule.estimate,
                            format_g(figure),
                            report.pdk
                        )
                        .into_bytes(),
                    );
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
pub const UNICODE_ENCODE_ERROR: &str = "UnicodeEncodeError";

/// What the Python raised: its class and words, the code points of a str,
/// in the form of answers_reading's `Raised`, so that a caller writes the
/// last line of Python's traceback, "<class>: <words>", without guessing
/// the class from the words.
#[derive(Clone, Debug, PartialEq)]
pub struct Raised {
    pub class: &'static str,
    pub words: Bytes,
}

impl Raised {
    fn new(class: &'static str, words: impl Into<Bytes>) -> Raised {
        Raised {
            class,
            words: words.into(),
        }
    }

    /// The class and the words that the Python's exception prints, the
    /// last line of its traceback, "<class>: <words>": the words a str's
    /// code points, which may hold a lone surrogate (every judge crate's
    /// `Raised` gives them by this accessor).
    pub fn python(&self) -> (&'static str, Bytes) {
        (self.class, self.words.clone())
    }
}

/// `words`, the code points of a str, as the str that a message's string
/// field takes; else the UnicodeEncodeError that the message raises of a
/// str with a lone surrogate, as CPython's UTF-8 encoder words it, of the
/// first run of surrogates: "'utf-8' codec can't encode character
/// '\udcff' in position 0: surrogates not allowed", or "... characters in
/// position 2-3: ...".
fn encoded(words: &[u8]) -> Result<String, Raised> {
    if let Ok(text) = std::str::from_utf8(words) {
        return Ok(text.to_string());
    }
    let points = listing::code_points(words);
    let surrogate = |p: &u32| (0xD800..=0xDFFF).contains(p);
    let start = points.iter().position(surrogate).unwrap_or(0);
    let run = points[start..]
        .iter()
        .take_while(|p| surrogate(p))
        .count()
        .max(1);
    let words = if run == 1 {
        format!(
            "'utf-8' codec can't encode character '\\u{:04x}' in position {start}: surrogates \
             not allowed",
            points.get(start).copied().unwrap_or(0)
        )
    } else {
        format!(
            "'utf-8' codec can't encode characters in position {start}-{}: surrogates not \
             allowed",
            start + run - 1
        )
    };
    Err(Raised::new(UNICODE_ENCODE_ERROR, words))
}

/// `at` as an index of a message's repeated field of `len` items, as
/// Python's protobuf (upb, `PyUpb_IndexToRange` in its python/protobuf.c,
/// protobuf 33.4) reads the Python int that the binding gives: by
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
/// gives the takings to the Python instead.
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

/// Sets `mark_known`'s marks, `known`, on `report`, one at a time in their
/// order, as matching_reading.py's `mark_known` sets them on its caller's
/// message: an entry that names nothing measured appended to its
/// `unknown`, a listed rule's why its `known`. For a caller in Rust, the
/// sign-off table; the binding gives the marks to the Python instead.
///
/// Refused where the Python raises, its class and words, with the marks
/// before it set and none after:
///
/// - a mark of a group's index past `isize::MAX`: a TypeError,
///   `NOT_AN_INDEX` (`index`); else past the report's groups: an
///   IndexError, `OUT_OF_RANGE`; then, of its group, a rule's index alike,
///   past `isize::MAX` a TypeError, past the group's rules an IndexError,
///   as the Python indexes the groups before the rules; that mark not set;
/// - a mark whose words are a str with a lone surrogate, which no report's
///   or listing's str is: the UnicodeEncodeError that the message raises of
///   it (`encoded`), that mark not set, an index's refusal
///   first, as the Python reaches the rule before it sets its str;
/// - after every mark, `mark_known`'s own refusal where it gives one, of a
///   group's member's name that `int` refuses a number of: the ValueError
///   that matching_reading.py raises of its words, every mark set.
pub fn apply_known(report: &mut Report, known: &Known) -> Result<(), Raised> {
    for mark in &known.marks {
        match mark {
            Mark::Unknown(words) => report.unknown.push(encoded(words)?),
            Mark::Known(group, rule, why) => {
                let at = index(*group, report.groups.len())?;
                let group = &mut report.groups[at];
                let at = index(*rule, group.rules.len())?;
                let rule = &mut group.rules[at];
                rule.known = encoded(why)?;
            }
        }
    }
    match &known.error {
        Some(words) => Err(Raised::new(VALUE_ERROR, words.clone())),
        None => Ok(()),
    }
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

/// The instance that holds a placed block's group: "X1" of "X1/X3:M1/M2"
/// (`_holder`).
fn holder(group: &Group) -> &str {
    let name = group.name.as_str();
    let path = name.split_once(':').map_or(name, |(path, _)| path);
    path.split_once('/').map_or(path, |(first, _)| first)
}

fn limit(rule: &Rule) -> String {
    if rule.unit.is_empty() {
        three_digits(rule.limit)
    } else {
        format!("{} {}", three_digits(rule.limit), rule.unit)
    }
}

/// The width that the summary wraps its lines to, and their indents.
const WIDTH: usize = 79;
const INITIAL_INDENT: &str = "  ";
const SUBSEQUENT_INDENT: &str = "    ";

/// `text` wrapped as Python's `textwrap.fill(text, width=79,
/// initial_indent="  ", subsequent_indent="    ", break_on_hyphens=False)`
/// wraps it: tabs expanded to columns of 8 and each of "\t\n\x0b\x0c\r "
/// made a space; split into runs of spaces and runs of the rest; and those
/// put on lines of at most 79 characters with their indent, a run longer
/// than a line broken, a run of Python's spaces (`str.strip`) dropped at a
/// line's end and at the start of every line but the first. Lengths are
/// in characters, as Python's are in code points.
pub fn fill(text: &str) -> String {
    let mut munged: Vec<char> = Vec::with_capacity(text.len());
    let mut column = 0;
    for c in text.chars() {
        match c {
            '\t' => {
                let spaces = 8 - column % 8;
                munged.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            }
            '\n' | '\r' => {
                munged.push(' ');
                column = 0;
            }
            '\x0b' | '\x0c' => {
                munged.push(' ');
                column += 1;
            }
            c => {
                munged.push(c);
                column += 1;
            }
        }
    }
    let mut chunks: Vec<Vec<char>> = Vec::new();
    for c in munged {
        match chunks.last_mut() {
            Some(chunk) if (chunk[0] == ' ') == (c == ' ') => chunk.push(c),
            _ => chunks.push(vec![c]),
        }
    }
    let blank = |chunk: &[char]| chunk.iter().all(|&c| is_space(c));
    chunks.reverse();
    let mut lines: Vec<String> = Vec::new();
    while !chunks.is_empty() {
        let mut line: Vec<Vec<char>> = Vec::new();
        let mut length = 0;
        let indent = if lines.is_empty() {
            INITIAL_INDENT
        } else {
            SUBSEQUENT_INDENT
        };
        let width = WIDTH - indent.len();
        if !lines.is_empty() && chunks.last().is_some_and(|c| blank(c)) {
            chunks.pop();
        }
        while let Some(chunk) = chunks.last() {
            if length + chunk.len() > width {
                break;
            }
            length += chunk.len();
            line.push(chunks.pop().expect("a chunk"));
        }
        if let Some(mut chunk) = chunks.pop_if(|c| c.len() > width) {
            // A run too long for any line, broken where this one ends.
            let rest = chunk.split_off(width - length);
            line.push(chunk);
            chunks.push(rest);
        }
        if line.last().is_some_and(|c| blank(c)) {
            line.pop();
        }
        if !line.is_empty() {
            let mut text = indent.to_string();
            text.extend(line.iter().flatten());
            lines.push(text);
        }
    }
    lines.join("\n")
}

/// `text` with the space between a decimal digit and "um" or "%" no-break,
/// "\xa0", as `re.sub(r"(\d) (um|%)", "\\1\xa0\\2", text)` makes it, so
/// that a number keeps its unit on its line.
fn keep_units(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        let digit = c.is_ascii_digit() || Unicode.decimal(c).is_some();
        if digit && chars.get(at + 1) == Some(&' ') {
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
/// names nothing measured; none if it passes.
pub fn problems(report: &Report) -> Vec<String> {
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
            if !r.passed && !r.inner && r.known.is_empty() {
                found.push(format!(
                    "{listed} falls short, which known_violations doesn't list for {CHECK} on {}",
                    report.pdk
                ));
            } else if !r.known.is_empty() && r.passed {
                found.push(format!(
                    "known_violations lists {listed} for {CHECK}, which {} meets: remove it \
                     from the list",
                    g.name
                ));
            } else if !r.known.is_empty() && r.inner {
                found.push(format!(
                    "known_violations lists {listed} for {CHECK}, which falls short as much in \
                     {}'s cell by itself, which its block's own test checks: list it there, not \
                     in this block's known_violations",
                    holder(g)
                ));
            }
        }
    }
    found.extend(
        report
            .unknown
            .iter()
            .map(|entry| format!("known_violations lists {entry}")),
    );
    found
}

#[cfg(test)]
#[path = "matching_reading_tests.rs"]
mod tests;
