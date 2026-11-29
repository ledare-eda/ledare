// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Lists and compares simulation pools' merged plans and solver requests, for
//! the solver gate (docs/simulations.md, "Measuring a pool").
//!
//! For each selected pool, the listing decodes every stage's merged
//! `stage_<n>.binpb` (`ledare.spec.Preparation`), writes `Preparation.identity`
//! on its own line apart from the SHA-256 of the decoded plan without its
//! identity, and hashes every file in `requests_<n>` and
//! `mismatch_requests_<n>` named by that merged plan. It never scans a
//! directory in `bazel-bin`, so stale files left by earlier builds cannot enter
//! the listing.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write as _};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use buffa::{DecodeOptions, EnumValue, Enumeration, Message};
use gate_rust_proto::ledare::spec::gate::{Pool, PoolKind, PoolListing, RequestDigest, Stage};
use preparation_rust_proto::ledare::spec::Preparation;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub mod cli;

#[cfg(test)]
mod tests;

/// The default target scope queried when no patterns (or only exclusions) are
/// given: every spec check's and sign-off pool of `//blocks/...`, `//ledare/...`
/// and `//framework_tests/...`.
pub const DEFAULT_SCOPE: &str = "//blocks/... + //ledare/... + //framework_tests/...";

/// Bazel `kind(...)` pattern matching all four simulation pool rule kinds in
/// `ledare/spec/simulation.bzl`, never matching by target name.
pub const POOL_RULE_KIND: &str = "^(spec|symmetry|electromigration|channel)_simulations rule$";

/// Bazel `--remote_download_regex` pattern matching every pool's merged stage
/// plans (`stage_<n>.binpb`) and request directories (`requests_<n>` and
/// `mismatch_requests_<n>`), while leaving waveform result blobs undownloaded.
pub const DOWNLOAD_REGEX: &str = r".*/(stage_[0-9]+\.binpb|(mismatch_)?requests_[0-9]+(/.*)?)$";

