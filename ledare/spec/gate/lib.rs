// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Lists and compares simulation pools' merged plans and solver requests, for
//! the solver gate (docs/internal/simulations.md, "Measuring a pool").
//!
//! In strict mode (`list`), for each selected pool the listing decodes every
//! stage's merged `stage_<n>.binpb` (`ledare.spec.Preparation`), writes
//! `Preparation.identity` on its own line apart from the SHA-256 of the decoded
//! plan without its identity, and the SHA-256 of the plan without what binds
//! it to its identity either (`plan_without_bound_identity_sha256`), so that
//! `compare` reports a plan that differs only there apart from other
//! differences, and hashes every file in `requests_<n>` and
//! `mismatch_requests_<n>` named by that merged plan. It never scans a
//! directory in `bazel-bin`, so stale files left by earlier builds cannot enter
//! the listing.
//!
//! In pairing mode (`list --pairing`), the listing is written as a binary
//! `PoolListing` (`.binpb`) carrying every stage's full decoded `Preparation`
//! (`Stage.plan`, with `identity` cleared), authenticated `MismatchMember`
//! records for dealt Monte Carlo pairing (Decided 4 of
//! `docs/proposals/done/measurement_api.md`), and a bound `ExecutionLog` captured
//! directly from the same build invocation. Every stage manifest and request
//! file is authenticated against the current build's BEP `gate_artifacts` tree
//! inventory and BEP SHA-256 digests, and every combined mismatch session is
//! unmerged and re-merged through `preparation_merge::combined_request` for
//! exact byte equality. Each stage's results are the solver target's, keyed
//! by their requests in the configuration of the stage's round, which the
//! stage's results' target, `<pool>_results_<n>`, gives, and which the
//! pairing listing builds too (`STAGE_RESULTS_RULE_KIND`).
//!
//! `held` lists what step 6 of `docs/proposals/pdk_packages.md` holds equal of
//! the pools across a change of their results' format, every session's every
//! file among it, of today's format (held.rs), each column's identity of the
//! gate's own resolver (resolve.rs, the crate `pool_gate_resolve`);
//! `compare-held` compares two such listings by place (compare_held.rs).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write as _};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Enumeration, Message, MessageField};
use calibration_rust_proto::ledare::{CalibrationBatch, CalibrationPlan, CalibrationState};
use gate_rust_proto::ledare::spec::gate::{
    ExecutionLog, MismatchMember, Pool, PoolKind, PoolListing, RequestDigest, SimulateAction, Stage,
};
use lowered_proto::ledare::toolbox::ngspice::{
    LoweredOutput as ProstOutput, LoweredRequest as ProstSessionRequest,
};
use preparation_rust_proto::ledare::spec::{CombinedSession, Preparation, PreparedInvocation};
use prost::Message as ProstMessage;
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;
use session_buffa_proto::ledare::sim::SessionRequest as BuffaSessionRequest;
use sha2::{Digest, Sha256};

pub mod cli;
pub mod compare_held;
pub mod held;

#[cfg(test)]
mod compare_held_tests;
#[cfg(test)]
mod held_tests;
#[cfg(test)]
mod resolve_tests;
#[cfg(test)]
mod tests;

/// The default target scope queried when no patterns (or only exclusions) are
/// given: every spec check's and sign-off pool of `//blocks/...`, `//ledare/...`
/// and `//framework_tests/...`.
pub const DEFAULT_SCOPE: &str = "//blocks/... + //ledare/... + //framework_tests/...";

/// Bazel `kind(...)` pattern matching all four simulation pool rule kinds in
/// `ledare/spec/simulation.bzl`, never matching by target name.
pub const POOL_RULE_KIND: &str = "^(spec|symmetry|electromigration|channel)_simulations rule$";

/// Bazel tag excluding wiring-only test fixtures (whose stand-in planners or
/// mergers are never executed) from `pool_gate` queries. It excludes only
/// targets under `EXCLUDE_TAG_PACKAGES`; elsewhere the pool stays listed and
/// `UNLISTED_ASPECT` refuses the tag, so it can't hide a block's pool.
pub const EXCLUDE_TAG: &str = "no-pool-gate";

/// The label prefix of the packages whose pools `EXCLUDE_TAG` may exclude,
/// matching `_EXCLUDE_TAG_PACKAGE` in `ledare/spec/gate/unlisted.bzl`.
pub const EXCLUDE_TAG_PACKAGES: &str = "//ledare/tests/";

/// Starlark aspect passed to `bazel build` so unlisted layout pools
/// (`SimulationsInfo.listed == False`) declare an explicit BEP output group
/// (`UNLISTED_OUTPUT_GROUP`) without adding actions to the pool targets.
pub const UNLISTED_ASPECT: &str = "//ledare/spec/gate:unlisted.bzl%unlisted_pool";

/// Output group populated by `UNLISTED_ASPECT` only for pools whose
/// `SimulationsInfo.listed` is `False`.
pub const UNLISTED_OUTPUT_GROUP: &str = "pool_gate_unlisted";

/// Marker filename emitted under `<pool>/` by `UNLISTED_ASPECT` in
/// `UNLISTED_OUTPUT_GROUP`.
pub const UNLISTED_MARKER_FILENAME: &str = "pool_gate_unlisted";

/// The rule kind of a pool's stage's results, `<pool>_results_<stage>`
/// (`ledare/spec/simulation.bzl`, `_stage_results`), whose default outputs
/// are the solver target's results of the stage's sessions.
pub const STAGE_RESULTS_RULE_KIND: &str = "^_stage_results rule$";

/// The solver target, which solves every pool's sessions in the
/// configuration of each pool's round (`ledare/spec/simulation.bzl`,
/// `sessions_solve`), so that a session is keyed by its request: every
/// `LedareSimulate` action is its.
pub const SOLVER_LABEL: &str = "//ledare/sim/sessions:solve";

/// The path under `bazel-out/<cfg>/bin/` of the solver target's outputs,
/// `requests/`, `results/`, `mismatch_requests/` and `mismatch_results/`,
/// which names no pool and no stage.
pub const SOLVER_OUTPUT_PREFIX: &str = "ledare/sim/sessions/solve/";

/// The name of a session's result in the session's directory,
/// `results/<digest>/` or `mismatch_results/<digest>/` of the solver
/// target's outputs (ledare/toolbox/ngspice/solver), beside its plots'
/// Arrow files.
const SESSION_RESULT: &str = "session.binpb";

/// What a file of a session's directory under the solver target's
/// `results` or `mismatch_results` is, by the session's digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionFile<'a> {
    /// `<digest>/session.binpb`, the session's result.
    Result(&'a str),
    /// `<digest>/<name>.arrow`, one of its plots.
    Plot(&'a str),
}

/// Reads `child`, a path under the solver target's `results` or
/// `mismatch_results`, as a session's file, or `None` if it isn't one.
fn session_file(child: &str) -> Option<SessionFile<'_>> {
    let (digest, file) = child.split_once('/')?;
    if digest.is_empty() || file.contains('/') {
        return None;
    }
    if file == SESSION_RESULT {
        Some(SessionFile::Result(digest))
    } else if file
        .strip_suffix(".arrow")
        .is_some_and(|stem| !stem.is_empty())
    {
        Some(SessionFile::Plot(digest))
    } else {
        None
    }
}

/// Bazel `--remote_download_regex` pattern matching every pool's merged stage
/// plans (`stage_<n>.binpb`) and request directories (`requests_<n>` and
/// `mismatch_requests_<n>`), while leaving waveform result blobs undownloaded.
pub const DOWNLOAD_REGEX: &str = r".*/(stage_[0-9]+\.binpb|(mismatch_)?requests_[0-9]+(/.*)?)$";

/// How every simulator deck ends (`ledare/toolbox/ngspice/merge/lib.rs`).
const DECK_END: &str = ".endc\n.end\n";

/// Builds the `bazel query` expression for `patterns`: all simulation pools by
/// rule kind in the selected scope, minus negative analysis-test targets held
/// under `fails_to_build_test` and wiring-only fixtures under
/// `EXCLUDE_TAG_PACKAGES` tagged `EXCLUDE_TAG` (`no-pool-gate`).
pub fn query_expression(patterns: &[String]) -> String {
    let scope = scope_expression(patterns);
    format!(
        r#"kind("{POOL_RULE_KIND}", ({scope})) - deps(kind("fails_to_build_test rule", ({scope})), 1) - attr(tags, "(^|\[|, ){EXCLUDE_TAG}(\]|,|$)", filter("^(@@)?{EXCLUDE_TAG_PACKAGES}", ({scope})))"#
    )
}

/// Builds the `bazel query` expression for the stage results' targets of the
/// pools of `patterns` (`STAGE_RESULTS_RULE_KIND`), which `list --pairing`
/// builds beside the pools, each `<pool>_results_<stage>`.
///
/// Discovers stage results from the selected pools' dependencies so that
/// scoping to an explicit pool label still finds its `<pool>_results_<stage>`
/// targets.
pub fn stage_results_query_expression(patterns: &[String]) -> String {
    let pools = query_expression(patterns);
    format!(r#"kind("{STAGE_RESULTS_RULE_KIND}", deps({pools}))"#)
}

/// The stage of `label` where it is `pool`'s stage's results' target,
/// `<pool>_results_<stage>`, both normalized labels.
pub fn stage_results_stage(label: &str, pool: &str) -> Option<u32> {
    parse_stage_number(label.strip_prefix(pool)?.strip_prefix("_results_")?)
}

/// Combines `patterns` in order, starting from `DEFAULT_SCOPE` when `patterns`
/// is empty or begins with an exclusion (`-//...`).
fn scope_expression(patterns: &[String]) -> String {
    let mut parts: Vec<&str> = patterns.iter().map(String::as_str).collect();
    if parts.first().is_none_or(|p| p.starts_with('-')) {
        parts.insert(0, DEFAULT_SCOPE);
    }
    let mut expr = parts[0].to_string();
    for pattern in &parts[1..] {
        match pattern.strip_prefix('-') {
            Some(excluded) => {
                let _ = write!(expr, " - {excluded}");
            }
            None => {
                let _ = write!(expr, " + {pattern}");
            }
        }
    }
    expr
}

/// Normalizes a main-repository Bazel label (`@@//a:b` or `@//a:b` -> `//a:b`).
pub fn normalize_label(label: &str) -> &str {
    label
        .strip_prefix("@@")
        .or_else(|| label.strip_prefix('@'))
        .filter(|rest| rest.starts_with("//"))
        .unwrap_or(label)
}

/// Maps a Bazel simulation pool rule name to its `PoolKind`.
pub fn pool_kind_from_rule(rule: &str) -> Option<PoolKind> {
    match rule {
        "spec_simulations" => Some(PoolKind::SPEC_SIMULATIONS),
        "symmetry_simulations" => Some(PoolKind::SYMMETRY_SIMULATIONS),
        "electromigration_simulations" => Some(PoolKind::ELECTROMIGRATION_SIMULATIONS),
        "channel_simulations" => Some(PoolKind::CHANNEL_SIMULATIONS),
        _ => None,
    }
}

/// Returns the Bazel rule name for a known `PoolKind`.
pub fn pool_kind_rule_name(kind: PoolKind) -> &'static str {
    match kind {
        PoolKind::SPEC_SIMULATIONS => "spec_simulations",
        PoolKind::SYMMETRY_SIMULATIONS => "symmetry_simulations",
        PoolKind::ELECTROMIGRATION_SIMULATIONS => "electromigration_simulations",
        PoolKind::CHANNEL_SIMULATIONS => "channel_simulations",
        PoolKind::POOL_KIND_UNSPECIFIED => "unspecified",
    }
}

/// Resolves a protobuf `EnumValue<PoolKind>`, refusing unspecified or unknown
/// values.
pub fn resolve_pool_kind(raw: EnumValue<PoolKind>) -> Result<PoolKind, String> {
    match raw {
        EnumValue::Known(PoolKind::POOL_KIND_UNSPECIFIED) => {
            Err("missing or unspecified pool kind".to_string())
        }
        EnumValue::Known(kind) => Ok(kind),
        EnumValue::Unknown(number) => Err(format!("unknown pool kind enum value {number}")),
    }
}

/// Parses `bazel query --output=label_kind` stdout (`<rule> rule <label>`)
/// into a sorted map of normalized pool labels to their `PoolKind`.
pub fn parse_query_label_kind(stdout: &str) -> Result<BTreeMap<String, PoolKind>, String> {
    let mut found = BTreeMap::new();
    for (idx, raw_line) in stdout.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() != 3 || parts[1] != "rule" {
            return Err(format!(
                "bazel query --output=label_kind line {}: expected '<rule> rule <label>', got {line:?}",
                idx + 1
            ));
        }
        let Some(kind) = pool_kind_from_rule(parts[0]) else {
            return Err(format!(
                "bazel query --output=label_kind line {}: unexpected rule kind {:?}",
                idx + 1,
                parts[0]
            ));
        };
        let label = normalize_label(parts[2]).to_string();
        if let Some(prev) = found.insert(label.clone(), kind)
            && prev != kind
        {
            return Err(format!(
                "bazel query returned conflicting kinds for {label}: {} vs {}",
                pool_kind_rule_name(prev),
                pool_kind_rule_name(kind)
            ));
        }
    }
    Ok(found)
}

/// Which pool rule kinds are permitted to change `Preparation.identity`
/// pool-wide during `compare`.
///
/// Scoped so a step that expects spec pool identities to change (step 3 of
/// `docs/proposals/done/measurement_api.md`) cannot pass a sign-off pool's identity
/// change unseen, and vice versa (step 7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllowIdentityChanges {
    spec: bool,
    symmetry: bool,
    electromigration: bool,
    channel: bool,
}

impl AllowIdentityChanges {
    pub fn none() -> Self {
        Self::default()
    }

    /// Adds a comma-separated list of scopes: `spec`, `signoff`, or an
    /// individual pool rule kind (`spec_simulations`, `symmetry_simulations`,
    /// `electromigration_simulations`, `channel_simulations`).
    pub fn add_scopes(&mut self, value: &str) -> Result<(), String> {
        let mut added = false;
        for token in value.split(',') {
            let scope = token.trim();
            if scope.is_empty() {
                return Err(
                    "empty --allow-identity-changes scope (expected 'spec', 'signoff', or a pool rule kind)"
                        .to_string(),
                );
            }
            match scope {
                "spec" | "spec_simulations" => self.spec = true,
                "signoff" => {
                    self.symmetry = true;
                    self.electromigration = true;
                    self.channel = true;
                }
                "symmetry_simulations" => self.symmetry = true,
                "electromigration_simulations" => self.electromigration = true,
                "channel_simulations" => self.channel = true,
                other => {
                    return Err(format!(
                        "unknown --allow-identity-changes scope {other:?} (expected 'spec', 'signoff', or a pool rule kind)"
                    ));
                }
            }
            added = true;
        }
        if !added {
            return Err(
                "empty --allow-identity-changes scope (expected 'spec', 'signoff', or a pool rule kind)"
                    .to_string(),
            );
        }
        Ok(())
    }

    /// Whether a pool-wide identity change on a pool of `kind` is allowed.
    pub fn allows(&self, kind: PoolKind) -> bool {
        match kind {
            PoolKind::SPEC_SIMULATIONS => self.spec,
            PoolKind::SYMMETRY_SIMULATIONS => self.symmetry,
            PoolKind::ELECTROMIGRATION_SIMULATIONS => self.electromigration,
            PoolKind::CHANNEL_SIMULATIONS => self.channel,
            PoolKind::POOL_KIND_UNSPECIFIED => false,
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.spec && !self.symmetry && !self.electromigration && !self.channel
    }
}

/// Which pool rule kinds are permitted Decided 4 dealt-Monte Carlo mismatch
/// value changes during `compare`.
///
/// Only `spec` (`spec_simulations`, step 4) and `symmetry`
/// (`symmetry_simulations`, step 7) deal Monte Carlo mismatch; `signoff`,
/// `electromigration` and `channel` are always refused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllowDealtMismatch {
    spec: bool,
    symmetry: bool,
}

impl AllowDealtMismatch {
    pub fn none() -> Self {
        Self::default()
    }

    /// Adds a comma-separated list of scopes: `spec` (or `spec_simulations`)
    /// and/or `symmetry` (or `symmetry_simulations`). Refuses `signoff`,
    /// `electromigration`, `channel`, or any other scope.
    pub fn add_scopes(&mut self, value: &str) -> Result<(), String> {
        let mut added = false;
        for token in value.split(',') {
            let scope = token.trim();
            if scope.is_empty() {
                return Err(
                    "empty --allow-dealt-mismatch scope (expected 'spec' or 'symmetry')"
                        .to_string(),
                );
            }
            match scope {
                "spec" | "spec_simulations" => self.spec = true,
                "symmetry" | "symmetry_simulations" => self.symmetry = true,
                other => {
                    return Err(format!(
                        "unsupported --allow-dealt-mismatch scope {other:?} \
                         (only 'spec' or 'symmetry' is allowed; electromigration and channel pools never deal Monte Carlo mismatch)"
                    ));
                }
            }
            added = true;
        }
        if !added {
            return Err(
                "empty --allow-dealt-mismatch scope (expected 'spec' or 'symmetry')".to_string(),
            );
        }
        Ok(())
    }

    /// Whether Decided 4 dealt-Monte Carlo pairing is allowed for `kind`.
    pub fn allows(&self, kind: PoolKind) -> bool {
        match kind {
            PoolKind::SPEC_SIMULATIONS => self.spec,
            PoolKind::SYMMETRY_SIMULATIONS => self.symmetry,
            PoolKind::ELECTROMIGRATION_SIMULATIONS
            | PoolKind::CHANNEL_SIMULATIONS
            | PoolKind::POOL_KIND_UNSPECIFIED => false,
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.spec && !self.symmetry
    }
}

/// Returns the expected output path prefix under `bazel-bin` for pool `label`
/// (`//pkg:name` -> `pkg/name/`, `//:name` -> `name/`).
pub fn pool_output_prefix(label: &str) -> Result<String, String> {
    let normalized = normalize_label(label);
    let Some(rest) = normalized.strip_prefix("//") else {
        return Err(format!("expected a Bazel target label, got {label:?}"));
    };
    let Some((package, name)) = rest.split_once(':') else {
        return Err(format!("target label {label:?} is missing ':name'"));
    };
    if name.is_empty() {
        return Err(format!("target label {label:?} has an empty name"));
    }
    if package.is_empty() {
        Ok(format!("{name}/"))
    } else {
        Ok(format!("{package}/{name}/"))
    }
}

/// Parses a non-negative canonical stage number (`"0"` or `[1-9][0-9]*`).
fn parse_stage_number(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if s.len() > 1 && s.starts_with('0') {
        return None;
    }
    s.parse().ok()
}

/// Parses `stage_<n>.binpb` and returns `n`, rejecting anything else.
fn parse_stage_filename(filename: &str) -> Option<u32> {
    let middle = filename.strip_prefix("stage_")?.strip_suffix(".binpb")?;
    parse_stage_number(middle)
}

/// Parses `<prefix><n>` (e.g. `requests_0`, `mismatch_results_2`) and returns `n`.
fn parse_stage_dir(dirname: &str, prefix: &str) -> Option<u32> {
    let middle = dirname.strip_prefix(prefix)?;
    parse_stage_number(middle)
}

/// Whether `s` is a valid 64-character lowercase hex SHA-256 digest.
fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Decodes a `file://` URI into a local filesystem path, percent-decoding
/// `%XX` escapes. Returns `None` for non-`file:` URIs.
pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file:")?;
    let rest = match rest.strip_prefix("//") {
        Some(authority) => &authority[authority.find('/').unwrap_or(authority.len())..],
        None => rest,
    };
    let path = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
    let mut bytes = Vec::with_capacity(path.len());
    let raw = path.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (
            raw[i],
            raw.get(i + 1).copied().and_then(hex),
            raw.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(hi), Some(lo)) => {
                bytes.push((hi * 16 + lo) as u8);
                i += 3;
            }
            (byte, _, _) => {
                bytes.push(byte);
                i += 1;
            }
        }
    }
    #[cfg(unix)]
    {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(OsString::from_vec(bytes)))
    }
    #[cfg(not(unix))]
    {
        Some(PathBuf::from(String::from_utf8_lossy(&bytes).into_owned()))
    }
}

/// Where a built pool's merged stage plans live, and its final stage number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolLocation {
    pub dir: PathBuf,
    pub final_stage: u32,
}

/// Parsed per-pool stage locations and skipped unlisted pools for strict `list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildEvents {
    pub pools: BTreeMap<String, PoolLocation>,
    pub skipped_unlisted: Vec<String>,
}

#[derive(Default)]
struct NamedSet {
    child_sets: Vec<String>,
    stage_files: Vec<(String, String)>,
    unlisted_markers: Vec<String>,
    /// The set's first file of any name, so that a pool marked unlisted
    /// is refused for any default output, not only a stage plan.
    first_file: Option<String>,
}

struct CompletedTarget {
    success: bool,
    default_file_sets: Vec<String>,
}

struct UnlistedAspectTarget {
    success: bool,
    file_sets: Vec<String>,
}

