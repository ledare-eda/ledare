// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The resistor current test's verdict on its check's report, and its
//! guideline's, the current that the PDK prefers, from the report alone
//! (resistor_currents_reading.py; proposals/done/layout_in_rust.md, step 16i): its
//! target's opt-out (`judge`, through `pool_reading`), what kept the check
//! from measuring, and each resistor over its figure against what the target
//! lists (`known_problems`); and the report for people (`summary`). A judge's
//! crate (decisions/signoff.md, "No action's program contains a test's
//! judging code"), which the tests' program and the sign-off table link;
//! its binding went with resistor_currents_reading.py, which gave it
//! (16i-15j).
//!
//! The verdict's marks of the report as the target sees it (`Marks`). Every
//! str that a caller gives is UTF-8, as pool_reading.rs takes it, and so
//! are the words that hold one.

use std::collections::{HashMap, HashSet};

use list_rust_proto::ledare::CheckEntry;
use pool_reading::{
    CheckSection, Declared, Known, OptOut, Section, decline_ratio_item, first_upper,
    guideline_decline_snippet, sorted,
};
use python_format::{format_g, format_general};
use resistor_currents_report_rust_proto::ledare::{
    ResistorCurrentFinding as Finding, ResistorCurrentsReport as Report,
};

/// The check's key, and its guideline's.
pub const CHECK: &str = "resistor_currents";
pub const PREFERRED: &str = "preferred_resistor_currents";

/// What the check reads at the declared states and activities.
pub const READS: &str = "its resistors' currents";

/// What the check holds, as its failures name it.
pub const SUBJECT: &str = "resistor";

/// Each check, for people (`NAMES`): None of another, whose KeyError the
/// binding raised.
pub fn name(check: &str) -> Option<&'static str> {
    if check == CHECK {
        Some("resistor current")
    } else if check == PREFERRED {
        Some("preferred resistor current")
    } else {
        None
    }
}

/// A check that isn't one of the two, whose KeyError the binding raised,
/// as `NAMES[check]` raised it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotACheck;

/// What a kind of figures is, for people (`KINDS`), by its number;
/// "figures" of another.
pub fn kind(kind: i32) -> &'static str {
    match kind {
        1 => "a limit for a resistor's life",
        2 => "model validity, not a limit for a resistor's life",
        3 => {
            "a preference that the source states without a reason, within the range where its \
             models are valid"
        }
        _ => "figures",
    }
}

/// How the verdict marked the report: why it is unchecked, where the
/// target's opt-out says so, and each listed resistor's entry and its
/// `at_most`, by the index of its finding.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub unchecked: Option<String>,
    pub known: KnownMarks,
}

/// Each listed resistor's entry and its `at_most`, by its finding.
pub type KnownMarks = Vec<(usize, String, f64)>;

fn per_um(ma_per_um: f64) -> String {
    format!("{} uA/um", format_general(ma_per_um * 1e3, 4))
}

/// A resistor's worst current per um against its figure, for people
/// (`describe`).
pub fn describe(finding: &Finding) -> String {
    let mut text = format!(
        "{}, {} ({} uA in {} um)",
        finding.item,
        per_um(finding.ma_per_um),
        format_general(finding.ma * 1e3, 4),
        format_general(finding.width_um, 4)
    );
    if !finding.unchecked.is_empty() {
        text += &format!(", unchecked: {}", finding.unchecked);
    } else {
        text += &format!(
            ", {} of {}",
            format_general(finding.ratio, 3),
            per_um(finding.limit_ma_per_um)
        );
    }
    if !finding.state.is_empty() {
        text += &format!("; {} at {}", finding.state, finding.condition);
    }
    text
}

/// What `entry.at_most or 0.0` gives: the pin, or 0.0 where there is none
/// or it is nought.
fn at_most_or_zero(at_most: Option<f64>) -> f64 {
    match at_most {
        Some(value) if value != 0.0 => value,
        _ => 0.0,
    }
}

