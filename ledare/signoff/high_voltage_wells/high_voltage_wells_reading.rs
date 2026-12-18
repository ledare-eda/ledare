// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The high-voltage wells' test's verdict on its check's report, from the
//! report alone (high_voltage_wells_reading.py; proposals/done/layout_in_rust.md,
//! step 16i): its target's opt-out (`judge`, through `pool_reading`), what
//! kept the check from measuring, and each net above the rule's voltage with
//! a well that the marker doesn't cover against what the target lists
//! (`known_problems`); and the report for people (`summary`). A judge's
//! crate (decisions/signoff.md, "No action's program contains a test's
//! judging code"), which the tests' program and the sign-off table link;
//! its binding went with high_voltage_wells_reading.py, which gave it
//! (16i-15j).
//!
//! The verdict's marks of the report as the target sees it (`Marks`). Every
//! str that a caller gives is UTF-8, as pool_reading.rs takes it, and so
//! are the words that hold one.

use std::collections::{HashMap, HashSet};

use high_voltage_wells_report_rust_proto::ledare::{HighVoltageWellsReport as Report, WellFinding};
use list_rust_proto::ledare::CheckEntry;
use pool_reading::{
    CheckSection, Declared, Known, OptOut, Section, decline_item, first_upper,
    guideline_decline_snippet, reads, sorted,
};
use python_format::{format_g, format_general};

/// The check's key in `known_violations` and `unchecked`.
pub const CHECK: &str = "high_voltage_wells";

/// What the check reads at the declared states and activities.
pub const READS: &str = "its wells' nets";

/// What the check holds, as its failures name it.
pub const SUBJECT: &str = "n-well";

/// How the verdict marked the report: why it is unchecked, where the
/// target's opt-out says so, and each listed net's entry, by the index of
/// its finding.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub unchecked: Option<String>,
    pub known: Vec<(usize, String)>,
}

/// A report's declarations, as pool_reading reads them.
pub fn declared(report: &Report) -> Declared {
    Declared {
        cell: report.cell.clone(),
        declared: report.declared.clone(),
        no_operating_point: report.no_operating_point.clone(),
        no_activity: report.no_activity.clone(),
        pdk: report.pdk.clone(),
        unchecked: report.unchecked.clone(),
    }
}

fn plural(n: impl PartialEq<i64> + Copy) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// A net's wells against the rule, for people (`describe`).
pub fn describe(finding: &WellFinding) -> String {
    let mut text = format!(
        "{}, {} well{} ({} marked), {} V",
        finding.item,
        finding.wells,
        plural(i64::from(finding.wells)),
        finding.marked,
        format_general(finding.volts, 4)
    );
    let relation = if finding.high { "above" } else { "within" };
    text += &format!(", {relation} {} V", format_g(finding.above_v));
    if !finding.state.is_empty() {
        text += &format!("; {} at {}", finding.state, finding.condition);
    }
    if let Some(time_s) = finding.time_s {
        text += &format!(", {} ns into its period", format_general(time_s * 1e9, 4));
    }
    if finding.falls_short {
        text += &format!(
            "; unmarked at ({}, {}) um",
            format_g(finding.x_um),
            format_g(finding.y_um)
        );
    }
    text
}

/// The index of each item's finding, the last of two of one item, as a
/// dict of them kept it.
fn by_item(report: &Report) -> HashMap<&str, usize> {
    report
        .wells
        .iter()
        .enumerate()
        .map(|(k, f)| (f.item.as_str(), k))
        .collect()
}

/// What fails `report` by what `known` lists (`known_problems`), and each
/// listed net's entry, by its finding, which the verdict marks.
pub fn known_problems(report: &Report, known: &Known) -> (Vec<String>, Vec<(usize, String)>) {
    known_problems_with_notes(report, known, &pool_reading::InheritanceNotes::default())
}

/// Like [`known_problems`], given `notes` from `pool_inheritance`.
pub fn known_problems_with_notes(
    report: &Report,
    known: &Known,
    notes: &pool_reading::InheritanceNotes,
) -> (Vec<String>, Vec<(usize, String)>) {
    known_problems_with_section(report, known, notes, &|_| Section::KnownViolations)
}

