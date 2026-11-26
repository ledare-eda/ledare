//! The high-voltage wells' test's verdict on its check's report, from the
//! report alone (high_voltage_wells_reading.py; proposals/layout_in_rust.md,
//! step 16i): its target's opt-out (`judge`, through `pool_reading`), what
//! kept the check from measuring, and each net above the rule's voltage with
//! a well that the marker doesn't cover against what the target lists
//! (`known_problems`); and the report for people (`summary`). A judge's
//! crate (decisions/verification.md, "No action's program contains a test's
//! judging code"), whose binding, `ledare.signoff.high_voltage_wells.
//! _high_voltage_wells_reading`, high_voltage_wells_reading.py gives until
//! the tests' program is Rust (16i-15).
//!
//! The verdict's marks of the report as the target sees it (`Marks`), which
//! the binding gives back for the Python to set on its own message, as the
//! Python's verdict marked it. Every str that the Python gives is its code
//! points, as pool_reading.rs takes it, and so are the words that hold one.

use std::collections::{HashMap, HashSet};

use high_voltage_wells_report_rust_proto::ledare::{HighVoltageWellsReport as Report, WellFinding};
use listing::Bytes;
use pool_reading::{Declared, Known, OptOut, first_upper, reads, sorted};
use python_format::{format_g, format_general};

/// The check's key in `known_violations` and `unchecked`.
pub const CHECK: &str = "high_voltage_wells";

/// What the check reads at the declared states and activities.
pub const READS: &str = "its wells' nets";

/// What the check holds, as its failures name it.
pub const SUBJECT: &str = "n-well";

/// How the verdict marked the report: why it is unchecked, where the
/// target's opt-out says so, and each listed net's entry, by the index of
/// its finding, each the code points of a str.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub unchecked: Option<Bytes>,
    pub known: Vec<(usize, Bytes)>,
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

fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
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
fn by_item(report: &Report) -> HashMap<&[u8], usize> {
    report
        .wells
        .iter()
        .enumerate()
        .map(|(k, f)| (f.item.as_bytes(), k))
        .collect()
}

/// What fails `report` by what `known` lists (`known_problems`), and each
/// listed net's entry, by its finding, which the verdict marks.
pub fn known_problems(report: &Report, known: &Known) -> (Vec<Bytes>, Vec<(usize, Bytes)>) {
    let mut problems = Vec::new();
    let mut marks = Vec::new();
    let at = by_item(report);
    for (listed, entry) in sorted(known) {
        let Some(&k) = at.get(listed.as_slice()) else {
            problems.push(cat(&[
                b"known_violations lists ",
                listed,
                format!(
                    ", which no well that the check measures is on in {} on {}",
                    report.cell, report.pdk
                )
                .as_bytes(),
            ]));
            continue;
        };
        marks.push((k, entry.why.clone()));
        let finding = &report.wells[k];
        if !finding.falls_short {
            problems.push(cat(&[
                b"known_violations lists ",
                listed,
                format!(
                    ", which no longer falls short: {}; remove it from the list",
                    describe(finding)
                )
                .as_bytes(),
            ]));
        }
    }
    let names: HashSet<&[u8]> = known.iter().map(|(name, _)| name.as_slice()).collect();
    let marker = report.rule.as_option().map_or("", |r| r.marker.as_str());
    for finding in &report.wells {
        if finding.falls_short && !names.contains(finding.item.as_bytes()) {
            problems.push(
                format!(
                    "{}'s wells are above {} V without {marker} over them, which \
                     known_violations doesn't list on {}: {}",
                    finding.item,
                    format_g(finding.above_v),
                    report.pdk,
                    describe(finding)
                )
                .into_bytes(),
            );
        }
    }
    (problems, marks)
}

/// What fails `report`, which `target`'s action wrote (`judge`), each
/// problem's words, which name the target as its argument's bytes; and how
/// it marked the report.
pub fn judge(
    report: &Report,
    target: &[u8],
    no_check: &[u8],
    known: &Known,
) -> (Vec<Bytes>, Marks) {
    let listed: Vec<&[u8]> = sorted(known)
        .iter()
        .map(|(name, _)| name.as_slice())
        .collect();
    let given = OptOut {
        target,
        no_check,
        absent: if report.well_count != 0 { "" } else { SUBJECT },
        unanswered: report.unanswered,
    };
    let (verdict, unchecked) = pool_reading::opt_out_verdict(
        &declared(report),
        CHECK.as_bytes(),
        READS.as_bytes(),
        given,
        &listed,
    );
    let mut marks = Marks {
        unchecked,
        ..Marks::default()
    };
    if let Some(verdict) = verdict {
        return (verdict, marks);
    }
    if !report.error.is_empty() {
        return (vec![report.error.clone().into_bytes()], marks);
    }
    let (problems, known_marks) = known_problems(report, known);
    marks.known = known_marks;
    (problems, marks)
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
