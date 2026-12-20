// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared judging helpers for pool checks and exceptions-section formatting
//! (pool_reading.py; proposals/done/layout_in_rust.md, step 16i): what the
//! target lists for a check (`read`), the verdict on a target's opt-out, the
//! electromigration check's, which each of the others follows (`OPT_OUT`,
//! `opt_out_problem`, `opt_out_verdict`), and the shared exceptions-section
//! (`Section`), ratio-bound (`ratio_bound`), textproto string quoting
//! (`textproto_string`), and `guideline_decline` paste helpers used by
//! sign-off, pool, and matching checks. A judge's crate
//! (decisions/signoff.md, "No action's program contains a test's judging
//! code"), which the tests' program and the sign-off table link; its binding
//! went with pool_reading.py, which gave it (16i-15j).
//!
//! Every str that a caller gives, the target among them, is UTF-8, as
//! listing.rs takes an argument, and so are the words that hold one.

use std::collections::BTreeMap;

use list_rust_proto::ledare::{CheckBasis, CheckEntry};
use listing::{Dict, Entry, Failure, Reader};

/// The part of a target's exceptions file that lists an item of a check on a
/// process: `guideline_declines` where the PDK's list gives the item a
/// guideline's basis there, else `known_violations`, as the exceptions'
/// validation holds the entries (decisions/signoff.md, "A sign-off, pool, or
/// matching check's failure names the part of the exceptions file that the
/// PDK's list gives its item").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    KnownViolations,
    GuidelineDeclines,
}

impl Section {
    /// The part that lists a check or item whose basis is a guideline's where
    /// `guideline`, else a rule's.
    pub fn of(guideline: bool) -> Section {
        if guideline {
            Section::GuidelineDeclines
        } else {
            Section::KnownViolations
        }
    }

    /// The part that lists `item` of the PDK's list's `entry`: the item's
    /// own basis where the list gives one (`item_basis`), else the check's,
    /// as the exceptions' validation reads them (`is_guideline_item`).
    pub fn listed(entry: &CheckEntry, item: &str) -> Section {
        let basis = entry.item_basis.get(item).copied().unwrap_or(entry.basis);
        Section::of(basis.as_known() == Some(CheckBasis::CHECK_BASIS_GUIDELINE))
    }

    /// Its name, as the file's readers call it.
    pub fn name(self) -> &'static str {
        match self {
            Section::KnownViolations => "known_violations",
            Section::GuidelineDeclines => "guideline_declines",
        }
    }

    /// The name of one of its entries, as the file writes it.
    pub fn statement(self) -> &'static str {
        match self {
            Section::KnownViolations => "known_violation",
            Section::GuidelineDeclines => "guideline_decline",
        }
    }
}

/// The part of the exceptions file that lists one check's item, by item name.
pub type CheckSection<'a> = dyn Fn(&str) -> Section + 'a;

/// What an entry to paste writes for a bound that a check's test can't give,
/// for the block's author to fill in, as `<target>` and `<why>`.
pub const AT_MOST_PLACEHOLDER: &str = "<at_most>";

/// Show the digits that distinguish two measurements. At 17 significant
/// digits every finite double round-trips. Compare at the same precision
/// so rounding cannot reverse the order.
pub fn comparison(a: f64, b: f64, digits: usize) -> (String, String) {
    let mut precision = digits;
    loop {
        let left = python_format::format_general(a, precision);
        let right = python_format::format_general(b, precision);
        if left != right || a == b || precision >= 17 {
            return (left, right);
        }
        precision += 1;
    }
}

/// Keep the author's bound exact even when the ratio is far above it.
pub fn ratio_and_pin(ratio: f64, pin: f64, digits: usize) -> (String, String) {
    let (value, bound) = comparison(ratio, pin, digits);
    if bound.parse::<f64>() == Ok(pin) {
        (value, bound)
    } else {
        (value, ledare_literals::float(pin))
    }
}