/// What fails `report`, of `check`, by what `known` lists
/// (`known_problems`), and each listed resistor's entry, by its finding,
/// which the verdict marks; `NotACheck` of a check that isn't one of the
/// two, where a problem names it.
pub fn known_problems(
    report: &Report,
    known: &Known,
    check: &str,
) -> Result<(Vec<String>, KnownMarks), NotACheck> {
    known_problems_with_notes(
        report,
        known,
        check,
        &pool_reading::InheritanceNotes::default(),
    )
}

/// Like [`known_problems`], given `notes` from `pool_inheritance`.
pub fn known_problems_with_notes(
    report: &Report,
    known: &Known,
    check: &str,
    notes: &pool_reading::InheritanceNotes,
) -> Result<(Vec<String>, KnownMarks), NotACheck> {
    known_problems_with_section(report, known, check, notes, &|_| {
        Section::of(check == PREFERRED)
    })
}

/// Like [`known_problems_with_notes`], naming each item's exceptions section
/// via `section` (`Section::listed` against the PDK's `CheckEntry`).
pub fn known_problems_with_section(
    report: &Report,
    known: &Known,
    check: &str,
    notes: &pool_reading::InheritanceNotes,
    section: &CheckSection<'_>,
) -> Result<(Vec<String>, KnownMarks), NotACheck> {
    let mut problems = Vec::new();
    let mut marks = Vec::new();
    let at: HashMap<&str, usize> = report
        .resistors
        .iter()
        .enumerate()
        .map(|(k, f)| (f.item.as_str(), k))
        .collect();
    for (listed, entry) in sorted(known) {
        let list_name = section(listed).name();
        let Some(&k) = at.get(listed.as_str()) else {
            problems.push(format!(
                "{list_name} lists {listed}, which the {} check doesn't measure at a DC state \
                 in {} on {}",
                name(check).ok_or(NotACheck)?,
                report.cell,
                report.pdk
            ));
            continue;
        };
        marks.push((k, entry.why.clone(), at_most_or_zero(entry.at_most)));
        let finding = &report.resistors[k];
        if !finding.unchecked.is_empty() {
            problems.push(format!(
                "{list_name} lists {listed}, which no figure holds: {}",
                finding.unchecked
            ));
        } else if !finding.over {
            if let Some(children) = notes.inherited_items.get(listed) {
                problems.push(format!(
                    "{list_name} lists {listed}, {}",
                    pool_reading::stale_inherited_clause(children)
                ));
            } else {
                problems.push(format!(
                    "{list_name} lists {listed}, which is {} of its figure: remove it from the \
                     list",
                    format_general(finding.ratio, 3)
                ));
            }
        } else if entry.at_most.is_none_or(|most| finding.ratio > most) {
            let worse = notes
                .worse_than_child
                .get(listed)
                .map(String::as_str)
                .unwrap_or_default();
            let (measured_ratio, accepted_ratio) =
                pool_reading::ratio_and_pin(finding.ratio, at_most_or_zero(entry.at_most), 3);
            problems.push(format!(
                "{listed} is {measured_ratio} of its figure, more than the {accepted_ratio} that {list_name} accepts: \
                 {}{worse}",
                describe(finding)
            ));
        }
    }
    let names: HashSet<&str> = known.iter().map(|(name, _)| name.as_str()).collect();
    for finding in &report.resistors {
        if finding.over && !names.contains(finding.item.as_str()) {
            let list_name = section(&finding.item).name();
            let worse = notes
                .worse_than_child
                .get(&finding.item)
                .map(String::as_str)
                .unwrap_or_default();
            problems.push(format!(
                "{} is over its figure, which {list_name} doesn't list on {}: {}{worse}",
                finding.item,
                report.pdk,
                describe(finding)
            ));
        }
    }
    Ok((problems, marks))
}

