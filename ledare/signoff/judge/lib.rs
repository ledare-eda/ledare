// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge (`ledare/signoff/judge`): reads a PDK's compiled
//! `ledare.PdkList`, a block's extracted exceptions and estimate reasons, and
//! each run's reports; judges every entry in list order as today's per-check
//! tests do; honors Bazel's `--test_filter` (`TESTBRIDGE_TEST_ONLY`); and
//! writes one JUnit `<testcase>` per entry to `XML_OUTPUT_FILE`.
//!
//! A key that the PDK does not list judges nothing on that PDK, reports so on
//! the last log line and in `test.xml`, and passes (decision 22 of
//! `docs/proposals/pdk_packages.md`). An implemented, non-opted-out entry whose
//! run did not report fails.

use std::collections::HashSet;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use holds_rust_proto::ledare::Holds;
use list_rust_proto::ledare::{
    CheckEntry, CheckToolShape, PdkList, check_entry::Kind as CheckKind,
};
use listing::Dict;
use tests_program::Ended;
use tests_program::files::{Raised, bytes_of, print, print_problems, runfile, undeclared_outputs};

pub mod arguments;
mod common;
mod drc;
pub mod filter;
pub mod junit;
mod pool;
mod signoff;

#[cfg(test)]
#[path = "judge_tests.rs"]
mod tests;

use crate::arguments::{EntryArgs, ParseFailure, ParsedArgs};
pub use crate::common::EntryVerdict;
use crate::common::{CatalogueCache, decoded, taken_from, taken_without};
use crate::drc::DrcRunCache;
use crate::filter::Filter;
use crate::junit::{Case, CaseOutcome, Suite};
use crate::signoff::SignoffRunCache;

/// The program's name in usage refusals.
pub const PROG: &str = "signoff_judge";

/// Formats a `Holds` tag for a `spec_held` entry's skip reason.
fn holds_name(holds: Option<Holds>) -> &'static str {
    match holds {
        Some(Holds::RESISTOR_SIZE) => "RESISTOR_SIZE",
        Some(Holds::SUPPLY_WIRING) => "SUPPLY_WIRING",
        _ => "UNSPECIFIED",
    }
}

