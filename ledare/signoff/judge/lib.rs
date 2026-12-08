// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge (`ledare/signoff/judge`): reads a PDK's compiled
//! `ledare.PdkList`, a block's extracted exceptions and estimate reasons, and
//! each run's reports; judges every entry in list order by delegating to the
//! shared judging functions in `answers_program` and `reading_program`; honors
//! Bazel's `--test_filter` (`TESTBRIDGE_TEST_ONLY`); and writes one JUnit
//! `<testcase>` per `PdkList.checks` entry to `XML_OUTPUT_FILE`.
//!
//! A key that the PDK does not list judges nothing on that PDK, reports so on
//! the last log line and in `test.xml`, and passes (decision 22 of
//! `docs/proposals/done/pdk_packages.md`). An implemented, non-opted-out entry
//! whose run did not report fails.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use holds_rust_proto::ledare::Holds;
use list_rust_proto::ledare::{
    CheckEntry, CheckToolShape, PdkList, check_entry::Kind as CheckKind,
};
use tests_program::Ended;
use tests_program::files::{Raised, bytes_of, print, runfile, undeclared_outputs};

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

use crate::arguments::{Command, EntryArgs, ParseFailure, ParsedArgs, TreeArgs};
pub use crate::common::EntryVerdict;
use crate::common::{DescriptorCache, decoded_full};
use crate::drc::DrcRunCache;
use crate::filter::Filter;
use crate::junit::{Case, CaseOutcome, Suite};
use crate::signoff::SignoffRunCache;

/// The program's name in usage refusals.
pub const PROG: &str = "signoff_judge";

/// Builds an errored JUnit case whose message and details both name `key`.
fn errored_case(key: &str, duration: Duration, raised: &Raised) -> Case {
    let prefix = format!("{key}: ");
    let message = if raised.words.starts_with(&prefix) {
        raised.words.clone()
    } else {
        format!("{prefix}{}", raised.words)
    };
    let details = format!("{}: {message}", raised.class);
    Case {
        name: key.to_owned(),
        duration,
        outcome: CaseOutcome::Errored {
            class: raised.class.clone(),
            message,
            details,
        },
    }
}