/// The `at_most` of an entry that accepts a finding of a check that holds a
/// figure, of its `ratio`, as the exceptions file writes it: the ratio
/// rounded up to two decimals, so that the entry that a block pastes accepts
/// the finding. That is the hundredth at or below the ratio's exact value
/// where it parses to the ratio, as 1.10 of 1.1's double, a hair above
/// 1.1, does, else the hundredth above it, which parses to the ratio or
/// above, as rounding to the nearest double keeps the order. None of a
/// ratio that isn't a finite number above 1, which the exceptions'
/// validation refuses as a bound (ledare/exceptions/validate.rs,
/// `check_at_most`).
pub fn ratio_bound(ratio: f64) -> Option<String> {
    if !ratio.is_finite() || ratio <= 1.0 {
        return None;
    }
    // A double above 1 has at most 52 binary places, which as many decimal
    // places write exactly; its digits cut after two are the hundredth at
    // or below it, a whole number's ".00".
    let exact = format!("{ratio:.52}");
    let (whole, places) = exact.split_once('.').expect("a fixed point's places");
    let mut digits: Vec<u8> = format!("{whole}{}", &places[..2]).into_bytes();
    let written = |digits: &[u8]| {
        let (whole, places) = digits.split_at(digits.len() - 2);
        format!(
            "{}.{}",
            String::from_utf8_lossy(whole),
            String::from_utf8_lossy(places)
        )
    };
    let below = written(&digits);
    if below.parse::<f64>().is_ok_and(|bound| bound >= ratio) {
        return Some(below);
    }
    // A hundredth more, carried through the digits.
    match digits.iter().rposition(|digit| *digit != b'9') {
        Some(at) => {
            digits[at] += 1;
            digits[at + 1..].fill(b'0');
        }
        None => {
            digits.fill(b'0');
            digits.insert(0, b'1');
        }
    }
    Some(written(&digits))
}

/// `text` as a textproto string, quoted: its `"` and `\` escaped, and each
/// control character by its escape, as the exceptions file reads it.
pub fn textproto_string(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            c if c.is_ascii_control() => quoted.push_str(&format!("\\{:03o}", u32::from(c))),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// One `item { ... }` clause of a pasteable `guideline_decline` entry: bare
/// when `at_most` is `None`, or with `at_most: <bound>` (or `<at_most>` where
/// `Some(None)`).
pub fn decline_item(name: &str, at_most: Option<Option<&str>>) -> String {
    let bound = at_most.map_or(String::new(), |bound| {
        format!(" at_most: {}", bound.unwrap_or(AT_MOST_PLACEHOLDER))
    });
    format!("item {{ name: {}{bound} }}", textproto_string(name))
}

/// One `item { ... }` clause for a ratio-bounded check: includes `at_most`
/// rounded up via [`ratio_bound`] (or `<at_most>`) when `uses_figure` is true,
/// else bare.
pub fn decline_ratio_item(name: &str, uses_figure: bool, ratio: f64) -> String {
    if uses_figure {
        let bound = ratio_bound(ratio);
        decline_item(name, Some(bound.as_deref()))
    } else {
        decline_item(name, None)
    }
}

/// The entry to paste of `check` on `pdk` that declines `items`, each as
/// the file writes one; None of none.
pub fn guideline_decline_snippet(check: &str, pdk: &str, items: &[String]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    Some(format!(
        "{check}: decline what guideline_declines doesn't list in the target's exceptions file: \
         guideline_decline {{ check: {} pdk: {} target: \"<target>\" why: \"<why>\" {} }}",
        textproto_string(check),
        textproto_string(pdk),
        items.join(" ")
    ))
}

/// Shared inheritance context passed by `pool_inheritance` into each pool
/// check's `known_problems_with_notes` / `known_issues_with_notes` so a stale
/// listing of a wholly-inherited item names the child target(s) whose own
/// sign-off finds it, and an unlisted or beyond-pin finding that worsened a
/// child's finding quotes the child's own figure beside the parent's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InheritanceNotes {
    /// Map `item -> sorted unique child targets` for items (and, for
    /// `voltages`, node-cause entries like `"mid: overshoot"`) whose shortfalls
    /// were inherited from verified direct children.
    pub inherited_items: BTreeMap<String, Vec<String>>,
    /// Map `item -> formatted suffix` (e.g.
    /// `" (worse than \`//b:child\`'s own sign-off, ...)"`)
    /// appended to unlisted or beyond-pin failure messages.
    pub worse_than_child: BTreeMap<String, String>,
}