/// Builds the `bazel query` expression for `patterns`: all simulation pools by
/// rule kind in the selected scope, minus negative analysis-test targets held
/// under `fails_to_build_test`.
pub fn query_expression(patterns: &[String]) -> String {
    let scope = scope_expression(patterns);
    format!(
        r#"kind("{POOL_RULE_KIND}", ({scope})) - deps(kind("fails_to_build_test rule", ({scope})), 1)"#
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
/// `docs/proposals/measurement_api.md`) cannot pass a sign-off pool's identity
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

/// Parses `stage_<n>.binpb` and returns `n`, rejecting anything else.
fn parse_stage_filename(filename: &str) -> Option<u32> {
    let middle = filename.strip_prefix("stage_")?.strip_suffix(".binpb")?;
    if middle.is_empty() || !middle.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if middle.len() > 1 && middle.starts_with('0') {
        return None;
    }
    middle.parse().ok()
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

#[derive(Default)]
struct NamedSet {
    child_sets: Vec<String>,
    stage_files: Vec<(String, String)>,
}

struct CompletedTarget {
    success: bool,
    default_file_sets: Vec<String>,
}

/// Reads Bazel's `--build_event_json_file` line by line and locates each
/// built pool's output directory and final stage index from its `default`
/// output group's `stage_<N>.binpb`.
pub fn parse_build_events(
    events_path: &Path,
    targets: &[String],
) -> Result<BTreeMap<String, PoolLocation>, String> {
    let wanted: HashSet<&str> = targets.iter().map(|t| normalize_label(t)).collect();
    let file = File::open(events_path)
        .map_err(|err| format!("can't open build events {}: {err}", events_path.display()))?;
    let reader = BufReader::new(file);

    let mut named_sets: HashMap<String, NamedSet> = HashMap::new();
    let mut completed: HashMap<String, CompletedTarget> = HashMap::new();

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
                    let basename = name.rsplit('/').next().unwrap_or(name);
                    if parse_stage_filename(basename).is_some()
                        && let Some(uri) = file_val.get("uri").and_then(Value::as_str)
                    {
                        entry.stage_files.push((name.to_string(), uri.to_string()));
                    }
                }
            }
            named_sets.insert(set_id.to_string(), entry);
        }
        if let Some(tc) = id.get("targetCompleted").and_then(Value::as_object) {
            // Skip aspect completions (ty, pdk_names, quantity_dimensions, etc.).
            if tc
                .get("aspect")
                .and_then(Value::as_str)
                .is_some_and(|a| !a.is_empty())
            {
                continue;
            }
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
    for raw_target in targets {
        let target = normalize_label(raw_target);
        let Some(done) = completed.get(target) else {
            return Err(format!("{target}: no completion event in build events"));
        };
        if !done.success {
            return Err(format!("{target}: did not build successfully"));
        }
        let prefix = pool_output_prefix(target)?;
        let mut pending: Vec<&str> = done.default_file_sets.iter().map(String::as_str).collect();
        let mut visited: HashSet<&str> = HashSet::new();
        let mut matched: BTreeMap<u32, PathBuf> = BTreeMap::new();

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

    Ok(locations)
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

/// Computes the exact sorted file names written to `requests_<n>` and
/// `mismatch_requests_<n>` for the stage whose merged plan is `current`, given
/// the prior stage's merged plan `previous` (`None` for stage 0).
///
/// Mirrors `ledare/spec/merge/lib.rs::merge`: every digest newly added to
/// `seen_requests` / `seen_mismatch_requests` in this stage was emitted either
/// as a solo `<digest>.binpb` or as part of a new `CombinedSession` entry
/// appended to `combined`, written under `<combined.digest>.binpb`.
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

/// Decodes a binary `Preparation` plan from `path`, refusing unknown fields.
fn decode_plan(path: &Path) -> Result<Preparation, String> {
    let bytes = fs::read(path).map_err(|err| format!("can't read {}: {err}", path.display()))?;
    let plan: Preparation = DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&bytes)
        .map_err(|err| format!("can't decode {}: {err}", path.display()))?;
    let unknown = unknown_field_count(&plan);
    if unknown > 0 {
        return Err(format!(
            "{}: contains {unknown} unknown protobuf field(s)",
            path.display()
        ));
    }
    Ok(plan)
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
/// (`ledare.spec.gate.PoolListing`). Each stage's `identity` and `plan_sha256`
/// appear on their own lines, followed by sorted `requests` and
/// `mismatch_requests`.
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
    pub identity_changes: Vec<IdentityChange>,
}

impl Comparison {
    /// Whether the comparison passes the solver gate: no pool, kind, stage,
    /// request, or non-identity plan differences, and every pool-wide identity
    /// change is permitted by the caller's `--allow-identity-changes` scope.
    pub fn passed(&self) -> bool {
        self.pools_removed.is_empty()
            && self.pools_added.is_empty()
            && self.kind_diffs.is_empty()
            && self.stages_removed.is_empty()
            && self.stages_added.is_empty()
            && self.request_diffs.is_empty()
            && self.plan_diffs.is_empty()
            && self.identity_changes.iter().all(|change| change.allowed)
    }

    /// Renders a human-readable comparison report, with each pool's identity
    /// change on its own line apart from request and plan differences.
    pub fn format_report(&self) -> String {
        let mut out = String::new();
        if self.pools_removed.is_empty()
            && self.pools_added.is_empty()
            && self.kind_diffs.is_empty()
            && self.stages_removed.is_empty()
            && self.stages_added.is_empty()
            && self.request_diffs.is_empty()
            && self.plan_diffs.is_empty()
            && self.identity_changes.is_empty()
        {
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
        let _ = writeln!(
            out,
            "Summary: {pool_diffs} pool, {} kind, {stage_diffs} stage, {} request, {} plan, {} identity difference(s){id_note}.",
            self.kind_diffs.len(),
            self.request_diffs.len(),
            self.plan_diffs.len(),
            self.identity_changes.len()
        );
        out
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
        identity_changes: Vec::new(),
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

            if b_stage.plan_sha256 != a_stage.plan_sha256 {
                cmp.plan_diffs.push(PlanDiff {
                    pool: label.to_string(),
                    stage: stage_num,
                    before: b_stage.plan_sha256.clone(),
                    after: a_stage.plan_sha256.clone(),
                });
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
