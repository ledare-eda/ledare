// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Semantic validation and deterministic extraction for block exceptions files.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use exceptions_rust_proto::ledare::{
    CheckExceptions, EffectiveEstimateOverride, EffectiveInputs, EffectiveTransientFigure,
    EstimateReasons, Exceptions, ExtractedEstimateDecline, ExtractedEstimateFigure,
    ExtractedEstimateOverride, ExtractedGuideline, ExtractedItem, ExtractedTransientFigure,
    GuidelineDeclines, GuidelineOutput, TakenEstimate, TakenEstimates, TransientFigures,
    exception_entry,
};
use list_rust_proto::ledare::{
    CheckBasis, EstimateEntry, EstimateFills, PdkList, check_entry::Kind as CheckKind,
};

use crate::items::{ItemValidator, builtin_item_validator, counted_noun, py_trim};
use crate::textproto::{
    Located, ParsedDouble, ParsedEntry, ParsedEstimateDecline, ParsedEstimateFigure,
    ParsedEstimateOverride, ParsedFile, ParsedItem, ParsedOutput, ParsedTransientFigure,
    ParsedUnchecked, Subject, parse_exceptions,
};

const MAX_EXACT_DOUBLE_INT: u64 = 1u64 << 53;

/// The matching rule that the PDK's matched sizes are a guideline of, where
/// its sign-off file says so: the non-minimum size, GF180MCU's MP.9.
const NON_MINIMUM: &str =
    match_properties::geometry(circuit_rust_proto::ledare::match_group::Geometry::NON_MINIMUM_SIZE)
        .word;

/// One or more syntax or semantic problems in an exceptions file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExceptionsError {
    pub problems: Vec<String>,
}

impl ExceptionsError {
    pub fn new(problems: Vec<String>) -> Self {
        Self { problems }
    }
}

impl fmt::Display for ExceptionsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.problems.join("\n"))
    }
}

impl std::error::Error for ExceptionsError {}

/// Build-level facts about one target that reads an exceptions file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetSpec {
    pub processes: Vec<String>,
    pub layout: bool,
    pub spec: bool,
    /// Per-process check lists for this reader (`PdkList` + Ledare's
    /// invariants), overriding `ValidationContext::pdk_checks` when `Some`.
    pub pdk_checks: Option<BTreeMap<String, PdkChecks>>,
    /// Per-process estimates that this reader's PDKs have (`PdkList.estimates`),
    /// overriding `ValidationContext::estimates` when `Some`.
    pub pdk_estimates: Option<BTreeMap<String, BTreeMap<String, EstimateSpec>>>,
}

impl TargetSpec {
    pub fn new(processes: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        Self {
            processes: processes
                .into_iter()
                .map(|p| p.as_ref().to_string())
                .collect(),
            layout: true,
            spec: true,
            pdk_checks: None,
            pdk_estimates: None,
        }
    }
}

/// Ledare's own invariant checks, which no PDK's list declares.
/// Each tuple is `(key, figure, layout, opt_out, spec, unfinished)`.
pub const INVARIANT_CHECKS: [(&str, bool, bool, bool, bool, bool); 4] = [
    ("drops", false, true, true, false, false),
    ("matching", false, true, false, false, false),
    ("postlayout", false, true, false, true, true),
    ("symmetry", false, true, false, false, false),
];

/// Returns Ledare's invariant checks as a map from key to `CheckSpec`.
pub fn invariant_checks() -> BTreeMap<String, CheckSpec> {
    INVARIANT_CHECKS
        .iter()
        .map(|&(key, figure, layout, opt_out, spec, unfinished)| {
            (
                key.to_string(),
                CheckSpec {
                    figure,
                    layout,
                    opt_out,
                    spec,
                    unfinished,
                    opt_out_follows: None,
                    circuit: false,
                },
            )
        })
        .collect()
}

/// Whether a check item's published basis on a PDK is a foundry rule or a
/// guideline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckBasisSpec {
    Rule,
    Guideline,
}

/// How a check key is known on one `(reader, pdk)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdkCheckEntry {
    /// Implemented check (a `PdkList` entry with `kind = Tool`, or one of
    /// Ledare's invariants).
    Implemented {
        spec: CheckSpec,
        basis: CheckBasisSpec,
        /// Per-item basis overrides (`CheckEntry.item_basis`).
        item_basis: BTreeMap<String, CheckBasisSpec>,
    },
    /// Unimplemented check (`PdkList` entry with `kind = Unimplemented`).
    Unimplemented { reason: String },
    /// Spec-held guideline (`PdkList` entry with `kind = SpecHeld`).
    SpecHeld { source: String },
}

/// Validated checks, pool opt-out keys, and matching-rule classifications for
/// one `(reader, pdk)`, built from its `ledare.PdkList` plus Ledare's
/// invariants.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PdkChecks {
    /// Ledare's invariants plus every entry in `PdkList.checks`.
    pub entries: BTreeMap<String, PdkCheckEntry>,
    /// Standalone opt-out keys declared on `PdkList.pools` (for example
    /// `electromigration` on a PDK listing the electromigration pool without
    /// the electromigration check).
    pub pool_opt_outs: BTreeSet<String>,
    /// Of `pool_opt_outs`, the keys of the pools that a check with a
    /// circuit's mode reads (`CheckSpec::circuit`), which a target without a
    /// layout simulates from its schematic's circuit for its circuit-only
    /// sign-off, so that its opt-out is a target's without a layout too.
    pub circuit_pool_opt_outs: BTreeSet<String>,
    /// Matching rule names whose published basis is a guideline on this PDK
    /// (`PdkList.guideline_matching_rules`).
    pub guideline_matching_rules: BTreeSet<String>,
}

fn convert_basis(raw: buffa::EnumValue<CheckBasis>, key: &str) -> Result<CheckBasisSpec, String> {
    match raw.as_known() {
        Some(CheckBasis::CHECK_BASIS_RULE) => Ok(CheckBasisSpec::Rule),
        Some(CheckBasis::CHECK_BASIS_GUIDELINE) => Ok(CheckBasisSpec::Guideline),
        _ => Err(format!("check {key:?} has unspecified basis")),
    }
}

impl PdkChecks {
    /// Returns a `PdkChecks` containing only Ledare's four invariants.
    pub fn with_invariants() -> Self {
        let entries = invariant_checks()
            .into_iter()
            .map(|(key, spec)| {
                (
                    key,
                    PdkCheckEntry::Implemented {
                        spec,
                        basis: CheckBasisSpec::Rule,
                        item_basis: BTreeMap::new(),
                    },
                )
            })
            .collect();
        Self {
            entries,
            pool_opt_outs: BTreeSet::new(),
            circuit_pool_opt_outs: BTreeSet::new(),
            guideline_matching_rules: BTreeSet::new(),
        }
    }

    /// Builds `PdkChecks` from a compiled `ledare.PdkList`, adding Ledare's
    /// invariants and checking internal consistency (`opt_out_follows`,
    /// duplicates, invariant collisions).
    pub fn from_pdk_list(list: &PdkList) -> Result<Self, String> {
        let mut checks = Self::with_invariants();
        let invariant_keys: BTreeSet<&str> = INVARIANT_CHECKS.iter().map(|&(k, ..)| k).collect();

        for pool in &list.pools {
            if pool.opt_out_key.is_empty() {
                continue;
            }
            if invariant_keys.contains(pool.opt_out_key.as_str()) {
                return Err(format!(
                    "pool opt_out_key {} collides with a Ledare invariant",
                    py_repr(&pool.opt_out_key)
                ));
            }
            if !checks.pool_opt_outs.insert(pool.opt_out_key.clone()) {
                return Err(format!(
                    "duplicate pool opt_out_key {}",
                    py_repr(&pool.opt_out_key)
                ));
            }
        }

        for entry in &list.checks {
            if entry.key.is_empty() {
                return Err("PdkList contains a check with an empty key".to_string());
            }
            if invariant_keys.contains(entry.key.as_str()) {
                return Err(format!(
                    "PdkList check {} collides with a Ledare invariant",
                    py_repr(&entry.key)
                ));
            }
            if checks.entries.contains_key(&entry.key) {
                return Err(format!(
                    "PdkList lists check {} more than once",
                    py_repr(&entry.key)
                ));
            }
            let converted = match entry.kind.as_ref() {
                Some(CheckKind::Tool(tool)) => {
                    let basis = convert_basis(entry.basis, &entry.key)?;
                    let mut item_basis = BTreeMap::new();
                    for (item_name, raw_basis) in &entry.item_basis {
                        item_basis
                            .insert(item_name.clone(), convert_basis(*raw_basis, &entry.key)?);
                    }
                    PdkCheckEntry::Implemented {
                        spec: CheckSpec {
                            figure: entry.shortfall_uses_figure,
                            layout: entry.reads_layout,
                            opt_out: entry.opt_out,
                            spec: entry.reads_spec,
                            unfinished: entry.unfinished,
                            opt_out_follows: (!entry.opt_out_follows.is_empty())
                                .then(|| entry.opt_out_follows.clone()),
                            // Run of a circuit alone where both the entry
                            // and its tool say so, as the circuit-only
                            // sign-off runs it (signoff_reports.bzl,
                            // `signoff_runs`).
                            circuit: entry.circuit_mode && tool.circuit_mode,
                        },
                        basis,
                        item_basis,
                    }
                }
                Some(CheckKind::Unimplemented(unimpl)) => PdkCheckEntry::Unimplemented {
                    reason: unimpl.reason.clone(),
                },
                Some(CheckKind::SpecHeld(sh)) => PdkCheckEntry::SpecHeld {
                    source: sh.source.clone(),
                },
                None => {
                    return Err(format!(
                        "PdkList check {} has no kind (tool, unimplemented, or spec_held)",
                        py_repr(&entry.key)
                    ));
                }
            };
            checks.entries.insert(entry.key.clone(), converted);
        }

        // The opt-outs of the pools that a check with a circuit's mode reads,
        // which a target without a layout simulates from its schematic's
        // circuit for its circuit-only sign-off.
        for entry in &list.checks {
            let Some(CheckKind::Tool(tool)) = entry.kind.as_ref() else {
                continue;
            };
            if !(entry.circuit_mode && tool.circuit_mode) {
                continue;
            }
            for kind in &tool.reads_pools {
                for pool in &list.pools {
                    if pool.kind == *kind && !pool.opt_out_key.is_empty() {
                        checks
                            .circuit_pool_opt_outs
                            .insert(pool.opt_out_key.clone());
                    }
                }
            }
        }

        for rule_name in &list.guideline_matching_rules {
            // A stale name would match no rule that the report names, and
            // would quietly put the PDK's guideline among the rules.
            if let Some(problem) = match_properties::matching_rule_problem(rule_name) {
                return Err(format!("PdkList guideline_matching_rules {problem}"));
            }
            checks.guideline_matching_rules.insert(rule_name.clone());
        }

        checks.validate_opt_out_follows()?;
        Ok(checks)
    }

    /// Whether only a target with a layout simulates the pool whose opt-out
    /// is `key`: one that no check with a circuit's mode reads, which a
    /// target without a layout's circuit-only sign-off would run.
    pub fn pool_needs_layout(&self, key: &str) -> bool {
        !self.circuit_pool_opt_outs.contains(key)
    }

    /// Checks that every `opt_out_follows` on an implemented entry has
    /// `opt_out = true`, does not follow itself or share a pool's
    /// `opt_out_key`, and points to either a declared pool's `opt_out_key`
    /// or an implemented check with its own opt-out.
    pub fn validate_opt_out_follows(&self) -> Result<(), String> {
        for (name, entry) in &self.entries {
            let PdkCheckEntry::Implemented { spec, .. } = entry else {
                continue;
            };
            let Some(followed) = &spec.opt_out_follows else {
                continue;
            };
            if self.pool_opt_outs.contains(name) {
                return Err(format!(
                    "check {name} is a pool's opt_out_key and may not set opt_out_follows ({followed})"
                ));
            }
            if !spec.opt_out {
                return Err(format!(
                    "check {name} follows {followed}'s opt-out, but has no opt_out"
                ));
            }
            if followed == name {
                return Err(format!("check {name} may not follow its own opt-out"));
            }
            if self.is_own_opt_out(followed).is_none() {
                if self.entries.contains_key(followed) {
                    return Err(format!(
                        "check {name} follows {followed}'s opt-out, which isn't an opt-out of its own"
                    ));
                }
                return Err(format!(
                    "check {name} follows {followed}'s opt-out, which no check or pool names"
                ));
            }
        }
        Ok(())
    }

    /// Returns the `CheckSpec` for `check` if it is implemented on this PDK.
    pub fn implemented(&self, check: &str) -> Option<&CheckSpec> {
        match self.entries.get(check) {
            Some(PdkCheckEntry::Implemented { spec, .. }) => Some(spec),
            _ => None,
        }
    }

    /// Iterates over `(key, spec)` for every implemented check on this PDK.
    pub fn implemented_entries(&self) -> impl Iterator<Item = (&str, &CheckSpec)> {
        self.entries.iter().filter_map(|(k, v)| match v {
            PdkCheckEntry::Implemented { spec, .. } => Some((k.as_str(), spec)),
            _ => None,
        })
    }

    /// Whether `check` can be named directly in `unchecked` on this PDK,
    /// returning `Some((requires_layout, requires_spec))`.
    ///
    /// Matches Starlark's `ledare_pdk` validation: a pool's `opt_out_key` is a
    /// valid own opt-out target whether or not an implemented check of the same
    /// name sets `opt_out = True`.
    pub fn is_own_opt_out(&self, check: &str) -> Option<(bool, bool)> {
        let is_pool = self.pool_opt_outs.contains(check);
        match self.entries.get(check) {
            Some(PdkCheckEntry::Implemented { spec, .. })
                if (is_pool || spec.opt_out) && spec.opt_out_follows.is_none() =>
            {
                Some((
                    if is_pool {
                        self.pool_needs_layout(check)
                    } else {
                        spec.needs_layout()
                    },
                    spec.spec,
                ))
            }
            Some(_) => None,
            None if is_pool => Some((self.pool_needs_layout(check), false)),
            None => None,
        }
    }