/// Joins strings with commas and `" and "` before the final element (matching
/// `answers_reading::and_joined`).
fn and_joined(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [first, second] => format!("{first} and {second}"),
        [head @ .., last] => format!("{}, and {last}", head.join(", ")),
    }
}

/// Formats the stale-listing clause for an item whose shortfalls belong to
/// verified direct child target(s) `children` (matching
/// `answers_reading::typed_signoff_problems_with_inheritance`).
pub fn stale_inherited_clause(children: &[String]) -> String {
    match children {
        [child] => format!("which is `{child}`'s, as its own sign-off finds it; remove it"),
        many if !many.is_empty() => {
            let quoted: Vec<String> = many.iter().map(|c| format!("`{c}`")).collect();
            format!(
                "which is {}'s, as their own sign-offs find it; remove it",
                and_joined(&quoted)
            )
        }
        _ => "which no longer falls short: remove it from the list".to_string(),
    }
}

/// The check whose `unchecked` entry is the opt-out of every check that
/// reads its pool (`OPT_OUT`).
pub const OPT_OUT: &str = "electromigration";

/// What an opt-out's refusal asks of the target's exceptions file.
const REMOVE: &str = "remove it from its exceptions file, or, where the file's other targets \
                      keep it, narrow its entry's `target` to them";

/// `(entries, no_check)` for `check` from extracted `--listed` arguments
/// (`read`): its entries, and why the target's opt-out says that it has
/// nothing to read, "" where it doesn't.
pub fn read<E>(
    arguments: &[&str],
    check: &str,
    file: &mut Reader<'_, E>,
) -> Result<(Dict<Entry>, String), Failure<E>> {
    let (mut entries, unchecked) = listing::listed(arguments, &[check], file)?;
    let found = std::mem::take(entries.get_mut(check).expect("the check that it reads"));
    let why = unchecked.get(check).cloned().unwrap_or_default();
    Ok((found, why))
}

/// What a report of a check that reads the pool declares and refuses, of
/// which cell and process, and why the check has nothing to read
/// (`Declared`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Declared {
    pub cell: String,
    pub declared: Vec<String>,
    pub no_operating_point: String,
    pub no_activity: String,
    pub pdk: String,
    pub unchecked: String,
}

/// What a test knows beside the report of the target's opt-out: the
/// target's label, why its opt-out says the check has nothing to read, what
/// the block has none of, and whether the PDK answers the hazard unchecked.
#[derive(Clone, Copy, Debug)]
pub struct OptOut<'a> {
    pub target: &'a str,
    pub no_check: &'a str,
    pub absent: &'a str,
    pub unanswered: bool,
}

/// The name by which the target's exceptions file names it, "block" of
/// "//t:block", and "t" of "//t".
fn named(target: &str) -> &str {
    let separator = if target.contains(':') { ':' } else { '/' };
    match target.rfind(separator) {
        Some(at) => &target[at + 1..],
        None => target,
    }
}