/// Pasteable `guideline_decline` entry for every unlisted over-figure resistor
/// of `report` that `entry` assigns a guideline basis.
pub fn guideline_decline_entry(
    report: &Report,
    known: &Known,
    entry: &CheckEntry,
) -> Option<String> {
    if !report.error.is_empty() {
        return None;
    }
    let listed: HashSet<&str> = known.iter().map(|(name, _)| name.as_str()).collect();
    // Deduplicate by item, keeping the last finding at its first position (matching `at`).
    let mut order: Vec<&str> = Vec::new();
    let mut by_item: HashMap<&str, f64> = HashMap::new();
    for finding in &report.resistors {
        if finding.over
            && !listed.contains(finding.item.as_str())
            && Section::listed(entry, &finding.item) == Section::GuidelineDeclines
        {
            if !by_item.contains_key(finding.item.as_str()) {
                order.push(finding.item.as_str());
            }
            by_item.insert(finding.item.as_str(), finding.ratio);
        }
    }
    let items: Vec<String> = order
        .into_iter()
        .map(|item| decline_ratio_item(item, entry.shortfall_uses_figure, by_item[item]))
        .collect();
    guideline_decline_snippet(&entry.key, &report.pdk, &items)
}

/// Opt-out and report-error preflight for [`judge`]: returns `(Some(verdict),
/// unchecked)` when opt-out, absent resistors, or `report.error` decides the
/// check without judging individual findings.
pub fn preflight(
    report: &Report,
    target: &str,
    no_check: &str,
    known: &Known,
    check: &str,
) -> (Option<Vec<String>>, Option<String>) {
    preflight_with_section(report, target, no_check, known, check, &|_| {
        Section::of(check == PREFERRED)
    })
}

/// Like [`preflight`], naming each listed item's exceptions section via
/// `section`.
pub fn preflight_with_section(
    report: &Report,
    target: &str,
    no_check: &str,
    known: &Known,
    check: &str,
    section: &CheckSection<'_>,
) -> (Option<Vec<String>>, Option<String>) {
    let listed: Vec<&str> = sorted(known)
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let given = OptOut {
        target,
        no_check,
        absent: if report.resistor_count != 0 {
            ""
        } else {
            SUBJECT
        },
        unanswered: report.unanswered,
    };
    let declared = Declared {
        cell: report.cell.clone(),
        declared: report.declared.clone(),
        no_operating_point: report.no_operating_point.clone(),
        no_activity: report.no_activity.clone(),
        pdk: report.pdk.clone(),
        unchecked: report.unchecked.clone(),
    };
    let (verdict, unchecked) = pool_reading::opt_out_verdict_with_section(
        &declared, check, READS, given, &listed, section,
    );
    if let Some(verdict) = verdict {
        return (Some(verdict), unchecked);
    }
    if !report.error.is_empty() {
        return (Some(vec![report.error.clone()]), unchecked);
    }
    (None, unchecked)
}

/// What fails `report`, which `target`'s action of `check` wrote (`judge`),
/// each problem's words, and how it marked the report; `NotACheck` where
/// `check` isn't one of the two and a problem names it.
pub fn judge(
    report: &Report,
    target: &str,
    no_check: &str,
    known: &Known,
    check: &str,
) -> Result<(Vec<String>, Marks), NotACheck> {
    let (verdict, unchecked) = preflight(report, target, no_check, known, check);
    let mut marks = Marks {
        unchecked,
        ..Marks::default()
    };
    if let Some(verdict) = verdict {
        return Ok((verdict, marks));
    }
    let (problems, known_marks) = known_problems(report, known, check)?;
    marks.known = known_marks;
    Ok((problems, marks))
}

