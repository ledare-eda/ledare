// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the sign-off judge (signoff/judge/signoff.rs) shares of the sign-off
//! test, as answers_reading.py's `check_signoff` judged its report: the
//! report of the sign-off checks' action read and written, its part of each
//! hazard that the PDK's list names (`slice_report`), the sign-off tool's
//! configuration (`--config`, a `ledare.SignoffToolConfig`), whose hazards'
//! sources it prints, and the judgement of a hazard's part by what the
//! target lists for it and takes of Ledare's estimates, by the list's entry
//! of the hazard (`judge_report`). The answers program has no command of it
//! (decisions/signoff.md, "The answers program judges no whole sign-off
//! report, ...").

use std::io::Write;
use std::path::Path;

use answers_reading::{
    InheritanceInputs, Known, Problem, ProblemKind, Section, apply_inheritance, describe_finding,
    estimated, guideline_decline_entry, signoff_summary, source_line, typed_apply_taken,
    typed_signoff_problems_with_inheritance,
};
use list_rust_proto::ledare::CheckEntry;
use listing::{Dict, Taken};
use report_rust_proto::ledare::SignoffReport;
use signoff_tool_rust_proto::ledare::SignoffToolConfig;
use tests_program::files::{Raised, bytes_of, print, read_report, runfile, write_report};

use crate::drc::{DESCRIPTORS, answers_raised};

const REDUNDANT_CUTS: &str = "redundant_cuts";
const MATCHED_CUTS: &str = "matched_cuts";

/// Reads a `SignoffReport` from runfiles using the answers program's descriptors.
pub fn read_signoff_report(rlocation: &str) -> Result<SignoffReport, Raised> {
    read_report(
        DESCRIPTORS,
        rlocation,
        "SignoffReport",
        |r: &SignoffReport| r.cell.as_str(),
    )
}

/// Writes `report` as textproto to `path` using the answers program's descriptors.
pub fn write_signoff_report(
    report: &SignoffReport,
    path: &Path,
    out: &mut dyn Write,
) -> Result<(), Raised> {
    write_report(DESCRIPTORS, report, "SignoffReport", path, out)
}

/// The sign-off tool's configuration at `rlocation`, of its known fields
/// alone.
pub fn read_signoff_config(rlocation: &str) -> Result<SignoffToolConfig, Raised> {
    let bytes = bytes_of(&runfile(rlocation)?)?;
    let known = report_files::known_fields(DESCRIPTORS, "ledare.SignoffToolConfig", &bytes)
        .map_err(|_| undecoded())?;
    build_decode::decode(&known).map_err(|_| undecoded())
}

/// The DecodeError of bytes that aren't a `ledare.SignoffToolConfig`.
fn undecoded() -> Raised {
    Raised::new(
        "google.protobuf.message.DecodeError",
        "Error parsing message with type 'ledare.SignoffToolConfig'",
    )
}

/// Slices a shared `SignoffReport` down to the records belonging to `hazard`.
pub fn slice_report(report: &SignoffReport, hazard: &str) -> SignoffReport {
    SignoffReport {
        cell: report.cell.clone(),
        pdk: report.pdk.clone(),
        findings: report
            .findings
            .iter()
            .filter(|f| f.hazard == hazard)
            .cloned()
            .collect(),
        unchecked: report
            .unchecked
            .iter()
            .filter(|u| u.hazard == hazard)
            .cloned()
            .collect(),
        errors: report
            .errors
            .iter()
            .filter(|e| e.hazard == hazard)
            .cloned()
            .collect(),
        checked: report
            .checked
            .iter()
            .filter(|c| c.as_str() == hazard)
            .cloned()
            .collect(),
        stated: if hazard == REDUNDANT_CUTS {
            report.stated.clone()
        } else {
            Vec::new()
        },
        estimated: report
            .estimated
            .iter()
            .filter(|e| e.hazard == hazard)
            .cloned()
            .collect(),
        stated_matched_cuts: if hazard == MATCHED_CUTS {
            report.stated_matched_cuts.clone()
        } else {
            Vec::new()
        },
        removed_fill: report.removed_fill.clone(),
        tested_children: report.tested_children.clone(),
        ..Default::default()
    }
}