/// The refusal of a target's opt-out, `no_check`, where its spec declares
/// `hooks`, at which `check` reads `reads`.
pub fn declared_problem<H: AsRef<str>>(
    target: &str,
    check: &str,
    reads: &str,
    no_check: &str,
    hooks: &[H],
) -> String {
    let own = check == OPT_OUT;
    let hooks: Vec<&str> = hooks.iter().map(AsRef::as_ref).collect();
    let follows = if own {
        String::new()
    } else {
        format!(", which the {check} check follows")
    };
    let reader = if own {
        "the check".to_string()
    } else {
        format!("the {check} check")
    };
    format!(
        "{target}'s unchecked names {OPT_OUT} ({}){follows}, but its spec declares {}, at which \
         {reader} reads {reads}: {REMOVE}",
        ledare_literals::quoted(no_check),
        hooks.join(", "),
    )
}

/// What a target needs where its spec declares nothing and it doesn't opt
/// out: of a spec that refuses DC states and activities, its two reasons,
/// `refused`; of no spec, none.
pub fn undeclared_problem(target: &str, check: &str, refused: Option<(&str, &str)>) -> String {
    let why = match refused {
        Some((no_operating_point, no_activity)) => format!(
            "has a spec that declares no DC state and no activity (no_operating_point={}, \
             no_activity={})",
            ledare_literals::quoted(no_operating_point),
            ledare_literals::quoted(no_activity),
        ),
        None => "has no spec".to_string(),
    };
    let follows = if check == OPT_OUT {
        String::new()
    } else {
        format!(", by the {OPT_OUT} check's opt-out, which the {check} check follows")
    };
    format!(
        "{target} {why}, so the {check} check has nothing to read: its target says so, with why, \
         in its exceptions file{follows}: unchecked {{ check: \"{OPT_OUT}\" target: \"{}\" why: \
         \"<why>\" }}",
        named(target),
    )
}

/// The refusal of an entry, `item`, of a block that has none of what the
/// check holds, `absent`.
pub fn absent_problem(item: &str, check: &str, cell: &str, absent: &str, pdk: &str) -> String {
    format!("the target lists {item} for {check}, but {cell} has no {absent} on {pdk}: remove it")
}

/// The refusal of an entry, `item`, of a check that measures nothing, for
/// the report's reason, `unchecked`, naming `section`.
pub fn unmeasured_problem_in(section: Section, item: &str, pdk: &str, unchecked: &str) -> String {
    format!(
        "{} lists {item}, which the check doesn't measure on {pdk}: {unchecked}",
        section.name()
    )
}

/// The refusal of an entry, `item`, of a check that measures nothing, for
/// the report's reason, `unchecked`.
pub fn unmeasured_problem(item: &str, pdk: &str, unchecked: &str) -> String {
    unmeasured_problem_in(Section::KnownViolations, item, pdk, unchecked)
}

/// What is wrong with why a target's `unchecked` says that `check` has
/// nothing to read (`opt_out_problem`), at which the check reads `reads`.
pub fn opt_out_problem(
    report: &Declared,
    check: &str,
    reads: &str,
    given: OptOut<'_>,
) -> Option<String> {
    if !given.absent.is_empty() {
        return None;
    }
    let declared = !report.declared.is_empty();
    if declared && !given.no_check.is_empty() {
        return Some(declared_problem(
            given.target,
            check,
            reads,
            given.no_check,
            &report.declared,
        ));
    }
    if !declared && given.no_check.is_empty() && !given.unanswered {
        let refused = (!report.no_operating_point.is_empty() || !report.no_activity.is_empty())
            .then_some((
                report.no_operating_point.as_str(),
                report.no_activity.as_str(),
            ));
        return Some(undeclared_problem(given.target, check, refused));
    }
    None
}

/// What fails `report` where its target's opt-out or the block's want of
/// what the check holds decides it, whatever was measured
/// (`opt_out_verdict`), each of `listed`, the target's entries for the
/// check, named; and what the report's `unchecked` becomes, the opt-out's
/// reason, where the target opts out, which the test marks it with. None
/// where the check's findings decide it.
pub fn opt_out_verdict(
    report: &Declared,
    check: &str,
    reads: &str,
    given: OptOut<'_>,
    listed: &[&str],
) -> (Option<Vec<String>>, Option<String>) {
    opt_out_verdict_with_section(report, check, reads, given, listed, &|_| {
        Section::KnownViolations
    })
}

