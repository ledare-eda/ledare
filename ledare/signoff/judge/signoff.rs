// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Judging for `CHECK_TOOL_SHAPE_SIGNOFF` entries, split by hazard key and
//! sharing report loading, slicing, `apply_taken`, summary printing, and
//! `signoff_problems` with `answers_program::signoff`.
//!
//! Entries sharing one `SignoffReport` decode and dump `signoff_report.txtpb`
//! once, verify PDK agreement, then slice the report per hazard. Every estimate
//! in a shared `--estimates` file has a single deterministic owner derived from
//! `--owns-estimate` or `report.estimated`, independent of `--test_filter` and
//! list order; unowned estimates in a shared file refuse the run.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

use answers_program::drc::known_from;
use answers_program::signoff::{
    judge_report_with_inheritance, read_signoff_config, read_signoff_report, slice_report,
    write_signoff_report,
};
use answers_reading::{ChildBaseline, InheritanceInputs, Problem, ProblemKind, texts};
use exceptions_rust_proto::ledare::EffectiveInputs;
use list_rust_proto::ledare::{
    CheckBasis, CheckEntry, CheckToolShape, EstimateFills, PdkList, check_entry::Kind as CheckKind,
};
use listing::Taken;
use report_rust_proto::ledare::SignoffReport;
use tests_program::files::{
    Raised, bytes_of, listing_failure, print, print_problems, reader, runfile,
};

use crate::arguments::{EntryArgs, ParsedArgs};
use crate::common::{
    DescriptorCache, EntryVerdict, check_pdk, decoded_full, missing_report_problem,
    opt_out_skip_reason, taken_from,
};

/// Cache of raw `SignoffReport`s, child `SignoffReport`s, and `EffectiveInputs`
/// keyed by rlocation so shared baselines are decoded once per run.
#[derive(Default)]
pub(crate) struct SignoffRunCache {
    reports: HashMap<String, SignoffReport>,
    /// Secondary sign-off reports decoded solely for `tested_children` (e.g.
    /// by pool checks when `--test_filter` omits `CHECK_TOOL_SHAPE_SIGNOFF`),
    /// kept separate from `reports` so `signoff_report.txtpb` is only emitted
    /// when a sign-off entry itself runs.
    aux_reports: HashMap<String, SignoffReport>,
    child_reports: HashMap<String, SignoffReport>,
    effective_inputs: HashMap<String, EffectiveInputs>,
    written_reports: usize,
}

