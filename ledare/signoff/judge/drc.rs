// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Judging for `CHECK_TOOL_SHAPE_DRC` entries, split by check key (`drc`,
//! `antenna`, or any other decked hazard).
//!
//! Entries sharing a single `DrcReport` reuse the loaded report, copied DRC
//! directory, KLayout checked-rules list, and `answers_reading::drc_problems`
//! run, while attributing problems, package-deck guidelines, and missing-deck
//! diagnostics to their owning check key.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

use answers_reading::{
    DRC, Known, deck_name, describe_antenna, describe_drc_rule, drc_finding, drc_problems,
};
use drc_report_rust_proto::ledare::DrcReport;
use exceptions_rust_proto::ledare::GuidelineDeclines;
use list_rust_proto::ledare::CheckEntry;
use listing::Dict;
use pdk_rust_proto::ledare::DeckRules;
use report_rust_proto::ledare::SignoffReport;
use signoff_rust_proto::ledare::PackageGuidelines;
use tests_program::files::{
    Raised, an_os_error, bytes_of, listing_failure, print, print_problems, read_report, reader,
    runfile, write_report,
};

use crate::arguments::{EntryArgs, ParsedArgs};
use crate::common::{
    CatalogueCache, EntryVerdict, answers_raised, decoded, missing_report_problem,
    opt_out_skip_reason, path_exists, to_answers_items,
};

/// Cached evaluation state for one shared `DrcReport` run.
struct LoadedDrcRun {
    report: DrcReport,
    decked: Vec<(String, DeckRules)>,
    listed: Known,
    problems_by_key: HashMap<String, Vec<String>>,
    package_guidelines: PackageGuidelines,
    has_lyrdb: bool,
}

/// Cache of loaded DRC runs keyed by `(report_rlocation, manifest_rlocation)`.
#[derive(Default)]
pub(crate) struct DrcRunCache {
    runs: HashMap<String, LoadedDrcRun>,
    written_reports: usize,
    copied_files: HashSet<String>,
}

/// Reads KLayout categories from `lyrdb`, matching `answers_tests::drc::checked_rules`.
fn checked_rules(lyrdb: &Path) -> Result<Vec<String>, Raised> {
    bytes_of(lyrdb)?;
    klayout_report::read_categories(lyrdb)
        .map_err(|why| Raised::new("xml.etree.ElementTree.ParseError", why))
}

/// Copies a DRC files tree into `dst`.
fn copytree(src: &Path, dst: &Path) -> Result<(), Raised> {
    cpython_shutil::copytree(src, dst).map_err(Raised::from)
}

/// Reads extracted `GuidelineDeclines` files, matching `answers_tests::drc::listed_declines`.
fn listed_declines(paths: &[String]) -> Result<Vec<guidelines::Decline>, Raised> {
    let mut found: Vec<guidelines::Decline> = Vec::new();
    for path in paths {
        let unread = |raised: Raised| {
            if an_os_error(&raised.class) {
                Raised::new(
                    "ValueError",
                    format!(
                        "cannot read GuidelineDeclines from {path}: {}",
                        raised.words
                    ),
                )
            } else {
                raised
            }
        };
        let resolved = runfile(path).map_err(unread)?;
        let raw = bytes_of(&resolved).map_err(unread)?;
        let message: GuidelineDeclines = decoded(&raw, "GuidelineDeclines").map_err(|e| {
            Raised::new(
                "ValueError",
                format!(
                    "corrupt GuidelineDeclines in {}: {}",
                    resolved.display(),
                    e.words
                ),
            )
        })?;
        let earlier: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
        let read = guidelines::declines(path, &message.declines, &earlier)
            .map_err(|said| Raised::new("ValueError", said))?;
        found.extend(read);
    }
    Ok(found)
}