/// Reads Bazel's `--build_event_json_file` line by line and locates each
/// active pool's output directory and final stage index from its `default`
/// output group's `stage_<N>.binpb`, skipping pools explicitly marked unlisted
/// by `UNLISTED_ASPECT` (`UNLISTED_OUTPUT_GROUP`).
pub fn parse_build_events(events_path: &Path, targets: &[String]) -> Result<BuildEvents, String> {
    let wanted: HashSet<&str> = targets.iter().map(|t| normalize_label(t)).collect();
    let file = File::open(events_path)
        .map_err(|err| format!("can't open build events {}: {err}", events_path.display()))?;
    let reader = BufReader::new(file);

    let mut named_sets: HashMap<String, NamedSet> = HashMap::new();
    let mut completed: HashMap<String, CompletedTarget> = HashMap::new();
    let mut unlisted_aspect: HashMap<String, UnlistedAspectTarget> = HashMap::new();

    for (line_no, line) in reader.lines().enumerate() {
        let line = line.map_err(|err| {
            format!(
                "can't read build events {} line {}: {err}",
                events_path.display(),
                line_no + 1
            )
        })?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let event: Value = serde_json::from_str(trimmed).map_err(|err| {
            format!(
                "invalid JSON in {} line {}: {err}",
                events_path.display(),
                line_no + 1
            )
        })?;
        let Some(id) = event.get("id").and_then(Value::as_object) else {
            continue;
        };
        if let Some(set_id) = id
            .get("namedSet")
            .and_then(|v| v.get("id"))
            .and_then(Value::as_str)
            && let Some(named) = event.get("namedSetOfFiles").and_then(Value::as_object)
        {
            let mut entry = NamedSet::default();
            if let Some(children) = named.get("fileSets").and_then(Value::as_array) {
                for child in children {
                    if let Some(child_id) = child.get("id").and_then(Value::as_str) {
                        entry.child_sets.push(child_id.to_string());
                    }
                }
            }
            if let Some(files) = named.get("files").and_then(Value::as_array) {
                for file_val in files {
                    let Some(name) = file_val.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    if entry.first_file.is_none() {
                        entry.first_file = Some(name.to_string());
                    }
                    let basename = name.rsplit('/').next().unwrap_or(name);
                    if parse_stage_filename(basename).is_some()
                        && let Some(uri) = file_val.get("uri").and_then(Value::as_str)
                    {
                        entry.stage_files.push((name.to_string(), uri.to_string()));
                    } else if basename == UNLISTED_MARKER_FILENAME {
                        entry.unlisted_markers.push(name.to_string());
                    }
                }
            }
            named_sets.insert(set_id.to_string(), entry);
        }
        if let Some(tc) = id.get("targetCompleted").and_then(Value::as_object) {
            let aspect = tc.get("aspect").and_then(Value::as_str).unwrap_or("");
            let Some(raw_label) = tc.get("label").and_then(Value::as_str) else {
                continue;
            };
            let label = normalize_label(raw_label);
            if !wanted.contains(label) {
                continue;
            }
            let comp = event.get("completed").and_then(Value::as_object);
            let success = comp
                .and_then(|c| c.get("success"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !aspect.is_empty() {
                if normalize_label(aspect) != UNLISTED_ASPECT {
                    continue;
                }
                let mut file_sets = Vec::new();
                if let Some(groups) = comp
                    .and_then(|c| c.get("outputGroup"))
                    .and_then(Value::as_array)
                {
                    for group in groups {
                        if group.get("name").and_then(Value::as_str) != Some(UNLISTED_OUTPUT_GROUP)
                        {
                            continue;
                        }
                        if let Some(refs) = group.get("fileSets").and_then(Value::as_array) {
                            for r in refs {
                                if let Some(ref_id) = r.get("id").and_then(Value::as_str) {
                                    file_sets.push(ref_id.to_string());
                                }
                            }
                        }
                    }
                }
                unlisted_aspect.insert(
                    label.to_string(),
                    UnlistedAspectTarget { success, file_sets },
                );
                continue;
            }
            let mut default_file_sets = Vec::new();
            if let Some(groups) = comp
                .and_then(|c| c.get("outputGroup"))
                .and_then(Value::as_array)
            {
                for group in groups {
                    if group.get("name").and_then(Value::as_str) != Some("default") {
                        continue;
                    }
                    if let Some(refs) = group.get("fileSets").and_then(Value::as_array) {
                        for r in refs {
                            if let Some(ref_id) = r.get("id").and_then(Value::as_str) {
                                default_file_sets.push(ref_id.to_string());
                            }
                        }
                    }
                }
            }
            completed.insert(
                label.to_string(),
                CompletedTarget {
                    success,
                    default_file_sets,
                },
            );
        }
    }

    let mut locations = BTreeMap::new();
    let mut skipped_unlisted = BTreeSet::new();
    for raw_target in targets {
        let target = normalize_label(raw_target);
        let Some(done) = completed.get(target) else {
            return Err(format!("{target}: no completion event in build events"));
        };
        if !done.success {
            return Err(format!("{target}: did not build successfully"));
        }
        let prefix = pool_output_prefix(target)?;
        let expected_marker = format!("{prefix}{UNLISTED_MARKER_FILENAME}");
        let is_unlisted = if let Some(asp) = unlisted_aspect.get(target) {
            if !asp.success {
                return Err(format!("{target}: {UNLISTED_ASPECT} did not succeed"));
            }
            let mut pending: Vec<&str> = asp.file_sets.iter().map(String::as_str).collect();
            let mut visited: HashSet<&str> = HashSet::new();
            let mut found_marker = false;
            while let Some(set_id) = pending.pop() {
                if !visited.insert(set_id) {
                    continue;
                }
                let Some(set) = named_sets.get(set_id) else {
                    return Err(format!(
                        "{target}: missing namedSetOfFiles {set_id:?} in {UNLISTED_OUTPUT_GROUP}"
                    ));
                };
                for child in &set.child_sets {
                    pending.push(child.as_str());
                }
                if set.unlisted_markers.iter().any(|m| m == &expected_marker) {
                    found_marker = true;
                }
            }
            found_marker
        } else {
            false
        };

        let mut pending: Vec<&str> = done.default_file_sets.iter().map(String::as_str).collect();
        let mut visited: HashSet<&str> = HashSet::new();
        let mut matched: BTreeMap<u32, PathBuf> = BTreeMap::new();
        let mut default_file: Option<&str> = None;

        while let Some(set_id) = pending.pop() {
            if !visited.insert(set_id) {
                continue;
            }
            let Some(set) = named_sets.get(set_id) else {
                return Err(format!("{target}: missing namedSetOfFiles {set_id:?}"));
            };
            for child in &set.child_sets {
                pending.push(child.as_str());
            }
            if default_file.is_none() {
                default_file = set.first_file.as_deref();
            }
            for (name, uri) in &set.stage_files {
                let Some(rest) = name.strip_prefix(&prefix) else {
                    continue;
                };
                if rest.contains('/') {
                    continue;
                }
                let Some(stage_num) = parse_stage_filename(rest) else {
                    continue;
                };
                let Some(local_path) = file_uri_to_path(uri) else {
                    return Err(format!(
                        "{target}: {name} is not a local file output (uri: {uri})"
                    ));
                };
                if let Some(existing) = matched.insert(stage_num, local_path.clone())
                    && existing != local_path
                {
                    return Err(format!(
                        "{target}: stage_{stage_num}.binpb resolved to two paths: {} and {}",
                        existing.display(),
                        local_path.display()
                    ));
                }
            }
        }

        if is_unlisted {
            // An unlisted pool declares no actions, so it has no default
            // output at all, wherever it lies.
            if let Some(name) = default_file {
                return Err(format!(
                    "{target}: marked unlisted by {UNLISTED_ASPECT} but produced default output {name:?}"
                ));
            }
            skipped_unlisted.insert(target.to_string());
            continue;
        }

        if matched.len() != 1 {
            return Err(format!(
                "{target}: expected one stage_<N>.binpb in default outputs, found {}",
                matched.len()
            ));
        }
        let (final_stage, manifest_path) = matched.into_iter().next().expect("checked len == 1");
        let Some(dir) = manifest_path.parent() else {
            return Err(format!(
                "{target}: stage manifest {} has no parent directory",
                manifest_path.display()
            ));
        };
        locations.insert(
            target.to_string(),
            PoolLocation {
                dir: dir.to_path_buf(),
                final_stage,
            },
        );
    }

    Ok(BuildEvents {
        pools: locations,
        skipped_unlisted: skipped_unlisted.into_iter().collect(),
    })
}

/// One local file reported in Bazel's BEP `namedSetOfFiles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BepFile {
    pub path: PathBuf,
    pub digest: Option<String>,
}

/// Exact current-build BEP file inventory for one pool target in pairing mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingPoolArtifacts {
    pub final_stage: u32,
    pub stage_manifests: BTreeMap<u32, BepFile>,
    pub requests: BTreeMap<u32, BTreeMap<String, BepFile>>,
    pub mismatch_requests: BTreeMap<u32, BTreeMap<String, BepFile>>,
    pub default_results: BTreeMap<u32, BTreeSet<String>>,
    pub default_mismatch_results: BTreeMap<u32, BTreeSet<String>>,
}