impl SignoffRunCache {
    fn load_or_get(
        &mut self,
        expected_pdk: &str,
        report_rlocation: &str,
        outputs: &Path,
        out: &mut dyn Write,
    ) -> Result<&SignoffReport, Raised> {
        if !self.reports.contains_key(report_rlocation) {
            let report = if let Some(cached) = self.aux_reports.remove(report_rlocation) {
                check_pdk(
                    expected_pdk,
                    &cached.pdk,
                    &format!("sign-off report {report_rlocation}"),
                )?;
                cached
            } else {
                let report = read_signoff_report(report_rlocation)?;
                check_pdk(
                    expected_pdk,
                    &report.pdk,
                    &format!("sign-off report {report_rlocation}"),
                )?;
                report
            };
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

    /// Loads `SignoffReport` (verifying `pdk == expected_pdk`) for pool checks
    /// reading verified `tested_children` without emitting `signoff_report.txtpb`.
    pub(crate) fn load_tested_signoff_report(
        &mut self,
        expected_pdk: &str,
        report_rlocation: &str,
    ) -> Result<(), Raised> {
        if let Some(existing) = self.reports.get(report_rlocation) {
            check_pdk(
                expected_pdk,
                &existing.pdk,
                &format!("sign-off report {report_rlocation}"),
            )?;
            return Ok(());
        }
        if !self.aux_reports.contains_key(report_rlocation) {
            let report = read_signoff_report(report_rlocation)?;
            check_pdk(
                expected_pdk,
                &report.pdk,
                &format!("sign-off report {report_rlocation}"),
            )?;
            self.aux_reports.insert(report_rlocation.to_owned(), report);
        } else if let Some(existing) = self.aux_reports.get(report_rlocation) {
            check_pdk(
                expected_pdk,
                &existing.pdk,
                &format!("sign-off report {report_rlocation}"),
            )?;
        }
        Ok(())
    }

    /// Returns a previously loaded `SignoffReport` (from either a sign-off
    /// entry or [`Self::load_tested_signoff_report`]).
    pub(crate) fn cached_signoff_report(&self, report_rlocation: &str) -> Option<&SignoffReport> {
        self.reports
            .get(report_rlocation)
            .or_else(|| self.aux_reports.get(report_rlocation))
    }

    pub(crate) fn ensure_effective_inputs(&mut self, rlocation: &str) -> Result<(), Raised> {
        if !self.effective_inputs.contains_key(rlocation) {
            let bytes = bytes_of(&runfile(rlocation)?)?;
            let inputs: EffectiveInputs = decoded_full(&bytes, "ledare.EffectiveInputs")?;
            self.effective_inputs.insert(rlocation.to_owned(), inputs);
        }
        Ok(())
    }

    pub(crate) fn cached_effective_inputs(&self, rlocation: &str) -> Option<&EffectiveInputs> {
        self.effective_inputs.get(rlocation)
    }

    pub(crate) fn ensure_child_report(
        &mut self,
        expected_pdk: &str,
        report_rlocation: &str,
    ) -> Result<(), Raised> {
        if !self.child_reports.contains_key(report_rlocation) {
            let report = read_signoff_report(report_rlocation)?;
            check_pdk(
                expected_pdk,
                &report.pdk,
                &format!("child sign-off report {report_rlocation}"),
            )?;
            self.child_reports
                .insert(report_rlocation.to_owned(), report);
        }
        Ok(())
    }

    pub(crate) fn cached_child_report(&self, report_rlocation: &str) -> Option<&SignoffReport> {
        self.child_reports.get(report_rlocation)
    }
}

/// Resolves the deterministic subset of `ea.estimates` owned by `key`.
///
/// When an estimates file is exclusive to `key`, `key` owns all of its
/// estimates. When an estimates file is shared across multiple entries, every
/// declined or overridden estimate must have a unique deterministic owner from
/// `--owns-estimate` or `full_report.estimated` (independent of filter and
/// list order); any unowned or multiply-claimed estimate raises `ValueError`.
fn resolve_signoff_taken(
    key: &str,
    pdk_list: &PdkList,
    ea: &EntryArgs,
    all_args: &ParsedArgs,
    report_rlocation: &str,
    full_report: &SignoffReport,
) -> Result<Taken, Raised> {
    if ea.estimates.is_empty() {
        return Ok(Taken::default());
    }
    let entry_taken = taken_from(&ea.estimates, &full_report.pdk)?;
    let all_names: Vec<String> = entry_taken
        .declined
        .items
        .iter()
        .chain(entry_taken.overridden.items.iter())
        .map(|(name, _)| name.clone())
        .collect();
    if all_names.is_empty() {
        return Ok(Taken::default());
    }

    let sharing_entries: Vec<&EntryArgs> = all_args
        .entries
        .iter()
        .filter(|other| other.estimates.iter().any(|e| ea.estimates.contains(e)))
        .collect();

    let signoff_keys: HashSet<&str> = pdk_list
        .checks
        .iter()
        .filter_map(|c| match c.kind.as_ref() {
            Some(CheckKind::Tool(tool))
                if tool.shape.as_known() == Some(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF) =>
            {
                Some(c.key.as_str())
            }
            _ => None,
        })
        .collect();
    let list_readers: HashMap<&str, &[String]> = pdk_list
        .estimates
        .iter()
        .filter(|e| e.fills.as_known() == Some(EstimateFills::ESTIMATE_FILLS_SIGNOFF))
        .map(|e| (e.name.as_str(), e.readers.as_slice()))
        .collect();

    if sharing_entries.len() <= 1 && ea.owns_estimate.is_empty() && list_readers.is_empty() {
        return Ok(entry_taken);
    }

    // Build deterministic explicit ownership map from `--owns-estimate` across
    // all entries sharing these estimate files. Pool checks may legitimately
    // share an estimate (e.g. `voltages` and `diode_bias`), while two distinct
    // `signoff`-shape entries claiming the same estimate is an error.
    let mut explicit_owners: HashMap<&str, Vec<&str>> = HashMap::new();
    for other in &sharing_entries {
        let other_is_signoff = signoff_keys.contains(other.key.as_str());
        for est in &other.owns_estimate {
            let owners = explicit_owners.entry(est.as_str()).or_default();
            if other_is_signoff
                && let Some(&prev) = owners
                    .iter()
                    .find(|&&prev| prev != other.key.as_str() && signoff_keys.contains(prev))
            {
                return Err(Raised::new(
                    "ValueError",
                    format!(
                        "estimate {est} is claimed by --owns-estimate on both {prev} and {}",
                        other.key
                    ),
                ));
            }
            if !owners.contains(&other.key.as_str()) {
                owners.push(other.key.as_str());
            }
        }
    }

    // Map estimates that the report itself attributes to a hazard, refusing
    // conflicting attributions across different hazards.
    let mut report_owner: HashMap<&str, &str> = HashMap::new();
    for found in &full_report.estimated {
        if let Some(&prev) = report_owner.get(found.estimate.as_str())
            && prev != found.hazard.as_str()
        {
            return Err(Raised::new(
                "ValueError",
                format!(
                    "estimate {} is attributed to both {prev} and {} in {report_rlocation}",
                    found.estimate, found.hazard
                ),
            ));
        }
        report_owner.insert(found.estimate.as_str(), found.hazard.as_str());
    }

    let mut owned_by_me: HashSet<String> = HashSet::new();
    for name in &all_names {
        let exp = explicit_owners.get(name.as_str()).map(Vec::as_slice);
        let rep = report_owner.get(name.as_str()).copied();
        if let (Some(e_owners), Some(r_owner)) = (exp, rep)
            && !e_owners.contains(&r_owner)
        {
            return Err(Raised::new(
                "ValueError",
                format!(
                    "estimate {name} is claimed by --owns-estimate on {}, \
                     but {report_rlocation} attributes it to {r_owner}",
                    e_owners[0]
                ),
            ));
        }
        if let Some(e_owners) = exp {
            if e_owners.contains(&key) {
                owned_by_me.insert(name.clone());
            }
        } else if let Some(r_owner) = rep {
            if r_owner == key {
                owned_by_me.insert(name.clone());
            }
        } else if let Some(&readers) = list_readers.get(name.as_str())
            && !readers.is_empty()
        {
            if readers.iter().any(|r| r == key) {
                owned_by_me.insert(name.clone());
            }
        } else if sharing_entries.len() > 1 || !ea.owns_estimate.is_empty() {
            return Err(Raised::new(
                "ValueError",
                format!(
                    "shared --estimates file names {name}, which has no --owns-estimate owner \
                     and is not attributed to any hazard in {report_rlocation}"
                ),
            ));
        } else {
            owned_by_me.insert(name.clone());
        }
    }

    Ok(entry_taken.of(&owned_by_me))
}

/// Judges one `CHECK_TOOL_SHAPE_SIGNOFF` entry.
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge_signoff_entry(
    expected_pdk: &str,
    pdk_list: &PdkList,
    entry: &CheckEntry,
    entry_args: Option<&EntryArgs>,
    all_args: &ParsedArgs,
    signoff_cache: &mut SignoffRunCache,
    descriptors: &mut DescriptorCache,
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
            let problems = entry_items
                .items
                .iter()
                .map(|(item, _)| unmeasured(entry, item, "", no_check))
                .collect();
            return failed(out, key, problems);
        }
        return failed(out, key, vec![no_report(key)]);
    };