/// Validates that every `--entry=<key>` in `args` exists in `pdk_list` and
/// that non-tool entries (`unimplemented`, `spec_held`) carry no `--report`.
fn validate_entries(pdk_list: &PdkList, args: &ParsedArgs) -> Result<(), Raised> {
    if pdk_list.name.is_empty() {
        return Err(Raised::new(
            "ValueError",
            format!("--pdk-list={} names no PDK", args.global.pdk_list),
        ));
    }
    for entry_args in &args.entries {
        let Some(entry) = pdk_list.checks.iter().find(|c| c.key == entry_args.key) else {
            return Err(Raised::new(
                "ValueError",
                format!(
                    "--entry={} names no check in {}'s list",
                    entry_args.key, pdk_list.name
                ),
            ));
        };
        match entry.kind.as_ref() {
            Some(CheckKind::Unimplemented(_)) | Some(CheckKind::SpecHeld(_))
                if entry_args.report.is_some() =>
            {
                return Err(Raised::new(
                    "ValueError",
                    format!(
                        "--entry={} has no tool in {}'s list, so it cannot take --report",
                        entry.key, pdk_list.name
                    ),
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Judges every entry of `pdk_list` in list order, returning the JUnit `Suite`
/// and printing human-readable diagnostics to `out`.
pub fn judge_list(
    pdk_list: &PdkList,
    args: &ParsedArgs,
    filter: &Filter,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<Suite, Raised> {
    validate_entries(pdk_list, args)?;

    let global_taken = taken_from(&args.global.estimates, &pdk_list.name)?;
    let mut claimed_global_estimates: HashSet<String> = HashSet::new();

    let mut catalogues = CatalogueCache::default();
    let mut drc_cache = DrcRunCache::default();
    let mut signoff_cache = SignoffRunCache::default();

    let has_drc_entry = pdk_list
        .checks
        .iter()
        .any(|c| c.key == answers_reading::DRC);

    let suite_name = format!("{} ({})", args.global.block, pdk_list.name);
    let mut cases: Vec<Case> = Vec::with_capacity(pdk_list.checks.len());
    let mut matched_count: usize = 0;

    for entry in &pdk_list.checks {
        if !filter.matches(&entry.key) {
            cases.push(Case {
                name: entry.key.clone(),
                duration: Duration::ZERO,
                outcome: CaseOutcome::Skipped {
                    reason: filter.skip_reason(),
                },
            });
            continue;
        }
        matched_count += 1;

        if args.global.circuit_only && !entry.circuit_mode {
            let reason = "requires a layout (circuit-only sign-off)".to_owned();
            print(out, &format!("{}: skipped ({reason})", entry.key))?;
            cases.push(Case {
                name: entry.key.clone(),
                duration: Duration::ZERO,
                outcome: CaseOutcome::Skipped { reason },
            });
            continue;
        }

        let entry_args: Option<&EntryArgs> = args.entry(&entry.key);
        let started = Instant::now();
        let case = match entry.kind.as_ref() {
            Some(CheckKind::Unimplemented(unimpl)) => {
                let reason = if unimpl.reason.is_empty() {
                    "unimplemented".to_owned()
                } else {
                    format!("unimplemented: {}", unimpl.reason)
                };
                print(out, &format!("{}: skipped ({reason})", entry.key))?;
                Case {
                    name: entry.key.clone(),
                    duration: Duration::ZERO,
                    outcome: CaseOutcome::Skipped { reason },
                }
            }
            Some(CheckKind::SpecHeld(spec_held)) => {
                let holds = holds_name(spec_held.holds.as_known());
                let reason = if spec_held.source.is_empty() {
                    format!("held by the block's spec ({holds})")
                } else {
                    format!("held by the block's spec ({holds}; {})", spec_held.source)
                };
                print(out, &format!("{}: skipped ({reason})", entry.key))?;
                Case {
                    name: entry.key.clone(),
                    duration: Duration::ZERO,
                    outcome: CaseOutcome::Skipped { reason },
                }
            }
            Some(CheckKind::Tool(tool)) => {
                let verdict = judge_tool_entry(
                    entry,
                    tool.shape.as_known(),
                    entry_args,
                    args,
                    has_drc_entry,
                    &global_taken,
                    &mut claimed_global_estimates,
                    &mut drc_cache,
                    &mut signoff_cache,
                    &mut catalogues,
                    outputs,
                    out,
                );
                let duration = started.elapsed();
                match verdict {
                    Ok(EntryVerdict::Passed) => Case {
                        name: entry.key.clone(),
                        duration,
                        outcome: CaseOutcome::Passed,
                    },
                    Ok(EntryVerdict::Failed(problems)) => Case {
                        name: entry.key.clone(),
                        duration,
                        outcome: CaseOutcome::Failed {
                            message: problems
                                .first()
                                .cloned()
                                .unwrap_or_else(|| format!("{} failed", entry.key)),
                            details: problems.join("\n"),
                        },
                    },
                    Ok(EntryVerdict::Skipped(reason)) => Case {
                        name: entry.key.clone(),
                        duration,
                        outcome: CaseOutcome::Skipped { reason },
                    },
                    Err(raised) => {
                        print(out, &format!("{}: error: {}", entry.key, raised.line()))?;
                        Case {
                            name: entry.key.clone(),
                            duration,
                            outcome: CaseOutcome::Errored {
                                class: raised.class.clone(),
                                message: raised.words.clone(),
                                details: raised.line(),
                            },
                        }
                    }
                }
            }
            None => {
                let raised = Raised::new(
                    "ValueError",
                    format!("{}: check entry has no kind in PdkList", entry.key),
                );
                print(out, &format!("{}: error: {}", entry.key, raised.line()))?;
                Case {
                    name: entry.key.clone(),
                    duration: started.elapsed(),
                    outcome: CaseOutcome::Errored {
                        class: raised.class.clone(),
                        message: raised.words.clone(),
                        details: raised.line(),
                    },
                }
            }
        };
        cases.push(case);
    }

    // Check for globally specified estimates that no check report held when
    // running unfiltered in full layout mode.
    if !filter.is_active()
        && !args.global.circuit_only
        && (!global_taken.declined.is_empty() || !global_taken.overridden.is_empty())
    {
        let unclaimed = taken_without(&global_taken, &claimed_global_estimates);
        let stale_problems = listing::stale(&unclaimed, &Dict::new(), "sign-off", &pdk_list.name);
        if !stale_problems.is_empty() {
            print_problems(out, "The sign-off check fails:", &stale_problems)?;
            if let Some(first_tool) = cases
                .iter_mut()
                .find(|c| matches!(c.outcome, CaseOutcome::Passed | CaseOutcome::Failed { .. }))
            {
                match &mut first_tool.outcome {
                    CaseOutcome::Passed => {
                        first_tool.outcome = CaseOutcome::Failed {
                            message: stale_problems[0].clone(),
                            details: stale_problems.join("\n"),
                        };
                    }
                    CaseOutcome::Failed { details, .. } => {
                        if !details.is_empty() {
                            details.push('\n');
                        }
                        details.push_str(&stale_problems.join("\n"));
                    }
                    _ => {}
                }
            } else {
                cases.push(Case {
                    name: "estimates".to_owned(),
                    duration: Duration::ZERO,
                    outcome: CaseOutcome::Failed {
                        message: stale_problems[0].clone(),
                        details: stale_problems.join("\n"),
                    },
                });
            }
        }
    }

    if filter.is_active() && matched_count == 0 {
        let listed_keys: Vec<&str> = pdk_list.checks.iter().map(|c| c.key.as_str()).collect();
        print(
            out,
            &filter.none_judged_message(pdk_list.checks.len(), &pdk_list.name, &listed_keys),
        )?;
    }

    Ok(Suite {
        name: suite_name,
        cases,
    })
}

#[allow(clippy::too_many_arguments)]
fn judge_tool_entry(
    entry: &CheckEntry,
    shape: Option<CheckToolShape>,
    entry_args: Option<&EntryArgs>,
    all_args: &ParsedArgs,
    has_drc_entry: bool,
    global_taken: &listing::Taken,
    claimed_global_estimates: &mut HashSet<String>,
    drc_cache: &mut DrcRunCache,
    signoff_cache: &mut SignoffRunCache,
    catalogues: &mut CatalogueCache,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    match shape {
        Some(CheckToolShape::CHECK_TOOL_SHAPE_DRC) => drc::judge_drc_entry(
            entry,
            entry_args,
            all_args,
            has_drc_entry,
            drc_cache,
            catalogues,
            outputs,
            out,
        ),
        Some(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF) => signoff::judge_signoff_entry(
            entry,
            entry_args,
            all_args,
            global_taken,
            claimed_global_estimates,
            signoff_cache,
            catalogues,
            outputs,
            out,
        ),
        Some(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK) => pool::judge_pool_entry(
            entry,
            entry_args,
            all_args,
            global_taken,
            claimed_global_estimates,
            outputs,
            out,
        ),
        None | Some(CheckToolShape::CHECK_TOOL_SHAPE_UNSPECIFIED) => Err(Raised::new(
            "ValueError",
            format!("{}: unspecified tool shape in PdkList", entry.key),
        )),
    }
}

/// Runs the sign-off judge, reading `TESTBRIDGE_TEST_ONLY` and writing
/// `XML_OUTPUT_FILE` from the process environment when set.
pub fn run(argv: &[OsString]) -> Ended {
    let mut stdout = Vec::new();
    let (status, stderr) = run_into(argv, &mut stdout);
    Ended {
        status,
        stdout,
        stderr,
    }
}

/// Runs the sign-off judge writing stdout to `out`, returning `(status, stderr)`.
pub fn run_into(argv: &[OsString], out: &mut dyn Write) -> (i32, Vec<u8>) {
    let args = match arguments::parse_os(argv) {
        Ok(args) => args,
        Err(ParseFailure::Usage(words)) => {
            return (2, format!("{PROG}: error: {words}\n").into_bytes());
        }
        Err(ParseFailure::Raised(raised)) => {
            return (1, format!("{}\n", raised.line()).into_bytes());
        }
    };

    let list_bytes = match runfile(&args.global.pdk_list).and_then(|path| bytes_of(&path)) {
        Ok(bytes) => bytes,
        Err(raised) => return (1, format!("{}\n", raised.line()).into_bytes()),
    };
    let pdk_list: PdkList = match decoded(&list_bytes, "PdkList") {
        Ok(list) => list,
        Err(raised) => return (1, format!("{}\n", raised.line()).into_bytes()),
    };

    let filter = match &args.global.filter {
        Some(expr) => Filter::parse(expr),
        None => std::env::var("TESTBRIDGE_TEST_ONLY")
            .map(|val| Filter::parse(&val))
            .unwrap_or_default(),
    };

    let outputs = match undeclared_outputs() {
        Ok(outputs) => outputs,
        Err(raised) => return (1, format!("{}\n", raised.line()).into_bytes()),
    };

    let suite = match judge_list(&pdk_list, &args, &filter, &outputs, out) {
        Ok(suite) => suite,
        Err(raised) => return (1, format!("{}\n", raised.line()).into_bytes()),
    };

    if let Some(xml_path) = std::env::var_os("XML_OUTPUT_FILE").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(xml_path);
        if let Err(err) = suite.write_xml(&path) {
            let raised = Raised::from(report_files::os_error(&err, &path));
            return (1, format!("{}\n", raised.line()).into_bytes());
        }
    }

    let status = if suite.failures() == 0 && suite.errors() == 0 {
        0
    } else {
        1
    };
    (status, Vec::new())
}