    /// Whether `item` of implemented check `check` belongs in
    /// `guideline_decline` on this PDK.
    pub fn is_guideline_item(&self, check: &str, item: &str) -> bool {
        if check == "matching" {
            let rule = item.rsplit_once(": ").map_or(item, |(_, after)| after);
            return rule == NON_MINIMUM || self.guideline_matching_rules.contains(rule);
        }
        match self.entries.get(check) {
            Some(PdkCheckEntry::Implemented {
                basis, item_basis, ..
            }) => item_basis.get(item).copied().unwrap_or(*basis) == CheckBasisSpec::Guideline,
            _ => false,
        }
    }
}

/// Flags for one implemented check key (from a PDK's `PdkList` or Ledare's
/// invariants).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckSpec {
    pub figure: bool,
    pub layout: bool,
    pub opt_out: bool,
    pub spec: bool,
    pub unfinished: bool,
    /// The check whose `unchecked` entry is this check's opt-out too
    /// (`opt_out_follows`), whose reason the extraction gives this check's
    /// file, and which refuses an entry of this check's own; None where its
    /// opt-out, if any, is its own.
    pub opt_out_follows: Option<String>,
    /// Whether the check runs on a circuit alone (its entry's and its
    /// tool's `circuit_mode`), as the circuit-only sign-off of a target
    /// without a layout runs it, of the circuit from its schematic.
    pub circuit: bool,
}

impl CheckSpec {
    /// Whether only a target with a layout runs the check: one that reads a
    /// layout, and no circuit alone, which a target without a layout's
    /// circuit-only sign-off would run.
    pub fn needs_layout(&self) -> bool {
        self.layout && !self.circuit
    }

    /// The check whose `unchecked` entry says that `check`, whose flags
    /// these are, has nothing to read: the one that it follows, or itself.
    fn opt_out_of<'s>(&'s self, check: &'s str) -> &'s str {
        self.opt_out_follows.as_deref().unwrap_or(check)
    }
}

/// The kinds of estimates that a simulation or an answers' compile reads,
/// each a file of the extraction per process (`TakenEstimates`): a mismatch
/// that a spec check's samples deal, a finger's stress that its extracted
/// fingers take, and a column that the pool's planning reads.
pub const ESTIMATE_KINDS: [&str; 3] = ["mismatch", "planned", "stress"];

/// The fixed reason-file readers when no explicit `--estimate-reader` flags
/// override them: `spec` (mismatch + stress), `signoff` (all signoff check
/// estimates), and `table` (all estimates).
pub const ESTIMATE_REASON_READERS: [&str; 3] = ["signoff", "spec", "table"];

/// One estimate declared by a PDK's `PdkList` (`ledare_estimate`) or `--estimate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EstimateSpec {
    /// The PDKs that have it (used only when `TargetSpec::pdk_estimates` is `None`).
    pub pdks: Vec<String>,
    /// What it fills: `mismatch`, `stress` or `signoff`, a check's figures.
    pub fills: String,
    /// The names of its figures, where it has several; none of one, named
    /// by the estimate alone, or of a rule, which states none.
    pub figures: Vec<String>,
    /// The unit of its figures, "" of a rule.
    pub unit: String,
    /// Whether the pool's planning reads it.
    pub plans: bool,
    /// The checks that read it, by their keys, of a check's figure
    /// (`EstimateEntry.readers`); none where nothing says, as of an
    /// `--estimate` flag.
    pub readers: Vec<String>,
}

impl EstimateSpec {
    /// Converts one `PdkList` `EstimateEntry` to an `EstimateSpec`, checking
    /// internal consistency.
    pub fn from_entry(entry: &EstimateEntry) -> Result<Self, String> {
        if entry.name.is_empty() {
            return Err("PdkList contains an estimate with an empty name".to_string());
        }
        let fills = match entry.fills.as_known() {
            Some(EstimateFills::ESTIMATE_FILLS_MISMATCH) => "mismatch",
            Some(EstimateFills::ESTIMATE_FILLS_STRESS) => "stress",
            Some(EstimateFills::ESTIMATE_FILLS_SIGNOFF) => "signoff",
            _ => {
                return Err(format!(
                    "PdkList estimate {} has unspecified fills",
                    py_repr(&entry.name)
                ));
            }
        };
        let spec = Self {
            pdks: Vec::new(),
            fills: fills.to_string(),
            figures: entry.figures.clone(),
            unit: entry.unit.clone(),
            plans: entry.plans,
            readers: entry.readers.clone(),
        };
        if spec.kind().is_some() && (!spec.figures.is_empty() || spec.unit.is_empty()) {
            return Err(format!(
                "PdkList estimate {}: a simulation reads it, but it isn't of one figure, which a simulation's file holds",
                py_repr(&entry.name)
            ));
        }
        Ok(spec)
    }

    /// The kind of the file that a simulation or an answers' compile reads
    /// of it (`ESTIMATE_KINDS`), or None of a check's figure that none
    /// reads.
    pub fn kind(&self) -> Option<&'static str> {
        match self.fills.as_str() {
            "mismatch" => Some("mismatch"),
            "stress" => Some("stress"),
            _ if self.plans => Some("planned"),
            _ => None,
        }
    }
}

/// Decodes and validates every `EstimateEntry` in `list.estimates` into a map
/// by estimate name.
pub fn pdk_estimates_from_list(list: &PdkList) -> Result<BTreeMap<String, EstimateSpec>, String> {
    let mut found = BTreeMap::new();
    for entry in &list.estimates {
        let spec = EstimateSpec::from_entry(entry)?;
        if found.contains_key(&entry.name) {
            return Err(format!(
                "PdkList lists estimate {} more than once",
                py_repr(&entry.name)
            ));
        }
        found.insert(entry.name.clone(), spec);
    }
    Ok(found)
}

/// Ledare's estimates by name, and the readers of what a target takes of
/// them with why, each by the names of the estimates that it reads
/// (`--estimate-reader`), whose files the extraction writes per process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Estimates {
    pub estimates: BTreeMap<String, EstimateSpec>,
    pub readers: BTreeMap<String, BTreeSet<String>>,
}

/// Validated, deterministically ordered binary outputs for one target.
#[derive(Debug, Clone, PartialEq)]
pub struct Extracted {
    pub checks: BTreeMap<(String, String), CheckExceptions>,
    /// Target's own opt-outs (`unchecked` entries), mapping opt-out key to `why`.
    pub opt_outs: BTreeMap<String, String>,
    pub guidelines: BTreeMap<String, GuidelineDeclines>,
    pub transient_figures: BTreeMap<String, TransientFigures>,
    /// What the target takes of each kind of estimate on each process, by
    /// (process, kind), without reasons.
    pub taken: BTreeMap<(String, String), TakenEstimates>,
    /// What the target takes of the estimates that each reader reads on
    /// each process, by (process, reader), with reasons.
    pub reasons: BTreeMap<(String, String), EstimateReasons>,
    /// What the target's checks effectively rest on per process, without
    /// reasons (`EffectiveInputs`, including `unchecked` check opt-outs).
    pub effective_inputs: BTreeMap<String, EffectiveInputs>,
}

/// Caller-supplied metadata for validating and extracting an exceptions file.
pub struct ValidationContext<'a> {
    pub source: &'a str,
    pub target: &'a str,
    pub readers: &'a BTreeMap<String, TargetSpec>,
    /// Default per-process check lists (used when a reader's
    /// `TargetSpec::pdk_checks` is `None`).
    pub pdk_checks: &'a BTreeMap<String, PdkChecks>,
    pub known_pdks: Option<&'a BTreeSet<String>>,
    pub unfinished_pdks: &'a BTreeSet<String>,
    pub item_checks: Option<&'a BTreeMap<String, ItemValidator>>,
    /// Ledare's estimates, which an `estimate_decline` or an
    /// `estimate_override` names; None for none.
    pub estimates: Option<&'a Estimates>,
}

/// A target's own figure in place of an estimate, as validated: `value` of
/// an estimate of one figure, `figures` by name of one of several.
#[derive(Debug, Clone, PartialEq)]
struct Override {
    why: String,
    value: Option<f64>,
    figures: BTreeMap<String, f64>,
}

/// Formats `s` like Python's `repr(str)` (single-quoted unless `s` contains `'`
/// and no `"`).
pub(crate) fn py_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str(r"\\"),
            '\t' => out.push_str(r"\t"),
            '\n' => out.push_str(r"\n"),
            '\r' => out.push_str(r"\r"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!(r"\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn format_error(source: &str, line: usize, message: &str) -> String {
    format!("{source}:{line}: {message}")
}

fn format_py_float(value: f64) -> String {
    if value.is_nan() {
        "nan".to_string()
    } else if value.is_infinite() {
        if value.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        }
    } else {
        let s = value.to_string();
        if !s.contains('.') && !s.contains('e') && !s.contains('E') {
            format!("{s}.0")
        } else {
            s
        }
    }
}

fn format_double(parsed: &ParsedDouble) -> String {
    match parsed.raw.as_deref() {
        Some(raw) if !raw.chars().any(|c| c.is_whitespace() || c.is_control()) => raw.to_string(),
        _ => format_py_float(parsed.value),
    }
}

/// Name of the first character in `text` that breaks a line (matching
/// `LINE_BREAKS` in `ledare/listing.bzl`), or `None`.
fn line_break_name(text: &str) -> Option<&'static str> {
    for ch in text.chars() {
        let name = match ch {
            '\n' => "a line feed",
            '\u{000b}' => "a line tabulation",
            '\u{000c}' => "a form feed",
            '\r' => "a carriage return",
            '\u{001c}' => "a file separator",
            '\u{001d}' => "a group separator",
            '\u{001e}' => "a record separator",
            '\u{0085}' => "a next line (U+0085)",
            '\u{2028}' => "a line separator (U+2028)",
            '\u{2029}' => "a paragraph separator (U+2029)",
            _ => continue,
        };
        return Some(name);
    }
    None
}

fn is_exact_decimal_count(raw: &str) -> Option<u64> {
    let digits = raw.strip_prefix('+').unwrap_or(raw);
    if digits.is_empty()
        || (digits.len() > 1 && digits.starts_with('0'))
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    digits.parse::<u64>().ok()
}

fn check_at_most(check: &str, rules: &CheckSpec, item: &ParsedItem) -> Option<(usize, String)> {
    let at_most_line = item.at_most.as_ref().map_or(item.line, |d| d.line);
    if rules.figure {
        let Some(ref at_most) = item.at_most else {
            return Some((
                item.line,
                format!(
                    "has no at_most, the worst ratio to the PDK's figure that it accepts, which {check} holds"
                ),
            ));
        };
        if !at_most.value.is_finite() || at_most.value <= 1.0 {
            let shown = format_double(at_most);
            return Some((
                at_most_line,
                format!(
                    "has at_most {shown}, not a finite number above 1, the worst ratio to the PDK's figure that it accepts"
                ),
            ));
        }
        return None;
    }
    if let Some(noun) = counted_noun(check) {
        let err_msg = format!("needs at_most as the positive exact count of its {noun}");
        let Some(ref at_most) = item.at_most else {
            return Some((item.line, err_msg));
        };
        let value = at_most.value;
        if !value.is_finite()
            || value < 1.0
            || value > (MAX_EXACT_DOUBLE_INT as f64)
            || value.fract() != 0.0
        {
            return Some((at_most_line, err_msg));
        }
        if let Some(ref raw) = at_most.raw {
            let Some(raw_int) = is_exact_decimal_count(raw) else {
                return Some((at_most_line, err_msg));
            };
            if raw_int == 0
                || raw_int > MAX_EXACT_DOUBLE_INT
                || (raw_int as f64) != value
                || (value as u64) != raw_int
            {
                return Some((at_most_line, err_msg));
            }
        }
        return None;
    }
    if item.at_most.is_some() {
        return Some((
            at_most_line,
            format!("has at_most, but {check} holds no PDK's figure, only rules"),
        ));
    }
    None
}

struct Validator<'a> {
    ctx: &'a ValidationContext<'a>,
    problems: Vec<String>,
    check_names: String,
    reader_process_sets: BTreeMap<String, BTreeSet<String>>,
    declared_top_targets: Vec<String>,
    declared_top_target_set: BTreeSet<String>,
    valid_top_targets: Vec<String>,
    unchecked_by_target: BTreeMap<String, BTreeMap<String, (String, usize)>>,
    items_by_pdk_check: BTreeMap<(String, String), BTreeMap<String, ExtractedItem>>,
    seen_items: BTreeMap<(String, String, String, String), usize>,
    declines_by_pdk: BTreeMap<String, BTreeMap<String, ExtractedGuideline>>,
    seen_guidelines: BTreeMap<(String, String, String), usize>,
    transient_figures_by_pdk: BTreeMap<String, BTreeMap<String, ExtractedTransientFigure>>,
    seen_transient_figures: BTreeMap<(String, String, String), usize>,
    actual_unfinished: BTreeMap<String, Vec<(usize, String, String)>>,
    /// Each estimate that a target declines on a process, by (target,
    /// process, estimate), with why and the line of its entry.
    declined_estimates: BTreeMap<(String, String, String), (String, usize)>,
    /// Each estimate that a target overrides on a process, by (target,
    /// process, estimate), with its figure and the line of its entry.
    overridden_estimates: BTreeMap<(String, String, String), (Override, usize)>,
    empty_estimates: Estimates,
}

