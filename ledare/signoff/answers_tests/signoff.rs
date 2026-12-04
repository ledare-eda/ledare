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

use answers_reading::{apply_taken, estimated, signoff_problems, signoff_summary};
use listing::Dict;
use report_rust_proto::ledare::SignoffReport;
use tests_program::command::Arguments;
use tests_program::files::{Raised, print, print_problems, read_report, taken, write_report};

use crate::drc::{DESCRIPTORS, answers_raised, catalogue_of, known_of};

#[cfg(test)]
#[path = "signoff_tests.rs"]
mod tests;

/// The sign-off test (`check_signoff`): the report read; what the target
/// takes of Ledare's estimates on its PDK; the PDK's catalogue; what the
/// target lists for each of its hazards; the report written to the outputs
/// as the action wrote it; its findings held as the target takes the
/// estimates (`apply_taken`), what that raises raised after the report is
/// written; the summary and each estimated figure printed; and what fails
/// it, of what it takes and of what it lists.
pub fn signoff(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    let mut report: SignoffReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "SignoffReport",
        |r: &SignoffReport| r.cell.as_str(),
    )?;
    let taken = taken(args, &report.pdk)?;
    let (catalogue, _) = catalogue_of(args.one("--pdk-manifest"))?;
    let hazards: Vec<&str> = catalogue::hazards(&catalogue)
        .iter()
        .map(|(hazard, _)| *hazard)
        .collect();
    let known = known_of(args, &hazards)?;
    write_report(
        DESCRIPTORS,
        &report,
        "SignoffReport",
        &outputs.join("signoff_report.txtpb"),
        out,
    )?;
    // Each estimate's unit, of its findings', the last's where several give
    // one, as a dict comprehension keeps it.
    let mut units: Dict<String> = Dict::new();
    for finding in &report.findings {
        if !finding.estimate.is_empty() {
            units.set(&finding.estimate, finding.unit.clone());
        }
    }
    let taking = apply_taken(&mut report, &taken).map_err(answers_raised)?;
    let declined: Vec<&str> = report
        .estimated
        .iter()
        .filter(|e| taken.declined.contains(&e.estimate))
        .map(|e| e.hazard.as_str())
        .collect();
    print(
        out,
        &signoff_summary(&report, &known, &catalogue, &declined),
    )?;
    for found in &report.estimated {
        let unit = units.get(&found.estimate).map_or("", String::as_str);
        print(out, &estimated(found, &taken, unit))?;
    }
    let mut problems = taking;
    problems.extend(signoff_problems(&report, &known).map_err(answers_raised)?);
    print_problems(out, "The sign-off check fails:", &problems)?;
    Ok(problems.is_empty())
}