/// The outcome of the entry `key` that `problems` fail, their words: the
/// first its message, all its details, with the typed problems of a
/// sign-off entry, `signoff`, whose words they are.
fn failed_outcome(
    key: &str,
    problems: &[String],
    signoff: Vec<answers_reading::Problem>,
) -> CaseOutcome {
    CaseOutcome::Failed {
        message: problems
            .first()
            .cloned()
            .unwrap_or_else(|| format!("{key} failed")),
        details: problems.join("\n"),
        signoff,
    }
}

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
/// (with exactly one `<testcase>` per `pdk_list.checks` entry) and printing
/// human-readable diagnostics to `out`.
pub fn judge_list(
    pdk_list: &PdkList,
    args: &ParsedArgs,
    filter: &Filter,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<Suite, Raised> {
    validate_entries(pdk_list, args)?;

    let mut descriptors = DescriptorCache::default();
    if let Some(manifest) = args.global.pdk_manifest.as_deref() {
        descriptors.get_for_pdk(manifest, &pdk_list.name)?;
    }
    let mut drc_cache = DrcRunCache::default();
    let mut signoff_cache = SignoffRunCache::default();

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
            Some(CheckKind::Tool(_)) if args.global.circuit_only && !entry.circuit_mode => {
                let reason = "requires a layout (circuit-only sign-off)".to_owned();
                print(out, &format!("{}: skipped ({reason})", entry.key))?;
                Case {
                    name: entry.key.clone(),
                    duration: Duration::ZERO,
                    outcome: CaseOutcome::Skipped { reason },
                }
            }
            Some(CheckKind::Tool(tool)) => {
                let verdict = judge_tool_entry(
                    pdk_list,
                    entry,
                    tool.shape.as_known(),
                    entry_args,
                    args,
                    &mut drc_cache,
                    &mut signoff_cache,
                    &mut descriptors,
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
                        outcome: failed_outcome(&entry.key, &problems, Vec::new()),
                    },
                    Ok(EntryVerdict::SignoffFailed(problems)) => Case {
                        name: entry.key.clone(),
                        duration,
                        outcome: failed_outcome(
                            &entry.key,
                            &problems
                                .iter()
                                .map(|problem| problem.text.clone())
                                .collect::<Vec<_>>(),
                            problems,
                        ),
                    },
                    Ok(EntryVerdict::Skipped(reason)) => Case {
                        name: entry.key.clone(),
                        duration,
                        outcome: CaseOutcome::Skipped { reason },
                    },
                    Err(raised) => {
                        print(out, &format!("{}: error: {}", entry.key, raised.line()))?;
                        errored_case(&entry.key, duration, &raised)
                    }
                }
            }
            None => {
                let raised = Raised::new(
                    "ValueError",
                    format!("{}: check entry has no kind in PdkList", entry.key),
                );
                print(out, &format!("{}: error: {}", entry.key, raised.line()))?;
                errored_case(&entry.key, started.elapsed(), &raised)
            }
        };
        cases.push(case);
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
    pdk_list: &PdkList,
    entry: &CheckEntry,
    shape: Option<CheckToolShape>,
    entry_args: Option<&EntryArgs>,
    all_args: &ParsedArgs,
    drc_cache: &mut DrcRunCache,
    signoff_cache: &mut SignoffRunCache,
    descriptors: &mut DescriptorCache,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    let expected_pdk = pdk_list.name.as_str();
    match shape {
        Some(CheckToolShape::CHECK_TOOL_SHAPE_DRC) => drc::judge_drc_entry(
            expected_pdk,
            entry,
            entry_args,
            all_args,
            drc_cache,
            signoff_cache,
            descriptors,
            outputs,
            out,
        ),
        Some(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF) => signoff::judge_signoff_entry(
            expected_pdk,
            pdk_list,
            entry,
            entry_args,
            all_args,
            signoff_cache,
            descriptors,
            outputs,
            out,
        ),
        Some(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK) => pool::judge_pool_entry(
            expected_pdk,
            entry,
            entry_args,
            all_args,
            signoff_cache,
            outputs,
            out,
        ),
        None | Some(CheckToolShape::CHECK_TOOL_SHAPE_UNSPECIFIED) => Err(Raised::new(
            "ValueError",
            format!("{}: unspecified tool shape in PdkList", entry.key),
        )),
    }
}

/// Display label for a canonical target label in tree mode: drops the leading
/// `@@` for main-repository targets (`@@//pkg:name` -> `//pkg:name`) while
/// preserving canonical repository qualification for external repositories.
fn display_target_label(canonical: &str) -> &str {
    canonical
        .strip_prefix("@@")
        .filter(|rest| rest.starts_with("//"))
        .unwrap_or(canonical)
}

/// Unique, filesystem-safe subdirectory under `outputs` for target `index` in
/// tree mode so targets never overwrite each other's undeclared outputs.
pub fn target_output_dir(outputs: &Path, index: usize, label: &str) -> PathBuf {
    let sanitized: String = label
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = sanitized.trim_matches('_');
    let suffix = if trimmed.is_empty() {
        "target"
    } else if trimmed.len() > 120 {
        &trimmed[..120]
    } else {
        trimmed
    };
    outputs.join(format!("{index:03}_{suffix}"))
}

