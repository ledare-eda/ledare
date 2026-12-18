// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Judging for `CHECK_TOOL_SHAPE_POOL_CHECK` entries across all 9 pool-check
//! families, delegating directly to `reading_program::checks::judge_pool`.

use std::collections::HashSet;
use std::io::Write;
use std::path::Path;

use exceptions_rust_proto::ledare::EffectiveInputs;
use list_rust_proto::ledare::CheckEntry;
use reading_program::checks::{PoolInheritanceContext, PoolRequest, judge_pool};
use tests_program::files::{Raised, print_problems};

use crate::arguments::{EntryArgs, ParsedArgs};
use crate::common::{EntryVerdict, missing_report_problem, opt_out_skip_reason, taken_from};
use crate::signoff::SignoffRunCache;

/// Judges one `CHECK_TOOL_SHAPE_POOL_CHECK` entry.
///
/// Pool checks always require a report so `pool_reading` can verify the
/// report's `declared` hooks before accepting any `unchecked` opt-out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge_pool_entry(
    expected_pdk: &str,
    entry: &CheckEntry,
    entry_args: Option<&EntryArgs>,
    all_args: &ParsedArgs,
    signoff_cache: &mut SignoffRunCache,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    let key = entry.key.as_str();
    let Some(ea) = entry_args else {
        let problem = missing_report_problem(key);
        print_problems(
            out,
            &format!("The {key} check fails:"),
            std::slice::from_ref(&problem),
        )?;
        return Ok(EntryVerdict::Failed(vec![problem]));
    };
    let Some(report_rlocation) = ea.report.as_deref() else {
        let problem = missing_report_problem(key);
        print_problems(
            out,
            &format!("The {key} check fails:"),
            std::slice::from_ref(&problem),
        )?;
        return Ok(EntryVerdict::Failed(vec![problem]));
    };

    let pool_kind = ea.pool_check.as_deref().unwrap_or(key);
    let listed: Vec<&str> = ea.listed.iter().map(String::as_str).collect();
    let transient_figures: Vec<&str> = ea.transient_figures.iter().map(String::as_str).collect();
    let output_filename = format!("{key}_report.txtpb");

    // Load verified `SignoffReport.tested_children` and `EffectiveInputs` for
    // laid-out pool checks (diode_bias participates in no inheritance, though
    // its child reports still skip inheritance cleanly inside `judge_pool`).
    if !all_args.global.circuit_only {
        if let Some(sr_rloc) = ea.signoff_report.as_deref() {
            signoff_cache.load_tested_signoff_report(expected_pdk, sr_rloc)?;
        }
        if let Some(self_rloc) = all_args.global.self_inputs.as_deref() {
            signoff_cache.ensure_effective_inputs(self_rloc)?;
        }
        for ci in &all_args.global.child_inputs {
            signoff_cache.ensure_effective_inputs(&ci.path)?;
        }
    }

    let tested_children = if !all_args.global.circuit_only
        && let Some(sr_rloc) = ea.signoff_report.as_deref()
        && let Some(sr) = signoff_cache.cached_signoff_report(sr_rloc)
    {
        sr.tested_children.as_slice()
    } else {
        &[]
    };
    let self_inputs = if !all_args.global.circuit_only {
        all_args
            .global
            .self_inputs
            .as_deref()
            .and_then(|p| signoff_cache.cached_effective_inputs(p))
    } else {
        None
    };
    let child_inputs: Vec<(&str, &str, &EffectiveInputs)> = if !all_args.global.circuit_only {
        all_args
            .global
            .child_inputs
            .iter()
            .filter_map(|ci| {
                Some((
                    ci.field.as_str(),
                    ci.target.as_str(),
                    signoff_cache.cached_effective_inputs(&ci.path)?,
                ))
            })
            .collect()
    } else {
        Vec::new()
    };
    let child_reports: Vec<(&str, &str)> = if !all_args.global.circuit_only {
        ea.child_reports
            .iter()
            .map(|cr| (cr.field.as_str(), cr.path.as_str()))
            .collect()
    } else {
        Vec::new()
    };
    let inheritance = (!all_args.global.circuit_only).then_some(PoolInheritanceContext {
        tested_children,
        self_inputs,
        child_inputs: &child_inputs,
        child_reports: &child_reports,
    });

    let req = PoolRequest {
        key,
        kind: pool_kind,
        report: report_rlocation,
        block: all_args.global.block.as_str(),
        listed: &listed,
        transient_figures: &transient_figures,
        output_filename: &output_filename,
        fail_unanswered: true,
        expected_pdk: Some(expected_pdk),
        circuit_only: all_args.global.circuit_only,
        inheritance,
        check_entry: Some(entry),
    };

    let owns: HashSet<String> = ea.owns_estimate.iter().cloned().collect();
    let verdict = judge_pool(
        &req,
        |pdk, _| {
            let taken = taken_from(&ea.estimates, pdk)?;
            if owns.is_empty() {
                Ok(taken)
            } else {
                Ok(taken.of(&owns))
            }
        },
        outputs,
        out,
    )?;
    if !verdict.problems.is_empty() {
        return Ok(EntryVerdict::Failed(verdict.problems));
    }
    if let Some(why) = verdict.opted_out {
        return Ok(EntryVerdict::Skipped(opt_out_skip_reason(&why)));
    }
    Ok(EntryVerdict::Passed)
}
