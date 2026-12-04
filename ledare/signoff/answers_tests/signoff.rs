// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off test, as answers_reading.py's `check_signoff` judged its
//! report: the report of the sign-off checks' action, by what the target
//! lists for each hazard of the catalogue that the action's checks answer,
//! and by what it takes of Ledare's estimates, with the sources of the
//! report's PDK's answers, its descriptor's and its sign-off file's, read as
//! the DRC test reads them (`drc::catalogue_of`).

use std::io::Write;
use std::path::Path;

use answers_reading::{
    Known, apply_taken, describe_finding, estimated, signoff_problems, signoff_summary, source_line,
};
use buffa_descriptor::reflect::DynamicMessage;
use listing::{Dict, Taken};
use report_rust_proto::ledare::SignoffReport;
use tests_program::command::Arguments;
use tests_program::files::{Raised, print, print_problems, read_report, taken, write_report};

use crate::drc::{DESCRIPTORS, answers_raised, catalogue_of, known_of};

#[cfg(test)]
#[path = "signoff_tests.rs"]
mod tests;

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
        ..Default::default()
    }
}

/// Applies `taken` to `report`, prints the summary and estimated lines to `out`,
/// and returns all sign-off problems (without printing the failure banner).
///
/// When `catalogue` is `Some`, prints `answers_reading::signoff_summary`
/// (identical to today's `answers_reading signoff`). When `None` (a single
/// hazard judged without a PDK manifest), prints that hazard's lines using
/// `fallback_source` `(source, is_guideline)`.
pub fn judge_report(
    report: &mut SignoffReport,
    taken: &Taken,
    known: &Known,
    catalogue: Option<&DynamicMessage>,
    fallback_source: Option<(&str, &str, bool)>,
    out: &mut dyn Write,
) -> Result<Vec<String>, Raised> {
    // Each estimate's unit, of its findings', the last's where several give
    // one, as a dict comprehension keeps it.
    let mut units: Dict<String> = Dict::new();
    for finding in &report.findings {
        if !finding.estimate.is_empty() {
            units.set(&finding.estimate, finding.unit.clone());
        }
    }
    let taking = apply_taken(report, taken).map_err(answers_raised)?;
    let declined: Vec<&str> = report
        .estimated
        .iter()
        .filter(|e| taken.declined.contains(&e.estimate))
        .map(|e| e.hazard.as_str())
        .collect();
    if let Some(catalogue) = catalogue {
        print(out, &signoff_summary(report, known, catalogue, &declined))?;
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
    let mut problems = taking;
    problems.extend(signoff_problems(report, known).map_err(answers_raised)?);
    Ok(problems)
}

/// The sign-off test (`check_signoff`): the report read; what the target
/// takes of Ledare's estimates on its PDK; the PDK's catalogue; what the
/// target lists for each of its hazards; the report written to the outputs
/// as the action wrote it; its findings held as the target takes the
/// estimates (`apply_taken`), what that raises raised after the report is
/// written; the summary and each estimated figure printed; and what fails
/// it, of what it takes and of what it lists.
pub fn signoff(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    let mut report = read_signoff_report(args.one("--report"))?;
    let taken = taken(args, &report.pdk)?;
    let (catalogue, _) = catalogue_of(args.one("--pdk-manifest"))?;
    let hazards: Vec<&str> = catalogue::hazards(&catalogue)
        .iter()
        .map(|(hazard, _)| *hazard)
        .collect();
    let known = known_of(args, &hazards)?;
    write_signoff_report(&report, &outputs.join("signoff_report.txtpb"), out)?;
    let problems = judge_report(&mut report, &taken, &known, Some(&catalogue), None, out)?;
    print_problems(out, "The sign-off check fails:", &problems)?;
    Ok(problems.is_empty())
}
