// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Judging for `CHECK_TOOL_SHAPE_SIGNOFF` entries, split by hazard key and
//! sharing report loading, slicing, `apply_taken`, summary printing, and
//! `signoff_problems` with `answers_program::signoff`.
//!
//! Entries sharing one `SignoffReport` decode and dump `signoff_report.txtpb`
//! once, then slice the report per hazard. An implemented, non-opted-out entry
//! whose hazard neither appears in `report.checked` nor `report.errors` fails
//! as unreported.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

use answers_program::drc::known_from;
use answers_program::signoff::{
    judge_report, read_signoff_report, slice_report, write_signoff_report,
};
use list_rust_proto::ledare::{CheckBasis, CheckEntry};
use listing::Taken;
use report_rust_proto::ledare::SignoffReport;
use tests_program::files::{Raised, listing_failure, print, print_problems, reader};

use crate::arguments::{EntryArgs, ParsedArgs};
use crate::common::{
    CatalogueCache, EntryVerdict, merge_taken, missing_report_problem, opt_out_skip_reason,
    taken_from, taken_without,
};

/// Cache of raw `SignoffReport`s keyed by report rlocation.
#[derive(Default)]
pub(crate) struct SignoffRunCache {
    reports: HashMap<String, SignoffReport>,
    written_reports: usize,
    /// Tracks `(report_rlocation, estimates_key)` pairs for which unowned stale
    /// estimates (present in neither `report.estimated` nor any entry's
    /// `--owns-estimate`) have already been reported on an earlier judged
    /// sign-off entry sharing the same estimates file.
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
            let report = read_signoff_report(report_rlocation)?;
            let txtpb_name = if self.written_reports == 0 {
                "signoff_report.txtpb".to_owned()
            } else {
                format!("signoff_report_{}.txtpb", self.written_reports)
            };
            self.written_reports += 1;
            write_signoff_report(&report, &outputs.join(txtpb_name), out)?;
            self.reports.insert(report_rlocation.to_owned(), report);
        }
        Ok(self.reports.get(report_rlocation).expect("inserted report"))
    }
}

/// Judges one `CHECK_TOOL_SHAPE_SIGNOFF` entry.
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge_signoff_entry(
    entry: &CheckEntry,
    entry_args: Option<&EntryArgs>,
    all_args: &ParsedArgs,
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

    let known = known_from(&listed_refs, &[key])?;

    // Scope estimates strictly to this hazard:
    // 1. Any estimate reported in `sub_report.estimated` belongs to `key`.
    // 2. Any stale estimate (absent from `full_report.estimated`) owned via
    //    `--owns-estimate` routes exclusively to its owning entry.
    // 3. Any remaining unowned stale estimate in a shared sign-off
    //    `--estimates` file is attributed once to the first judged sign-off
    //    entry referencing that `(report, estimates)` pair.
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

        let unattributed = taken_without(&entry_taken, &all_report_estimates);
        if !unattributed.declined.is_empty() || !unattributed.overridden.is_empty() {
            let my_owned: HashSet<String> = ea.owns_estimate.iter().cloned().collect();
            if !my_owned.is_empty() {
                merge_taken(&mut sub_taken, &unattributed.of(&my_owned));
            }
            let mut any_owned: HashSet<String> = HashSet::new();
            for other in &all_args.entries {
                if other.report.as_deref() == Some(report_rlocation)
                    && other.estimates == ea.estimates
                {
                    any_owned.extend(other.owns_estimate.iter().cloned());
                }
            }
            let unclaimed = taken_without(&unattributed, &any_owned);
            if (!unclaimed.declined.is_empty() || !unclaimed.overridden.is_empty())
                && signoff_cache
                    .reported_unattributed
                    .insert((report_rlocation.to_owned(), ea.estimates.clone()))
            {
                merge_taken(&mut sub_taken, &unclaimed);
            }
        }
    }

    let manifest_rlocation = entry_args
        .and_then(|a| a.pdk_manifest.as_deref())
        .or(all_args.global.pdk_manifest.as_deref());
    let catalogue_ref = match manifest_rlocation {
        Some(manifest) => Some(&catalogues.get(manifest)?.0),
        None => None,
    };
    let is_guideline = entry.basis.as_known() == Some(CheckBasis::CHECK_BASIS_GUIDELINE);
    let problems = judge_report(
        &mut sub_report,
        &sub_taken,
        &known,
        catalogue_ref,
        Some((key, &entry.source, is_guideline)),
        out,
    )?;
    print_problems(out, &format!("The {key} check fails:"), &problems)?;

    if problems.is_empty() {
        Ok(EntryVerdict::Passed)
    } else {
        Ok(EntryVerdict::Failed(problems))
    }
}
