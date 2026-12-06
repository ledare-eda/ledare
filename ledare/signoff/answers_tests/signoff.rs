// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off test, as answers_reading.py's `check_signoff` judged its
//! report: the report of the sign-off checks' action, by what the target
//! lists for each hazard that the action's checks answer, and by what it
//! takes of Ledare's estimates, with the sources of the report's PDK's
//! answers, of the sign-off tool's configuration (`--config`, a
//! `ledare.SignoffToolConfig`).

use std::io::Write;
use std::path::Path;

use answers_reading::{
    Known, Section, apply_taken, describe_finding, estimated, guideline_decline_entry,
    signoff_problems, signoff_summary, source_line,
};
use list_rust_proto::ledare::CheckEntry;
use listing::{Dict, Taken};
use report_rust_proto::ledare::SignoffReport;
use signoff_tool_rust_proto::ledare::SignoffToolConfig;
use tests_program::command::Arguments;
use tests_program::files::{
    Raised, bytes_of, print, print_problems, read_report, runfile, taken, write_report,
};

use crate::drc::{DESCRIPTORS, answers_raised, known_of};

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
        ..Default::default()
    }
}

/// Applies `taken` to `report`, prints the summary and estimated lines to `out`,
/// and returns all sign-off problems (without printing the failure banner).
///
/// When `config` is `Some`, the sign-off tool's configuration, prints
/// `answers_reading::signoff_summary` (identical to `answers_reading
/// signoff`). When `None` (a single hazard judged without it), prints that
/// hazard's lines using `fallback_source` `(key, source, is_guideline)`.
///
/// The problems name the part of the exceptions file that lists an item by
/// the basis that the PDK's list gives it in `entry`, the judge's entry of
/// the one check that `report` holds (`Section::listed`), as the exceptions'
/// validation reads it, and end with the entry that declines what that
/// check's guidelines don't list, to paste (`guideline_decline_entry`).
/// Where it gives none, as the whole report's test, `answers_reading
/// signoff`, which reads no list, a hazard's part is by whether the
/// configuration states a guideline, which describes its source and may
/// differ from the list's basis, and no entry to paste follows.
pub fn judge_report(
    report: &mut SignoffReport,
    taken: &Taken,
    known: &Known,
    config: Option<&SignoffToolConfig>,
    fallback_source: Option<(&str, &str, bool)>,
    entry: Option<&CheckEntry>,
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
    let section = |hazard: &str, item: &str| match entry {
        Some(entry) => Section::listed(entry, item),
        None => Section::of(
            config
                .and_then(|config| signoff_configs::signoff_answer(config, hazard))
                .is_some_and(|answer| answer.guideline),
        ),
    };
    let mut problems = taking;
    problems.extend(signoff_problems(report, known, &section).map_err(answers_raised)?);
    problems.extend(entry.and_then(|entry| guideline_decline_entry(report, known, entry)));
    Ok(problems)
}

/// The sign-off test (`check_signoff`): the report read; what the target
/// takes of Ledare's estimates on its PDK; the sign-off tool's
/// configuration; what the target lists for each of its hazards; the report
/// written to the outputs
/// as the action wrote it; its findings held as the target takes the
/// estimates (`apply_taken`), what that raises raised after the report is
/// written; the summary and each estimated figure printed; and what fails
/// it, of what it takes and of what it lists.
pub fn signoff(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    let mut report = read_signoff_report(args.one("--report"))?;
    let taken = taken(args, &report.pdk)?;
    let config = read_signoff_config(args.one("--config"))?;
    let hazards: Vec<&str> = signoff_configs::signoff_hazards(&config)
        .iter()
        .map(|(hazard, _)| *hazard)
        .collect();
    let known = known_of(args, &hazards)?;
    write_signoff_report(&report, &outputs.join("signoff_report.txtpb"), out)?;
    let problems = judge_report(&mut report, &taken, &known, Some(&config), None, None, out)?;
    print_problems(out, "The sign-off check fails:", &problems)?;
    Ok(problems.is_empty())
}
