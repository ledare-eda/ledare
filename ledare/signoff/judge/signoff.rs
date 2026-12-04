// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Judging for `CHECK_TOOL_SHAPE_SIGNOFF` entries, split by hazard key.
//!
//! Entries sharing one `SignoffReport` decode and dump `signoff_report.txtpb`
//! once, then slice the report per hazard so each entry is judged independently
//! through `answers_reading::apply_taken` and `answers_reading::signoff_problems`.
//! An implemented, non-opted-out entry whose hazard neither appears in
//! `report.checked` nor `report.errors` fails as unreported.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

use answers_reading::{
    Known, apply_taken, describe_finding, estimated, signoff_problems, source_line,
};
use list_rust_proto::ledare::{CheckBasis, CheckEntry};
use listing::{Dict, Taken};
use python_format::format_g;
use report_rust_proto::ledare::SignoffReport;
use tests_program::files::{
    Raised, listing_failure, print, print_problems, read_report, reader, write_report,
};

use crate::arguments::{EntryArgs, ParsedArgs};
use crate::common::{
    CatalogueCache, EntryVerdict, answers_raised, merge_taken, missing_report_problem,
    opt_out_skip_reason, taken_from, taken_without, to_answers_items,
};

const REDUNDANT_CUTS: &str = "redundant_cuts";
const MATCHED_CUTS: &str = "matched_cuts";

/// Cache of raw `SignoffReport`s keyed by report rlocation.
#[derive(Default)]
pub(crate) struct SignoffRunCache {
    reports: HashMap<String, SignoffReport>,
    written_reports: usize,
    /// Tracks `(report_rlocation, estimates_key)` pairs for which unattributed
    /// stale estimates (estimates not present in `report.estimated` for any
    /// hazard) have already been reported on an earlier judged entry.
    reported_unattributed: HashSet<(String, Vec<String>)>,
}

impl SignoffRunCache {
    fn load_or_get(
        &mut self,
        report_rlocation: &str,
        outputs: &Path,
        out: &mut dyn Write,
    ) -> Result<&SignoffReport, Raised> {
        if !self.reports.contains_key(report_rlocation) {
            let report: SignoffReport = read_report(
                crate::common::DESCRIPTORS,
                report_rlocation,
                "SignoffReport",
                |r: &SignoffReport| r.cell.as_str(),
            )?;
            let txtpb_name = if self.written_reports == 0 {
                "signoff_report.txtpb".to_owned()
            } else {
                format!("signoff_report_{}.txtpb", self.written_reports)
            };
            self.written_reports += 1;
            write_report(
                crate::common::DESCRIPTORS,
                &report,
                "SignoffReport",
                &outputs.join(txtpb_name),
                out,
            )?;
            self.reports.insert(report_rlocation.to_owned(), report);
        }
        Ok(self.reports.get(report_rlocation).expect("inserted report"))
    }
}