/// Parsed BEP invocation UUID, per-pool artifact inventories, and skipped
/// unlisted pools for `list --pairing`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingBuildEvents {
    pub invocation_id: String,
    pub pools: BTreeMap<String, PairingPoolArtifacts>,
    pub skipped_unlisted: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BepEvent {
    id: Option<BepEventId>,
    started: Option<BepStarted>,
    named_set_of_files: Option<BepNamedSetOfFiles>,
    completed: Option<BepCompleted>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BepEventId {
    started: Option<IgnoredAny>,
    named_set: Option<BepIdRef>,
    target_completed: Option<BepTargetCompletedId>,
}

#[derive(Deserialize)]
struct BepIdRef {
    id: Option<String>,
}

#[derive(Deserialize)]
struct BepStarted {
    uuid: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BepNamedSetOfFiles {
    #[serde(default)]
    file_sets: Vec<BepIdRef>,
    #[serde(default)]
    files: Vec<BepFileEntry>,
}

#[derive(Deserialize)]
struct BepFileEntry {
    name: Option<String>,
    uri: Option<String>,
    digest: Option<String>,
}

#[derive(Deserialize)]
struct BepTargetCompletedId {
    label: Option<String>,
    aspect: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BepCompleted {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    output_group: Vec<BepOutputGroup>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BepOutputGroup {
    name: Option<String>,
    #[serde(default)]
    file_sets: Vec<BepIdRef>,
}

struct BepRawFile {
    name: String,
    uri: Option<String>,
    digest: Option<String>,
}

#[derive(Default)]
struct PairingNamedSet {
    child_sets: Vec<String>,
    files: Vec<BepRawFile>,
    /// The set's first file of any name, before `files` keeps only the
    /// pools' and the solver's, so that a pool marked unlisted is refused
    /// for any output.
    first_file: Option<String>,
}

struct PairingCompletedTarget {
    success: bool,
    default_file_sets: Vec<String>,
    gate_file_sets: Vec<String>,
    has_gate_artifacts_group: bool,
}

/// Whether `name` starts with any pool output prefix in `wanted_prefixes`.
fn matches_any_pool_prefix(name: &str, wanted_prefixes: &HashSet<String>) -> bool {
    for (idx, byte) in name.bytes().enumerate() {
        if byte == b'/' && wanted_prefixes.contains(&name[..=idx]) {
            return true;
        }
    }
    false
}

/// Inserts `file` into `map` at `key`, refusing conflicting path or digest.
fn insert_bep_file<K: Ord + fmt::Display>(
    map: &mut BTreeMap<K, BepFile>,
    key: K,
    file: BepFile,
    target: &str,
    what: &str,
) -> Result<(), String> {
    if let Some(existing) = map.get(&key) {
        if existing != &file {
            return Err(format!(
                "{target}: {what} ({key}) resolved to conflicting BEP entries: \
                 {} (digest {:?}) vs {} (digest {:?})",
                existing.path.display(),
                existing.digest,
                file.path.display(),
                file.digest
            ));
        }
    } else {
        map.insert(key, file);
    }
    Ok(())
}

/// Reads Bazel's `--build_event_json_file` for `list --pairing`: extracts
/// `started.uuid`, the `gate_artifacts` output group's exact current-build
/// stage manifests and `requests_<n>` / `mismatch_requests_<n>` files (with
/// BEP URIs and digests), the `default` output group's `stage_<N>.binpb`,
/// and of each stage `<n>` before the last, its results' target's,
/// `<pool>_results_<n>`, `default` output group's sessions in the solver
/// target's `results` / `mismatch_results`, which the build holds in the
/// configuration of the stage's round. Each session is a directory,
/// `<digest>/`, of its result, `session.binpb`, and its plots' Arrow files,
/// `<name>.arrow`, and is listed by its request's name, `<digest>.binpb`.
pub fn parse_build_events_pairing(
    events_path: &Path,
    targets: &[String],
) -> Result<PairingBuildEvents, String> {
    let wanted: HashSet<&str> = targets.iter().map(|t| normalize_label(t)).collect();
    let mut wanted_prefixes: HashSet<String> = HashSet::with_capacity(targets.len());
    for target in targets {
        wanted_prefixes.insert(pool_output_prefix(target)?);
    }

    let file = File::open(events_path)
        .map_err(|err| format!("can't open build events {}: {err}", events_path.display()))?;
    let reader = BufReader::with_capacity(256 * 1024, file);

    let mut invocation_id: Option<String> = None;
    let mut named_sets: HashMap<String, PairingNamedSet> = HashMap::new();
    let mut completed: HashMap<String, PairingCompletedTarget> = HashMap::new();
    let mut unlisted_aspect: HashMap<String, UnlistedAspectTarget> = HashMap::new();
    // Each pool's stages' results' targets, by the pool and the stage.
    let mut results_completed: HashMap<String, BTreeMap<u32, PairingCompletedTarget>> =
        HashMap::new();

    for (line_no, line) in reader.lines().enumerate() {
        let line = line.map_err(|err| {
            format!(
                "can't read build events {} line {}: {err}",
                events_path.display(),
                line_no + 1
            )
        })?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let event: BepEvent = serde_json::from_str(trimmed).map_err(|err| {
            format!(
                "invalid JSON in {} line {}: {err}",
                events_path.display(),
                line_no + 1
            )
        })?;
        let Some(id) = event.id else {
            continue;
        };
        if id.started.is_some()
            && let Some(started) = event.started
            && let Some(uuid) = started.uuid.filter(|u| !u.is_empty())
        {
            if let Some(existing) = &invocation_id
                && existing != &uuid
            {
                return Err(format!(
                    "build events {} reported conflicting started.uuid values: {existing:?} vs {uuid:?}",
                    events_path.display()
                ));
            }
            invocation_id = Some(uuid);
        }
        if let Some(set_id) = id.named_set.and_then(|s| s.id)
            && let Some(named) = event.named_set_of_files
        {
            let mut entry = PairingNamedSet::default();
            for child in named.file_sets {
                if let Some(child_id) = child.id {
                    entry.child_sets.push(child_id);
                }
            }
            for f in named.files {
                let Some(name) = f.name else {
                    continue;
                };
                if entry.first_file.is_none() {
                    entry.first_file = Some(name.clone());
                }
                if matches_any_pool_prefix(&name, &wanted_prefixes)
                    || name.starts_with(SOLVER_OUTPUT_PREFIX)
                {
                    entry.files.push(BepRawFile {
                        name,
                        uri: f.uri,
                        digest: f.digest.filter(|d| !d.is_empty()),
                    });
                }
            }
            named_sets.insert(set_id, entry);
        }
        if let Some(tc) = id.target_completed {
            let aspect = tc.aspect.as_deref().unwrap_or("");
            let Some(raw_label) = tc.label else {
                continue;
            };
            let label = normalize_label(&raw_label);
            if !aspect.is_empty() {
                if normalize_label(aspect) != UNLISTED_ASPECT || !wanted.contains(label) {
                    continue;
                }
                let mut success = false;
                let mut file_sets = Vec::new();
                if let Some(comp) = event.completed {
                    success = comp.success;
                    for group in comp.output_group {
                        if group.name.as_deref() == Some(UNLISTED_OUTPUT_GROUP) {
                            file_sets.extend(group.file_sets.into_iter().filter_map(|r| r.id));
                        }
                    }
                }
                unlisted_aspect.insert(
                    label.to_string(),
                    UnlistedAspectTarget { success, file_sets },
                );
                continue;
            }
            // A pool's own, or one of its stages' results' targets.
            let results_of = if wanted.contains(label) {
                None
            } else {
                let Some((pool, n)) = label
                    .rsplit_once("_results_")
                    .filter(|(pool, _)| wanted.contains(pool))
                    .and_then(|(pool, _)| stage_results_stage(label, pool).map(|n| (pool, n)))
                else {
                    continue;
                };
                Some((pool.to_string(), n))
            };
            let mut found = PairingCompletedTarget {
                success: false,
                default_file_sets: Vec::new(),
                gate_file_sets: Vec::new(),
                has_gate_artifacts_group: false,
            };
            if let Some(comp) = event.completed {
                found.success = comp.success;
                for group in comp.output_group {
                    match group.name.as_deref() {
                        Some("default") => {
                            found
                                .default_file_sets
                                .extend(group.file_sets.into_iter().filter_map(|r| r.id));
                        }
                        Some("gate_artifacts") => {
                            found.has_gate_artifacts_group = true;
                            found
                                .gate_file_sets
                                .extend(group.file_sets.into_iter().filter_map(|r| r.id));
                        }
                        _ => {}
                    }
                }
            }
            match results_of {
                Some((pool, n)) => {
                    results_completed.entry(pool).or_default().insert(n, found);
                }
                None => {
                    completed.insert(label.to_string(), found);
                }
            }
        }
    }

    let invocation_id = invocation_id.ok_or_else(|| {
        format!(
            "build events {} is missing started.uuid",
            events_path.display()
        )
    })?;

    let mut pools = BTreeMap::new();
    let mut skipped_unlisted = BTreeSet::new();
    for raw_target in targets {
        let target = normalize_label(raw_target);
        let Some(done) = completed.get(target) else {
            return Err(format!("{target}: no completion event in build events"));
        };
        if !done.success {
            return Err(format!("{target}: did not build successfully"));
        }
        let prefix = pool_output_prefix(target)?;
        let expected_marker = format!("{prefix}{UNLISTED_MARKER_FILENAME}");
        let is_unlisted = if let Some(asp) = unlisted_aspect.get(target) {
            if !asp.success {
                return Err(format!("{target}: {UNLISTED_ASPECT} did not succeed"));
            }
            let mut pending: Vec<&str> = asp.file_sets.iter().map(String::as_str).collect();
            let mut visited: HashSet<&str> = HashSet::new();
            let mut found_marker = false;
            while let Some(set_id) = pending.pop() {
                if !visited.insert(set_id) {
                    continue;
                }
                let Some(set) = named_sets.get(set_id) else {
                    return Err(format!(
                        "{target}: missing namedSetOfFiles {set_id:?} in {UNLISTED_OUTPUT_GROUP}"
                    ));
                };
                for child in &set.child_sets {
                    pending.push(child.as_str());
                }
                if set.files.iter().any(|f| f.name == expected_marker) {
                    found_marker = true;
                }
            }
            found_marker
        } else {
            false
        };

        if is_unlisted {
            // Verify that an unlisted pool produced no default, gate_artifacts,
            // or stage-result outputs at all, wherever they lie: it declares
            // no actions.
            for (group_name, roots) in [
                ("default", &done.default_file_sets),
                ("gate_artifacts", &done.gate_file_sets),
            ] {
                let mut pending: Vec<&str> = roots.iter().map(String::as_str).collect();
                let mut visited: HashSet<&str> = HashSet::new();
                while let Some(set_id) = pending.pop() {
                    if !visited.insert(set_id) {
                        continue;
                    }
                    let Some(set) = named_sets.get(set_id) else {
                        return Err(format!("{target}: missing namedSetOfFiles {set_id:?}"));
                    };
                    for child in &set.child_sets {
                        pending.push(child.as_str());
                    }
                    if let Some(name) = &set.first_file {
                        return Err(format!(
                            "{target}: marked unlisted by {UNLISTED_ASPECT} but produced {group_name} output {name:?}"
                        ));
                    }
                }
            }
            if let Some(stage_results) = results_completed.get(target) {
                for (&n, found) in stage_results {
                    let results_target = format!("{target}_results_{n}");
                    if !found.success {
                        return Err(format!("{results_target}: did not build successfully"));
                    }
                    let mut pending: Vec<&str> =
                        found.default_file_sets.iter().map(String::as_str).collect();
                    let mut visited: HashSet<&str> = HashSet::new();
                    while let Some(set_id) = pending.pop() {
                        if !visited.insert(set_id) {
                            continue;
                        }
                        let Some(set) = named_sets.get(set_id) else {
                            return Err(format!(
                                "{results_target}: missing namedSetOfFiles {set_id:?}"
                            ));
                        };
                        pending.extend(set.child_sets.iter().map(String::as_str));
                        if let Some(name) = &set.first_file {
                            return Err(format!(
                                "{target}: marked unlisted by {UNLISTED_ASPECT} but {results_target} produced output {name:?}"
                            ));
                        }
                    }
                }
            }
            skipped_unlisted.insert(target.to_string());
            continue;
        }

        if !done.has_gate_artifacts_group {
            return Err(format!(
                "{target}: missing 'gate_artifacts' output group in build events"
            ));
        }

        // Traverse `default` output group: locate final stage manifest. The
        // stages' results are the solver target's, under its own paths,
        // which its stages' results' targets give.
        let mut default_stages: BTreeMap<u32, BepFile> = BTreeMap::new();
        let mut default_results: BTreeMap<u32, BTreeSet<String>> = BTreeMap::new();
        let mut default_mismatch_results: BTreeMap<u32, BTreeSet<String>> = BTreeMap::new();
        {
            let mut pending: Vec<&str> =
                done.default_file_sets.iter().map(String::as_str).collect();
            let mut visited: HashSet<&str> = HashSet::new();
            while let Some(set_id) = pending.pop() {
                if !visited.insert(set_id) {
                    continue;
                }
                let Some(set) = named_sets.get(set_id) else {
                    return Err(format!("{target}: missing namedSetOfFiles {set_id:?}"));
                };
                for child in &set.child_sets {
                    pending.push(child.as_str());
                }
                for f in &set.files {
                    let Some(rest) = f.name.strip_prefix(&prefix) else {
                        continue;
                    };
                    if rest.contains('/') {
                        return Err(format!("{target}: unexpected default output {:?}", f.name));
                    } else if let Some(stage_num) = parse_stage_filename(rest) {
                        let Some(uri) = f.uri.as_deref() else {
                            return Err(format!("{target}: {} has no URI in BEP", f.name));
                        };
                        let Some(local_path) = file_uri_to_path(uri) else {
                            return Err(format!(
                                "{target}: {} is not a local file output (uri: {uri})",
                                f.name
                            ));
                        };
                        insert_bep_file(
                            &mut default_stages,
                            stage_num,
                            BepFile {
                                path: local_path,
                                digest: f.digest.clone(),
                            },
                            target,
                            "default stage manifest",
                        )?;
                    }
                }
            }
        }

        if default_stages.len() != 1 {
            return Err(format!(
                "{target}: expected one stage_<N>.binpb in default outputs, found {}",
                default_stages.len()
            ));
        }
        let (final_stage, default_final_manifest) =
            default_stages.into_iter().next().expect("checked len == 1");

        // Each stage's results, its results' target's `default` output
        // group: the solver target's `results` and `mismatch_results`, in
        // the configuration of the stage's round.
        let empty = BTreeMap::new();
        let stage_results = results_completed.get(target).unwrap_or(&empty);
        if let Some(&bad_stage) = stage_results.keys().find(|&&n| n >= final_stage) {
            return Err(format!(
                "{target}: unexpected {target}_results_{bad_stage} in build events (final_stage={final_stage})"
            ));
        }
        for n in 0..final_stage {
            let results_target = format!("{target}_results_{n}");
            let Some(found) = stage_results.get(&n) else {
                return Err(format!(
                    "{results_target}: no completion event in build events"
                ));
            };
            if !found.success {
                return Err(format!("{results_target}: did not build successfully"));
            }
            let normal = default_results.entry(n).or_default();
            let dealt = default_mismatch_results.entry(n).or_default();
            // The sessions of which a plot is given, by kind, each of which
            // must give its result too.
            let mut plotted: BTreeSet<(&str, &str)> = BTreeSet::new();
            let mut pending: Vec<&str> =
                found.default_file_sets.iter().map(String::as_str).collect();
            let mut visited: HashSet<&str> = HashSet::new();
            while let Some(set_id) = pending.pop() {
                if !visited.insert(set_id) {
                    continue;
                }
                let Some(set) = named_sets.get(set_id) else {
                    return Err(format!(
                        "{results_target}: missing namedSetOfFiles {set_id:?}"
                    ));
                };
                pending.extend(set.child_sets.iter().map(String::as_str));
                for f in &set.files {
                    let solved = f
                        .name
                        .strip_prefix(SOLVER_OUTPUT_PREFIX)
                        .and_then(|rest| rest.split_once('/'))
                        .and_then(|(kind, child)| Some((kind, session_file(child)?)));
                    let (kind, file) = match solved {
                        Some((kind @ ("results" | "mismatch_results"), file)) => (kind, file),
                        _ => {
                            return Err(format!(
                                "{results_target}: unexpected default output {:?}",
                                f.name
                            ));
                        }
                    };
                    match file {
                        SessionFile::Result(digest) => {
                            let sessions = if kind == "results" {
                                &mut *normal
                            } else {
                                &mut *dealt
                            };
                            sessions.insert(format!("{digest}.binpb"));
                        }
                        SessionFile::Plot(digest) => {
                            plotted.insert((kind, digest));
                        }
                    }
                }
            }
            if let Some((kind, digest)) = plotted.iter().find(|(kind, digest)| {
                let sessions = if *kind == "results" {
                    &*normal
                } else {
                    &*dealt
                };
                !sessions.contains(&format!("{digest}.binpb"))
            }) {
                return Err(format!(
                    "{results_target}: {kind} gives plots of {digest} and not its {SESSION_RESULT}"
                ));
            }
        }

        // Traverse `gate_artifacts` output group: collect all `stage_<n>.binpb`,
        // `requests_<n>/<file>`, and `mismatch_requests_<n>/<file>` entries.
        let mut stage_manifests: BTreeMap<u32, BepFile> = BTreeMap::new();
        let mut requests: BTreeMap<u32, BTreeMap<String, BepFile>> = BTreeMap::new();
        let mut mismatch_requests: BTreeMap<u32, BTreeMap<String, BepFile>> = BTreeMap::new();
        {
            let mut pending: Vec<&str> = done.gate_file_sets.iter().map(String::as_str).collect();
            let mut visited: HashSet<&str> = HashSet::new();
            while let Some(set_id) = pending.pop() {
                if !visited.insert(set_id) {
                    continue;
                }
                let Some(set) = named_sets.get(set_id) else {
                    return Err(format!("{target}: missing namedSetOfFiles {set_id:?}"));
                };
                for child in &set.child_sets {
                    pending.push(child.as_str());
                }
                for f in &set.files {
                    let Some(rest) = f.name.strip_prefix(&prefix) else {
                        continue;
                    };
                    let Some(uri) = f.uri.as_deref() else {
                        return Err(format!(
                            "{target}: gate_artifacts file {} has no URI in BEP",
                            f.name
                        ));
                    };
                    let Some(local_path) = file_uri_to_path(uri) else {
                        return Err(format!(
                            "{target}: {} is not a local file output (uri: {uri})",
                            f.name
                        ));
                    };
                    let bep_file = BepFile {
                        path: local_path,
                        digest: f.digest.clone(),
                    };
                    if let Some((dir, child)) = rest.split_once('/') {
                        if child.is_empty() || child.contains('/') {
                            return Err(format!(
                                "{target}: unexpected nested gate_artifacts file {:?}",
                                f.name
                            ));
                        }
                        if let Some(n) = parse_stage_dir(dir, "requests_") {
                            insert_bep_file(
                                requests.entry(n).or_default(),
                                child.to_string(),
                                bep_file,
                                target,
                                &format!("requests_{n}"),
                            )?;
                        } else if let Some(n) = parse_stage_dir(dir, "mismatch_requests_") {
                            insert_bep_file(
                                mismatch_requests.entry(n).or_default(),
                                child.to_string(),
                                bep_file,
                                target,
                                &format!("mismatch_requests_{n}"),
                            )?;
                        } else {
                            return Err(format!(
                                "{target}: unexpected gate_artifacts file {:?}",
                                f.name
                            ));
                        }
                    } else if let Some(stage_num) = parse_stage_filename(rest) {
                        insert_bep_file(
                            &mut stage_manifests,
                            stage_num,
                            bep_file,
                            target,
                            "gate_artifacts stage manifest",
                        )?;
                    } else {
                        return Err(format!(
                            "{target}: unexpected gate_artifacts file {:?}",
                            f.name
                        ));
                    }
                }
            }
        }

        let expected_stages: Vec<u32> = (0..=final_stage).collect();
        let actual_stages: Vec<u32> = stage_manifests.keys().copied().collect();
        if actual_stages != expected_stages {
            return Err(format!(
                "{target}: gate_artifacts stage manifests {actual_stages:?} do not match expected 0..={final_stage}"
            ));
        }
        if stage_manifests.get(&final_stage) != Some(&default_final_manifest) {
            return Err(format!(
                "{target}: gate_artifacts stage_{final_stage}.binpb differs from default output"
            ));
        }
        if let Some(&bad_stage) = requests.keys().find(|&&n| n > final_stage) {
            return Err(format!(
                "{target}: unexpected requests_{bad_stage} in gate_artifacts (final_stage={final_stage})"
            ));
        }
        if let Some(&bad_stage) = mismatch_requests.keys().find(|&&n| n > final_stage) {
            return Err(format!(
                "{target}: unexpected mismatch_requests_{bad_stage} in gate_artifacts (final_stage={final_stage})"
            ));
        }

        pools.insert(
            target.to_string(),
            PairingPoolArtifacts {
                final_stage,
                stage_manifests,
                requests,
                mismatch_requests,
                default_results,
                default_mismatch_results,
            },
        );
    }

    Ok(PairingBuildEvents {
        invocation_id,
        pools,
        skipped_unlisted: skipped_unlisted.into_iter().collect(),
    })
}

/// Normalizes a `--request=<path>` argument from Bazel's execution log to a
/// canonical path relative to `bazel-out/<cfg>/bin/`, whether path mapping
/// named the configuration `cfg` or not, e.g. the solver target's
/// `ledare/sim/sessions/solve/mismatch_requests/<digest>.binpb`.
pub fn normalize_request_arg_path(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err("empty --request path".to_string());
    }
    let rel = if let Some(after) = raw.strip_prefix("bazel-out/") {
        let Some((cfg, rest)) = after.split_once('/') else {
            return Err(format!(
                "invalid bazel-out --request path {raw:?}: missing configuration segment"
            ));
        };
        if cfg.is_empty() {
            return Err(format!(
                "invalid bazel-out --request path {raw:?}: empty configuration segment"
            ));
        }
        let Some(inner) = rest.strip_prefix("bin/") else {
            return Err(format!(
                "invalid bazel-out --request path {raw:?}: expected 'bazel-out/<cfg>/bin/...'"
            ));
        };
        inner
    } else {
        raw
    };
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.ends_with('/')
        || rel.contains("//")
        || rel
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(format!("invalid normalized --request path {raw:?}"));
    }
    Ok(rel.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpawnDigest {
    #[serde(default)]
    hash: String,
    #[serde(default)]
    size_bytes: Option<Value>,
    #[serde(default)]
    hash_function_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpawnEnvVar {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpawnInput {
    #[serde(default)]
    path: String,
    #[serde(default)]
    digest: Option<SpawnDigest>,
    #[serde(default)]
    is_tool: bool,
    #[serde(default)]
    symlink_target_path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpawnExec {
    #[serde(default)]
    mnemonic: String,
    #[serde(default)]
    command_args: Vec<String>,
    #[serde(default)]
    environment_variables: Vec<SpawnEnvVar>,
    #[serde(default)]
    inputs: Vec<SpawnInput>,
    #[serde(default)]
    target_label: String,
    #[serde(default)]
    cache_hit: bool,
    #[serde(default)]
    runner: String,
    #[serde(default)]
    digest: Option<SpawnDigest>,
}

fn digest_size_str(size_bytes: &Option<Value>) -> String {
    match size_bytes {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn hash_framed(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

/// Extracts `--output` argument values from a spawn's `commandArgs` (mapped
/// when path mapping is on, unlike `listedOutputs` which Bazel logs with
/// unmapped configuration prefixes).
fn spawn_output_args(command_args: &[String]) -> Vec<&str> {
    let mut outputs = Vec::new();
    let mut i = 0;
    while i < command_args.len() {
        let arg = command_args[i].as_str();
        if let Some(val) = arg.strip_prefix("--output=") {
            outputs.push(val);
        } else if arg == "--output"
            && let Some(val) = command_args.get(i + 1)
        {
            outputs.push(val.as_str());
            i += 1;
        }
        i += 1;
    }
    outputs.sort();
    outputs
}

/// Returns Bazel's `SpawnExec.digest.hash` when present, or derives a
/// deterministic SHA-256 from the spawn's arguments (including mapped
/// `--output`, never unmapped `listedOutputs`), environment, and inputs when
/// Bazel omits `digest` (e.g. a local build with no disk or remote cache).
fn spawn_digest_for(exec: &SpawnExec) -> String {
    if let Some(d) = &exec.digest
        && !d.hash.is_empty()
    {
        return d.hash.clone();
    }
    let mut hasher = Sha256::new();
    hash_framed(&mut hasher, b"args");
    hasher.update((exec.command_args.len() as u64).to_le_bytes());
    for arg in &exec.command_args {
        hash_framed(&mut hasher, arg.as_bytes());
    }
    let mut envs: Vec<(&str, &str)> = exec
        .environment_variables
        .iter()
        .map(|e| (e.name.as_str(), e.value.as_str()))
        .collect();
    envs.sort();
    hash_framed(&mut hasher, b"env");
    hasher.update((envs.len() as u64).to_le_bytes());
    for (name, value) in envs {
        hash_framed(&mut hasher, name.as_bytes());
        hash_framed(&mut hasher, value.as_bytes());
    }
    let mut inputs: Vec<(&str, &str, String, &str, bool, &str)> = exec
        .inputs
        .iter()
        .map(|inp| {
            let (hash, size, func) = match &inp.digest {
                Some(d) => (
                    d.hash.as_str(),
                    digest_size_str(&d.size_bytes),
                    d.hash_function_name.as_str(),
                ),
                None => ("", String::new(), ""),
            };
            (
                inp.path.as_str(),
                hash,
                size,
                func,
                inp.is_tool,
                inp.symlink_target_path.as_str(),
            )
        })
        .collect();
    inputs.sort();
    hash_framed(&mut hasher, b"inputs");
    hasher.update((inputs.len() as u64).to_le_bytes());
    for (path, hash, size, func, is_tool, symlink) in inputs {
        hash_framed(&mut hasher, path.as_bytes());
        hash_framed(&mut hasher, hash.as_bytes());
        hash_framed(&mut hasher, size.as_bytes());
        hash_framed(&mut hasher, func.as_bytes());
        hasher.update([u8::from(is_tool)]);
        hash_framed(&mut hasher, symlink.as_bytes());
    }
    let outputs = spawn_output_args(&exec.command_args);
    hash_framed(&mut hasher, b"outputs");
    hasher.update((outputs.len() as u64).to_le_bytes());
    for out in outputs {
        hash_framed(&mut hasher, out.as_bytes());
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity("derived:".len() + 64);
    hex.push_str("derived:");
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Streams Bazel's `--execution_log_json_file` (pretty-printed concatenated
/// `SpawnExec` JSON objects) and builds a bound `ExecutionLog` recording every
/// `LedareSimulate` entry, preserving multiplicity: each the solver
/// target's (`SOLVER_LABEL`), as every pool's sessions are.
///
/// Refuses any `LedareSimulate` action lacking a single `--request=<path>`
/// argument or a non-empty `targetLabel`.
pub fn parse_execution_log(
    log_path: &Path,
    invocation_id: &str,
    queried_pools: &[String],
) -> Result<ExecutionLog, String> {
    if invocation_id.is_empty() {
        return Err("execution log requires a non-empty invocation_id".to_string());
    }
    let file = File::open(log_path)
        .map_err(|err| format!("can't open execution log {}: {err}", log_path.display()))?;
    let reader = BufReader::with_capacity(256 * 1024, file);
    let stream = serde_json::Deserializer::from_reader(reader).into_iter::<SpawnExec>();

    let mut simulate_actions = Vec::new();
    for (idx, item) in stream.enumerate() {
        let exec = item.map_err(|err| {
            format!(
                "invalid JSON in execution log {} entry {}: {err}",
                log_path.display(),
                idx + 1
            )
        })?;
        if exec.mnemonic != "LedareSimulate" {
            continue;
        }
        if exec.target_label.is_empty() {
            return Err(format!(
                "LedareSimulate entry {} in {} is missing targetLabel",
                idx + 1,
                log_path.display()
            ));
        }
        let target_label = normalize_label(&exec.target_label).to_string();
        let mut request_args = Vec::new();
        for arg in &exec.command_args {
            if arg == "--request" {
                return Err(format!(
                    "LedareSimulate action for {target_label} passed bare '--request' without '=<path>'"
                ));
            }
            if let Some(val) = arg.strip_prefix("--request=") {
                request_args.push(val);
            }
        }
        if request_args.len() != 1 {
            return Err(format!(
                "LedareSimulate action for {target_label} expected exactly 1 '--request=<path>' argument, found {}",
                request_args.len()
            ));
        }
        let request_path = normalize_request_arg_path(request_args[0])
            .map_err(|err| format!("LedareSimulate action for {target_label}: {err}"))?;
        let spawn_digest = spawn_digest_for(&exec);
        simulate_actions.push(SimulateAction {
            request_path,
            target_label,
            // A spawn that another of the same key in flight satisfied,
            // as path mapping makes every pool's and stage's spawn of a
            // session one key, ran no kernel of its own.
            cache_hit: exec.cache_hit || exec.runner == "deduplicated",
            spawn_digest,
            ..Default::default()
        });
    }

    simulate_actions.sort_by(|a, b| {
        a.request_path
            .cmp(&b.request_path)
            .then_with(|| a.target_label.cmp(&b.target_label))
            .then_with(|| a.cache_hit.cmp(&b.cache_hit))
            .then_with(|| a.spawn_digest.cmp(&b.spawn_digest))
    });

    let mut normalized_pools: Vec<String> = queried_pools
        .iter()
        .map(|p| normalize_label(p).to_string())
        .collect();
    normalized_pools.sort();
    normalized_pools.dedup();

    Ok(ExecutionLog {
        invocation_id: invocation_id.to_string(),
        queried_pools: normalized_pools,
        simulate_actions,
        ..Default::default()
    })
}

/// Computes lowercase hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// Computes the SHA-256 of `plan`'s canonical encoding with
/// `Preparation.identity` cleared.
pub fn plan_without_identity_sha256(plan: &Preparation) -> String {
    let mut stripped = plan.clone();
    stripped.identity.clear();
    sha256_hex(&stripped.encode_to_vec())
}

/// The type name of a symmetry pool's state (ledare/signoff/symmetry/
/// calibration.proto), whose plan carries a digest of what the pool's
/// identity is of, the PDK, the circuit and the extracted netlist, and
/// whose batch carries a digest of that plan.
pub const CALIBRATION_STATE: &str = "ledare.CalibrationState";

/// The order in which upb's deterministic encoding writes two string map keys:
/// by their bytes as far as the shorter goes, and the longer first where one
/// is a proper prefix of the other (matching `signoff_prepared::upb_maps::upb_order`).
fn upb_order(a: &str, b: &str) -> std::cmp::Ordering {
    let common = a.len().min(b.len());
    a.as_bytes()[..common]
        .cmp(&b.as_bytes()[..common])
        .then_with(|| b.len().cmp(&a.len()))
}

/// Encodes `plan` in the exact canonical bytes hashed by
/// `ledare/signoff/measure/symmetry_plan.rs::plan_bytes` (which
/// `symmetry_readings.rs::reduce` checks via `plan_digest`): fields 1-6 in
/// field-number order, with map entries sorted in upb's deterministic order
/// (`upb_order`), not `BTreeMap` lexicographical order.
///
/// Keep this encoder in sync with `symmetry_plan::plan_bytes` — any change to
/// either must update the other (verified by
/// `calibration_batch_digest_hashes_merged_plan_as_symmetry_reader_does` in
/// `ledare/spec/gate/tests.rs`).
fn calibration_plan_bytes(plan: &CalibrationPlan) -> Vec<u8> {
    fn varint(mut value: u64, out: &mut Vec<u8>) {
        while value >= 0x80 {
            out.push((value as u8) | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }
    fn delimited(number: u32, bytes: &[u8], out: &mut Vec<u8>) {
        varint(u64::from(number << 3 | 2), out);
        varint(bytes.len() as u64, out);
        out.extend_from_slice(bytes);
    }
    fn double(number: u32, value: f64, out: &mut Vec<u8>) {
        varint(u64::from(number << 3 | 1), out);
        out.extend_from_slice(&value.to_le_bytes());
    }
    fn map<V>(
        number: u32,
        entries: &BTreeMap<String, V>,
        mut value: impl FnMut(&V, &mut Vec<u8>),
        out: &mut Vec<u8>,
    ) {
        let mut ordered: Vec<(&String, &V)> = entries.iter().collect();
        ordered.sort_by(|(a, _), (b, _)| upb_order(a, b));
        for (key, found) in ordered {
            let mut entry = Vec::new();
            delimited(1, key.as_bytes(), &mut entry);
            value(found, &mut entry);
            delimited(number, &entry, out);
        }
    }

    let mut found = Vec::new();
    if !plan.identity_digest.is_empty() {
        delimited(1, &plan.identity_digest, &mut found);
    }
    if plan.samples != 0 {
        varint(2 << 3, &mut found);
        varint(u64::from(plan.samples), &mut found);
    }
    if plan.has_operating_point {
        varint(3 << 3, &mut found);
        varint(1, &mut found);
    }
    let terminals = |values: &BTreeMap<String, f64>, entry: &mut Vec<u8>| {
        let mut value = Vec::new();
        map(1, values, |v, e| double(2, *v, e), &mut value);
        delimited(2, &value, entry);
    };
    map(
        4,
        &plan.currents,
        |found, entry| terminals(&found.amperes, entry),
        &mut found,
    );
    for item in &plan.calibrations {
        delimited(5, &item.encode_to_vec(), &mut found);
    }
    map(
        6,
        &plan.voltages,
        |found, entry| terminals(&found.volts, entry),
        &mut found,
    );
    found
}

/// Computes the SHA-256 digest of `plan` as `symmetry_readings.rs::reduce`
/// (`symmetry_plan::plan_digest`) does.
fn calibration_plan_digest(plan: &CalibrationPlan) -> Vec<u8> {
    Sha256::digest(calibration_plan_bytes(plan)).to_vec()
}

/// Validates a `CalibrationState`'s single `CalibrationBatch` against its
/// merged decoded `CalibrationPlan`, matching the plan and batch invariants
/// enforced by `ledare/signoff/measure/symmetry_readings.rs::reduce`:
/// - `plan.samples >= 2` and `batch.batch_count >= 1`;
/// - `batch.plan_digest` equals `calibration_plan_digest(plan)`;
/// - `batch.batch_index < batch.batch_count` and (since `CalibrationState`
///   carries one batch) `batch.batch_count == 1`;
/// - every sample `(calibration_index, sample)` lies in
///   `0..plan.calibrations.len()` and `1..=plan.samples` without duplicates,
///   and all `plan.calibrations.len() * plan.samples` samples are present;
/// - `plan.has_operating_point` holds whenever `plan.currents` is non-empty or
///   any calibration item is a MOSFET (`!item.passive.is_set()`).
fn validate_calibration_batch(
    plan: &CalibrationPlan,
    batch: &CalibrationBatch,
) -> Result<(), String> {
    if plan.samples < 2 || batch.batch_count < 1 {
        return Err("invalid calibration plan or missing batches".to_string());
    }
    if batch.plan_digest.as_slice() != calibration_plan_digest(plan).as_slice() {
        return Err(
            "its calibration batch's plan_digest isn't its plan's: a batch of another plan"
                .to_string(),
        );
    }
    if batch.batch_index >= batch.batch_count {
        return Err("inconsistent calibration batch coordinates".to_string());
    }
    if batch.batch_count != 1 {
        return Err("missing calibration batches".to_string());
    }
    let units = plan.calibrations.len();
    let mut seen_samples: BTreeSet<(u32, u32)> = BTreeSet::new();
    for difference in &batch.differences {
        let key = (difference.calibration_index, difference.sample);
        if !((key.0 as usize) < units && 1 <= key.1 && key.1 <= plan.samples) {
            return Err("unexpected calibration sample".to_string());
        }
        if !seen_samples.insert(key) {
            return Err("duplicate or misassigned calibration sample".to_string());
        }
    }
    if units.checked_mul(plan.samples as usize) != Some(seen_samples.len()) {
        return Err("missing calibration samples".to_string());
    }
    let mosfets = plan.calibrations.iter().any(|item| !item.passive.is_set());
    if !plan.has_operating_point && (!plan.currents.is_empty() || mosfets) {
        return Err("calibration data without an operating point".to_string());
    }
    Ok(())
}

/// `plan` without what binds it to its pool's identity: `Preparation.identity`,
/// and in each invocation's `ledare.CalibrationState`, the plan's
/// `identity_digest` and the batch's `plan_digest`, each cleared, the state
/// encoded again. Refused: an undecodable `ledare.CalibrationState`, or a
/// batch that fails the symmetry reader's plan/batch invariants
/// (`validate_calibration_batch`, matching `symmetry_readings.rs::reduce`), so
/// that a malformed or stale calibration state isn't accepted or taken for one
/// that differs only in its identity.
pub fn plan_without_bound_identity(plan: &Preparation) -> Result<Preparation, String> {
    let mut stripped = plan.clone();
    stripped.identity.clear();
    for invocation in &mut stripped.invocations {
        let Some(state) = invocation.state.as_option_mut() else {
            continue;
        };
        if state.type_name != CALIBRATION_STATE {
            continue;
        }
        let mut calibration =
            build_decode::decode::<CalibrationState>(&state.payload).map_err(|err| {
                format!(
                    "invocation {}: cannot decode {CALIBRATION_STATE}: {err}",
                    invocation.id
                )
            })?;
        if let Some(batch) = calibration.batch.as_option() {
            validate_calibration_batch(&calibration.plan, batch)
                .map_err(|err| format!("invocation {}: {err}", invocation.id))?;
        }
        if let Some(found) = calibration.plan.as_option_mut() {
            found.identity_digest.clear();
        }
        if let Some(batch) = calibration.batch.as_option_mut() {
            batch.plan_digest.clear();
        }
        state.payload = calibration.encode_to_vec();
    }
    Ok(stripped)
}

/// Computes the SHA-256 of the canonical encoding of `plan` without what
/// binds it to its pool's identity (`plan_without_bound_identity`).
pub fn plan_without_bound_identity_sha256(plan: &Preparation) -> Result<String, String> {
    Ok(sha256_hex(
        &plan_without_bound_identity(plan)?.encode_to_vec(),
    ))
}

/// Computes the exact sorted file names written to `requests_<n>` and
/// `mismatch_requests_<n>` for the stage whose merged plan is `current`, given
/// the prior stage's merged plan `previous` (`None` for stage 0).
///
/// Mirrors `ledare/toolbox/ngspice/merge/lib.rs::merge`: every digest newly
/// added to `seen_requests` / `seen_mismatch_requests` in this stage was
/// emitted either as a solo `<digest>.binpb` or as part of a new
/// `CombinedSession` entry appended to `combined`, written under
/// `<combined.digest>.binpb`.
pub fn stage_request_names(
    previous: Option<&Preparation>,
    current: &Preparation,
) -> Result<(BTreeSet<String>, BTreeSet<String>), String> {
    let prev_normal: BTreeSet<&str> = previous
        .map(|p| p.seen_requests.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let prev_mismatch: BTreeSet<&str> = previous
        .map(|p| {
            p.seen_mismatch_requests
                .iter()
                .map(String::as_str)
                .collect()
        })
        .unwrap_or_default();
    let prev_combined = previous.map(|p| p.combined.as_slice()).unwrap_or(&[]);

    let curr_normal: BTreeSet<&str> = current.seen_requests.iter().map(String::as_str).collect();
    let curr_mismatch: BTreeSet<&str> = current
        .seen_mismatch_requests
        .iter()
        .map(String::as_str)
        .collect();

    if !prev_normal.is_subset(&curr_normal) {
        return Err("seen_requests shrank relative to the previous stage".to_string());
    }
    if !prev_mismatch.is_subset(&curr_mismatch) {
        return Err("seen_mismatch_requests shrank relative to the previous stage".to_string());
    }
    if current.combined.len() < prev_combined.len()
        || &current.combined[..prev_combined.len()] != prev_combined
    {
        return Err("combined sessions do not extend the previous stage's prefix".to_string());
    }

    let fresh_normal: BTreeSet<&str> = curr_normal.difference(&prev_normal).copied().collect();
    let fresh_mismatch: BTreeSet<&str> =
        curr_mismatch.difference(&prev_mismatch).copied().collect();
    let new_combined = &current.combined[prev_combined.len()..];

    let mut covered_normal: BTreeSet<&str> = BTreeSet::new();
    let mut covered_mismatch: BTreeSet<&str> = BTreeSet::new();
    let mut normal_files: BTreeSet<String> = BTreeSet::new();
    let mut mismatch_files: BTreeSet<String> = BTreeSet::new();

    for session in new_combined {
        if session.digest.is_empty() {
            return Err("combined session has an empty digest".to_string());
        }
        if session.members.len() < 2 {
            return Err(format!(
                "combined session {} has {} member(s), expected at least 2",
                session.digest,
                session.members.len()
            ));
        }
        let (fresh, covered, out_files, kind) = if session.mismatch_models {
            (
                &fresh_mismatch,
                &mut covered_mismatch,
                &mut mismatch_files,
                "mismatch",
            )
        } else {
            (
                &fresh_normal,
                &mut covered_normal,
                &mut normal_files,
                "normal",
            )
        };
        for member in &session.members {
            if !fresh.contains(member.as_str()) {
                return Err(format!(
                    "{kind} combined session {} names member {member} which is not fresh in this stage",
                    session.digest
                ));
            }
            if !covered.insert(member.as_str()) {
                return Err(format!(
                    "{kind} member {member} is covered by two combined sessions in one stage"
                ));
            }
        }
        out_files.insert(format!("{}.binpb", session.digest));
    }

    for digest in &fresh_normal {
        if !covered_normal.contains(digest) {
            normal_files.insert(format!("{digest}.binpb"));
        }
    }
    for digest in &fresh_mismatch {
        if !covered_mismatch.contains(digest) {
            mismatch_files.insert(format!("{digest}.binpb"));
        }
    }

    Ok((normal_files, mismatch_files))
}

/// Computes the exact expected set of mismatch member digests active or
/// introduced in `stage` (`fresh_mismatch ∪ active_mismatch`).
pub fn expected_stage_mismatch_members(
    previous: Option<&Preparation>,
    current: &Preparation,
    stage: u32,
) -> Result<BTreeSet<String>, String> {
    let prev_mismatch: BTreeSet<&str> = previous
        .map(|p| {
            p.seen_mismatch_requests
                .iter()
                .map(String::as_str)
                .collect()
        })
        .unwrap_or_default();
    let curr_mismatch: BTreeSet<&str> = current
        .seen_mismatch_requests
        .iter()
        .map(String::as_str)
        .collect();
    if !prev_mismatch.is_subset(&curr_mismatch) {
        return Err("seen_mismatch_requests shrank relative to the previous stage".to_string());
    }
    let mut expected: BTreeSet<String> = curr_mismatch
        .difference(&prev_mismatch)
        .map(|s| (*s).to_string())
        .collect();
    let active_stage_count = stage
        .checked_add(1)
        .ok_or_else(|| format!("stage index overflow for stage {stage}"))?;
    for inv in &current.invocations {
        if inv.stages > active_stage_count {
            return Err(format!(
                "invocation {:?} has stages={} in stage_{stage}",
                inv.id, inv.stages
            ));
        }
        if inv.stages == active_stage_count {
            for sess in &inv.sessions {
                if sess.mismatch_models {
                    if !curr_mismatch.contains(sess.digest.as_str()) {
                        return Err(format!(
                            "active invocation {:?} references mismatch digest {} absent from seen_mismatch_requests",
                            inv.id, sess.digest
                        ));
                    }
                    expected.insert(sess.digest.clone());
                }
            }
        }
    }
    Ok(expected)
}

/// Counts unknown protobuf fields across `plan` and every nested message so
/// decoding fails loudly instead of silently dropping unrecognised fields.
fn unknown_field_count(plan: &Preparation) -> usize {
    let mut count = plan.__buffa_unknown_fields.len();
    for inv in &plan.invocations {
        count += inv.__buffa_unknown_fields.len();
        if let Some(state) = inv.state.as_option() {
            count += state.__buffa_unknown_fields.len();
        }
        for session in &inv.sessions {
            count += session.__buffa_unknown_fields.len();
        }
        for stressed in &inv.stressed {
            count += stressed.__buffa_unknown_fields.len();
            for module in &stressed.modules {
                count += module.__buffa_unknown_fields.len();
            }
        }
    }
    for combined in &plan.combined {
        count += combined.__buffa_unknown_fields.len();
    }
    count
}

/// Counts unknown protobuf fields across a decoded `SessionRequest`.
fn session_request_unknown_field_count(req: &BuffaSessionRequest) -> usize {
    req.__buffa_unknown_fields.len()
        + req
            .outputs
            .iter()
            .map(|o| o.__buffa_unknown_fields.len())
            .sum::<usize>()
}

/// Counts unknown protobuf fields across an entire decoded `PoolListing`.
fn listing_unknown_field_count(listing: &PoolListing) -> usize {
    let mut count = listing.__buffa_unknown_fields.len();
    if let Some(log) = listing.execution_log.as_option() {
        count += log.__buffa_unknown_fields.len();
        for action in &log.simulate_actions {
            count += action.__buffa_unknown_fields.len();
        }
    }
    for pool in &listing.pools {
        count += pool.__buffa_unknown_fields.len();
        for stage in &pool.stages {
            count += stage.__buffa_unknown_fields.len();
            for req in &stage.requests {
                count += req.__buffa_unknown_fields.len();
            }
            for req in &stage.mismatch_requests {
                count += req.__buffa_unknown_fields.len();
            }
            if let Some(plan) = stage.plan.as_option() {
                count += unknown_field_count(plan);
            }
            for member in &stage.mismatch_members {
                count += member.__buffa_unknown_fields.len();
            }
        }
    }
    count
}

/// Decodes a binary `Preparation` plan from `bytes`, refusing unknown fields.
fn decode_plan_bytes(bytes: &[u8], what: &str) -> Result<Preparation, String> {
    let plan: Preparation =
        build_decode::decode(bytes).map_err(|err| format!("can't decode {what}: {err}"))?;
    let unknown = unknown_field_count(&plan);
    if unknown > 0 {
        return Err(format!(
            "{what}: contains {unknown} unknown protobuf field(s)"
        ));
    }
    Ok(plan)
}

/// Decodes a binary `Preparation` plan from `path`, refusing unknown fields.
fn decode_plan(path: &Path) -> Result<Preparation, String> {
    let bytes = fs::read(path).map_err(|err| format!("can't read {}: {err}", path.display()))?;
    decode_plan_bytes(&bytes, &path.display().to_string())
}

/// Decodes a binary `PoolListing` (`.binpb`), refusing unknown fields anywhere
/// in the message tree.
pub fn decode_listing_binpb(bytes: &[u8]) -> Result<PoolListing, String> {
    let listing: PoolListing = build_decode::decode(bytes)
        .map_err(|err| format!("can't decode binary PoolListing: {err}"))?;
    let unknown = listing_unknown_field_count(&listing);
    if unknown > 0 {
        return Err(format!(
            "binary PoolListing contains {unknown} unknown protobuf field(s)"
        ));
    }
    Ok(listing)
}

/// Loads a `PoolListing` from disk, reading `.binpb` as binary protobuf,
/// `.txtpb` as textproto, and sniffing any other extension by content.
pub fn load_listing(path: &Path) -> Result<PoolListing, String> {
    let raw = fs::read(path).map_err(|err| format!("can't read {}: {err}", path.display()))?;
    let ext = path.extension().and_then(|e| e.to_str());
    match ext {
        Some("binpb") => decode_listing_binpb(&raw),
        Some("txtpb") => {
            let text = String::from_utf8(raw)
                .map_err(|err| format!("textproto listing is not valid UTF-8: {err}"))?;
            parse_listing(&text)
        }
        _ => {
            if raw.is_empty() {
                return Ok(PoolListing::default());
            }
            if let Ok(text) = std::str::from_utf8(&raw) {
                let trimmed = text.trim_start();
                if trimmed.starts_with('#') || trimmed.starts_with("pools") {
                    return parse_listing(text);
                }
            }
            decode_listing_binpb(&raw)
        }
    }
}

/// Hashes every named file in `dir`, returning sorted `RequestDigest` entries.
fn hash_named_files(dir: &Path, names: &BTreeSet<String>) -> Result<Vec<RequestDigest>, String> {
    let mut entries = Vec::with_capacity(names.len());
    for name in names {
        let path = dir.join(name);
        let bytes =
            fs::read(&path).map_err(|err| format!("can't read {}: {err}", path.display()))?;
        entries.push(RequestDigest {
            name: name.clone(),
            sha256: sha256_hex(&bytes),
            ..Default::default()
        });
    }
    Ok(entries)
}

/// Inspects every stage `0..=final_stage` of pool `label` (of rule `kind`)
/// in `pool_dir`, following each merged `stage_<n>.binpb`'s own names rather
/// than scanning directories.
pub fn inspect_pool(
    label: &str,
    kind: PoolKind,
    pool_dir: &Path,
    final_stage: u32,
) -> Result<Pool, String> {
    let mut stages = Vec::with_capacity(final_stage as usize + 1);
    let mut previous: Option<Preparation> = None;

    for stage in 0..=final_stage {
        let manifest_path = pool_dir.join(format!("stage_{stage}.binpb"));
        let plan =
            decode_plan(&manifest_path).map_err(|err| format!("{label} stage_{stage}: {err}"))?;
        let (normal_names, mismatch_names) = stage_request_names(previous.as_ref(), &plan)
            .map_err(|err| format!("{label} stage_{stage}: {err}"))?;

        let requests = hash_named_files(&pool_dir.join(format!("requests_{stage}")), &normal_names)
            .map_err(|err| format!("{label} stage_{stage}: {err}"))?;
        let mismatch_requests = hash_named_files(
            &pool_dir.join(format!("mismatch_requests_{stage}")),
            &mismatch_names,
        )
        .map_err(|err| format!("{label} stage_{stage}: {err}"))?;

        stages.push(Stage {
            stage: Some(stage),
            identity: plan.identity.clone(),
            plan_sha256: plan_without_identity_sha256(&plan),
            unbound_plan_sha256: plan_without_bound_identity_sha256(&plan)
                .map_err(|err| format!("{label} stage_{stage}: {err}"))?,
            requests,
            mismatch_requests,
            ..Default::default()
        });
        previous = Some(plan);
    }

    Ok(Pool {
        label: label.to_string(),
        kind: EnumValue::from(kind),
        stages,
        ..Default::default()
    })
}

/// Reads `bep_file.path` and verifies `sha256_hex(raw_bytes) == bep_digest`
/// before any protobuf decoding, refusing missing or malformed BEP digests.
fn read_verified_bep_file<'a>(
    bep_file: &'a BepFile,
    what: &str,
) -> Result<(&'a str, Vec<u8>), String> {
    let Some(bep_digest) = bep_file.digest.as_deref() else {
        return Err(format!("{what}: BEP gave no digest"));
    };
    if !is_valid_sha256_hex(bep_digest) {
        return Err(format!(
            "{what}: BEP digest {bep_digest:?} is not a 64-char lowercase hex SHA-256"
        ));
    }
    let raw_bytes = fs::read(&bep_file.path)
        .map_err(|err| format!("{what}: can't read {}: {err}", bep_file.path.display()))?;
    let actual_sha = sha256_hex(&raw_bytes);
    if actual_sha != bep_digest {
        return Err(format!(
            "{what}: raw bytes SHA-256 {actual_sha} differ from BEP digest {bep_digest}"
        ));
    }
    Ok((bep_digest, raw_bytes))
}

/// Authenticates one request file by BEP URI and digest: verifies
/// `sha256_hex(raw_bytes) == bep_digest == stem`, decodes `SessionRequest`
/// refusing unknown fields, and verifies canonical re-encoding equals `raw_bytes`.
fn read_authenticated_request(
    bep_file: &BepFile,
    filename: &str,
    what: &str,
) -> Result<(BuffaSessionRequest, Vec<u8>, String), String> {
    let Some(stem) = filename.strip_suffix(".binpb") else {
        return Err(format!(
            "{what}: request filename {filename:?} does not end with '.binpb'"
        ));
    };
    if !is_valid_sha256_hex(stem) {
        return Err(format!(
            "{what}: request filename stem {stem:?} is not a 64-char lowercase hex SHA-256"
        ));
    }
    let (bep_digest, raw_bytes) = read_verified_bep_file(bep_file, what)?;
    if bep_digest != stem {
        return Err(format!(
            "{what}: BEP/file SHA-256 {bep_digest} does not match filename stem {stem}"
        ));
    }
    let req: BuffaSessionRequest = build_decode::decode(&raw_bytes)
        .map_err(|err| format!("{what}: can't decode SessionRequest: {err}"))?;
    let unknown = session_request_unknown_field_count(&req);
    if unknown > 0 {
        return Err(format!(
            "{what}: SessionRequest contains {unknown} unknown protobuf field(s)"
        ));
    }
    if req.encode_to_vec() != raw_bytes {
        return Err(format!(
            "{what}: SessionRequest canonical re-encoding differs from raw bytes on disk"
        ));
    }
    Ok((req, raw_bytes, stem.to_string()))
}

fn buffa_to_prost_request(req: &BuffaSessionRequest) -> ProstSessionRequest {
    ProstSessionRequest {
        deck: req.deck.clone(),
        spiceinit: req.spiceinit.clone(),
        outputs: req
            .outputs
            .iter()
            .map(|o| ProstOutput {
                name: o.name.clone(),
                plot_prefix: o.plot_prefix.clone(),
                text: o.text,
            })
            .collect(),
    }
}

/// Consumes exactly `char_count` Unicode scalar values from `text[*cursor..]`,
/// advancing `*cursor` and returning the slice.
fn take_chars<'a>(text: &'a str, cursor: &mut usize, char_count: usize) -> Result<&'a str, String> {
    let start = *cursor;
    let slice = &text[start..];
    if char_count == 0 {
        return Ok("");
    }
    let mut iter = slice.char_indices();
    let Some((last_idx, last_ch)) = iter.nth(char_count - 1) else {
        return Err(format!(
            "unexpected end of combined deck while reading {char_count} character(s)"
        ));
    };
    let byte_len = last_idx + last_ch.len_utf8();
    *cursor = start + byte_len;
    Ok(&text[start..*cursor])
}

/// Consumes one member's `own` slice from a combined deck at `*cursor`,
/// un-prefixing `@LEDARE_OUTPUT@/m<position>_` back to `@LEDARE_OUTPUT@/`
/// until `target_orig_chars` original characters have been reconstructed.
fn take_unprefixed_own(
    deck: &str,
    cursor: &mut usize,
    position: usize,
    target_orig_chars: usize,
) -> Result<String, String> {
    let written_to = format!("{}/", preparation_merge::OUTPUT);
    let member_marker = format!("{written_to}m{position}_");
    let written_to_chars = written_to.chars().count();

    let mut out = String::with_capacity(target_orig_chars);
    let mut orig_chars = 0usize;
    let mut cur = *cursor;

    while orig_chars < target_orig_chars {
        let rem = &deck[cur..];
        if rem.is_empty() {
            return Err(format!(
                "unexpected end of combined deck while unmerging member m{position}_ \
                 (read {orig_chars}/{target_orig_chars} chars)"
            ));
        }
        if rem.starts_with(&member_marker) {
            if orig_chars + written_to_chars > target_orig_chars {
                return Err(format!(
                    "member m{position}_ output marker crosses seam boundary at {orig_chars}/{target_orig_chars}"
                ));
            }
            out.push_str(&written_to);
            orig_chars += written_to_chars;
            cur += member_marker.len();
        } else if rem.starts_with(&written_to) {
            return Err(format!(
                "combined deck member m{position}_ slice contains unprefixed output marker"
            ));
        } else {
            let ch = rem.chars().next().expect("checked non-empty");
            out.push(ch);
            orig_chars += 1;
            cur += ch.len_utf8();
        }
    }

    if !out.ends_with('\n') {
        return Err(format!(
            "unmerged member m{position}_ slice does not end at a newline"
        ));
    }
    *cursor = cur;
    Ok(out)
}

/// Unmerges a combined mismatch `SessionRequest` into its member requests using
/// `CombinedSession.{members,shared_outputs}` and each member's
/// `PreparedSession.{shared,seams}`, verifies every reconstructed member hashes
/// to its recorded `member_digest`, and re-merges the authenticated members via
/// `preparation_merge::combined_request` requiring exact byte equality with
/// `combined_raw_bytes` and exact `shared_outputs` equality.
pub fn unmerge_and_authenticate_combined_mismatch(
    combined_session: &CombinedSession,
    combined_req: &BuffaSessionRequest,
    combined_raw_bytes: &[u8],
    member_layouts: &BTreeMap<String, (u32, Vec<u32>)>,
    what: &str,
) -> Result<Vec<(String, BuffaSessionRequest)>, String> {
    if !combined_session.mismatch_models {
        return Err(format!("{what}: expected mismatch_models == true"));
    }
    let member_count = combined_session.members.len();
    if member_count < 2 {
        return Err(format!(
            "{what}: combined session has {member_count} member(s), expected at least 2"
        ));
    }
    if !combined_session.members.windows(2).all(|w| w[0] < w[1]) {
        return Err(format!(
            "{what}: CombinedSession.members are not strictly sorted"
        ));
    }

    let mut layouts: Vec<(u32, &[u32])> = Vec::with_capacity(member_count);
    for digest in &combined_session.members {
        let Some((shared, seams)) = member_layouts.get(digest) else {
            return Err(format!(
                "{what}: combined member {digest} has no PreparedSession layout in stage plan"
            ));
        };
        layouts.push((*shared, seams.as_slice()));
    }

    let shared_0 = layouts[0].0;
    let seams_len = layouts[0].1.len();
    if shared_0 == 0 {
        return Err(format!("{what}: combined mismatch member has shared == 0"));
    }
    if seams_len == 0 || seams_len.is_multiple_of(2) {
        return Err(format!(
            "{what}: combined mismatch member must have a non-empty odd seams list, got len={seams_len}"
        ));
    }
    for (pos, &(shared, seams)) in layouts.iter().enumerate() {
        if shared != shared_0 {
            return Err(format!(
                "{what}: member {pos} shared={shared} differs from member 0 shared={shared_0}"
            ));
        }
        if seams.len() != seams_len {
            return Err(format!(
                "{what}: member {pos} seams len {} differs from member 0 len {seams_len}",
                seams.len()
            ));
        }
        let mut prev = shared;
        for &seam in seams {
            if seam <= prev {
                return Err(format!(
                    "{what}: member {pos} seams {seams:?} are not strictly increasing past shared={shared}"
                ));
            }
            prev = seam;
        }
    }

    let k = seams_len.div_ceil(2);
    let mut shared_lens: Vec<usize> = Vec::with_capacity(k);
    shared_lens.push(shared_0 as usize);
    for i in 1..k {
        let expected_len = (layouts[0].1[2 * i - 1] - layouts[0].1[2 * i - 2]) as usize;
        for (pos, &(_, seams)) in layouts.iter().enumerate().skip(1) {
            let actual_len = (seams[2 * i - 1] - seams[2 * i - 2]) as usize;
            if actual_len != expected_len {
                return Err(format!(
                    "{what}: member {pos} shared part {i} length {actual_len} differs from member 0 length {expected_len}"
                ));
            }
        }
        shared_lens.push(expected_len);
    }

    let mut own_lens: Vec<Vec<usize>> = vec![Vec::with_capacity(k); member_count];
    for (pos, &(shared, seams)) in layouts.iter().enumerate() {
        own_lens[pos].push((seams[0] - shared) as usize);
        for i in 1..k {
            own_lens[pos].push((seams[2 * i] - seams[2 * i - 1]) as usize);
        }
    }

    // Unmerge the combined deck.
    let deck = combined_req.deck.as_str();
    if !deck.ends_with(DECK_END) {
        return Err(format!(
            "{what}: combined deck does not end with {DECK_END:?}"
        ));
    }
    let mut cursor = 0usize;
    let mut shared_parts: Vec<&str> = Vec::with_capacity(k + 1);
    let first_shared =
        take_chars(deck, &mut cursor, shared_lens[0]).map_err(|err| format!("{what}: {err}"))?;
    if !first_shared.ends_with('\n') {
        return Err(format!("{what}: shared part 0 does not end with a newline"));
    }
    shared_parts.push(first_shared);

    let mut member_owns: Vec<Vec<String>> = vec![Vec::with_capacity(k); member_count];
    for i in 0..k {
        for pos in 0..member_count {
            let own = take_unprefixed_own(deck, &mut cursor, pos, own_lens[pos][i])
                .map_err(|err| format!("{what}: {err}"))?;
            member_owns[pos].push(own);
        }
        if i + 1 < k {
            let next_shared = take_chars(deck, &mut cursor, shared_lens[i + 1])
                .map_err(|err| format!("{what}: {err}"))?;
            if !next_shared.ends_with('\n') {
                return Err(format!(
                    "{what}: shared part {} does not end with a newline",
                    i + 1
                ));
            }
            shared_parts.push(next_shared);
        }
    }
    let tail_shared = &deck[cursor..];
    if !tail_shared.ends_with(DECK_END) {
        return Err(format!(
            "{what}: combined deck tail after last member does not end with {DECK_END:?}"
        ));
    }
    shared_parts.push(tail_shared);

    // Unmerge outputs: bucket member-prefixed outputs and shared outputs.
    let mut shared_out_index: HashMap<&str, usize> =
        HashMap::with_capacity(combined_session.shared_outputs.len());
    for (idx, name) in combined_session.shared_outputs.iter().enumerate() {
        if shared_out_index.insert(name.as_str(), idx).is_some() {
            return Err(format!(
                "{what}: duplicate shared output {name:?} in CombinedSession"
            ));
        }
    }
    let mut shared_out_slots: Vec<Option<session_buffa_proto::ledare::sim::Output>> =
        vec![None; combined_session.shared_outputs.len()];
    let mut member_outputs: Vec<Vec<session_buffa_proto::ledare::sim::Output>> =
        vec![Vec::new(); member_count];

    for output in &combined_req.outputs {
        if let Some(&slot) = shared_out_index.get(output.name.as_str()) {
            if shared_out_slots[slot].replace(output.clone()).is_some() {
                return Err(format!(
                    "{what}: duplicate shared output {:?} in combined SessionRequest",
                    output.name
                ));
            }
            continue;
        }
        let mut matched_pos = None;
        if let Some(rest) = output.name.strip_prefix('m')
            && let Some((digits, stripped_name)) = rest.split_once('_')
            && let Some(pos) = parse_stage_number(digits).map(|v| v as usize)
            && pos < member_count
            && !stripped_name.is_empty()
        {
            let mut unprefixed = output.clone();
            unprefixed.name = stripped_name.to_string();
            member_outputs[pos].push(unprefixed);
            matched_pos = Some(pos);
        }
        if matched_pos.is_none() {
            return Err(format!(
                "{what}: combined SessionRequest output {:?} matches neither a member m<0..{member_count}>_ nor shared_outputs",
                output.name
            ));
        }
    }

    let mut shared_out_objs = Vec::with_capacity(shared_out_slots.len());
    for (idx, slot) in shared_out_slots.into_iter().enumerate() {
        let Some(obj) = slot else {
            return Err(format!(
                "{what}: CombinedSession shared output {:?} is missing from combined SessionRequest",
                combined_session.shared_outputs[idx]
            ));
        };
        shared_out_objs.push(obj);
    }

    // Reconstruct every member and authenticate its SHA-256 digest.
    let mut reconstructed: Vec<(String, BuffaSessionRequest)> = Vec::with_capacity(member_count);
    let mut prost_members: Vec<preparation_merge::Member> = Vec::with_capacity(member_count);
    for pos in 0..member_count {
        let mut member_deck = String::new();
        for i in 0..k {
            member_deck.push_str(shared_parts[i]);
            member_deck.push_str(&member_owns[pos][i]);
        }
        member_deck.push_str(shared_parts[k]);

        let mut outputs = std::mem::take(&mut member_outputs[pos]);
        outputs.extend(shared_out_objs.iter().cloned());

        let member_req = BuffaSessionRequest {
            deck: member_deck,
            spiceinit: combined_req.spiceinit.clone(),
            outputs,
            ..Default::default()
        };
        let member_bytes = member_req.encode_to_vec();
        let actual_digest = sha256_hex(&member_bytes);
        let expected_digest = &combined_session.members[pos];
        if &actual_digest != expected_digest {
            return Err(format!(
                "{what}: reconstructed member {pos} SHA-256 {actual_digest} does not match expected {expected_digest}"
            ));
        }
        prost_members.push((
            buffa_to_prost_request(&member_req),
            layouts[pos].0,
            layouts[pos].1.to_vec(),
        ));
        reconstructed.push((expected_digest.clone(), member_req));
    }

    // Re-merge in recorded sorted `CombinedSession.members` order via
    // `preparation_merge::combined_request` and require exact byte equality
    // with the combined file on disk plus exact `shared_outputs` equality.
    let (remerged, remerged_shared_outputs) =
        preparation_merge::combined_request(&prost_members)
            .map_err(|err| format!("{what}: re-merge failed: {err}"))?;
    if remerged_shared_outputs != combined_session.shared_outputs {
        return Err(format!(
            "{what}: re-merged shared_outputs {remerged_shared_outputs:?} differ from plan {:?}",
            combined_session.shared_outputs
        ));
    }
    let remerged_bytes = remerged.encode_to_vec();
    if remerged_bytes != combined_raw_bytes {
        return Err(format!(
            "{what}: re-merged combined request bytes ({}) differ from combined file on disk ({})",
            sha256_hex(&remerged_bytes),
            sha256_hex(combined_raw_bytes)
        ));
    }

    Ok(reconstructed)
}

/// Analyzes an authenticated mismatch member `SessionRequest` for positive
/// dealt-Monte Carlo eligibility (Decided 4), delegating structural matching
/// and offset normalization to [`dealt_mc::strip_dealt_mc`].
///
/// When ineligible, strips zero values and keeps
/// `normalized_request_sha256 == digest`, `normalized_shared == shared`, and
/// `normalized_seams == seams`.
pub fn analyze_mismatch_member(
    digest: &str,
    req: &BuffaSessionRequest,
    shared: u32,
    seams: &[u32],
) -> Result<MismatchMember, String> {
    let Some(stripped) = dealt_mc::strip_dealt_mc(req, shared, seams)
        .map_err(|err| format!("mismatch member {digest}: {err}"))?
    else {
        return Ok(MismatchMember {
            digest: digest.to_string(),
            dealt_mc_eligible: false,
            dealt_values_stripped: 0,
            normalized_request_sha256: digest.to_string(),
            normalized_shared: shared,
            normalized_seams: seams.to_vec(),
            ..Default::default()
        });
    };

    let mut normalized_req = req.clone();
    normalized_req.deck = stripped.stripped_deck;
    let normalized_request_sha256 = sha256_hex(&normalized_req.encode_to_vec());

    Ok(MismatchMember {
        digest: digest.to_string(),
        dealt_mc_eligible: true,
        dealt_values_stripped: stripped.dealt_values_stripped,
        normalized_request_sha256,
        normalized_shared: stripped.normalized_shared,
        normalized_seams: stripped.normalized_seams,
        ..Default::default()
    })
}

/// Checks exact set equality between an expected filename set and an actual
/// BEP filename set, producing a clear diagnostic listing missing/extra entries.
fn verify_inventory_equal(
    expected: &BTreeSet<String>,
    actual: &BTreeSet<String>,
    what: &str,
) -> Result<(), String> {
    if expected == actual {
        return Ok(());
    }
    let missing: Vec<&str> = expected.difference(actual).map(String::as_str).collect();
    let extra: Vec<&str> = actual.difference(expected).map(String::as_str).collect();
    Err(format!(
        "{what}: BEP inventory mismatch (missing: {missing:?}, extra: {extra:?})"
    ))
}

/// Inspects every stage `0..=artifacts.final_stage` of pool `label` in pairing
/// mode (`list --pairing`), authenticating stage manifests and request files
/// against BEP digests and tree inventories, unmerging + re-merging combined
/// mismatch sessions, and recording full decoded plans and `MismatchMember`s.
pub fn inspect_pool_pairing(
    label: &str,
    kind: PoolKind,
    artifacts: &PairingPoolArtifacts,
) -> Result<Pool, String> {
    let final_stage = artifacts.final_stage;
    let mut stages = Vec::with_capacity(final_stage as usize + 1);
    let mut previous_plan: Option<Preparation> = None;
    let mut pool_member_layouts: BTreeMap<String, (u32, Vec<u32>)> = BTreeMap::new();
    let mut pool_mismatch_members: BTreeMap<String, MismatchMember> = BTreeMap::new();

    for stage in 0..=final_stage {
        let stage_tag = format!("{label} stage_{stage}");
        let manifest_bep = artifacts
            .stage_manifests
            .get(&stage)
            .ok_or_else(|| format!("{stage_tag}: missing stage_{stage}.binpb in BEP"))?;

        // Authenticate raw manifest bytes against BEP digest BEFORE decoding.
        let (_, manifest_bytes) =
            read_verified_bep_file(manifest_bep, &format!("{stage_tag} stage_{stage}.binpb"))?;
        let plan = decode_plan_bytes(&manifest_bytes, &format!("{stage_tag} stage_{stage}.binpb"))?;

        let (normal_names, mismatch_names) = stage_request_names(previous_plan.as_ref(), &plan)
            .map_err(|err| format!("{stage_tag}: {err}"))?;

        // Authenticate exact BEP tree inventory for requests_<stage> and
        // mismatch_requests_<stage>.
        let empty_bep_map = BTreeMap::new();
        let bep_norm_map = artifacts.requests.get(&stage).unwrap_or(&empty_bep_map);
        let bep_mm_map = artifacts
            .mismatch_requests
            .get(&stage)
            .unwrap_or(&empty_bep_map);
        let bep_norm_names: BTreeSet<String> = bep_norm_map.keys().cloned().collect();
        let bep_mm_names: BTreeSet<String> = bep_mm_map.keys().cloned().collect();
        verify_inventory_equal(
            &normal_names,
            &bep_norm_names,
            &format!("{stage_tag} requests_{stage}"),
        )?;
        verify_inventory_equal(
            &mismatch_names,
            &bep_mm_names,
            &format!("{stage_tag} mismatch_requests_{stage}"),
        )?;

        // For every simulated stage < final_stage, require default output
        // group's results_<stage> / mismatch_results_<stage> sessions to
        // match the exact request basenames.
        if stage < final_stage {
            let empty_set = BTreeSet::new();
            let def_res = artifacts.default_results.get(&stage).unwrap_or(&empty_set);
            let def_mm_res = artifacts
                .default_mismatch_results
                .get(&stage)
                .unwrap_or(&empty_set);
            verify_inventory_equal(
                &normal_names,
                def_res,
                &format!("{stage_tag} results_{stage} vs requests_{stage}"),
            )?;
            verify_inventory_equal(
                &mismatch_names,
                def_mm_res,
                &format!("{stage_tag} mismatch_results_{stage} vs mismatch_requests_{stage}"),
            )?;
        }

        // Collect (shared, seams) layouts for every mismatch PreparedSession
        // in this stage, requiring consistency across invocations and stages.
        for inv in &plan.invocations {
            for sess in &inv.sessions {
                if !sess.mismatch_models {
                    continue;
                }
                let layout = (sess.shared, sess.seams.clone());
                if let Some(existing) = pool_member_layouts.get(&sess.digest) {
                    if existing != &layout {
                        return Err(format!(
                            "{stage_tag}: mismatch session {} has inconsistent (shared, seams): {existing:?} vs {layout:?}",
                            sess.digest
                        ));
                    }
                } else {
                    pool_member_layouts.insert(sess.digest.clone(), layout);
                }
            }
        }

        // Authenticate every normal request file in requests_<stage>.
        let mut stage_requests = Vec::with_capacity(normal_names.len());
        for name in &normal_names {
            let bep_file = &bep_norm_map[name];
            let (_, _, stem) = read_authenticated_request(
                bep_file,
                name,
                &format!("{stage_tag} requests_{stage}/{name}"),
            )?;
            stage_requests.push(RequestDigest {
                name: name.clone(),
                sha256: stem,
                ..Default::default()
            });
        }

        // Identify newly added combined mismatch sessions in this stage.
        let prev_combined_len = previous_plan.as_ref().map_or(0, |p| p.combined.len());
        let mut new_mm_combined: BTreeMap<&str, &CombinedSession> = BTreeMap::new();
        for cs in &plan.combined[prev_combined_len..] {
            if cs.mismatch_models && new_mm_combined.insert(cs.digest.as_str(), cs).is_some() {
                return Err(format!(
                    "{stage_tag}: duplicate combined mismatch session {}",
                    cs.digest
                ));
            }
        }

        // Authenticate every mismatch request file in mismatch_requests_<stage>.
        let mut stage_mismatch_requests = Vec::with_capacity(mismatch_names.len());
        for name in &mismatch_names {
            let bep_file = &bep_mm_map[name];
            let file_what = format!("{stage_tag} mismatch_requests_{stage}/{name}");
            let (req, raw_bytes, stem) = read_authenticated_request(bep_file, name, &file_what)?;
            stage_mismatch_requests.push(RequestDigest {
                name: name.clone(),
                sha256: stem.clone(),
                ..Default::default()
            });

            if let Some(&cs) = new_mm_combined.get(stem.as_str()) {
                let members = unmerge_and_authenticate_combined_mismatch(
                    cs,
                    &req,
                    &raw_bytes,
                    &pool_member_layouts,
                    &file_what,
                )?;
                for (member_digest, member_req) in members {
                    let (shared, seams) =
                        pool_member_layouts.get(&member_digest).ok_or_else(|| {
                            format!("{file_what}: missing layout for member {member_digest}")
                        })?;
                    let mm = analyze_mismatch_member(&member_digest, &member_req, *shared, seams)
                        .map_err(|err| format!("{stage_tag}: {err}"))?;
                    if let Some(existing) = pool_mismatch_members.get(&member_digest) {
                        if existing != &mm {
                            return Err(format!(
                                "{stage_tag}: inconsistent MismatchMember for {member_digest}"
                            ));
                        }
                    } else {
                        pool_mismatch_members.insert(member_digest, mm);
                    }
                }
            } else {
                let (shared, seams) = pool_member_layouts.get(&stem).ok_or_else(|| {
                    format!(
                        "{file_what}: mismatch request {stem} has no PreparedSession in stage plan"
                    )
                })?;
                let mm = analyze_mismatch_member(&stem, &req, *shared, seams)
                    .map_err(|err| format!("{stage_tag}: {err}"))?;
                if let Some(existing) = pool_mismatch_members.get(&stem) {
                    if existing != &mm {
                        return Err(format!(
                            "{stage_tag}: inconsistent MismatchMember for {stem}"
                        ));
                    }
                } else {
                    pool_mismatch_members.insert(stem, mm);
                }
            }
        }

        // Emit MismatchMember records for every mismatch member digest active
        // or introduced in this stage.
        let expected_members =
            expected_stage_mismatch_members(previous_plan.as_ref(), &plan, stage)
                .map_err(|err| format!("{stage_tag}: {err}"))?;
        let mut stage_mismatch_members = Vec::with_capacity(expected_members.len());
        for digest in &expected_members {
            let mm = pool_mismatch_members.get(digest).ok_or_else(|| {
                format!(
                    "{stage_tag}: active/introduced mismatch member {digest} was never authenticated"
                )
            })?;
            stage_mismatch_members.push(mm.clone());
        }

        let identity = plan.identity.clone();
        let mut stripped_plan = plan.clone();
        stripped_plan.identity.clear();
        let plan_sha256 = sha256_hex(&stripped_plan.encode_to_vec());
        let unbound_plan_sha256 = plan_without_bound_identity_sha256(&stripped_plan)
            .map_err(|err| format!("{label} stage_{stage}: {err}"))?;

        stages.push(Stage {
            stage: Some(stage),
            identity,
            plan_sha256,
            unbound_plan_sha256,
            requests: stage_requests,
            mismatch_requests: stage_mismatch_requests,
            plan: MessageField::some(stripped_plan),
            mismatch_members: stage_mismatch_members,
            ..Default::default()
        });
        previous_plan = Some(plan);
    }

    Ok(Pool {
        label: label.to_string(),
        kind: EnumValue::from(kind),
        stages,
        ..Default::default()
    })
}

/// Escapes a string as a protobuf textproto double-quoted string literal.
fn escape_textproto_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_ascii_control() => {
                let _ = write!(out, "\\{:03o}", c as u8);
            }
            c => out.push(c),
        }
    }
    out
}

/// Formats `listing` as deterministic, sorted protobuf textproto
/// (`ledare.spec.gate.PoolListing`). Each stage's `identity`, `plan_sha256`
/// and, where it has one, `unbound_plan_sha256` appear on their own lines,
/// followed by sorted `requests` and `mismatch_requests`.
pub fn format_listing(listing: &PoolListing) -> String {
    let mut out = String::from(
        "# proto-file: ledare/spec/gate/gate.proto\n\
         # proto-message: ledare.spec.gate.PoolListing\n",
    );
    let mut pools: Vec<&Pool> = listing.pools.iter().collect();
    pools.sort_by(|a, b| a.label.cmp(&b.label));

    for pool in pools {
        let _ = writeln!(out, "\npools {{");
        let _ = writeln!(out, "  label: \"{}\"", escape_textproto_str(&pool.label));
        let kind_name = match pool.kind {
            EnumValue::Known(k) => k.proto_name(),
            EnumValue::Unknown(_) => "POOL_KIND_UNSPECIFIED",
        };
        let _ = writeln!(out, "  kind: {kind_name}");
        let mut stages: Vec<&Stage> = pool.stages.iter().collect();
        stages.sort_by_key(|s| s.stage.unwrap_or(0));
        for stage in stages {
            let _ = writeln!(out, "  stages {{");
            let _ = writeln!(out, "    stage: {}", stage.stage.unwrap_or(0));
            let _ = writeln!(
                out,
                "    identity: \"{}\"",
                escape_textproto_str(&stage.identity)
            );
            let _ = writeln!(
                out,
                "    plan_sha256: \"{}\"",
                escape_textproto_str(&stage.plan_sha256)
            );
            if !stage.unbound_plan_sha256.is_empty() {
                let _ = writeln!(
                    out,
                    "    unbound_plan_sha256: \"{}\"",
                    escape_textproto_str(&stage.unbound_plan_sha256)
                );
            }
            let mut requests: Vec<&RequestDigest> = stage.requests.iter().collect();
            requests.sort_by(|a, b| a.name.cmp(&b.name));
            for req in requests {
                let _ = writeln!(
                    out,
                    "    requests {{ name: \"{}\" sha256: \"{}\" }}",
                    escape_textproto_str(&req.name),
                    escape_textproto_str(&req.sha256)
                );
            }
            let mut mismatch_requests: Vec<&RequestDigest> =
                stage.mismatch_requests.iter().collect();
            mismatch_requests.sort_by(|a, b| a.name.cmp(&b.name));
            for req in mismatch_requests {
                let _ = writeln!(
                    out,
                    "    mismatch_requests {{ name: \"{}\" sha256: \"{}\" }}",
                    escape_textproto_str(&req.name),
                    escape_textproto_str(&req.sha256)
                );
            }
            let _ = writeln!(out, "  }}");
        }
        let _ = writeln!(out, "}}");
    }
    out
}

/// Parses a `PoolListing` textproto written by `format_listing` (or any
/// equivalent standard textproto spelling of `ledare.spec.gate.PoolListing`).
pub fn parse_listing(text: &str) -> Result<PoolListing, String> {
    let mut parser = TextprotoParser::new(text);
    parser.parse_listing()
}

struct TextprotoParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    line: usize,
}

impl<'a> TextprotoParser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
            line: 1,
        }
    }

    fn err(&self, msg: impl fmt::Display) -> String {
        format!("line {}: {msg}", self.line)
    }

    fn skip_ws_and_comments(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' => self.pos += 1,
                b'\n' => {
                    self.pos += 1;
                    self.line += 1;
                }
                b'#' => {
                    while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                        self.pos += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws_and_comments();
        self.bytes.get(self.pos).copied()
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), String> {
        self.skip_ws_and_comments();
        match self.bytes.get(self.pos).copied() {
            Some(b) if b == expected => {
                self.pos += 1;
                if b == b'\n' {
                    self.line += 1;
                }
                Ok(())
            }
            Some(b) => Err(self.err(format!(
                "expected '{}', found '{}'",
                expected as char, b as char
            ))),
            None => Err(self.err(format!(
                "expected '{}', found end of file",
                expected as char
            ))),
        }
    }

    fn consume_optional_colon(&mut self) {
        if self.peek() == Some(b':') {
            self.pos += 1;
        }
    }

    fn consume_optional_separator(&mut self) {
        if matches!(self.peek(), Some(b',' | b';')) {
            self.pos += 1;
        }
    }

    fn parse_ident(&mut self) -> Result<String, String> {
        self.skip_ws_and_comments();
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_alphanumeric() || b == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(self.err("expected field name"));
        }
        Ok(std::str::from_utf8(&self.bytes[start..self.pos])
            .expect("ASCII identifier")
            .to_string())
    }

    fn parse_u32(&mut self) -> Result<u32, String> {
        self.skip_ws_and_comments();
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.err("expected unsigned integer"));
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).expect("ASCII digits");
        s.parse::<u32>()
            .map_err(|err| self.err(format!("invalid u32 {s:?}: {err}")))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.skip_ws_and_comments();
        if !matches!(self.bytes.get(self.pos), Some(b'"' | b'\'')) {
            return Err(self.err("expected string literal"));
        }
        let mut out_bytes = Vec::new();
        // Textproto allows adjacent concatenated string literals.
        while matches!(self.peek(), Some(b'"' | b'\'')) {
            let quote = self.bytes[self.pos];
            self.pos += 1;
            loop {
                if self.pos >= self.bytes.len() {
                    return Err(self.err("unterminated string literal"));
                }
                let b = self.bytes[self.pos];
                self.pos += 1;
                if b == quote {
                    break;
                }
                if b == b'\n' {
                    return Err(self.err("unterminated string literal before newline"));
                }
                if b != b'\\' {
                    out_bytes.push(b);
                    continue;
                }
                if self.pos >= self.bytes.len() {
                    return Err(self.err("unterminated escape sequence"));
                }
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'\\' => out_bytes.push(b'\\'),
                    b'"' => out_bytes.push(b'"'),
                    b'\'' => out_bytes.push(b'\''),
                    b'n' => out_bytes.push(b'\n'),
                    b'r' => out_bytes.push(b'\r'),
                    b't' => out_bytes.push(b'\t'),
                    b'0'..=b'7' => {
                        let mut val = u32::from(esc - b'0');
                        for _ in 0..2 {
                            if let Some(&d) = self.bytes.get(self.pos)
                                && (b'0'..=b'7').contains(&d)
                            {
                                val = val * 8 + u32::from(d - b'0');
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                        if val > 255 {
                            return Err(self.err("octal escape out of byte range"));
                        }
                        out_bytes.push(val as u8);
                    }
                    b'x' => {
                        let mut val = 0u32;
                        let mut digits = 0;
                        while digits < 2 {
                            if let Some(&d) = self.bytes.get(self.pos)
                                && let Some(v) = (d as char).to_digit(16)
                            {
                                val = val * 16 + v;
                                self.pos += 1;
                                digits += 1;
                            } else {
                                break;
                            }
                        }
                        if digits == 0 {
                            return Err(self.err("invalid \\x escape"));
                        }
                        out_bytes.push(val as u8);
                    }
                    other => {
                        return Err(self.err(format!("unsupported escape '\\{}'", other as char)));
                    }
                }
            }
        }
        String::from_utf8(out_bytes)
            .map_err(|err| self.err(format!("string literal is not valid UTF-8: {err}")))
    }

    fn parse_listing(&mut self) -> Result<PoolListing, String> {
        let mut pools = Vec::new();
        let mut seen_labels = BTreeSet::new();
        while self.peek().is_some() {
            let field = self.parse_ident()?;
            if field != "pools" {
                return Err(self.err(format!("unexpected top-level field {field:?}")));
            }
            self.consume_optional_colon();
            let pool = self.parse_pool()?;
            self.consume_optional_separator();
            if !seen_labels.insert(pool.label.clone()) {
                return Err(self.err(format!("duplicate pool {:?}", pool.label)));
            }
            pools.push(pool);
        }
        Ok(PoolListing {
            pools,
            ..Default::default()
        })
    }

    fn parse_pool(&mut self) -> Result<Pool, String> {
        self.expect_byte(b'{')?;
        let mut label: Option<String> = None;
        let mut kind: Option<PoolKind> = None;
        let mut stages = Vec::new();
        let mut seen_stages = BTreeSet::new();
        while self.peek() != Some(b'}') {
            let field = self.parse_ident()?;
            match field.as_str() {
                "label" => {
                    self.expect_byte(b':')?;
                    let value = self.parse_string()?;
                    if label.replace(value).is_some() {
                        return Err(self.err("duplicate 'label' field"));
                    }
                }
                "kind" => {
                    self.expect_byte(b':')?;
                    let raw_kind = self.parse_ident()?;
                    let Some(parsed_kind) = PoolKind::from_proto_name(&raw_kind) else {
                        return Err(self.err(format!("unknown PoolKind {raw_kind:?}")));
                    };
                    if parsed_kind == PoolKind::POOL_KIND_UNSPECIFIED {
                        return Err(self.err("Pool 'kind' must not be POOL_KIND_UNSPECIFIED"));
                    }
                    if kind.replace(parsed_kind).is_some() {
                        return Err(self.err("duplicate 'kind' field"));
                    }
                }
                "stages" => {
                    self.consume_optional_colon();
                    let stage = self.parse_stage()?;
                    let num = stage.stage.expect("validated by parse_stage");
                    if !seen_stages.insert(num) {
                        return Err(self.err(format!("duplicate stage {num}")));
                    }
                    stages.push(stage);
                }
                other => return Err(self.err(format!("unexpected Pool field {other:?}"))),
            }
            self.consume_optional_separator();
        }
        self.expect_byte(b'}')?;
        let label = label
            .filter(|l| !l.is_empty())
            .ok_or_else(|| self.err("Pool is missing 'label'"))?;
        let kind = kind.ok_or_else(|| self.err("Pool is missing 'kind'"))?;
        Ok(Pool {
            label,
            kind: EnumValue::from(kind),
            stages,
            ..Default::default()
        })
    }

    fn parse_stage(&mut self) -> Result<Stage, String> {
        self.expect_byte(b'{')?;
        let mut stage_num: Option<u32> = None;
        let mut identity: Option<String> = None;
        let mut plan_sha256: Option<String> = None;
        let mut unbound_plan_sha256: Option<String> = None;
        let mut requests = Vec::new();
        let mut mismatch_requests = Vec::new();
        let mut seen_requests = BTreeSet::new();
        let mut seen_mismatch = BTreeSet::new();

        while self.peek() != Some(b'}') {
            let field = self.parse_ident()?;
            match field.as_str() {
                "stage" => {
                    self.expect_byte(b':')?;
                    let value = self.parse_u32()?;
                    if stage_num.replace(value).is_some() {
                        return Err(self.err("duplicate 'stage' field"));
                    }
                }
                "identity" => {
                    self.expect_byte(b':')?;
                    let value = self.parse_string()?;
                    if identity.replace(value).is_some() {
                        return Err(self.err("duplicate 'identity' field"));
                    }
                }
                "plan_sha256" => {
                    self.expect_byte(b':')?;
                    let value = self.parse_string()?;
                    if plan_sha256.replace(value).is_some() {
                        return Err(self.err("duplicate 'plan_sha256' field"));
                    }
                }
                "unbound_plan_sha256" => {
                    self.expect_byte(b':')?;
                    let value = self.parse_string()?;
                    if unbound_plan_sha256.replace(value).is_some() {
                        return Err(self.err("duplicate 'unbound_plan_sha256' field"));
                    }
                }
                "requests" => {
                    self.consume_optional_colon();
                    let req = self.parse_request_digest()?;
                    if !seen_requests.insert(req.name.clone()) {
                        return Err(self.err(format!("duplicate request {:?}", req.name)));
                    }
                    requests.push(req);
                }
                "mismatch_requests" => {
                    self.consume_optional_colon();
                    let req = self.parse_request_digest()?;
                    if !seen_mismatch.insert(req.name.clone()) {
                        return Err(self.err(format!("duplicate mismatch_request {:?}", req.name)));
                    }
                    mismatch_requests.push(req);
                }
                other => return Err(self.err(format!("unexpected Stage field {other:?}"))),
            }
            self.consume_optional_separator();
        }
        self.expect_byte(b'}')?;
        let stage = stage_num.ok_or_else(|| self.err("Stage is missing 'stage'"))?;
        let plan_sha256 = plan_sha256
            .filter(|p| !p.is_empty())
            .ok_or_else(|| self.err("Stage is missing 'plan_sha256'"))?;
        Ok(Stage {
            stage: Some(stage),
            identity: identity.unwrap_or_default(),
            plan_sha256,
            unbound_plan_sha256: unbound_plan_sha256.unwrap_or_default(),
            requests,
            mismatch_requests,
            ..Default::default()
        })
    }

    fn parse_request_digest(&mut self) -> Result<RequestDigest, String> {
        self.expect_byte(b'{')?;
        let mut name: Option<String> = None;
        let mut sha256: Option<String> = None;
        while self.peek() != Some(b'}') {
            let field = self.parse_ident()?;
            match field.as_str() {
                "name" => {
                    self.expect_byte(b':')?;
                    let value = self.parse_string()?;
                    if name.replace(value).is_some() {
                        return Err(self.err("duplicate 'name' field"));
                    }
                }
                "sha256" => {
                    self.expect_byte(b':')?;
                    let value = self.parse_string()?;
                    if sha256.replace(value).is_some() {
                        return Err(self.err("duplicate 'sha256' field"));
                    }
                }
                other => return Err(self.err(format!("unexpected RequestDigest field {other:?}"))),
            }
            self.consume_optional_separator();
        }
        self.expect_byte(b'}')?;
        let name = name
            .filter(|n| !n.is_empty())
            .ok_or_else(|| self.err("RequestDigest is missing 'name'"))?;
        let sha256 = sha256
            .filter(|h| !h.is_empty())
            .ok_or_else(|| self.err("RequestDigest is missing 'sha256'"))?;
        Ok(RequestDigest {
            name,
            sha256,
            ..Default::default()
        })
    }
}

/// How a request file changed between two listings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestChange {
    Removed { before: String },
    Added { after: String },
    Changed { before: String, after: String },
}

/// One differing request file in `requests_<stage>` or
/// `mismatch_requests_<stage>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestDiff {
    pub pool: String,
    pub stage: u32,
    pub mismatch: bool,
    pub name: String,
    pub change: RequestChange,
}

/// One stage whose decoded plan differed apart from `Preparation.identity`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDiff {
    pub pool: String,
    pub stage: u32,
    pub before: String,
    pub after: String,
}

/// One stage whose decoded plan differed apart from `Preparation.identity`
/// only where it binds its pool's identity (`plan_without_bound_identity`):
/// allowed where the pool's identity changed and `--allow-identity-changes`
/// allows the change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundPlanDiff {
    pub pool: String,
    pub stage: u32,
    pub before: String,
    pub after: String,
    pub allowed: bool,
}