impl<'a> Validator<'a> {
    fn pdk_checks_for_ctx<'b>(
        ctx: &'b ValidationContext<'b>,
        reader: &str,
        pdk: &str,
    ) -> Option<&'b PdkChecks> {
        let target_spec = ctx.readers.get(reader)?;
        if let Some(ref map) = target_spec.pdk_checks {
            map.get(pdk)
        } else {
            ctx.pdk_checks.get(pdk)
        }
    }

    fn pdk_checks_for(&self, reader: &str, pdk: &str) -> Option<&'a PdkChecks> {
        Self::pdk_checks_for_ctx(self.ctx, reader, pdk)
    }

    fn all_pdk_checks_iter<'b>(ctx: &'b ValidationContext<'b>) -> Vec<&'b PdkChecks> {
        let mut all = Vec::new();
        for target_spec in ctx.readers.values() {
            if let Some(ref map) = target_spec.pdk_checks {
                all.extend(map.values());
            } else {
                for pdk in &target_spec.processes {
                    if let Some(pc) = ctx.pdk_checks.get(pdk) {
                        all.push(pc);
                    }
                }
            }
        }
        if all.is_empty() {
            all.extend(ctx.pdk_checks.values());
        }
        all
    }

    fn new(ctx: &'a ValidationContext<'a>) -> Self {
        let mut known_names: BTreeSet<String> = BTreeSet::new();
        for pc in Self::all_pdk_checks_iter(ctx) {
            for (k, _) in pc.implemented_entries() {
                known_names.insert(k.to_string());
            }
            for k in &pc.pool_opt_outs {
                known_names.insert(k.clone());
            }
        }
        let check_names = known_names.into_iter().collect::<Vec<_>>().join(", ");
        let target_processes = &ctx.readers[ctx.target].processes;
        let reader_process_sets = ctx
            .readers
            .iter()
            .map(|(name, spec)| (name.clone(), spec.processes.iter().cloned().collect()))
            .collect();
        let unchecked_by_target = ctx
            .readers
            .keys()
            .map(|name| (name.clone(), BTreeMap::new()))
            .collect();
        let mut items_by_pdk_check = BTreeMap::new();
        for pdk in target_processes {
            if let Some(pc) = Self::pdk_checks_for_ctx(ctx, ctx.target, pdk) {
                for (check, _) in pc.implemented_entries() {
                    items_by_pdk_check.insert((pdk.clone(), check.to_string()), BTreeMap::new());
                }
            }
        }
        let declines_by_pdk = target_processes
            .iter()
            .map(|pdk| (pdk.clone(), BTreeMap::new()))
            .collect();
        let transient_figures_by_pdk = target_processes
            .iter()
            .map(|pdk| (pdk.clone(), BTreeMap::new()))
            .collect();
        Self {
            ctx,
            problems: Vec::new(),
            check_names,
            reader_process_sets,
            declared_top_targets: Vec::new(),
            declared_top_target_set: BTreeSet::new(),
            valid_top_targets: Vec::new(),
            unchecked_by_target,
            items_by_pdk_check,
            seen_items: BTreeMap::new(),
            declines_by_pdk,
            seen_guidelines: BTreeMap::new(),
            transient_figures_by_pdk,
            seen_transient_figures: BTreeMap::new(),
            actual_unfinished: BTreeMap::new(),
            declined_estimates: BTreeMap::new(),
            overridden_estimates: BTreeMap::new(),
            empty_estimates: Estimates::default(),
        }
    }

    /// Ledare's estimates, none where the caller gives none.
    fn estimates(&self) -> &Estimates {
        self.ctx.estimates.unwrap_or(&self.empty_estimates)
    }

    fn err(&mut self, line: usize, msg: impl AsRef<str>) {
        self.problems
            .push(format_error(self.ctx.source, line, msg.as_ref()));
    }

    fn item_validator(&self, check: &str) -> Option<ItemValidator> {
        if let Some(custom) = self.ctx.item_checks {
            custom.get(check).copied()
        } else {
            builtin_item_validator(check)
        }
    }

    fn validate_top_targets(&mut self, targets: &[Located<String>]) {
        if targets.is_empty() {
            self.err(1, "exceptions file lists no top-level target");
        }
        let sorted_readers = self
            .ctx
            .readers
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        for loc_t in targets {
            let t = &loc_t.value;
            if py_trim(t).is_empty() || t != py_trim(t) {
                self.err(
                    loc_t.line,
                    format!(
                        "top-level target {} is blank or has spaces at its ends",
                        py_repr(t)
                    ),
                );
                continue;
            }
            if self.declared_top_target_set.contains(t) {
                self.err(
                    loc_t.line,
                    format!("duplicate top-level target {}", py_repr(t)),
                );
                continue;
            }
            self.declared_top_targets.push(t.clone());
            self.declared_top_target_set.insert(t.clone());
            if !self.ctx.readers.contains_key(t) {
                self.err(
                    loc_t.line,
                    format!(
                        "top-level target {} does not read this exceptions file (readers: {sorted_readers})",
                        py_repr(t)
                    ),
                );
                continue;
            }
            self.valid_top_targets.push(t.clone());
        }

        if !self.declared_top_targets.is_empty() {
            let declared_joined = self.declared_top_targets.join(", ");
            for reader in self.ctx.readers.keys() {
                if !self.declared_top_target_set.contains(reader) {
                    self.err(
                        1,
                        format!(
                            "target {} is not listed in top-level targets ({declared_joined})",
                            py_repr(reader)
                        ),
                    );
                }
            }
        }
    }

    fn resolve_entry_targets(
        &mut self,
        raw_targets: &[Located<String>],
        kind: &str,
    ) -> (Vec<String>, Vec<String>, BTreeMap<String, usize>) {
        if raw_targets.is_empty() {
            return (
                self.valid_top_targets.clone(),
                self.declared_top_targets.clone(),
                BTreeMap::new(),
            );
        }
        let mut effective = Vec::new();
        let mut declared = Vec::new();
        let mut seen = BTreeMap::new();
        let top_joined = self.declared_top_targets.join(", ");
        for loc_t in raw_targets {
            let t = &loc_t.value;
            if !self.declared_top_target_set.is_empty() && !self.declared_top_target_set.contains(t)
            {
                self.err(
                    loc_t.line,
                    format!(
                        "{kind} names target {}, which is not in top-level targets ({top_joined})",
                        py_repr(t)
                    ),
                );
                continue;
            }
            if seen.contains_key(t) {
                self.err(
                    loc_t.line,
                    format!("{kind} lists target {} more than once", py_repr(t)),
                );
                continue;
            }
            seen.insert(t.clone(), loc_t.line);
            declared.push(t.clone());
            if self.ctx.readers.contains_key(t) {
                effective.push(t.clone());
            }
        }
        (effective, declared, seen)
    }

    fn validate_unchecked(&mut self, entries: &[ParsedUnchecked]) {
        for u_entry in entries {
            let (entry_targets, _, _) = self.resolve_entry_targets(&u_entry.targets, "unchecked");
            let check = u_entry.check.as_ref().map_or("", |c| c.value.as_str());
            let check_line = u_entry.check.as_ref().map_or(u_entry.line, |c| c.line);

            let mut emitted_errors: BTreeSet<String> = BTreeSet::new();
            let mut emit_once = |validator: &mut Self, line: usize, msg: String| {
                if emitted_errors.insert(msg.clone()) {
                    validator.err(line, msg);
                }
            };

            if check.is_empty() {
                emit_once(
                    self,
                    check_line,
                    format!(
                        "unchecked: {} is no check that Ledare's blocks list; those are {}",
                        py_repr(check),
                        self.check_names
                    ),
                );
            } else if entry_targets.is_empty() {
                // Still diagnose the check name against known PDK lists when
                // top-level or entry targets failed to resolve.
                let all_pcs = Self::all_pdk_checks_iter(self.ctx);
                let mut valid_opt_out = false;
                let mut follows_err: Option<String> = None;
                let mut no_opt_out_err = false;
                let mut unimpl_reason: Option<String> = None;
                let mut spec_held_source: Option<String> = None;
                for pc in all_pcs {
                    let is_pool = pc.pool_opt_outs.contains(check);
                    match pc.entries.get(check) {
                        Some(PdkCheckEntry::Implemented { spec, .. }) => {
                            if let Some(followed) = &spec.opt_out_follows {
                                follows_err.get_or_insert_with(|| followed.clone());
                            } else if is_pool {
                                valid_opt_out = true;
                            } else if !spec.opt_out {
                                no_opt_out_err = true;
                            } else {
                                valid_opt_out = true;
                            }
                        }
                        Some(PdkCheckEntry::Unimplemented { reason }) => {
                            unimpl_reason.get_or_insert_with(|| reason.clone());
                        }
                        Some(PdkCheckEntry::SpecHeld { source }) => {
                            spec_held_source.get_or_insert_with(|| source.clone());
                        }
                        None => {
                            if is_pool {
                                valid_opt_out = true;
                            }
                        }
                    }
                }
                if let Some(followed) = follows_err {
                    emit_once(
                        self,
                        check_line,
                        format!(
                            "unchecked: {check} follows {followed}'s opt-out, which says that {check} has nothing to read too: remove this entry, and only where a target that it names needs that opt-out and has none, add an unchecked entry for {followed} with that target"
                        ),
                    );
                } else if no_opt_out_err {
                    emit_once(
                        self,
                        check_line,
                        format!(
                            "unchecked: {check} can't be unchecked: the check always has something to read in a block"
                        ),
                    );
                } else if valid_opt_out {
                    // Valid check name; target resolution errors were already reported.
                } else if let Some(reason) = unimpl_reason {
                    emit_once(
                        self,
                        check_line,
                        format!("unchecked: {check} is unimplemented: {reason}"),
                    );
                } else if let Some(source) = spec_held_source {
                    emit_once(
                        self,
                        check_line,
                        format!(
                            "unchecked: {check} is held by the block's spec ({source}), not an opt-out check"
                        ),
                    );
                } else {
                    emit_once(
                        self,
                        check_line,
                        format!(
                            "unchecked: {} is no check that Ledare's blocks list; those are {}",
                            py_repr(check),
                            self.check_names
                        ),
                    );
                }
            } else {
                for t in &entry_targets {
                    let t_spec = &self.ctx.readers[t];
                    let mut valid_opt_out = false;
                    let mut needs_layout = false;
                    let mut needs_spec = false;
                    let mut follows_errs: BTreeSet<String> = BTreeSet::new();
                    let mut no_opt_out_err = false;
                    let mut unimpl_pdks: Vec<(String, String)> = Vec::new();
                    let mut spec_held_pdks: Vec<(String, String)> = Vec::new();

                    let check_one_pdk =
                        |pdk: Option<&str>,
                         pc: &PdkChecks,
                         valid_opt_out: &mut bool,
                         needs_layout: &mut bool,
                         needs_spec: &mut bool,
                         follows_errs: &mut BTreeSet<String>,
                         no_opt_out_err: &mut bool,
                         unimpl_pdks: &mut Vec<(String, String)>,
                         spec_held_pdks: &mut Vec<(String, String)>| {
                            let is_pool = pc.pool_opt_outs.contains(check);
                            match pc.entries.get(check) {
                                Some(PdkCheckEntry::Implemented { spec, .. }) => {
                                    if let Some(followed) = &spec.opt_out_follows {
                                        follows_errs.insert(followed.clone());
                                    } else if is_pool {
                                        *valid_opt_out = true;
                                        *needs_layout |= pc.pool_needs_layout(check);
                                        *needs_spec |= spec.spec;
                                    } else if !spec.opt_out {
                                        *no_opt_out_err = true;
                                    } else {
                                        *valid_opt_out = true;
                                        *needs_layout |= spec.needs_layout();
                                        *needs_spec |= spec.spec;
                                    }
                                }
                                Some(PdkCheckEntry::Unimplemented { reason }) => {
                                    unimpl_pdks.push((
                                        pdk.unwrap_or_default().to_string(),
                                        reason.clone(),
                                    ));
                                }
                                Some(PdkCheckEntry::SpecHeld { source }) => {
                                    spec_held_pdks.push((
                                        pdk.unwrap_or_default().to_string(),
                                        source.clone(),
                                    ));
                                }
                                None => {
                                    if is_pool {
                                        *valid_opt_out = true;
                                        *needs_layout |= pc.pool_needs_layout(check);
                                    }
                                }
                            }
                        };

                    if t_spec.processes.is_empty() {
                        for pc in Self::all_pdk_checks_iter(self.ctx) {
                            check_one_pdk(
                                None,
                                pc,
                                &mut valid_opt_out,
                                &mut needs_layout,
                                &mut needs_spec,
                                &mut follows_errs,
                                &mut no_opt_out_err,
                                &mut unimpl_pdks,
                                &mut spec_held_pdks,
                            );
                        }
                    } else {
                        for pdk in &t_spec.processes {
                            if let Some(pc) = self.pdk_checks_for(t, pdk) {
                                check_one_pdk(
                                    Some(pdk),
                                    pc,
                                    &mut valid_opt_out,
                                    &mut needs_layout,
                                    &mut needs_spec,
                                    &mut follows_errs,
                                    &mut no_opt_out_err,
                                    &mut unimpl_pdks,
                                    &mut spec_held_pdks,
                                );
                            }
                        }
                    }

                    let mut had_error = false;
                    for followed in follows_errs {
                        had_error = true;
                        emit_once(
                            self,
                            check_line,
                            format!(
                                "unchecked: {check} follows {followed}'s opt-out, which says that {check} has nothing to read too: remove this entry, and only where a target that it names needs that opt-out and has none, add an unchecked entry for {followed} with that target"
                            ),
                        );
                    }
                    if no_opt_out_err {
                        had_error = true;
                        emit_once(
                            self,
                            check_line,
                            format!(
                                "unchecked: {check} can't be unchecked: the check always has something to read in a block"
                            ),
                        );
                    }
                    for (pdk, reason) in unimpl_pdks {
                        had_error = true;
                        let msg = if pdk.is_empty() {
                            format!("unchecked: {check} is unimplemented: {reason}")
                        } else {
                            format!("unchecked: {check} is unimplemented on {pdk}: {reason}")
                        };
                        emit_once(self, check_line, msg);
                    }
                    for (pdk, source) in spec_held_pdks {
                        had_error = true;
                        let msg = if pdk.is_empty() {
                            format!(
                                "unchecked: {check} is held by the block's spec ({source}), not an opt-out check"
                            )
                        } else {
                            format!(
                                "unchecked: {check} is held by the block's spec on {pdk} ({source}), not an opt-out check"
                            )
                        };
                        emit_once(self, check_line, msg);
                    }
                    if !had_error {
                        if valid_opt_out {
                            if needs_layout && !t_spec.layout {
                                self.err(
                                    check_line,
                                    format!(
                                        "unchecked: {t}'s {check} can't be unchecked: {t} has no layout, which the check would read"
                                    ),
                                );
                            } else if needs_spec && !t_spec.spec {
                                self.err(
                                    check_line,
                                    format!(
                                        "unchecked: {t}'s {check} can't be unchecked: {t} has no spec, whose reports the check would read"
                                    ),
                                );
                            } else if let Some((_, first_line)) =
                                self.unchecked_by_target[t].get(check)
                            {
                                let first_line = *first_line;
                                self.err(
                                    u_entry.line,
                                    format!(
                                        "unchecked: {t} lists {check} more than once (first at line {first_line})"
                                    ),
                                );
                            } else {
                                let why = u_entry
                                    .why
                                    .as_ref()
                                    .map(|w| w.value.clone())
                                    .unwrap_or_default();
                                self.unchecked_by_target
                                    .get_mut(t)
                                    .expect("reader exists")
                                    .insert(check.to_string(), (why, u_entry.line));
                            }
                        } else {
                            emit_once(
                                self,
                                check_line,
                                format!(
                                    "unchecked: {} is no check that Ledare's blocks list; those are {}",
                                    py_repr(check),
                                    self.check_names
                                ),
                            );
                        }
                    }
                }
            }
            if u_entry
                .why
                .as_ref()
                .is_none_or(|w| py_trim(&w.value).is_empty())
            {
                let why_line = u_entry.why.as_ref().map_or(u_entry.line, |w| w.line);
                let label = if check.is_empty() {
                    "<missing check>"
                } else {
                    check
                };
                self.err(
                    why_line,
                    format!("unchecked: {label} has a why that is blank"),
                );
            }
        }
    }

    fn validate_pdks(
        &mut self,
        pdks: &[Located<String>],
        entry_line: usize,
        kind: &str,
        entry_targets: &[String],
        entry_target_lines: &BTreeMap<String, usize>,
    ) -> BTreeMap<String, Vec<String>> {
        if pdks.is_empty() {
            let mut pdks_by_target = BTreeMap::new();
            for t in entry_targets {
                let procs = self.ctx.readers[t].processes.clone();
                if procs.is_empty() {
                    let line = entry_target_lines.get(t).copied().unwrap_or(entry_line);
                    self.err(
                        line,
                        format!("{kind} applies to {t}, which has no supported processes"),
                    );
                }
                pdks_by_target.insert(t.clone(), procs);
            }
            return pdks_by_target;
        }

        let mut seen_pdk = BTreeSet::new();
        let mut valid_explicit: Vec<(String, usize)> = Vec::new();
        for loc_pdk in pdks {
            let pdk = &loc_pdk.value;
            if py_trim(pdk).is_empty() || pdk != py_trim(pdk) {
                self.err(
                    loc_pdk.line,
                    format!("{kind} has a blank or untrimmed pdk {}", py_repr(pdk)),
                );
                continue;
            }
            if !seen_pdk.insert(pdk.clone()) {
                self.err(
                    loc_pdk.line,
                    format!("{kind} lists pdk {} more than once", py_repr(pdk)),
                );
                continue;
            }
            if let Some(known) = self.ctx.known_pdks
                && !known.contains(pdk)
            {
                let known_joined = known.iter().cloned().collect::<Vec<_>>().join(", ");
                self.err(
                    loc_pdk.line,
                    format!(
                        "{kind} names unknown pdk {}; known PDKs are {known_joined}",
                        py_repr(pdk)
                    ),
                );
                continue;
            }
            valid_explicit.push((pdk.clone(), loc_pdk.line));
        }

        let mut pdks_by_target: BTreeMap<String, Vec<String>> = entry_targets
            .iter()
            .map(|t| (t.clone(), Vec::new()))
            .collect();
        if entry_targets.is_empty() {
            return pdks_by_target;
        }

        let mut supported_explicit = Vec::new();
        for (pdk, p_line) in valid_explicit {
            let any_supports = entry_targets
                .iter()
                .any(|t| self.reader_process_sets[t].contains(&pdk));
            if !any_supports {
                if entry_targets.len() == 1 {
                    let only_t = &entry_targets[0];
                    let procs = &self.ctx.readers[only_t].processes;
                    let suffix = if procs.is_empty() {
                        " (target has no supported processes)".to_string()
                    } else {
                        format!(", only on {}", procs.join(", "))
                    };
                    self.err(
                        p_line,
                        format!("{kind}: {only_t} has no parameters on {pdk}{suffix}"),
                    );
                } else {
                    self.err(
                        p_line,
                        format!(
                            "{kind}: none of targets ({}) has parameters on {pdk}",
                            entry_targets.join(", ")
                        ),
                    );
                }
            } else {
                supported_explicit.push(pdk);
            }
        }

        if !supported_explicit.is_empty() {
            let explicit_joined = supported_explicit.join(", ");
            for t in entry_targets {
                let t_pdks: Vec<String> = supported_explicit
                    .iter()
                    .filter(|p| self.reader_process_sets[t].contains(*p))
                    .cloned()
                    .collect();
                if t_pdks.is_empty() {
                    let procs = &self.ctx.readers[t].processes;
                    let supported_desc = if procs.is_empty() {
                        "<none>".to_string()
                    } else {
                        procs.join(", ")
                    };
                    let line = entry_target_lines.get(t).copied().unwrap_or(entry_line);
                    self.err(
                        line,
                        format!(
                            "{kind}: target {} supports none of the entry's PDKs ({explicit_joined}); {t} supports {supported_desc}",
                            py_repr(t)
                        ),
                    );
                }
                pdks_by_target.insert(t.clone(), t_pdks);
            }
        }

        pdks_by_target
    }

    #[allow(clippy::too_many_arguments)]
    fn validate_check_items(
        &mut self,
        kind: &str,
        entry: &ParsedEntry,
        check_loc: &Located<String>,
        entry_targets: &[String],
        declared_entry_targets: &[String],
        entry_target_lines: &BTreeMap<String, usize>,
        entry_pdks_by_target: &BTreeMap<String, Vec<String>>,
        expect_guideline: bool,
    ) {
        let check = check_loc.value.as_str();
        let check_line = check_loc.line;
        if check.is_empty() {
            self.err(
                check_line,
                format!(
                    "{kind}: {} is no check that Ledare's blocks list; those are {}",
                    py_repr(check),
                    self.check_names
                ),
            );
            return;
        }

        // Collect all (target, pdk) pairs that this entry applies to, preserving
        // first-seen PDK order for deterministic diagnostics.
        let mut ordered_pdks: Vec<String> = Vec::new();
        let mut seen_ordered_pdks: BTreeSet<String> = BTreeSet::new();
        let mut targets_by_pdk: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for t in entry_targets {
            if let Some(pdks) = entry_pdks_by_target.get(t) {
                for pdk in pdks {
                    if seen_ordered_pdks.insert(pdk.clone()) {
                        ordered_pdks.push(pdk.clone());
                    }
                    targets_by_pdk
                        .entry(pdk.clone())
                        .or_default()
                        .push(t.clone());
                }
            }
        }

        if ordered_pdks.is_empty() {
            // Entry had no resolved (target, pdk) pairs (e.g., invalid targets
            // or PDKs); still validate the check name against known PDK lists.
            let all_pcs = Self::all_pdk_checks_iter(self.ctx);
            let mut any_impl = false;
            let mut unimpl_reason: Option<String> = None;
            let mut spec_held_source: Option<String> = None;
            for pc in all_pcs {
                match pc.entries.get(check) {
                    Some(PdkCheckEntry::Implemented { .. }) => any_impl = true,
                    Some(PdkCheckEntry::Unimplemented { reason }) => {
                        unimpl_reason.get_or_insert_with(|| reason.clone());
                    }
                    Some(PdkCheckEntry::SpecHeld { source }) => {
                        spec_held_source.get_or_insert_with(|| source.clone());
                    }
                    None => {}
                }
            }
            if !any_impl {
                if let Some(reason) = unimpl_reason {
                    self.err(
                        check_line,
                        format!("{kind} lists {check}, which is unimplemented: {reason}"),
                    );
                } else if let Some(source) = spec_held_source {
                    self.err(
                        check_line,
                        format!(
                            "{kind} lists {check}, which is held by the block's spec ({source}), not a check of its own"
                        ),
                    );
                } else {
                    self.err(
                        check_line,
                        format!(
                            "{kind}: {} is no check that Ledare's blocks list; those are {}",
                            py_repr(check),
                            self.check_names
                        ),
                    );
                }
                return;
            }
            if entry.items.is_empty() {
                self.err(entry.line, format!("{kind} for {check} lists no items"));
            }
            return;
        }

        let mut implemented_pairs: BTreeMap<(String, String), CheckSpec> = BTreeMap::new();
        let mut unimpl_by_pdk: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        let mut spec_held_by_pdk: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        let mut unknown_by_pdk: BTreeMap<String, Vec<String>> = BTreeMap::new();

        for pdk in &ordered_pdks {
            for t in &targets_by_pdk[pdk] {
                match self
                    .pdk_checks_for(t, pdk)
                    .and_then(|pc| pc.entries.get(check))
                {
                    Some(PdkCheckEntry::Implemented { spec, .. }) => {
                        implemented_pairs.insert((t.clone(), pdk.clone()), spec.clone());
                    }
                    Some(PdkCheckEntry::Unimplemented { reason }) => {
                        unimpl_by_pdk
                            .entry(pdk.clone())
                            .or_default()
                            .push((t.clone(), reason.clone()));
                    }
                    Some(PdkCheckEntry::SpecHeld { source }) => {
                        spec_held_by_pdk
                            .entry(pdk.clone())
                            .or_default()
                            .push((t.clone(), source.clone()));
                    }
                    None => {
                        unknown_by_pdk
                            .entry(pdk.clone())
                            .or_default()
                            .push(t.clone());
                    }
                }
            }
        }

        if implemented_pairs.is_empty() && unimpl_by_pdk.is_empty() && spec_held_by_pdk.is_empty() {
            self.err(
                check_line,
                format!(
                    "{kind}: {} is no check that Ledare's blocks list; those are {}",
                    py_repr(check),
                    self.check_names
                ),
            );
            return;
        }

        for pdk in &ordered_pdks {
            let total_for_pdk = targets_by_pdk[pdk].len();
            if let Some(unimpl_list) = unimpl_by_pdk.get(pdk) {
                let first_reason = &unimpl_list[0].1;
                let all_same = unimpl_list.len() == total_for_pdk
                    && unimpl_list.iter().all(|(_, r)| r == first_reason);
                if all_same {
                    self.err(
                        check_line,
                        format!(
                            "{kind} on {pdk} lists {check}, which is unimplemented: {first_reason}"
                        ),
                    );
                } else {
                    for (t, reason) in unimpl_list {
                        self.err(
                            check_line,
                            format!(
                                "{kind}: {t} on {pdk} lists {check}, which is unimplemented: {reason}"
                            ),
                        );
                    }
                }
            }
            if let Some(sh_list) = spec_held_by_pdk.get(pdk) {
                let first_source = &sh_list[0].1;
                let all_same = sh_list.len() == total_for_pdk
                    && sh_list.iter().all(|(_, s)| s == first_source);
                if all_same {
                    self.err(
                        check_line,
                        format!(
                            "{kind} on {pdk} lists {check}, which is held by the block's spec ({first_source}), not a check of its own"
                        ),
                    );
                } else {
                    for (t, source) in sh_list {
                        self.err(
                            check_line,
                            format!(
                                "{kind}: {t} on {pdk} lists {check}, which is held by the block's spec ({source}), not a check of its own"
                            ),
                        );
                    }
                }
            }
            if let Some(unk_list) = unknown_by_pdk.get(pdk) {
                if unk_list.len() == total_for_pdk {
                    self.err(
                        check_line,
                        format!(
                            "{kind} on {pdk}: {} is not a check listed on {pdk}",
                            py_repr(check)
                        ),
                    );
                } else {
                    for t in unk_list {
                        self.err(
                            check_line,
                            format!(
                                "{kind}: {t} on {pdk}: {} is not a check listed on {pdk}",
                                py_repr(check)
                            ),
                        );
                    }
                }
            }
        }

        if implemented_pairs.is_empty() {
            return;
        }

        for t in entry_targets {
            let t_spec = &self.ctx.readers[t];
            let mut needs_layout = false;
            let mut needs_spec = false;
            let mut checked_opt_outs: BTreeSet<String> = BTreeSet::new();
            if let Some(pdks) = entry_pdks_by_target.get(t) {
                for pdk in pdks {
                    let Some(rules) = implemented_pairs.get(&(t.clone(), pdk.clone())) else {
                        continue;
                    };
                    needs_layout |= rules.needs_layout();
                    needs_spec |= rules.spec;
                    let opt_out = rules.opt_out_of(check).to_string();
                    if checked_opt_outs.insert(opt_out.clone())
                        && self.unchecked_by_target[t].contains_key(&opt_out)
                    {
                        let whose = if opt_out == check {
                            String::new()
                        } else {
                            format!(", by {opt_out}'s opt-out, which {check} follows,")
                        };
                        self.err(
                            check_line,
                            format!(
                                "{kind}: unchecked says{whose} that {check} has nothing to read for {t}, so it finds no shortfall"
                            ),
                        );
                    }
                }
            }
            if needs_layout && !t_spec.layout {
                self.err(
                    check_line,
                    format!("{kind}: {t} has no layout, which {check} would read"),
                );
            }
            if needs_spec && !t_spec.spec {
                self.err(
                    check_line,
                    format!("{kind}: {t} has no spec, whose reports {check} would read"),
                );
            }
        }

        if entry.items.is_empty() {
            self.err(entry.line, format!("{kind} for {check} lists no items"));
            return;
        }

        let declared_entry_target_set: BTreeSet<&str> =
            declared_entry_targets.iter().map(String::as_str).collect();
        let declared_entry_joined = declared_entry_targets.join(", ");
        let top_joined = self.declared_top_targets.join(", ");
        let mut covered_targets = BTreeSet::new();
        let validator = self.item_validator(check);
        let entry_why = entry
            .why
            .as_ref()
            .map(|w| w.value.clone())
            .unwrap_or_default();

        for item in &entry.items {
            let name_line = item.name.as_ref().map_or(item.line, |n| n.line);
            let item_name = item.name.as_ref().map_or("", |n| n.value.as_str());

            let item_targets: Vec<String> = if item.targets.is_empty() {
                entry_targets.to_vec()
            } else {
                let mut resolved = Vec::new();
                let mut seen_it = BTreeSet::new();
                for loc_t in &item.targets {
                    let t = &loc_t.value;
                    if !self.declared_top_target_set.is_empty()
                        && !self.declared_top_target_set.contains(t)
                    {
                        self.err(
                            loc_t.line,
                            format!(
                                "{kind} item {} names target {}, which is not in top-level targets ({top_joined})",
                                py_repr(item_name),
                                py_repr(t)
                            ),
                        );
                        continue;
                    }
                    if !seen_it.insert(t.clone()) {
                        self.err(
                            loc_t.line,
                            format!(
                                "{kind} item {} lists target {} more than once",
                                py_repr(item_name),
                                py_repr(t)
                            ),
                        );
                        continue;
                    }
                    if !declared_entry_target_set.is_empty()
                        && !declared_entry_target_set.contains(t.as_str())
                    {
                        self.err(
                            loc_t.line,
                            format!(
                                "{kind} item {} names target {}, which is not among its entry's targets ({declared_entry_joined})",
                                py_repr(item_name),
                                py_repr(t)
                            ),
                        );
                        continue;
                    }
                    if self.ctx.readers.contains_key(t) {
                        resolved.push(t.clone());
                    }
                }
                resolved
            };
            for t in &item_targets {
                covered_targets.insert(t.clone());
            }

            let form_problem = validator.and_then(|v| v(item_name));
            if let Some(problem) = form_problem {
                self.err(
                    name_line,
                    format!("{kind}: the {check} item {} {problem}", py_repr(item_name)),
                );
            } else {
                let mut item_pdks = Vec::new();
                let mut seen_item_pdks = BTreeSet::new();
                for t in &item_targets {
                    if let Some(pdks) = entry_pdks_by_target.get(t) {
                        for pdk in pdks {
                            if implemented_pairs.contains_key(&(t.clone(), pdk.clone()))
                                && seen_item_pdks.insert(pdk.clone())
                            {
                                item_pdks.push(pdk.clone());
                            }
                        }
                    }
                }
                for pdk in item_pdks {
                    let targets_for_pdk: Vec<&String> = item_targets
                        .iter()
                        .filter(|t| implemented_pairs.contains_key(&((*t).clone(), pdk.clone())))
                        .collect();
                    let failing_targets: Vec<&String> = targets_for_pdk
                        .iter()
                        .copied()
                        .filter(|t| {
                            let guideline = self
                                .pdk_checks_for(t, &pdk)
                                .is_some_and(|pc| pc.is_guideline_item(check, item_name));
                            (!expect_guideline && guideline) || (expect_guideline && !guideline)
                        })
                        .collect();
                    if failing_targets.is_empty() {
                        continue;
                    }
                    if failing_targets.len() == targets_for_pdk.len() {
                        if !expect_guideline {
                            self.err(
                                name_line,
                                format!(
                                    "known_violation on {pdk} lists guideline {check}'s {}; use guideline_decline",
                                    py_repr(item_name)
                                ),
                            );
                        } else {
                            self.err(
                                name_line,
                                format!(
                                    "guideline_decline on {pdk} lists rule {check}'s {}; use known_violation",
                                    py_repr(item_name)
                                ),
                            );
                        }
                    } else {
                        for t in failing_targets {
                            if !expect_guideline {
                                self.err(
                                    name_line,
                                    format!(
                                        "known_violation: {t} on {pdk} lists guideline {check}'s {}; use guideline_decline",
                                        py_repr(item_name)
                                    ),
                                );
                            } else {
                                self.err(
                                    name_line,
                                    format!(
                                        "guideline_decline: {t} on {pdk} lists rule {check}'s {}; use known_violation",
                                        py_repr(item_name)
                                    ),
                                );
                            }
                        }
                    }
                }
            }

            let mut seen_at_most_errs: BTreeSet<(usize, String)> = BTreeSet::new();
            let mut checked_any_at_most = false;
            for t in &item_targets {
                let Some(pdks) = entry_pdks_by_target.get(t) else {
                    continue;
                };
                for pdk in pdks {
                    let Some(rules) = implemented_pairs.get(&(t.clone(), pdk.clone())) else {
                        continue;
                    };
                    checked_any_at_most = true;
                    if let Some((at_most_line, msg)) = check_at_most(check, rules, item)
                        && seen_at_most_errs.insert((at_most_line, msg.clone()))
                    {
                        self.err(
                            at_most_line,
                            format!("{kind}: the {check} item {} {msg}", py_repr(item_name)),
                        );
                    }
                }
            }
            if !checked_any_at_most
                && let Some(rules) = implemented_pairs.values().next()
                && let Some((at_most_line, msg)) = check_at_most(check, rules, item)
            {
                self.err(
                    at_most_line,
                    format!("{kind}: the {check} item {} {msg}", py_repr(item_name)),
                );
            }

            for t in &item_targets {
                let Some(pdks) = entry_pdks_by_target.get(t) else {
                    continue;
                };
                for pdk in pdks {
                    let Some(rules) = implemented_pairs.get(&(t.clone(), pdk.clone())) else {
                        continue;
                    };
                    let key = (
                        t.clone(),
                        pdk.clone(),
                        check.to_string(),
                        item_name.to_string(),
                    );
                    if let Some(&first_line) = self.seen_items.get(&key) {
                        self.err(
                            name_line,
                            format!(
                                "{t} on {pdk} lists {check}'s {} more than once (first at line {first_line})",
                                py_repr(item_name)
                            ),
                        );
                        continue;
                    }
                    self.seen_items.insert(key, name_line);
                    if t == self.ctx.target {
                        let extracted_item = ExtractedItem {
                            name: item_name.to_string(),
                            why: entry_why.clone(),
                            at_most: item.at_most.as_ref().map(|d| d.value),
                            ..Default::default()
                        };
                        self.items_by_pdk_check
                            .get_mut(&(pdk.clone(), check.to_string()))
                            .expect("target pdk/check slot exists")
                            .insert(item_name.to_string(), extracted_item);
                        if rules.unfinished {
                            self.actual_unfinished
                                .entry(pdk.clone())
                                .or_default()
                                .push((name_line, check.to_string(), item_name.to_string()));
                        }
                    }
                }
            }
        }

        for t in entry_targets {
            if !covered_targets.contains(t) {
                let line = entry_target_lines.get(t).copied().unwrap_or(entry.line);
                self.err(
                    line,
                    format!(
                        "{kind} for {check} applies to target {}, which receives no items",
                        py_repr(t)
                    ),
                );
            }
        }
    }

    fn validate_known_violations(&mut self, entries: &[ParsedEntry]) {
        for entry in entries {
            let (entry_targets, declared_entry_targets, entry_target_lines) =
                self.resolve_entry_targets(&entry.targets, "known_violation");
            let entry_pdks_by_target = self.validate_pdks(
                &entry.pdks,
                entry.line,
                "known_violation",
                &entry_targets,
                &entry_target_lines,
            );
            if entry
                .why
                .as_ref()
                .is_none_or(|w| py_trim(&w.value).is_empty())
            {
                let why_line = entry.why.as_ref().map_or(entry.line, |w| w.line);
                self.err(why_line, "known_violation has a why that is blank");
            }
            if let Some(first_out) = entry.outputs.first() {
                self.err(
                    first_out.line,
                    "known_violation may not set output; use guideline_decline",
                );
            }
            match &entry.subject {
                Some(Subject::Guideline(g)) => {
                    self.err(
                        g.line,
                        "known_violation may not set guideline; use guideline_decline",
                    );
                }
                None => {
                    self.err(entry.line, "known_violation must set check");
                }
                Some(Subject::Check(check_loc)) => {
                    self.validate_check_items(
                        "known_violation",
                        entry,
                        check_loc,
                        &entry_targets,
                        &declared_entry_targets,
                        &entry_target_lines,
                        &entry_pdks_by_target,
                        false,
                    );
                }
            }
        }
    }

    fn validate_guideline_declines(&mut self, entries: &[ParsedEntry]) {
        for entry in entries {
            let (entry_targets, declared_entry_targets, entry_target_lines) =
                self.resolve_entry_targets(&entry.targets, "guideline_decline");
            let entry_pdks_by_target = self.validate_pdks(
                &entry.pdks,
                entry.line,
                "guideline_decline",
                &entry_targets,
                &entry_target_lines,
            );
            if entry
                .why
                .as_ref()
                .is_none_or(|w| py_trim(&w.value).is_empty())
            {
                let why_line = entry.why.as_ref().map_or(entry.line, |w| w.line);
                self.err(why_line, "guideline_decline has a why that is blank");
            }
            match &entry.subject {
                None => {
                    self.err(
                        entry.line,
                        "guideline_decline must set either check or guideline",
                    );
                }
                Some(Subject::Check(check_loc)) => {
                    if let Some(first_out) = entry.outputs.first() {
                        self.err(
                            first_out.line,
                            "guideline_decline with check may not set output",
                        );
                    }
                    self.validate_check_items(
                        "guideline_decline",
                        entry,
                        check_loc,
                        &entry_targets,
                        &declared_entry_targets,
                        &entry_target_lines,
                        &entry_pdks_by_target,
                        true,
                    );
                }
                Some(Subject::Guideline(g_loc)) => {
                    self.validate_deck_guideline(
                        entry,
                        g_loc,
                        &entry_targets,
                        &entry_pdks_by_target,
                    );
                }
            }
        }
    }

    fn validate_deck_guideline(
        &mut self,
        entry: &ParsedEntry,
        g_loc: &Located<String>,
        entry_targets: &[String],
        entry_pdks_by_target: &BTreeMap<String, Vec<String>>,
    ) {
        let guideline_id = g_loc.value.as_str();
        let g_line = g_loc.line;
        if py_trim(guideline_id).is_empty() || guideline_id != py_trim(guideline_id) {
            self.err(
                g_line,
                format!(
                    "guideline_decline guideline {} is blank or has spaces at its ends",
                    py_repr(guideline_id)
                ),
            );
            return;
        }
        let is_known_check = Self::all_pdk_checks_iter(self.ctx)
            .into_iter()
            .any(|pc| pc.entries.contains_key(guideline_id));
        if is_known_check {
            self.err(
                g_line,
                format!(
                    "guideline_decline names check {} in guideline; use check instead",
                    py_repr(guideline_id)
                ),
            );
            return;
        }
        if let Some(first_item) = entry.items.first() {
            self.err(
                first_item.line,
                "guideline_decline with guideline may not set item; use output",
            );
        }
        for t in entry_targets {
            if !self.ctx.readers[t].layout {
                self.err(
                    g_line,
                    format!(
                        "guideline_decline: {t} has no layout, which guideline {} would read",
                        py_repr(guideline_id)
                    ),
                );
            }
        }
        if entry.outputs.is_empty() {
            self.err(
                entry.line,
                format!(
                    "guideline_decline for {} needs at least one output",
                    py_repr(guideline_id)
                ),
            );
            return;
        }

        let mut seen_outputs = BTreeSet::new();
        let mut valid_outputs: Vec<GuidelineOutput> = Vec::new();
        let prefix = format!("{guideline_id}_");
        for out in &entry.outputs {
            let o_name_line = out.name.as_ref().map_or(out.line, |n| n.line);
            let o_count_line = out.count.as_ref().map_or(out.line, |c| c.line);
            let out_name = out.name.as_ref().map_or("", |n| n.value.as_str());
            if !out_name.starts_with(&prefix)
                || out_name.len() == prefix.len()
                || out_name != py_trim(out_name)
            {
                self.err(
                    o_name_line,
                    format!(
                        "guideline_decline for {}: output {} must start with {}",
                        py_repr(guideline_id),
                        py_repr(out_name),
                        py_repr(&prefix)
                    ),
                );
            } else if !seen_outputs.insert(out_name.to_string()) {
                self.err(
                    o_name_line,
                    format!(
                        "guideline_decline for {}: duplicate output {}",
                        py_repr(guideline_id),
                        py_repr(out_name)
                    ),
                );
            }
            match &out.count {
                None => {
                    self.err(
                        o_count_line,
                        format!(
                            "guideline_decline for {}: output {} has no count",
                            py_repr(guideline_id),
                            py_repr(out_name)
                        ),
                    );
                }
                Some(c) if c.value < 1 => {
                    self.err(
                        o_count_line,
                        format!(
                            "guideline_decline for {}: output {} needs a positive count, got {}",
                            py_repr(guideline_id),
                            py_repr(out_name),
                            c.value
                        ),
                    );
                }
                Some(c) => {
                    valid_outputs.push(GuidelineOutput {
                        name: Some(out_name.to_string()),
                        count: Some(c.value),
                        ..Default::default()
                    });
                }
            }
        }

        let entry_why = entry
            .why
            .as_ref()
            .map(|w| w.value.clone())
            .unwrap_or_default();

        for t in entry_targets {
            let Some(pdks) = entry_pdks_by_target.get(t) else {
                continue;
            };
            for pdk in pdks {
                let g_key = (t.clone(), pdk.clone(), guideline_id.to_string());
                if let Some(&first_line) = self.seen_guidelines.get(&g_key) {
                    self.err(
                        g_line,
                        format!(
                            "guideline_decline: {t} on {pdk} lists guideline {} more than once (first at line {first_line})",
                            py_repr(guideline_id)
                        ),
                    );
                    continue;
                }
                self.seen_guidelines.insert(g_key, g_line);
                if t == self.ctx.target {
                    let mut sorted_outputs = valid_outputs.clone();
                    sorted_outputs.sort_by(|a, b| a.name.cmp(&b.name));
                    self.declines_by_pdk
                        .get_mut(pdk)
                        .expect("target pdk slot exists")
                        .insert(
                            guideline_id.to_string(),
                            ExtractedGuideline {
                                guideline: guideline_id.to_string(),
                                why: entry_why.clone(),
                                outputs: sorted_outputs,
                                ..Default::default()
                            },
                        );
                }
            }
        }
    }

    fn validate_transient_figures(&mut self, entries: &[ParsedTransientFigure]) {
        for entry in entries {
            let (entry_targets, _, entry_target_lines) =
                self.resolve_entry_targets(&entry.targets, "transient_figure");
            let entry_pdks_by_target = self.validate_pdks(
                &entry.pdks,
                entry.line,
                "transient_figure",
                &entry_targets,
                &entry_target_lines,
            );
            for t in &entry_targets {
                // The voltage check alone holds a transient's figure: of a
                // layout's circuit, or, on a PDK where it runs on a circuit
                // alone, of a target without a layout's circuit from its
                // schematic, in its circuit-only sign-off, which it must on
                // each of the entry's processes. An entry of none of the
                // target's processes is refused as such (`validate_pdks`).
                let held = self.ctx.readers[t].layout
                    || entry_pdks_by_target.get(t).is_none_or(|pdks| {
                        pdks.iter().all(|pdk| {
                            self.pdk_checks_for(t, pdk)
                                .and_then(|pc| pc.implemented("voltages"))
                                .is_some_and(|rules| rules.circuit)
                        })
                    });
                if !held {
                    self.err(
                        entry.line,
                        format!(
                            "transient_figure: {t} has no layout, whose voltage check alone holds a transient's figure"
                        ),
                    );
                }
                let mut checked_opt_outs: BTreeSet<String> = BTreeSet::new();
                if let Some(pdks) = entry_pdks_by_target.get(t) {
                    for pdk in pdks {
                        if let Some(rules) = self
                            .pdk_checks_for(t, pdk)
                            .and_then(|pc| pc.implemented("voltages"))
                        {
                            let opt_out = rules.opt_out_of("voltages").to_string();
                            if checked_opt_outs.insert(opt_out.clone())
                                && self.unchecked_by_target[t].contains_key(&opt_out)
                            {
                                let whose = if opt_out == "voltages" {
                                    String::new()
                                } else {
                                    format!(", by {opt_out}'s opt-out, which voltages follows,")
                                };
                                self.err(
                                    entry.line,
                                    format!(
                                        "transient_figure: unchecked says{whose} that voltages has nothing to read for {t}, so it holds no transient's figure"
                                    ),
                                );
                            }
                        }
                    }
                }
            }

            let valid_class = match &entry.device_class {
                None => {
                    self.err(entry.line, "transient_figure has no device_class");
                    None
                }
                Some(dc) => {
                    if py_trim(&dc.value).is_empty()
                        || dc.value != py_trim(&dc.value)
                        || dc.value.contains('|')
                        || line_break_name(&dc.value).is_some()
                    {
                        self.err(
                            dc.line,
                            format!(
                                "transient_figure: {} isn't a device class's name, without spaces at its ends, a | or a line break",
                                py_repr(&dc.value)
                            ),
                        );
                        None
                    } else {
                        Some((dc.value.as_str(), dc.line))
                    }
                }
            };

            let label = match &entry.device_class {
                Some(dc) if !py_trim(&dc.value).is_empty() => py_repr(&dc.value),
                _ => "<missing device_class>".to_string(),
            };

            let valid_peak = match &entry.peak {
                None => {
                    self.err(
                        entry.line,
                        format!("transient_figure for {label} has no peak"),
                    );
                    None
                }
                Some(peak) => {
                    if !peak.value.is_finite() || peak.value <= 1.0 {
                        let shown = format_double(peak);
                        self.err(
                            peak.line,
                            format!(
                                "transient_figure for {label} has peak {shown}, not a finite number above 1, the most that a value may be as a ratio to the figure that holds it at DC"
                            ),
                        );
                        None
                    } else {
                        Some(peak.value)
                    }
                }
            };

            let valid_duty = match &entry.duty {
                None => {
                    self.err(
                        entry.line,
                        format!("transient_figure for {label} has no duty"),
                    );
                    None
                }
                Some(duty) => {
                    if !duty.value.is_finite() || duty.value <= 0.0 || duty.value >= 1.0 {
                        let shown = format_double(duty);
                        self.err(
                            duty.line,
                            format!(
                                "transient_figure for {label} has duty {shown}, not a finite fraction above 0 and below 1, the most of a period that a value may stay past the figure that holds it at DC"
                            ),
                        );
                        None
                    } else {
                        Some(duty.value)
                    }
                }
            };

            let entry_why = match &entry.why {
                None => {
                    self.err(
                        entry.line,
                        format!("transient_figure for {label} has a why that is blank"),
                    );
                    String::new()
                }
                Some(w) if py_trim(&w.value).is_empty() => {
                    self.err(
                        w.line,
                        format!("transient_figure for {label} has a why that is blank"),
                    );
                    String::new()
                }
                Some(w) => {
                    if let Some(brk) = line_break_name(&w.value) {
                        self.err(
                            w.line,
                            format!("transient_figure for {label} has a why that has {brk}"),
                        );
                    }
                    w.value.clone()
                }
            };

            let Some((dc, dc_line)) = valid_class else {
                continue;
            };
            for t in &entry_targets {
                let Some(pdks) = entry_pdks_by_target.get(t) else {
                    continue;
                };
                for pdk in pdks {
                    let key = (t.clone(), pdk.clone(), dc.to_string());
                    if let Some(&first_line) = self.seen_transient_figures.get(&key) {
                        self.err(
                            dc_line,
                            format!(
                                "transient_figure: {t} on {pdk} gives a figure for {} more than once (first at line {first_line})",
                                py_repr(dc)
                            ),
                        );
                        continue;
                    }
                    self.seen_transient_figures.insert(key, dc_line);
                    if t == self.ctx.target
                        && let (Some(peak), Some(duty)) = (valid_peak, valid_duty)
                    {
                        self.transient_figures_by_pdk
                            .get_mut(pdk)
                            .expect("target pdk slot exists")
                            .insert(
                                dc.to_string(),
                                ExtractedTransientFigure {
                                    device_class: dc.to_string(),
                                    peak,
                                    duty,
                                    why: entry_why.clone(),
                                    ..Default::default()
                                },
                            );
                    }
                }
            }
        }
    }

    fn known_estimate_names(&self) -> BTreeSet<String> {
        let mut names: BTreeSet<String> = self.estimates().estimates.keys().cloned().collect();
        for target_spec in self.ctx.readers.values() {
            if let Some(by_pdk) = &target_spec.pdk_estimates {
                for ests in by_pdk.values() {
                    names.extend(ests.keys().cloned());
                }
            }
        }
        names
    }

    fn estimate_spec_for(&self, t: &str, pdk: &str, estimate: &str) -> Option<&EstimateSpec> {
        match &self.ctx.readers[t].pdk_estimates {
            Some(by_pdk) => by_pdk.get(pdk).and_then(|ests| ests.get(estimate)),
            None => self
                .estimates()
                .estimates
                .get(estimate)
                .filter(|spec| spec.pdks.iter().any(|p| p == pdk)),
        }
    }

    fn first_estimate_spec(&self, estimate: &str) -> Option<EstimateSpec> {
        if let Some(spec) = self.estimates().estimates.get(estimate) {
            return Some(spec.clone());
        }
        for target_spec in self.ctx.readers.values() {
            if let Some(by_pdk) = &target_spec.pdk_estimates {
                for ests in by_pdk.values() {
                    if let Some(spec) = ests.get(estimate) {
                        return Some(spec.clone());
                    }
                }
            }
        }
        None
    }

    fn target_estimate_spec(&self, t: &str, estimate: &str) -> Option<EstimateSpec> {
        let reader = &self.ctx.readers[t];
        match &reader.pdk_estimates {
            Some(by_pdk) => reader
                .processes
                .iter()
                .find_map(|p| by_pdk.get(p).and_then(|ests| ests.get(estimate)).cloned()),
            None => self.estimates().estimates.get(estimate).cloned(),
        }
    }

    /// The estimate that an `estimate_decline` or an `estimate_override`
    /// names, with its spec, or None, saying why, where it names none or
    /// none declared by any listed PDK.
    fn named_estimate(
        &mut self,
        kind: &str,
        entry_line: usize,
        estimate: &Option<Located<String>>,
    ) -> Option<(String, EstimateSpec)> {
        let Some(named) = estimate else {
            self.err(entry_line, format!("{kind} has no estimate"));
            return None;
        };
        let found = self.first_estimate_spec(&named.value);
        let Some(spec) = found else {
            let known: Vec<String> = self.known_estimate_names().into_iter().collect();
            let known = if known.is_empty() {
                "none".to_string()
            } else {
                known.join(", ")
            };
            self.err(
                named.line,
                format!(
                    "{kind}: {} is no estimate of any listed PDK; those are {known}",
                    py_repr(&named.value)
                ),
            );
            return None;
        };
        Some((named.value.clone(), spec))
    }

    /// The why of an estimate's entry, saying what is wrong with it: blank,
    /// or breaking a line, as it is a line of a test's words.
    fn estimate_why(
        &mut self,
        label: &str,
        entry_line: usize,
        why: &Option<Located<String>>,
    ) -> String {
        match why {
            Some(w) if !py_trim(&w.value).is_empty() => {
                if let Some(brk) = line_break_name(&w.value) {
                    self.err(w.line, format!("{label} has a why that has {brk}"));
                }
                w.value.clone()
            }
            Some(w) => {
                self.err(w.line, format!("{label} has a why that is blank"));
                String::new()
            }
            None => {
                self.err(entry_line, format!("{label} has a why that is blank"));
                String::new()
            }
        }
    }

    /// Whether, on each of `pdks` where `estimate` is a check's figure, a
    /// check that runs on a circuit alone reads it, which a target without a
    /// layout's circuit-only sign-off runs, so that what the target takes of
    /// it rests on something there. Of no such process, as of an entry of
    /// processes that lack the estimate, which is refused as such, it says
    /// nothing against it.
    fn circuit_reads(&self, t: &str, pdks: &[String], estimate: &str, spec: &EstimateSpec) -> bool {
        pdks.iter().all(|pdk| {
            let found = self.estimate_spec_for(t, pdk, estimate).unwrap_or(spec);
            found.fills != "signoff"
                || self.pdk_checks_for(t, pdk).is_some_and(|pc| {
                    found
                        .readers
                        .iter()
                        .any(|reader| pc.implemented(reader).is_some_and(|rules| rules.circuit))
                })
        })
    }

    fn target_has_estimate(&self, t: &str, pdk: &str, estimate: &str, spec: &EstimateSpec) -> bool {
        match &self.ctx.readers[t].pdk_estimates {
            Some(by_pdk) => by_pdk
                .get(pdk)
                .is_some_and(|ests| ests.contains_key(estimate)),
            None => spec.pdks.iter().any(|p| p == pdk),
        }
    }

    fn target_estimate_pdks(&self, t: &str, estimate: &str, spec: &EstimateSpec) -> Vec<String> {
        let reader = &self.ctx.readers[t];
        match &reader.pdk_estimates {
            Some(by_pdk) => reader
                .processes
                .iter()
                .filter(|p| {
                    by_pdk
                        .get(*p)
                        .is_some_and(|ests| ests.contains_key(estimate))
                })
                .cloned()
                .collect(),
            None => spec.pdks.clone(),
        }
    }

    /// Each target's processes on which an estimate's entry applies: those
    /// that it names, or, of none, each of the target's that has the
    /// estimate, saying what is wrong where a process lacks it, or the
    /// target takes it where nothing would rest on it: a mismatch without a
    /// spec, whose Monte Carlo samples would deal it, a finger's stress
    /// without a spec and a layout, as only an extracted netlist's fingers
    /// take it, and a check's figure without a layout, as only a layout's
    /// checks hold it, but those that run on a circuit alone, which a
    /// target without a layout's circuit-only sign-off runs.
    #[allow(clippy::too_many_arguments)]
    fn estimate_pdks(
        &mut self,
        kind: &str,
        entry_line: usize,
        pdks: &[Located<String>],
        targets: &[String],
        target_lines: &BTreeMap<String, usize>,
        estimate: &str,
        spec: &EstimateSpec,
    ) -> BTreeMap<String, Vec<String>> {
        let explicit = !pdks.is_empty();
        let by_target = self.validate_pdks(pdks, entry_line, kind, targets, target_lines);
        let its = spec.pdks.join(", ");
        let mut all_by_pdk: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut lacking_by_pdk: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut found = BTreeMap::new();
        for t in targets {
            let line = target_lines.get(t).copied().unwrap_or(entry_line);
            let t_spec = self.ctx.readers[t].clone();
            let candidates = by_target.get(t).cloned().unwrap_or_default();
            let kept: Vec<String> = candidates
                .iter()
                .filter(|pdk| self.target_has_estimate(t, pdk, estimate, spec))
                .cloned()
                .collect();
            let fills_to_check: Vec<String> = if !kept.is_empty() {
                let mut seen = BTreeSet::new();
                kept.iter()
                    .map(|pdk| {
                        self.estimate_spec_for(t, pdk, estimate)
                            .map_or_else(|| spec.fills.clone(), |s| s.fills.clone())
                    })
                    .filter(|fills| seen.insert(fills.clone()))
                    .collect()
            } else {
                vec![
                    self.target_estimate_spec(t, estimate)
                        .map_or_else(|| spec.fills.clone(), |s| s.fills),
                ]
            };
            for fills in fills_to_check {
                let problem = match fills.as_str() {
                    "mismatch" if !t_spec.spec => Some(format!(
                        "is a mismatch, which only a spec's Monte Carlo samples deal, but {t} has no spec"
                    )),
                    "stress" if !(t_spec.spec && t_spec.layout) => Some(format!(
                        "is a finger's stress, which only a spec's simulations after layout give, but {t} has no {}",
                        if t_spec.spec { "layout" } else { "spec" }
                    )),
                    "signoff"
                        if !t_spec.layout && !self.circuit_reads(t, &kept, estimate, spec) =>
                    {
                        Some(format!(
                            "is a check's figure, which only a layout's checks hold, but {t} has no layout"
                        ))
                    }
                    _ => None,
                };
                if let Some(problem) = problem {
                    self.err(line, format!("{kind}: {t}'s {estimate} {problem}"));
                }
            }
            if explicit {
                for pdk in &candidates {
                    all_by_pdk.entry(pdk.clone()).or_default().push(t.clone());
                    if !self.target_has_estimate(t, pdk, estimate, spec) {
                        lacking_by_pdk
                            .entry(pdk.clone())
                            .or_default()
                            .push(t.clone());
                    }
                }
            } else if kept.is_empty() && !t_spec.processes.is_empty() {
                let its_for_target = self.target_estimate_pdks(t, estimate, spec);
                let suffix = if its_for_target.is_empty() {
                    String::new()
                } else {
                    format!(": it is {}'s", its_for_target.join(", "))
                };
                self.err(
                    line,
                    format!(
                        "{kind}: {t}'s {estimate} is no estimate of {}{suffix}",
                        t_spec.processes.join(" or ")
                    ),
                );
            }
            found.insert(t.clone(), kept);
        }
        for (pdk, lacking_targets) in lacking_by_pdk {
            let line = pdks
                .iter()
                .find(|p| p.value == pdk)
                .map_or(entry_line, |p| p.line);
            let all_for_pdk = &all_by_pdk[&pdk];
            let all_global = lacking_targets
                .iter()
                .all(|t| self.ctx.readers[t].pdk_estimates.is_none());
            if all_global && lacking_targets.len() == all_for_pdk.len() {
                self.err(
                    line,
                    format!("{kind}: {estimate} is no estimate of {pdk}: it is {its}'s"),
                );
            } else if lacking_targets.len() == all_for_pdk.len() {
                let first_has = self.target_estimate_pdks(&lacking_targets[0], estimate, spec);
                let same_has = lacking_targets[1..]
                    .iter()
                    .all(|t| self.target_estimate_pdks(t, estimate, spec) == first_has);
                if same_has {
                    let suffix = if first_has.is_empty() {
                        String::new()
                    } else {
                        format!(": it is {}'s", first_has.join(", "))
                    };
                    self.err(
                        line,
                        format!("{kind}: {estimate} is no estimate of {pdk}{suffix}"),
                    );
                } else {
                    for t in lacking_targets {
                        let t_has = self.target_estimate_pdks(&t, estimate, spec);
                        let suffix = if t_has.is_empty() {
                            String::new()
                        } else {
                            format!(": it is {}'s", t_has.join(", "))
                        };
                        self.err(
                            line,
                            format!("{kind}: {t}'s {estimate} is no estimate of {pdk}{suffix}"),
                        );
                    }
                }
            } else {
                for t in lacking_targets {
                    let t_has = self.target_estimate_pdks(&t, estimate, spec);
                    let suffix = if t_has.is_empty() {
                        String::new()
                    } else {
                        format!(": it is {}'s", t_has.join(", "))
                    };
                    self.err(
                        line,
                        format!("{kind}: {t}'s {estimate} is no estimate of {pdk}{suffix}"),
                    );
                }
            }
        }
        found
    }

    fn validate_estimate_declines(&mut self, entries: &[ParsedEstimateDecline]) {
        const KIND: &str = "estimate_decline";
        for entry in entries {
            let (targets, _, target_lines) = self.resolve_entry_targets(&entry.targets, KIND);
            let named = self.named_estimate(KIND, entry.line, &entry.estimate);
            let label = match &named {
                Some((estimate, _)) => format!("{KIND} of {estimate}"),
                None => format!("{KIND} of <unknown estimate>"),
            };
            let why = self.estimate_why(&label, entry.line, &entry.why);
            let Some((estimate, spec)) = named else {
                continue;
            };
            let pdks_by_target = self.estimate_pdks(
                KIND,
                entry.line,
                &entry.pdks,
                &targets,
                &target_lines,
                &estimate,
                &spec,
            );
            for (t, pdks) in pdks_by_target {
                for pdk in pdks {
                    let key = (t.clone(), pdk.clone(), estimate.clone());
                    if let Some((_, first)) = self.declined_estimates.get(&key) {
                        let first = *first;
                        self.err(
                            entry.line,
                            format!(
                                "{KIND}: {t} on {pdk} declines {estimate} more than once (first at line {first})"
                            ),
                        );
                        continue;
                    }
                    self.declined_estimates
                        .insert(key, (why.clone(), entry.line));
                }
            }
        }
    }

    /// An override's figures, as validated against its estimate's spec, or
    /// None, saying what is wrong: a rule, which states no figure; of an
    /// estimate of one figure, its `value`, a number above 0 in its unit, and
    /// at most 1 of a column that the pool's planning reads; of one of
    /// several, a `figure` for each that the target gives its own for, by a
    /// name of the estimate's, each once, with a number above 0.
    fn override_figures(
        &mut self,
        label: &str,
        entry: &ParsedEstimateOverride,
        estimate: &str,
        spec: &EstimateSpec,
    ) -> Option<(Option<f64>, BTreeMap<String, f64>)> {
        let unit = &spec.unit;
        if unit.is_empty() {
            self.err(
                entry.line,
                format!(
                    "{label}: {estimate} is a rule, which states no figure to give in its place: a target declines it, or lists what falls short of it"
                ),
            );
            return None;
        }
        if !spec.figures.is_empty() {
            let several = spec.figures.join(", ");
            if let Some(value) = &entry.value {
                self.err(
                    value.line,
                    format!(
                        "{label} gives value {}, but {estimate} has several figures, {several}: give a figure, its name and value in {unit}, for each that the target gives its own figure for",
                        format_double(value)
                    ),
                );
                return None;
            }
            if entry.figures.is_empty() {
                self.err(
                    entry.line,
                    format!(
                        "{label} gives no figure, but {estimate} has several figures, {several}: give a figure, its name and value in {unit}, for each that the target gives its own figure for"
                    ),
                );
                return None;
            }
            let mut figures = BTreeMap::new();
            let mut lines: BTreeMap<String, usize> = BTreeMap::new();
            let mut valid = true;
            for figure in &entry.figures {
                let Some(name) = self.figure_name(label, figure, estimate, spec) else {
                    valid = false;
                    continue;
                };
                if let Some(first) = lines.get(&name) {
                    let first = *first;
                    self.err(
                        figure.line,
                        format!(
                            "{label} gives figure {} more than once (first at line {first})",
                            py_repr(&name)
                        ),
                    );
                    valid = false;
                    continue;
                }
                lines.insert(name.clone(), figure.line);
                match &figure.value {
                    None => {
                        self.err(
                            figure.line,
                            format!("{label} gives figure {} no value", py_repr(&name)),
                        );
                        valid = false;
                    }
                    Some(value) if !value.value.is_finite() || value.value <= 0.0 => {
                        self.err(
                            value.line,
                            format!(
                                "{label} gives {} {}, not a number above 0 in {unit}, the estimate's unit",
                                name,
                                format_double(value)
                            ),
                        );
                        valid = false;
                    }
                    Some(value) => {
                        figures.insert(name, value.value);
                    }
                }
            }
            return valid.then_some((None, figures));
        }
        if !entry.figures.is_empty() {
            let names: Vec<String> = entry
                .figures
                .iter()
                .map(|f| {
                    f.name
                        .as_ref()
                        .map_or("<no name>".to_string(), |n| py_repr(&n.value))
                })
                .collect();
            self.err(
                entry.figures[0].line,
                format!(
                    "{label} names figure {}, but {estimate} has one figure, named by the estimate alone: give value, a number in {unit}",
                    names.join(", ")
                ),
            );
            return None;
        }
        let Some(value) = &entry.value else {
            self.err(
                entry.line,
                format!("{label} has no value, the target's figure in place of the estimate's"),
            );
            return None;
        };
        let shown = format_double(value);
        if !value.value.is_finite() || value.value <= 0.0 {
            self.err(
                value.line,
                format!(
                    "{label} has value {shown}, not a number above 0 in {unit}, the estimate's unit; a target that wants none declines the estimate"
                ),
            );
            return None;
        }
        if spec.plans && value.value > 1.0 {
            self.err(
                value.line,
                format!(
                    "{label} has value {shown}, above 1 in {unit}: a column above the PDK's hottest holds no wire or cut more loosely than the hottest, as a limit falls with temperature"
                ),
            );
            return None;
        }
        Some((Some(value.value), BTreeMap::new()))
    }

    /// The name of an override's figure of an estimate of several, or None,
    /// saying what is wrong: none, or none of the estimate's figures.
    fn figure_name(
        &mut self,
        label: &str,
        figure: &ParsedEstimateFigure,
        estimate: &str,
        spec: &EstimateSpec,
    ) -> Option<String> {
        let Some(name) = &figure.name else {
            self.err(figure.line, format!("{label} gives a figure with no name"));
            return None;
        };
        if !spec.figures.contains(&name.value) {
            self.err(
                name.line,
                format!(
                    "{label} names {}, which is no figure of {estimate}; its figures are {}",
                    py_repr(&name.value),
                    spec.figures.join(", ")
                ),
            );
            return None;
        }
        Some(name.value.clone())
    }

    fn validate_estimate_overrides(&mut self, entries: &[ParsedEstimateOverride]) {
        const KIND: &str = "estimate_override";
        for entry in entries {
            let (targets, _, target_lines) = self.resolve_entry_targets(&entry.targets, KIND);
            let named = self.named_estimate(KIND, entry.line, &entry.estimate);
            let label = match &named {
                Some((estimate, _)) => format!("{KIND} of {estimate}"),
                None => format!("{KIND} of <unknown estimate>"),
            };
            let why = self.estimate_why(&label, entry.line, &entry.why);
            let Some((estimate, spec)) = named else {
                continue;
            };
            let pdks_by_target = self.estimate_pdks(
                KIND,
                entry.line,
                &entry.pdks,
                &targets,
                &target_lines,
                &estimate,
                &spec,
            );
            if pdks_by_target.values().all(Vec::is_empty) {
                let _ = self.override_figures(&label, entry, &estimate, &spec);
                continue;
            }
            #[allow(clippy::type_complexity)]
            let mut validated_by_shape: BTreeMap<
                (String, Vec<String>, bool),
                Option<(Option<f64>, BTreeMap<String, f64>)>,
            > = BTreeMap::new();
            for (t, pdks) in pdks_by_target {
                for pdk in pdks {
                    let pdk_spec = self
                        .estimate_spec_for(&t, &pdk, &estimate)
                        .cloned()
                        .unwrap_or_else(|| spec.clone());
                    let shape = (
                        pdk_spec.unit.clone(),
                        pdk_spec.figures.clone(),
                        pdk_spec.plans,
                    );
                    let figures = if let Some(cached) = validated_by_shape.get(&shape) {
                        cached.clone()
                    } else {
                        let checked = self.override_figures(&label, entry, &estimate, &pdk_spec);
                        validated_by_shape.insert(shape, checked.clone());
                        checked
                    };
                    let Some((value, figures)) = figures else {
                        continue;
                    };
                    let key = (t.clone(), pdk.clone(), estimate.clone());
                    if let Some((_, first)) = self.overridden_estimates.get(&key) {
                        let first = *first;
                        self.err(
                            entry.line,
                            format!(
                                "{KIND}: {t} on {pdk} overrides {estimate} more than once (first at line {first})"
                            ),
                        );
                        continue;
                    }
                    self.overridden_estimates.insert(
                        key,
                        (
                            Override {
                                why: why.clone(),
                                value,
                                figures,
                            },
                            entry.line,
                        ),
                    );
                }
            }
        }
    }

    /// No target both declines and overrides an estimate on a process.
    fn validate_estimates_taken_once(&mut self) {
        let both: Vec<((String, String, String), usize, usize)> = self
            .overridden_estimates
            .iter()
            .filter_map(|(key, (_, line))| {
                self.declined_estimates
                    .get(key)
                    .map(|(_, declined_line)| (key.clone(), *line, *declined_line))
            })
            .collect();
        for ((t, pdk, estimate), line, declined_line) in both {
            self.err(
                line,
                format!(
                    "estimate_override: {t} on {pdk} overrides {estimate}, which it declines too (line {declined_line}): a target declines an estimate or gives its own figure in its place, not both"
                ),
            );
        }
    }

    /// What the target takes of each kind of estimate on each of its
    /// processes, without reasons, and of the estimates that each reader
    /// reads, with them (`Extracted::taken`, `Extracted::reasons`).
    #[allow(clippy::type_complexity)]
    fn extracted_estimates(
        &self,
    ) -> (
        BTreeMap<(String, String), TakenEstimates>,
        BTreeMap<(String, String), EstimateReasons>,
    ) {
        let target = self.ctx.target;
        let estimates = self.estimates();
        let mut taken = BTreeMap::new();
        let mut reasons = BTreeMap::new();
        for pdk in &self.ctx.readers[target].processes {
            let declined: Vec<(&String, &String)> = self
                .declined_estimates
                .iter()
                .filter(|((t, p, _), _)| t == target && p == pdk)
                .map(|((_, _, estimate), (why, _))| (estimate, why))
                .collect();
            let overridden: Vec<(&String, &Override)> = self
                .overridden_estimates
                .iter()
                .filter(|((t, p, _), _)| t == target && p == pdk)
                .map(|((_, _, estimate), (found, _))| (estimate, found))
                .collect();
            let kind_of = |estimate: &str| {
                self.estimate_spec_for(target, pdk, estimate)
                    .and_then(EstimateSpec::kind)
            };
            let of_a_check = |estimate: &str| {
                self.estimate_spec_for(target, pdk, estimate)
                    .is_some_and(|spec| spec.fills == "signoff")
            };
            for kind in ESTIMATE_KINDS {
                taken.insert(
                    (pdk.clone(), kind.to_string()),
                    TakenEstimates {
                        declined: declined
                            .iter()
                            .filter(|(estimate, _)| kind_of(estimate) == Some(kind))
                            .map(|(estimate, _)| (*estimate).clone())
                            .collect(),
                        overridden: overridden
                            .iter()
                            .filter(|(estimate, _)| kind_of(estimate) == Some(kind))
                            .filter_map(|(estimate, found)| {
                                found.value.map(|value| TakenEstimate {
                                    estimate: (*estimate).clone(),
                                    value,
                                    ..Default::default()
                                })
                            })
                            .collect(),
                        ..Default::default()
                    },
                );
            }
            let build_reasons = |matches_reader: &dyn Fn(&str) -> bool| EstimateReasons {
                declined: declined
                    .iter()
                    .filter(|(estimate, _)| matches_reader(estimate))
                    .map(|(estimate, why)| ExtractedEstimateDecline {
                        estimate: (*estimate).clone(),
                        why: (*why).clone(),
                        ..Default::default()
                    })
                    .collect(),
                overridden: overridden
                    .iter()
                    .filter(|(estimate, _)| matches_reader(estimate))
                    .map(|(estimate, found)| {
                        let figures: Vec<ExtractedEstimateFigure> = if !of_a_check(estimate) {
                            Vec::new()
                        } else if let Some(value) = found.value {
                            vec![ExtractedEstimateFigure {
                                name: String::new(),
                                value,
                                ..Default::default()
                            }]
                        } else {
                            found
                                .figures
                                .iter()
                                .map(|(name, value)| ExtractedEstimateFigure {
                                    name: name.clone(),
                                    value: *value,
                                    ..Default::default()
                                })
                                .collect()
                        };
                        ExtractedEstimateOverride {
                            estimate: (*estimate).clone(),
                            why: found.why.clone(),
                            figures,
                            ..Default::default()
                        }
                    })
                    .collect(),
                ..Default::default()
            };
            if !estimates.readers.is_empty() {
                for (reader, reads) in &estimates.readers {
                    reasons.insert(
                        (pdk.clone(), reader.clone()),
                        build_reasons(&|estimate| reads.contains(estimate)),
                    );
                }
            } else {
                for reader in ESTIMATE_REASON_READERS {
                    reasons.insert(
                        (pdk.clone(), reader.to_string()),
                        build_reasons(&|estimate| match reader {
                            "spec" => {
                                self.estimate_spec_for(target, pdk, estimate)
                                    .is_some_and(|spec| {
                                        spec.fills == "mismatch" || spec.fills == "stress"
                                    })
                            }
                            "signoff" => of_a_check(estimate),
                            "table" => self.estimate_spec_for(target, pdk, estimate).is_some(),
                            _ => false,
                        }),
                    );
                }
            }
        }
        (taken, reasons)
    }

    fn validate_unfinished(&mut self) {
        let actual_pdks: BTreeSet<String> = self.actual_unfinished.keys().cloned().collect();
        for pdk in actual_pdks.difference(self.ctx.unfinished_pdks) {
            let (first_line, check, item_name) = &self.actual_unfinished[pdk][0];
            let first_line = *first_line;
            let msg = format!(
                "{} on {pdk} lists {check}'s {}, which marks it unfinished, but {pdk} is not declared in unfinished",
                self.ctx.target,
                py_repr(item_name)
            );
            self.err(first_line, msg);
        }
        for pdk in self.ctx.unfinished_pdks.difference(&actual_pdks) {
            self.err(
                1,
                format!(
                    "{} declares unfinished on {pdk}, but lists no unfinished check there",
                    self.ctx.target
                ),
            );
        }
    }

    fn finish(self) -> (Vec<String>, Extracted) {
        let target_processes = &self.ctx.readers[self.ctx.target].processes;
        let unchecked_for_target = &self.unchecked_by_target[self.ctx.target];

        let mut checks = BTreeMap::new();
        for pdk in target_processes {
            let Some(pc) = self.pdk_checks_for(self.ctx.target, pdk) else {
                continue;
            };
            for (check, rules) in pc.implemented_entries() {
                let items = self.items_by_pdk_check[&(pdk.clone(), check.to_string())]
                    .values()
                    .cloned()
                    .collect();
                // A check that follows another's opt-out has that entry's
                // reason, as its test and the tables read it.
                let unchecked_why = unchecked_for_target
                    .get(rules.opt_out_of(check))
                    .map(|(why, _)| why.clone());
                checks.insert(
                    (pdk.clone(), check.to_string()),
                    CheckExceptions {
                        check: check.to_string(),
                        items,
                        unchecked_why,
                        ..Default::default()
                    },
                );
            }
        }
        let opt_outs: BTreeMap<String, String> = unchecked_for_target
            .iter()
            .map(|(k, (why, _))| (k.clone(), why.clone()))
            .collect();

        let mut guidelines = BTreeMap::new();
        for pdk in target_processes {
            let declines = self.declines_by_pdk[pdk].values().cloned().collect();
            guidelines.insert(
                pdk.clone(),
                GuidelineDeclines {
                    declines,
                    ..Default::default()
                },
            );
        }

        let mut transient_figures = BTreeMap::new();
        for pdk in target_processes {
            let figures = self.transient_figures_by_pdk[pdk]
                .values()
                .cloned()
                .collect();
            transient_figures.insert(
                pdk.clone(),
                TransientFigures {
                    figures,
                    ..Default::default()
                },
            );
        }

        let (taken, reasons) = self.extracted_estimates();

        let mut effective_inputs = BTreeMap::new();
        let target = self.ctx.target;
        for pdk in target_processes {
            let declined: Vec<String> = self
                .declined_estimates
                .iter()
                .filter(|((t, p, _), _)| t == target && p == pdk)
                .map(|((_, _, estimate), _)| estimate.clone())
                .collect();
            let overridden: Vec<EffectiveEstimateOverride> = self
                .overridden_estimates
                .iter()
                .filter(|((t, p, _), _)| t == target && p == pdk)
                .map(|((_, _, estimate), (found, _))| {
                    let figures = if let Some(value) = found.value {
                        vec![ExtractedEstimateFigure {
                            name: String::new(),
                            value,
                            ..Default::default()
                        }]
                    } else {
                        found
                            .figures
                            .iter()
                            .map(|(name, value)| ExtractedEstimateFigure {
                                name: name.clone(),
                                value: *value,
                                ..Default::default()
                            })
                            .collect()
                    };
                    EffectiveEstimateOverride {
                        estimate: estimate.clone(),
                        figures,
                        ..Default::default()
                    }
                })
                .collect();
            let eff_transients: Vec<EffectiveTransientFigure> = self.transient_figures_by_pdk[pdk]
                .values()
                .map(|tf| EffectiveTransientFigure {
                    device_class: tf.device_class.clone(),
                    peak: tf.peak,
                    duty: tf.duty,
                    ..Default::default()
                })
                .collect();
            let mut unchecked_set: BTreeSet<String> = BTreeSet::new();
            if let Some(pc) = self.pdk_checks_for(target, pdk) {
                for (check, rules) in pc.implemented_entries() {
                    if unchecked_for_target.contains_key(rules.opt_out_of(check)) {
                        unchecked_set.insert(check.to_string());
                    }
                }
                for pool_key in &pc.pool_opt_outs {
                    if unchecked_for_target.contains_key(pool_key) {
                        unchecked_set.insert(pool_key.clone());
                    }
                }
            }
            effective_inputs.insert(
                pdk.clone(),
                EffectiveInputs {
                    declined,
                    overridden,
                    transient_figures: eff_transients,
                    unchecked: unchecked_set.into_iter().collect(),
                    ..Default::default()
                },
            );
        }

        (
            self.problems,
            Extracted {
                checks,
                opt_outs,
                guidelines,
                transient_figures,
                taken,
                reasons,
                effective_inputs,
            },
        )
    }
}