/// Slices a shared `SignoffReport` down to the records belonging to `hazard`.
fn slice_report(report: &SignoffReport, hazard: &str) -> SignoffReport {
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

/// Judges one `CHECK_TOOL_SHAPE_SIGNOFF` entry.
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge_signoff_entry(
    entry: &CheckEntry,
    entry_args: Option<&EntryArgs>,
    all_args: &ParsedArgs,
    global_taken: &Taken,
    claimed_global_estimates: &mut HashSet<String>,
    signoff_cache: &mut SignoffRunCache,
    catalogues: &mut CatalogueCache,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    let key = entry.key.as_str();

    // Parse this entry's `--listed` exceptions.
    let listed_args = entry_args.map(|a| a.listed.as_slice()).unwrap_or(&[]);
    let listed_refs: Vec<&str> = listed_args.iter().map(String::as_str).collect();
    let (entries, unchecked) =
        listing::listed(&listed_refs, &[key], &mut reader()).map_err(listing_failure)?;
    let entry_items = entries.get(key).expect("check key");
    let no_check = unchecked.get(key).map(String::as_str).unwrap_or("");

    // Missing report check.
    let Some(report_rlocation) = entry_args.and_then(|a| a.report.as_deref()) else {
        if entry.opt_out && !no_check.is_empty() {
            if entry_items.is_empty() {
                print(out, &format!("{key}: opted out: {no_check}"))?;
                return Ok(EntryVerdict::Skipped(opt_out_skip_reason(no_check)));
            }
            let problems: Vec<String> = entry_items
                .items
                .iter()
                .map(|(item, _)| pool_reading::unmeasured_problem(item, "", no_check))
                .collect();
            print_problems(out, &format!("The {key} check fails:"), &problems)?;
            return Ok(EntryVerdict::Failed(problems));
        }
        let problem = missing_report_problem(key);
        print_problems(
            out,
            &format!("The {key} check fails:"),
            std::slice::from_ref(&problem),
        )?;
        return Ok(EntryVerdict::Failed(vec![problem]));
    };

    let full_report = signoff_cache
        .load_or_get(report_rlocation, outputs, out)?
        .clone();

    let mut sub_report = slice_report(&full_report, key);
    let reported = !sub_report.checked.is_empty() || !sub_report.errors.is_empty();

    if entry.opt_out && !no_check.is_empty() {
        if !entry_items.is_empty() {
            let problems: Vec<String> = entry_items
                .items
                .iter()
                .map(|(item, _)| pool_reading::unmeasured_problem(item, &full_report.pdk, no_check))
                .collect();
            print_problems(out, &format!("The {key} check fails:"), &problems)?;
            return Ok(EntryVerdict::Failed(problems));
        }
        if !reported {
            print(out, &format!("{key}: opted out: {no_check}"))?;
            return Ok(EntryVerdict::Skipped(opt_out_skip_reason(no_check)));
        }
        let problem =
            format!("{key}: target opted out ({no_check}), but the sign-off report ran {key}");
        print_problems(
            out,
            &format!("The {key} check fails:"),
            std::slice::from_ref(&problem),
        )?;
        return Ok(EntryVerdict::Failed(vec![problem]));
    }

    if !reported {
        let problem = if let Some(u) = sub_report.unchecked.first() {
            format!(
                "{key}: the PDK lists {key} with a tool, but the sign-off report marked it \
                 unchecked ({}) and did not run it",
                u.reason
            )
        } else {
            format!(
                "{key}: the PDK lists {key} with a tool, but the sign-off report did not report it"
            )
        };
        print_problems(
            out,
            &format!("The {key} check fails:"),
            std::slice::from_ref(&problem),
        )?;
        return Ok(EntryVerdict::Failed(vec![problem]));
    }

    // Build `known` containing this hazard's listed items alone.
    let mut known: Known = Dict::new();
    known.set(key, to_answers_items(entry_items));

    // Scope estimates to this hazard.
    let my_estimates: HashSet<String> = sub_report
        .estimated
        .iter()
        .map(|e| e.estimate.clone())
        .collect();
    let all_report_estimates: HashSet<String> = full_report
        .estimated
        .iter()
        .map(|e| e.estimate.clone())
        .collect();

    let mut sub_taken = Taken::default();
    if let Some(ea) = entry_args
        && !ea.estimates.is_empty()
    {
        let entry_taken = taken_from(&ea.estimates, &full_report.pdk)?;
        merge_taken(&mut sub_taken, &entry_taken.of(&my_estimates));
        // Any estimate in `entry_taken` that does not appear anywhere in
        // `full_report.estimated` is stale. Report it once on the first judged
        // entry referencing this `(report, estimates)` pair so it is never lost
        // and not duplicated across every hazard sharing one estimates file.
        let unattributed = taken_without(&entry_taken, &all_report_estimates);
        if !unattributed.declined.is_empty() || !unattributed.overridden.is_empty() {
            let dedup_key = (report_rlocation.to_owned(), ea.estimates.clone());
            if signoff_cache.reported_unattributed.insert(dedup_key) {
                merge_taken(&mut sub_taken, &unattributed);
            }
        }
    }
    if !global_taken.declined.is_empty() || !global_taken.overridden.is_empty() {
        let from_global = global_taken.of(&my_estimates);
        for name in &my_estimates {
            claimed_global_estimates.insert(name.clone());
        }
        merge_taken(&mut sub_taken, &from_global);
    }

    // Record each estimate's unit before `apply_taken` may drop declined findings.
    let mut units: Dict<String> = Dict::new();
    for finding in &sub_report.findings {
        if !finding.estimate.is_empty() {
            units.set(&finding.estimate, finding.unit.clone());
        }
    }

    let taking = apply_taken(&mut sub_report, &sub_taken).map_err(answers_raised)?;
    let declined: Vec<&str> = sub_report
        .estimated
        .iter()
        .filter(|e| sub_taken.declined.contains(&e.estimate))
        .map(|e| e.hazard.as_str())
        .collect();

    // Optional source lookup from catalogue (falling back to PdkList metadata).
    let manifest_rlocation = entry_args
        .and_then(|a| a.pdk_manifest.as_deref())
        .or(all_args.global.pdk_manifest.as_deref());
    let fallback_source = (
        entry.source.clone(),
        entry.basis.as_known() == Some(CheckBasis::CHECK_BASIS_GUIDELINE),
    );
    let source_info: (String, bool) = match manifest_rlocation {
        Some(manifest) => {
            let (catalogue, _) = catalogues.get(manifest)?;
            catalogue::hazards(catalogue)
                .into_iter()
                .find(|(h, _)| *h == key)
                .and_then(|(_, answer)| answer.map(|a| catalogue::source_of(&a)))
                .map(|(src, g)| (src.to_owned(), g))
                .unwrap_or(fallback_source)
        }
        None => fallback_source,
    };

    // Print summary for this hazard.
    for error in &sub_report.errors {
        print(
            out,
            &format!(
                "  {}: couldn't measure the cell: {}",
                error.hazard, error.reason
            ),
        )?;
    }
    for f in &sub_report.findings {
        let mut line = format!("  {}: {}", f.hazard, describe_finding(f));
        if let Some((why, at_most)) = known.get(&f.hazard).and_then(|items| items.get(&f.item)) {
            let at_most = at_most.map_or(String::new(), |a| format!(", at most {}", format_g(a)));
            line.push_str(&format!("; known{at_most}: {why}"));
        }
        print(out, &line)?;
        if !f.source.is_empty() {
            print(out, &source_line(&f.source, f.guideline))?;
        }
    }
    if sub_report.findings.is_empty() && sub_report.checked.iter().any(|c| c == key) {
        if declined.contains(&key) {
            print(out, &format!("  {key}: declined"))?;
        } else {
            print(out, &format!("  {key}: none falls short"))?;
        }
        if !source_info.0.is_empty() {
            print(out, &source_line(&source_info.0, source_info.1))?;
        }
    }
    for found in &sub_report.estimated {
        let unit = units.get(&found.estimate).map_or("", String::as_str);
        print(out, &estimated(found, &sub_taken, unit))?;
    }

    let mut problems = taking;
    problems.extend(signoff_problems(&sub_report, &known).map_err(answers_raised)?);
    print_problems(out, &format!("The {key} check fails:"), &problems)?;

    if problems.is_empty() {
        Ok(EntryVerdict::Passed)
    } else {
        Ok(EntryVerdict::Failed(problems))
    }
}
