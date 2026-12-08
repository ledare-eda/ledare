// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Judging for `CHECK_TOOL_SHAPE_DRC` entries, split by check key (`drc`,
//! `antenna`, or any other decked hazard), sharing report loading, rule
//! printing, and guideline evaluation with `answers_program::drc`.
//!
//! Entries sharing a single `DrcReport` reuse the loaded report, copied DRC
//! directory, KLayout checked-rules list, the run's required `--decks`
//! (`drc.Decks`) deck verification, its judge configuration (`--config`,
//! `ledare.DrcJudgeConfig`: which of a deck's rules report which hazard, and
//! the package's guidelines that Ledare's checks judge), and
//! `answers_reading::drc_problems` run, while attributing problems,
//! package-deck guidelines, and missing/mismatched deck diagnostics to their
//! owning check key.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

use answers_program::drc::{
    answers_raised, checked_rules, copytree, drc_guideline_problems_with_inheritance, exists,
    known_from, print_drc_rules, read_drc_report, read_judge, write_drc_report,
};
use answers_reading::{DRC, Known, deck_name, drc_problems};
use decks_rust_proto::drc::{
    Deck as ConfiguredDeck, Decks as ConfiguredDecks, deck::Runner, klayout_drc::Source,
};
use drc_report_rust_proto::ledare::DrcReport;
use guidelines::{GuidelineChildBaseline, GuidelineInheritanceInputs};
use list_rust_proto::ledare::CheckEntry;
use pdk_rust_proto::ledare::DeckRules;
use signoff_rust_proto::ledare::PackageGuidelines;
use tests_program::files::{Raised, bytes_of, print, print_problems, runfile};

use crate::arguments::{EntryArgs, ParsedArgs};
use crate::common::{
    DescriptorCache, EntryVerdict, check_pdk, decoded_full, missing_report_problem,
};
use crate::signoff::SignoffRunCache;

/// Cached evaluation state for one shared `DrcReport` run.
struct LoadedDrcRun {
    report: DrcReport,
    decked: Vec<(String, DeckRules)>,
    listed: Known,
    problems_by_key: HashMap<String, Vec<String>>,
    config_reported: HashSet<(String, i32)>,
    config_failed_keys: HashSet<String>,
    package_guidelines: PackageGuidelines,
    has_g13_rules: bool,
    has_lyrdb: bool,
}

/// Cache of loaded DRC runs keyed by `(report_rlocation, manifest_rlocation)`
/// and direct children's standalone `DrcReport`s keyed by rlocation.
#[derive(Default)]
pub(crate) struct DrcRunCache {
    runs: HashMap<(String, String), LoadedDrcRun>,
    child_reports: HashMap<String, DrcReport>,
    written_reports: usize,
    copied_files: HashSet<String>,
    /// The runs, by the same key, of which an entry has been judged, so
    /// that a run's count integrity failure is reported on its first.
    count_judged: HashSet<(String, String)>,
}

/// How `drc_problems` begins a report-level count integrity failure.
const COUNT_PROBLEM: &str = "the report counts ";

/// Maps a configured `drc.Deck.id` (or `DeckRules.id`) to `DrcDeck.Deck` kind,
/// matching `ledare/toolbox/drc/adapter.rs`.
fn deck_kind(id: &str) -> Result<i32, Raised> {
    signoff_configs::deck_kind(id)
        .ok_or_else(|| Raised::new("ValueError", format!("unknown DRC deck id: {id}")))
}