/// Like [`known_problems_with_notes`], naming each item's exceptions section
/// via `section` (`Section::listed` against the PDK's `CheckEntry`).
pub fn known_problems_with_section(
    report: &Report,
    known: &Known,
    notes: &pool_reading::InheritanceNotes,
    section: &CheckSection<'_>,
) -> (Vec<String>, Vec<(usize, String)>) {
    let mut problems = Vec::new();
    let mut marks = Vec::new();
    let at = by_item(report);
    for (listed, entry) in sorted(known) {
        let list_name = section(listed).name();
        let Some(&k) = at.get(listed.as_str()) else {
            problems.push(format!(
                "{list_name} lists {listed}, which no well that the check measures is on in \
                 {} on {}",
                report.cell, report.pdk
            ));
            continue;
        };
        marks.push((k, entry.why.clone()));
        let finding = &report.wells[k];
        if !finding.falls_short {
            if let Some(children) = notes.inherited_items.get(listed) {
                problems.push(format!(
                    "{list_name} lists {listed}, {}",
                    pool_reading::stale_inherited_clause(children)
                ));
            } else {
                problems.push(format!(
                    "{list_name} lists {listed}, which no longer falls short: {}; remove it from \
                     the list",
                    describe(finding)
                ));
            }
        }
    }
    let names: HashSet<&str> = known.iter().map(|(name, _)| name.as_str()).collect();
    let marker = report.rule.as_option().map_or("", |r| r.marker.as_str());
    for finding in &report.wells {
        if finding.falls_short && !names.contains(finding.item.as_str()) {
            let list_name = section(&finding.item).name();
            let worse = notes
                .worse_than_child
                .get(&finding.item)
                .map(String::as_str)
                .unwrap_or_default();
            problems.push(format!(
                "{}'s wells are above {} V without {marker} over them, which {list_name} \
                 doesn't list on {}: {}{worse}",
                finding.item,
                format_g(finding.above_v),
                report.pdk,
                describe(finding)
            ));
        }
    }
    (problems, marks)
}

/// Pasteable `guideline_decline` entry for every unlisted failing net of
/// `report` that `entry` assigns a guideline basis.
pub fn guideline_decline_entry(
    report: &Report,
    known: &Known,
    entry: &CheckEntry,
) -> Option<String> {
    if !report.error.is_empty() {
        return None;
    }
    let listed: HashSet<&str> = known.iter().map(|(name, _)| name.as_str()).collect();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut items: Vec<String> = Vec::new();
    for finding in &report.wells {
        if finding.falls_short
            && !listed.contains(finding.item.as_str())
            && Section::listed(entry, &finding.item) == Section::GuidelineDeclines
            && seen.insert(finding.item.as_str())
        {
            let at_most = entry.shortfall_uses_figure.then_some(None);
            items.push(decline_item(&finding.item, at_most));
        }
    }
    guideline_decline_snippet(&entry.key, &report.pdk, &items)
}

/// Opt-out and report-error preflight for [`judge`]: returns `(Some(verdict),
/// unchecked)` when opt-out, absent wells, or `report.error` decides the check
/// without judging individual findings.
pub fn preflight(
    report: &Report,
    target: &str,
    no_check: &str,
    known: &Known,
) -> (Option<Vec<String>>, Option<String>) {
    preflight_with_section(report, target, no_check, known, &|_| {
        Section::KnownViolations
    })
}

/// Like [`preflight`], naming each listed item's exceptions section via
/// `section`.
pub fn preflight_with_section(
    report: &Report,
    target: &str,
    no_check: &str,
    known: &Known,
    section: &CheckSection<'_>,
) -> (Option<Vec<String>>, Option<String>) {
    let listed: Vec<&str> = sorted(known)
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let given = OptOut {
        target,
        no_check,
        absent: if report.well_count != 0 { "" } else { SUBJECT },
        unanswered: report.unanswered,
    };
    let (verdict, unchecked) = pool_reading::opt_out_verdict_with_section(
        &declared(report),
        CHECK,
        READS,
        given,
        &listed,
        section,
    );
    if let Some(verdict) = verdict {
        return (Some(verdict), unchecked);
    }
    if !report.error.is_empty() {
        return (Some(vec![report.error.clone()]), unchecked);
    }
    (None, unchecked)
}