fn check_target_in_readers(ctx: &ValidationContext<'_>) -> Result<(), String> {
    if !ctx.readers.contains_key(ctx.target) {
        let sorted = ctx.readers.keys().cloned().collect::<Vec<_>>().join(", ");
        return Err(format!(
            "target {} is not in readers ({sorted})",
            py_repr(ctx.target)
        ));
    }
    Ok(())
}

fn validate_and_extract_parsed(
    parsed: &ParsedFile,
    ctx: &ValidationContext<'_>,
) -> Result<(Vec<String>, Extracted), String> {
    check_target_in_readers(ctx)?;
    let mut validator = Validator::new(ctx);
    validator.validate_top_targets(&parsed.targets);
    validator.validate_unchecked(&parsed.unchecked);
    validator.validate_known_violations(&parsed.known_violations);
    validator.validate_guideline_declines(&parsed.guideline_declines);
    validator.validate_transient_figures(&parsed.transient_figures);
    validator.validate_estimate_declines(&parsed.estimate_declines);
    validator.validate_estimate_overrides(&parsed.estimate_overrides);
    validator.validate_estimates_taken_once();
    validator.validate_unfinished();
    Ok(validator.finish())
}

fn parsed_from_message(msg: &Exceptions) -> ParsedFile {
    let convert_entry = |e: &exceptions_rust_proto::ledare::ExceptionEntry| ParsedEntry {
        line: 1,
        subject: match &e.subject {
            Some(exception_entry::Subject::Check(c)) => Some(Subject::Check(Located {
                value: c.clone(),
                line: 1,
            })),
            Some(exception_entry::Subject::Guideline(g)) => Some(Subject::Guideline(Located {
                value: g.clone(),
                line: 1,
            })),
            None => None,
        },
        pdks: e
            .pdk
            .iter()
            .map(|p| Located {
                value: p.clone(),
                line: 1,
            })
            .collect(),
        targets: e
            .target
            .iter()
            .map(|t| Located {
                value: t.clone(),
                line: 1,
            })
            .collect(),
        why: e.why.as_ref().map(|w| Located {
            value: w.clone(),
            line: 1,
        }),
        items: e
            .item
            .iter()
            .map(|it| ParsedItem {
                line: 1,
                name: it.name.as_ref().map(|n| Located {
                    value: n.clone(),
                    line: 1,
                }),
                at_most: it.at_most.map(|v| ParsedDouble {
                    value: v,
                    raw: None,
                    line: 1,
                }),
                targets: it
                    .target
                    .iter()
                    .map(|t| Located {
                        value: t.clone(),
                        line: 1,
                    })
                    .collect(),
            })
            .collect(),
        outputs: e
            .output
            .iter()
            .map(|o| ParsedOutput {
                line: 1,
                name: o.name.as_ref().map(|n| Located {
                    value: n.clone(),
                    line: 1,
                }),
                count: o.count.map(|c| Located { value: c, line: 1 }),
            })
            .collect(),
    };

    ParsedFile {
        targets: msg
            .target
            .iter()
            .map(|t| Located {
                value: t.clone(),
                line: 1,
            })
            .collect(),
        known_violations: msg.known_violation.iter().map(convert_entry).collect(),
        guideline_declines: msg.guideline_decline.iter().map(convert_entry).collect(),
        unchecked: msg
            .unchecked
            .iter()
            .map(|u| ParsedUnchecked {
                line: 1,
                check: u.check.as_ref().map(|c| Located {
                    value: c.clone(),
                    line: 1,
                }),
                targets: u
                    .target
                    .iter()
                    .map(|t| Located {
                        value: t.clone(),
                        line: 1,
                    })
                    .collect(),
                why: u.why.as_ref().map(|w| Located {
                    value: w.clone(),
                    line: 1,
                }),
            })
            .collect(),
        transient_figures: msg
            .transient_figure
            .iter()
            .map(|tf| ParsedTransientFigure {
                line: 1,
                pdks: tf
                    .pdk
                    .iter()
                    .map(|p| Located {
                        value: p.clone(),
                        line: 1,
                    })
                    .collect(),
                targets: tf
                    .target
                    .iter()
                    .map(|t| Located {
                        value: t.clone(),
                        line: 1,
                    })
                    .collect(),
                device_class: tf.device_class.as_ref().map(|dc| Located {
                    value: dc.clone(),
                    line: 1,
                }),
                peak: tf.peak.map(|v| ParsedDouble {
                    value: v,
                    raw: None,
                    line: 1,
                }),
                duty: tf.duty.map(|v| ParsedDouble {
                    value: v,
                    raw: None,
                    line: 1,
                }),
                why: tf.why.as_ref().map(|w| Located {
                    value: w.clone(),
                    line: 1,
                }),
            })
            .collect(),
        estimate_declines: msg
            .estimate_decline
            .iter()
            .map(|d| ParsedEstimateDecline {
                line: 1,
                pdks: d.pdk.iter().map(|p| located(p)).collect(),
                targets: d.target.iter().map(|t| located(t)).collect(),
                estimate: d.estimate.as_deref().map(located),
                why: d.why.as_deref().map(located),
            })
            .collect(),
        estimate_overrides: msg
            .estimate_override
            .iter()
            .map(|o| ParsedEstimateOverride {
                line: 1,
                pdks: o.pdk.iter().map(|p| located(p)).collect(),
                targets: o.target.iter().map(|t| located(t)).collect(),
                estimate: o.estimate.as_deref().map(located),
                value: o.value.map(|v| ParsedDouble {
                    value: v,
                    raw: None,
                    line: 1,
                }),
                figures: o
                    .figure
                    .iter()
                    .map(|f| ParsedEstimateFigure {
                        line: 1,
                        name: f.name.as_deref().map(located),
                        value: f.value.map(|v| ParsedDouble {
                            value: v,
                            raw: None,
                            line: 1,
                        }),
                    })
                    .collect(),
                why: o.why.as_deref().map(located),
            })
            .collect(),
    }
}

