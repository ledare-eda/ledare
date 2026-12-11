// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Lists and compares simulation pools' plans and their compile actions'
//! outputs, for the solver gate (docs/internal/simulations.md, "Comparing
//! pools across commits").
//!
//! `list` decodes, for each selected pool, every stage's plan,
//! `stage_<n>_plan.binpb` (`ledare.spec.Preparation`), writes
//! `Preparation.identity` on its own line apart from the SHA-256 of the decoded
//! plan without its identity, and the SHA-256 of the plan without what binds
//! it to its identity either (`plan_without_bound_identity_sha256`), so that
//! `compare` reports a plan that differs only there apart from other
//! differences; and of each stage's compile action, the SHA-256 of its file
//! of simulations, and of that file with its simulations' names cleared
//! (`unnamed_simulations_sha256`), so that `compare` passes files that differ
//! only in names, which no compile program reads; its index and its state,
//! of every request of each of the simulator's sets, `ordinary_requests_<n>`
//! and `mismatch_requests_<n>`, and each plot's marker. A compile action writes each directory whole, so no
//! stale file of an earlier build is among them. The pairing mode of the
//! merged plans' Monte Carlo members (`list --pairing`) went with them at
//! step 6 of `docs/proposals/done/pdk_packages.md`.
//!
//! `held` lists what step 6 holds equal of the pools across the change of
//! their results' format, every session's every file among it (held.rs);
//! `compare-held` compares two such listings by place, of one format or of
//! the format before step 6 and step 6's (compare_held.rs). The gate's own
//! resolver of ngspice's names (resolve.rs, the crate `pool_gate_resolve`)
//! named the columns of the listing before; the compile program's tests hold
//! its tables to it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write as _};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Enumeration, Message};
use calibration_rust_proto::ledare::{CalibrationBatch, CalibrationPlan, CalibrationState};
use gate_rust_proto::ledare::spec::gate::{Pool, PoolKind, PoolListing, RequestDigest, Stage};
use preparation_rust_proto::ledare::spec::Preparation;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use simulations_rust_proto::ledare::sim::StageSimulations;
use upb_maps::{delimited, double, map, varint};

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

/// The path under `bazel-out/<cfg>/bin/` of the solver target's outputs,
/// each set's `<set>_requests/` and `<set>_results/`, which names no pool and
/// no stage.
pub const SOLVER_OUTPUT_PREFIX: &str = "ledare/sim/sessions/solve/";

/// Bazel `--remote_download_regex` pattern matching every pool's stage plans
/// (`stage_<n>_plan.binpb`) and its compile actions' outputs: each stage's
/// simulations, index and state, each set's requests (`<set>_requests_<n>`)
/// and its plots' markers (`plots_<n>`), while leaving the results
/// undownloaded.
pub const DOWNLOAD_REGEX: &str = r".*/(stage_[0-9]+_plan\.binpb|(simulations|compiled|compile_state)_[0-9]+\.binpb|([a-z][a-z0-9]*_requests|plots)_[0-9]+(/.*)?)$";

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