/// A pool whose Bazel rule kind changed between two listings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolKindDiff {
    pub pool: String,
    pub before: PoolKind,
    pub after: PoolKind,
}

/// A pool-wide `Preparation.identity` change between two validated listings.
/// Every stage of a pool carries one identity on each side (`validate_listing`
/// refuses any listing where stages within a pool disagree).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityChange {
    pub pool: String,
    pub kind: PoolKind,
    pub before: String,
    pub after: String,
    pub allowed: bool,
}

/// Summary of allowed Decided 4 dealt-Monte Carlo mismatch changes for one pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DealtMismatchSummary {
    pub pool: String,
    pub kind: PoolKind,
    /// Number of paired active-stage simulation slots whose raw digest changed.
    pub changed_pairs: usize,
    /// Number of distinct mismatch member digests that changed.
    pub changed_members: usize,
    /// Number of after-side mismatch request files (solo or combined) that changed.
    pub changed_request_files: usize,
}

/// One unexpected `LedareSimulate` entry reported by `ExecutionLogVerification`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedSimulateAction {
    pub request_path: String,
    pub target_label: String,
    pub cache_hit: bool,
}

/// Result of verifying the after-side listing's bound `ExecutionLog` against
/// the derived set of changed after-side `--request` paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionLogVerification {
    pub invocation_id: String,
    pub expected_paths: usize,
    pub matched_cache_hits: usize,
    pub matched_executed: usize,
    pub unexpected_actions: Vec<LoggedSimulateAction>,
    pub missing_paths: Vec<String>,
    pub duplicate_paths: Vec<String>,
    pub target_mismatches: Vec<String>,
}