/// `value` at line 1, as an in-memory message's fields are.
fn located(value: &str) -> Located<String> {
    Located {
        value: value.to_string(),
        line: 1,
    }
}

/// Returns all syntax or semantic problems in `text`, each prefixed with
/// `<source>:<line>: `.
///
/// Returns `Err` only if `ctx.target` is not in `ctx.readers` (caller bug).
pub fn parse_problems(text: &str, ctx: &ValidationContext<'_>) -> Result<Vec<String>, String> {
    check_target_in_readers(ctx)?;
    let parsed = match parse_exceptions(text) {
        Ok(parsed) => parsed,
        Err(err) => {
            let line = if err.line > 0 { err.line } else { 1 };
            return Ok(vec![format_error(ctx.source, line, &err.message)]);
        }
    };
    let (problems, _) = validate_and_extract_parsed(&parsed, ctx)?;
    Ok(problems)
}

/// Parses, validates, and extracts `text`; returns `ExceptionsError` on any
/// syntax, semantic, or invalid-target problem.
pub fn parse_and_extract(
    text: &str,
    ctx: &ValidationContext<'_>,
) -> Result<Extracted, ExceptionsError> {
    check_target_in_readers(ctx).map_err(|msg| ExceptionsError::new(vec![msg]))?;
    let parsed = parse_exceptions(text).map_err(|err| {
        let line = if err.line > 0 { err.line } else { 1 };
        ExceptionsError::new(vec![format_error(ctx.source, line, &err.message)])
    })?;
    let (problems, extracted) =
        validate_and_extract_parsed(&parsed, ctx).map_err(|msg| ExceptionsError::new(vec![msg]))?;
    if !problems.is_empty() {
        return Err(ExceptionsError::new(problems));
    }
    Ok(extracted)
}