/// Like [`opt_out_verdict`], naming each listed item's part of the exceptions
/// file (`section`) when the check measures nothing.
pub fn opt_out_verdict_with_section(
    report: &Declared,
    check: &str,
    reads: &str,
    given: OptOut<'_>,
    listed: &[&str],
    section: &CheckSection<'_>,
) -> (Option<Vec<String>>, Option<String>) {
    if !given.absent.is_empty() {
        let verdict = listed
            .iter()
            .map(|item| absent_problem(item, check, &report.cell, given.absent, &report.pdk))
            .collect();
        return (Some(verdict), None);
    }
    let unanswered = OptOut {
        absent: "",
        ..given
    };
    if let Some(problem) = opt_out_problem(report, check, reads, unanswered) {
        return (Some(vec![problem]), None);
    }
    let mut unchecked = None;
    let mut why = report.unchecked.as_str();
    if !given.no_check.is_empty() {
        unchecked = Some(given.no_check.to_string());
        why = given.no_check;
    }
    if !why.is_empty() {
        let verdict = listed
            .iter()
            .map(|item| unmeasured_problem_in(section(item), item, &report.pdk, why))
            .collect();
        return (Some(verdict), unchecked);
    }
    (None, unchecked)
}

/// A target's entry of `known_violations` for a check: its reason and its
/// pin.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub why: String,
    pub at_most: Option<f64>,
}

/// The target's entries of `known_violations` for a check, by item.
pub type Known = [(String, Listed)];

/// `known`'s items in the order of their names.
pub fn sorted(known: &Known) -> Vec<&(String, Listed)> {
    let mut items: Vec<&(String, Listed)> = known.iter().collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items
}

/// The characters that Python 3.12's Unicode, 15.0, has no upper case of,
/// and that Rust's, newer, has, by their ranges: Python's `str.upper`
/// leaves them as they are. pool_first_upper_test.py holds the crate's upper
/// case of every code point to the interpreter's, so that an upgrade of
/// either that moves one fails there.
const UNCASED_IN_PYTHON: [(u32, u32); 10] = [
    (0x019B, 0x019B),
    (0x0264, 0x0264),
    (0x1C8A, 0x1C8A),
    (0xA7CD, 0xA7CD),
    (0xA7CF, 0xA7CF),
    (0xA7D3, 0xA7D3),
    (0xA7D5, 0xA7D5),
    (0xA7DB, 0xA7DB),
    (0x10D70, 0x10D85),
    (0x16EBB, 0x16ED3),
];

/// Normalizes a legacy firmness string stored in a report (`"Ledare's [rough]
/// estimate"`) to the PDK package's wording (`"the PDK package's [rough]
/// estimate"`), leaving any other text untouched.
pub fn estimate_firmness(raw: &str) -> &str {
    match raw {
        "Ledare's estimate" => "the PDK package's estimate",
        "Ledare's rough estimate" => "the PDK package's rough estimate",
        other => other,
    }
}

/// `text` with its first character upper-cased, as `text[:1].upper() +
/// text[1:]` gives it, by Python 3.12's Unicode.
pub fn first_upper(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first)
            if UNCASED_IN_PYTHON
                .iter()
                .any(|&(a, b)| (a..=b).contains(&u32::from(first))) =>
        {
            text.to_string()
        }
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What a report reads, at its DC states and over its activities' periods,
/// as the pool checks' summaries say it.
pub fn reads(states: &[String], activities: &[String]) -> String {
    [
        ("at the DC states", states),
        ("over the periods of the activities", activities),
    ]
    .iter()
    .filter(|(_, names)| !names.is_empty())
    .map(|(what, names)| format!("{what} {}", names.join(", ")))
    .collect::<Vec<_>>()
    .join(" and ")
}

#[cfg(test)]
#[path = "pool_reading_tests.rs"]
mod tests;