impl ExecutionLogVerification {
    pub fn passed(&self) -> bool {
        self.unexpected_actions.is_empty()
            && self.missing_paths.is_empty()
            && self.duplicate_paths.is_empty()
            && self.target_mismatches.is_empty()
    }
}

/// Returns whether `listing` is a pairing listing (identified solely by
/// `Stage.plan` being present on every stage of every pool, never by
/// `mismatch_members` being non-empty).
pub fn is_pairing_listing(listing: &PoolListing) -> bool {
    !listing.pools.is_empty()
        && listing
            .pools
            .iter()
            .all(|p| !p.stages.is_empty() && p.stages.iter().all(|s| s.plan.as_option().is_some()))
}

/// Validates an embedded `Stage.plan` against its stage's recorded digests and
/// symmetry calibration invariants:
/// - `plan.identity` must be cleared;
/// - `stage.plan_sha256` must equal the SHA-256 of `plan`'s canonical encoding;
/// - every embedded `ledare.CalibrationState` must decode and pass the symmetry
///   reader's batch checks (`plan_without_bound_identity_sha256`);
/// - when `stage.unbound_plan_sha256` is non-empty, it must equal the
///   recomputed unbound SHA-256.
fn validate_embedded_stage_plan(
    stage_tag: &str,
    stage: &Stage,
    plan: &Preparation,
) -> Result<(), String> {
    if !plan.identity.is_empty() {
        return Err(format!(
            "{stage_tag}: embedded Stage.plan must have Preparation.identity cleared"
        ));
    }
    let actual_plan_sha = sha256_hex(&plan.encode_to_vec());
    if actual_plan_sha != stage.plan_sha256 {
        return Err(format!(
            "{stage_tag}: embedded Stage.plan SHA-256 {actual_plan_sha} differs from plan_sha256 {}",
            stage.plan_sha256
        ));
    }
    let actual_unbound =
        plan_without_bound_identity_sha256(plan).map_err(|err| format!("{stage_tag}: {err}"))?;
    if !stage.unbound_plan_sha256.is_empty() && actual_unbound != stage.unbound_plan_sha256 {
        return Err(format!(
            "{stage_tag}: embedded Stage.plan's unbound SHA-256 {actual_unbound} differs from unbound_plan_sha256 {}",
            stage.unbound_plan_sha256
        ));
    }
    Ok(())
}