/// Applies `taken` to `report`, prints the summary and estimated lines to `out`,
/// and returns all sign-off problems (without printing the failure banner).
///
/// When `config` is `Some`, the sign-off tool's configuration, prints
/// `answers_reading::signoff_summary`. When `None` (a hazard judged without
/// it), prints that hazard's lines using `fallback_source`
/// `(key, source, is_guideline)`.
///
/// The problems name the part of the exceptions file that lists an item by
/// the basis that the PDK's list gives it in `entry`, the judge's entry of
/// the one check that `report` holds (`Section::listed`), as the exceptions'
/// validation reads it, and end with the entry that declines what that
/// check's guidelines don't list, to paste (`guideline_decline_entry`). Each
/// problem has its kind, given where it is built (`Problem`), and its words
/// as the failure prints them.
pub fn judge_report(
    report: &mut SignoffReport,
    taken: &Taken,
    known: &Known,
    config: Option<&SignoffToolConfig>,
    fallback_source: Option<(&str, &str, bool)>,
    entry: &CheckEntry,
    out: &mut dyn Write,
) -> Result<Vec<Problem>, Raised> {
    judge_report_with_inheritance(
        report,
        taken,
        known,
        config,
        fallback_source,
        entry,
        &InheritanceInputs::default(),
        out,
    )
}

/// Like [`judge_report`], applying the shared inheritance comparison against
/// `inheritance` after `typed_apply_taken` and printing which direct children's
/// verdicts are taken as given whenever inheritance excuses findings.
#[allow(clippy::too_many_arguments)]
pub fn judge_report_with_inheritance(
    report: &mut SignoffReport,
    taken: &Taken,
    known: &Known,
    config: Option<&SignoffToolConfig>,
    fallback_source: Option<(&str, &str, bool)>,
    entry: &CheckEntry,
    inheritance: &InheritanceInputs<'_>,
    out: &mut dyn Write,
) -> Result<Vec<Problem>, Raised> {
    // Each estimate's unit, of its findings', the last's where several give
    // one, as a dict comprehension keeps it.
    let mut units: Dict<String> = Dict::new();
    for finding in &report.findings {
        if !finding.estimate.is_empty() {
            units.set(&finding.estimate, finding.unit.clone());
        }
    }
    let taking = typed_apply_taken(report, taken).map_err(answers_raised)?;
    let outcome = apply_inheritance(report, inheritance);
    *report = outcome.residual.clone();
    let declined: Vec<&str> = report
        .estimated
        .iter()
        .filter(|e| taken.declined.contains(&e.estimate))
        .map(|e| e.hazard.as_str())
        .collect();
    if let Some(config) = config {
        print(out, &signoff_summary(report, known, config, &declined))?;
    } else {
        for error in &report.errors {
            print(
                out,
                &format!(
                    "  {}: couldn't measure the cell: {}",
                    error.hazard, error.reason
                ),
            )?;
        }
        for f in &report.findings {
            let mut line = format!("  {}: {}", f.hazard, describe_finding(f));
            if let Some((why, at_most)) = known.get(&f.hazard).and_then(|items| items.get(&f.item))
            {
                let at_most = at_most.map_or(String::new(), |a| format!(", at most {a}"));
                line.push_str(&format!("; known{at_most}: {why}"));
            }
            print(out, &line)?;
            if !f.source.is_empty() {
                print(out, &source_line(&f.source, f.guideline))?;
            }
        }
        if let Some((key, source, guideline)) = fallback_source
            && report.findings.is_empty()
            && report.checked.iter().any(|c| c == key)
        {
            if declined.contains(&key) {
                print(out, &format!("  {key}: declined"))?;
            } else {
                print(out, &format!("  {key}: none falls short"))?;
            }
            if !source.is_empty() {
                print(out, &source_line(source, guideline))?;
            }
        }
    }
    for found in &report.estimated {
        let unit = units.get(&found.estimate).map_or("", String::as_str);
        print(out, &estimated(found, taken, unit))?;
    }
    for child in &outcome.inherited_children {
        let what = if child.count == 1 {
            "finding"
        } else {
            "findings"
        };
        print(
            out,
            &format!(
                "  {}: takes `{}` ({}) as its own sign-off judges it ({} {what} inherited)",
                entry.key,
                child.target,
                child.instances.join(", "),
                child.count
            ),
        )?;
    }
    let section = |_: &str, item: &str| Section::listed(entry, item);
    let mut problems = taking;
    problems.extend(
        typed_signoff_problems_with_inheritance(report, known, &section, &outcome)
            .map_err(answers_raised)?,
    );
    problems.extend(
        guideline_decline_entry(report, known, entry)
            .map(|paste| Problem::new(ProblemKind::Paste, paste)),
    );
    Ok(problems)
}