/// What fails `report`, which `target`'s action wrote (`judge`), each
/// problem's words, and how it marked the report.
pub fn judge(report: &Report, target: &str, no_check: &str, known: &Known) -> (Vec<String>, Marks) {
    let (verdict, unchecked) = preflight(report, target, no_check, known);
    let mut marks = Marks {
        unchecked,
        ..Marks::default()
    };
    if let Some(verdict) = verdict {
        return (verdict, marks);
    }
    let (problems, known_marks) = known_problems(report, known);
    marks.known = known_marks;
    (problems, marks)
}

/// What the Python raised where `apply_marks` refuses a mark, its class
/// and words: of a net that the report doesn't have, the IndexError of
/// `report.wells[at]`, or its TypeError past the largest index.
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

/// The net at `at` of `found`, as `report.wells[at]` gives it, or what
/// Python's message raises there.
fn finding_at(found: &mut [WellFinding], at: usize) -> Result<&mut WellFinding, Raised> {
    if isize::try_from(at).is_err() {
        return Err(Raised::Type("list indices must be integers"));
    }
    found
        .get_mut(at)
        .ok_or(Raised::Index("list index out of range"))
}

/// Makes `judge`'s marks, `marks`, on `report`, one at a time, in their
/// order, as high_voltage_wells_reading.py's `judge` sets them on its
/// message: why it is unchecked, then each listed net's entry; so that a
/// Rust caller of `judge`, as the sign-off table
/// (proposals/done/signoff_table_in_rust.md, MR 12), holds the report that the
/// Python's verdict leaves. Refused where the Python's assignment raises,
/// with its class and words (`Raised`): a net that `report` doesn't have,
/// which no mark of `judge`'s of that report is. The marks before the
/// refused one stay made, as the Python's left them; nothing of the
/// refused one is.
pub fn apply_marks(report: &mut Report, marks: &Marks) -> Result<(), Raised> {
    if let Some(why) = &marks.unchecked {
        report.unchecked = why.clone();
    }
    for (at, why) in &marks.known {
        let finding = finding_at(&mut report.wells, *at)?;
        finding.known = why.clone();
    }
    Ok(())
}

/// What `report` says, for people (`summary`): a QuantityError's words where
/// the rule's voltage doesn't convert to volts.
pub fn summary(report: &Report) -> Result<String, String> {
    let head = format!("High-voltage wells of {} on {}", report.cell, report.pdk);
    if !report.unchecked.is_empty() {
        return Ok(format!("{head}: unchecked: {}", report.unchecked));
    }
    if !report.error.is_empty() {
        return Ok(format!("{head}: not measured: {}", report.error));
    }
    let default = Default::default();
    let rule = report.rule.as_option().unwrap_or(&default);
    let above = quantity::value_in(rule.above.as_option().unwrap_or(&Default::default()), "V")
        .map_err(|e| e.to_string())?;
    let mut lines = vec![format!(
        "{head}, held to {}: every {} on a net above {} V covered by {}",
        report.source,
        rule.well,
        format_g(above),
        rule.marker
    )];
    if report.wells.is_empty() {
        lines.push(format!("  No {}", rule.well));
    } else {
        lines.push(format!(
            "  {}, at {}, each net's highest:",
            first_upper(&reads(&report.states, &report.activities)),
            report.conditions
        ));
        lines.extend(report.wells.iter().map(|f| format!("    {}", describe(f))));
        let short: Vec<&WellFinding> = report.wells.iter().filter(|f| f.falls_short).collect();
        lines.push(format!(
            "  {} net{} short",
            short.len(),
            plural(short.len() as i64)
        ));
        for finding in short {
            let accepted = if finding.known.is_empty() {
                String::new()
            } else {
                format!("; known: {}", finding.known)
            };
            lines.push(format!("    {}{accepted}", describe(finding)));
        }
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
#[path = "high_voltage_wells_reading_tests.rs"]
mod tests;