/// Judges every distinct target in `tree` in order, writing each target's
/// undeclared outputs into an isolated subdirectory of `outputs`, printing a
/// per-target section and final verdict summary to `out`, and returning one
/// JUnit `Suite` per target.
pub fn judge_tree(
    tree: &TreeArgs,
    filter: &Filter,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<Vec<Suite>, Raised> {
    let mut suites = Vec::with_capacity(tree.targets.len());
    let mut summaries = Vec::with_capacity(tree.targets.len());

    for (index, target) in tree.targets.iter().enumerate() {
        let display = display_target_label(&target.label);
        print(out, &format!("=== {display} ==="))?;

        let target_args = match arguments::parse_target_args_file(&target.args_path) {
            Ok(parsed) => parsed,
            Err(ParseFailure::Usage(words)) => {
                return Err(Raised::new(
                    "ValueError",
                    format!("{display} ({}): {words}", target.args_path),
                ));
            }
            Err(ParseFailure::Raised(raised)) => {
                return Err(Raised::new(
                    &raised.class,
                    format!("{display}: {}", raised.words),
                ));
            }
        };

        let list_bytes = runfile(&target_args.global.pdk_list)
            .and_then(|path| bytes_of(&path))
            .map_err(|raised| Raised::new(&raised.class, format!("{display}: {}", raised.words)))?;
        let pdk_list: PdkList = decoded_full(&list_bytes, "ledare.PdkList")
            .map_err(|raised| Raised::new(&raised.class, format!("{display}: {}", raised.words)))?;

        let target_dir = target_output_dir(outputs, index, &target.label);
        std::fs::create_dir_all(&target_dir)
            .map_err(|err| Raised::from(report_files::os_error(&err, &target_dir)))?;

        let mut suite = judge_list(&pdk_list, &target_args, filter, &target_dir, out)?;
        suite.name = format!("{display} ({})", pdk_list.name);

        let failures = suite.failures();
        let errors = suite.errors();
        let skipped = suite.skipped();
        let passed = suite.total() - failures - errors - skipped;
        let status = if failures == 0 && errors == 0 {
            "PASS"
        } else {
            "FAIL"
        };
        let mode = if target_args.global.circuit_only {
            "circuit-only"
        } else {
            "layout"
        };
        summaries.push(format!(
            "{status} {display} ({}, {mode}): {passed} passed, {failures} failed, {errors} errored, {skipped} skipped",
            pdk_list.name
        ));
        suites.push(suite);
    }

    print(out, "=== sign-off tree summary ===")?;
    for line in &summaries {
        print(out, line)?;
    }

    Ok(suites)
}

/// Resolves the active `--test_filter` expression from an explicit `--filter`
/// override or `TESTBRIDGE_TEST_ONLY`.
fn resolve_filter(explicit: Option<&str>) -> Filter {
    match explicit {
        Some(expr) => Filter::parse(expr),
        None => std::env::var("TESTBRIDGE_TEST_ONLY")
            .map(|val| Filter::parse(&val))
            .unwrap_or_default(),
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
    let command = match arguments::parse_command_os(argv) {
        Ok(command) => command,
        Err(ParseFailure::Usage(words)) => {
            return (2, format!("{PROG}: error: {words}\n").into_bytes());
        }
        Err(ParseFailure::Raised(raised)) => {
            return (1, format!("{}\n", raised.line()).into_bytes());
        }
    };

    let outputs = match undeclared_outputs() {
        Ok(outputs) => outputs,
        Err(raised) => return (1, format!("{}\n", raised.line()).into_bytes()),
    };

    match command {
        Command::Single(args) => {
            let list_bytes = match runfile(&args.global.pdk_list).and_then(|path| bytes_of(&path)) {
                Ok(bytes) => bytes,
                Err(raised) => return (1, format!("{}\n", raised.line()).into_bytes()),
            };
            let pdk_list: PdkList = match decoded_full(&list_bytes, "ledare.PdkList") {
                Ok(list) => list,
                Err(raised) => return (1, format!("{}\n", raised.line()).into_bytes()),
            };

            let filter = resolve_filter(args.global.filter.as_deref());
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
        Command::Tree(tree) => {
            let filter = resolve_filter(tree.filter.as_deref());
            let suites = match judge_tree(&tree, &filter, &outputs, out) {
                Ok(suites) => suites,
                Err(raised) => return (1, format!("{}\n", raised.line()).into_bytes()),
            };

            if let Some(xml_path) = std::env::var_os("XML_OUTPUT_FILE").filter(|v| !v.is_empty()) {
                let path = PathBuf::from(xml_path);
                if let Err(err) = junit::write_suites_xml(&suites, &path) {
                    let raised = Raised::from(report_files::os_error(&err, &path));
                    return (1, format!("{}\n", raised.line()).into_bytes());
                }
            }

            let all_ok = suites
                .iter()
                .all(|suite| suite.failures() == 0 && suite.errors() == 0);
            (if all_ok { 0 } else { 1 }, Vec::new())
        }
    }
}