/// Validates a `PoolListing` before comparison:
/// - must contain at least one pool;
/// - every pool must have a unique, non-empty label, a known `PoolKind`, and at
///   least one stage;
/// - every stage of a pool must carry the same `Preparation.identity` (a pool's
///   identity changes alike in every plan of the pool);
/// - `Stage.plan` must either be present on every stage (a pairing listing) or
///   absent on every stage (a strict listing), never partially populated;
/// - whenever `Stage.plan` is present, its `identity` must be cleared, its
///   symmetry calibration states and batches must validate, and both recorded
///   `plan_sha256` and (when non-empty) `unbound_plan_sha256` must match the
///   digests recomputed from the embedded plan;
/// - if `execution_log` is present, its `invocation_id` must match the
///   listing's non-empty `invocation_id` and its `queried_pools` must match
///   the listing's pool inventory.
pub fn validate_listing(listing: &PoolListing) -> Result<(), String> {
    if listing.pools.is_empty() {
        return Err("listing contains no pools".to_string());
    }
    let mut seen_labels = BTreeSet::new();
    let mut any_plan = false;
    let mut any_missing_plan = false;
    for pool in &listing.pools {
        if pool.label.is_empty() {
            return Err("pool has an empty label".to_string());
        }
        if !seen_labels.insert(pool.label.as_str()) {
            return Err(format!("duplicate pool {:?}", pool.label));
        }
        resolve_pool_kind(pool.kind).map_err(|err| format!("{}: {err}", pool.label))?;
        if pool.stages.is_empty() {
            return Err(format!("{}: pool has no stages", pool.label));
        }
        let mut stages: BTreeMap<u32, &Stage> = BTreeMap::new();
        for stage in &pool.stages {
            let num = stage
                .stage
                .ok_or_else(|| format!("{}: stage entry is missing its stage index", pool.label))?;
            if stages.insert(num, stage).is_some() {
                return Err(format!("{}: duplicate stage {num}", pool.label));
            }
            if let Some(plan) = stage.plan.as_option() {
                any_plan = true;
                let stage_tag = format!("{} stage_{num}", pool.label);
                validate_embedded_stage_plan(&stage_tag, stage, plan)?;
            } else {
                any_missing_plan = true;
            }
            if !stage.mismatch_members.is_empty() && stage.plan.as_option().is_none() {
                return Err(format!(
                    "{} stage_{num}: mismatch_members present without Stage.plan",
                    pool.label
                ));
            }
        }
        let (&first_num, &first_stage) = stages.iter().next().expect("checked non-empty");
        for (&stage_num, &stage) in stages.iter().skip(1) {
            if stage.identity != first_stage.identity {
                return Err(format!(
                    "{}: inconsistent identity across stages (stage_{first_num} has {:?}, stage_{stage_num} has {:?})",
                    pool.label, first_stage.identity, stage.identity
                ));
            }
        }
    }
    if any_plan && any_missing_plan {
        return Err(
            "listing mixes stages with and without Stage.plan (pairing listings must include Stage.plan on every stage)"
                .to_string(),
        );
    }
    if let Some(log) = listing.execution_log.as_option() {
        if listing.invocation_id.is_empty() {
            return Err(
                "listing carries execution_log but PoolListing.invocation_id is empty".to_string(),
            );
        }
        if log.invocation_id.is_empty() {
            return Err("execution_log.invocation_id is empty".to_string());
        }
        if log.invocation_id != listing.invocation_id {
            return Err(format!(
                "execution_log.invocation_id ({:?}) does not match PoolListing.invocation_id ({:?})",
                log.invocation_id, listing.invocation_id
            ));
        }
        let mut queried_set = BTreeSet::new();
        for q in &log.queried_pools {
            let norm = normalize_label(q);
            if !queried_set.insert(norm) {
                return Err(format!(
                    "execution_log.queried_pools has duplicate pool {norm:?}"
                ));
            }
        }
        if queried_set != seen_labels {
            return Err(format!(
                "execution_log.queried_pools ({} pool(s)) does not match listing pool inventory ({} pool(s))",
                queried_set.len(),
                seen_labels.len()
            ));
        }
    }
    Ok(())
}

/// Validated per-pool data extracted from a pairing listing's stages.
struct ValidatedPairingPool<'a> {
    stages: Vec<&'a Stage>,
    plans: Vec<&'a Preparation>,
    members: BTreeMap<String, &'a MismatchMember>,
    combined_slice_ends: Vec<usize>,
}

/// Validates a pairing pool's stages (`0..=final_stage`), `Stage.plan`
/// consistency, carried-forward `combined` prefixes, request inventories, and
/// `mismatch_members` inventories on one side independently.
fn validate_pairing_pool<'a>(pool: &'a Pool) -> Result<ValidatedPairingPool<'a>, String> {
    let stage_map: BTreeMap<u32, &'a Stage> = pool
        .stages
        .iter()
        .map(|s| (s.stage.expect("validated"), s))
        .collect();
    let expected_indices: Vec<u32> = (0..stage_map.len() as u32).collect();
    let actual_indices: Vec<u32> = stage_map.keys().copied().collect();
    if actual_indices != expected_indices {
        return Err(format!(
            "{}: pairing pool stages {actual_indices:?} must be contiguous 0..={}",
            pool.label,
            stage_map.len() - 1
        ));
    }

    let mut stages = Vec::with_capacity(stage_map.len());
    let mut plans = Vec::with_capacity(stage_map.len());
    let mut members: BTreeMap<String, &'a MismatchMember> = BTreeMap::new();
    let mut member_layouts: BTreeMap<String, (u32, &[u32])> = BTreeMap::new();
    let mut combined_slice_ends = Vec::with_capacity(stage_map.len());

    let mut prev_plan: Option<&'a Preparation> = None;
    for (stage_num, stage) in stage_map {
        let stage_tag = format!("{} stage_{stage_num}", pool.label);
        let Some(plan) = stage.plan.as_option() else {
            return Err(format!(
                "{stage_tag}: missing Stage.plan (required for --allow-dealt-mismatch)"
            ));
        };
        validate_embedded_stage_plan(&stage_tag, stage, plan)?;

        // Validate carried-forward `combined` prefix and request inventory on
        // this side independently.
        let (expected_normal, expected_mismatch) =
            stage_request_names(prev_plan, plan).map_err(|err| format!("{stage_tag}: {err}"))?;
        let actual_normal: BTreeSet<String> =
            stage.requests.iter().map(|r| r.name.clone()).collect();
        let actual_mismatch: BTreeSet<String> = stage
            .mismatch_requests
            .iter()
            .map(|r| r.name.clone())
            .collect();
        if actual_normal != expected_normal {
            return Err(format!(
                "{stage_tag}: stage.requests does not match Stage.plan inventory"
            ));
        }
        if actual_mismatch != expected_mismatch {
            return Err(format!(
                "{stage_tag}: stage.mismatch_requests does not match Stage.plan inventory"
            ));
        }
        for req in stage.requests.iter().chain(&stage.mismatch_requests) {
            if req.name.strip_suffix(".binpb") != Some(req.sha256.as_str()) {
                return Err(format!(
                    "{stage_tag}: request {:?} sha256 {:?} does not match filename stem",
                    req.name, req.sha256
                ));
            }
        }

        for cs in &plan.combined {
            if !cs.members.windows(2).all(|w| w[0] < w[1]) {
                return Err(format!(
                    "{stage_tag}: combined session {} members are not strictly sorted",
                    cs.digest
                ));
            }
        }

        // Validate invocations and collect mismatch PreparedSession layouts.
        let mut seen_inv_ids = BTreeSet::new();
        for inv in &plan.invocations {
            if !seen_inv_ids.insert(inv.id.as_str()) {
                return Err(format!("{stage_tag}: duplicate invocation id {:?}", inv.id));
            }
            for sess in &inv.sessions {
                if !sess.mismatch_models {
                    continue;
                }
                let layout = (sess.shared, sess.seams.as_slice());
                if let Some(&existing) = member_layouts.get(&sess.digest) {
                    if existing != layout {
                        return Err(format!(
                            "{stage_tag}: mismatch session {} has inconsistent (shared, seams): {existing:?} vs {layout:?}",
                            sess.digest
                        ));
                    }
                } else {
                    member_layouts.insert(sess.digest.clone(), layout);
                }
            }
        }

        // Validate `stage.mismatch_members` against exact expected inventory.
        let expected_members = expected_stage_mismatch_members(prev_plan, plan, stage_num)
            .map_err(|err| format!("{stage_tag}: {err}"))?;
        let mut stage_member_digests = BTreeSet::new();
        for mm in &stage.mismatch_members {
            if mm.digest.is_empty() || mm.normalized_request_sha256.is_empty() {
                return Err(format!(
                    "{stage_tag}: MismatchMember has empty digest or normalized_request_sha256"
                ));
            }
            if !stage_member_digests.insert(mm.digest.clone()) {
                return Err(format!(
                    "{stage_tag}: duplicate MismatchMember for {}",
                    mm.digest
                ));
            }
            if mm.dealt_mc_eligible {
                if mm.dealt_values_stripped == 0 {
                    return Err(format!(
                        "{stage_tag}: MismatchMember {} has dealt_mc_eligible=true with dealt_values_stripped=0",
                        mm.digest
                    ));
                }
            } else {
                if mm.dealt_values_stripped != 0 {
                    return Err(format!(
                        "{stage_tag}: MismatchMember {} has dealt_mc_eligible=false with dealt_values_stripped={}",
                        mm.digest, mm.dealt_values_stripped
                    ));
                }
                if mm.normalized_request_sha256 != mm.digest {
                    return Err(format!(
                        "{stage_tag}: non-eligible MismatchMember {} has normalized_request_sha256 != digest",
                        mm.digest
                    ));
                }
            }
            if let Some(existing) = members.get(&mm.digest) {
                if *existing != mm {
                    return Err(format!(
                        "{stage_tag}: MismatchMember {} differs across stages",
                        mm.digest
                    ));
                }
            } else {
                members.insert(mm.digest.clone(), mm);
            }
        }
        if stage_member_digests != expected_members {
            let missing: Vec<&str> = expected_members
                .difference(&stage_member_digests)
                .map(String::as_str)
                .collect();
            let extra: Vec<&str> = stage_member_digests
                .difference(&expected_members)
                .map(String::as_str)
                .collect();
            return Err(format!(
                "{stage_tag}: mismatch_members does not match Stage.plan inventory (missing: {missing:?}, extra: {extra:?})"
            ));
        }

        // Cross-check MismatchMember normalized offsets against PreparedSession
        // raw offsets.
        for mm in &stage.mismatch_members {
            if let Some(&(raw_shared, raw_seams)) = member_layouts.get(&mm.digest) {
                if mm.dealt_values_stripped == 0 {
                    if mm.normalized_shared != raw_shared || mm.normalized_seams != raw_seams {
                        return Err(format!(
                            "{stage_tag}: non-stripped MismatchMember {} normalized offsets differ from PreparedSession",
                            mm.digest
                        ));
                    }
                } else {
                    if (raw_shared == 0) != (mm.normalized_shared == 0)
                        || raw_seams.len() != mm.normalized_seams.len()
                        || mm.normalized_shared > raw_shared
                    {
                        return Err(format!(
                            "{stage_tag}: MismatchMember {} normalized offsets are inconsistent with PreparedSession",
                            mm.digest
                        ));
                    }
                    let mut prev_removed = raw_shared - mm.normalized_shared;
                    for (&raw_seam, &norm_seam) in raw_seams.iter().zip(&mm.normalized_seams) {
                        if norm_seam > raw_seam {
                            return Err(format!(
                                "{stage_tag}: MismatchMember {} normalized seam exceeds raw seam",
                                mm.digest
                            ));
                        }
                        let removed = raw_seam - norm_seam;
                        if removed < prev_removed {
                            return Err(format!(
                                "{stage_tag}: MismatchMember {} stripped character count decreased across seams",
                                mm.digest
                            ));
                        }
                        prev_removed = removed;
                    }
                }
            }
        }

        combined_slice_ends.push(plan.combined.len());
        stages.push(stage);
        plans.push(plan);
        prev_plan = Some(plan);
    }

    Ok(ValidatedPairingPool {
        stages,
        plans,
        members,
        combined_slice_ends,
    })
}