    let full_report = signoff_cache
        .load_or_get(expected_pdk, report_rlocation, outputs, out)?
        .clone();

    let mut sub_report = slice_report(&full_report, key);
    let reported = !sub_report.checked.is_empty() || !sub_report.errors.is_empty();

    if entry.opt_out && !no_check.is_empty() {
        if !entry_items.is_empty() {
            let problems = entry_items
                .items
                .iter()
                .map(|(item, _)| unmeasured(entry, item, &full_report.pdk, no_check))
                .collect();
            return failed(out, key, problems);
        }
        if !reported {
            print(out, &format!("{key}: opted out: {no_check}"))?;
            return Ok(EntryVerdict::Skipped(opt_out_skip_reason(no_check)));
        }
        return failed(out, key, vec![opted_out_ran(key, no_check)]);
    }

    if !reported {
        let problem = match sub_report.unchecked.first() {
            Some(u) => Problem::new(
                ProblemKind::Unchecked,
                format!(
                    "{key}: the PDK lists {key} with a tool, but the sign-off report marked it \
                     unchecked ({}) and did not run it",
                    u.reason
                ),
            ),
            None => Problem::new(
                ProblemKind::NotReported,
                format!(
                    "{key}: the PDK lists {key} with a tool, but the sign-off report did not \
                     report it"
                ),
            ),
        };
        return failed(out, key, vec![problem]);
    }

    let known = known_from(&listed_refs, &[key])?;
    let sub_taken = match entry_args {
        Some(ea) => {
            resolve_signoff_taken(key, pdk_list, ea, all_args, report_rlocation, &full_report)?
        }
        None => Taken::default(),
    };