/// Parses `stage_<n>_plan.binpb`, a round's plan, and returns `n`, rejecting
/// anything else.
fn parse_stage_filename(filename: &str) -> Option<u32> {
    let middle = filename
        .strip_prefix("stage_")?
        .strip_suffix("_plan.binpb")?;
    parse_stage_number(middle)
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
/// output group's `stage_<N>_plan.binpb`, skipping pools explicitly marked unlisted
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
                        "{target}: stage_{stage_num}_plan.binpb resolved to two paths: {} and {}",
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
                "{target}: expected one stage_<N>_plan.binpb in default outputs, found {}",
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BepEvent {
    id: Option<BepEventId>,
    named_set_of_files: Option<BepNamedSetOfFiles>,
    completed: Option<BepCompleted>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BepEventId {
    named_set: Option<BepIdRef>,
    target_completed: Option<BepTargetCompletedId>,
}

#[derive(Deserialize)]
struct BepIdRef {
    id: Option<String>,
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

/// Encodes `plan` in the exact canonical bytes hashed by
/// `ledare/signoff/measure/symmetry_plan.rs::plan_bytes` (which
/// `symmetry_readings.rs::reduce` checks via `plan_digest`): fields 1-6 in
/// field-number order, with map entries sorted in upb's deterministic order
/// (`upb_maps`), not `BTreeMap` lexicographical order.
///
/// Keep this encoder in sync with `symmetry_plan::plan_bytes` — any change to
/// either must update the other (verified by
/// `calibration_batch_digest_hashes_merged_plan_as_symmetry_reader_does` in
/// `ledare/spec/gate/tests.rs`).
fn calibration_plan_bytes(plan: &CalibrationPlan) -> Vec<u8> {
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

/// Counts unknown protobuf fields across `plan` and every nested message so
/// decoding fails loudly instead of silently dropping unrecognised fields.
fn unknown_field_count(plan: &Preparation) -> usize {
    let mut count = plan.__buffa_unknown_fields.len();
    for inv in &plan.invocations {
        count += inv.__buffa_unknown_fields.len();
        if let Some(state) = inv.state.as_option() {
            count += state.__buffa_unknown_fields.len();
        }
        for simulated in &inv.history {
            count += simulated.__buffa_unknown_fields.len();
        }
    }
    count
}

/// Counts unknown protobuf fields across an entire decoded `PoolListing`.
fn listing_unknown_field_count(listing: &PoolListing) -> usize {
    let mut count = listing.__buffa_unknown_fields.len();
    for pool in &listing.pools {
        count += pool.__buffa_unknown_fields.len();
        for stage in &pool.stages {
            count += stage.__buffa_unknown_fields.len();
            for req in stage
                .requests
                .iter()
                .chain(&stage.mismatch_requests)
                .chain(&stage.plots)
            {
                count += req.__buffa_unknown_fields.len();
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

/// Hashes every file directly in `dir`, by its name, sorted, each a
/// `RequestDigest`; none of a directory that the build didn't make.
fn hash_directory(dir: &Path) -> Result<Vec<RequestDigest>, String> {
    let mut names = BTreeSet::new();
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry.map_err(|err| format!("can't list {}: {err}", dir.display()))?;
                names.insert(entry.file_name().to_string_lossy().into_owned());
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("can't list {}: {err}", dir.display())),
    }
    let mut entries = Vec::with_capacity(names.len());
    for name in names {
        let path = dir.join(&name);
        let bytes =
            fs::read(&path).map_err(|err| format!("can't read {}: {err}", path.display()))?;
        entries.push(RequestDigest {
            name,
            sha256: sha256_hex(&bytes),
            ..Default::default()
        });
    }
    Ok(entries)
}

/// The markers of a stage's plots in `dir`, each `<session>/<file>`, sorted.
fn hash_markers(dir: &Path) -> Result<Vec<RequestDigest>, String> {
    let mut found = Vec::new();
    for session in hash_directory_names(dir)? {
        for marker in hash_directory(&dir.join(&session))? {
            found.push(RequestDigest {
                name: format!("{session}/{}", marker.name),
                sha256: marker.sha256,
                ..Default::default()
            });
        }
    }
    Ok(found)
}

/// The names of the entries of `dir`, sorted; none of a directory that the
/// build didn't make.
fn hash_directory_names(dir: &Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry.map_err(|err| format!("can't list {}: {err}", dir.display()))?;
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("can't list {}: {err}", dir.display())),
    }
    names.sort();
    Ok(names)
}

/// The SHA-256 of the file `path`.
fn file_sha256(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|err| format!("can't read {}: {err}", path.display()))?;
    Ok(sha256_hex(&bytes))
}

/// The SHA-256 of the canonical encoding of `bytes`, a stage's file of
/// simulations, decoded, with every simulation's name cleared
/// (`StageSimulation.name`, which a type gave it and no compile program
/// reads), so that two files that differ only in their names have one
/// digest; or why `bytes` aren't a file of simulations.
pub fn unnamed_simulations_sha256(bytes: &[u8]) -> Result<String, String> {
    let mut simulations: StageSimulations = build_decode::decode(bytes)
        .map_err(|err| format!("can't decode a file of simulations: {err}"))?;
    for simulation in &mut simulations.simulations {
        simulation.name.clear();
    }
    Ok(sha256_hex(&simulations.encode_to_vec()))
}

/// Inspects every stage `0..=final_stage` of pool `label` (of rule `kind`)
/// in `pool_dir`: each stage's plan, `stage_<n>_plan.binpb`, and of each stage
/// but the last, which compiles nothing, its compile action's outputs, its
/// file of simulations, its index and its state, each set's requests,
/// `ordinary_requests_<n>` and `mismatch_requests_<n>`, and its plots'
/// markers, `plots_<n>`, every file of each, which the action writes whole
/// as a tree, so that a stale file of an earlier build isn't among them.
pub fn inspect_pool(
    label: &str,
    kind: PoolKind,
    pool_dir: &Path,
    final_stage: u32,
) -> Result<Pool, String> {
    let mut stages = Vec::with_capacity(final_stage as usize + 1);
    for stage in 0..=final_stage {
        let at = |err: String| format!("{label} stage_{stage}: {err}");
        let plan = decode_plan(&pool_dir.join(format!("stage_{stage}_plan.binpb"))).map_err(at)?;
        let mut found = Stage {
            stage: Some(stage),
            identity: plan.identity.clone(),
            plan_sha256: plan_without_identity_sha256(&plan),
            unbound_plan_sha256: plan_without_bound_identity_sha256(&plan).map_err(at)?,
            ..Default::default()
        };
        if stage < final_stage {
            let path = pool_dir.join(format!("simulations_{stage}.binpb"));
            let bytes = fs::read(&path)
                .map_err(|err| at(format!("can't read {}: {err}", path.display())))?;
            found.simulations_sha256 = sha256_hex(&bytes);
            found.unnamed_simulations_sha256 = unnamed_simulations_sha256(&bytes)
                .map_err(|err| at(format!("{}: {err}", path.display())))?;
            found.compiled_sha256 =
                file_sha256(&pool_dir.join(format!("compiled_{stage}.binpb"))).map_err(at)?;
            found.state_sha256 =
                file_sha256(&pool_dir.join(format!("compile_state_{stage}.binpb"))).map_err(at)?;
            found.requests =
                hash_directory(&pool_dir.join(format!("ordinary_requests_{stage}"))).map_err(at)?;
            found.mismatch_requests =
                hash_directory(&pool_dir.join(format!("mismatch_requests_{stage}"))).map_err(at)?;
            found.plots = hash_markers(&pool_dir.join(format!("plots_{stage}"))).map_err(at)?;
        }
        stages.push(found);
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
            for (field, value) in [
                ("simulations_sha256", &stage.simulations_sha256),
                (
                    "unnamed_simulations_sha256",
                    &stage.unnamed_simulations_sha256,
                ),
                ("compiled_sha256", &stage.compiled_sha256),
                ("state_sha256", &stage.state_sha256),
            ] {
                if !value.is_empty() {
                    let _ = writeln!(out, "    {field}: \"{}\"", escape_textproto_str(value));
                }
            }
            let mut plots: Vec<&RequestDigest> = stage.plots.iter().collect();
            plots.sort_by(|a, b| a.name.cmp(&b.name));
            for marker in plots {
                let _ = writeln!(
                    out,
                    "    plots {{ name: \"{}\" sha256: \"{}\" }}",
                    escape_textproto_str(&marker.name),
                    escape_textproto_str(&marker.sha256)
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
        let mut plots = Vec::new();
        let mut seen_requests = BTreeSet::new();
        let mut seen_mismatch = BTreeSet::new();
        let mut seen_plots = BTreeSet::new();
        // Each digest of the stage's compile action's files, by its field.
        let mut files: BTreeMap<String, String> = BTreeMap::new();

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
                "plots" => {
                    self.consume_optional_colon();
                    let marker = self.parse_request_digest()?;
                    if !seen_plots.insert(marker.name.clone()) {
                        return Err(self.err(format!("duplicate plot marker {:?}", marker.name)));
                    }
                    plots.push(marker);
                }
                "simulations_sha256"
                | "unnamed_simulations_sha256"
                | "compiled_sha256"
                | "state_sha256" => {
                    self.expect_byte(b':')?;
                    let value = self.parse_string()?;
                    if files.insert(field.clone(), value).is_some() {
                        return Err(self.err(format!("duplicate '{field}' field")));
                    }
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
            simulations_sha256: files.remove("simulations_sha256").unwrap_or_default(),
            unnamed_simulations_sha256: files
                .remove("unnamed_simulations_sha256")
                .unwrap_or_default(),
            compiled_sha256: files.remove("compiled_sha256").unwrap_or_default(),
            state_sha256: files.remove("state_sha256").unwrap_or_default(),
            plots,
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

/// Validates a `PoolListing` before comparison:
/// - must contain at least one pool;
/// - every pool must have a unique, non-empty label, a known `PoolKind`, and at
///   least one stage;
/// - every stage of a pool must carry the same `Preparation.identity` (a pool's
///   identity changes alike in every plan of the pool).
pub fn validate_listing(listing: &PoolListing) -> Result<(), String> {
    if listing.pools.is_empty() {
        return Err("listing contains no pools".to_string());
    }
    let mut seen_labels = BTreeSet::new();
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
    Ok(())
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
    /// Each stage's compile action's file that differs, its simulations, its
    /// index, its state or a plot's marker, in words.
    pub compile_diffs: Vec<String>,
    /// Each stage's file of simulations that differs only in its
    /// simulations' names, in words: `unnamed_simulations_sha256` equal on
    /// both sides, or, where exactly one listing gives none, that listing's
    /// raw digest equal to the other's unnamed digest. No compile program
    /// reads a name, so it passes.
    pub name_diffs: Vec<String>,
}

impl Comparison {
    /// Whether the comparison passes the solver gate: no pool, kind, stage,
    /// request, compile action's file or non-identity plan differences, and
    /// every pool-wide identity change, and every plan difference only where
    /// a plan binds it, is permitted by `--allow-identity-changes`. A file of
    /// simulations that differs only in its simulations' names
    /// (`name_diffs`) passes.
    pub fn passed(&self) -> bool {
        self.pools_removed.is_empty()
            && self.pools_added.is_empty()
            && self.kind_diffs.is_empty()
            && self.stages_removed.is_empty()
            && self.stages_added.is_empty()
            && self.request_diffs.is_empty()
            && self.plan_diffs.is_empty()
            && self.bound_plan_diffs.iter().all(|diff| diff.allowed)
            && self.compile_diffs.is_empty()
            && self.identity_changes.iter().all(|change| change.allowed)
    }

    /// Renders a human-readable comparison report, with each pool's identity
    /// change on its own line apart from request and plan differences.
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
            && self.compile_diffs.is_empty()
            && self.name_diffs.is_empty()
            && self.identity_changes.is_empty();

        if clean {
            let _ = writeln!(
                out,
                "No differences ({} pools, {} stages, {} requests).",
                self.pools_compared, self.stages_compared, self.requests_compared
            );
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
                format!("ordinary_requests_{}", diff.stage)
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
        for diff in &self.compile_diffs {
            let _ = writeln!(out, "compile action's file changed: {diff}");
        }
        for diff in &self.name_diffs {
            let _ = writeln!(
                out,
                "simulations changed only in their names (allowed): {diff}"
            );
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
        let pool_diffs = self.pools_removed.len() + self.pools_added.len();
        let stage_diffs = self.stages_removed.len() + self.stages_added.len();
        let allowed_ids = self.identity_changes.iter().filter(|c| c.allowed).count();
        let disallowed_ids = self.identity_changes.len() - allowed_ids;
        let id_note = if allowed_ids > 0 {
            format!(" ({allowed_ids} allowed, {disallowed_ids} disallowed)")
        } else {
            String::new()
        };
        let compile_note = if self.compile_diffs.is_empty() {
            String::new()
        } else {
            format!(
                ", {} compile action's file difference(s)",
                self.compile_diffs.len()
            )
        };
        let name_note = if self.name_diffs.is_empty() {
            String::new()
        } else {
            format!(
                ", {} file(s) of simulations changed only in their names (allowed)",
                self.name_diffs.len()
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
            "Summary: {pool_diffs} pool, {} kind, {stage_diffs} stage, {} request, {} plan, {} identity difference(s){id_note}{bound_note}{compile_note}{name_note}.",
            self.kind_diffs.len(),
            self.request_diffs.len(),
            self.plan_diffs.len(),
            self.identity_changes.len()
        );
        out
    }
}

/// Whether the files of simulations of `before` and `after`, one stage of a
/// pool in two listings, are one with their simulations' names cleared,
/// which no compile program reads: their `unnamed_simulations_sha256` are
/// equal; or one listing, written by a tool before that digest, has none,
/// and its file's own digest is the other's with names cleared, its file
/// being the other's with no name, as a base of no names is listed by an
/// older tool. Where neither listing has the digest, nothing tells a name
/// apart, and they aren't.
fn only_names_differ(before: &Stage, after: &Stage) -> bool {
    let (b_raw, b_unnamed) = (
        &before.simulations_sha256,
        &before.unnamed_simulations_sha256,
    );
    let (a_raw, a_unnamed) = (&after.simulations_sha256, &after.unnamed_simulations_sha256);
    match (b_unnamed.is_empty(), a_unnamed.is_empty()) {
        (false, false) => b_unnamed == a_unnamed,
        (true, false) => !b_raw.is_empty() && b_raw == a_unnamed,
        (false, true) => !a_raw.is_empty() && a_raw == b_unnamed,
        (true, true) => false,
    }
}

/// Validates and compares `before` and `after` listings deterministically.
/// Refuses empty listings, pools with no stages, unspecified pool kinds, or
/// pools whose stages disagree on `Preparation.identity`.
pub fn compare_listings(
    before: &PoolListing,
    after: &PoolListing,
    allow_identity_changes: &AllowIdentityChanges,
) -> Result<Comparison, String> {
    validate_listing(before).map_err(|err| format!("before listing: {err}"))?;
    validate_listing(after).map_err(|err| format!("after listing: {err}"))?;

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
        compile_diffs: Vec::new(),
        name_diffs: Vec::new(),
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

        for &stage_num in b_stages.keys() {
            if !a_stages.contains_key(&stage_num) {
                cmp.stages_removed.push((label.to_string(), stage_num));
            }
        }
        for &stage_num in a_stages.keys() {
            if !b_stages.contains_key(&stage_num) {
                cmp.stages_added.push((label.to_string(), stage_num));
            }
        }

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
            for (what, b_value, a_value) in [
                (
                    "simulations",
                    &b_stage.simulations_sha256,
                    &a_stage.simulations_sha256,
                ),
                ("index", &b_stage.compiled_sha256, &a_stage.compiled_sha256),
                ("state", &b_stage.state_sha256, &a_stage.state_sha256),
            ] {
                if b_value == a_value {
                    continue;
                }
                let said =
                    format!("{label} stage_{stage_num}: its {what} {b_value:?} -> {a_value:?}");
                // Files of simulations that are one with their names cleared
                // differ only in what no compile program reads.
                if what == "simulations" && only_names_differ(b_stage, a_stage) {
                    cmp.name_diffs.push(said);
                } else {
                    cmp.compile_diffs.push(said);
                }
            }
            let b_plots: BTreeMap<&str, &str> = b_stage
                .plots
                .iter()
                .map(|r| (r.name.as_str(), r.sha256.as_str()))
                .collect();
            let a_plots: BTreeMap<&str, &str> = a_stage
                .plots
                .iter()
                .map(|r| (r.name.as_str(), r.sha256.as_str()))
                .collect();
            if b_plots != a_plots {
                let names: BTreeSet<&str> = b_plots.keys().chain(a_plots.keys()).copied().collect();
                for name in names {
                    if b_plots.get(name) != a_plots.get(name) {
                        cmp.compile_diffs.push(format!(
                            "{label} stage_{stage_num}: the plot marker {name} {} -> {}",
                            if b_plots.contains_key(name) {
                                "present"
                            } else {
                                "absent"
                            },
                            if a_plots.contains_key(name) {
                                "present"
                            } else {
                                "absent"
                            }
                        ));
                    }
                }
            }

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