/// Complete comparison between two validated `PoolListing` snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub pools_compared: usize,
    pub stages_compared: usize,
    pub requests_compared: usize,
    pub pools_removed: Vec<String>,
    pub pools_added: Vec<String>,
    pub kind_diffs: Vec<PoolKindDiff>,
    pub stages_removed: Vec<(String, u32)>,
    pub stages_added: Vec<(String, u32)>,
    pub request_diffs: Vec<RequestDiff>,
    pub plan_diffs: Vec<PlanDiff>,
    pub bound_plan_diffs: Vec<BoundPlanDiff>,
    pub identity_changes: Vec<IdentityChange>,
    pub pairing_diffs: Vec<String>,
    pub dealt_mismatch_changes: Vec<DealtMismatchSummary>,
    pub execution_log: Option<ExecutionLogVerification>,
}

impl Comparison {
    /// Whether the comparison passes the solver gate: no pool, kind, stage,
    /// request, non-identity plan, pairing, or execution-log differences, and
    /// every pool-wide identity change, and every plan difference only where
    /// a plan binds it, is permitted by `--allow-identity-changes`.
    pub fn passed(&self) -> bool {
        self.pools_removed.is_empty()
            && self.pools_added.is_empty()
            && self.kind_diffs.is_empty()
            && self.stages_removed.is_empty()
            && self.stages_added.is_empty()
            && self.request_diffs.is_empty()
            && self.plan_diffs.is_empty()
            && self.bound_plan_diffs.iter().all(|diff| diff.allowed)
            && self.pairing_diffs.is_empty()
            && self.identity_changes.iter().all(|change| change.allowed)
            && self.execution_log.as_ref().is_none_or(|log| log.passed())
    }

    /// Renders a human-readable comparison report, with each pool's identity
    /// change, allowed dealt-mismatch change count, and execution-log summary
    /// on its own line apart from request and plan differences.
    pub fn format_report(&self) -> String {
        let mut out = String::new();
        let clean = self.pools_removed.is_empty()
            && self.pools_added.is_empty()
            && self.kind_diffs.is_empty()
            && self.stages_removed.is_empty()
            && self.stages_added.is_empty()
            && self.request_diffs.is_empty()
            && self.plan_diffs.is_empty()
            && self.bound_plan_diffs.is_empty()
            && self.pairing_diffs.is_empty()
            && self.identity_changes.is_empty()
            && self.dealt_mismatch_changes.is_empty()
            && self.execution_log.as_ref().is_none_or(|log| log.passed());

        if clean {
            let _ = writeln!(
                out,
                "No differences ({} pools, {} stages, {} requests).",
                self.pools_compared, self.stages_compared, self.requests_compared
            );
            if let Some(log) = &self.execution_log {
                let _ = writeln!(
                    out,
                    "Execution log ({}): {} expected request path(s) covered by {} matched LedareSimulate spawn(s) ({} cache_hit, {} executed).",
                    log.invocation_id,
                    log.expected_paths,
                    log.matched_cache_hits + log.matched_executed,
                    log.matched_cache_hits,
                    log.matched_executed
                );
            }
            return out;
        }

        for pool in &self.pools_removed {
            let _ = writeln!(out, "pool removed: {pool}");
        }
        for pool in &self.pools_added {
            let _ = writeln!(out, "pool added: {pool}");
        }
        for diff in &self.kind_diffs {
            let _ = writeln!(
                out,
                "pool kind changed: {}: {} -> {}",
                diff.pool,
                pool_kind_rule_name(diff.before),
                pool_kind_rule_name(diff.after)
            );
        }
        for (pool, stage) in &self.stages_removed {
            let _ = writeln!(out, "stage removed: {pool} stage_{stage}");
        }
        for (pool, stage) in &self.stages_added {
            let _ = writeln!(out, "stage added: {pool} stage_{stage}");
        }
        for diff in &self.request_diffs {
            let dir = if diff.mismatch {
                format!("mismatch_requests_{}", diff.stage)
            } else {
                format!("requests_{}", diff.stage)
            };
            match &diff.change {
                RequestChange::Removed { before } => {
                    let _ = writeln!(
                        out,
                        "request removed: {} {dir}/{} ({before})",
                        diff.pool, diff.name
                    );
                }
                RequestChange::Added { after } => {
                    let _ = writeln!(
                        out,
                        "request added: {} {dir}/{} ({after})",
                        diff.pool, diff.name
                    );
                }
                RequestChange::Changed { before, after } => {
                    let _ = writeln!(
                        out,
                        "request changed: {} {dir}/{}: {before} -> {after}",
                        diff.pool, diff.name
                    );
                }
            }
        }
        for diff in &self.plan_diffs {
            let _ = writeln!(
                out,
                "plan changed: {} stage_{}: {} -> {}",
                diff.pool, diff.stage, diff.before, diff.after
            );
        }
        for diff in &self.bound_plan_diffs {
            let tag = if diff.allowed {
                "plan changed only where it binds its pool's identity (allowed)"
            } else {
                "plan changed only where it binds its pool's identity"
            };
            let _ = writeln!(
                out,
                "{tag}: {} stage_{}: {} -> {}",
                diff.pool, diff.stage, diff.before, diff.after
            );
        }
        for diff in &self.pairing_diffs {
            let _ = writeln!(out, "pairing diff: {diff}");
        }
        for change in &self.identity_changes {
            let tag = if change.allowed {
                "identity changed (allowed)"
            } else {
                "identity changed"
            };
            let _ = writeln!(
                out,
                "{tag}: {} ({}): {} -> {}",
                change.pool,
                pool_kind_rule_name(change.kind),
                change.before,
                change.after
            );
        }
        for mc in &self.dealt_mismatch_changes {
            let _ = writeln!(
                out,
                "dealt mismatch changed (allowed): {} ({}): {} pair(s), {} member(s), {} request file(s)",
                mc.pool,
                pool_kind_rule_name(mc.kind),
                mc.changed_pairs,
                mc.changed_members,
                mc.changed_request_files
            );
        }
        if let Some(log) = &self.execution_log {
            for action in &log.unexpected_actions {
                let _ = writeln!(
                    out,
                    "execution log unexpected LedareSimulate: {} ({}, cache_hit={})",
                    action.request_path, action.target_label, action.cache_hit
                );
            }
            for path in &log.missing_paths {
                let _ = writeln!(out, "execution log missing expected LedareSimulate: {path}");
            }
            for path in &log.duplicate_paths {
                let _ = writeln!(out, "execution log duplicate LedareSimulate: {path}");
            }
            for msg in &log.target_mismatches {
                let _ = writeln!(out, "execution log target mismatch: {msg}");
            }
            let _ = writeln!(
                out,
                "Execution log ({}): {} expected request path(s), {} matched spawn(s) ({} cache_hit, {} executed), {} unexpected, {} missing, {} duplicate, {} target mismatch.",
                log.invocation_id,
                log.expected_paths,
                log.matched_cache_hits + log.matched_executed,
                log.matched_cache_hits,
                log.matched_executed,
                log.unexpected_actions.len(),
                log.missing_paths.len(),
                log.duplicate_paths.len(),
                log.target_mismatches.len()
            );
        }

        let pool_diffs = self.pools_removed.len() + self.pools_added.len();
        let stage_diffs = self.stages_removed.len() + self.stages_added.len();
        let allowed_ids = self.identity_changes.iter().filter(|c| c.allowed).count();
        let disallowed_ids = self.identity_changes.len() - allowed_ids;
        let id_note = if allowed_ids > 0 {
            format!(" ({allowed_ids} allowed, {disallowed_ids} disallowed)")
        } else {
            String::new()
        };
        let pairing_note = if self.pairing_diffs.is_empty()
            && self.dealt_mismatch_changes.is_empty()
        {
            String::new()
        } else {
            let total_pairs: usize = self
                .dealt_mismatch_changes
                .iter()
                .map(|m| m.changed_pairs)
                .sum();
            format!(
                ", {} pairing diff(s), {total_pairs} allowed dealt-MC pair change(s) across {} pool(s)",
                self.pairing_diffs.len(),
                self.dealt_mismatch_changes.len()
            )
        };
        let bound_note = if self.bound_plan_diffs.is_empty() {
            String::new()
        } else {
            let allowed = self.bound_plan_diffs.iter().filter(|d| d.allowed).count();
            format!(
                ", {} identity-bound plan difference(s) ({allowed} allowed, {} disallowed)",
                self.bound_plan_diffs.len(),
                self.bound_plan_diffs.len() - allowed
            )
        };
        let _ = writeln!(
            out,
            "Summary: {pool_diffs} pool, {} kind, {stage_diffs} stage, {} request, {} plan, {} identity difference(s){id_note}{bound_note}{pairing_note}.",
            self.kind_diffs.len(),
            self.request_diffs.len(),
            self.plan_diffs.len(),
            self.identity_changes.len()
        );
        out
    }
}

/// Inserts a pair `(before_digest, after_digest)` into the strict 1:1
/// pool-wide bijection, refusing digest collapse or split.
fn record_bijection(
    b_to_a: &mut BTreeMap<String, String>,
    a_to_b: &mut BTreeMap<String, String>,
    before_digest: &str,
    after_digest: &str,
    pool: &str,
    context: &str,
) -> Result<(), String> {
    if let Some(prev_a) = b_to_a.get(before_digest)
        && prev_a != after_digest
    {
        return Err(format!(
            "{pool} {context}: non-bijective digest split ({before_digest} maps to both {prev_a} and {after_digest})"
        ));
    }
    if let Some(prev_b) = a_to_b.get(after_digest)
        && prev_b != before_digest
    {
        return Err(format!(
            "{pool} {context}: non-bijective digest collapse (both {prev_b} and {before_digest} map to {after_digest})"
        ));
    }
    b_to_a.insert(before_digest.to_string(), after_digest.to_string());
    a_to_b.insert(after_digest.to_string(), before_digest.to_string());
    Ok(())
}

/// Checks that a raw stage-of-entry `combined` slice is in the exact order
/// that `preparation_merge::merge` writes
/// (`ledare/toolbox/ngspice/merge/lib.rs`):
/// each `CombinedSession` has at least two strictly ascending `members`,
/// `mismatch_models == false` entries precede `mismatch_models == true`
/// entries, member digests are disjoint within each `(stage, mismatch_models)`
/// bucket, and entries are strictly ascending by `(mismatch_models, members)`.
fn check_combined_slice_merge_order(
    slice: &[CombinedSession],
    context: &str,
) -> Result<(), String> {
    let mut seen_members: [BTreeSet<&str>; 2] = [BTreeSet::new(), BTreeSet::new()];
    let mut prev_key: Option<(bool, &[String])> = None;
    for (idx, cs) in slice.iter().enumerate() {
        if cs.members.len() < 2 {
            return Err(format!(
                "{context}: combined[{idx}] has {} member(s), expected at least 2",
                cs.members.len()
            ));
        }
        if !cs.members.windows(2).all(|w| w[0] < w[1]) {
            return Err(format!(
                "{context}: combined[{idx}] ({}) members are not strictly sorted",
                cs.digest
            ));
        }
        let bucket = usize::from(cs.mismatch_models);
        for m in &cs.members {
            if !seen_members[bucket].insert(m.as_str()) {
                return Err(format!(
                    "{context}: combined[{idx}] repeats member {m} within slice"
                ));
            }
        }
        let key = (cs.mismatch_models, cs.members.as_slice());
        if let Some(prev) = prev_key
            && key <= prev
        {
            return Err(format!(
                "{context}: combined[{idx}] ({}) violates preparation_merge order \
                 ((mismatch_models={}, first_member={}) must follow (mismatch_models={}, first_member={}))",
                cs.digest, cs.mismatch_models, cs.members[0], prev.0, prev.1[0],
            ));
        }
        prev_key = Some(key);
    }
    Ok(())
}

/// Normalizes a `Preparation` for deterministic-bytes comparison across a
/// Decided 4 pairing pool, applying ONLY permitted dealt-MC normalizations.
///
/// Assumes each raw `combined` slice `0..=stage_idx` has already been verified
/// against `preparation_merge`'s order (`check_combined_slice_merge_order`).
#[allow(clippy::too_many_arguments)]
fn normalize_plan_for_pairing(
    plan: &Preparation,
    stage_idx: usize,
    slice_ends: &[usize],
    is_before: bool,
    b_to_a: &BTreeMap<String, String>,
    eligible_digests: &BTreeSet<String>,
    members: &BTreeMap<String, &MismatchMember>,
) -> Preparation {
    let mut norm = plan.clone();
    norm.identity.clear();

    for inv in &mut norm.invocations {
        for sess in &mut inv.sessions {
            if sess.mismatch_models && sess.seed > 0 && eligible_digests.contains(&sess.digest) {
                let orig_digest = sess.digest.clone();
                if let Some(mm) = members.get(&orig_digest) {
                    sess.shared = mm.normalized_shared;
                    sess.seams = mm.normalized_seams.clone();
                }
                if is_before && let Some(mapped) = b_to_a.get(&orig_digest) {
                    sess.digest = mapped.clone();
                }
            }
        }
        if is_before {
            for stressed in &mut inv.stressed {
                if stressed.mismatch_models
                    && eligible_digests.contains(&stressed.digest)
                    && let Some(mapped) = b_to_a.get(&stressed.digest)
                {
                    stressed.digest = mapped.clone();
                }
            }
        }
    }

    if is_before {
        for digest in &mut norm.seen_mismatch_requests {
            if eligible_digests.contains(digest.as_str())
                && let Some(mapped) = b_to_a.get(digest.as_str())
            {
                *digest = mapped.clone();
            }
        }
        norm.seen_mismatch_requests.sort();
    }

    // Normalize both the carried-forward `combined` prefix slices `0..stage_idx`
    // and the newly added slice `stage_idx`. Non-eligible CombinedSession
    // entries keep every field (digest, members, mismatch_models,
    // shared_outputs) bit-exact; eligible dealt-MC entries map before's members
    // through the bijection, sort members, clear digest, and keep
    // mismatch_models and shared_outputs exact. Sort the whole slice by
    // `(mismatch_models, members, encoded_bytes)` so non-eligible entries match
    // by their own bytes even when a neighboring eligible entry's changed
    // digest shifted their merge-order slot.
    for k in 0..=stage_idx {
        let start = if k == 0 { 0 } else { slice_ends[k - 1] };
        let end = slice_ends[k];
        let slice = &mut norm.combined[start..end];

        for cs in slice.iter_mut() {
            let is_eligible_cs = cs.mismatch_models
                && !cs.members.is_empty()
                && cs.members.iter().all(|m| eligible_digests.contains(m));
            if !is_eligible_cs {
                continue;
            }
            cs.digest.clear();
            if is_before {
                for m in &mut cs.members {
                    if let Some(mapped) = b_to_a.get(m.as_str()) {
                        *m = mapped.clone();
                    }
                }
            }
            cs.members.sort();
        }

        slice.sort_by(|a, b| {
            a.mismatch_models
                .cmp(&b.mismatch_models)
                .then_with(|| a.members.cmp(&b.members))
                .then_with(|| a.encode_to_vec().cmp(&b.encode_to_vec()))
        });
    }

    norm
}