/// What the Python raised where `apply_marks` refuses a mark, its class
/// and words: of a resistor that the report doesn't have, the IndexError of
/// `report.resistors[at]`, or its TypeError past the largest index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Raised {
    Index(&'static str),
    Type(&'static str),
}

impl Raised {
    /// Its class and words, as the last line of Python's traceback gives
    /// them, `<class>: <words>`.
    pub fn python(&self) -> (&'static str, String) {
        match self {
            Raised::Index(words) => ("IndexError", (*words).to_string()),
            Raised::Type(words) => ("TypeError", (*words).to_string()),
        }
    }
}

/// The resistor at `at` of `found`, as `report.resistors[at]` gives it, or
/// what Python's message raises there.
fn finding_at(found: &mut [Finding], at: usize) -> Result<&mut Finding, Raised> {
    if isize::try_from(at).is_err() {
        return Err(Raised::Type("list indices must be integers"));
    }
    found
        .get_mut(at)
        .ok_or(Raised::Index("list index out of range"))
}

/// Makes `judge`'s marks, `marks`, on `report`, one at a time, in their
/// order, as resistor_currents_reading.py's `judge` sets them on its
/// message: why it is unchecked, then each listed resistor's entry and its
/// `at_most`; so that a Rust caller of `judge`, as the sign-off table
/// (proposals/done/signoff_table_in_rust.md, MR 12), holds the report that the
/// Python's verdict leaves. Refused where the Python's assignment raises,
/// with its class and words (`Raised`): a resistor that `report` doesn't
/// have, which no mark of `judge`'s of that report is. The marks before
/// the refused one stay made, as the Python's left them; nothing of the
/// refused one is.
pub fn apply_marks(report: &mut Report, marks: &Marks) -> Result<(), Raised> {
    if let Some(why) = &marks.unchecked {
        report.unchecked = why.clone();
    }
    for (at, why, at_most) in &marks.known {
        let finding = finding_at(&mut report.resistors, *at)?;
        finding.known = why.clone();
        finding.at_most = *at_most;
    }
    Ok(())
}

/// What `report`, of `check`, says, for people (`summary`); `NotACheck` of
/// a check that isn't one of the two.
pub fn summary(report: &Report, check: &str) -> Result<String, NotACheck> {
    let named = name(check).ok_or(NotACheck)?;
    let head = format!(
        "{}s of {} on {}",
        first_upper(named),
        report.cell,
        report.pdk
    );
    if !report.unchecked.is_empty() {
        return Ok(format!("{head}: unchecked: {}", report.unchecked));
    }
    if !report.error.is_empty() {
        return Ok(format!("{head}: not measured: {}", report.error));
    }
    let source = if report.guideline {
        format!("{}, a guideline", report.source)
    } else {
        report.source.clone()
    };
    let mut lines = vec![format!(
        "{head}, held to {source} ({})",
        kind(report.kind.to_i32())
    )];
    if report.resistors.is_empty() && report.transients.is_empty() {
        lines.push("  No resistors".to_string());
        return Ok(lines.join("\n"));
    }
    let states = if report.states.is_empty() {
        "none, as its spec declares none".to_string()
    } else {
        report.states.join(", ")
    };
    let mut line = format!("  At the DC states, {states}");
    if !report.states.is_empty() {
        line += &format!(", at {}", report.conditions);
    }
    if !report.resistors.is_empty() {
        line += ", each resistor's worst:";
    }
    lines.push(line);
    lines.extend(
        report
            .resistors
            .iter()
            .map(|f| format!("    {}", describe(f))),
    );
    let over: Vec<&Finding> = report.resistors.iter().filter(|f| f.over).collect();
    lines.push(format!(
        "  {} resistor{} over their figures",
        over.len(),
        if over.len() == 1 { "" } else { "s" }
    ));
    for finding in over {
        let accepted = if finding.known.is_empty() {
            String::new()
        } else {
            format!(
                "; known, at most {}: {}",
                format_g(finding.at_most),
                finding.known
            )
        };
        lines.push(format!("    {}{accepted}", describe(finding)));
    }
    if !report.activities.is_empty() {
        lines.push(format!(
            "  Over the activities {}, each resistor's peak:",
            report.activities.join(", ")
        ));
        lines.extend(report.transients.iter().map(|f| {
            format!(
                "    {}, {}; {} at {}",
                f.item,
                per_um(f.ma_per_um),
                f.state,
                f.condition
            )
        }));
        lines.push(format!("    unchecked: {}", report.transients_unchecked));
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
#[path = "resistor_currents_reading_tests.rs"]
mod tests;