/// Validates an in-memory `ledare.Exceptions` proto (lines default to 1).
pub fn validate_message(
    message: &Exceptions,
    ctx: &ValidationContext<'_>,
) -> Result<Vec<String>, String> {
    let parsed = parsed_from_message(message);
    let (problems, _) = validate_and_extract_parsed(&parsed, ctx)?;
    Ok(problems)
}

/// Returns a `CheckExceptions` holding only whether `check` opts out.
///
/// Omits all items and replaces any opt-out reason with a fixed marker
/// (`"unchecked"`) so edits to shortfall reasons or opt-out wording keep the
/// output bytes identical for consumers that only test opt-out status.
pub fn opt_out_message(extracted: &Extracted, check: &str) -> CheckExceptions {
    let opted_out = extracted.opt_outs.contains_key(check)
        || extracted
            .checks
            .iter()
            .any(|((_, msg_check), msg)| msg_check == check && msg.unchecked_why.is_some());
    CheckExceptions {
        check: check.to_string(),
        unchecked_why: opted_out.then(|| "unchecked".to_string()),
        ..Default::default()
    }
}

/// Returns a reason-free copy of `inputs` with `unchecked` cleared: what a
/// `ledare_variant(inherit_estimates = True)` inherits from its base block
/// (declined estimates, scalar and named overrides, and transient figures),
/// without ever leaking the base block's `unchecked` opt-outs.
pub fn inheritable_effective_inputs(inputs: &EffectiveInputs) -> EffectiveInputs {
    EffectiveInputs {
        declined: inputs.declined.clone(),
        overridden: inputs.overridden.clone(),
        transient_figures: inputs.transient_figures.clone(),
        unchecked: Vec::new(),
        ..Default::default()
    }
}