/// Runs Decided 4 pairing comparison for a single pool in scope, recording any
/// diffs into `cmp` and adding expected after-side changed `--request` paths,
/// the solver target's, which name no pool and no stage, with the pools that
/// changed each, into `expected_changed_paths`.
fn compare_pairing_pool(
    label: &str,
    kind: PoolKind,
    b_pool: &Pool,
    a_pool: &Pool,
    cmp: &mut Comparison,
    expected_changed_paths: &mut BTreeMap<String, BTreeSet<String>>,
) -> Result<(), String> {
    let b_val = validate_pairing_pool(b_pool).map_err(|err| format!("before listing: {err}"))?;
    let a_val = validate_pairing_pool(a_pool).map_err(|err| format!("after listing: {err}"))?;

    let num_stages = b_val.stages.len();
    for s in 0..num_stages {
        cmp.stages_compared += 1;
        cmp.requests_compared +=
            a_val.stages[s].requests.len() + a_val.stages[s].mismatch_requests.len();
        // Zero exception on non-mismatch requests_<n>.
        compare_request_list(
            label,
            s as u32,
            false,
            &b_val.stages[s].requests,
            &a_val.stages[s].requests,
            &mut cmp.request_diffs,
        );
    }

    // Require aligned `combined` slice lengths across all stages 0..=final_stage.
    let mut slice_mismatch = false;
    for s in 0..num_stages {
        if b_val.combined_slice_ends[s] != a_val.combined_slice_ends[s] {
            cmp.pairing_diffs.push(format!(
                "{label} stage_{s}: combined session count changed ({} -> {})",
                b_val.combined_slice_ends[s], a_val.combined_slice_ends[s]
            ));
            slice_mismatch = true;
        }
    }
    if slice_mismatch {
        return Ok(());
    }

    let mut b_to_a: BTreeMap<String, String> = BTreeMap::new();
    let mut a_to_b: BTreeMap<String, String> = BTreeMap::new();
    let mut eligible_b_digests: BTreeSet<String> = BTreeSet::new();
    let mut eligible_a_digests: BTreeSet<String> = BTreeSet::new();
    let mut fixed_digests: BTreeSet<String> = BTreeSet::new();
    let mut changed_pairs = 0usize;

    let initial_pairing_diffs = cmp.pairing_diffs.len();

    // Pass 1: pair every active-stage simulation by `(invocation_id, stage, position)`.
    for s in 0..num_stages {
        let b_plan = b_val.plans[s];
        let a_plan = a_val.plans[s];
        let active_stages = (s as u32) + 1;

        let b_invs: BTreeMap<&str, &PreparedInvocation> = b_plan
            .invocations
            .iter()
            .map(|inv| (inv.id.as_str(), inv))
            .collect();
        let a_invs: BTreeMap<&str, &PreparedInvocation> = a_plan
            .invocations
            .iter()
            .map(|inv| (inv.id.as_str(), inv))
            .collect();

        for &id in b_invs.keys() {
            if !a_invs.contains_key(id) {
                cmp.pairing_diffs
                    .push(format!("{label} stage_{s}: invocation {id:?} removed"));
            }
        }
        for &id in a_invs.keys() {
            if !b_invs.contains_key(id) {
                cmp.pairing_diffs
                    .push(format!("{label} stage_{s}: invocation {id:?} added"));
            }
        }

        for (&inv_id, &b_inv) in &b_invs {
            let Some(&a_inv) = a_invs.get(inv_id) else {
                continue;
            };
            let b_active = b_inv.stages == active_stages;
            let a_active = a_inv.stages == active_stages;
            if !b_active && !a_active {
                continue;
            }
            if b_active != a_active {
                cmp.pairing_diffs.push(format!(
                    "{label} stage_{s}: invocation {inv_id:?} active-stage mismatch (before stages={}, after stages={})",
                    b_inv.stages, a_inv.stages
                ));
                continue;
            }
            if b_inv.sessions.len() != a_inv.sessions.len() {
                cmp.pairing_diffs.push(format!(
                    "{label} stage_{s}: invocation {inv_id:?} session count changed ({} -> {})",
                    b_inv.sessions.len(),
                    a_inv.sessions.len()
                ));
                continue;
            }

            for (pos, (b_sess, a_sess)) in b_inv.sessions.iter().zip(&a_inv.sessions).enumerate() {
                let ctx = format!("stage_{s} {inv_id}[{pos}]");
                let candidate_dealt = b_sess.mismatch_models
                    && a_sess.mismatch_models
                    && b_sess.seed > 0
                    && a_sess.seed > 0;

                if !candidate_dealt {
                    if b_sess.mismatch_models != a_sess.mismatch_models
                        || b_sess.seed != a_sess.seed
                        || b_sess.digest != a_sess.digest
                        || b_sess.shared != a_sess.shared
                        || b_sess.seams != a_sess.seams
                    {
                        cmp.pairing_diffs.push(format!(
                            "{label} {ctx}: non-eligible simulation changed \
                             (mismatch_models {}->{}, seed {}->{}, digest {}->{}, shared {}->{})",
                            b_sess.mismatch_models,
                            a_sess.mismatch_models,
                            b_sess.seed,
                            a_sess.seed,
                            b_sess.digest,
                            a_sess.digest,
                            b_sess.shared,
                            a_sess.shared
                        ));
                    } else if b_sess.mismatch_models {
                        fixed_digests.insert(b_sess.digest.clone());
                        if let Err(err) = record_bijection(
                            &mut b_to_a,
                            &mut a_to_b,
                            &b_sess.digest,
                            &a_sess.digest,
                            label,
                            &ctx,
                        ) {
                            cmp.pairing_diffs.push(err);
                        }
                    }
                    continue;
                }

                let Some(&b_mem) = b_val.members.get(&b_sess.digest) else {
                    cmp.pairing_diffs.push(format!(
                        "{label} {ctx}: before mismatch member {} missing",
                        b_sess.digest
                    ));
                    continue;
                };
                let Some(&a_mem) = a_val.members.get(&a_sess.digest) else {
                    cmp.pairing_diffs.push(format!(
                        "{label} {ctx}: after mismatch member {} missing",
                        a_sess.digest
                    ));
                    continue;
                };

                if b_mem.dealt_values_stripped == 0 || a_mem.dealt_values_stripped == 0 {
                    if b_sess.digest != a_sess.digest
                        || b_mem.dealt_values_stripped != a_mem.dealt_values_stripped
                        || b_sess.shared != a_sess.shared
                        || b_sess.seams != a_sess.seams
                    {
                        cmp.pairing_diffs.push(format!(
                            "{label} {ctx}: mismatch session without dealt values changed \
                             (before eligible={}, stripped={}, digest={}; after eligible={}, stripped={}, digest={})",
                            b_mem.dealt_mc_eligible,
                            b_mem.dealt_values_stripped,
                            b_sess.digest,
                            a_mem.dealt_mc_eligible,
                            a_mem.dealt_values_stripped,
                            a_sess.digest
                        ));
                    } else {
                        fixed_digests.insert(b_sess.digest.clone());
                        if let Err(err) = record_bijection(
                            &mut b_to_a,
                            &mut a_to_b,
                            &b_sess.digest,
                            &a_sess.digest,
                            label,
                            &ctx,
                        ) {
                            cmp.pairing_diffs.push(err);
                        }
                    }
                    continue;
                }

                // Both sides have dealt_values_stripped > 0: require positive
                // dealt_mc_eligible, equal stripped count, identical normalized
                // request SHA-256, and identical normalized shared/seams.
                if !b_mem.dealt_mc_eligible || !a_mem.dealt_mc_eligible {
                    cmp.pairing_diffs.push(format!(
                        "{label} {ctx}: missing positive dealt-MC eligibility (before={}, after={})",
                        b_mem.dealt_mc_eligible, a_mem.dealt_mc_eligible
                    ));
                    continue;
                }
                if b_mem.dealt_values_stripped != a_mem.dealt_values_stripped {
                    cmp.pairing_diffs.push(format!(
                        "{label} {ctx}: dealt_values_stripped changed ({} -> {})",
                        b_mem.dealt_values_stripped, a_mem.dealt_values_stripped
                    ));
                    continue;
                }
                if b_mem.normalized_request_sha256 != a_mem.normalized_request_sha256 {
                    cmp.pairing_diffs.push(format!(
                        "{label} {ctx}: normalized request differs ({} -> {})",
                        b_mem.normalized_request_sha256, a_mem.normalized_request_sha256
                    ));
                    continue;
                }
                if b_mem.normalized_shared != a_mem.normalized_shared
                    || b_mem.normalized_seams != a_mem.normalized_seams
                {
                    cmp.pairing_diffs.push(format!(
                        "{label} {ctx}: normalized (shared, seams) changed (({}, {:?}) -> ({}, {:?}))",
                        b_mem.normalized_shared,
                        b_mem.normalized_seams,
                        a_mem.normalized_shared,
                        a_mem.normalized_seams
                    ));
                    continue;
                }
                if b_sess.digest == a_sess.digest
                    && (b_sess.shared != a_sess.shared || b_sess.seams != a_sess.seams)
                {
                    cmp.pairing_diffs.push(format!(
                        "{label} {ctx}: unchanged digest {} changed raw (shared, seams)",
                        b_sess.digest
                    ));
                    continue;
                }

                if let Err(err) = record_bijection(
                    &mut b_to_a,
                    &mut a_to_b,
                    &b_sess.digest,
                    &a_sess.digest,
                    label,
                    &ctx,
                ) {
                    cmp.pairing_diffs.push(err);
                    continue;
                }
                if b_sess.digest != a_sess.digest {
                    if fixed_digests.contains(&b_sess.digest)
                        || fixed_digests.contains(&a_sess.digest)
                    {
                        cmp.pairing_diffs.push(format!(
                            "{label} {ctx}: changed dealt-MC digest {} -> {} collides with non-eligible fixed digest",
                            b_sess.digest, a_sess.digest
                        ));
                        continue;
                    }
                    changed_pairs += 1;
                }
                eligible_b_digests.insert(b_sess.digest.clone());
                eligible_a_digests.insert(a_sess.digest.clone());
            }
        }
    }

    // Remove any digest that was also fixed (which could only stay unchanged).
    for fixed in &fixed_digests {
        eligible_b_digests.remove(fixed);
        eligible_a_digests.remove(fixed);
    }

    // Pass 2: verify carried-forward sessions in inactive stages map cleanly
    // through the same pool-wide bijection.
    for s in 0..num_stages {
        let b_plan = b_val.plans[s];
        let a_plan = a_val.plans[s];
        let active_stages = (s as u32) + 1;
        let b_invs: BTreeMap<&str, &PreparedInvocation> = b_plan
            .invocations
            .iter()
            .map(|inv| (inv.id.as_str(), inv))
            .collect();
        let a_invs: BTreeMap<&str, &PreparedInvocation> = a_plan
            .invocations
            .iter()
            .map(|inv| (inv.id.as_str(), inv))
            .collect();
        for (&inv_id, &b_inv) in &b_invs {
            let Some(&a_inv) = a_invs.get(inv_id) else {
                continue;
            };
            if b_inv.stages == active_stages || a_inv.stages == active_stages {
                continue;
            }
            if b_inv.sessions.len() != a_inv.sessions.len() {
                cmp.pairing_diffs.push(format!(
                    "{label} stage_{s}: carried-forward invocation {inv_id:?} session count changed ({} -> {})",
                    b_inv.sessions.len(),
                    a_inv.sessions.len()
                ));
                continue;
            }
            for (pos, (b_sess, a_sess)) in b_inv.sessions.iter().zip(&a_inv.sessions).enumerate() {
                if !b_sess.mismatch_models && !a_sess.mismatch_models {
                    continue;
                }
                let expected_after: Option<&str> = if b_sess.mismatch_models && b_sess.seed > 0 {
                    b_to_a.get(&b_sess.digest).map(String::as_str)
                } else {
                    Some(b_sess.digest.as_str())
                };
                if !a_sess.mismatch_models || expected_after != Some(a_sess.digest.as_str()) {
                    cmp.pairing_diffs.push(format!(
                        "{label} stage_{s} {inv_id}[{pos}]: carried-forward mismatch session {} -> {} does not match pool bijection",
                        b_sess.digest, a_sess.digest
                    ));
                }
            }
        }
    }

    // Pass 3: verify each raw `combined` slice `0..=s` (and
    // `seen_mismatch_requests`) follows `preparation_merge`'s exact order on
    // both sides before sorting, then normalize the full decoded `Preparation`
    // of every stage `0..=final_stage` and compare by deterministic encoded
    // bytes.
    for s in 0..num_stages {
        if !b_val.plans[s]
            .seen_mismatch_requests
            .windows(2)
            .all(|w| w[0] < w[1])
        {
            cmp.pairing_diffs.push(format!(
                "{label} stage_{s} before: seen_mismatch_requests is not strictly sorted"
            ));
        }
        if !a_val.plans[s]
            .seen_mismatch_requests
            .windows(2)
            .all(|w| w[0] < w[1])
        {
            cmp.pairing_diffs.push(format!(
                "{label} stage_{s} after: seen_mismatch_requests is not strictly sorted"
            ));
        }
        for k in 0..=s {
            let start = if k == 0 {
                0
            } else {
                b_val.combined_slice_ends[k - 1]
            };
            let end = b_val.combined_slice_ends[k];
            if let Err(err) = check_combined_slice_merge_order(
                &b_val.plans[s].combined[start..end],
                &format!("{label} stage_{s} before combined slice {k}"),
            ) {
                cmp.pairing_diffs.push(err);
            }
            if let Err(err) = check_combined_slice_merge_order(
                &a_val.plans[s].combined[start..end],
                &format!("{label} stage_{s} after combined slice {k}"),
            ) {
                cmp.pairing_diffs.push(err);
            }
        }

        let b_norm = normalize_plan_for_pairing(
            b_val.plans[s],
            s,
            &b_val.combined_slice_ends,
            true,
            &b_to_a,
            &eligible_b_digests,
            &b_val.members,
        );
        let a_norm = normalize_plan_for_pairing(
            a_val.plans[s],
            s,
            &a_val.combined_slice_ends,
            false,
            &b_to_a,
            &eligible_a_digests,
            &a_val.members,
        );
        let b_bytes = b_norm.encode_to_vec();
        let a_bytes = a_norm.encode_to_vec();
        if b_bytes != a_bytes {
            let unbound = |plan: &Preparation, side: &str| {
                plan_without_bound_identity(plan)
                    .map(|found| found.encode_to_vec())
                    .map_err(|err| format!("{side} listing: {label} stage_{s}: {err}"))
            };
            let bound_only = unbound(&b_norm, "before")? == unbound(&a_norm, "after")?;
            if bound_only {
                cmp.bound_plan_diffs.push(BoundPlanDiff {
                    pool: label.to_string(),
                    stage: s as u32,
                    before: sha256_hex(&b_bytes),
                    after: sha256_hex(&a_bytes),
                    allowed: false,
                });
            } else {
                cmp.plan_diffs.push(PlanDiff {
                    pool: label.to_string(),
                    stage: s as u32,
                    before: sha256_hex(&b_bytes),
                    after: sha256_hex(&a_bytes),
                });
            }
        }
    }

    // Pass 4: verify every stage's `mismatch_requests_<stage>` files against
    // the bijection and derive exact expected changed after-side `--request`
    // paths (solo changed files + combined files holding any changed member).
    let mut changed_request_files = 0usize;
    for s in 0..num_stages {
        let prev_comb_len = if s == 0 {
            0
        } else {
            a_val.combined_slice_ends[s - 1]
        };
        let b_new_combined = &b_val.plans[s].combined[prev_comb_len..];
        let a_new_combined = &a_val.plans[s].combined[prev_comb_len..];

        let b_mm_combined_by_digest: BTreeMap<&str, &CombinedSession> = b_new_combined
            .iter()
            .filter(|cs| cs.mismatch_models)
            .map(|cs| (cs.digest.as_str(), cs))
            .collect();
        let a_mm_combined_by_digest: BTreeMap<&str, &CombinedSession> = a_new_combined
            .iter()
            .filter(|cs| cs.mismatch_models)
            .map(|cs| (cs.digest.as_str(), cs))
            .collect();

        for req in &a_val.stages[s].mismatch_requests {
            let a_file_digest = &req.sha256;
            if let Some(&a_cs) = a_mm_combined_by_digest.get(a_file_digest.as_str()) {
                let any_member_changed = a_cs
                    .members
                    .iter()
                    .any(|a_m| a_to_b.get(a_m).map(String::as_str) != Some(a_m.as_str()));
                if any_member_changed {
                    changed_request_files += 1;
                    expected_changed_paths
                        .entry(solver_request_path(true, a_file_digest))
                        .or_default()
                        .insert(label.to_string());
                } else {
                    match b_mm_combined_by_digest.get(a_file_digest.as_str()) {
                        Some(&b_cs)
                            if b_cs.members == a_cs.members
                                && b_cs.shared_outputs == a_cs.shared_outputs => {}
                        _ => {
                            cmp.pairing_diffs.push(format!(
                                "{label} stage_{s}: combined mismatch session {a_file_digest} changed without any changed member"
                            ));
                        }
                    }
                }
            } else {
                // Solo mismatch request file.
                match a_to_b.get(a_file_digest.as_str()) {
                    Some(b_d) if b_d == a_file_digest => {
                        // Unchanged solo mismatch request: must also exist in before.
                        let b_has = b_val.stages[s]
                            .mismatch_requests
                            .iter()
                            .any(|r| r.name == req.name && r.sha256 == req.sha256);
                        if !b_has {
                            cmp.pairing_diffs.push(format!(
                                "{label} stage_{s}: solo mismatch request {} missing from before stage_{s}",
                                req.name
                            ));
                        }
                    }
                    Some(_) => {
                        changed_request_files += 1;
                        expected_changed_paths
                            .entry(solver_request_path(true, a_file_digest))
                            .or_default()
                            .insert(label.to_string());
                    }
                    None => {
                        cmp.pairing_diffs.push(format!(
                            "{label} stage_{s}: unpaired mismatch request file {}",
                            req.name
                        ));
                    }
                }
            }
        }
    }

    let changed_members = b_to_a.iter().filter(|(b, a)| b != a).count();
    if cmp.pairing_diffs.len() == initial_pairing_diffs
        && (changed_pairs > 0 || changed_members > 0 || changed_request_files > 0)
    {
        cmp.dealt_mismatch_changes.push(DealtMismatchSummary {
            pool: label.to_string(),
            kind,
            changed_pairs,
            changed_members,
            changed_request_files,
        });
    }

    Ok(())
}

/// The solver target's `--request` path of a session's request, relative to
/// `bazel-out/<cfg>/bin/`, as a `LedareSimulate` action names it in every
/// pool and stage: `<SOLVER_OUTPUT_PREFIX>requests/<digest>.binpb`, or
/// `mismatch_requests/` of a session with the models that deal mismatch.
pub fn solver_request_path(mismatch: bool, digest: &str) -> String {
    let kind = if mismatch { "mismatch_" } else { "" };
    format!("{SOLVER_OUTPUT_PREFIX}{kind}requests/{digest}.binpb")
}

/// Verifies `after`'s bound `ExecutionLog` against the exact set of expected
/// after-side changed `--request` paths, the solver target's: every expected
/// normalized request path logged, each spawn digest executed at most once
/// (so that distinct valid action keys for the same request path, such as
/// different model inputs or unmapped configurations, may each run once,
/// while the pools and stages that share a key take the others from the
/// cache), and every `LedareSimulate` action the solver target's.
fn verify_execution_log(
    after: &PoolListing,
    expected_changed_paths: &BTreeMap<String, BTreeSet<String>>,
) -> Result<ExecutionLogVerification, String> {
    if after.invocation_id.is_empty() {
        return Err(
            "after listing is missing PoolListing.invocation_id (required for --allow-dealt-mismatch)"
                .to_string(),
        );
    }
    let Some(exec_log) = after.execution_log.as_option() else {
        return Err(
            "after listing is missing embedded execution_log (required for --allow-dealt-mismatch)"
                .to_string(),
        );
    };
    if exec_log.invocation_id != after.invocation_id {
        return Err(format!(
            "after execution_log.invocation_id ({:?}) does not match PoolListing.invocation_id ({:?})",
            exec_log.invocation_id, after.invocation_id
        ));
    }

    let mut logged: BTreeSet<&str> = BTreeSet::new();
    let mut executed: BTreeMap<&str, usize> = BTreeMap::new();
    let mut matched_cache_hits = 0usize;
    let mut matched_executed = 0usize;
    let mut unexpected_actions = Vec::new();
    let mut duplicate_paths = BTreeSet::new();
    let mut target_mismatches = Vec::new();

    for action in &exec_log.simulate_actions {
        let actual_owner = normalize_label(&action.target_label);
        if !expected_changed_paths.contains_key(&action.request_path) {
            unexpected_actions.push(LoggedSimulateAction {
                request_path: action.request_path.clone(),
                target_label: action.target_label.clone(),
                cache_hit: action.cache_hit,
            });
            continue;
        }
        logged.insert(action.request_path.as_str());
        if actual_owner != SOLVER_LABEL {
            target_mismatches.push(format!(
                "{}: logged under {actual_owner:?}, expected {SOLVER_LABEL:?}",
                action.request_path
            ));
        }
        if action.cache_hit {
            matched_cache_hits += 1;
            continue;
        }
        let exec_key = if action.spawn_digest.is_empty() {
            action.request_path.as_str()
        } else {
            action.spawn_digest.as_str()
        };
        matched_executed += 1;
        let count = executed.entry(exec_key).or_insert(0);
        *count += 1;
        if *count > 1 {
            duplicate_paths.insert(action.request_path.clone());
        }
    }

    let missing_paths = expected_changed_paths
        .keys()
        .filter(|expected| !logged.contains(expected.as_str()))
        .cloned()
        .collect();

    Ok(ExecutionLogVerification {
        invocation_id: exec_log.invocation_id.clone(),
        expected_paths: expected_changed_paths.len(),
        matched_cache_hits,
        matched_executed,
        unexpected_actions,
        missing_paths,
        duplicate_paths: duplicate_paths.into_iter().collect(),
        target_mismatches,
    })
}

/// Validates and compares `before` and `after` listings deterministically.
/// Refuses empty listings, pools with no stages, unspecified pool kinds, or
/// pools whose stages disagree on `Preparation.identity`.
///
/// When `allow_dealt_mismatch` is non-empty:
/// - both listings must be pairing listings (`Stage.plan` present on every
///   stage);
/// - pools outside `allow_dealt_mismatch` undergo strict comparison;
/// - pools inside `allow_dealt_mismatch` undergo Decided 4 pairing comparison
///   and full normalized `Preparation` deterministic-bytes comparison;
/// - `after`'s bound `ExecutionLog` is verified against the exact derived set
///   of changed after-side `--request` paths: every expected normalized
///   request path must be covered, every `LedareSimulate` action must belong
///   to the solver target and match an expected path, and each spawn digest
///   may execute at most once.
pub fn compare_listings(
    before: &PoolListing,
    after: &PoolListing,
    allow_identity_changes: &AllowIdentityChanges,
    allow_dealt_mismatch: &AllowDealtMismatch,
) -> Result<Comparison, String> {
    validate_listing(before).map_err(|err| format!("before listing: {err}"))?;
    validate_listing(after).map_err(|err| format!("after listing: {err}"))?;

    let pairing_mode = !allow_dealt_mismatch.is_empty();
    if pairing_mode {
        if !is_pairing_listing(before) {
            return Err(
                "before listing is not a pairing listing (Stage.plan must be present on every stage; re-run with `pool_gate list --pairing`)"
                    .to_string(),
            );
        }
        if !is_pairing_listing(after) {
            return Err(
                "after listing is not a pairing listing (Stage.plan must be present on every stage; re-run with `pool_gate list --pairing`)"
                    .to_string(),
            );
        }
    }

    let before_pools: BTreeMap<&str, &Pool> =
        before.pools.iter().map(|p| (p.label.as_str(), p)).collect();
    let after_pools: BTreeMap<&str, &Pool> =
        after.pools.iter().map(|p| (p.label.as_str(), p)).collect();

    let mut cmp = Comparison {
        pools_compared: 0,
        stages_compared: 0,
        requests_compared: 0,
        pools_removed: Vec::new(),
        pools_added: Vec::new(),
        kind_diffs: Vec::new(),
        stages_removed: Vec::new(),
        stages_added: Vec::new(),
        request_diffs: Vec::new(),
        plan_diffs: Vec::new(),
        bound_plan_diffs: Vec::new(),
        identity_changes: Vec::new(),
        pairing_diffs: Vec::new(),
        dealt_mismatch_changes: Vec::new(),
        execution_log: None,
    };

    for &label in before_pools.keys() {
        if !after_pools.contains_key(label) {
            cmp.pools_removed.push(label.to_string());
        }
    }
    for &label in after_pools.keys() {
        if !before_pools.contains_key(label) {
            cmp.pools_added.push(label.to_string());
        }
    }

    let mut expected_changed_paths: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (&label, &b_pool) in &before_pools {
        let Some(&a_pool) = after_pools.get(label) else {
            continue;
        };
        cmp.pools_compared += 1;

        let b_kind = resolve_pool_kind(b_pool.kind).expect("validated");
        let a_kind = resolve_pool_kind(a_pool.kind).expect("validated");
        if b_kind != a_kind {
            cmp.kind_diffs.push(PoolKindDiff {
                pool: label.to_string(),
                before: b_kind,
                after: a_kind,
            });
        }

        let b_stages: BTreeMap<u32, &Stage> = b_pool
            .stages
            .iter()
            .map(|s| (s.stage.expect("validated"), s))
            .collect();
        let a_stages: BTreeMap<u32, &Stage> = a_pool
            .stages
            .iter()
            .map(|s| (s.stage.expect("validated"), s))
            .collect();

        let mut stage_set_differs = false;
        for &stage_num in b_stages.keys() {
            if !a_stages.contains_key(&stage_num) {
                cmp.stages_removed.push((label.to_string(), stage_num));
                stage_set_differs = true;
            }
        }
        for &stage_num in a_stages.keys() {
            if !b_stages.contains_key(&stage_num) {
                cmp.stages_added.push((label.to_string(), stage_num));
                stage_set_differs = true;
            }
        }

        let use_pairing = pairing_mode
            && b_kind == a_kind
            && allow_dealt_mismatch.allows(a_kind)
            && !stage_set_differs;
        if use_pairing {
            compare_pairing_pool(
                label,
                a_kind,
                b_pool,
                a_pool,
                &mut cmp,
                &mut expected_changed_paths,
            )?;
        } else {
            for (&stage_num, &b_stage) in &b_stages {
                let Some(&a_stage) = a_stages.get(&stage_num) else {
                    continue;
                };
                cmp.stages_compared += 1;
                cmp.requests_compared += a_stage.requests.len() + a_stage.mismatch_requests.len();

                compare_request_list(
                    label,
                    stage_num,
                    false,
                    &b_stage.requests,
                    &a_stage.requests,
                    &mut cmp.request_diffs,
                );
                compare_request_list(
                    label,
                    stage_num,
                    true,
                    &b_stage.mismatch_requests,
                    &a_stage.mismatch_requests,
                    &mut cmp.request_diffs,
                );

                if b_stage.plan_sha256 != a_stage.plan_sha256 {
                    // Both listings unbind a stage's plan of its pool's
                    // identity (a listing written before records no
                    // unbound digest), and the unbound plans agree.
                    let bound_only = !b_stage.unbound_plan_sha256.is_empty()
                        && b_stage.unbound_plan_sha256 == a_stage.unbound_plan_sha256;
                    if bound_only {
                        cmp.bound_plan_diffs.push(BoundPlanDiff {
                            pool: label.to_string(),
                            stage: stage_num,
                            before: b_stage.plan_sha256.clone(),
                            after: a_stage.plan_sha256.clone(),
                            allowed: false,
                        });
                    } else {
                        cmp.plan_diffs.push(PlanDiff {
                            pool: label.to_string(),
                            stage: stage_num,
                            before: b_stage.plan_sha256.clone(),
                            after: a_stage.plan_sha256.clone(),
                        });
                    }
                }
            }
        }

        let b_id = &b_stages
            .values()
            .next()
            .expect("validated non-empty")
            .identity;
        let a_id = &a_stages
            .values()
            .next()
            .expect("validated non-empty")
            .identity;
        if b_id != a_id {
            let allowed = b_kind == a_kind && allow_identity_changes.allows(a_kind);
            cmp.identity_changes.push(IdentityChange {
                pool: label.to_string(),
                kind: a_kind,
                before: b_id.clone(),
                after: a_id.clone(),
                allowed,
            });
            // A plan that differs only where it binds the pool's identity
            // is allowed with the identity's change, and only with it.
            for diff in &mut cmp.bound_plan_diffs {
                if diff.pool == label {
                    diff.allowed = allowed;
                }
            }
        }
    }

    if pairing_mode {
        cmp.execution_log = Some(verify_execution_log(after, &expected_changed_paths)?);
    }

    Ok(cmp)
}

fn compare_request_list(
    pool: &str,
    stage: u32,
    mismatch: bool,
    before: &[RequestDigest],
    after: &[RequestDigest],
    diffs: &mut Vec<RequestDiff>,
) {
    let b_map: BTreeMap<&str, &str> = before
        .iter()
        .map(|r| (r.name.as_str(), r.sha256.as_str()))
        .collect();
    let a_map: BTreeMap<&str, &str> = after
        .iter()
        .map(|r| (r.name.as_str(), r.sha256.as_str()))
        .collect();

    let all_names: BTreeSet<&str> = b_map.keys().chain(a_map.keys()).copied().collect();
    for name in all_names {
        match (b_map.get(name), a_map.get(name)) {
            (Some(&b_hash), None) => diffs.push(RequestDiff {
                pool: pool.to_string(),
                stage,
                mismatch,
                name: name.to_string(),
                change: RequestChange::Removed {
                    before: b_hash.to_string(),
                },
            }),
            (None, Some(&a_hash)) => diffs.push(RequestDiff {
                pool: pool.to_string(),
                stage,
                mismatch,
                name: name.to_string(),
                change: RequestChange::Added {
                    after: a_hash.to_string(),
                },
            }),
            (Some(&b_hash), Some(&a_hash)) if b_hash != a_hash => diffs.push(RequestDiff {
                pool: pool.to_string(),
                stage,
                mismatch,
                name: name.to_string(),
                change: RequestChange::Changed {
                    before: b_hash.to_string(),
                    after: a_hash.to_string(),
                },
            }),
            _ => {}
        }
    }
}