    // The PDK's manifest, held to the list's PDK; and the sign-off tool's
    // configuration, whose hazards' sources the summary names.
    let manifest_rlocation = entry_args
        .and_then(|a| a.pdk_manifest.as_deref())
        .or(all_args.global.pdk_manifest.as_deref());
    if let Some(manifest) = manifest_rlocation {
        descriptors.get_for_pdk(manifest, expected_pdk)?;
    }
    let config = match entry_args.map(|a| a.config.as_slice()).unwrap_or(&[]) {
        [] => None,
        [one] => Some(read_signoff_config(one)?),
        many => {
            return Err(Raised::new(
                "ValueError",
                format!(
                    "{key}: the sign-off tool has one configuration (ledare.SignoffToolConfig), got {}",
                    many.join(", ")
                ),
            ));
        }
    };
    // Load parent effective inputs and direct laid-out children's baselines
    // (cached across entries sharing reports).
    if let Some(self_path) = all_args.global.self_inputs.as_deref() {
        signoff_cache.ensure_effective_inputs(self_path)?;
    }
    let child_report_args = entry_args
        .map(|a| a.child_reports.as_slice())
        .unwrap_or(&[]);
    let mut child_links: Vec<(&str, &str, &str, &str)> =
        Vec::with_capacity(child_report_args.len());
    for cr in child_report_args {
        if let Some(ci) = all_args
            .global
            .child_inputs
            .iter()
            .find(|c| c.field == cr.field)
        {
            signoff_cache.ensure_effective_inputs(&ci.path)?;
            signoff_cache.ensure_child_report(expected_pdk, &cr.path)?;
            child_links.push((&ci.field, &ci.target, &ci.path, &cr.path));
        }
    }
    let inheritance = InheritanceInputs {
        self_inputs: all_args
            .global
            .self_inputs
            .as_deref()
            .and_then(|p| signoff_cache.effective_inputs.get(p)),
        children: child_links
            .iter()
            .map(|&(field, target, inputs_path, report_path)| ChildBaseline {
                field,
                target,
                inputs: signoff_cache
                    .effective_inputs
                    .get(inputs_path)
                    .expect("cached child effective inputs"),
                report: signoff_cache
                    .child_reports
                    .get(report_path)
                    .expect("cached child signoff report"),
            })
            .collect(),
    };

    let is_guideline = entry.basis.as_known() == Some(CheckBasis::CHECK_BASIS_GUIDELINE);
    // The list's entry names the part of the exceptions file that lists
    // each item, by the basis that it gives the item, as the exceptions'
    // validation reads it, and the bound of each entry to paste.
    let problems = judge_report_with_inheritance(
        &mut sub_report,
        &sub_taken,
        &known,
        config.as_ref(),
        Some((key, &entry.source, is_guideline)),
        entry,
        &inheritance,
        out,
    )?;
    if problems.is_empty() {
        Ok(EntryVerdict::Passed)
    } else {
        failed(out, key, problems)
    }
}

/// The verdict of the entry `key` that `problems` fail, each with its kind,
/// whose words it prints under the entry's heading.
fn failed(out: &mut dyn Write, key: &str, problems: Vec<Problem>) -> Result<EntryVerdict, Raised> {
    let words = texts(problems.clone());
    print_problems(out, &format!("The {key} check fails:"), &words)?;
    Ok(EntryVerdict::SignoffFailed(problems))
}

/// The problem of the target's listing of `item` of a check that it opted
/// out of, as `unchecked` says, on `pdk`.
pub(crate) fn unmeasured(entry: &CheckEntry, item: &str, pdk: &str, unchecked: &str) -> Problem {
    Problem::new(
        ProblemKind::Unmeasured,
        pool_reading::unmeasured_problem_in(
            pool_reading::Section::listed(entry, item),
            item,
            pdk,
            unchecked,
        ),
    )
}

/// The problem of the implemented check `key` that no report was given for.
pub(crate) fn no_report(key: &str) -> Problem {
    Problem::new(ProblemKind::NoReport, missing_report_problem(key))
}

/// The problem of the check `key` that the target opted out of, as
/// `unchecked` says, and that the report ran.
pub(crate) fn opted_out_ran(key: &str, unchecked: &str) -> Problem {
    Problem::new(
        ProblemKind::OptedOutRan,
        format!("{key}: target opted out ({unchecked}), but the sign-off report ran {key}"),
    )
}