impl DrcRunCache {
    /// Loads and evaluates a shared DRC run once per unique `report_rlocation`.
    #[allow(clippy::too_many_arguments)]
    fn load_or_get(
        &mut self,
        report_rlocation: &str,
        manifest_rlocation: &str,
        files_rlocation: Option<&str>,
        all_listed_args: &[String],
        catalogues: &mut CatalogueCache,
        outputs: &Path,
        out: &mut dyn Write,
    ) -> Result<&LoadedDrcRun, Raised> {
        if !self.runs.contains_key(report_rlocation) {
            let report: DrcReport = read_report(
                crate::common::DESCRIPTORS,
                report_rlocation,
                "DrcReport",
                |r: &DrcReport| r.cell.as_str(),
            )?;
            let (catalogue, whole) = catalogues.get(manifest_rlocation)?;
            let mut checks: Vec<&str> = vec![DRC];
            checks.extend(
                catalogue::hazards(catalogue)
                    .iter()
                    .map(|(hazard, _)| *hazard),
            );
            let listed_refs: Vec<&str> = all_listed_args.iter().map(String::as_str).collect();
            let (entries, _) =
                listing::listed(&listed_refs, &checks, &mut reader()).map_err(listing_failure)?;
            let mut listed: Known = Dict::new();
            for (key, items) in &entries.items {
                listed.set(key, to_answers_items(items));
            }

            let txtpb_name = if self.written_reports == 0 {
                "drc_report.txtpb".to_owned()
            } else {
                format!("drc_report_{}.txtpb", self.written_reports)
            };
            self.written_reports += 1;
            write_report(
                crate::common::DESCRIPTORS,
                &report,
                "DrcReport",
                &outputs.join(txtpb_name),
                out,
            )?;

            let mut has_lyrdb = false;
            let checked = if let Some(files) = files_rlocation {
                let src = runfile(files)?;
                let dst = if self.copied_files.is_empty() {
                    outputs.join("drc")
                } else {
                    outputs.join(format!("drc_{}", self.copied_files.len()))
                };
                if self.copied_files.insert(files.to_owned()) {
                    copytree(&src, &dst)?;
                }
                let lyrdb = src.join("drc.lyrdb");
                has_lyrdb = path_exists(&lyrdb)?;
                if has_lyrdb {
                    checked_rules(&lyrdb)?
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };

            let decked_owned: Vec<(String, DeckRules)> = catalogue::decked(catalogue)
                .into_iter()
                .map(|(hazard, rules)| (hazard.to_owned(), rules))
                .collect();
            let decked_refs: Vec<(&str, DeckRules)> = decked_owned
                .iter()
                .map(|(h, r)| (h.as_str(), r.clone()))
                .collect();
            let checked_refs: Vec<&str> = checked.iter().map(String::as_str).collect();
            let problems = drc_problems(&report, &decked_refs, &listed, &checked_refs)
                .map_err(answers_raised)?;
            let mut problems_by_key: HashMap<String, Vec<String>> = HashMap::new();
            for (key, list) in problems {
                problems_by_key.entry(key).or_default().extend(list);
            }

            let package_guidelines = whole
                .package_guidelines
                .as_option()
                .cloned()
                .unwrap_or_default();

            self.runs.insert(
                report_rlocation.to_owned(),
                LoadedDrcRun {
                    report,
                    decked: decked_owned,
                    listed,
                    problems_by_key,
                    package_guidelines,
                    has_lyrdb,
                },
            );
        }
        Ok(self
            .runs
            .get(report_rlocation)
            .expect("inserted loaded DRC run"))
    }
}

/// Judges one `CHECK_TOOL_SHAPE_DRC` entry (`drc`, `antenna`, or any decked
/// hazard listed by the PDK).
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge_drc_entry(
    entry: &CheckEntry,
    entry_args: Option<&EntryArgs>,
    all_args: &ParsedArgs,
    has_drc_entry_in_list: bool,
    drc_cache: &mut DrcRunCache,
    catalogues: &mut CatalogueCache,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    let key = entry.key.as_str();
    let report_rlocation = entry_args.and_then(|a| a.report.as_deref());

    // Handle missing report (may be a valid opt-out if opt_out is enabled).
    let Some(report_rlocation) = report_rlocation else {
        if let Some(ea) = entry_args
            && !ea.listed.is_empty()
        {
            let listed_refs: Vec<&str> = ea.listed.iter().map(String::as_str).collect();
            let (entries, unchecked) =
                listing::listed(&listed_refs, &[key], &mut reader()).map_err(listing_failure)?;
            if entry.opt_out
                && let Some(why) = unchecked.get(key)
            {
                let items = entries.get(key).expect("check key");
                if items.is_empty() {
                    print(out, &format!("{key}: opted out: {why}"))?;
                    return Ok(EntryVerdict::Skipped(opt_out_skip_reason(why)));
                }
                let problems: Vec<String> = items
                    .items
                    .iter()
                    .map(|(item, _)| pool_reading::unmeasured_problem(item, "", why))
                    .collect();
                print_problems(out, &format!("The {key} check fails:"), &problems)?;
                return Ok(EntryVerdict::Failed(problems));
            }
        }
        let problem = missing_report_problem(key);
        print_problems(
            out,
            &format!("The {key} check fails:"),
            std::slice::from_ref(&problem),
        )?;
        return Ok(EntryVerdict::Failed(vec![problem]));
    };

    let manifest_rlocation = entry_args
        .and_then(|a| a.pdk_manifest.as_deref())
        .or(all_args.global.pdk_manifest.as_deref())
        .ok_or_else(|| {
            Raised::new(
                "ValueError",
                format!("{key}: DRC check requires --pdk-manifest"),
            )
        })?;

    // Collect `--listed` and `--files` from every entry sharing this DRC report
    // so cross-key rule misattribution (e.g. an antenna rule listed under `drc`)
    // is caught identically to `answers_tests::drc`.
    let mut all_listed_args: Vec<String> = Vec::new();
    let mut files_rlocation: Option<&str> = entry_args.and_then(|a| a.files.as_deref());
    for ea in &all_args.entries {
        if ea.report.as_deref() == Some(report_rlocation) {
            all_listed_args.extend(ea.listed.iter().cloned());
            if files_rlocation.is_none() {
                files_rlocation = ea.files.as_deref();
            }
        }
    }

    let run = drc_cache.load_or_get(
        report_rlocation,
        manifest_rlocation,
        files_rlocation,
        &all_listed_args,
        catalogues,
        outputs,
        out,
    )?;

    let decked_refs: Vec<(&str, DeckRules)> = run
        .decked
        .iter()
        .map(|(h, r)| (h.as_str(), r.clone()))
        .collect();

    // Print this entry's rules from the shared DRC report.
    let mut entry_violations: i64 = 0;
    let mut rule_lines: Vec<(String, Vec<String>)> = Vec::new();
    for deck in &run.report.decks {
        let kind = deck_name(deck.kind.to_i32()).map_err(answers_raised)?;
        let mut named = vec![kind, deck.deck.as_str()];
        named.extend(deck.options.iter().map(String::as_str));
        let mut deck_lines = Vec::new();
        let mut deck_violations: i64 = 0;
        for rule in &deck.rules {
            let finding = drc_finding(&decked_refs, deck, rule).map_err(answers_raised)?;
            if finding.key != key {
                continue;
            }
            deck_violations += rule.violations;
            entry_violations += rule.violations;
            let said = describe_drc_rule(finding.key, finding.item, rule, &run.listed);
            deck_lines.push(format!("    {said}"));
            for violation in &deck.antennas {
                if rule.description
                    == format!("Antenna violation detected at plane {}", violation.plane)
                {
                    deck_lines.push(format!("            {}", describe_antenna(violation)));
                }
            }
        }
        if key == DRC || !deck_lines.is_empty() {
            rule_lines.push((
                format!("  {}: {deck_violations}", named.join(" ")),
                deck_lines,
            ));
        }
    }
    if key == DRC {
        print(
            out,
            &format!(
                "DRC of {} on {}: {} violation(s)",
                run.report.cell, run.report.pdk, entry_violations
            ),
        )?;
    } else {
        print(
            out,
            &format!(
                "{key} of {} on {}: {entry_violations} violation(s)",
                run.report.cell, run.report.pdk
            ),
        )?;
    }
    for (deck_header, lines) in &rule_lines {
        print(out, deck_header)?;
        for line in lines {
            print(out, line)?;
        }
    }
    if entry_violations != 0 && run.has_lyrdb {
        print(
            out,
            "Where each violation is: drc/drc.lyrdb in the test's outputs",
        )?;
    }

    let mut problems: Vec<String> = Vec::new();

    // Verify that the DRC run actually ran the deck(s) answering this key.
    if key == DRC {
        if run.report.decks.is_empty() {
            problems.push("drc: the DRC report contains no deck runs".to_owned());
        }
    } else {
        match decked_refs.iter().find(|(hazard, _)| *hazard == key) {
            None => {
                problems.push(format!(
                    "{key}: the PDK lists {key} with a DRC tool, but the PDK's catalogue does not \
                     answer {key} by a deck"
                ));
            }
            Some((_, deck_rules)) => {
                let wanted_kind = deck_rules.deck.to_i32();
                if !run
                    .report
                    .decks
                    .iter()
                    .any(|deck| deck.kind.to_i32() == wanted_kind)
                {
                    let kind_label = deck_name(wanted_kind).map_err(answers_raised)?;
                    problems.push(format!(
                        "{key}: the PDK's answer names deck {kind_label}, but the DRC report \
                         contains no run of that deck"
                    ));
                }
            }
        }
    }

    if let Some(found) = run.problems_by_key.get(key) {
        problems.extend(found.iter().cloned());
    }

    // If `drc` is not listed by this PDK, preserve any report-level count
    // integrity failure that `drc_problems` attributed to `drc`.
    if key != DRC
        && !has_drc_entry_in_list
        && let Some(drc_found) = run.problems_by_key.get(DRC)
    {
        for problem in drc_found {
            if problem.starts_with("the report counts ") {
                problems.push(problem.clone());
            }
        }
    }

    // Package-deck guidelines belong to the `drc` entry.
    if key == DRC {
        let package = &run.package_guidelines;
        let matched: Vec<&str> = package
            .matched_cuts
            .iter()
            .map(|item| item.guideline.as_str())
            .collect();
        let guideline_paths = entry_args
            .map(|a| a.listed_guidelines.as_slice())
            .unwrap_or(&[]);
        let accepted = listed_declines(guideline_paths)?;
        let mut judged = matched.clone();
        judged.extend(package.redundant_cuts.iter().map(String::as_str));
        let signoff: Option<SignoffReport> = match entry_args
            .and_then(|a| a.signoff_report.as_deref())
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(path) => Some(read_report(
                crate::common::DESCRIPTORS,
                path,
                "SignoffReport",
                |r: &SignoffReport| r.cell.as_str(),
            )?),
        };
        let pinned: Vec<guidelines::Pinned<'_>> = accepted
            .iter()
            .map(|(name, counts, _)| {
                (
                    name.as_str(),
                    counts
                        .iter()
                        .map(|(output, count)| (output.as_str(), i64::from(*count)))
                        .collect(),
                )
            })
            .collect();
        let relaxed: Vec<&str> = package.relaxed_widths.iter().map(String::as_str).collect();
        let pads: Vec<&str> = package.end_pads.iter().map(String::as_str).collect();
        problems.extend(
            guidelines::problems(
                &run.report,
                &pinned,
                guidelines::Package {
                    judged: &judged,
                    matched: &matched,
                    relaxed_widths: &relaxed,
                    end_pads: &pads,
                },
                signoff.as_ref(),
            )
            .map_err(|said| Raised::new("ValueError", said))?,
        );
    }

    let heading = if key == DRC {
        "The DRC check fails:".to_owned()
    } else {
        format!("The {key} check fails:")
    };
    print_problems(out, &heading, &problems)?;

    if problems.is_empty() {
        Ok(EntryVerdict::Passed)
    } else {
        Ok(EntryVerdict::Failed(problems))
    }
}
