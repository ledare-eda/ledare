// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Judging for `CHECK_TOOL_SHAPE_POOL_CHECK` entries across all 9 pool-check
//! families, delegating directly to `reading_program::checks::judge_pool`.

use std::collections::HashSet;
use std::io::Write;
use std::path::Path;

use list_rust_proto::ledare::CheckEntry;
use reading_program::checks::{PoolRequest, judge_pool};
use tests_program::files::{Raised, print_problems};

use crate::arguments::{EntryArgs, ParsedArgs};
use crate::common::{EntryVerdict, missing_report_problem, opt_out_skip_reason, taken_from};

/// Judges one `CHECK_TOOL_SHAPE_POOL_CHECK` entry.
///
/// Pool checks always require a report so `pool_reading` can verify the
/// report's `declared` hooks before accepting any `unchecked` opt-out.
pub(crate) fn judge_pool_entry(
    expected_pdk: &str,
    entry: &CheckEntry,
    entry_args: Option<&EntryArgs>,
    all_args: &ParsedArgs,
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
    let listed_child: Vec<&str> = ea.listed_child.iter().map(String::as_str).collect();
    let transient_figures: Vec<&str> = ea.transient_figures.iter().map(String::as_str).collect();
    let output_filename = format!("{key}_report.txtpb");

    let req = PoolRequest {
        key,
        kind: pool_kind,
        report: report_rlocation,
        block: all_args.global.block.as_str(),
        listed: &listed,
        listed_child: &listed_child,
        transient_figures: &transient_figures,
        output_filename: &output_filename,
        fail_unanswered: true,
        expected_pdk: Some(expected_pdk),
        circuit_only: all_args.global.circuit_only,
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