/// Maps a configured `drc.Deck` runner to the `(deck_name, options)` recorded
/// on `DrcDeck` by `ledare/signoff/drc/adapter.rs`.
fn expected_deck_identity(deck: &ConfiguredDeck) -> Result<(String, Vec<String>), Raised> {
    match deck.runner.as_ref() {
        Some(Runner::MagicDrc(magic)) => Ok((magic.style.clone(), Vec::new())),
        Some(Runner::MagicAntenna(antenna)) => Ok((
            "antennacheck".to_owned(),
            vec![format!("style={}", antenna.style)],
        )),
        Some(Runner::KlayoutDrc(klayout)) => {
            let path = match klayout.source.as_ref() {
                Some(Source::Deck(p)) => p.as_str(),
                Some(Source::PackageDeck(p)) => p.as_str(),
                None => "",
            };
            let name = Path::new(path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_owned();
            let options = klayout
                .variables
                .iter()
                .map(|v| format!("{}={}", v.name, v.value))
                .collect();
            Ok((name, options))
        }
        None => Err(Raised::new(
            "ValueError",
            format!("unknown DRC runner for {}", deck.id),
        )),
    }
}

/// Result of validating configured `drc.Decks` against `DrcReport.decks`.
struct ConfiguredDeckCheck {
    by_key: HashMap<String, Vec<String>>,
    reported: HashSet<(String, i32)>,
}

/// Validates every non-`"guidelines"` deck of the run's `decks_path`
/// (`drc.Decks`) against `report.decks`, requiring at least one
/// non-guideline deck and matching `decks.pdk` against `expected_pdk`.
fn validate_configured_decks(
    report: &DrcReport,
    expected_pdk: &str,
    decked: &[(&str, DeckRules)],
    decks_path: &str,
) -> Result<ConfiguredDeckCheck, Raised> {
    let mut by_key: HashMap<String, Vec<String>> = HashMap::new();
    let mut reported: HashSet<(String, i32)> = HashSet::new();
    let mut non_guideline_decks: usize = 0;

    {
        let path = decks_path;
        let resolved = runfile(path)?;
        let raw = bytes_of(&resolved)?;
        let decks: ConfiguredDecks = decoded_full(&raw, "drc.Decks")?;
        check_pdk(expected_pdk, &decks.pdk, &format!("DRC decks {path}"))?;
        for configured in &decks.decks {
            if configured.id == "guidelines" {
                continue;
            }
            non_guideline_decks += 1;
            let expected_kind = deck_kind(&configured.id)?;
            let (expected_name, expected_options) = expected_deck_identity(configured)?;
            let exact_match = report.decks.iter().any(|d| {
                d.kind.to_i32() == expected_kind
                    && d.deck == expected_name
                    && d.options == expected_options
            });
            if exact_match {
                continue;
            }

            let kind_label = deck_name(expected_kind).map_err(answers_raised)?;
            let same_kind: Vec<_> = report
                .decks
                .iter()
                .filter(|d| d.kind.to_i32() == expected_kind)
                .collect();
            let detail = if let Some(same_name) = same_kind.iter().find(|d| d.deck == expected_name)
            {
                format!(
                    "configured deck {kind_label} {expected_name} ran with options [{}], \
                     expected [{}]",
                    same_name.options.join(", "),
                    expected_options.join(", "),
                )
            } else if !same_kind.is_empty() {
                let ran: Vec<&str> = same_kind.iter().map(|d| d.deck.as_str()).collect();
                format!(
                    "configured deck {kind_label} {expected_name} did not run \
                     (report ran {})",
                    ran.join(", "),
                )
            } else {
                format!(
                    "configured deck {kind_label} {expected_name} is missing from the DRC report"
                )
            };

            let mut affected: Vec<&str> = Vec::new();
            if !signoff_configs::WHOLE.contains(&expected_kind) {
                affected.push(DRC);
            }
            for (hazard, rules) in decked {
                if rules.id == configured.id && !affected.contains(hazard) {
                    affected.push(*hazard);
                }
            }
            for key in affected {
                by_key
                    .entry(key.to_owned())
                    .or_default()
                    .push(format!("{key}: {detail}"));
                reported.insert((key.to_owned(), expected_kind));
            }
        }
    }

    if non_guideline_decks == 0 {
        return Err(Raised::new(
            "ValueError",
            "DRC --decks specifies no non-guideline decks",
        ));
    }

    Ok(ConfiguredDeckCheck { by_key, reported })
}

impl DrcRunCache {
    /// Validates the entry's manifest against `expected_pdk`, then loads and
    /// evaluates a shared DRC run once per unique `(report_rlocation, manifest_rlocation)`.
    #[allow(clippy::too_many_arguments)]
    fn ensure_loaded(
        &mut self,
        expected_pdk: &str,
        report_rlocation: &str,
        manifest_rlocation: &str,
        files_rlocation: Option<&str>,
        all_listed_args: &[String],
        run_keys: &[String],
        decks_path: &str,
        judge_path: Option<&str>,
        descriptors: &mut DescriptorCache,
        outputs: &Path,
        out: &mut dyn Write,
    ) -> Result<(String, String), Raised> {
        // Validate every selected entry's manifest before reusing any cached run.
        descriptors.get_for_pdk(manifest_rlocation, expected_pdk)?;
        let cache_key = (report_rlocation.to_owned(), manifest_rlocation.to_owned());
        if !self.runs.contains_key(&cache_key) {
            let report = read_drc_report(report_rlocation)?;
            check_pdk(
                expected_pdk,
                &report.pdk,
                &format!("DRC report {report_rlocation}"),
            )?;
            let has_g13_rules = descriptors
                .get_for_pdk(manifest_rlocation, expected_pdk)?
                .has_g13_rules;
            let judge = read_judge(judge_path)?;
            // What a block may list under the run's keys: `drc`'s, each
            // hazard's that the judge configuration answers by a deck, and
            // each other key of the run's entries.
            let mut checks: Vec<&str> = vec![DRC];
            for key in signoff_configs::decked(&judge)
                .into_iter()
                .map(|(hazard, _)| hazard)
                .chain(run_keys.iter().map(String::as_str))
            {
                if !checks.contains(&key) {
                    checks.push(key);
                }
            }
            let listed_refs: Vec<&str> = all_listed_args.iter().map(String::as_str).collect();
            let listed = known_from(&listed_refs, &checks)?;

            let txtpb_name = if self.written_reports == 0 {
                "drc_report.txtpb".to_owned()
            } else {
                format!("drc_report_{}.txtpb", self.written_reports)
            };
            self.written_reports += 1;
            write_drc_report(&report, &outputs.join(txtpb_name), out)?;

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
                has_lyrdb = exists(&lyrdb)?;
                if has_lyrdb {
                    checked_rules(&lyrdb)?
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };

            let decked_owned: Vec<(String, DeckRules)> = signoff_configs::decked(&judge)
                .into_iter()
                .map(|(hazard, rules)| (hazard.to_owned(), rules))
                .collect();
            let decked_refs: Vec<(&str, DeckRules)> = decked_owned
                .iter()
                .map(|(h, r)| (h.as_str(), r.clone()))
                .collect();
            let checked_refs: Vec<&str> = checked.iter().map(String::as_str).collect();
            let ConfiguredDeckCheck {
                by_key: config_problems,
                reported: config_reported,
            } = validate_configured_decks(&report, expected_pdk, &decked_refs, decks_path)?;
            let config_failed_keys: HashSet<String> = config_problems.keys().cloned().collect();

            let mut problems_by_key = config_problems;
            let problems = drc_problems(&report, &decked_refs, &listed, &checked_refs)
                .map_err(answers_raised)?;
            for (key, list) in problems {
                problems_by_key.entry(key).or_default().extend(list);
            }

            let package_guidelines = judge
                .package_guidelines
                .as_option()
                .cloned()
                .unwrap_or_default();

            self.runs.insert(
                cache_key.clone(),
                LoadedDrcRun {
                    report,
                    decked: decked_owned,
                    listed,
                    problems_by_key,
                    config_reported,
                    config_failed_keys,
                    package_guidelines,
                    has_g13_rules,
                    has_lyrdb,
                },
            );
        }
        Ok(cache_key)
    }

    fn ensure_child_report(
        &mut self,
        expected_pdk: &str,
        report_rlocation: &str,
    ) -> Result<(), Raised> {
        if !self.child_reports.contains_key(report_rlocation) {
            let report = read_drc_report(report_rlocation)?;
            check_pdk(
                expected_pdk,
                &report.pdk,
                &format!("child DRC report {report_rlocation}"),
            )?;
            self.child_reports
                .insert(report_rlocation.to_owned(), report);
        }
        Ok(())
    }

    fn cached_child_report(&self, report_rlocation: &str) -> Option<&DrcReport> {
        self.child_reports.get(report_rlocation)
    }
}

/// Judges one `CHECK_TOOL_SHAPE_DRC` entry (`drc`, `antenna`, or any decked
/// hazard listed by the PDK).
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge_drc_entry(
    expected_pdk: &str,
    entry: &CheckEntry,
    entry_args: Option<&EntryArgs>,
    all_args: &ParsedArgs,
    drc_cache: &mut DrcRunCache,
    signoff_cache: &mut SignoffRunCache,
    descriptors: &mut DescriptorCache,
    outputs: &Path,
    out: &mut dyn Write,
) -> Result<EntryVerdict, Raised> {
    let key = entry.key.as_str();
    if let Some(ea) = entry_args
        && (!ea.estimates.is_empty() || !ea.owns_estimate.is_empty())
    {
        return Err(Raised::new(
            "ValueError",
            format!("{key}: DRC check does not take --estimates or --owns-estimate"),
        ));
    }
    if key != DRC
        && let Some(ea) = entry_args
        && !ea.child_signoff_reports.is_empty()
    {
        return Err(Raised::new(
            "ValueError",
            format!("{key}: only `drc` takes --child-signoff-report"),
        ));
    }

    let Some(report_rlocation) = entry_args.and_then(|a| a.report.as_deref()) else {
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

    // Collect `--listed`, `--files`, `--decks` and `--config` across every
    // entry sharing this DRC report so cross-key rule misattribution and deck
    // completeness are checked once per shared run.
    let mut all_listed_args: Vec<String> = Vec::new();
    let mut run_keys: Vec<String> = Vec::new();
    let mut all_config_args: Vec<String> = Vec::new();
    let mut decks_rlocation: Option<&str> = None;
    let mut files_rlocation: Option<&str> = entry_args.and_then(|a| a.files.as_deref());
    for ea in &all_args.entries {
        if ea.report.as_deref() == Some(report_rlocation) {
            all_listed_args.extend(ea.listed.iter().cloned());
            run_keys.push(ea.key.clone());
            for cfg in &ea.config {
                if !all_config_args.contains(cfg) {
                    all_config_args.push(cfg.clone());
                }
            }
            if decks_rlocation.is_none() {
                decks_rlocation = ea.decks.as_deref();
            }
            if files_rlocation.is_none() {
                files_rlocation = ea.files.as_deref();
            }
        }
    }
    let Some(decks_rlocation) = decks_rlocation else {
        return Err(Raised::new(
            "ValueError",
            format!("{key}: DRC check requires --decks (drc.Decks)"),
        ));
    };
    if all_config_args.len() > 1 {
        return Err(Raised::new(
            "ValueError",
            format!(
                "{key}: a DRC run has one judge configuration (ledare.DrcJudgeConfig), got {}",
                all_config_args.join(", ")
            ),
        ));
    }

    // Pre-populate cached child DRC reports before borrowing `run` from
    // `drc_cache` so package-deck guideline inheritance can borrow both
    // `run.report` and `drc_cache.child_reports` immutably.
    if key == DRC
        && !all_args.global.circuit_only
        && let Some(ea) = entry_args
    {
        for cr in &ea.child_reports {
            drc_cache.ensure_child_report(expected_pdk, &cr.path)?;
        }
    }

    let first_of_run = drc_cache
        .count_judged
        .insert((report_rlocation.to_owned(), manifest_rlocation.to_owned()));
    let cache_key = drc_cache.ensure_loaded(
        expected_pdk,
        report_rlocation,
        manifest_rlocation,
        files_rlocation,
        &all_listed_args,
        &run_keys,
        decks_rlocation,
        all_config_args.first().map(String::as_str),
        descriptors,
        outputs,
        out,
    )?;
    let run = drc_cache
        .runs
        .get(&cache_key)
        .expect("inserted loaded DRC run");

    let decked_refs: Vec<(&str, DeckRules)> = run
        .decked
        .iter()
        .map(|(h, r)| (h.as_str(), r.clone()))
        .collect();
    print_drc_rules(
        &run.report,
        &decked_refs,
        &run.listed,
        Some(key),
        run.has_lyrdb,
        out,
    )?;

    let mut problems: Vec<String> = Vec::new();

    if key == DRC {
        if run.report.decks.is_empty() && !run.config_failed_keys.contains(DRC) {
            problems.push("drc: the DRC report contains no deck runs".to_owned());
        }
    } else {
        match decked_refs.iter().find(|(hazard, _)| *hazard == key) {
            None => {
                problems.push(format!(
                    "{key}: the PDK lists {key} with a DRC tool, but the tool's judge \
                     configuration does not answer {key} by a deck"
                ));
            }
            Some((_, deck_rules)) => {
                let wanted_kind = deck_kind(&deck_rules.id)?;
                if !run
                    .report
                    .decks
                    .iter()
                    .any(|deck| deck.kind.to_i32() == wanted_kind)
                    && !run.config_reported.contains(&(key.to_owned(), wanted_kind))
                {
                    let kind_label = deck_name(wanted_kind).map_err(answers_raised)?;
                    problems.push(format!(
                        "{key}: the judge configuration names deck {kind_label}, but the DRC \
                         report contains no run of that deck"
                    ));
                }
            }
        }
    }

    // A report-level count integrity failure (`drc_problems` attributes it
    // to `drc`) is the run's, not one key's: it is reported once, on the
    // first of the run's entries that this invocation judges, whatever else
    // the PDK lists. So a run that answers `drc` and `antenna` reports it
    // once, and a filter that selects `antenna` alone still catches it.
    let is_count = |problem: &&String| problem.starts_with(COUNT_PROBLEM);
    if let Some(found) = run.problems_by_key.get(key) {
        problems.extend(found.iter().filter(|p| !is_count(p)).cloned());
    }
    if first_of_run && let Some(drc_found) = run.problems_by_key.get(DRC) {
        problems.extend(drc_found.iter().filter(is_count).cloned());
    }

    // Package-deck guidelines and G13 belong to the `drc` entry.
    if key == DRC {
        let guideline_refs: Vec<&str> = entry_args
            .map(|a| a.listed_guidelines.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let signoff_report = entry_args
            .and_then(|a| a.signoff_report.as_deref())
            .filter(|s| !s.is_empty());
        if let Some(path) = signoff_report {
            signoff_cache.load_tested_signoff_report(expected_pdk, path)?;
        }
        if !all_args.global.circuit_only {
            if let Some(self_path) = all_args.global.self_inputs.as_deref() {
                signoff_cache.ensure_effective_inputs(self_path)?;
            }
            for ci in &all_args.global.child_inputs {
                signoff_cache.ensure_effective_inputs(&ci.path)?;
            }
            if let Some(ea) = entry_args {
                for csr in &ea.child_signoff_reports {
                    signoff_cache.ensure_child_report(expected_pdk, &csr.path)?;
                }
            }
        }
        let parent_signoff = signoff_report.and_then(|p| signoff_cache.cached_signoff_report(p));
        let inheritance = if !all_args.global.circuit_only {
            let child_drc_args = entry_args
                .map(|a| a.child_reports.as_slice())
                .unwrap_or(&[]);
            let child_so_args = entry_args
                .map(|a| a.child_signoff_reports.as_slice())
                .unwrap_or(&[]);
            let children: Vec<GuidelineChildBaseline<'_>> = all_args
                .global
                .child_inputs
                .iter()
                .filter_map(|ci| {
                    let inputs = signoff_cache.cached_effective_inputs(&ci.path)?;
                    let drc = child_drc_args
                        .iter()
                        .find(|cr| cr.field == ci.field)
                        .and_then(|cr| drc_cache.cached_child_report(&cr.path));
                    let signoff = child_so_args
                        .iter()
                        .find(|csr| csr.field == ci.field)
                        .and_then(|csr| signoff_cache.cached_child_report(&csr.path));
                    Some(GuidelineChildBaseline {
                        field: ci.field.as_str(),
                        target: ci.target.as_str(),
                        inputs,
                        drc,
                        signoff,
                    })
                })
                .collect();
            GuidelineInheritanceInputs {
                self_inputs: all_args
                    .global
                    .self_inputs
                    .as_deref()
                    .and_then(|p| signoff_cache.cached_effective_inputs(p)),
                children,
            }
        } else {
            GuidelineInheritanceInputs::default()
        };
        let needs_g13_signoff = run.has_g13_rules
            || !run.package_guidelines.relaxed_widths.is_empty()
            || !run.package_guidelines.end_pads.is_empty();
        let guideline_outcome = drc_guideline_problems_with_inheritance(
            &run.report,
            &run.package_guidelines,
            &guideline_refs,
            parent_signoff,
            &inheritance,
        )?;
        for child in &guideline_outcome.inheritance.all_inherited_children {
            let what = if child.count == 1 {
                "finding"
            } else {
                "findings"
            };
            print(
                out,
                &format!(
                    "  {DRC}: takes `{}` ({}) as its own sign-off judges it ({} {what} inherited)",
                    child.target,
                    child.instances.join(", "),
                    child.count
                ),
            )?;
        }
        let missing_g13_report = "G13: the geometric sign-off it needs has no report";
        if signoff_report.is_none()
            && needs_g13_signoff
            && !guideline_outcome
                .problems
                .iter()
                .any(|p| p == missing_g13_report)
        {
            problems.push(missing_g13_report.to_owned());
        }
        problems.extend(guideline_outcome.problems);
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
