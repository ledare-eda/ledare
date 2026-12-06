// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use buffa::{EnumValue, Message, MessageField};
use calibration_rust_proto::ledare::calibration_batch::Difference;
use calibration_rust_proto::ledare::calibration_plan::{
    Calibration as CalibrationUnit, TerminalCurrents, TerminalVoltages,
};
use calibration_rust_proto::ledare::{CalibrationBatch, CalibrationPlan, CalibrationState};
use circuit_rust_proto::ledare::Package;
use gate_rust_proto::ledare::spec::gate::{
    ExecutionLog, MismatchMember, Pool, PoolKind, PoolListing, RequestDigest, SimulateAction, Stage,
};
use lowered_proto::ledare::toolbox::ngspice::{
    LoweredOutput as ProstOutput, LoweredRequest as ProstSessionRequest,
};
use preparation_rust_proto::ledare::spec::{
    CombinedSession, Preparation, PreparedInvocation, PreparedSession, StressedModule,
    StressedSession, WorkflowState,
};
use prost::Message as ProstMessage;
use session_buffa_proto::ledare::sim::{
    Output as BuffaOutput, SessionRequest as BuffaSessionRequest,
};

use crate::cli::{Action, Context, DEFAULT_TIMEOUT_SECS, MAX_TIMEOUT_SECS, execute, parse_args};
use crate::{
    AllowDealtMismatch, AllowIdentityChanges, BepFile, BoundPlanDiff, CALIBRATION_STATE,
    DEFAULT_SCOPE, DOWNLOAD_REGEX, EXCLUDE_TAG, IdentityChange, PairingPoolArtifacts, PlanDiff,
    PoolKindDiff, PoolLocation, RequestChange, RequestDiff, UNLISTED_ASPECT,
    UNLISTED_MARKER_FILENAME, UNLISTED_OUTPUT_GROUP, analyze_mismatch_member, compare_listings,
    decode_listing_binpb, file_uri_to_path, format_listing, inspect_pool, inspect_pool_pairing,
    load_listing, normalize_label, normalize_request_arg_path, parse_build_events,
    parse_build_events_pairing, parse_execution_log, parse_listing, parse_query_label_kind,
    plan_without_bound_identity_sha256, plan_without_identity_sha256, pool_output_prefix,
    query_expression, sha256_hex, stage_request_names, stage_results_query_expression,
    unmerge_and_authenticate_combined_mismatch, validate_listing,
};

pub(crate) struct TestDir(PathBuf);

impl TestDir {
    pub(crate) fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let base = std::env::var_os("TEST_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let pid = std::process::id();
        for _ in 0..100 {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = base.join(format!("pool-gate-{tag}-{pid}-{n}"));
            if fs::create_dir_all(&dir).is_ok() {
                return Self(dir);
            }
        }
        panic!("could not create temporary test directory");
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn write_plan(path: &Path, plan: &Preparation) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, plan.encode_to_vec()).unwrap();
}

pub(crate) fn write_bytes(path: &Path, data: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, data).unwrap();
}

fn write_executable(path: &Path, content: &str) {
    fs::write(path, content).unwrap();
    let mut perms = fs::metadata(path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).unwrap();
}

fn sample_plan(
    identity: &str,
    seen_requests: &[&str],
    seen_mismatch_requests: &[&str],
    combined: Vec<CombinedSession>,
    invocations: Vec<PreparedInvocation>,
) -> Preparation {
    Preparation {
        identity: identity.to_string(),
        invocations,
        seen_requests: seen_requests.iter().map(|s| (*s).to_string()).collect(),
        seen_mismatch_requests: seen_mismatch_requests
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        combined,
        ..Default::default()
    }
}

fn combined_session(digest: &str, members: &[&str], mismatch_models: bool) -> CombinedSession {
    CombinedSession {
        digest: digest.to_string(),
        members: members.iter().map(|s| (*s).to_string()).collect(),
        mismatch_models,
        ..Default::default()
    }
}

fn sample_invocation(id: &str, digest: &str, complete: bool) -> PreparedInvocation {
    PreparedInvocation {
        id: id.to_string(),
        state: MessageField::some(WorkflowState {
            type_name: "operating_point".to_string(),
            payload: b"state".to_vec(),
            ..Default::default()
        }),
        complete,
        sessions: vec![PreparedSession {
            digest: digest.to_string(),
            commands: vec!["op".to_string()],
            ..Default::default()
        }],
        stages: 1,
        ..Default::default()
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

fn os_strings(items: &[&str]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

fn allow_scopes(scopes: &[&str]) -> AllowIdentityChanges {
    let mut allow = AllowIdentityChanges::none();
    for scope in scopes {
        allow.add_scopes(scope).unwrap();
    }
    allow
}

#[test]
fn query_expression_handles_default_narrowing_and_exclusions() {
    let default = query_expression(&[]);
    assert!(default.contains(DEFAULT_SCOPE));
    assert!(default.contains("^(spec|symmetry|electromigration|channel)_simulations rule$"));
    assert!(default.contains(r#"deps(kind("fails_to_build_test rule""#));
    assert!(default.contains(&format!(r#"attr(tags, "(^|\[|, ){EXCLUDE_TAG}(\]|,|$)""#)));

    let narrowed = query_expression(&strings(&["//blocks/ota/...", "//blocks/strongarm/..."]));
    assert_eq!(
        narrowed,
        r#"kind("^(spec|symmetry|electromigration|channel)_simulations rule$", (//blocks/ota/... + //blocks/strongarm/...)) - deps(kind("fails_to_build_test rule", (//blocks/ota/... + //blocks/strongarm/...)), 1) - attr(tags, "(^|\[|, )no-pool-gate(\]|,|$)", filter("^(@@)?//ledare/tests/", (//blocks/ota/... + //blocks/strongarm/...)))"#
    );
    // The tag excludes only fixtures under //ledare/tests/: elsewhere the
    // pool stays in the query, where the gate's aspect refuses the tag.
    assert!(default.contains(r#"filter("^(@@)?//ledare/tests/", "#));

    let excluded = query_expression(&strings(&["-//ledare/..."]));
    assert!(excluded.contains(&format!("({DEFAULT_SCOPE} - //ledare/...)")));

    let mixed = query_expression(&strings(&[
        "//blocks/...",
        "-//blocks/ota/...",
        "//blocks/ota:ota_sky130A_simulations",
    ]));
    assert!(
        mixed.contains("(//blocks/... - //blocks/ota/... + //blocks/ota:ota_sky130A_simulations)")
    );
}

#[test]
fn parse_query_label_kind_maps_all_four_rule_kinds_and_rejects_bad_lines() {
    let stdout = "\
spec_simulations rule @@//blocks/ota:ota_sky130A_simulations
symmetry_simulations rule //blocks/ota:ota_sky130A_symmetry_simulations
electromigration_simulations rule @//blocks/ota:ota_sky130A_electromigration_simulations
channel_simulations rule //blocks/ota:ota_sky130A_hot_carriers_simulations
";
    let parsed = parse_query_label_kind(stdout).unwrap();
    assert_eq!(parsed.len(), 4);
    assert_eq!(
        parsed["//blocks/ota:ota_sky130A_simulations"],
        PoolKind::SPEC_SIMULATIONS
    );
    assert_eq!(
        parsed["//blocks/ota:ota_sky130A_symmetry_simulations"],
        PoolKind::SYMMETRY_SIMULATIONS
    );
    assert_eq!(
        parsed["//blocks/ota:ota_sky130A_electromigration_simulations"],
        PoolKind::ELECTROMIGRATION_SIMULATIONS
    );
    assert_eq!(
        parsed["//blocks/ota:ota_sky130A_hot_carriers_simulations"],
        PoolKind::CHANNEL_SIMULATIONS
    );

    assert!(
        parse_query_label_kind("py_binary rule //a:b")
            .unwrap_err()
            .contains("unexpected rule kind")
    );
    assert!(
        parse_query_label_kind("//a:b")
            .unwrap_err()
            .contains("expected '<rule> rule <label>'")
    );
    assert!(
        parse_query_label_kind("spec_simulations rule //a:p\nsymmetry_simulations rule //a:p\n")
            .unwrap_err()
            .contains("conflicting kinds")
    );
}

#[test]
fn allow_identity_changes_scopes_spec_and_signoff_apart() {
    let none = AllowIdentityChanges::none();
    assert!(none.is_empty());
    assert!(!none.allows(PoolKind::SPEC_SIMULATIONS));
    assert!(!none.allows(PoolKind::SYMMETRY_SIMULATIONS));

    let spec = allow_scopes(&["spec"]);
    assert!(spec.allows(PoolKind::SPEC_SIMULATIONS));
    assert!(!spec.allows(PoolKind::SYMMETRY_SIMULATIONS));
    assert!(!spec.allows(PoolKind::ELECTROMIGRATION_SIMULATIONS));
    assert!(!spec.allows(PoolKind::CHANNEL_SIMULATIONS));

    let signoff = allow_scopes(&["signoff"]);
    assert!(!signoff.allows(PoolKind::SPEC_SIMULATIONS));
    assert!(signoff.allows(PoolKind::SYMMETRY_SIMULATIONS));
    assert!(signoff.allows(PoolKind::ELECTROMIGRATION_SIMULATIONS));
    assert!(signoff.allows(PoolKind::CHANNEL_SIMULATIONS));

    let one = allow_scopes(&["symmetry_simulations,channel_simulations"]);
    assert!(one.allows(PoolKind::SYMMETRY_SIMULATIONS));
    assert!(one.allows(PoolKind::CHANNEL_SIMULATIONS));
    assert!(!one.allows(PoolKind::ELECTROMIGRATION_SIMULATIONS));
    assert!(!one.allows(PoolKind::SPEC_SIMULATIONS));

    assert!(AllowIdentityChanges::none().add_scopes("").is_err());
    assert!(AllowIdentityChanges::none().add_scopes("all").is_err());
    assert!(AllowIdentityChanges::none().add_scopes("spec,").is_err());
}

#[test]
fn label_normalization_and_output_prefix() {
    assert_eq!(normalize_label("@@//blocks/ota:p"), "//blocks/ota:p");
    assert_eq!(normalize_label("@//blocks/ota:p"), "//blocks/ota:p");
    assert_eq!(normalize_label("//blocks/ota:p"), "//blocks/ota:p");
    assert_eq!(normalize_label("@other//a:b"), "@other//a:b");

    assert_eq!(
        pool_output_prefix("@@//blocks/ota:ota_sky130A_simulations").unwrap(),
        "blocks/ota/ota_sky130A_simulations/"
    );
    assert_eq!(pool_output_prefix("//:root_pool").unwrap(), "root_pool/");
    assert!(pool_output_prefix("blocks/ota:p").is_err());
    assert!(pool_output_prefix("//blocks/ota").is_err());
    assert!(pool_output_prefix("//blocks/ota:").is_err());
}

#[test]
fn file_uri_decoding() {
    assert_eq!(
        file_uri_to_path("file:///tmp/bazel-bin/blocks/ota/stage_1.binpb"),
        Some(PathBuf::from("/tmp/bazel-bin/blocks/ota/stage_1.binpb"))
    );
    assert_eq!(
        file_uri_to_path("file://localhost/tmp/with%20space/a%25b.binpb?q=1#frag"),
        Some(PathBuf::from("/tmp/with space/a%b.binpb"))
    );
    assert_eq!(file_uri_to_path("bytestream://remote/cas/123"), None);
}

#[test]
fn parse_build_events_resolves_nested_sets_and_skips_aspects() {
    let dir = TestDir::new("bep");
    let bep_path = dir.path().join("events.json");
    let bep = [
        // Child file set holding the real stage manifest plus unrelated files.
        r#"{"id":{"namedSet":{"id":"1"}},"namedSetOfFiles":{"files":[{"name":"blocks/ota/ota_simulations/stage_2.binpb","uri":"file:///out/blocks/ota/ota_simulations/stage_2.binpb"},{"name":"blocks/ota/ota_simulations/sub/stage_0.binpb","uri":"file:///out/blocks/ota/ota_simulations/sub/stage_0.binpb"},{"name":"blocks/ota/ota_simulations/stage_01.binpb","uri":"file:///out/blocks/ota/ota_simulations/stage_01.binpb"},{"name":"blocks/ota/ota_simulations/results_0","uri":"file:///out/blocks/ota/ota_simulations/results_0"}]}}"#,
        // Parent set referencing set 1 (and testing deduplication).
        r#"{"id":{"namedSet":{"id":"2"}},"namedSetOfFiles":{"fileSets":[{"id":"1"},{"id":"1"}]}}"#,
        // A different output group's set that must be ignored.
        r#"{"id":{"namedSet":{"id":"3"}},"namedSetOfFiles":{"files":[{"name":"blocks/ota/ota_simulations/stage_99.binpb","uri":"file:///out/blocks/ota/ota_simulations/stage_99.binpb"}]}}"#,
        // Aspect completion for the same target must be skipped.
        r#"{"id":{"targetCompleted":{"label":"@@//blocks/ota:ota_simulations","aspect":"//third_party/python:typecheck.bzl%ty_aspect"}},"completed":{"success":false}}"#,
        // Real target completion with canonical @@// label.
        r#"{"id":{"targetCompleted":{"label":"@@//blocks/ota:ota_simulations"}},"completed":{"success":true,"outputGroup":[{"name":"_validation","fileSets":[{"id":"3"}]},{"name":"default","fileSets":[{"id":"2"}]}]}}"#,
    ]
    .join("\n");
    fs::write(&bep_path, bep).unwrap();

    let bep = parse_build_events(&bep_path, &strings(&["//blocks/ota:ota_simulations"])).unwrap();
    assert!(bep.skipped_unlisted.is_empty());
    assert_eq!(bep.pools.len(), 1);
    assert_eq!(
        bep.pools["//blocks/ota:ota_simulations"],
        PoolLocation {
            dir: PathBuf::from("/out/blocks/ota/ota_simulations"),
            final_stage: 2,
        }
    );
}

#[test]
fn parse_build_events_rejects_missing_failed_and_remote_outputs() {
    let dir = TestDir::new("bep-err");

    // Failed target.
    let failed = dir.path().join("failed.json");
    fs::write(
        &failed,
        r#"{"id":{"targetCompleted":{"label":"//a:p"}},"completed":{"success":false}}"#,
    )
    .unwrap();
    let err = parse_build_events(&failed, &strings(&["//a:p"])).unwrap_err();
    assert!(err.contains("did not build successfully"), "{err}");

    // Missing completion.
    let err = parse_build_events(&failed, &strings(&["//a:other"])).unwrap_err();
    assert!(err.contains("no completion event"), "{err}");

    // Non-file URI (e.g. undownloaded remote output).
    let remote = dir.path().join("remote.json");
    fs::write(
        &remote,
        [
            r#"{"id":{"namedSet":{"id":"0"}},"namedSetOfFiles":{"files":[{"name":"a/p/stage_0.binpb","uri":"bytestream://cas/deadbeef"}]}}"#,
            r#"{"id":{"targetCompleted":{"label":"//a:p"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"0"}]}]}}"#,
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events(&remote, &strings(&["//a:p"])).unwrap_err();
    assert!(err.contains("not a local file output"), "{err}");

    // Two stage files in default outputs.
    let two = dir.path().join("two.json");
    fs::write(
        &two,
        [
            r#"{"id":{"namedSet":{"id":"0"}},"namedSetOfFiles":{"files":[{"name":"a/p/stage_0.binpb","uri":"file:///out/a/p/stage_0.binpb"},{"name":"a/p/stage_1.binpb","uri":"file:///out/a/p/stage_1.binpb"}]}}"#,
            r#"{"id":{"targetCompleted":{"label":"//a:p"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"0"}]}]}}"#,
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events(&two, &strings(&["//a:p"])).unwrap_err();
    assert!(err.contains("expected one stage_<N>.binpb"), "{err}");
}

#[test]
fn plan_digest_ignores_only_identity() {
    let p1 = sample_plan(
        "identity-a",
        &["r1"],
        &[],
        vec![],
        vec![sample_invocation("t/0/m/0", "r1", false)],
    );
    let mut p2 = p1.clone();
    p2.identity = "identity-b".to_string();
    assert_eq!(
        plan_without_identity_sha256(&p1),
        plan_without_identity_sha256(&p2)
    );

    let mut p3 = p1.clone();
    p3.invocations[0].complete = true;
    assert_ne!(
        plan_without_identity_sha256(&p1),
        plan_without_identity_sha256(&p3)
    );
}

#[test]
fn stage_request_names_tracks_solo_and_combined_across_stages() {
    let s0 = sample_plan(
        "id-1",
        &["solo_a", "m1", "m2"],
        &["mm_solo", "mm1", "mm2"],
        vec![
            combined_session("comb_norm", &["m1", "m2"], false),
            combined_session("comb_mm", &["mm1", "mm2"], true),
        ],
        vec![],
    );
    let (norm0, mm0) = stage_request_names(None, &s0).unwrap();
    assert_eq!(
        norm0,
        BTreeSet::from(["comb_norm.binpb".to_string(), "solo_a.binpb".to_string()])
    );
    assert_eq!(
        mm0,
        BTreeSet::from(["comb_mm.binpb".to_string(), "mm_solo.binpb".to_string()])
    );

    let s1 = sample_plan(
        "id-1",
        &["solo_a", "m1", "m2", "stage1_solo"],
        &["mm_solo", "mm1", "mm2"],
        s0.combined.clone(),
        vec![],
    );
    let (norm1, mm1) = stage_request_names(Some(&s0), &s1).unwrap();
    assert_eq!(norm1, BTreeSet::from(["stage1_solo.binpb".to_string()]));
    assert!(mm1.is_empty());

    // Final stage adds nothing.
    let (norm2, mm2) = stage_request_names(Some(&s1), &s1).unwrap();
    assert!(norm2.is_empty());
    assert!(mm2.is_empty());
}

#[test]
fn stage_request_names_rejects_inconsistent_plans() {
    let s0 = sample_plan(
        "id-1",
        &["a", "b"],
        &["m"],
        vec![combined_session("c0", &["a", "b"], false)],
        vec![],
    );

    // Shrinking seen_requests.
    let shrunk = sample_plan("id-1", &["a"], &["m"], s0.combined.clone(), vec![]);
    assert!(
        stage_request_names(Some(&s0), &shrunk)
            .unwrap_err()
            .contains("seen_requests shrank")
    );

    // Shrinking seen_mismatch_requests.
    let shrunk_mm = sample_plan("id-1", &["a", "b"], &[], s0.combined.clone(), vec![]);
    assert!(
        stage_request_names(Some(&s0), &shrunk_mm)
            .unwrap_err()
            .contains("seen_mismatch_requests shrank")
    );

    // Broken combined prefix.
    let bad_prefix = sample_plan(
        "id-1",
        &["a", "b"],
        &["m"],
        vec![combined_session("other", &["a", "b"], false)],
        vec![],
    );
    assert!(
        stage_request_names(Some(&s0), &bad_prefix)
            .unwrap_err()
            .contains("previous stage's prefix")
    );

    // Combined with fewer than 2 members.
    let too_small = sample_plan(
        "id-1",
        &["a"],
        &[],
        vec![combined_session("c", &["a"], false)],
        vec![],
    );
    assert!(
        stage_request_names(None, &too_small)
            .unwrap_err()
            .contains("at least 2")
    );

    // Combined naming an already-seen member from stage 0.
    let reused = sample_plan(
        "id-1",
        &["a", "b", "c"],
        &["m"],
        vec![
            combined_session("c0", &["a", "b"], false),
            combined_session("c1", &["a", "c"], false),
        ],
        vec![],
    );
    assert!(
        stage_request_names(Some(&s0), &reused)
            .unwrap_err()
            .contains("not fresh")
    );

    // Double coverage in one stage.
    let double = sample_plan(
        "id-1",
        &["a", "b", "c"],
        &[],
        vec![
            combined_session("c0", &["a", "b"], false),
            combined_session("c1", &["b", "c"], false),
        ],
        vec![],
    );
    assert!(
        stage_request_names(None, &double)
            .unwrap_err()
            .contains("two combined sessions")
    );
}

#[test]
fn inspect_pool_follows_stage_plans_and_ignores_stale_files() {
    let dir = TestDir::new("inspect");
    let pool_dir = dir.path().join("ota_simulations");

    let s0 = sample_plan(
        "pool-id-0",
        &["r_solo", "r_m1", "r_m2"],
        &["mm_solo"],
        vec![combined_session("r_comb", &["r_m1", "r_m2"], false)],
        vec![sample_invocation("t/0/m/0", "r_solo", false)],
    );
    let s1 = sample_plan(
        "pool-id-0",
        &["r_solo", "r_m1", "r_m2"],
        &["mm_solo"],
        s0.combined.clone(),
        vec![sample_invocation("t/0/m/0", "r_solo", true)],
    );

    write_plan(&pool_dir.join("stage_0.binpb"), &s0);
    write_plan(&pool_dir.join("stage_1.binpb"), &s1);
    write_bytes(&pool_dir.join("requests_0/r_solo.binpb"), b"solo bytes");
    write_bytes(&pool_dir.join("requests_0/r_comb.binpb"), b"combined bytes");
    write_bytes(
        &pool_dir.join("mismatch_requests_0/mm_solo.binpb"),
        b"mismatch bytes",
    );

    // Stale files left by an earlier build must never enter the listing.
    write_bytes(
        &pool_dir.join("requests_0/stale_leftover.binpb"),
        b"stale normal",
    );
    write_bytes(
        &pool_dir.join("mismatch_requests_0/stale_mm.binpb"),
        b"stale mismatch",
    );
    write_bytes(&pool_dir.join("requests_1/stale_s1.binpb"), b"stale s1");
    write_bytes(&pool_dir.join("stage_99.binpb"), b"corrupt stale stage");

    let pool = inspect_pool(
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        &pool_dir,
        1,
    )
    .unwrap();
    assert_eq!(pool.label, "//blocks/ota:ota_simulations");
    assert_eq!(pool.kind, EnumValue::from(PoolKind::SPEC_SIMULATIONS));
    assert_eq!(pool.stages.len(), 2);

    assert_eq!(pool.stages[0].stage, Some(0));
    assert_eq!(pool.stages[0].identity, "pool-id-0");
    assert_eq!(
        pool.stages[0].plan_sha256,
        plan_without_identity_sha256(&s0)
    );
    assert_eq!(
        pool.stages[0].requests,
        vec![
            RequestDigest {
                name: "r_comb.binpb".to_string(),
                sha256: sha256_hex(b"combined bytes"),
                ..Default::default()
            },
            RequestDigest {
                name: "r_solo.binpb".to_string(),
                sha256: sha256_hex(b"solo bytes"),
                ..Default::default()
            },
        ]
    );
    assert_eq!(
        pool.stages[0].mismatch_requests,
        vec![RequestDigest {
            name: "mm_solo.binpb".to_string(),
            sha256: sha256_hex(b"mismatch bytes"),
            ..Default::default()
        }]
    );

    assert_eq!(pool.stages[1].stage, Some(1));
    assert_eq!(pool.stages[1].identity, "pool-id-0");
    assert_eq!(
        pool.stages[1].plan_sha256,
        plan_without_identity_sha256(&s1)
    );
    assert!(pool.stages[1].requests.is_empty());
    assert!(pool.stages[1].mismatch_requests.is_empty());
}

#[test]
fn inspect_pool_rejects_missing_request_and_unknown_proto_fields() {
    let dir = TestDir::new("inspect-err");
    let pool_dir = dir.path().join("p");

    let s0 = sample_plan("id", &["missing"], &[], vec![], vec![]);
    write_plan(&pool_dir.join("stage_0.binpb"), &s0);
    let err = inspect_pool("//a:p", PoolKind::SPEC_SIMULATIONS, &pool_dir, 0).unwrap_err();
    assert!(err.contains("missing.binpb"), "{err}");

    // Append an unknown protobuf field (field 99, wire type 0 = varint, value 1)
    // to a valid Preparation.
    let mut with_unknown = sample_plan("id", &[], &[], vec![], vec![]).encode_to_vec();
    with_unknown.extend_from_slice(&[0x98, 0x06, 0x01]);
    write_bytes(&pool_dir.join("stage_0.binpb"), &with_unknown);
    let err = inspect_pool("//a:p", PoolKind::SPEC_SIMULATIONS, &pool_dir, 0).unwrap_err();
    assert!(err.contains("unknown protobuf field"), "{err}");

    // Unknown field inside a nested PreparedInvocation.
    let mut inv_bytes = sample_invocation("i", "d", true).encode_to_vec();
    inv_bytes.extend_from_slice(&[0x98, 0x06, 0x01]);
    let mut outer = Vec::new();
    outer.push(0x12);
    outer.push(u8::try_from(inv_bytes.len()).unwrap());
    outer.extend_from_slice(&inv_bytes);
    write_bytes(&pool_dir.join("stage_0.binpb"), &outer);
    let err = inspect_pool("//a:p", PoolKind::SPEC_SIMULATIONS, &pool_dir, 0).unwrap_err();
    assert!(err.contains("unknown protobuf field"), "{err}");
}

#[test]
fn format_and_parse_listing_are_deterministic_sorted_and_round_trip() {
    let unsorted = PoolListing {
        pools: vec![
            Pool {
                label: "//blocks/z:pool".to_string(),
                kind: EnumValue::from(PoolKind::SYMMETRY_SIMULATIONS),
                stages: vec![Stage {
                    stage: Some(0),
                    identity: "id-z\t\"line\"\n\\ctrl\x01".to_string(),
                    plan_sha256: "aaaa".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Pool {
                label: "//blocks/a:pool".to_string(),
                kind: EnumValue::from(PoolKind::SPEC_SIMULATIONS),
                stages: vec![
                    Stage {
                        stage: Some(1),
                        identity: "id-a".to_string(),
                        plan_sha256: "1111".to_string(),
                        ..Default::default()
                    },
                    Stage {
                        stage: Some(0),
                        identity: "id-a".to_string(),
                        plan_sha256: "0000".to_string(),
                        requests: vec![
                            RequestDigest {
                                name: "b.binpb".to_string(),
                                sha256: "hb".to_string(),
                                ..Default::default()
                            },
                            RequestDigest {
                                name: "a.binpb".to_string(),
                                sha256: "ha".to_string(),
                                ..Default::default()
                            },
                        ],
                        mismatch_requests: vec![
                            RequestDigest {
                                name: "mb.binpb".to_string(),
                                sha256: "hmb".to_string(),
                                ..Default::default()
                            },
                            RequestDigest {
                                name: "ma.binpb".to_string(),
                                sha256: "hma".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let text = format_listing(&unsorted);
    assert!(text.starts_with(
        "# proto-file: ledare/spec/gate/gate.proto\n# proto-message: ledare.spec.gate.PoolListing\n"
    ));
    assert!(text.contains("  kind: SPEC_SIMULATIONS\n"));
    assert!(text.contains("  kind: SYMMETRY_SIMULATIONS\n"));
    assert!(text.contains("    identity: \"id-a\"\n    plan_sha256: \"0000\"\n"));

    let parsed = parse_listing(&text).unwrap();
    assert_eq!(parsed.pools[0].label, "//blocks/a:pool");
    assert_eq!(
        parsed.pools[0].kind,
        EnumValue::from(PoolKind::SPEC_SIMULATIONS)
    );
    assert_eq!(parsed.pools[0].stages[0].stage, Some(0));
    assert_eq!(parsed.pools[0].stages[0].requests[0].name, "a.binpb");
    assert_eq!(parsed.pools[0].stages[0].requests[1].name, "b.binpb");
    assert_eq!(
        parsed.pools[0].stages[0].mismatch_requests[0].name,
        "ma.binpb"
    );
    assert_eq!(parsed.pools[0].stages[1].stage, Some(1));
    assert_eq!(parsed.pools[1].label, "//blocks/z:pool");
    assert_eq!(
        parsed.pools[1].kind,
        EnumValue::from(PoolKind::SYMMETRY_SIMULATIONS)
    );
    assert_eq!(
        parsed.pools[1].stages[0].identity,
        "id-z\t\"line\"\n\\ctrl\x01"
    );

    assert_eq!(format_listing(&parsed), text);
}

#[test]
fn parse_listing_accepts_alternative_textproto_syntax_and_rejects_errors() {
    let valid = r#"
# leading comment
pools: {
  label: "//a:p",
  kind: CHANNEL_SIMULATIONS;
  stages: {
    stage: 0;
    identity: "ab" "cd\x21";
    plan_sha256: 'deadbeef';
    requests: { name: "r.binpb", sha256: "1234"; };
  }
}
"#;
    let parsed = parse_listing(valid).unwrap();
    assert_eq!(
        parsed.pools[0].kind,
        EnumValue::from(PoolKind::CHANNEL_SIMULATIONS)
    );
    assert_eq!(parsed.pools[0].stages[0].identity, "abcd!");
    assert_eq!(parsed.pools[0].stages[0].plan_sha256, "deadbeef");

    // Duplicate pool.
    let dup_pool = r#"
pools { label: "//a:p" kind: SPEC_SIMULATIONS stages { stage: 0 plan_sha256: "aa" } }
pools { label: "//a:p" kind: SPEC_SIMULATIONS stages { stage: 0 plan_sha256: "aa" } }
"#;
    assert!(
        parse_listing(dup_pool)
            .unwrap_err()
            .contains("duplicate pool")
    );

    // Missing kind.
    let missing_kind = r#"pools { label: "//a:p" stages { stage: 0 plan_sha256: "aa" } }"#;
    assert!(
        parse_listing(missing_kind)
            .unwrap_err()
            .contains("missing 'kind'")
    );

    // Unspecified kind.
    let unspec_kind = r#"pools { label: "//a:p" kind: POOL_KIND_UNSPECIFIED stages { stage: 0 plan_sha256: "aa" } }"#;
    assert!(
        parse_listing(unspec_kind)
            .unwrap_err()
            .contains("POOL_KIND_UNSPECIFIED")
    );

    // Duplicate stage.
    let dup_stage = r#"
pools {
  label: "//a:p"
  kind: SPEC_SIMULATIONS
  stages { stage: 0 plan_sha256: "aa" }
  stages { stage: 0 plan_sha256: "aa" }
}
"#;
    assert!(
        parse_listing(dup_stage)
            .unwrap_err()
            .contains("duplicate stage")
    );

    // Missing plan_sha256.
    let missing_plan =
        r#"pools { label: "//a:p" kind: SPEC_SIMULATIONS stages { stage: 0 identity: "x" } }"#;
    assert!(
        parse_listing(missing_plan)
            .unwrap_err()
            .contains("missing 'plan_sha256'")
    );

    // Unknown field.
    let unknown = r#"pools { label: "//a:p" kind: SPEC_SIMULATIONS bogus: "x" }"#;
    assert!(
        parse_listing(unknown)
            .unwrap_err()
            .contains("unexpected Pool field")
    );
}

fn listing_of(pools: Vec<Pool>) -> PoolListing {
    PoolListing {
        pools,
        ..Default::default()
    }
}

fn make_pool(label: &str, kind: PoolKind, stages: Vec<Stage>) -> Pool {
    Pool {
        label: label.to_string(),
        kind: EnumValue::from(kind),
        stages,
        ..Default::default()
    }
}

fn make_stage(
    stage: u32,
    identity: &str,
    plan_sha256: &str,
    requests: &[(&str, &str)],
    mismatch_requests: &[(&str, &str)],
) -> Stage {
    Stage {
        stage: Some(stage),
        identity: identity.to_string(),
        plan_sha256: plan_sha256.to_string(),
        requests: requests
            .iter()
            .map(|(n, h)| RequestDigest {
                name: (*n).to_string(),
                sha256: (*h).to_string(),
                ..Default::default()
            })
            .collect(),
        mismatch_requests: mismatch_requests
            .iter()
            .map(|(n, h)| RequestDigest {
                name: (*n).to_string(),
                sha256: (*h).to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn validate_and_compare_refuse_empty_listings_empty_pools_and_stage_identity_drift() {
    let empty = listing_of(vec![]);
    assert!(
        validate_listing(&empty)
            .unwrap_err()
            .contains("contains no pools")
    );
    assert!(
        compare_listings(
            &empty,
            &empty,
            &AllowIdentityChanges::none(),
            &AllowDealtMismatch::none(),
        )
        .unwrap_err()
        .contains("contains no pools")
    );

    let no_stages = listing_of(vec![make_pool(
        "//blocks/ota:p",
        PoolKind::SPEC_SIMULATIONS,
        vec![],
    )]);
    assert!(
        validate_listing(&no_stages)
            .unwrap_err()
            .contains("pool has no stages")
    );
    assert!(
        compare_listings(
            &no_stages,
            &no_stages,
            &AllowIdentityChanges::none(),
            &AllowDealtMismatch::none(),
        )
        .unwrap_err()
        .contains("pool has no stages")
    );

    let valid = listing_of(vec![make_pool(
        "//blocks/ota:p",
        PoolKind::SPEC_SIMULATIONS,
        vec![
            make_stage(0, "id-old", "plan0", &[], &[]),
            make_stage(1, "id-old", "plan1", &[], &[]),
        ],
    )]);

    // Changing only stage_0's identity in a multi-stage pool must be refused,
    // even when --allow-identity-changes=spec is set.
    let single_stage_drift = listing_of(vec![make_pool(
        "//blocks/ota:p",
        PoolKind::SPEC_SIMULATIONS,
        vec![
            make_stage(0, "id-new", "plan0", &[], &[]),
            make_stage(1, "id-old", "plan1", &[], &[]),
        ],
    )]);
    let err = compare_listings(
        &valid,
        &single_stage_drift,
        &allow_scopes(&["spec"]),
        &AllowDealtMismatch::none(),
    )
    .unwrap_err();
    assert!(err.contains("inconsistent identity across stages"), "{err}");
    assert!(err.contains("stage_0"), "{err}");
    assert!(err.contains("stage_1"), "{err}");
}

#[test]
fn compare_listings_scopes_pool_wide_identity_changes_by_pool_kind() {
    let base = listing_of(vec![
        make_pool(
            "//blocks/ota:ota_simulations",
            PoolKind::SPEC_SIMULATIONS,
            vec![
                make_stage(
                    0,
                    "spec-old",
                    "plan0",
                    &[("a.binpb", "h1")],
                    &[("m.binpb", "hm1")],
                ),
                make_stage(1, "spec-old", "plan1", &[], &[]),
            ],
        ),
        make_pool(
            "//blocks/ota:ota_symmetry_simulations",
            PoolKind::SYMMETRY_SIMULATIONS,
            vec![
                make_stage(0, "sym-old", "splan0", &[], &[]),
                make_stage(1, "sym-old", "splan1", &[], &[]),
            ],
        ),
    ]);

    // Identical.
    let same = compare_listings(
        &base,
        &base,
        &AllowIdentityChanges::none(),
        &AllowDealtMismatch::none(),
    )
    .unwrap();
    assert!(same.passed());
    assert_eq!(
        same.format_report(),
        "No differences (2 pools, 4 stages, 2 requests).\n"
    );

    // Spec pool identity changed pool-wide; sign-off pool unchanged.
    let spec_changed = listing_of(vec![
        make_pool(
            "//blocks/ota:ota_simulations",
            PoolKind::SPEC_SIMULATIONS,
            vec![
                make_stage(
                    0,
                    "spec-new",
                    "plan0",
                    &[("a.binpb", "h1")],
                    &[("m.binpb", "hm1")],
                ),
                make_stage(1, "spec-new", "plan1", &[], &[]),
            ],
        ),
        base.pools[1].clone(),
    ]);

    // Strict fails; --allow-identity-changes=signoff fails; --allow-identity-changes=spec passes.
    let strict = compare_listings(
        &base,
        &spec_changed,
        &AllowIdentityChanges::none(),
        &AllowDealtMismatch::none(),
    )
    .unwrap();
    assert!(!strict.passed());
    assert!(strict.format_report().contains(
        "identity changed: //blocks/ota:ota_simulations (spec_simulations): spec-old -> spec-new\n"
    ));

    let wrong_scope = compare_listings(
        &base,
        &spec_changed,
        &allow_scopes(&["signoff"]),
        &AllowDealtMismatch::none(),
    )
    .unwrap();
    assert!(!wrong_scope.passed());

    let right_scope = compare_listings(
        &base,
        &spec_changed,
        &allow_scopes(&["spec"]),
        &AllowDealtMismatch::none(),
    )
    .unwrap();
    assert!(right_scope.passed());
    assert_eq!(
        right_scope.identity_changes,
        vec![IdentityChange {
            pool: "//blocks/ota:ota_simulations".to_string(),
            kind: PoolKind::SPEC_SIMULATIONS,
            before: "spec-old".to_string(),
            after: "spec-new".to_string(),
            allowed: true,
        }]
    );
    let report = right_scope.format_report();
    assert!(report.contains(
        "identity changed (allowed): //blocks/ota:ota_simulations (spec_simulations): spec-old -> spec-new\n"
    ));
    assert!(report.contains("(1 allowed, 0 disallowed)"));

    // Both spec and sign-off identities changed: --allow-identity-changes=spec
    // must still fail because sign-off is disallowed.
    let both_changed = listing_of(vec![
        spec_changed.pools[0].clone(),
        make_pool(
            "//blocks/ota:ota_symmetry_simulations",
            PoolKind::SYMMETRY_SIMULATIONS,
            vec![
                make_stage(0, "sym-new", "splan0", &[], &[]),
                make_stage(1, "sym-new", "splan1", &[], &[]),
            ],
        ),
    ]);
    let spec_only = compare_listings(
        &base,
        &both_changed,
        &allow_scopes(&["spec"]),
        &AllowDealtMismatch::none(),
    )
    .unwrap();
    assert!(!spec_only.passed());
    assert!(
        spec_only
            .format_report()
            .contains("(1 allowed, 1 disallowed)")
    );
}

#[test]
fn compare_listings_reports_pool_kind_stage_request_and_plan_diffs() {
    let base = listing_of(vec![make_pool(
        "//blocks/ota:p",
        PoolKind::SPEC_SIMULATIONS,
        vec![
            make_stage(
                0,
                "id-old",
                "plan0",
                &[("a.binpb", "h1")],
                &[("m.binpb", "hm1")],
            ),
            make_stage(1, "id-old", "plan1", &[], &[]),
        ],
    )]);

    let changed = listing_of(vec![
        make_pool(
            "//blocks/ota:p",
            PoolKind::ELECTROMIGRATION_SIMULATIONS,
            vec![make_stage(
                0,
                "id-new",
                "plan0-changed",
                &[("a.binpb", "h2"), ("b.binpb", "hb")],
                &[],
            )],
        ),
        make_pool(
            "//blocks/new:q",
            PoolKind::CHANNEL_SIMULATIONS,
            vec![make_stage(0, "id-q", "plan-q", &[], &[])],
        ),
    ]);

    let cmp = compare_listings(
        &base,
        &changed,
        &allow_scopes(&["spec", "signoff"]),
        &AllowDealtMismatch::none(),
    )
    .unwrap();
    assert!(!cmp.passed());
    assert_eq!(cmp.pools_added, vec!["//blocks/new:q"]);
    assert_eq!(
        cmp.kind_diffs,
        vec![PoolKindDiff {
            pool: "//blocks/ota:p".to_string(),
            before: PoolKind::SPEC_SIMULATIONS,
            after: PoolKind::ELECTROMIGRATION_SIMULATIONS,
        }]
    );
    assert_eq!(cmp.stages_removed, vec![("//blocks/ota:p".to_string(), 1)]);
    assert_eq!(
        cmp.plan_diffs,
        vec![PlanDiff {
            pool: "//blocks/ota:p".to_string(),
            stage: 0,
            before: "plan0".to_string(),
            after: "plan0-changed".to_string(),
        }]
    );
    assert_eq!(
        cmp.request_diffs,
        vec![
            RequestDiff {
                pool: "//blocks/ota:p".to_string(),
                stage: 0,
                mismatch: false,
                name: "a.binpb".to_string(),
                change: RequestChange::Changed {
                    before: "h1".to_string(),
                    after: "h2".to_string(),
                },
            },
            RequestDiff {
                pool: "//blocks/ota:p".to_string(),
                stage: 0,
                mismatch: false,
                name: "b.binpb".to_string(),
                change: RequestChange::Added {
                    after: "hb".to_string(),
                },
            },
            RequestDiff {
                pool: "//blocks/ota:p".to_string(),
                stage: 0,
                mismatch: true,
                name: "m.binpb".to_string(),
                change: RequestChange::Removed {
                    before: "hm1".to_string(),
                },
            },
        ]
    );
    let report = cmp.format_report();
    assert!(report.contains("pool added: //blocks/new:q\n"));
    assert!(report.contains(
        "pool kind changed: //blocks/ota:p: spec_simulations -> electromigration_simulations\n"
    ));
    assert!(report.contains("stage removed: //blocks/ota:p stage_1\n"));
    assert!(report.contains("request changed: //blocks/ota:p requests_0/a.binpb: h1 -> h2\n"));
    assert!(report.contains("request added: //blocks/ota:p requests_0/b.binpb (hb)\n"));
    assert!(report.contains("request removed: //blocks/ota:p mismatch_requests_0/m.binpb (hm1)\n"));
    assert!(report.contains("plan changed: //blocks/ota:p stage_0: plan0 -> plan0-changed\n"));
    // Kind changed, so identity change is never marked allowed.
    assert!(report.contains(
        "identity changed: //blocks/ota:p (electromigration_simulations): id-old -> id-new\n"
    ));
}

#[test]
fn cli_parse_args_handles_list_compare_timeouts_scopes_and_errors() {
    assert_eq!(
        parse_args(&os_strings(&[
            "list",
            "--output=out.txtpb",
            "//blocks/...",
            "-//blocks/ota/...",
            "--",
            "--jobs=8",
            "--disk_cache=/tmp/c",
        ]))
        .unwrap(),
        Action::List {
            output: PathBuf::from("out.txtpb"),
            pairing: false,
            workspace: None,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            patterns: strings(&["//blocks/...", "-//blocks/ota/..."]),
            bazel_args: os_strings(&["--jobs=8", "--disk_cache=/tmp/c"]),
        }
    );

    assert_eq!(
        parse_args(&os_strings(&[
            "list",
            "--output=out.txtpb",
            "--timeout=120"
        ]))
        .unwrap(),
        Action::List {
            output: PathBuf::from("out.txtpb"),
            pairing: false,
            workspace: None,
            timeout_secs: 120,
            patterns: vec![],
            bazel_args: vec![],
        }
    );

    assert_eq!(
        parse_args(&os_strings(&[
            "compare",
            "--allow-identity-changes=spec",
            "a.txtpb",
            "b.txtpb",
        ]))
        .unwrap(),
        Action::Compare {
            before: PathBuf::from("a.txtpb"),
            after: PathBuf::from("b.txtpb"),
            allow_identity_changes: allow_scopes(&["spec"]),
            allow_dealt_mismatch: AllowDealtMismatch::none(),
        }
    );

    assert_eq!(
        parse_args(&os_strings(&[
            "compare",
            "--allow-identity-changes=spec",
            "--allow-identity-changes=signoff",
            "a.txtpb",
            "b.txtpb",
        ]))
        .unwrap(),
        Action::Compare {
            before: PathBuf::from("a.txtpb"),
            after: PathBuf::from("b.txtpb"),
            allow_identity_changes: allow_scopes(&["spec", "signoff"]),
            allow_dealt_mismatch: AllowDealtMismatch::none(),
        }
    );

    assert_eq!(parse_args(&os_strings(&["--help"])).unwrap(), Action::Help);
    assert!(parse_args(&os_strings(&[])).is_err());
    assert!(parse_args(&os_strings(&["bogus"])).is_err());
    assert!(parse_args(&os_strings(&["list"])).is_err());
    assert!(parse_args(&os_strings(&["list", "--output=a", "--timeout=0"])).is_err());
    assert!(parse_args(&os_strings(&["list", "--output=a", "--timeout=abc"])).is_err());
    // A timeout too long for a deadline is refused, not a panic of overflow.
    let too_long = parse_args(&os_strings(&[
        "list",
        "--output=a",
        "--timeout=18446744073709551615",
    ]));
    assert!(
        matches!(&too_long, Err(msg) if msg.contains("--timeout must be at most")),
        "{too_long:?}"
    );
    assert!(
        parse_args(&os_strings(&[
            "list",
            "--output=a",
            &format!("--timeout={MAX_TIMEOUT_SECS}"),
        ]))
        .is_ok()
    );
    assert!(parse_args(&os_strings(&["list", "--output=a", "--jobs=4"])).is_err());
    assert!(parse_args(&os_strings(&["compare", "only_one"])).is_err());
    // Bare --allow-identity-changes without a scope must be rejected.
    assert!(
        parse_args(&os_strings(&[
            "compare",
            "--allow-identity-changes",
            "a",
            "b"
        ]))
        .is_err()
    );
    assert!(
        parse_args(&os_strings(&[
            "compare",
            "--allow-identity-changes=all",
            "a",
            "b",
        ]))
        .is_err()
    );
}

#[test]
fn cli_end_to_end_list_and_compare_with_fake_bazel() {
    let dir = TestDir::new("cli-e2e");
    let workspace = dir.path().join("ws");
    let workdir = dir.path().join("cwd");
    let out_root = dir.path().join("bazel-bin");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&workdir).unwrap();

    // Populate two pools (one spec, one sign-off) with stale files that must be ignored.
    let pool_a = out_root.join("blocks/ota/ota_simulations");
    let pool_b = out_root.join("blocks/ota/ota_symmetry_simulations");

    let a_s0 = sample_plan(
        "id-ota-1",
        &["req_a"],
        &["mm_a"],
        vec![],
        vec![sample_invocation("t/0/m/0", "req_a", false)],
    );
    let a_s1 = sample_plan(
        "id-ota-1",
        &["req_a"],
        &["mm_a"],
        vec![],
        vec![sample_invocation("t/0/m/0", "req_a", true)],
    );
    write_plan(&pool_a.join("stage_0.binpb"), &a_s0);
    write_plan(&pool_a.join("stage_1.binpb"), &a_s1);
    write_bytes(&pool_a.join("requests_0/req_a.binpb"), b"ota request");
    write_bytes(&pool_a.join("mismatch_requests_0/mm_a.binpb"), b"ota mm");
    write_bytes(&pool_a.join("requests_0/stale.binpb"), b"ignore me");
    write_bytes(&pool_a.join("stage_5.binpb"), b"ignore stage");

    let b_s0 = sample_plan("id-sym-1", &[], &[], vec![], vec![]);
    write_plan(&pool_b.join("stage_0.binpb"), &b_s0);

    let log_file = dir.path().join("bazel.log");
    let fake_bazel = dir.path().join("fake_bazel.sh");
    let script = format!(
        r#"#!/bin/sh
set -eu
echo "$@" >> "{log}"
cmd="$1"
shift
if [ "$cmd" = "query" ]; then
  if [ "$1" != "--output=label_kind" ]; then
    echo "expected --output=label_kind, got $1" >&2
    exit 2
  fi
  printf '%s\n' "symmetry_simulations rule @@//blocks/ota:ota_symmetry_simulations" "spec_simulations rule //blocks/ota:ota_simulations"
  exit 0
fi
if [ "$cmd" = "build" ]; then
  if [ "${{FAKE_FAIL:-0}}" = "1" ]; then
    echo "simulated build failure" >&2
    exit 1
  fi
  bep=""
  tpf=""
  for arg in "$@"; do
    case "$arg" in
      --build_event_json_file=*) bep="${{arg#*=}}" ;;
      --target_pattern_file=*) tpf="${{arg#*=}}" ;;
    esac
  done
  grep -qx "//blocks/ota:ota_simulations" "$tpf"
  grep -qx "//blocks/ota:ota_symmetry_simulations" "$tpf"
  cat > "$bep" <<'EOF'
{{"id":{{"namedSet":{{"id":"1"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/ota_simulations/stage_1.binpb","uri":"file://{out}/blocks/ota/ota_simulations/stage_1.binpb"}}]}}}}{nl}{{"id":{{"namedSet":{{"id":"2"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/ota_symmetry_simulations/stage_0.binpb","uri":"file://{out}/blocks/ota/ota_symmetry_simulations/stage_0.binpb"}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"@@//blocks/ota:ota_simulations"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"1"}}]}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_symmetry_simulations"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"2"}}]}}]}}}}
EOF
  exit 0
fi
exit 9
"#,
        log = log_file.display(),
        out = out_root.display(),
        nl = "\n",
    );
    write_executable(&fake_bazel, &script);

    let ctx = Context {
        workspace: Some(workspace.clone()),
        working_dir: workdir.clone(),
        bazel: fake_bazel.as_os_str().to_os_string(),
        extra_env: &[],
        kill_grace: Duration::from_secs(5),
    };

    // List #1.
    let mut out1 = Vec::new();
    let mut err1 = Vec::new();
    let code = execute(
        &os_strings(&[
            "list",
            "--output=before.txtpb",
            "//blocks/ota/...",
            "--",
            "--jobs=4",
        ]),
        &ctx,
        &mut out1,
        &mut err1,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err1));
    assert!(
        String::from_utf8_lossy(&out1).contains("Listed 2 pool(s) (3 stages, 2 requests)"),
        "{}",
        String::from_utf8_lossy(&out1)
    );
    let logged = fs::read_to_string(&log_file).unwrap();
    assert!(logged.contains("--output=label_kind"));
    assert!(logged.contains("--remote_download_outputs=minimal"));
    assert!(logged.contains("--jobs=4"));
    assert!(logged.contains(&format!("--remote_download_regex={DOWNLOAD_REGEX}")));
    assert!(logged.contains(&format!("--aspects={UNLISTED_ASPECT}")));
    assert!(logged.contains(&format!("--output_groups=+{UNLISTED_OUTPUT_GROUP}")));

    // List #2 against the same outputs, then compare -> identical.
    assert_eq!(
        execute(
            &os_strings(&["list", "--output=same.txtpb", "//blocks/ota/..."]),
            &ctx,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        0
    );
    let mut cmp_out = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&["compare", "before.txtpb", "same.txtpb"]),
            &ctx,
            &mut cmp_out,
            &mut Vec::new(),
        ),
        0
    );
    assert_eq!(
        String::from_utf8_lossy(&cmp_out),
        "No differences (2 pools, 3 stages, 2 requests).\n"
    );

    // Empty listing files must be refused by compare (exit 1).
    write_bytes(&workdir.join("empty.txtpb"), b"");
    let mut empty_err = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&["compare", "empty.txtpb", "empty.txtpb"]),
            &ctx,
            &mut Vec::new(),
            &mut empty_err,
        ),
        1
    );
    assert!(
        String::from_utf8_lossy(&empty_err).contains("contains no pools"),
        "{}",
        String::from_utf8_lossy(&empty_err)
    );

    // Pool with no stages must be refused by compare (exit 1).
    write_bytes(
        &workdir.join("no_stages.txtpb"),
        b"pools { label: \"//a:p\" kind: SPEC_SIMULATIONS }\n",
    );
    let mut ns_err = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&["compare", "no_stages.txtpb", "no_stages.txtpb"]),
            &ctx,
            &mut Vec::new(),
            &mut ns_err,
        ),
        1
    );
    assert!(
        String::from_utf8_lossy(&ns_err).contains("pool has no stages"),
        "{}",
        String::from_utf8_lossy(&ns_err)
    );

    // Change ONLY stage_0's identity in ota_simulations -> must fail even with
    // --allow-identity-changes=spec.
    let mut a_s0_drift = a_s0.clone();
    a_s0_drift.identity = "id-ota-drift".to_string();
    write_plan(&pool_a.join("stage_0.binpb"), &a_s0_drift);
    assert_eq!(
        execute(
            &os_strings(&["list", "--output=drift.txtpb", "//blocks/ota/..."]),
            &ctx,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        0
    );
    let mut drift_err = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&[
                "compare",
                "--allow-identity-changes=spec",
                "before.txtpb",
                "drift.txtpb",
            ]),
            &ctx,
            &mut Vec::new(),
            &mut drift_err,
        ),
        1
    );
    assert!(
        String::from_utf8_lossy(&drift_err).contains("inconsistent identity across stages"),
        "{}",
        String::from_utf8_lossy(&drift_err)
    );

    // Change ota_simulations' identity pool-wide across both stages.
    let mut a_s0_id = a_s0.clone();
    let mut a_s1_id = a_s1.clone();
    a_s0_id.identity = "id-ota-2".to_string();
    a_s1_id.identity = "id-ota-2".to_string();
    write_plan(&pool_a.join("stage_0.binpb"), &a_s0_id);
    write_plan(&pool_a.join("stage_1.binpb"), &a_s1_id);
    assert_eq!(
        execute(
            &os_strings(&["list", "--output=id_changed.txtpb", "//blocks/ota/..."]),
            &ctx,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        0
    );

    // Strict compare fails.
    let mut strict_out = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&["compare", "before.txtpb", "id_changed.txtpb"]),
            &ctx,
            &mut strict_out,
            &mut Vec::new(),
        ),
        1
    );
    assert!(String::from_utf8_lossy(&strict_out).contains(
        "identity changed: //blocks/ota:ota_simulations (spec_simulations): id-ota-1 -> id-ota-2\n"
    ));

    // --allow-identity-changes=signoff still fails on a spec pool.
    assert_eq!(
        execute(
            &os_strings(&[
                "compare",
                "--allow-identity-changes=signoff",
                "before.txtpb",
                "id_changed.txtpb",
            ]),
            &ctx,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        1
    );

    // --allow-identity-changes=spec passes on a spec pool's pool-wide change.
    let mut allow_out = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&[
                "compare",
                "--allow-identity-changes=spec",
                "before.txtpb",
                "id_changed.txtpb",
            ]),
            &ctx,
            &mut allow_out,
            &mut Vec::new(),
        ),
        0
    );
    assert!(String::from_utf8_lossy(&allow_out).contains("(1 allowed, 0 disallowed)"));

    // Now also change the sign-off pool's identity -> --allow-identity-changes=spec
    // must fail because sign-off is outside its scope.
    let mut b_s0_id = b_s0.clone();
    b_s0_id.identity = "id-sym-2".to_string();
    write_plan(&pool_b.join("stage_0.binpb"), &b_s0_id);
    assert_eq!(
        execute(
            &os_strings(&["list", "--output=both_id.txtpb", "//blocks/ota/..."]),
            &ctx,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        0
    );
    let mut both_out = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&[
                "compare",
                "--allow-identity-changes=spec",
                "before.txtpb",
                "both_id.txtpb",
            ]),
            &ctx,
            &mut both_out,
            &mut Vec::new(),
        ),
        1
    );
    assert!(String::from_utf8_lossy(&both_out).contains("(1 allowed, 1 disallowed)"));

    // Change a request file's bytes -> fails even with both scopes allowed.
    write_bytes(
        &pool_a.join("requests_0/req_a.binpb"),
        b"ota request mutated",
    );
    assert_eq!(
        execute(
            &os_strings(&["list", "--output=req_changed.txtpb", "//blocks/ota/..."]),
            &ctx,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        0
    );
    let mut req_out = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&[
                "compare",
                "--allow-identity-changes=spec,signoff",
                "before.txtpb",
                "req_changed.txtpb",
            ]),
            &ctx,
            &mut req_out,
            &mut Vec::new(),
        ),
        1
    );
    assert!(
        String::from_utf8_lossy(&req_out)
            .contains("request changed: //blocks/ota:ota_simulations requests_0/req_a.binpb:")
    );

    // Build failure exits 1 and does not write output.
    let fail_env = [(OsString::from("FAKE_FAIL"), OsString::from("1"))];
    let fail_ctx = Context {
        workspace: Some(workspace),
        working_dir: workdir.clone(),
        bazel: fake_bazel.as_os_str().to_os_string(),
        extra_env: &fail_env,
        kill_grace: Duration::from_secs(5),
    };
    assert_eq!(
        execute(
            &os_strings(&["list", "--output=unwritten.txtpb"]),
            &fail_ctx,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        1
    );
    assert!(!workdir.join("unwritten.txtpb").exists());

    // Missing workspace exits 2.
    let no_ws = Context {
        workspace: None,
        working_dir: workdir,
        bazel: fake_bazel.as_os_str().to_os_string(),
        extra_env: &[],
        kill_grace: Duration::from_secs(5),
    };
    assert_eq!(
        execute(
            &os_strings(&["list", "--output=x.txtpb"]),
            &no_ws,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        2
    );
}

#[test]
fn cli_timeout_stops_bazel_with_sigint_and_escalates_if_ignored() {
    let dir = TestDir::new("cli-timeout");
    let workspace = dir.path().join("ws");
    let workdir = dir.path().join("cwd");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&workdir).unwrap();

    // Allow shell startup and signal-handler installation under a full build.
    // Case 1: Child traps SIGINT, logs receipt, and exits cleanly.
    let sig_marker = dir.path().join("sigint.log");
    let trap_bazel = dir.path().join("trap_bazel.sh");
    write_executable(
        &trap_bazel,
        &format!(
            r#"#!/bin/sh
if [ "$1" = "query" ]; then
  printf '%s\n' "spec_simulations rule //blocks/ota:ota_simulations"
  exit 0
fi
trap 'echo "caught SIGINT" > "{marker}"; exit 130' INT
while :; do sleep 0.05; done
"#,
            marker = sig_marker.display()
        ),
    );
    let ctx_trap = Context {
        workspace: Some(workspace.clone()),
        working_dir: workdir.clone(),
        bazel: trap_bazel.as_os_str().to_os_string(),
        extra_env: &[],
        kill_grace: Duration::from_secs(5),
    };
    let mut err1 = Vec::new();
    let code1 = execute(
        &os_strings(&["list", "--output=timed_out.txtpb", "--timeout=5"]),
        &ctx_trap,
        &mut Vec::new(),
        &mut err1,
    );
    assert_eq!(code1, 1);
    let msg1 = String::from_utf8_lossy(&err1);
    assert!(msg1.contains("timed out after 5s (sent SIGINT)"), "{msg1}");
    assert_eq!(
        fs::read_to_string(&sig_marker).unwrap().trim(),
        "caught SIGINT"
    );
    assert!(!workdir.join("timed_out.txtpb").exists());

    // Case 2: Child ignores SIGINT -> escalates to SIGKILL after kill_grace.
    let ignore_bazel = dir.path().join("ignore_bazel.sh");
    write_executable(
        &ignore_bazel,
        r#"#!/bin/sh
trap '' INT
while :; do sleep 0.05; done
"#,
    );
    let ctx_ignore = Context {
        workspace: Some(workspace),
        working_dir: workdir,
        bazel: ignore_bazel.as_os_str().to_os_string(),
        extra_env: &[],
        kill_grace: Duration::from_millis(200),
    };
    let mut err2 = Vec::new();
    let code2 = execute(
        &os_strings(&["list", "--output=killed.txtpb", "--timeout=5"]),
        &ctx_ignore,
        &mut Vec::new(),
        &mut err2,
    );
    assert_eq!(code2, 1);
    let msg2 = String::from_utf8_lossy(&err2);
    assert!(
        msg2.contains("timed out after 5s (sent SIGINT, then SIGKILL)"),
        "{msg2}"
    );

    // Case 3: a process that the child started holds its stdout open after the
    // child is stopped: `list` still returns within the grace, not when the
    // process lets the pipe go.
    let held_bazel = dir.path().join("held_bazel.sh");
    write_executable(
        &held_bazel,
        r#"#!/bin/sh
sleep 30 &
wait
"#,
    );
    let ctx_held = Context {
        workspace: Some(dir.path().join("ws")),
        working_dir: dir.path().join("cwd"),
        bazel: held_bazel.as_os_str().to_os_string(),
        extra_env: &[],
        kill_grace: Duration::from_millis(200),
    };
    let mut err3 = Vec::new();
    let started = Instant::now();
    let code3 = execute(
        &os_strings(&["list", "--output=held.txtpb", "--timeout=5"]),
        &ctx_held,
        &mut Vec::new(),
        &mut err3,
    );
    let took = started.elapsed();
    assert_eq!(code3, 1);
    let msg3 = String::from_utf8_lossy(&err3);
    assert!(msg3.contains("timed out after 5s"), "{msg3}");
    assert!(took < Duration::from_secs(10), "took {took:?}: {msg3}");
}

// ============================================================================
// Decided 4 pairing, BEP authentication, combined re-merge, and ExecutionLog
// ============================================================================

fn allow_dealt(scopes: &[&str]) -> AllowDealtMismatch {
    let mut allow = AllowDealtMismatch::none();
    for scope in scopes {
        allow.add_scopes(scope).unwrap();
    }
    allow
}

fn buffa_output(name: &str, plot_prefix: &str, text: bool) -> BuffaOutput {
    BuffaOutput {
        name: name.to_string(),
        plot_prefix: plot_prefix.to_string(),
        text,
        ..Default::default()
    }
}

/// Builds a realistic dealt-Monte Carlo request for one or two seeds with
/// optional read-back output (`stress_<seed>.show`) and returns
/// `(request, digest, shared, seams)`.
fn make_dealt_mc_request(
    source_val: &str,
    dealt_values: &[(&str, &str)],
    with_readback: bool,
) -> (BuffaSessionRequest, String, u32, Vec<u32>) {
    let mut first = String::from("* µ deck\n.param ledare_sign=1\n");
    for (i, _) in dealt_values.iter().enumerate() {
        first.push_str(&format!(".param ledare_mm_{i}=0\n"));
    }
    first.push_str(
        "V1 in 0 0\n.control\nset filetype=binary\noptran 1 1 1 0 0 0\nsetseed 1\nalterparam ledare_sign=1\n",
    );
    for (i, (v1, _)) in dealt_values.iter().enumerate() {
        first.push_str(&format!("alterparam ledare_mm_{i}={v1}\n"));
    }
    first.push_str("mc_source\nsave v(in)\n");

    let own1 = format!("alter v1 dc = {source_val}\nop\nwrite @LEDARE_OUTPUT@/1_0.raw all\n");
    let mut between = String::new();
    if with_readback {
        between.push_str("show m > @LEDARE_OUTPUT@/stress_1.show\n");
    }
    between.push_str("setseed 2\nalterparam ledare_sign=1\n");
    for (i, (_, v2)) in dealt_values.iter().enumerate() {
        between.push_str(&format!("alterparam ledare_mm_{i}={v2}\n"));
    }
    between.push_str("mc_source\nsave v(in)\n");

    let own2 = format!("alter v1 dc = {source_val}\nop\nwrite @LEDARE_OUTPUT@/2_0.raw all\n");
    let mut tail = String::new();
    if with_readback {
        tail.push_str("show m > @LEDARE_OUTPUT@/stress_2.show\n");
    }
    tail.push_str(".endc\n.end\n");

    let deck = format!("{first}{own1}{between}{own2}{tail}");
    let cc = |s: &str| u32::try_from(s.chars().count()).unwrap();
    let shared = cc(&first);
    let s0 = shared + cc(&own1);
    let s1 = s0 + cc(&between);
    let s2 = s1 + cc(&own2);
    let seams = vec![s0, s1, s2];

    let mut outputs = vec![
        buffa_output("1_0.raw", "operating point", false),
        buffa_output("2_0.raw", "operating point", false),
    ];
    if with_readback {
        outputs.push(buffa_output("stress_1.show", "", true));
        outputs.push(buffa_output("stress_2.show", "", true));
    }
    let req = BuffaSessionRequest {
        deck,
        spiceinit: vec!["set ngbehavior=hs".to_string()],
        outputs,
        ..Default::default()
    };
    let digest = sha256_hex(&req.encode_to_vec());
    (req, digest, shared, seams)
}

fn make_normal_request(source_val: &str) -> (BuffaSessionRequest, String) {
    let deck = format!(
        "* normal deck\nV1 in 0 {source_val}\n.control\nop\nwrite @LEDARE_OUTPUT@/0_0.raw all\n.endc\n.end\n"
    );
    let req = BuffaSessionRequest {
        deck,
        spiceinit: vec!["set ngbehavior=hs".to_string()],
        outputs: vec![buffa_output("0_0.raw", "operating point", false)],
        ..Default::default()
    };
    let digest = sha256_hex(&req.encode_to_vec());
    (req, digest)
}

fn buffa_to_prost(req: &BuffaSessionRequest) -> ProstSessionRequest {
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

/// Writes a file and returns its `BepFile` with exact SHA-256 digest.
fn write_bep_file(path: &Path, bytes: &[u8]) -> BepFile {
    write_bytes(path, bytes);
    BepFile {
        path: path.to_path_buf(),
        digest: Some(sha256_hex(bytes)),
    }
}

type MmRequestSpec<'a> = (
    &'a str,
    &'a BuffaSessionRequest,
    &'a str,
    u32,
    &'a [u32],
    u32,
    bool,
);

/// Helper to build a genuine two-stage (stage 0 + final stage 1) pairing pool
/// on disk and inspect it via `inspect_pool_pairing`.
#[allow(clippy::too_many_arguments)]
fn build_two_stage_pairing_pool(
    root: &Path,
    label: &str,
    kind: PoolKind,
    identity: &str,
    normal_req: Option<(&BuffaSessionRequest, &str)>,
    mm_requests: &[MmRequestSpec<'_>],
    combine_mm: bool,
    stress_scales: Option<&[f64]>,
) -> (Pool, PairingPoolArtifacts, Option<String>) {
    let pool_dir = root.join(label.replace(['/', ':'], "_"));
    let mut stage_manifests = BTreeMap::new();
    let mut requests = BTreeMap::new();
    let mut mismatch_requests = BTreeMap::new();
    let mut default_results = BTreeMap::new();
    let mut default_mismatch_results = BTreeMap::new();

    let mut invocations_s0 = Vec::new();
    let mut seen_requests = Vec::new();
    let mut seen_mismatch = BTreeSet::new();

    if let Some((req, digest)) = normal_req {
        let bytes = req.encode_to_vec();
        let name = format!("{digest}.binpb");
        let bf = write_bep_file(&pool_dir.join("requests_0").join(&name), &bytes);
        requests
            .entry(0u32)
            .or_insert_with(BTreeMap::new)
            .insert(name.clone(), bf);
        default_results
            .entry(0u32)
            .or_insert_with(BTreeSet::new)
            .insert(name);
        seen_requests.push(digest.to_string());
        invocations_s0.push(PreparedInvocation {
            id: "nom/0/op/0".to_string(),
            state: MessageField::some(WorkflowState {
                type_name: "op".to_string(),
                payload: b"nom".to_vec(),
                ..Default::default()
            }),
            complete: true,
            sessions: vec![PreparedSession {
                digest: digest.to_string(),
                seed: 0,
                commands: vec!["op".to_string()],
                plot_prefixes: vec!["operating point".to_string()],
                mismatch_models: false,
                ..Default::default()
            }],
            stages: 1,
            ..Default::default()
        });
    }

    let mut mm_by_digest: BTreeMap<String, (&BuffaSessionRequest, u32, Vec<u32>)> = BTreeMap::new();
    for &(inv_id, req, digest, shared, seams, seed, _is_mc) in mm_requests {
        seen_mismatch.insert(digest.to_string());
        mm_by_digest.insert(digest.to_string(), (req, shared, seams.to_vec()));
        let mut stressed = Vec::new();
        if let Some(scales) = stress_scales {
            stressed.push(StressedSession {
                digest: digest.to_string(),
                mismatch_models: true,
                read_back: "show".to_string(),
                mosfets: 2,
                fingers: 2,
                modules: vec![StressedModule {
                    module: "DUT".to_string(),
                    instances: 2,
                    scaled: 2,
                    scales: scales.to_vec(),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
        invocations_s0.push(PreparedInvocation {
            id: inv_id.to_string(),
            state: MessageField::some(WorkflowState {
                type_name: "mc".to_string(),
                payload: format!("state-{inv_id}").into_bytes(),
                ..Default::default()
            }),
            complete: true,
            sessions: vec![PreparedSession {
                digest: digest.to_string(),
                seed,
                commands: vec!["op".to_string()],
                plot_prefixes: vec!["operating point".to_string()],
                mismatch_models: true,
                shared,
                seams: seams.to_vec(),
                mosfets: 2,
                fingers: 2,
                ..Default::default()
            }],
            stages: 1,
            stressed,
            ..Default::default()
        });
    }
    invocations_s0.sort_by(|a, b| a.id.cmp(&b.id));

    let mut combined = Vec::new();
    let mut combined_digest_out = None;
    if combine_mm && mm_by_digest.len() >= 2 {
        let members: Vec<String> = mm_by_digest.keys().cloned().collect();
        let prost_members: Vec<preparation_merge::Member> = members
            .iter()
            .map(|d| {
                let (req, shared, seams) = &mm_by_digest[d];
                (buffa_to_prost(req), *shared, seams.clone())
            })
            .collect();
        let (comb_req, shared_outputs) =
            preparation_merge::combined_request(&prost_members).unwrap();
        let comb_bytes = comb_req.encode_to_vec();
        let comb_digest = sha256_hex(&comb_bytes);
        let name = format!("{comb_digest}.binpb");
        let bf = write_bep_file(
            &pool_dir.join("mismatch_requests_0").join(&name),
            &comb_bytes,
        );
        mismatch_requests
            .entry(0u32)
            .or_insert_with(BTreeMap::new)
            .insert(name.clone(), bf);
        default_mismatch_results
            .entry(0u32)
            .or_insert_with(BTreeSet::new)
            .insert(name);
        combined.push(CombinedSession {
            digest: comb_digest.clone(),
            members,
            mismatch_models: true,
            shared_outputs,
            ..Default::default()
        });
        combined_digest_out = Some(comb_digest);
    } else {
        for (digest, (req, _, _)) in &mm_by_digest {
            let bytes = req.encode_to_vec();
            let name = format!("{digest}.binpb");
            let bf = write_bep_file(&pool_dir.join("mismatch_requests_0").join(&name), &bytes);
            mismatch_requests
                .entry(0u32)
                .or_insert_with(BTreeMap::new)
                .insert(name.clone(), bf);
            default_mismatch_results
                .entry(0u32)
                .or_insert_with(BTreeSet::new)
                .insert(name);
        }
    }

    let plan_s0 = Preparation {
        identity: identity.to_string(),
        invocations: invocations_s0.clone(),
        seen_requests: seen_requests.clone(),
        seen_mismatch_requests: seen_mismatch.iter().cloned().collect(),
        combined: combined.clone(),
        ..Default::default()
    };
    let plan_s1 = plan_s0.clone();

    stage_manifests.insert(
        0,
        write_bep_file(&pool_dir.join("stage_0.binpb"), &plan_s0.encode_to_vec()),
    );
    stage_manifests.insert(
        1,
        write_bep_file(&pool_dir.join("stage_1.binpb"), &plan_s1.encode_to_vec()),
    );

    let artifacts = PairingPoolArtifacts {
        final_stage: 1,
        stage_manifests,
        requests,
        mismatch_requests,
        default_results,
        default_mismatch_results,
    };
    let pool = inspect_pool_pairing(label, kind, &artifacts).unwrap();
    (pool, artifacts, combined_digest_out)
}

fn make_pairing_listing(
    pools: Vec<Pool>,
    invocation_id: &str,
    actions: Vec<SimulateAction>,
) -> PoolListing {
    let mut queried_pools: Vec<String> = pools.iter().map(|p| p.label.clone()).collect();
    queried_pools.sort();
    PoolListing {
        pools,
        invocation_id: invocation_id.to_string(),
        execution_log: MessageField::some(ExecutionLog {
            invocation_id: invocation_id.to_string(),
            queried_pools,
            simulate_actions: actions,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn sim_action(request_path: &str, target_label: &str, cache_hit: bool) -> SimulateAction {
    SimulateAction {
        request_path: request_path.to_string(),
        target_label: target_label.to_string(),
        cache_hit,
        ..Default::default()
    }
}

fn sim_action_with_digest(
    request_path: &str,
    target_label: &str,
    cache_hit: bool,
    spawn_digest: &str,
) -> SimulateAction {
    SimulateAction {
        request_path: request_path.to_string(),
        target_label: target_label.to_string(),
        cache_hit,
        spawn_digest: spawn_digest.to_string(),
        ..Default::default()
    }
}

#[test]
fn allow_dealt_mismatch_scopes_only_spec_and_symmetry() {
    let none = AllowDealtMismatch::none();
    assert!(none.is_empty());
    assert!(!none.allows(PoolKind::SPEC_SIMULATIONS));
    assert!(!none.allows(PoolKind::SYMMETRY_SIMULATIONS));

    let spec = allow_dealt(&["spec"]);
    assert!(spec.allows(PoolKind::SPEC_SIMULATIONS));
    assert!(!spec.allows(PoolKind::SYMMETRY_SIMULATIONS));
    assert!(!spec.allows(PoolKind::ELECTROMIGRATION_SIMULATIONS));
    assert!(!spec.allows(PoolKind::CHANNEL_SIMULATIONS));

    let sym = allow_dealt(&["symmetry"]);
    assert!(!sym.allows(PoolKind::SPEC_SIMULATIONS));
    assert!(sym.allows(PoolKind::SYMMETRY_SIMULATIONS));
    assert!(!sym.allows(PoolKind::ELECTROMIGRATION_SIMULATIONS));
    assert!(!sym.allows(PoolKind::CHANNEL_SIMULATIONS));

    let both = allow_dealt(&["spec_simulations,symmetry_simulations"]);
    assert!(both.allows(PoolKind::SPEC_SIMULATIONS));
    assert!(both.allows(PoolKind::SYMMETRY_SIMULATIONS));
    assert!(!both.allows(PoolKind::ELECTROMIGRATION_SIMULATIONS));
    assert!(!both.allows(PoolKind::CHANNEL_SIMULATIONS));

    for forbidden in [
        "signoff",
        "electromigration",
        "electromigration_simulations",
        "channel",
        "channel_simulations",
        "all",
        "",
        "spec,",
    ] {
        assert!(
            AllowDealtMismatch::none().add_scopes(forbidden).is_err(),
            "scope {forbidden:?} must be refused"
        );
    }

    // CLI parsing: --pairing, --allow-dealt-mismatch, and --execution_log_* refusal.
    assert_eq!(
        parse_args(&os_strings(&[
            "list",
            "--pairing",
            "--output=out.binpb",
            "//blocks/ota/...",
            "--",
            "--jobs=6",
        ]))
        .unwrap(),
        Action::List {
            output: PathBuf::from("out.binpb"),
            pairing: true,
            workspace: None,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            patterns: strings(&["//blocks/ota/..."]),
            bazel_args: os_strings(&["--jobs=6"]),
        }
    );
    // Strict `list` still allows caller-supplied --execution_log_json_file.
    assert!(
        parse_args(&os_strings(&[
            "list",
            "--output=out.txtpb",
            "--",
            "--execution_log_json_file=/tmp/exec.json",
        ]))
        .is_ok()
    );
    // `list --pairing` refuses any caller-supplied --execution_log_* flag.
    for flag in [
        "--execution_log_json_file=/tmp/exec.json",
        "--execution_log_binary_file=/tmp/exec.bin",
        "--execution_log_compact_file=/tmp/exec.zst",
        "--noexecution_log_sort",
    ] {
        let err = parse_args(&os_strings(&[
            "list",
            "--pairing",
            "--output=out.binpb",
            "--",
            flag,
        ]))
        .unwrap_err();
        assert!(
            err.contains("refuses caller-supplied execution log flag"),
            "{err}"
        );
    }
    assert!(
        parse_args(&os_strings(&[
            "list",
            "--pairing",
            "--pairing",
            "--output=a"
        ]))
        .is_err()
    );

    assert_eq!(
        parse_args(&os_strings(&[
            "compare",
            "--allow-dealt-mismatch=spec",
            "before.binpb",
            "after.binpb",
        ]))
        .unwrap(),
        Action::Compare {
            before: PathBuf::from("before.binpb"),
            after: PathBuf::from("after.binpb"),
            allow_identity_changes: AllowIdentityChanges::none(),
            allow_dealt_mismatch: allow_dealt(&["spec"]),
        }
    );
    for forbidden in ["signoff", "electromigration", "channel"] {
        assert!(
            parse_args(&os_strings(&[
                "compare",
                &format!("--allow-dealt-mismatch={forbidden}"),
                "a.binpb",
                "b.binpb",
            ]))
            .is_err(),
            "CLI must refuse --allow-dealt-mismatch={forbidden}"
        );
    }
    assert!(
        parse_args(&os_strings(&[
            "compare",
            "--allow-dealt-mismatch",
            "a",
            "b"
        ]))
        .is_err()
    );
}

#[test]
fn dealt_mc_eligibility_and_stripping_rules() {
    let (req1, d1, shared1, seams1) =
        make_dealt_mc_request("1.8", &[("0.5", "-1.25"), ("1e-05", "2.0")], true);
    let (req2, d2, shared2, seams2) = make_dealt_mc_request(
        "1.8",
        &[("-0.123456789012", "0.987654321098"), ("0.0", "-3.5e+01")],
        true,
    );
    assert_ne!(d1, d2);
    assert_ne!(shared1, shared2);
    assert_ne!(seams1, seams2);

    let m1 = analyze_mismatch_member(&d1, &req1, shared1, &seams1).unwrap();
    let m2 = analyze_mismatch_member(&d2, &req2, shared2, &seams2).unwrap();
    assert!(m1.dealt_mc_eligible);
    assert!(m2.dealt_mc_eligible);
    assert_eq!(m1.dealt_values_stripped, 4);
    assert_eq!(m2.dealt_values_stripped, 4);
    assert_eq!(m1.normalized_request_sha256, m2.normalized_request_sha256);
    assert_eq!(m1.normalized_shared, m2.normalized_shared);
    assert_eq!(m1.normalized_seams, m2.normalized_seams);

    // Missing `.param ledare_sign=1` -> not eligible, 0 stripped, raw digest kept.
    let mut no_sign = req1.clone();
    no_sign.deck = no_sign.deck.replace(".param ledare_sign=1\n", "");
    let d_no_sign = sha256_hex(&no_sign.encode_to_vec());
    let m_no_sign = analyze_mismatch_member(&d_no_sign, &no_sign, 0, &[]).unwrap();
    assert!(!m_no_sign.dealt_mc_eligible);
    assert_eq!(m_no_sign.dealt_values_stripped, 0);
    assert_eq!(m_no_sign.normalized_request_sha256, d_no_sign);

    // Undeclared `.param ledare_mm_1=0` -> not eligible.
    let mut undeclared = req1.clone();
    undeclared.deck = undeclared.deck.replace(".param ledare_mm_1=0\n", "");
    let d_undec = sha256_hex(&undeclared.encode_to_vec());
    let m_undec = analyze_mismatch_member(&d_undec, &undeclared, 0, &[]).unwrap();
    assert!(!m_undec.dealt_mc_eligible);
    assert_eq!(m_undec.dealt_values_stripped, 0);
    assert_eq!(m_undec.normalized_request_sha256, d_undec);

    // Invalid / non-finite numeric values -> not eligible.
    for bad_val in ["nan", "inf", "-inf", "foo", "1.0u", " 1.0", "1.0 "] {
        let mut bad = req1.clone();
        bad.deck = bad.deck.replacen(
            "alterparam ledare_mm_0=0.5",
            &format!("alterparam ledare_mm_0={bad_val}"),
            1,
        );
        let d_bad = sha256_hex(&bad.encode_to_vec());
        let m_bad = analyze_mismatch_member(&d_bad, &bad, 0, &[]).unwrap();
        assert!(
            !m_bad.dealt_mc_eligible,
            "val {bad_val:?} must not be eligible"
        );
        assert_eq!(m_bad.dealt_values_stripped, 0);
        assert_eq!(m_bad.normalized_request_sha256, d_bad);
    }

    // Zero dealt lines -> dealt_values_stripped == 0, not eligible.
    let (no_draws, d_zero, s_zero, seams_zero) = make_dealt_mc_request("1.8", &[], false);
    let m_zero = analyze_mismatch_member(&d_zero, &no_draws, s_zero, &seams_zero).unwrap();
    assert!(!m_zero.dealt_mc_eligible);
    assert_eq!(m_zero.dealt_values_stripped, 0);
    assert_eq!(m_zero.normalized_request_sha256, d_zero);
    assert_eq!(m_zero.normalized_shared, s_zero);
    assert_eq!(m_zero.normalized_seams, seams_zero);

    // Changing `alterparam ledare_sign=1` -> `-1` breaks the seeded draw block
    // (ineligible, 0 stripped) and changes normalized hash!
    let mut bad_sign = req1.clone();
    bad_sign.deck =
        bad_sign
            .deck
            .replacen("alterparam ledare_sign=1", "alterparam ledare_sign=-1", 1);
    let d_bs = sha256_hex(&bad_sign.encode_to_vec());
    let m_bs = analyze_mismatch_member(&d_bs, &bad_sign, 0, &[]).unwrap();
    assert!(!m_bs.dealt_mc_eligible);
    assert_eq!(m_bs.dealt_values_stripped, 0);
    assert_ne!(m_bs.normalized_request_sha256, m1.normalized_request_sha256);

    // Removing or altering `optran 1 1 1 0 0 0` breaks eligibility.
    for replacement in ["", "optran 1 1 1 100n 10u 0\n"] {
        let mut bad_optran = req1.clone();
        bad_optran.deck = bad_optran
            .deck
            .replacen("optran 1 1 1 0 0 0\n", replacement, 1);
        let d_bo = sha256_hex(&bad_optran.encode_to_vec());
        let m_bo = analyze_mismatch_member(&d_bo, &bad_optran, 0, &[]).unwrap();
        assert!(!m_bo.dealt_mc_eligible);
        assert_eq!(m_bo.dealt_values_stripped, 0);
        assert_ne!(m_bo.normalized_request_sha256, m1.normalized_request_sha256);
    }

    // Changing non-dealt deck line, spiceinit, or outputs changes normalized hash!
    let (other_src, d_os, s_os, seams_os) =
        make_dealt_mc_request("1.9", &[("0.5", "-1.25"), ("1e-05", "2.0")], true);
    let m_os = analyze_mismatch_member(&d_os, &other_src, s_os, &seams_os).unwrap();
    assert_ne!(m_os.normalized_request_sha256, m1.normalized_request_sha256);

    let mut other_init = req1.clone();
    other_init.spiceinit.push("set temp=27".to_string());
    let d_oi = sha256_hex(&other_init.encode_to_vec());
    let m_oi = analyze_mismatch_member(&d_oi, &other_init, shared1, &seams1).unwrap();
    assert_ne!(m_oi.normalized_request_sha256, m1.normalized_request_sha256);

    let mut other_out = req1.clone();
    other_out.outputs[0].plot_prefix = "dc".to_string();
    let d_oo = sha256_hex(&other_out.encode_to_vec());
    let m_oo = analyze_mismatch_member(&d_oo, &other_out, shared1, &seams1).unwrap();
    assert_ne!(m_oo.normalized_request_sha256, m1.normalized_request_sha256);
}

#[test]
fn pairing_changed_dealt_value_scopes_and_non_eligible_rejections() {
    let dir = TestDir::new("pairing-scopes");
    let (nom, nom_d) = make_normal_request("1.8");
    let (mc_b, mc_b_d, s_b, seams_b) = make_dealt_mc_request("1.8", &[("0.123", "-0.456")], false);
    let (mc_a, mc_a_d, s_a, seams_a) =
        make_dealt_mc_request("1.8", &[("0.123456789012", "-0.456789012345")], false);

    // 1. Spec pool with changed dealt value.
    let (spec_b, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("b"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-spec",
        Some((&nom, &nom_d)),
        &[("mc/0/off/1", &mc_b, &mc_b_d, s_b, &seams_b, 1, true)],
        false,
        None,
    );
    let (spec_a, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("a"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-spec",
        Some((&nom, &nom_d)),
        &[("mc/0/off/1", &mc_a, &mc_a_d, s_a, &seams_a, 1, true)],
        false,
        None,
    );
    let spec_req_path = format!("ledare/sim/sessions/solve/mismatch_requests/{mc_a_d}.binpb");
    let before_spec = make_pairing_listing(vec![spec_b.clone()], "inv-b", vec![]);
    let after_spec = make_pairing_listing(
        vec![spec_a.clone()],
        "inv-a",
        vec![sim_action(
            &spec_req_path,
            "//ledare/sim/sessions:solve",
            false,
        )],
    );

    // Passes with --allow-dealt-mismatch=spec.
    let ok_spec = compare_listings(
        &before_spec,
        &after_spec,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(ok_spec.passed(), "{}", ok_spec.format_report());
    assert_eq!(ok_spec.dealt_mismatch_changes.len(), 1);
    assert_eq!(ok_spec.dealt_mismatch_changes[0].changed_pairs, 1);
    assert_eq!(ok_spec.dealt_mismatch_changes[0].changed_request_files, 1);

    // Fails without --allow-dealt-mismatch (strict).
    let fail_strict = compare_listings(
        &before_spec,
        &after_spec,
        &AllowIdentityChanges::none(),
        &AllowDealtMismatch::none(),
    )
    .unwrap();
    assert!(!fail_strict.passed());

    // Fails with mismatched scope (--allow-dealt-mismatch=symmetry).
    let fail_wrong = compare_listings(
        &before_spec,
        &after_spec,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["symmetry"]),
    )
    .unwrap();
    assert!(!fail_wrong.passed());

    // 2. Symmetry pool with changed dealt value.
    let (sym_b, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("sb"),
        "//blocks/ota:ota_symmetry_simulations",
        PoolKind::SYMMETRY_SIMULATIONS,
        "id-sym",
        None,
        &[("cal/0", &mc_b, &mc_b_d, s_b, &seams_b, 1, true)],
        false,
        None,
    );
    let (sym_a, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("sa"),
        "//blocks/ota:ota_symmetry_simulations",
        PoolKind::SYMMETRY_SIMULATIONS,
        "id-sym",
        None,
        &[("cal/0", &mc_a, &mc_a_d, s_a, &seams_a, 1, true)],
        false,
        None,
    );
    let sym_req_path = format!("ledare/sim/sessions/solve/mismatch_requests/{mc_a_d}.binpb");
    let before_sym = make_pairing_listing(vec![sym_b], "inv-sb", vec![]);
    let after_sym = make_pairing_listing(
        vec![sym_a],
        "inv-sa",
        vec![sim_action(
            &sym_req_path,
            "//ledare/sim/sessions:solve",
            true,
        )],
    );
    assert!(
        compare_listings(
            &before_sym,
            &after_sym,
            &AllowIdentityChanges::none(),
            &allow_dealt(&["symmetry"]),
        )
        .unwrap()
        .passed()
    );
    assert!(
        !compare_listings(
            &before_sym,
            &after_sym,
            &AllowIdentityChanges::none(),
            &allow_dealt(&["spec"]),
        )
        .unwrap()
        .passed()
    );

    // 3. `mismatch_models == true` with `seed == 0` fails if digest changes.
    let (s0_b, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("seed0_b"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-s0",
        None,
        &[("mc/0/off/0", &mc_b, &mc_b_d, s_b, &seams_b, 0, true)],
        false,
        None,
    );
    let (s0_a, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("seed0_a"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-s0",
        None,
        &[("mc/0/off/0", &mc_a, &mc_a_d, s_a, &seams_a, 0, true)],
        false,
        None,
    );
    let cmp_seed0 = compare_listings(
        &make_pairing_listing(vec![s0_b], "ib", vec![]),
        &make_pairing_listing(
            vec![s0_a],
            "ia",
            vec![sim_action(
                &spec_req_path,
                "//ledare/sim/sessions:solve",
                false,
            )],
        ),
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp_seed0.passed());
    assert!(
        cmp_seed0
            .format_report()
            .contains("non-eligible simulation changed")
    );

    // 4. `mismatch_models == true` lacking positive dealt-MC deck evidence fails if digest changes.
    let mut no_ev_b = mc_b.clone();
    no_ev_b.deck = no_ev_b.deck.replace(".param ledare_sign=1\n", "");
    let no_ev_b_d = sha256_hex(&no_ev_b.encode_to_vec());
    let mut no_ev_a = mc_a.clone();
    no_ev_a.deck = no_ev_a.deck.replace(".param ledare_sign=1\n", "");
    let no_ev_a_d = sha256_hex(&no_ev_a.encode_to_vec());
    let (ne_b, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("ne_b"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-ne",
        None,
        &[("mc/0/off/1", &no_ev_b, &no_ev_b_d, 0, &[], 1, true)],
        false,
        None,
    );
    let (ne_a, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("ne_a"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-ne",
        None,
        &[("mc/0/off/1", &no_ev_a, &no_ev_a_d, 0, &[], 1, true)],
        false,
        None,
    );
    let ne_path = format!("ledare/sim/sessions/solve/mismatch_requests/{no_ev_a_d}.binpb");
    let cmp_ne = compare_listings(
        &make_pairing_listing(vec![ne_b], "ib", vec![]),
        &make_pairing_listing(
            vec![ne_a],
            "ia",
            vec![sim_action(&ne_path, "//ledare/sim/sessions:solve", false)],
        ),
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp_ne.passed());
    assert!(
        cmp_ne
            .format_report()
            .contains("mismatch session without dealt values changed")
    );

    // 5. Non-MC request changed fails even with --allow-dealt-mismatch=spec.
    let (nom2, nom2_d) = make_normal_request("1.9");
    let (spec_nom_changed, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("nom_changed"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-spec",
        Some((&nom2, &nom2_d)),
        &[("mc/0/off/1", &mc_a, &mc_a_d, s_a, &seams_a, 1, true)],
        false,
        None,
    );
    let cmp_nom = compare_listings(
        &before_spec,
        &make_pairing_listing(
            vec![spec_nom_changed],
            "ia",
            vec![sim_action(
                &spec_req_path,
                "//ledare/sim/sessions:solve",
                false,
            )],
        ),
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp_nom.passed());
    assert!(!cmp_nom.request_diffs.is_empty());

    // 6. Changed `ledare_sign` and non-dealt deck line fail.
    let mut sign_mut = mc_a.clone();
    sign_mut.deck =
        sign_mut
            .deck
            .replacen("alterparam ledare_sign=1", "alterparam ledare_sign=-1", 1);
    let sign_mut_d = sha256_hex(&sign_mut.encode_to_vec());
    let (spec_sign_mut, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("sign_mut"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-spec",
        Some((&nom, &nom_d)),
        &[("mc/0/off/1", &sign_mut, &sign_mut_d, 0, &[], 1, true)],
        false,
        None,
    );
    let cmp_sign = compare_listings(
        &before_spec,
        &make_pairing_listing(vec![spec_sign_mut], "ia", vec![]),
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp_sign.passed());
    assert!(
        cmp_sign
            .format_report()
            .contains("mismatch session without dealt values changed")
    );

    // 7. `shared` / `seams` off-by-one fails.
    let (spec_shared_off, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("shared_off"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-spec",
        Some((&nom, &nom_d)),
        &[("mc/0/off/1", &mc_a, &mc_a_d, s_a + 1, &seams_a, 1, true)],
        false,
        None,
    );
    let cmp_shared_off = compare_listings(
        &before_spec,
        &make_pairing_listing(
            vec![spec_shared_off],
            "ia",
            vec![sim_action(
                &spec_req_path,
                "//ledare/sim/sessions:solve",
                false,
            )],
        ),
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp_shared_off.passed());
    assert!(
        cmp_shared_off
            .format_report()
            .contains("normalized (shared, seams) changed")
    );

    let mut seams_off = seams_a.clone();
    seams_off[0] += 1;
    let (spec_seams_off, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("seams_off"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-spec",
        Some((&nom, &nom_d)),
        &[("mc/0/off/1", &mc_a, &mc_a_d, s_a, &seams_off, 1, true)],
        false,
        None,
    );
    let cmp_seams_off = compare_listings(
        &before_spec,
        &make_pairing_listing(
            vec![spec_seams_off],
            "ia",
            vec![sim_action(
                &spec_req_path,
                "//ledare/sim/sessions:solve",
                false,
            )],
        ),
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp_seams_off.passed());
    assert!(
        cmp_seams_off
            .format_report()
            .contains("normalized (shared, seams) changed")
    );

    // 8. Non-bijective digest collapse (two distinct before digests map to one
    //    after digest) fails.
    let (mc_b2, mc_b2_d, s_b2, seams_b2) =
        make_dealt_mc_request("1.8", &[("0.999", "-0.888")], false);
    assert_ne!(mc_b_d, mc_b2_d);
    let (col_b, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("col_b"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-col",
        None,
        &[
            ("mc/0/off/1", &mc_b, &mc_b_d, s_b, &seams_b, 1, true),
            ("mc/0/off/2", &mc_b2, &mc_b2_d, s_b2, &seams_b2, 2, true),
        ],
        false,
        None,
    );
    let (col_a, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("col_a"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-col",
        None,
        &[
            ("mc/0/off/1", &mc_a, &mc_a_d, s_a, &seams_a, 1, true),
            ("mc/0/off/2", &mc_a, &mc_a_d, s_a, &seams_a, 2, true),
        ],
        false,
        None,
    );
    let cmp_collapse = compare_listings(
        &make_pairing_listing(vec![col_b], "ib", vec![]),
        &make_pairing_listing(
            vec![col_a],
            "ia",
            vec![sim_action(
                &spec_req_path,
                "//ledare/sim/sessions:solve",
                false,
            )],
        ),
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp_collapse.passed());
    assert!(
        cmp_collapse
            .format_report()
            .contains("non-bijective digest collapse")
    );
}

#[test]
fn pairing_zero_mismatch_stage_and_mismatch_members_inventory() {
    let dir = TestDir::new("zero-mm");
    let (nom, nom_d) = make_normal_request("1.8");
    let (pool_zero, _, _) = build_two_stage_pairing_pool(
        dir.path(),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-z",
        Some((&nom, &nom_d)),
        &[],
        false,
        None,
    );
    assert!(pool_zero.stages[0].plan.as_option().is_some());
    assert!(pool_zero.stages[0].mismatch_members.is_empty());
    assert!(pool_zero.stages[1].plan.as_option().is_some());
    assert!(pool_zero.stages[1].mismatch_members.is_empty());

    let listing_zero = make_pairing_listing(vec![pool_zero.clone()], "inv-z", vec![]);
    let ok = compare_listings(
        &listing_zero,
        &listing_zero,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(ok.passed(), "{}", ok.format_report());

    // Strict listing missing Stage.plan is refused when --allow-dealt-mismatch is set.
    let mut no_plan = listing_zero.clone();
    for s in &mut no_plan.pools[0].stages {
        s.plan = MessageField::none();
    }
    let err = compare_listings(
        &no_plan,
        &listing_zero,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap_err();
    assert!(err.contains("not a pairing listing"), "{err}");

    // Extra entry in mismatch_members fails inventory validation.
    let mut extra_mm = listing_zero.clone();
    extra_mm.pools[0].stages[0]
        .mismatch_members
        .push(MismatchMember {
            digest: "a".repeat(64),
            dealt_mc_eligible: false,
            dealt_values_stripped: 0,
            normalized_request_sha256: "a".repeat(64),
            ..Default::default()
        });
    let err = compare_listings(
        &listing_zero,
        &extra_mm,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap_err();
    assert!(
        err.contains("mismatch_members does not match Stage.plan inventory"),
        "{err}"
    );

    // Missing entry in mismatch_members fails inventory validation.
    let (mc, mc_d, s, seams) = make_dealt_mc_request("1.8", &[("0.1", "0.2")], false);
    let (pool_mc, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("with_mm"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-mm",
        None,
        &[("mc/0/off/1", &mc, &mc_d, s, &seams, 1, true)],
        false,
        None,
    );
    let listing_mc = make_pairing_listing(vec![pool_mc], "inv-mm", vec![]);
    let mut missing_mm = listing_mc.clone();
    missing_mm.pools[0].stages[0].mismatch_members.clear();
    let err = compare_listings(
        &listing_mc,
        &missing_mm,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap_err();
    assert!(
        err.contains("mismatch_members does not match Stage.plan inventory"),
        "{err}"
    );
}

#[test]
fn pairing_combined_reordering_remerge_auth_and_carried_forward_prefix() {
    let dir = TestDir::new("combined-reorder");

    // Pick two source values and two dealt value pairs whose resulting member
    // SHA-256 digests reverse sort order between before and after!
    let mut chosen = None;
    for k in 0..200u32 {
        let v1_b = format!("0.1{k:03}");
        let v2_b = format!("-0.2{k:03}");
        let v1_a = format!("0.1{k:03}00001");
        let v2_a = format!("-0.2{k:03}00001");
        let (r0_b, d0_b, s0_b, seams0_b) = make_dealt_mc_request("1.8", &[(&v1_b, &v2_b)], true);
        let (r1_b, d1_b, s1_b, seams1_b) = make_dealt_mc_request("2.0", &[(&v1_b, &v2_b)], true);
        let (r0_a, d0_a, s0_a, seams0_a) = make_dealt_mc_request("1.8", &[(&v1_a, &v2_a)], true);
        let (r1_a, d1_a, s1_a, seams1_a) = make_dealt_mc_request("2.0", &[(&v1_a, &v2_a)], true);
        if (d0_b < d1_b) != (d0_a < d1_a) {
            chosen = Some((
                (r0_b, d0_b, s0_b, seams0_b),
                (r1_b, d1_b, s1_b, seams1_b),
                (r0_a, d0_a, s0_a, seams0_a),
                (r1_a, d1_a, s1_a, seams1_a),
            ));
            break;
        }
    }
    let (
        (r0_b, d0_b, s0_b, seams0_b),
        (r1_b, d1_b, s1_b, seams1_b),
        (r0_a, d0_a, s0_a, seams0_a),
        (r1_a, d1_a, s1_a, seams1_a),
    ) = chosen.expect("found digest-reordering dealt values");
    assert_ne!(d0_b < d1_b, d0_a < d1_a);

    let (pool_b, _, comb_b_d) = build_two_stage_pairing_pool(
        &dir.path().join("b"),
        "//blocks/dac:dac_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-dac",
        None,
        &[
            ("mc/0/c0/1", &r0_b, &d0_b, s0_b, &seams0_b, 1, true),
            ("mc/0/c1/1", &r1_b, &d1_b, s1_b, &seams1_b, 1, true),
        ],
        true,
        Some(&[1.0]),
    );
    let (pool_a, artifacts_a, comb_a_d) = build_two_stage_pairing_pool(
        &dir.path().join("a"),
        "//blocks/dac:dac_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-dac",
        None,
        &[
            ("mc/0/c0/1", &r0_a, &d0_a, s0_a, &seams0_a, 1, true),
            ("mc/0/c1/1", &r1_a, &d1_a, s1_a, &seams1_a, 1, true),
        ],
        true,
        Some(&[1.0]),
    );
    let comb_b_d = comb_b_d.unwrap();
    let comb_a_d = comb_a_d.unwrap();
    assert_ne!(comb_b_d, comb_a_d);
    // Verify member order actually flipped in both stage 0 and carried-forward stage 1.
    let b_members = &pool_b.stages[0].plan.as_option().unwrap().combined[0].members;
    let a_members = &pool_a.stages[0].plan.as_option().unwrap().combined[0].members;
    assert_eq!(b_members.len(), 2);
    assert_eq!(a_members.len(), 2);
    assert_eq!(b_members[0] == d0_b, a_members[0] != d0_a);
    assert_eq!(
        &pool_a.stages[1].plan.as_option().unwrap().combined[0],
        &pool_a.stages[0].plan.as_option().unwrap().combined[0]
    );

    // Digest-driven member reordering passes across BOTH stage 0 and carried-forward stage 1.
    let comb_path = format!("ledare/sim/sessions/solve/mismatch_requests/{comb_a_d}.binpb");
    let listing_b = make_pairing_listing(vec![pool_b.clone()], "inv-b", vec![]);
    let listing_a = make_pairing_listing(
        vec![pool_a.clone()],
        "inv-a",
        vec![sim_action(&comb_path, "//ledare/sim/sessions:solve", false)],
    );
    let cmp = compare_listings(
        &listing_b,
        &listing_a,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(cmp.passed(), "{}", cmp.format_report());
    assert_eq!(cmp.dealt_mismatch_changes[0].changed_pairs, 2);
    assert_eq!(cmp.dealt_mismatch_changes[0].changed_members, 2);
    assert_eq!(cmp.dealt_mismatch_changes[0].changed_request_files, 1);

    // Adversarial 1: reordered output groups inside a combined file MUST fail
    // re-merge authentication even if its digest/filename/BEP digest are updated!
    let comb_file_path = &artifacts_a.mismatch_requests[&0][&format!("{comb_a_d}.binpb")].path;
    let raw_comb = fs::read(comb_file_path).unwrap();
    let mut tampered_comb: BuffaSessionRequest =
        buffa::Message::decode_from_slice(&raw_comb).unwrap();
    // Move m1_* outputs ahead of m0_* outputs!
    let (m1_outs, rest_outs): (Vec<_>, Vec<_>) = tampered_comb
        .outputs
        .into_iter()
        .partition(|o| o.name.starts_with("m1_"));
    tampered_comb.outputs = m1_outs.into_iter().chain(rest_outs).collect();
    let tampered_bytes = tampered_comb.encode_to_vec();
    assert_ne!(tampered_bytes, raw_comb);
    let tampered_digest = sha256_hex(&tampered_bytes);

    let mut cs_tampered = pool_a.stages[0].plan.as_option().unwrap().combined[0].clone();
    cs_tampered.digest = tampered_digest;
    let mut member_layouts = BTreeMap::new();
    member_layouts.insert(d0_a.clone(), (s0_a, seams0_a.clone()));
    member_layouts.insert(d1_a.clone(), (s1_a, seams1_a.clone()));
    let remerge_err = unmerge_and_authenticate_combined_mismatch(
        &cs_tampered,
        &tampered_comb,
        &tampered_bytes,
        &member_layouts,
        "tampered",
    )
    .unwrap_err();
    assert!(
        remerge_err.contains("re-merged combined request bytes")
            && remerge_err.contains("differ from combined file on disk"),
        "{remerge_err}"
    );

    // Adversarial 2: mutated carried-forward `combined` prefix in stage 1 fails!
    let mut bad_prefix = listing_a.clone();
    let mut bad_s1_plan = bad_prefix.pools[0].stages[1]
        .plan
        .as_option()
        .unwrap()
        .clone();
    bad_s1_plan.combined[0].shared_outputs.reverse();
    bad_prefix.pools[0].stages[1].plan_sha256 = sha256_hex(&bad_s1_plan.encode_to_vec());
    bad_prefix.pools[0].stages[1].unbound_plan_sha256 =
        plan_without_bound_identity_sha256(&bad_s1_plan).unwrap();
    bad_prefix.pools[0].stages[1].plan = MessageField::some(bad_s1_plan);
    let prefix_err = compare_listings(
        &listing_b,
        &bad_prefix,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap_err();
    assert!(
        prefix_err.contains("combined sessions do not extend the previous stage's prefix"),
        "{prefix_err}"
    );
}

#[test]
fn pairing_deterministic_bytes_full_plan_checks() {
    let dir = TestDir::new("det-bytes");
    let (mc_b, mc_b_d, s_b, seams_b) = make_dealt_mc_request("1.8", &[("0.1", "0.2")], true);
    let (mc_a, mc_a_d, s_a, seams_a) = make_dealt_mc_request("1.8", &[("0.11", "0.22")], true);

    let (pool_b, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("b"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-det",
        None,
        &[("mc/0/off/1", &mc_b, &mc_b_d, s_b, &seams_b, 1, true)],
        false,
        Some(&[0.0f64]),
    );
    let (pool_a, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("a"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-det",
        None,
        &[("mc/0/off/1", &mc_a, &mc_a_d, s_a, &seams_a, 1, true)],
        false,
        Some(&[0.0f64]),
    );
    let req_path = format!("ledare/sim/sessions/solve/mismatch_requests/{mc_a_d}.binpb");
    let base_b = make_pairing_listing(vec![pool_b], "inv-b", vec![]);
    let base_a = make_pairing_listing(
        vec![pool_a],
        "inv-a",
        vec![sim_action(&req_path, "//ledare/sim/sessions:solve", false)],
    );
    assert!(
        compare_listings(
            &base_b,
            &base_a,
            &AllowIdentityChanges::none(),
            &allow_dealt(&["spec"]),
        )
        .unwrap()
        .passed()
    );

    let mutate_stage1 = |f: &dyn Fn(&mut Preparation)| -> PoolListing {
        let mut mutated = base_a.clone();
        let mut plan = mutated.pools[0].stages[1].plan.as_option().unwrap().clone();
        f(&mut plan);
        mutated.pools[0].stages[1].plan_sha256 = sha256_hex(&plan.encode_to_vec());
        mutated.pools[0].stages[1].unbound_plan_sha256 =
            plan_without_bound_identity_sha256(&plan).unwrap();
        mutated.pools[0].stages[1].plan = MessageField::some(plan);
        mutated
    };

    // 1. Changed PreparedInvocation.state fails.
    let bad_state = mutate_stage1(&|p| {
        p.invocations[0].state.as_option_mut().unwrap().payload = b"tampered".to_vec();
    });
    let cmp = compare_listings(
        &base_b,
        &bad_state,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp.passed());
    assert_eq!(cmp.plan_diffs.len(), 1);

    // 2. Changed PreparedInvocation.complete fails.
    let bad_complete = mutate_stage1(&|p| {
        p.invocations[0].complete = false;
    });
    let cmp = compare_listings(
        &base_b,
        &bad_complete,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp.passed());
    assert_eq!(cmp.plan_diffs.len(), 1);

    // 3. Changed inactive-stage carried-forward session metadata fails.
    let bad_meta = mutate_stage1(&|p| {
        p.invocations[0].sessions[0].mosfets = 99;
    });
    let cmp = compare_listings(
        &base_b,
        &bad_meta,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp.passed());
    assert_eq!(cmp.plan_diffs.len(), 1);

    // 4. `+0.0` changed to `-0.0` in `StressedModule.scales` fails deterministic
    //    bytes comparison even though Rust `PartialEq` treats `+0.0 == -0.0`.
    assert_eq!(0.0f64, -0.0f64);
    let neg_zero = mutate_stage1(&|p| {
        p.invocations[0].stressed[0].modules[0].scales = vec![-0.0f64];
    });
    let cmp = compare_listings(
        &base_b,
        &neg_zero,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp.passed());
    assert_eq!(cmp.plan_diffs.len(), 1);
    assert_eq!(cmp.plan_diffs[0].stage, 1);
}

#[test]
fn pairing_bep_inventory_and_manifest_digest_authentication() {
    let dir = TestDir::new("bep-auth");
    let (nom, nom_d) = make_normal_request("1.8");
    let (mc, mc_d, s, seams) = make_dealt_mc_request("1.8", &[("0.1", "0.2")], false);
    let (_, base_artifacts, _) = build_two_stage_pairing_pool(
        dir.path(),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-auth",
        Some((&nom, &nom_d)),
        &[("mc/0/off/1", &mc, &mc_d, s, &seams, 1, true)],
        false,
        None,
    );

    // 1. Stage manifest whose bytes differ from its BEP digest fails BEFORE decoding
    //    (write invalid protobuf bytes to prove we fail on digest, not decode).
    let mut bad_manifest = base_artifacts.clone();
    let corrupt_path = dir.path().join("corrupt_stage_0.binpb");
    write_bytes(&corrupt_path, b"\xff\xff\xff\xff\xff\xff\xff\xff");
    bad_manifest.stage_manifests.get_mut(&0).unwrap().path = corrupt_path.clone();
    let err = inspect_pool_pairing(
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        &bad_manifest,
    )
    .unwrap_err();
    assert!(
        err.contains("differ from BEP digest") && !err.contains("can't decode"),
        "{err}"
    );

    // 2. Stage manifest that BEP gives NO digest fails BEFORE decoding.
    let mut no_digest = base_artifacts.clone();
    no_digest.stage_manifests.get_mut(&0).unwrap().path = corrupt_path;
    no_digest.stage_manifests.get_mut(&0).unwrap().digest = None;
    let err = inspect_pool_pairing(
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        &no_digest,
    )
    .unwrap_err();
    assert!(
        err.contains("BEP gave no digest") && !err.contains("can't decode"),
        "{err}"
    );

    // 3. Extra request file in BEP gate_artifacts fails inventory authentication.
    let mut extra_req = base_artifacts.clone();
    let extra_path = dir.path().join("extra.binpb");
    let extra_bf = write_bep_file(&extra_path, &nom.encode_to_vec());
    extra_req
        .requests
        .get_mut(&0)
        .unwrap()
        .insert(format!("{}.binpb", "f".repeat(64)), extra_bf);
    let err = inspect_pool_pairing(
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        &extra_req,
    )
    .unwrap_err();
    assert!(err.contains("BEP inventory mismatch"), "{err}");

    // 4. Mismatch against default results_0 / mismatch_results_0 fails inventory authentication.
    let mut bad_results = base_artifacts.clone();
    bad_results
        .default_results
        .get_mut(&0)
        .unwrap()
        .insert("stray_result.binpb".to_string());
    let err = inspect_pool_pairing(
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        &bad_results,
    )
    .unwrap_err();
    assert!(err.contains("results_0 vs requests_0"), "{err}");

    let mut bad_mm_results = base_artifacts.clone();
    bad_mm_results
        .default_mismatch_results
        .get_mut(&0)
        .unwrap()
        .clear();
    let err = inspect_pool_pairing(
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        &bad_mm_results,
    )
    .unwrap_err();
    assert!(
        err.contains("mismatch_results_0 vs mismatch_requests_0"),
        "{err}"
    );

    // 5. Request file with non-canonical encoding or unknown field fails.
    let mut non_canon = nom.encode_to_vec();
    // Append unknown varint field 99 = 1.
    non_canon.extend_from_slice(&[0x98, 0x06, 0x01]);
    let nc_digest = sha256_hex(&non_canon);
    let nc_name = format!("{nc_digest}.binpb");
    let mut nc_artifacts = base_artifacts.clone();
    // Replace stage_0 manifest and requests_0 to point at nc_digest so inventory
    // matches and authentication reaches unknown-field rejection.
    let mut nc_plan = Preparation::decode_from_slice(
        &fs::read(&base_artifacts.stage_manifests[&0].path).unwrap(),
    )
    .unwrap();
    nc_plan.seen_requests = vec![nc_digest.clone()];
    nc_plan.invocations[0].sessions[0].digest = nc_digest.clone();
    let nc_m0 = write_bep_file(&dir.path().join("nc_s0.binpb"), &nc_plan.encode_to_vec());
    let nc_m1 = write_bep_file(&dir.path().join("nc_s1.binpb"), &nc_plan.encode_to_vec());
    nc_artifacts.stage_manifests.insert(0, nc_m0);
    nc_artifacts.stage_manifests.insert(1, nc_m1);
    nc_artifacts.requests.get_mut(&0).unwrap().clear();
    nc_artifacts.requests.get_mut(&0).unwrap().insert(
        nc_name.clone(),
        write_bep_file(&dir.path().join(&nc_name), &non_canon),
    );
    nc_artifacts.default_results.get_mut(&0).unwrap().clear();
    nc_artifacts
        .default_results
        .get_mut(&0)
        .unwrap()
        .insert(nc_name);
    let err = inspect_pool_pairing(
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        &nc_artifacts,
    )
    .unwrap_err();
    assert!(err.contains("unknown protobuf field"), "{err}");

    // 7. Non-canonical protobuf encoding (zero unknown fields, e.g. explicit default
    //    empty string for field 1 concatenated before canonical bytes) fails canonical
    //    re-encoding check.
    let mut non_canon_bytes = vec![0x0a, 0x00]; // field 1 (deck) = "" (explicit default)
    non_canon_bytes.extend_from_slice(&nom.encode_to_vec());
    let ncb_digest = sha256_hex(&non_canon_bytes);
    let ncb_name = format!("{ncb_digest}.binpb");
    let mut ncb_artifacts = base_artifacts.clone();
    let mut ncb_plan = Preparation::decode_from_slice(
        &fs::read(&base_artifacts.stage_manifests[&0].path).unwrap(),
    )
    .unwrap();
    ncb_plan.seen_requests = vec![ncb_digest.clone()];
    ncb_plan.invocations[0].sessions[0].digest = ncb_digest.clone();
    let ncb_m0 = write_bep_file(&dir.path().join("ncb_s0.binpb"), &ncb_plan.encode_to_vec());
    let ncb_m1 = write_bep_file(&dir.path().join("ncb_s1.binpb"), &ncb_plan.encode_to_vec());
    ncb_artifacts.stage_manifests.insert(0, ncb_m0);
    ncb_artifacts.stage_manifests.insert(1, ncb_m1);
    ncb_artifacts.requests.get_mut(&0).unwrap().clear();
    ncb_artifacts.requests.get_mut(&0).unwrap().insert(
        ncb_name.clone(),
        write_bep_file(&dir.path().join(&ncb_name), &non_canon_bytes),
    );
    ncb_artifacts.default_results.get_mut(&0).unwrap().clear();
    ncb_artifacts
        .default_results
        .get_mut(&0)
        .unwrap()
        .insert(ncb_name);
    let err = inspect_pool_pairing(
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        &ncb_artifacts,
    )
    .unwrap_err();
    assert!(err.contains("canonical re-encoding differs"), "{err}");
}

#[test]
fn pairing_bound_execution_log_verification() {
    let dir = TestDir::new("exec-log");
    let (mc_b1, d_b1, s_b1, seams_b1) = make_dealt_mc_request("1.8", &[("0.1", "0.2")], false);
    let (mc_a1, d_a1, s_a1, seams_a1) = make_dealt_mc_request("1.8", &[("0.11", "0.22")], false);
    let (mc_b2, d_b2, s_b2, seams_b2) = make_dealt_mc_request("2.0", &[("0.3", "0.4")], false);
    let (mc_a2, d_a2, s_a2, seams_a2) = make_dealt_mc_request("2.0", &[("0.33", "0.44")], false);

    let (pool_b, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("b"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-el",
        None,
        &[
            ("mc/0/a/1", &mc_b1, &d_b1, s_b1, &seams_b1, 1, true),
            ("mc/0/b/1", &mc_b2, &d_b2, s_b2, &seams_b2, 1, true),
        ],
        false,
        None,
    );
    let (pool_a, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("a"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-el",
        None,
        &[
            ("mc/0/a/1", &mc_a1, &d_a1, s_a1, &seams_a1, 1, true),
            ("mc/0/b/1", &mc_a2, &d_a2, s_a2, &seams_a2, 1, true),
        ],
        false,
        None,
    );
    // The solver target's paths, which name no pool and no stage.
    let p1 = format!("ledare/sim/sessions/solve/mismatch_requests/{d_a1}.binpb");
    let p2 = format!("ledare/sim/sessions/solve/mismatch_requests/{d_a2}.binpb");
    let solver = "//ledare/sim/sessions:solve";
    let before = make_pairing_listing(vec![pool_b.clone()], "inv-before", vec![]);

    // Every expected path logged, separating cache_hit: true from false.
    let good_after = make_pairing_listing(
        vec![pool_a.clone()],
        "inv-after",
        vec![
            sim_action(&p1, solver, true),
            sim_action(&p2, solver, false),
        ],
    );
    let ok = compare_listings(
        &before,
        &good_after,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(ok.passed(), "{}", ok.format_report());
    let log_ver = ok.execution_log.as_ref().unwrap();
    assert_eq!(log_ver.expected_paths, 2);
    assert_eq!(log_ver.matched_cache_hits, 1);
    assert_eq!(log_ver.matched_executed, 1);
    let report = ok.format_report();
    assert!(report.contains("1 cache_hit, 1 executed"), "{report}");

    // A session that another pool or stage asks for too, keyed by its
    // request, runs once and is a cache hit for the others.
    let shared_after = make_pairing_listing(
        vec![pool_a.clone()],
        "inv-after",
        vec![
            sim_action(&p1, solver, false),
            sim_action(&p1, solver, true),
            sim_action(&p2, solver, false),
        ],
    );
    let shared = compare_listings(
        &before,
        &shared_after,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(shared.passed(), "{}", shared.format_report());

    // 1. Missing execution_log fails.
    let mut missing_log = good_after.clone();
    missing_log.execution_log = MessageField::none();
    let err = compare_listings(
        &before,
        &missing_log,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap_err();
    assert!(err.contains("missing embedded execution_log"), "{err}");

    // 2. Mismatched queried_pools fails.
    let mut bad_queried = good_after.clone();
    bad_queried
        .execution_log
        .as_option_mut()
        .unwrap()
        .queried_pools
        .push("//blocks/other:other_simulations".to_string());
    let err = compare_listings(
        &before,
        &bad_queried,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap_err();
    assert!(err.contains("queried_pools"), "{err}");

    // 3. Copied log record from another listing (different invocation_id) fails
    //    BOTH with non-empty paths AND with empty paths!
    let mut copied_nonempty = good_after.clone();
    copied_nonempty
        .execution_log
        .as_option_mut()
        .unwrap()
        .invocation_id = "other-invocation-uuid".to_string();
    let err = compare_listings(
        &before,
        &copied_nonempty,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap_err();
    assert!(
        err.contains("does not match PoolListing.invocation_id"),
        "{err}"
    );

    let mut copied_empty = before.clone();
    copied_empty
        .execution_log
        .as_option_mut()
        .unwrap()
        .invocation_id = "other-invocation-uuid".to_string();
    let err = compare_listings(
        &before,
        &copied_empty,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap_err();
    assert!(
        err.contains("does not match PoolListing.invocation_id"),
        "{err}"
    );

    // 4. A session executed twice for the same --request path fails: it
    //    wasn't shared.
    let dup_after = make_pairing_listing(
        vec![pool_a.clone()],
        "inv-after",
        vec![
            sim_action(&p1, solver, false),
            sim_action(&p1, solver, false),
            sim_action(&p2, solver, false),
        ],
    );
    let cmp = compare_listings(
        &before,
        &dup_after,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp.passed());
    assert_eq!(
        cmp.execution_log.as_ref().unwrap().duplicate_paths,
        vec![p1.clone()]
    );

    // 5. A request under a pool's own paths, as before sessions were keyed
    //    by their requests, isn't the solver target's, and fails.
    let pool_path = format!("blocks/ota/ota_simulations/mismatch_requests_0/{d_a1}.binpb");
    let pool_after = make_pairing_listing(
        vec![pool_a.clone()],
        "inv-after",
        vec![
            sim_action(&pool_path, "//blocks/ota:ota_simulations", false),
            sim_action(&p2, solver, false),
        ],
    );
    let cmp = compare_listings(
        &before,
        &pool_after,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp.passed());
    assert_eq!(
        cmp.execution_log.as_ref().unwrap().missing_paths,
        vec![p1.clone()]
    );
    assert_eq!(
        cmp.execution_log.as_ref().unwrap().unexpected_actions.len(),
        1
    );

    // 6. An expected path logged under another target than the solver's
    //    fails.
    let wrong_owner_after = make_pairing_listing(
        vec![pool_a.clone()],
        "inv-after",
        vec![
            sim_action(&p1, "//blocks/ota:ota_simulations", false),
            sim_action(&p2, solver, false),
        ],
    );
    let cmp = compare_listings(
        &before,
        &wrong_owner_after,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp.passed());
    assert_eq!(
        cmp.execution_log.as_ref().unwrap().target_mismatches.len(),
        1
    );

    // 7. Missing expected path fails, and a session that no pool changed
    //    is unexpected.
    let unchanged = "ledare/sim/sessions/solve/requests/unchanged.binpb";
    let missing_path_after = make_pairing_listing(
        vec![pool_a],
        "inv-after",
        vec![
            sim_action(&p1, solver, false),
            sim_action(unchanged, solver, false),
        ],
    );
    let cmp = compare_listings(
        &before,
        &missing_path_after,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp.passed());
    assert_eq!(cmp.execution_log.as_ref().unwrap().missing_paths, vec![p2]);
    assert_eq!(
        cmp.execution_log.as_ref().unwrap().unexpected_actions.len(),
        1
    );

    // 8. `parse_execution_log` and `normalize_request_arg_path` unit checks:
    //    a path-mapped path, and one of a round's configuration.
    for raw in [
        "bazel-out/cfg/bin/ledare/sim/sessions/solve/mismatch_requests/abc.binpb",
        "bazel-out/k8-fastbuild-ST-0123456789ab/bin/ledare/sim/sessions/solve/mismatch_requests/abc.binpb",
    ] {
        assert_eq!(
            normalize_request_arg_path(raw).unwrap(),
            "ledare/sim/sessions/solve/mismatch_requests/abc.binpb"
        );
    }
    assert!(normalize_request_arg_path("").is_err());
    assert!(normalize_request_arg_path("/abs/path.binpb").is_err());
    assert!(normalize_request_arg_path("bazel-out/k8-fastbuild/no-bin/a.binpb").is_err());

    let log_json = dir.path().join("exec.json");
    fs::write(
        &log_json,
        r#"{
  "mnemonic": "LedareMerge",
  "commandArgs": ["merge"],
  "targetLabel": "//blocks/ota:ota_simulations",
  "inputs": [{"path": "ignored"}]
}
{
  "mnemonic": "LedareSimulate",
  "commandArgs": [
    "bazel-out/cfg/bin/ledare/sim/solver/kernel",
    "--request=bazel-out/cfg/bin/ledare/sim/sessions/solve/mismatch_requests/a.binpb",
    "--output=bazel-out/cfg/bin/ledare/sim/sessions/solve/mismatch_results/a/session.binpb",
    "--model-root=bazel-out/cfg/bin/ledare/pdk/gf180mcuD_mismatch_models"
  ],
  "targetLabel": "@@//ledare/sim/sessions:solve",
  "cacheHit": true
}
{
  "mnemonic": "LedareSimulate",
  "commandArgs": [
    "kernel",
    "--request=bazel-out/cfg/bin/ledare/sim/sessions/solve/mismatch_requests/a.binpb"
  ],
  "targetLabel": "//ledare/sim/sessions:solve",
  "cacheHit": false
}
{
  "mnemonic": "LedareSimulate",
  "commandArgs": [
    "kernel",
    "--request=bazel-out/cfg/bin/ledare/sim/sessions/solve/mismatch_requests/a.binpb"
  ],
  "targetLabel": "//ledare/sim/sessions:solve",
  "cacheHit": false,
  "runner": "deduplicated"
}"#,
    )
    .unwrap();
    let parsed_log = parse_execution_log(
        &log_json,
        "uuid-1",
        &strings(&["//blocks/ota:ota_simulations"]),
    )
    .unwrap();
    // The spawn that another in flight satisfied ran no kernel: a hit.
    assert_eq!(parsed_log.simulate_actions.len(), 3);
    assert!(!parsed_log.simulate_actions[0].cache_hit);
    assert!(parsed_log.simulate_actions[1].cache_hit);
    assert!(parsed_log.simulate_actions[2].cache_hit);

    // Refuses LedareSimulate lacking a single --request=<path>.
    let bad_log = dir.path().join("bad_exec.json");
    fs::write(
        &bad_log,
        r#"{"mnemonic":"LedareSimulate","commandArgs":["kernel","--output=x"],"targetLabel":"//a:p"}"#,
    )
    .unwrap();
    assert!(
        parse_execution_log(&bad_log, "u", &strings(&["//a:p"]))
            .unwrap_err()
            .contains("expected exactly 1 '--request=<path>'")
    );
}

#[test]
fn cli_end_to_end_pairing_list_and_compare() {
    let dir = TestDir::new("cli-pairing-e2e");
    let workspace = dir.path().join("ws");
    let workdir = dir.path().join("cwd");
    let out_root = dir.path().join("bazel-bin");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&workdir).unwrap();

    let (nom, nom_d) = make_normal_request("1.8");
    let (mc_b, mc_b_d, s_b, seams_b) = make_dealt_mc_request("1.8", &[("0.1", "0.2")], true);
    let (mc_a, mc_a_d, s_a, seams_a) = make_dealt_mc_request("1.8", &[("0.1234", "-0.5678")], true);

    let write_pool_tree =
        |sub: &Path, mc_req: &BuffaSessionRequest, mc_d: &str, s: u32, seams: &[u32]| {
            let p = sub.join("blocks/ota/ota_simulations");
            let nom_bytes = nom.encode_to_vec();
            let mc_bytes = mc_req.encode_to_vec();
            write_bytes(&p.join(format!("requests_0/{nom_d}.binpb")), &nom_bytes);
            write_bytes(
                &p.join(format!("mismatch_requests_0/{mc_d}.binpb")),
                &mc_bytes,
            );
            let plan = Preparation {
                identity: "id-ota".to_string(),
                invocations: vec![
                    PreparedInvocation {
                        id: "mc/0/off/1".to_string(),
                        complete: true,
                        sessions: vec![PreparedSession {
                            digest: mc_d.to_string(),
                            seed: 1,
                            commands: vec!["op".to_string()],
                            plot_prefixes: vec!["operating point".to_string()],
                            mismatch_models: true,
                            shared: s,
                            seams: seams.to_vec(),
                            ..Default::default()
                        }],
                        stages: 1,
                        ..Default::default()
                    },
                    PreparedInvocation {
                        id: "nom/0/op/0".to_string(),
                        complete: true,
                        sessions: vec![PreparedSession {
                            digest: nom_d.to_string(),
                            seed: 0,
                            commands: vec!["op".to_string()],
                            plot_prefixes: vec!["operating point".to_string()],
                            mismatch_models: false,
                            ..Default::default()
                        }],
                        stages: 1,
                        ..Default::default()
                    },
                ],
                seen_requests: vec![nom_d.clone()],
                seen_mismatch_requests: vec![mc_d.to_string()],
                ..Default::default()
            };
            let pbytes = plan.encode_to_vec();
            write_bytes(&p.join("stage_0.binpb"), &pbytes);
            write_bytes(&p.join("stage_1.binpb"), &pbytes);
            (
                sha256_hex(&pbytes),
                sha256_hex(&nom_bytes),
                sha256_hex(&mc_bytes),
            )
        };

    let b_root = out_root.join("before");
    let a_root = out_root.join("after");
    let (b_psha, b_nsha, b_msha) = write_pool_tree(&b_root, &mc_b, &mc_b_d, s_b, &seams_b);
    let (a_psha, a_nsha, a_msha) = write_pool_tree(&a_root, &mc_a, &mc_a_d, s_a, &seams_a);

    let fake_bazel = dir.path().join("fake_bazel_pairing.sh");
    let script = format!(
        r#"#!/bin/sh
set -eu
cmd="$1"
shift
if [ "$cmd" = "query" ]; then
  case "$*" in
    *_stage_results*) printf '%s\n' "//blocks/ota:ota_simulations_results_0" "//blocks/other:other_results_0" ;;
    *) printf '%s\n' "spec_simulations rule //blocks/ota:ota_simulations" ;;
  esac
  exit 0
fi
if [ "$cmd" = "build" ]; then
  bep=""
  elog=""
  has_ga=0
  for arg in "$@"; do
    case "$arg" in
      --build_event_json_file=*) bep="${{arg#*=}}" ;;
      --execution_log_json_file=*) elog="${{arg#*=}}" ;;
      --output_groups=+gate_artifacts) has_ga=1 ;;
    esac
  done
  [ "$has_ga" = "1" ]
  [ -n "$elog" ]
  if [ "$PHASE" = "before" ]; then
    root="{b_root}"
    psha="{b_psha}"
    nsha="{b_nsha}"
    msha="{b_msha}"
    mcd="{mc_b_d}"
    uuid="uuid-before-001"
    : > "$elog"
  else
    root="{a_root}"
    psha="{a_psha}"
    nsha="{a_nsha}"
    msha="{a_msha}"
    mcd="{mc_a_d}"
    uuid="uuid-after-002"
    cat > "$elog" <<EOF_LOG
{{"mnemonic":"LedareSimulate","commandArgs":["kernel","--request=bazel-out/cfg/bin/ledare/sim/sessions/solve/mismatch_requests/$mcd.binpb"],"targetLabel":"//ledare/sim/sessions:solve","cacheHit":false}}
EOF_LOG
  fi
  cat > "$bep" <<EOF_BEP
{{"id":{{"started":{{}}}},"started":{{"uuid":"$uuid"}}}}
{{"id":{{"namedSet":{{"id":"res"}}}},"namedSetOfFiles":{{"files":[{{"name":"ledare/sim/sessions/solve/results/{nom_d}/session.binpb"}},{{"name":"ledare/sim/sessions/solve/results/{nom_d}/0_0.arrow"}},{{"name":"ledare/sim/sessions/solve/mismatch_results/$mcd/0_0.arrow"}},{{"name":"ledare/sim/sessions/solve/mismatch_results/$mcd/session.binpb"}}]}}}}{nl}{{"id":{{"namedSet":{{"id":"def"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/ota_simulations/stage_1.binpb","uri":"file://$root/blocks/ota/ota_simulations/stage_1.binpb","digest":"$psha"}}],"fileSets":[{{"id":"res"}}]}}}}{nl}{{"id":{{"namedSet":{{"id":"ga"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/ota_simulations/stage_0.binpb","uri":"file://$root/blocks/ota/ota_simulations/stage_0.binpb","digest":"$psha"}},{{"name":"blocks/ota/ota_simulations/stage_1.binpb","uri":"file://$root/blocks/ota/ota_simulations/stage_1.binpb","digest":"$psha"}},{{"name":"blocks/ota/ota_simulations/requests_0/{nom_d}.binpb","uri":"file://$root/blocks/ota/ota_simulations/requests_0/{nom_d}.binpb","digest":"$nsha"}},{{"name":"blocks/ota/ota_simulations/mismatch_requests_0/$mcd.binpb","uri":"file://$root/blocks/ota/ota_simulations/mismatch_requests_0/$mcd.binpb","digest":"$msha"}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_simulations_results_0"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"res"}}]}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_simulations"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"def"}}]}},{{"name":"gate_artifacts","fileSets":[{{"id":"ga"}}]}}]}}}}
EOF_BEP
  exit 0
fi
exit 9
"#,
        b_root = b_root.display(),
        a_root = a_root.display(),
        nl = "\n",
    );
    write_executable(&fake_bazel, &script);

    let env_before = [(OsString::from("PHASE"), OsString::from("before"))];
    let ctx_before = Context {
        workspace: Some(workspace.clone()),
        working_dir: workdir.clone(),
        bazel: fake_bazel.as_os_str().to_os_string(),
        extra_env: &env_before,
        kill_grace: Duration::from_secs(5),
    };
    let mut out_b = Vec::new();
    let mut err_b = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&["list", "--pairing", "--output=before.binpb"]),
            &ctx_before,
            &mut out_b,
            &mut err_b,
        ),
        0,
        "stderr: {}",
        String::from_utf8_lossy(&err_b)
    );
    assert!(
        String::from_utf8_lossy(&out_b).contains("0 LedareSimulate"),
        "{}",
        String::from_utf8_lossy(&out_b)
    );
    // Verify binary listing round-trips through load_listing and decode_listing_binpb.
    let loaded = load_listing(&workdir.join("before.binpb")).unwrap();
    assert_eq!(loaded.invocation_id, "uuid-before-001");
    assert_eq!(
        decode_listing_binpb(&fs::read(workdir.join("before.binpb")).unwrap()).unwrap(),
        loaded
    );
    // Also verify BEP pairing parser directly rejects missing started.uuid.
    let no_uuid_bep = dir.path().join("no_uuid.json");
    fs::write(&no_uuid_bep, "{}\n").unwrap();
    assert!(
        parse_build_events_pairing(&no_uuid_bep, &strings(&["//blocks/ota:ota_simulations"]))
            .unwrap_err()
            .contains("missing started.uuid")
    );

    let env_after = [(OsString::from("PHASE"), OsString::from("after"))];
    let ctx_after = Context {
        workspace: Some(workspace),
        working_dir: workdir,
        bazel: fake_bazel.as_os_str().to_os_string(),
        extra_env: &env_after,
        kill_grace: Duration::from_secs(5),
    };
    let mut out_a = Vec::new();
    let mut err_a = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&["list", "--pairing", "--output=after.binpb"]),
            &ctx_after,
            &mut out_a,
            &mut err_a,
        ),
        0,
        "stderr: {}",
        String::from_utf8_lossy(&err_a)
    );
    assert!(
        String::from_utf8_lossy(&out_a).contains("1 LedareSimulate: 0 cache_hit, 1 executed"),
        "{}",
        String::from_utf8_lossy(&out_a)
    );

    // Strict compare on identical binary pairing listing passes.
    assert_eq!(
        execute(
            &os_strings(&["compare", "before.binpb", "before.binpb"]),
            &ctx_after,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        0
    );
    // Strict compare on changed dealt value fails.
    assert_eq!(
        execute(
            &os_strings(&["compare", "before.binpb", "after.binpb"]),
            &ctx_after,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        1
    );
    // Compare with --allow-dealt-mismatch=spec passes and reports execution log.
    let mut cmp_out = Vec::new();
    let mut cmp_err = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&[
                "compare",
                "--allow-dealt-mismatch=spec",
                "before.binpb",
                "after.binpb",
            ]),
            &ctx_after,
            &mut cmp_out,
            &mut cmp_err,
        ),
        0,
        "stderr: {}",
        String::from_utf8_lossy(&cmp_err)
    );
    let cmp_text = String::from_utf8_lossy(&cmp_out);
    assert!(
        cmp_text.contains("dealt mismatch changed (allowed)"),
        "{cmp_text}"
    );
    assert!(cmp_text.contains("0 cache_hit, 1 executed"), "{cmp_text}");

    // Compare with mismatched scope (=symmetry) fails.
    assert_eq!(
        execute(
            &os_strings(&[
                "compare",
                "--allow-dealt-mismatch=symmetry",
                "before.binpb",
                "after.binpb",
            ]),
            &ctx_after,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        1
    );
    // Compare with forbidden scope (=signoff) exits 2 (usage error).
    assert_eq!(
        execute(
            &os_strings(&[
                "compare",
                "--allow-dealt-mismatch=signoff",
                "before.binpb",
                "after.binpb",
            ]),
            &ctx_after,
            &mut Vec::new(),
            &mut Vec::new(),
        ),
        2
    );
}

#[test]
fn pairing_rejects_fixed_parameter_override_outside_seeded_draw_block() {
    let dir = TestDir::new("fixed-override");
    let (base_req, _, _, _) = make_dealt_mc_request("1.8", &[("0.5", "-1.25")], false);

    // Helper that injects `extra_lines` right after a target needle in `base_req`.
    let with_extra = |req: &BuffaSessionRequest, needle: &str, extra: &str| {
        let mut r = req.clone();
        assert!(r.deck.contains(needle));
        r.deck = r.deck.replacen(needle, &format!("{needle}{extra}"), 1);
        let d = sha256_hex(&r.encode_to_vec());
        (r, d)
    };

    // Case 1: Fixed override `alterparam ledare_mm_0=0.125` + `mc_source` added
    // after `save v(in)` (outside the seeded draw block). Changing 0.125 -> 0.250
    // while keeping original draws identical must fail pairing!
    let (ov_b, d_ov_b) = with_extra(
        &base_req,
        "mc_source\nsave v(in)\n",
        "alterparam ledare_mm_0=0.125\nmc_source\n",
    );
    let (ov_a, d_ov_a) = with_extra(
        &base_req,
        "mc_source\nsave v(in)\n",
        "alterparam ledare_mm_0=0.250\nmc_source\n",
    );
    let m_ov_b = analyze_mismatch_member(&d_ov_b, &ov_b, 0, &[]).unwrap();
    let m_ov_a = analyze_mismatch_member(&d_ov_a, &ov_a, 0, &[]).unwrap();
    assert!(m_ov_b.dealt_mc_eligible);
    assert!(m_ov_a.dealt_mc_eligible);
    // Only the 2 seeded draw values are stripped, never the fixed override.
    assert_eq!(m_ov_b.dealt_values_stripped, 2);
    assert_eq!(m_ov_a.dealt_values_stripped, 2);
    assert_ne!(
        m_ov_b.normalized_request_sha256,
        m_ov_a.normalized_request_sha256
    );

    let (pool_ov_b, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("ov_b"),
        "//blocks/res:res_gf180mcuD_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-res",
        None,
        &[("m0", &ov_b, &d_ov_b, 0, &[], 1, true)],
        false,
        None,
    );
    let (pool_ov_a, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("ov_a"),
        "//blocks/res:res_gf180mcuD_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-res",
        None,
        &[("m0", &ov_a, &d_ov_a, 0, &[], 1, true)],
        false,
        None,
    );
    let list_ov_b = make_pairing_listing(vec![pool_ov_b], "inv-ov-b", vec![]);
    let list_ov_a = make_pairing_listing(
        vec![pool_ov_a],
        "inv-ov-a",
        vec![sim_action(
            &format!("ledare/sim/sessions/solve/mismatch_requests/{d_ov_a}.binpb"),
            "//ledare/sim/sessions:solve",
            false,
        )],
    );
    let cmp = compare_listings(
        &list_ov_b,
        &list_ov_a,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp.passed(), "changed fixed override after save must fail");
    assert!(
        cmp.pairing_diffs
            .iter()
            .any(|d| d.contains("normalized request differs")),
        "{:?}",
        cmp.pairing_diffs
    );

    // Keeping the fixed override at 0.125 while changing only a seeded draw
    // value passes (strictly compared fixed override matches).
    let (changed_draw, _, _, _) = make_dealt_mc_request("1.8", &[("0.9", "-1.25")], false);
    let (ov_same, d_ov_same) = with_extra(
        &changed_draw,
        "mc_source\nsave v(in)\n",
        "alterparam ledare_mm_0=0.125\nmc_source\n",
    );
    let m_ov_same = analyze_mismatch_member(&d_ov_same, &ov_same, 0, &[]).unwrap();
    assert!(m_ov_same.dealt_mc_eligible);
    assert_eq!(m_ov_same.dealt_values_stripped, 2);
    assert_eq!(
        m_ov_b.normalized_request_sha256,
        m_ov_same.normalized_request_sha256
    );

    // Case 2: Fixed override `alterparam ledare_mm_0=0.125` + `mc_source` placed
    // directly after the seeded draw block's `mc_source` (before `save v(in)`).
    // That breaks the compiler draw block structure (`mc_source` -> `save`), so
    // it is not eligible and strips nothing; changing 0.125 -> 0.250 fails!
    let (mid_b, d_mid_b) = with_extra(
        &base_req,
        "mc_source\n",
        "alterparam ledare_mm_0=0.125\nmc_source\n",
    );
    let (mid_a, d_mid_a) = with_extra(
        &base_req,
        "mc_source\n",
        "alterparam ledare_mm_0=0.250\nmc_source\n",
    );
    let m_mid_b = analyze_mismatch_member(&d_mid_b, &mid_b, 0, &[]).unwrap();
    let m_mid_a = analyze_mismatch_member(&d_mid_a, &mid_a, 0, &[]).unwrap();
    assert!(!m_mid_b.dealt_mc_eligible);
    assert!(!m_mid_a.dealt_mc_eligible);
    assert_eq!(m_mid_b.dealt_values_stripped, 0);
    assert_eq!(m_mid_a.dealt_values_stripped, 0);
    assert_ne!(
        m_mid_b.normalized_request_sha256,
        m_mid_a.normalized_request_sha256
    );

    // Case 3: Forged extra `setseed 99` draw block or duplicate `setseed 1`
    // block after `save v(in)` is not eligible (0 stripped) and fails if changed.
    let (forged_99, d_f99) = with_extra(
        &base_req,
        "mc_source\nsave v(in)\n",
        "setseed 99\nalterparam ledare_sign=1\nalterparam ledare_mm_0=0.125\nmc_source\nsave v(in)\n",
    );
    let m_f99 = analyze_mismatch_member(&d_f99, &forged_99, 0, &[]).unwrap();
    assert!(!m_f99.dealt_mc_eligible);
    assert_eq!(m_f99.dealt_values_stripped, 0);

    let (dup_s1, d_ds1) = with_extra(
        &base_req,
        "mc_source\nsave v(in)\n",
        "setseed 1\nalterparam ledare_sign=1\nalterparam ledare_mm_0=0.125\nmc_source\nsave v(in)\n",
    );
    let m_ds1 = analyze_mismatch_member(&d_ds1, &dup_s1, 0, &[]).unwrap();
    assert!(!m_ds1.dealt_mc_eligible);
    assert_eq!(m_ds1.dealt_values_stripped, 0);
}

#[test]
fn pairing_rejects_independent_reorder_of_combined_sessions() {
    let dir = TestDir::new("combined-reorder");
    // Build two separate eligible mismatch combined groups in stage 0 (different
    // shared lines so each merges into its own CombinedSession), carried forward
    // into stage 1.
    let (a1, da1, sa1, seams_a1) = make_dealt_mc_request("1.0", &[("0.1", "0.2")], true);
    let (a2, da2, sa2, seams_a2) = make_dealt_mc_request("2.0", &[("0.1", "0.2")], true);
    let (b1, db1, sb1, seams_b1) = make_dealt_mc_request("1.0", &[("0.3", "0.4")], true);
    let (b2, db2, sb2, seams_b2) = make_dealt_mc_request("2.0", &[("0.3", "0.4")], true);

    let mut group_a_members = vec![
        (da1.clone(), &a1, sa1, &seams_a1),
        (da2.clone(), &a2, sa2, &seams_a2),
    ];
    group_a_members.sort_by(|x, y| x.0.cmp(&y.0));
    let mut group_b_members = vec![
        (db1.clone(), &b1, sb1, &seams_b1),
        (db2.clone(), &b2, sb2, &seams_b2),
    ];
    group_b_members.sort_by(|x, y| x.0.cmp(&y.0));

    let make_cs = |members: &[(String, &BuffaSessionRequest, u32, &Vec<u32>)]| {
        let prost_members: Vec<preparation_merge::Member> = members
            .iter()
            .map(|(_, req, sh, sm)| (buffa_to_prost(req), *sh, (*sm).clone()))
            .collect();
        let (comb, shared_outputs) = preparation_merge::combined_request(&prost_members).unwrap();
        let bytes = comb.encode_to_vec();
        let digest = sha256_hex(&bytes);
        let cs = CombinedSession {
            digest: digest.clone(),
            members: members.iter().map(|(d, _, _, _)| d.clone()).collect(),
            mismatch_models: true,
            shared_outputs,
            ..Default::default()
        };
        (cs, bytes)
    };
    let (cs_a, bytes_a) = make_cs(&group_a_members);
    let (cs_b, bytes_b) = make_cs(&group_b_members);

    let mut ordered = [(cs_a, bytes_a), (cs_b, bytes_b)];
    ordered.sort_by(|x, y| x.0.members.cmp(&y.0.members));

    let build_pool =
        |sub: &str, combined_vec: Vec<CombinedSession>, combined_files: &[(&str, &[u8])]| {
            let root = dir.path().join(sub);
            let mut invocations_s0 = Vec::new();
            for (id, d, sh, sm) in [
                ("ga0", &da1, sa1, &seams_a1),
                ("ga1", &da2, sa2, &seams_a2),
                ("gb0", &db1, sb1, &seams_b1),
                ("gb1", &db2, sb2, &seams_b2),
            ] {
                invocations_s0.push(PreparedInvocation {
                    id: id.to_string(),
                    state: MessageField::some(WorkflowState {
                        type_name: "mc".to_string(),
                        payload: id.as_bytes().to_vec(),
                        ..Default::default()
                    }),
                    complete: false,
                    sessions: vec![PreparedSession {
                        digest: d.clone(),
                        seed: 1,
                        mismatch_models: true,
                        shared: sh,
                        seams: sm.clone(),
                        ..Default::default()
                    }],
                    stages: 1,
                    ..Default::default()
                });
            }
            invocations_s0.sort_by(|x, y| x.id.cmp(&y.id));
            let mut seen_mm = vec![da1.clone(), da2.clone(), db1.clone(), db2.clone()];
            seen_mm.sort();

            let plan_s0 = Preparation {
                identity: "id-dac".to_string(),
                invocations: invocations_s0.clone(),
                seen_mismatch_requests: seen_mm.clone(),
                combined: combined_vec.clone(),
                ..Default::default()
            };
            let mut invocations_s1 = invocations_s0;
            for inv in &mut invocations_s1 {
                inv.complete = true;
            }
            let plan_s1 = Preparation {
                identity: "id-dac".to_string(),
                invocations: invocations_s1,
                seen_mismatch_requests: seen_mm,
                combined: combined_vec,
                ..Default::default()
            };

            let mut stage_manifests = BTreeMap::new();
            stage_manifests.insert(
                0,
                write_bep_file(&root.join("stage_0.binpb"), &plan_s0.encode_to_vec()),
            );
            stage_manifests.insert(
                1,
                write_bep_file(&root.join("stage_1.binpb"), &plan_s1.encode_to_vec()),
            );
            let mut mm_map_0 = BTreeMap::new();
            let mut res_mm_0 = BTreeSet::new();
            for &(digest, bytes) in combined_files {
                let name = format!("{digest}.binpb");
                mm_map_0.insert(
                    name.clone(),
                    write_bep_file(&root.join("mm0").join(&name), bytes),
                );
                res_mm_0.insert(name);
            }
            let mut requests = BTreeMap::new();
            requests.insert(0, BTreeMap::new());
            requests.insert(1, BTreeMap::new());
            let mut mismatch_requests = BTreeMap::new();
            mismatch_requests.insert(0, mm_map_0);
            mismatch_requests.insert(1, BTreeMap::new());
            let mut default_results = BTreeMap::new();
            default_results.insert(0, BTreeSet::new());
            let mut default_mismatch_results = BTreeMap::new();
            default_mismatch_results.insert(0, res_mm_0);

            let artifacts = PairingPoolArtifacts {
                final_stage: 1,
                stage_manifests,
                requests,
                mismatch_requests,
                default_results,
                default_mismatch_results,
            };
            inspect_pool_pairing(
                "//blocks/current_dac:current_dac_sky130A_simulations",
                PoolKind::SPEC_SIMULATIONS,
                &artifacts,
            )
            .unwrap()
        };

    let files = [
        (ordered[0].0.digest.as_str(), ordered[0].1.as_slice()),
        (ordered[1].0.digest.as_str(), ordered[1].1.as_slice()),
    ];
    let pool_ok = build_pool(
        "ok",
        vec![ordered[0].0.clone(), ordered[1].0.clone()],
        &files,
    );
    // Swap the two eligible CombinedSession entries in stage 0 AND stage 1's
    // carried-forward prefix while keeping every request/member digest identical.
    let pool_swapped = build_pool(
        "swapped",
        vec![ordered[1].0.clone(), ordered[0].0.clone()],
        &files,
    );

    let list_ok = make_pairing_listing(vec![pool_ok], "inv-ok", vec![]);
    let list_swapped = make_pairing_listing(vec![pool_swapped], "inv-swapped", vec![]);

    // Strict comparison reports 2 plan differences (stage 0 and stage 1).
    let strict_cmp = compare_listings(
        &list_ok,
        &list_swapped,
        &AllowIdentityChanges::none(),
        &AllowDealtMismatch::none(),
    )
    .unwrap();
    assert!(!strict_cmp.passed());
    assert_eq!(strict_cmp.plan_diffs.len(), 2);

    // Pairing comparison must ALSO fail because the raw slice violates
    // `preparation_merge` order on both stage 0 and stage 1!
    let pair_cmp = compare_listings(
        &list_ok,
        &list_swapped,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(
        !pair_cmp.passed(),
        "independent swap of two eligible CombinedSession entries must fail pairing"
    );
    assert!(
        pair_cmp
            .pairing_diffs
            .iter()
            .any(|d| d.contains("stage_0") && d.contains("preparation_merge order")),
        "{:?}",
        pair_cmp.pairing_diffs
    );
    assert!(
        pair_cmp
            .pairing_diffs
            .iter()
            .any(|d| d.contains("stage_1") && d.contains("preparation_merge order")),
        "{:?}",
        pair_cmp.pairing_diffs
    );
}

#[test]
fn pairing_accepts_valid_digest_driven_reorder_in_mixed_combined_slice() {
    let dir = TestDir::new("mixed-slice-cross");

    // Ineligible mismatch_models == true combined group (0 dealt draws, odd
    // seams, like resistor_declined with shared operating points). Held
    // byte-identical across before and after.
    let (f1, df1, sf1, seams_f1) = make_dealt_mc_request("1.0", &[], true);
    let (f2, df2, sf2, seams_f2) = make_dealt_mc_request("2.0", &[], true);
    assert!(
        !analyze_mismatch_member(&df1, &f1, sf1, &seams_f1)
            .unwrap()
            .dealt_mc_eligible
    );
    assert!(
        !analyze_mismatch_member(&df2, &f2, sf2, &seams_f2)
            .unwrap()
            .dealt_mc_eligible
    );
    let fixed_min = std::cmp::min(df1.as_str(), df2.as_str()).to_string();

    // Deterministically find two dealt-value pairs for the neighboring eligible
    // combined group so that before's first member digest < fixed_min < after's
    // first member digest, causing `preparation_merge` to move the fixed group
    // from index 1 to index 0!
    let mut before_elig = None;
    let mut after_elig = None;
    for i in 1u32..5000 {
        let v1 = format!("0.{i}");
        let v2 = format!("-0.{i}");
        let (e1, de1, se1, seams_e1) = make_dealt_mc_request("1.0", &[(&v1, &v2)], true);
        let (e2, de2, se2, seams_e2) = make_dealt_mc_request("2.0", &[(&v1, &v2)], true);
        let first_d = std::cmp::min(de1.as_str(), de2.as_str()).to_string();
        if before_elig.is_none() && first_d < fixed_min {
            before_elig = Some((e1, de1, se1, seams_e1, e2, de2, se2, seams_e2));
        } else if after_elig.is_none() && first_d > fixed_min {
            after_elig = Some((e1, de1, se1, seams_e1, e2, de2, se2, seams_e2));
        }
        if before_elig.is_some() && after_elig.is_some() {
            break;
        }
    }
    let (eb1, deb1, seb1, seams_eb1, eb2, deb2, seb2, seams_eb2) =
        before_elig.expect("found before eligible pair < fixed_min");
    let (ea1, dea1, sea1, seams_ea1, ea2, dea2, sea2, seams_ea2) =
        after_elig.expect("found after eligible pair > fixed_min");

    let make_cs = |m1: (&str, &BuffaSessionRequest, u32, &Vec<u32>),
                   m2: (&str, &BuffaSessionRequest, u32, &Vec<u32>)| {
        let mut members = [m1, m2];
        members.sort_by(|x, y| x.0.cmp(y.0));
        let prost_members: Vec<preparation_merge::Member> = members
            .iter()
            .map(|(_, req, sh, sm)| (buffa_to_prost(req), *sh, (*sm).clone()))
            .collect();
        let (comb, shared_outputs) = preparation_merge::combined_request(&prost_members).unwrap();
        let bytes = comb.encode_to_vec();
        let digest = sha256_hex(&bytes);
        let cs = CombinedSession {
            digest,
            members: members
                .iter()
                .map(|(d, _, _, _)| (*d).to_string())
                .collect(),
            mismatch_models: true,
            shared_outputs,
            ..Default::default()
        };
        (cs, bytes)
    };

    let (cs_fixed, bytes_fixed) = make_cs((&df1, &f1, sf1, &seams_f1), (&df2, &f2, sf2, &seams_f2));
    let (cs_elig_b, bytes_elig_b) = make_cs(
        (&deb1, &eb1, seb1, &seams_eb1),
        (&deb2, &eb2, seb2, &seams_eb2),
    );
    let (cs_elig_a, bytes_elig_a) = make_cs(
        (&dea1, &ea1, sea1, &seams_ea1),
        (&dea2, &ea2, sea2, &seams_ea2),
    );

    // Confirm the merge-order crossing: before is [elig, fixed], after is [fixed, elig].
    assert!(cs_elig_b.members < cs_fixed.members);
    assert!(cs_fixed.members < cs_elig_a.members);

    let build_mixed_pool =
        |sub: &str,
         e1_d: &str,
         e1_sh: u32,
         e1_sm: &[u32],
         e2_d: &str,
         e2_sh: u32,
         e2_sm: &[u32],
         f1_d: &str,
         f1_sh: u32,
         f1_sm: &[u32],
         f2_d: &str,
         f2_sh: u32,
         f2_sm: &[u32],
         combined_items: Vec<(CombinedSession, Vec<u8>)>| {
            let root = dir.path().join(sub);
            let mut combined_sorted = combined_items;
            combined_sorted.sort_by(|x, y| x.0.members.cmp(&y.0.members));
            let combined_vec: Vec<CombinedSession> =
                combined_sorted.iter().map(|(cs, _)| cs.clone()).collect();

            let mut invocations_s0 = Vec::new();
            for (id, d, sh, sm) in [
                ("e0", e1_d, e1_sh, e1_sm),
                ("e1", e2_d, e2_sh, e2_sm),
                ("f0", f1_d, f1_sh, f1_sm),
                ("f1", f2_d, f2_sh, f2_sm),
            ] {
                invocations_s0.push(PreparedInvocation {
                    id: id.to_string(),
                    state: MessageField::some(WorkflowState {
                        type_name: "mc".to_string(),
                        payload: id.as_bytes().to_vec(),
                        ..Default::default()
                    }),
                    complete: false,
                    sessions: vec![PreparedSession {
                        digest: d.to_string(),
                        seed: 1,
                        mismatch_models: true,
                        shared: sh,
                        seams: sm.to_vec(),
                        ..Default::default()
                    }],
                    stages: 1,
                    ..Default::default()
                });
            }
            invocations_s0.sort_by(|x, y| x.id.cmp(&y.id));
            let mut seen_mm = vec![
                e1_d.to_string(),
                e2_d.to_string(),
                f1_d.to_string(),
                f2_d.to_string(),
            ];
            seen_mm.sort();

            let plan_s0 = Preparation {
                identity: "id-dac".to_string(),
                invocations: invocations_s0.clone(),
                seen_mismatch_requests: seen_mm.clone(),
                combined: combined_vec.clone(),
                ..Default::default()
            };
            let mut invocations_s1 = invocations_s0;
            for inv in &mut invocations_s1 {
                inv.complete = true;
            }
            let plan_s1 = Preparation {
                identity: "id-dac".to_string(),
                invocations: invocations_s1,
                seen_mismatch_requests: seen_mm,
                combined: combined_vec,
                ..Default::default()
            };

            let mut stage_manifests = BTreeMap::new();
            stage_manifests.insert(
                0,
                write_bep_file(&root.join("stage_0.binpb"), &plan_s0.encode_to_vec()),
            );
            stage_manifests.insert(
                1,
                write_bep_file(&root.join("stage_1.binpb"), &plan_s1.encode_to_vec()),
            );
            let mut mm_map_0 = BTreeMap::new();
            let mut res_mm_0 = BTreeSet::new();
            for (cs, bytes) in &combined_sorted {
                let name = format!("{}.binpb", cs.digest);
                mm_map_0.insert(
                    name.clone(),
                    write_bep_file(&root.join("mm0").join(&name), bytes),
                );
                res_mm_0.insert(name);
            }
            let mut requests = BTreeMap::new();
            requests.insert(0, BTreeMap::new());
            requests.insert(1, BTreeMap::new());
            let mut mismatch_requests = BTreeMap::new();
            mismatch_requests.insert(0, mm_map_0);
            mismatch_requests.insert(1, BTreeMap::new());
            let mut default_results = BTreeMap::new();
            default_results.insert(0, BTreeSet::new());
            let mut default_mismatch_results = BTreeMap::new();
            default_mismatch_results.insert(0, res_mm_0);

            let artifacts = PairingPoolArtifacts {
                final_stage: 1,
                stage_manifests,
                requests,
                mismatch_requests,
                default_results,
                default_mismatch_results,
            };
            inspect_pool_pairing(
                "//blocks/current_dac:current_dac_sky130A_simulations",
                PoolKind::SPEC_SIMULATIONS,
                &artifacts,
            )
            .unwrap()
        };

    let pool_before = build_mixed_pool(
        "before",
        &deb1,
        seb1,
        &seams_eb1,
        &deb2,
        seb2,
        &seams_eb2,
        &df1,
        sf1,
        &seams_f1,
        &df2,
        sf2,
        &seams_f2,
        vec![
            (cs_elig_b.clone(), bytes_elig_b.clone()),
            (cs_fixed.clone(), bytes_fixed.clone()),
        ],
    );
    let pool_after = build_mixed_pool(
        "after",
        &dea1,
        sea1,
        &seams_ea1,
        &dea2,
        sea2,
        &seams_ea2,
        &df1,
        sf1,
        &seams_f1,
        &df2,
        sf2,
        &seams_f2,
        vec![
            (cs_fixed.clone(), bytes_fixed.clone()),
            (cs_elig_a.clone(), bytes_elig_a.clone()),
        ],
    );

    let list_before = make_pairing_listing(vec![pool_before], "inv-mixed-b", vec![]);
    let list_after = make_pairing_listing(
        vec![pool_after],
        "inv-mixed-a",
        vec![sim_action(
            &format!(
                "ledare/sim/sessions/solve/mismatch_requests/{}.binpb",
                cs_elig_a.digest
            ),
            "//ledare/sim/sessions:solve",
            false,
        )],
    );

    // 1. Passes with `--allow-dealt-mismatch=spec` across both stage 0 and stage 1!
    let cmp_pair = compare_listings(
        &list_before,
        &list_after,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(
        cmp_pair.passed(),
        "valid digest-driven crossing of ineligible group must pass:\n{}",
        cmp_pair.format_report()
    );
    assert_eq!(cmp_pair.dealt_mismatch_changes.len(), 1);
    assert_eq!(cmp_pair.dealt_mismatch_changes[0].changed_request_files, 1);

    // 2. Fails strictly without `--allow-dealt-mismatch`.
    let cmp_strict = compare_listings(
        &list_before,
        &list_after,
        &AllowIdentityChanges::none(),
        &AllowDealtMismatch::none(),
    )
    .unwrap();
    assert!(!cmp_strict.passed());
    assert_eq!(cmp_strict.plan_diffs.len(), 2);

    // 3. Fails even with `--allow-dealt-mismatch=spec` if the ineligible group's
    //    bytes change!
    let (fm1, dfm1, sfm1, seams_fm1) = make_dealt_mc_request("1.1", &[], true);
    let (fm2, dfm2, sfm2, seams_fm2) = make_dealt_mc_request("2.0", &[], true);
    let (cs_fixed_mut, bytes_fixed_mut) = make_cs(
        (&dfm1, &fm1, sfm1, &seams_fm1),
        (&dfm2, &fm2, sfm2, &seams_fm2),
    );
    let pool_mut = build_mixed_pool(
        "mut",
        &dea1,
        sea1,
        &seams_ea1,
        &dea2,
        sea2,
        &seams_ea2,
        &dfm1,
        sfm1,
        &seams_fm1,
        &dfm2,
        sfm2,
        &seams_fm2,
        vec![
            (cs_fixed_mut.clone(), bytes_fixed_mut),
            (cs_elig_a.clone(), bytes_elig_a),
        ],
    );
    let list_mut = make_pairing_listing(
        vec![pool_mut],
        "inv-mixed-mut",
        vec![
            sim_action(
                &format!(
                    "ledare/sim/sessions/solve/mismatch_requests/{}.binpb",
                    cs_elig_a.digest
                ),
                "//ledare/sim/sessions:solve",
                false,
            ),
            sim_action(
                &format!(
                    "ledare/sim/sessions/solve/mismatch_requests/{}.binpb",
                    cs_fixed_mut.digest
                ),
                "//ledare/sim/sessions:solve",
                false,
            ),
        ],
    );
    let cmp_mut = compare_listings(
        &list_before,
        &list_mut,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(
        !cmp_mut.passed(),
        "mutated ineligible group in mixed slice must fail pairing"
    );
}

#[test]
fn stage_results_query_expression_uses_pool_deps_for_single_pool_label() {
    let single_pool = strings(&["//blocks/ota:ota_sky130A_simulations"]);
    let expected_pools = query_expression(&single_pool);
    assert_eq!(
        stage_results_query_expression(&single_pool),
        format!(r#"kind("^_stage_results rule$", deps({expected_pools}))"#)
    );

    let default_pools = query_expression(&[]);
    assert_eq!(
        stage_results_query_expression(&[]),
        format!(r#"kind("^_stage_results rule$", deps({default_pools}))"#)
    );
}

#[test]
fn cli_pairing_scoped_to_one_pool_label_discovers_stage_results() {
    let dir = TestDir::new("cli-pairing-single-pool");
    let workspace = dir.path().join("ws");
    let workdir = dir.path().join("cwd");
    let out_root = dir.path().join("bazel-bin");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&workdir).unwrap();

    let (req0, d0) = make_normal_request("1.8");
    let (req1, d1) = make_normal_request("2.5");
    let pool_dir = out_root.join("blocks/ota/ota_simulations");
    let req0_bytes = req0.encode_to_vec();
    let req1_bytes = req1.encode_to_vec();
    write_bytes(
        &pool_dir.join(format!("requests_0/{d0}.binpb")),
        &req0_bytes,
    );
    write_bytes(
        &pool_dir.join(format!("requests_1/{d1}.binpb")),
        &req1_bytes,
    );

    let plan0 = Preparation {
        identity: "id-ota-2stage".to_string(),
        invocations: vec![PreparedInvocation {
            id: "nom/0/op/0".to_string(),
            complete: false,
            sessions: vec![PreparedSession {
                digest: d0.clone(),
                seed: 0,
                commands: vec!["op".to_string()],
                plot_prefixes: vec!["operating point".to_string()],
                ..Default::default()
            }],
            stages: 1,
            ..Default::default()
        }],
        seen_requests: vec![d0.clone()],
        ..Default::default()
    };
    let mut plan1 = plan0.clone();
    plan1.invocations[0].complete = true;
    plan1.invocations[0].stages = 2;
    plan1.invocations[0].sessions.push(PreparedSession {
        digest: d1.clone(),
        seed: 0,
        commands: vec!["op".to_string()],
        plot_prefixes: vec!["operating point".to_string()],
        ..Default::default()
    });
    plan1.seen_requests.push(d1.clone());
    plan1.seen_requests.sort();

    let p0_bytes = plan0.encode_to_vec();
    let p1_bytes = plan1.encode_to_vec();
    write_bytes(&pool_dir.join("stage_0.binpb"), &p0_bytes);
    write_bytes(&pool_dir.join("stage_1.binpb"), &p1_bytes);
    write_bytes(&pool_dir.join("stage_2.binpb"), &p1_bytes);

    let p0_sha = sha256_hex(&p0_bytes);
    let p1_sha = sha256_hex(&p1_bytes);
    let r0_sha = sha256_hex(&req0_bytes);
    let r1_sha = sha256_hex(&req1_bytes);

    let targets_capture = dir.path().join("captured_targets.txt");
    let fake_bazel = dir.path().join("fake_bazel_single.sh");
    let script = format!(
        r#"#!/bin/sh
set -eu
cmd="$1"
shift
if [ "$cmd" = "query" ]; then
  case "$*" in
    *_stage_results*)
      # Must discover stage results through deps(...) of the selected pool, not
      # by filtering the raw single-pool target pattern.
      case "$*" in
        *"deps("*"//blocks/ota:ota_simulations"*) ;;
        *) echo "stage query missing deps() on explicit pool: $*" >&2; exit 11 ;;
      esac
      printf '%s\n' \
        "//blocks/ota:ota_simulations_results_0" \
        "//blocks/ota:ota_simulations_results_1" \
        "//blocks/other:other_results_0"
      ;;
    *)
      printf '%s\n' "spec_simulations rule //blocks/ota:ota_simulations"
      ;;
  esac
  exit 0
fi
if [ "$cmd" = "build" ]; then
  bep=""
  elog=""
  tfile=""
  for arg in "$@"; do
    case "$arg" in
      --build_event_json_file=*) bep="${{arg#*=}}" ;;
      --execution_log_json_file=*) elog="${{arg#*=}}" ;;
      --target_pattern_file=*) tfile="${{arg#*=}}" ;;
    esac
  done
  cp "$tfile" "{targets_capture}"
  : > "$elog"
  cat > "$bep" <<EOF_BEP
{{"id":{{"started":{{}}}},"started":{{"uuid":"uuid-single-pool"}}}}
{{"id":{{"namedSet":{{"id":"res0"}}}},"namedSetOfFiles":{{"files":[{{"name":"ledare/sim/sessions/solve/results/{d0}/session.binpb"}}]}}}}{nl}{{"id":{{"namedSet":{{"id":"res1"}}}},"namedSetOfFiles":{{"files":[{{"name":"ledare/sim/sessions/solve/results/{d1}/session.binpb"}},{{"name":"ledare/sim/sessions/solve/results/{d1}/1_0.arrow"}}]}}}}{nl}{{"id":{{"namedSet":{{"id":"def"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/ota_simulations/stage_2.binpb","uri":"file://{root}/blocks/ota/ota_simulations/stage_2.binpb","digest":"{p1_sha}"}}]}}}}{nl}{{"id":{{"namedSet":{{"id":"ga"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/ota_simulations/stage_0.binpb","uri":"file://{root}/blocks/ota/ota_simulations/stage_0.binpb","digest":"{p0_sha}"}},{{"name":"blocks/ota/ota_simulations/stage_1.binpb","uri":"file://{root}/blocks/ota/ota_simulations/stage_1.binpb","digest":"{p1_sha}"}},{{"name":"blocks/ota/ota_simulations/stage_2.binpb","uri":"file://{root}/blocks/ota/ota_simulations/stage_2.binpb","digest":"{p1_sha}"}},{{"name":"blocks/ota/ota_simulations/requests_0/{d0}.binpb","uri":"file://{root}/blocks/ota/ota_simulations/requests_0/{d0}.binpb","digest":"{r0_sha}"}},{{"name":"blocks/ota/ota_simulations/requests_1/{d1}.binpb","uri":"file://{root}/blocks/ota/ota_simulations/requests_1/{d1}.binpb","digest":"{r1_sha}"}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_simulations_results_0"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"res0"}}]}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_simulations_results_1"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"res1"}}]}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_simulations"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"def"}}]}},{{"name":"gate_artifacts","fileSets":[{{"id":"ga"}}]}}]}}}}
EOF_BEP
  exit 0
fi
exit 9
"#,
        targets_capture = targets_capture.display(),
        root = out_root.display(),
        nl = "\n",
    );
    write_executable(&fake_bazel, &script);

    let ctx = Context {
        workspace: Some(workspace),
        working_dir: workdir.clone(),
        bazel: fake_bazel.as_os_str().to_os_string(),
        extra_env: &[],
        kill_grace: Duration::from_secs(5),
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&[
                "list",
                "--pairing",
                "--output=single.binpb",
                "//blocks/ota:ota_simulations",
            ]),
            &ctx,
            &mut out,
            &mut err,
        ),
        0,
        "stderr: {}",
        String::from_utf8_lossy(&err)
    );

    let built_targets: Vec<String> = fs::read_to_string(&targets_capture)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(
        built_targets,
        strings(&[
            "//blocks/ota:ota_simulations",
            "//blocks/ota:ota_simulations_results_0",
            "//blocks/ota:ota_simulations_results_1",
        ]),
        "ownership filter must keep only the selected pool's stage results"
    );

    let listing = load_listing(&workdir.join("single.binpb")).unwrap();
    assert_eq!(listing.pools.len(), 1);
    assert_eq!(listing.pools[0].label, "//blocks/ota:ota_simulations");
    assert_eq!(listing.pools[0].stages.len(), 3);
}

#[test]
fn execution_log_execute_once_keys_by_spawn_digest() {
    let dir = TestDir::new("exec-log-spawn-digest");
    let (r_b1, d_b1, s_b1, seams_b1) = make_dealt_mc_request("1.8", &[("0.1", "0.2")], true);
    let (r_a1, d_a1, s_a1, seams_a1) = make_dealt_mc_request("1.8", &[("0.3", "0.4")], true);
    let (r_b2, d_b2, s_b2, seams_b2) = make_dealt_mc_request("1.2", &[("0.5", "0.6")], true);
    let (r_a2, d_a2, s_a2, seams_a2) = make_dealt_mc_request("1.2", &[("0.7", "0.8")], true);

    let (pool_b, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("before"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-ota",
        None,
        &[
            ("mc/0/off/1", &r_b1, &d_b1, s_b1, &seams_b1, 1, true),
            ("mc/1/off/1", &r_b2, &d_b2, s_b2, &seams_b2, 1, true),
        ],
        false,
        None,
    );
    let (pool_a, _, _) = build_two_stage_pairing_pool(
        &dir.path().join("after"),
        "//blocks/ota:ota_simulations",
        PoolKind::SPEC_SIMULATIONS,
        "id-ota",
        None,
        &[
            ("mc/0/off/1", &r_a1, &d_a1, s_a1, &seams_a1, 1, true),
            ("mc/1/off/1", &r_a2, &d_a2, s_a2, &seams_a2, 1, true),
        ],
        false,
        None,
    );

    let p1 = format!("ledare/sim/sessions/solve/mismatch_requests/{d_a1}.binpb");
    let p2 = format!("ledare/sim/sessions/solve/mismatch_requests/{d_a2}.binpb");
    let solver = "//ledare/sim/sessions:solve";
    let before = make_pairing_listing(vec![pool_b], "inv-before", vec![]);

    // 1. Two executions of the same normalized request path under different
    //    spawn digests (e.g. distinct model inputs or unmapped configurations)
    //    must pass, while still counting both executions.
    let diff_digests = make_pairing_listing(
        vec![pool_a.clone()],
        "inv-after",
        vec![
            sim_action_with_digest(&p1, solver, false, "digest-models-a"),
            sim_action_with_digest(&p1, solver, false, "digest-models-b"),
            sim_action_with_digest(&p2, solver, false, "digest-p2"),
        ],
    );
    let ok = compare_listings(
        &before,
        &diff_digests,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    let ok_report = ok.format_report();
    assert!(ok.passed(), "{ok_report}");
    assert!(
        ok_report.contains("2 expected request path(s) covered by 3 matched")
            || ok_report.contains("2 expected request path(s), 3 matched spawn(s)"),
        "{ok_report}"
    );
    assert!(!ok_report.contains("1-to-1"), "{ok_report}");
    let log_ver = ok.execution_log.as_ref().unwrap();
    assert_eq!(log_ver.expected_paths, 2);
    assert_eq!(log_ver.matched_executed, 3);
    assert_eq!(log_ver.matched_cache_hits, 0);
    assert!(log_ver.duplicate_paths.is_empty());

    // 2. Two executions of the same request path under the SAME spawn digest
    //    must still fail as a duplicate.
    let same_digest = make_pairing_listing(
        vec![pool_a.clone()],
        "inv-after",
        vec![
            sim_action_with_digest(&p1, solver, false, "digest-models-a"),
            sim_action_with_digest(&p1, solver, false, "digest-models-a"),
            sim_action_with_digest(&p2, solver, false, "digest-p2"),
        ],
    );
    let dup = compare_listings(
        &before,
        &same_digest,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!dup.passed());
    let dup_log = dup.execution_log.as_ref().unwrap();
    assert_eq!(dup_log.duplicate_paths, vec![p1.clone()]);
    assert_eq!(dup_log.matched_cache_hits, 0);
    assert_eq!(dup_log.matched_executed, 3);
    let dup_report = dup.format_report();
    assert!(
        dup_report.contains(
            "2 expected request path(s), 3 matched spawn(s) (0 cache_hit, 3 executed), 0 unexpected, 0 missing, 1 duplicate, 0 target mismatch."
        ),
        "{dup_report}"
    );

    // 2b. Every matching spawn is counted in the matched-spawn total even when
    //     a spawn digest executes twice alongside a cache hit (4 matching
    //     spawns: 1 cache_hit + 3 executed, 1 duplicate).
    let same_digest_with_hit = make_pairing_listing(
        vec![pool_a.clone()],
        "inv-after",
        vec![
            sim_action_with_digest(&p1, solver, false, "digest-models-a"),
            sim_action_with_digest(&p1, solver, false, "digest-models-a"),
            sim_action_with_digest(&p1, solver, true, "digest-models-a"),
            sim_action_with_digest(&p2, solver, false, "digest-p2"),
        ],
    );
    let dup_with_hit = compare_listings(
        &before,
        &same_digest_with_hit,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!dup_with_hit.passed());
    let dup_with_hit_log = dup_with_hit.execution_log.as_ref().unwrap();
    assert_eq!(dup_with_hit_log.duplicate_paths, vec![p1.clone()]);
    assert_eq!(dup_with_hit_log.matched_cache_hits, 1);
    assert_eq!(dup_with_hit_log.matched_executed, 3);
    let dup_with_hit_report = dup_with_hit.format_report();
    assert!(
        dup_with_hit_report.contains(
            "2 expected request path(s), 4 matched spawn(s) (1 cache_hit, 3 executed), 0 unexpected, 0 missing, 1 duplicate, 0 target mismatch."
        ),
        "{dup_with_hit_report}"
    );

    // 3. Parsing Bazel's execution log JSON extracts `digest.hash` for two
    //    executions of the same mapped request path under distinct model
    //    digests, and passes verification.
    let log_with_digests = dir.path().join("exec_digests.json");
    fs::write(
        &log_with_digests,
        format!(
            r#"{{
  "mnemonic": "LedareSimulate",
  "commandArgs": [
    "kernel",
    "--request=bazel-out/cfg/bin/{p1}",
    "--model-root=bazel-out/cfg/bin/ledare/pdk/sky130A_mismatch_models"
  ],
  "targetLabel": "{solver}",
  "cacheHit": false,
  "digest": {{"hash": "aaaa1111", "sizeBytes": "146", "hashFunctionName": "SHA256"}}
}}
{{
  "mnemonic": "LedareSimulate",
  "commandArgs": [
    "kernel",
    "--request=bazel-out/cfg/bin/{p1}",
    "--model-root=bazel-out/cfg/bin/ledare/pdk/gf180mcuD_mismatch_models"
  ],
  "targetLabel": "{solver}",
  "cacheHit": false,
  "digest": {{"hash": "bbbb2222", "sizeBytes": "146", "hashFunctionName": "SHA256"}}
}}
{{
  "mnemonic": "LedareSimulate",
  "commandArgs": [
    "kernel",
    "--request=bazel-out/cfg/bin/{p2}",
    "--model-root=bazel-out/cfg/bin/ledare/pdk/sky130A_mismatch_models"
  ],
  "targetLabel": "{solver}",
  "cacheHit": false,
  "digest": {{"hash": "cccc3333", "sizeBytes": "146", "hashFunctionName": "SHA256"}}
}}"#
        ),
    )
    .unwrap();
    let parsed_digests = parse_execution_log(
        &log_with_digests,
        "inv-json-digests",
        &strings(&["//blocks/ota:ota_simulations"]),
    )
    .unwrap();
    assert_eq!(parsed_digests.simulate_actions.len(), 3);
    let parsed_pairs: BTreeSet<(&str, &str)> = parsed_digests
        .simulate_actions
        .iter()
        .map(|a| (a.request_path.as_str(), a.spawn_digest.as_str()))
        .collect();
    assert_eq!(
        parsed_pairs,
        BTreeSet::from([
            (p1.as_str(), "aaaa1111"),
            (p1.as_str(), "bbbb2222"),
            (p2.as_str(), "cccc3333"),
        ])
    );
    let after_digests = PoolListing {
        pools: vec![pool_a.clone()],
        invocation_id: "inv-json-digests".to_string(),
        execution_log: MessageField::some(parsed_digests),
        ..Default::default()
    };
    let cmp_digests = compare_listings(
        &before,
        &after_digests,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(cmp_digests.passed(), "{}", cmp_digests.format_report());

    // 4. When Bazel omits `digest` (e.g. a local build without disk/remote
    //    cache) and path mapping is off, distinct unmapped configurations for
    //    the same normalized request path derive distinct digests and pass,
    //    whereas two identical unmapped spawns derive the same digest and fail.
    let log_unmapped = dir.path().join("exec_unmapped.json");
    fs::write(
        &log_unmapped,
        format!(
            r#"{{
  "mnemonic": "LedareSimulate",
  "commandArgs": ["kernel", "--request=bazel-out/k8-fastbuild-ST-aaa/bin/{p1}"],
  "targetLabel": "{solver}",
  "cacheHit": false
}}
{{
  "mnemonic": "LedareSimulate",
  "commandArgs": ["kernel", "--request=bazel-out/k8-fastbuild-ST-bbb/bin/{p1}"],
  "targetLabel": "{solver}",
  "cacheHit": false
}}
{{
  "mnemonic": "LedareSimulate",
  "commandArgs": ["kernel", "--request=bazel-out/k8-fastbuild-ST-aaa/bin/{p2}"],
  "targetLabel": "{solver}",
  "cacheHit": false
}}"#
        ),
    )
    .unwrap();
    let parsed_unmapped = parse_execution_log(
        &log_unmapped,
        "inv-unmapped",
        &strings(&["//blocks/ota:ota_simulations"]),
    )
    .unwrap();
    let after_unmapped = PoolListing {
        pools: vec![pool_a.clone()],
        invocation_id: "inv-unmapped".to_string(),
        execution_log: MessageField::some(parsed_unmapped),
        ..Default::default()
    };
    let cmp_unmapped = compare_listings(
        &before,
        &after_unmapped,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(cmp_unmapped.passed(), "{}", cmp_unmapped.format_report());

    let log_unmapped_dup = dir.path().join("exec_unmapped_dup.json");
    fs::write(
        &log_unmapped_dup,
        format!(
            r#"{{
  "mnemonic": "LedareSimulate",
  "commandArgs": ["kernel", "--request=bazel-out/k8-fastbuild-ST-aaa/bin/{p1}"],
  "targetLabel": "{solver}",
  "cacheHit": false
}}
{{
  "mnemonic": "LedareSimulate",
  "commandArgs": ["kernel", "--request=bazel-out/k8-fastbuild-ST-aaa/bin/{p1}"],
  "targetLabel": "{solver}",
  "cacheHit": false
}}
{{
  "mnemonic": "LedareSimulate",
  "commandArgs": ["kernel", "--request=bazel-out/k8-fastbuild-ST-aaa/bin/{p2}"],
  "targetLabel": "{solver}",
  "cacheHit": false
}}"#
        ),
    )
    .unwrap();
    let parsed_unmapped_dup = parse_execution_log(
        &log_unmapped_dup,
        "inv-unmapped-dup",
        &strings(&["//blocks/ota:ota_simulations"]),
    )
    .unwrap();
    let after_unmapped_dup = PoolListing {
        pools: vec![pool_a.clone()],
        invocation_id: "inv-unmapped-dup".to_string(),
        execution_log: MessageField::some(parsed_unmapped_dup),
        ..Default::default()
    };
    let cmp_unmapped_dup = compare_listings(
        &before,
        &after_unmapped_dup,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp_unmapped_dup.passed());
    assert_eq!(
        cmp_unmapped_dup
            .execution_log
            .as_ref()
            .unwrap()
            .duplicate_paths,
        vec![p1.clone()]
    );

    // 5. Regression: two path-mapped, digest-less entries with identical
    //    commandArgs (including mapped `--output`), env and inputs, whose
    //    `listedOutputs` carry different unmapped configuration prefixes,
    //    must derive the same execution key and fail as a duplicate.
    let out1 = format!("ledare/sim/sessions/solve/mismatch_results/{d_a1}/session.binpb");
    let out2 = format!("ledare/sim/sessions/solve/mismatch_results/{d_a2}/session.binpb");
    let log_mapped_listed_outputs = dir.path().join("exec_mapped_listed_outputs.json");
    fs::write(
        &log_mapped_listed_outputs,
        format!(
            r#"{{
  "mnemonic": "LedareSimulate",
  "commandArgs": [
    "kernel",
    "--request=bazel-out/cfg/bin/{p1}",
    "--output=bazel-out/cfg/bin/{out1}",
    "--model-root=bazel-out/cfg/bin/ledare/pdk/sky130A_mismatch_models"
  ],
  "environmentVariables": [{{"name": "LEDARE_WORKERS", "value": "1"}}],
  "inputs": [{{"path": "bazel-out/cfg/bin/{p1}", "digest": {{"hash": "{d_a1}", "sizeBytes": "10", "hashFunctionName": "SHA-256"}}}}],
  "listedOutputs": ["bazel-out/k8-fastbuild-ST-aaa/bin/{out1}"],
  "targetLabel": "{solver}",
  "cacheHit": false
}}
{{
  "mnemonic": "LedareSimulate",
  "commandArgs": [
    "kernel",
    "--request=bazel-out/cfg/bin/{p1}",
    "--output=bazel-out/cfg/bin/{out1}",
    "--model-root=bazel-out/cfg/bin/ledare/pdk/sky130A_mismatch_models"
  ],
  "environmentVariables": [{{"name": "LEDARE_WORKERS", "value": "1"}}],
  "inputs": [{{"path": "bazel-out/cfg/bin/{p1}", "digest": {{"hash": "{d_a1}", "sizeBytes": "10", "hashFunctionName": "SHA-256"}}}}],
  "listedOutputs": ["bazel-out/k8-fastbuild-ST-bbb/bin/{out1}"],
  "targetLabel": "{solver}",
  "cacheHit": false
}}
{{
  "mnemonic": "LedareSimulate",
  "commandArgs": [
    "kernel",
    "--request=bazel-out/cfg/bin/{p2}",
    "--output=bazel-out/cfg/bin/{out2}",
    "--model-root=bazel-out/cfg/bin/ledare/pdk/sky130A_mismatch_models"
  ],
  "environmentVariables": [{{"name": "LEDARE_WORKERS", "value": "1"}}],
  "inputs": [{{"path": "bazel-out/cfg/bin/{p2}", "digest": {{"hash": "{d_a2}", "sizeBytes": "10", "hashFunctionName": "SHA-256"}}}}],
  "listedOutputs": ["bazel-out/k8-fastbuild-ST-aaa/bin/{out2}"],
  "targetLabel": "{solver}",
  "cacheHit": false
}}"#
        ),
    )
    .unwrap();
    let parsed_mapped_dup = parse_execution_log(
        &log_mapped_listed_outputs,
        "inv-mapped-listed-outputs",
        &strings(&["//blocks/ota:ota_simulations"]),
    )
    .unwrap();
    let p1_digests: Vec<&str> = parsed_mapped_dup
        .simulate_actions
        .iter()
        .filter(|a| a.request_path == p1)
        .map(|a| a.spawn_digest.as_str())
        .collect();
    assert_eq!(p1_digests.len(), 2);
    assert_eq!(
        p1_digests[0], p1_digests[1],
        "mapped digest-less spawns differing only in listedOutputs must share one execution key"
    );
    let after_mapped_dup = PoolListing {
        pools: vec![pool_a],
        invocation_id: "inv-mapped-listed-outputs".to_string(),
        execution_log: MessageField::some(parsed_mapped_dup),
        ..Default::default()
    };
    let cmp_mapped_dup = compare_listings(
        &before,
        &after_mapped_dup,
        &AllowIdentityChanges::none(),
        &allow_dealt(&["spec"]),
    )
    .unwrap();
    assert!(!cmp_mapped_dup.passed());
    assert_eq!(
        cmp_mapped_dup
            .execution_log
            .as_ref()
            .unwrap()
            .duplicate_paths,
        vec![p1]
    );
}

/// The build events of `//blocks/ota:ota_simulations` of two stages, whose
/// stage 0's results' target gives `results` (paths under the solver
/// target's outputs).
fn stage_results_events(dir: &Path, results: &[&str]) -> PathBuf {
    let files: Vec<String> = results
        .iter()
        .map(|name| format!(r#"{{"name":"ledare/sim/sessions/solve/{name}"}}"#))
        .collect();
    let stage = |n: u32| {
        format!(
            r#"{{"name":"blocks/ota/ota_simulations/stage_{n}.binpb","uri":"file://{}"}}"#,
            dir.join(format!("stage_{n}.binpb")).display()
        )
    };
    let events = [
        r#"{"id":{"started":{}},"started":{"uuid":"uuid-results"}}"#.to_string(),
        format!(
            r#"{{"id":{{"namedSet":{{"id":"ga"}}}},"namedSetOfFiles":{{"files":[{},{}]}}}}"#,
            stage(0),
            stage(1)
        ),
        format!(
            r#"{{"id":{{"namedSet":{{"id":"res"}}}},"namedSetOfFiles":{{"files":[{}]}}}}"#,
            files.join(",")
        ),
        format!(
            r#"{{"id":{{"namedSet":{{"id":"def"}}}},"namedSetOfFiles":{{"files":[{}]}}}}"#,
            stage(1)
        ),
        r#"{"id":{"targetCompleted":{"label":"//blocks/ota:ota_simulations_results_0"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"res"}]}]}}"#.to_string(),
        r#"{"id":{"targetCompleted":{"label":"//blocks/ota:ota_simulations"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"def"}]},{"name":"gate_artifacts","fileSets":[{"id":"ga"}]}]}}"#.to_string(),
    ];
    let path = dir.join("results_events.json");
    fs::write(&path, events.join("\n") + "\n").unwrap();
    path
}

#[test]
fn pairing_lists_a_stage_s_sessions_by_their_directories() {
    let dir = TestDir::new("session-directories");
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    let listed = |results: &[&str]| {
        let events = stage_results_events(dir.path(), results);
        parse_build_events_pairing(&events, &strings(&["//blocks/ota:ota_simulations"]))
            .map(|parsed| parsed.pools["//blocks/ota:ota_simulations"].clone())
    };
    let given = [
        format!("results/{a}/session.binpb"),
        format!("results/{a}/0_0.arrow"),
        format!("results/{a}/0_1.arrow"),
        format!("mismatch_results/{b}/0_0.arrow"),
        format!("mismatch_results/{b}/session.binpb"),
    ];
    let pool = listed(&given.iter().map(String::as_str).collect::<Vec<_>>()).unwrap();
    assert_eq!(
        pool.default_results[&0],
        BTreeSet::from([format!("{a}.binpb")])
    );
    assert_eq!(
        pool.default_mismatch_results[&0],
        BTreeSet::from([format!("{b}.binpb")])
    );

    // Plots of a session that gives no result.
    let err = listed(&[
        &format!("results/{a}/session.binpb"),
        &format!("results/{b}/0_0.arrow"),
    ])
    .unwrap_err();
    assert!(
        err.contains(&format!(
            "ota_simulations_results_0: results gives plots of {b} and not its session.binpb"
        )),
        "{err}"
    );
    // A result in the other kind's directory doesn't stand for it.
    let err = listed(&[
        &format!("mismatch_results/{a}/session.binpb"),
        &format!("results/{a}/0_0.arrow"),
    ])
    .unwrap_err();
    assert!(err.contains("results gives plots of"), "{err}");

    // Anything else is no session's file: the former layout's result, a
    // raw plot, a nested file, a plot without a name, or an unnamed session.
    for stray in [
        format!("results/{a}.binpb"),
        format!("results/{a}/0_0.raw"),
        format!("results/{a}/plots/0_0.arrow"),
        format!("results/{a}/.arrow"),
        "results//session.binpb".to_string(),
        format!("requests/{a}/session.binpb"),
    ] {
        let err = listed(&[&format!("results/{a}/session.binpb"), &stray]).unwrap_err();
        assert!(
            err.contains(&format!(
                "unexpected default output \"ledare/sim/sessions/solve/{stray}\""
            )),
            "{stray}: {err}"
        );
    }
}

#[test]
fn parse_build_events_skips_unlisted_pool_and_refuses_active_missing_plan() {
    let dir = TestDir::new("bep-unlisted");

    // 1. Active pool listed, unlisted pool (with aspect marker) skipped.
    let mixed = dir.path().join("mixed.json");
    fs::write(
        &mixed,
        [
            r#"{"id":{"namedSet":{"id":"active"}},"namedSetOfFiles":{"files":[{"name":"a/active/stage_0.binpb","uri":"file:///out/a/active/stage_0.binpb"}]}}"#.to_string(),
            format!(
                r#"{{"id":{{"namedSet":{{"id":"unlisted"}}}},"namedSetOfFiles":{{"files":[{{"name":"a/unlisted/{UNLISTED_MARKER_FILENAME}","uri":"file:///out/a/unlisted/{UNLISTED_MARKER_FILENAME}"}}]}}}}"#
            ),
            r#"{"id":{"targetCompleted":{"label":"//a:active"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"active"}]}]}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:active","aspect":"{UNLISTED_ASPECT}"}}}},"completed":{{"success":true}}}}"#
            ),
            r#"{"id":{"targetCompleted":{"label":"//a:unlisted"}},"completed":{"success":true}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"@@//a:unlisted","aspect":"@@{UNLISTED_ASPECT}"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"{UNLISTED_OUTPUT_GROUP}","fileSets":[{{"id":"unlisted"}}]}}]}}}}"#
            ),
        ]
        .join("\n"),
    )
    .unwrap();
    let parsed = parse_build_events(&mixed, &strings(&["//a:unlisted", "//a:active"])).unwrap();
    assert_eq!(parsed.pools.len(), 1);
    assert_eq!(
        parsed.pools["//a:active"],
        PoolLocation {
            dir: PathBuf::from("/out/a/active"),
            final_stage: 0,
        }
    );
    assert_eq!(parsed.skipped_unlisted, strings(&["//a:unlisted"]));

    // 2. Active pool that writes NO stage plan (even with aspect succeeding and
    //    emitting no unlisted marker) MUST still be refused.
    let active_empty = dir.path().join("active_empty.json");
    fs::write(
        &active_empty,
        [
            r#"{"id":{"targetCompleted":{"label":"//a:broken_active"}},"completed":{"success":true}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:broken_active","aspect":"{UNLISTED_ASPECT}"}}}},"completed":{{"success":true}}}}"#
            ),
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events(&active_empty, &strings(&["//a:broken_active"])).unwrap_err();
    assert!(
        err.contains("expected one stage_<N>.binpb in default outputs, found 0"),
        "{err}"
    );

    // 3. Unrelated aspect emitting the same output group name does NOT mark a pool unlisted.
    let wrong_aspect = dir.path().join("wrong_aspect.json");
    fs::write(
        &wrong_aspect,
        [
            format!(
                r#"{{"id":{{"namedSet":{{"id":"u"}}}},"namedSetOfFiles":{{"files":[{{"name":"a/p/{UNLISTED_MARKER_FILENAME}","uri":"file:///out/a/p/{UNLISTED_MARKER_FILENAME}"}}]}}}}"#
            ),
            r#"{"id":{"targetCompleted":{"label":"//a:p"}},"completed":{"success":true}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:p","aspect":"//other:fake.bzl%fake"}}}} ,"completed":{{"success":true,"outputGroup":[{{"name":"{UNLISTED_OUTPUT_GROUP}","fileSets":[{{"id":"u"}}]}}]}}}}"#
            ),
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events(&wrong_aspect, &strings(&["//a:p"])).unwrap_err();
    assert!(
        err.contains("expected one stage_<N>.binpb in default outputs, found 0"),
        "{err}"
    );

    // 4. Failed unlisted_pool aspect is refused.
    let failed_aspect = dir.path().join("failed_aspect.json");
    fs::write(
        &failed_aspect,
        [
            r#"{"id":{"targetCompleted":{"label":"//a:p"}},"completed":{"success":true}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:p","aspect":"{UNLISTED_ASPECT}"}}}},"completed":{{"success":false}}}}"#
            ),
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events(&failed_aspect, &strings(&["//a:p"])).unwrap_err();
    assert!(err.contains("did not succeed"), "{err}");

    // 5. Contradiction: marked unlisted AND also emitted a stage plan is refused.
    let contradiction = dir.path().join("contradiction.json");
    fs::write(
        &contradiction,
        [
            r#"{"id":{"namedSet":{"id":"s"}},"namedSetOfFiles":{"files":[{"name":"a/p/stage_0.binpb","uri":"file:///out/a/p/stage_0.binpb"}]}}"#.to_string(),
            format!(
                r#"{{"id":{{"namedSet":{{"id":"u"}}}},"namedSetOfFiles":{{"files":[{{"name":"a/p/{UNLISTED_MARKER_FILENAME}","uri":"file:///out/a/p/{UNLISTED_MARKER_FILENAME}"}}]}}}}"#
            ),
            r#"{"id":{"targetCompleted":{"label":"//a:p"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"s"}]}]}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:p","aspect":"{UNLISTED_ASPECT}"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"{UNLISTED_OUTPUT_GROUP}","fileSets":[{{"id":"u"}}]}}]}}}}"#
            ),
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events(&contradiction, &strings(&["//a:p"])).unwrap_err();
    assert!(err.contains("marked unlisted"), "{err}");

    // 6. Contradiction: marked unlisted AND any default output at all, even
    //    one beside the pool's directory rather than a stage plan in it.
    let stray = dir.path().join("stray.json");
    fs::write(
        &stray,
        [
            r#"{"id":{"namedSet":{"id":"s"}},"namedSetOfFiles":{"files":[{"name":"a/p.txt","uri":"file:///out/a/p.txt"}]}}"#.to_string(),
            format!(
                r#"{{"id":{{"namedSet":{{"id":"u"}}}},"namedSetOfFiles":{{"files":[{{"name":"a/p/{UNLISTED_MARKER_FILENAME}","uri":"file:///out/a/p/{UNLISTED_MARKER_FILENAME}"}}]}}}}"#
            ),
            r#"{"id":{"targetCompleted":{"label":"//a:p"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"s"}]}]}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:p","aspect":"{UNLISTED_ASPECT}"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"{UNLISTED_OUTPUT_GROUP}","fileSets":[{{"id":"u"}}]}}]}}}}"#
            ),
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events(&stray, &strings(&["//a:p"])).unwrap_err();
    assert!(
        err.contains(r#"marked unlisted by //ledare/spec/gate:unlisted.bzl%unlisted_pool but produced default output "a/p.txt""#),
        "{err}"
    );
}

#[test]
fn parse_build_events_pairing_skips_unlisted_pool_and_refuses_active_missing_plan() {
    let dir = TestDir::new("bep-pairing-unlisted");
    let sha = "a".repeat(64);

    // 1. Active pool listed, unlisted pool (with empty _results_0 and omitted
    //    empty gate_artifacts, matching Bazel 9.3.3 BEP) skipped.
    let mixed = dir.path().join("mixed_pairing.json");
    fs::write(
        &mixed,
        [
            r#"{"id":{"started":{}},"started":{"uuid":"uuid-unlisted"}}"#.to_string(),
            format!(
                r#"{{"id":{{"namedSet":{{"id":"def"}}}},"namedSetOfFiles":{{"files":[{{"name":"a/active/stage_0.binpb","uri":"file:///out/a/active/stage_0.binpb","digest":"{sha}"}}]}}}}"#
            ),
            format!(
                r#"{{"id":{{"namedSet":{{"id":"u"}}}},"namedSetOfFiles":{{"files":[{{"name":"a/unlisted/{UNLISTED_MARKER_FILENAME}","uri":"file:///out/a/unlisted/{UNLISTED_MARKER_FILENAME}"}}]}}}}"#
            ),
            r#"{"id":{"targetCompleted":{"label":"//a:active"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"def"}]},{"name":"gate_artifacts","fileSets":[{"id":"def"}]}]}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:active","aspect":"{UNLISTED_ASPECT}"}}}},"completed":{{"success":true}}}}"#
            ),
            r#"{"id":{"targetCompleted":{"label":"//a:unlisted_results_0"}},"completed":{"success":true}}"#.to_string(),
            r#"{"id":{"targetCompleted":{"label":"//a:unlisted"}},"completed":{"success":true}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:unlisted","aspect":"{UNLISTED_ASPECT}"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"{UNLISTED_OUTPUT_GROUP}","fileSets":[{{"id":"u"}}]}}]}}}}"#
            ),
        ]
        .join("\n"),
    )
    .unwrap();
    let parsed =
        parse_build_events_pairing(&mixed, &strings(&["//a:active", "//a:unlisted"])).unwrap();
    assert_eq!(parsed.invocation_id, "uuid-unlisted");
    assert_eq!(parsed.pools.len(), 1);
    assert!(parsed.pools.contains_key("//a:active"));
    assert_eq!(parsed.skipped_unlisted, strings(&["//a:unlisted"]));

    // 2. Active pool with empty gate_artifacts and zero stage outputs MUST be refused.
    let active_empty = dir.path().join("active_empty_pairing.json");
    fs::write(
        &active_empty,
        [
            r#"{"id":{"started":{}},"started":{"uuid":"uuid-empty"}}"#.to_string(),
            r#"{"id":{"targetCompleted":{"label":"//a:broken"}},"completed":{"success":true,"outputGroup":[{"name":"gate_artifacts"}]}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:broken","aspect":"{UNLISTED_ASPECT}"}}}},"completed":{{"success":true}}}}"#
            ),
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events_pairing(&active_empty, &strings(&["//a:broken"])).unwrap_err();
    assert!(
        err.contains("expected one stage_<N>.binpb in default outputs, found 0"),
        "{err}"
    );

    // 3. Contradiction: unlisted pool whose _results_0 produced solver results is refused.
    let bad_results = dir.path().join("unlisted_bad_results.json");
    fs::write(
        &bad_results,
        [
            r#"{"id":{"started":{}},"started":{"uuid":"uuid-bad-res"}}"#.to_string(),
            format!(
                r#"{{"id":{{"namedSet":{{"id":"u"}}}},"namedSetOfFiles":{{"files":[{{"name":"a/unlisted/{UNLISTED_MARKER_FILENAME}","uri":"file:///out/a/unlisted/{UNLISTED_MARKER_FILENAME}"}}]}}}}"#
            ),
            format!(
                r#"{{"id":{{"namedSet":{{"id":"res"}}}},"namedSetOfFiles":{{"files":[{{"name":"ledare/sim/sessions/solve/results/{sha}/session.binpb"}}]}}}}"#
            ),
            r#"{"id":{"targetCompleted":{"label":"//a:unlisted_results_0"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"res"}]}]}}"#.to_string(),
            r#"{"id":{"targetCompleted":{"label":"//a:unlisted"}},"completed":{"success":true}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:unlisted","aspect":"{UNLISTED_ASPECT}"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"{UNLISTED_OUTPUT_GROUP}","fileSets":[{{"id":"u"}}]}}]}}}}"#
            ),
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events_pairing(&bad_results, &strings(&["//a:unlisted"])).unwrap_err();
    assert!(err.contains("marked unlisted"), "{err}");

    // 4. Contradiction: unlisted pool with a default output outside its
    //    directory and outside the solver's, which the pairing parse keeps
    //    no record of for an active pool, is refused too.
    let stray = dir.path().join("unlisted_stray_pairing.json");
    fs::write(
        &stray,
        [
            r#"{"id":{"started":{}},"started":{"uuid":"uuid-stray"}}"#.to_string(),
            format!(
                r#"{{"id":{{"namedSet":{{"id":"u"}}}},"namedSetOfFiles":{{"files":[{{"name":"a/unlisted/{UNLISTED_MARKER_FILENAME}","uri":"file:///out/a/unlisted/{UNLISTED_MARKER_FILENAME}"}}]}}}}"#
            ),
            r#"{"id":{"namedSet":{"id":"d"}},"namedSetOfFiles":{"files":[{"name":"a/unlisted.txt","uri":"file:///out/a/unlisted.txt"}]}}"#.to_string(),
            r#"{"id":{"targetCompleted":{"label":"//a:unlisted"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"d"}]}]}}"#.to_string(),
            format!(
                r#"{{"id":{{"targetCompleted":{{"label":"//a:unlisted","aspect":"{UNLISTED_ASPECT}"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"{UNLISTED_OUTPUT_GROUP}","fileSets":[{{"id":"u"}}]}}]}}}}"#
            ),
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events_pairing(&stray, &strings(&["//a:unlisted"])).unwrap_err();
    assert!(
        err.contains(r#"but produced default output "a/unlisted.txt""#),
        "{err}"
    );
}

#[test]
fn cli_list_skips_unlisted_pools_and_refuses_active_missing_plan() {
    let dir = TestDir::new("cli-unlisted");
    let workspace = dir.path().join("ws");
    let workdir = dir.path().join("cwd");
    let out_root = dir.path().join("bazel-bin");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&workdir).unwrap();

    let active_dir = out_root.join("blocks/ota/ota_simulations");
    let s0 = sample_plan("id-ota-1", &[], &[], vec![], vec![]);
    let s0_bytes = s0.encode_to_vec();
    let s0_sha = sha256_hex(&s0_bytes);
    write_bytes(&active_dir.join("stage_0.binpb"), &s0_bytes);

    let fake_bazel = dir.path().join("fake_bazel_unlisted.sh");
    let script = format!(
        r#"#!/bin/sh
set -eu
cmd="$1"
shift
if [ "$cmd" = "query" ]; then
  if [ "$1" = "--output=label_kind" ]; then
    if [ "${{FAKE_MODE:-mixed}}" = "missing_active" ]; then
      printf '%s\n' "spec_simulations rule //blocks/ota:missing_plan_pool"
    elif [ "${{FAKE_MODE:-mixed}}" = "all_unlisted" ]; then
      printf '%s\n' "electromigration_simulations rule //blocks/ota:unlisted_em_pool"
    else
      printf '%s\n' "spec_simulations rule //blocks/ota:ota_simulations" "electromigration_simulations rule //blocks/ota:unlisted_em_pool"
    fi
    exit 0
  fi
  if [ "$1" = "--output=label" ]; then
    if [ "${{FAKE_MODE:-mixed}}" != "missing_active" ]; then
      printf '%s\n' "//blocks/ota:unlisted_em_pool_results_0"
    fi
    exit 0
  fi
  exit 2
fi
if [ "$cmd" = "build" ]; then
  bep=""
  exec_log=""
  has_aspect=0
  has_og=0
  for arg in "$@"; do
    case "$arg" in
      --build_event_json_file=*) bep="${{arg#*=}}" ;;
      --execution_log_json_file=*) exec_log="${{arg#*=}}" ;;
      --aspects={aspect}) has_aspect=1 ;;
      --output_groups=+{og}) has_og=1 ;;
    esac
  done
  [ "$has_aspect" = "1" ] || {{ echo "missing unlisted aspect flag" >&2; exit 3; }}
  [ "$has_og" = "1" ] || {{ echo "missing unlisted output group flag" >&2; exit 3; }}
  if [ -n "$exec_log" ]; then
    : > "$exec_log"
  fi
  if [ "${{FAKE_MODE:-mixed}}" = "missing_active" ]; then
    cat > "$bep" <<'EOF'
{{"id":{{"started":{{}}}},"started":{{"uuid":"uuid-missing"}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:missing_plan_pool"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"gate_artifacts"}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:missing_plan_pool","aspect":"{aspect}"}}}},"completed":{{"success":true}}}}
EOF
    exit 0
  fi
  if [ "${{FAKE_MODE:-mixed}}" = "all_unlisted" ]; then
    cat > "$bep" <<'EOF'
{{"id":{{"started":{{}}}},"started":{{"uuid":"uuid-all-unlisted"}}}}{nl}{{"id":{{"namedSet":{{"id":"u"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/unlisted_em_pool/{marker}","uri":"file://{out}/blocks/ota/unlisted_em_pool/{marker}"}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:unlisted_em_pool_results_0"}}}},"completed":{{"success":true}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:unlisted_em_pool"}}}},"completed":{{"success":true}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:unlisted_em_pool","aspect":"{aspect}"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"{og}","fileSets":[{{"id":"u"}}]}}]}}}}
EOF
    exit 0
  fi
  cat > "$bep" <<'EOF'
{{"id":{{"started":{{}}}},"started":{{"uuid":"uuid-cli-unlisted"}}}}{nl}{{"id":{{"namedSet":{{"id":"def"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/ota_simulations/stage_0.binpb","uri":"file://{out}/blocks/ota/ota_simulations/stage_0.binpb","digest":"{sha}"}}]}}}}{nl}{{"id":{{"namedSet":{{"id":"u"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/unlisted_em_pool/{marker}","uri":"file://{out}/blocks/ota/unlisted_em_pool/{marker}"}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_simulations"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"def"}}]}},{{"name":"gate_artifacts","fileSets":[{{"id":"def"}}]}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_simulations","aspect":"{aspect}"}}}},"completed":{{"success":true}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:unlisted_em_pool_results_0"}}}},"completed":{{"success":true}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:unlisted_em_pool"}}}},"completed":{{"success":true}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:unlisted_em_pool","aspect":"{aspect}"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"{og}","fileSets":[{{"id":"u"}}]}}]}}}}
EOF
  exit 0
fi
exit 9
"#,
        aspect = UNLISTED_ASPECT,
        og = UNLISTED_OUTPUT_GROUP,
        marker = UNLISTED_MARKER_FILENAME,
        out = out_root.display(),
        sha = s0_sha,
        nl = "\n",
    );
    write_executable(&fake_bazel, &script);

    let ctx = Context {
        workspace: Some(workspace.clone()),
        working_dir: workdir.clone(),
        bazel: fake_bazel.as_os_str().to_os_string(),
        extra_env: &[],
        kill_grace: Duration::from_secs(5),
    };

    // 1. Strict `list` skips unlisted pool, reports it on stdout, and lists only the active pool.
    let mut out_strict = Vec::new();
    let mut err_strict = Vec::new();
    let code = execute(
        &os_strings(&["list", "--output=strict.txtpb"]),
        &ctx,
        &mut out_strict,
        &mut err_strict,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err_strict));
    let strict_msg = String::from_utf8_lossy(&out_strict);
    assert!(
        strict_msg.contains("Skipped unlisted pool: //blocks/ota:unlisted_em_pool\n"),
        "{strict_msg}"
    );
    assert!(
        strict_msg.contains("Listed 1 pool(s), skipped 1 unlisted (1 stages, 0 requests)"),
        "{strict_msg}"
    );
    let strict_listing = load_listing(&workdir.join("strict.txtpb")).unwrap();
    validate_listing(&strict_listing).unwrap();
    assert_eq!(strict_listing.pools.len(), 1);
    assert_eq!(
        strict_listing.pools[0].label,
        "//blocks/ota:ota_simulations"
    );

    // 2. Pairing `list --pairing` skips unlisted pool, reports it, and binds
    //    ExecutionLog.queried_pools to only the active listed pools so validate_listing passes.
    let mut out_pair = Vec::new();
    let mut err_pair = Vec::new();
    let code = execute(
        &os_strings(&["list", "--pairing", "--output=pair.binpb"]),
        &ctx,
        &mut out_pair,
        &mut err_pair,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err_pair));
    let pair_msg = String::from_utf8_lossy(&out_pair);
    assert!(
        pair_msg.contains("Skipped unlisted pool: //blocks/ota:unlisted_em_pool\n"),
        "{pair_msg}"
    );
    assert!(
        pair_msg.contains("Listed 1 pool(s), skipped 1 unlisted (1 stages, 0 requests,"),
        "{pair_msg}"
    );
    let pair_listing = load_listing(&workdir.join("pair.binpb")).unwrap();
    validate_listing(&pair_listing).unwrap();
    assert_eq!(pair_listing.pools.len(), 1);
    assert_eq!(
        pair_listing
            .execution_log
            .as_option()
            .unwrap()
            .queried_pools,
        strings(&["//blocks/ota:ota_simulations"])
    );

    // 3. Active pool that writes no plan MUST be refused in both strict and pairing modes.
    let missing_env = [(
        OsString::from("FAKE_MODE"),
        OsString::from("missing_active"),
    )];
    let missing_ctx = Context {
        workspace: Some(workspace),
        working_dir: workdir.clone(),
        bazel: fake_bazel.as_os_str().to_os_string(),
        extra_env: &missing_env,
        kill_grace: Duration::from_secs(5),
    };
    let mut err_missing_strict = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&["list", "--output=missing_strict.txtpb"]),
            &missing_ctx,
            &mut Vec::new(),
            &mut err_missing_strict,
        ),
        1
    );
    assert!(
        String::from_utf8_lossy(&err_missing_strict)
            .contains("expected one stage_<N>.binpb in default outputs, found 0"),
        "{}",
        String::from_utf8_lossy(&err_missing_strict)
    );
    assert!(!workdir.join("missing_strict.txtpb").exists());

    let mut err_missing_pair = Vec::new();
    assert_eq!(
        execute(
            &os_strings(&["list", "--pairing", "--output=missing_pair.binpb"]),
            &missing_ctx,
            &mut Vec::new(),
            &mut err_missing_pair,
        ),
        1
    );
    assert!(
        String::from_utf8_lossy(&err_missing_pair)
            .contains("expected one stage_<N>.binpb in default outputs, found 0"),
        "{}",
        String::from_utf8_lossy(&err_missing_pair)
    );
    assert!(!workdir.join("missing_pair.binpb").exists());

    // 4. A scope whose every pool is unlisted is refused in both modes,
    //    writing no listing that `compare` would refuse as empty.
    let all_unlisted_env = [(OsString::from("FAKE_MODE"), OsString::from("all_unlisted"))];
    let all_unlisted_ctx = Context {
        workspace: Some(dir.path().join("ws")),
        working_dir: workdir.clone(),
        bazel: fake_bazel.as_os_str().to_os_string(),
        extra_env: &all_unlisted_env,
        kill_grace: Duration::from_secs(5),
    };
    for (args, output) in [
        (
            &["list", "--output=none_strict.txtpb"][..],
            "none_strict.txtpb",
        ),
        (
            &["list", "--pairing", "--output=none_pair.binpb"][..],
            "none_pair.binpb",
        ),
    ] {
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(
            execute(&os_strings(args), &all_unlisted_ctx, &mut out, &mut err),
            1,
            "{args:?}"
        );
        assert!(
            String::from_utf8_lossy(&out)
                .contains("Skipped unlisted pool: //blocks/ota:unlisted_em_pool\n"),
            "{args:?}: {}",
            String::from_utf8_lossy(&out)
        );
        assert!(
            String::from_utf8_lossy(&err)
                .contains("No active simulation pools found (1 unlisted skipped)"),
            "{args:?}: {}",
            String::from_utf8_lossy(&err)
        );
        assert!(!workdir.join(output).exists(), "{args:?}");
    }
}

/// A symmetry pool's invocation whose state is a calibration of `samples`
/// samples, its plan bound to `identity_digest`, and its batch to that
/// plan, the SHA-256 of the plan's bytes in the state, or to `stale`, the
/// digest of another plan.
pub(crate) fn calibration_invocation(
    identity_digest: &[u8],
    samples: u32,
    stale: Option<&[u8]>,
) -> PreparedInvocation {
    let plan = CalibrationPlan {
        identity_digest: identity_digest.to_vec(),
        samples,
        ..Default::default()
    };
    let digest = <sha2::Sha256 as sha2::Digest>::digest(plan.encode_to_vec()).to_vec();
    let state = CalibrationState {
        phase: 3,
        plan: MessageField::some(plan),
        batch: MessageField::some(CalibrationBatch {
            plan_digest: stale.map_or(digest, <[u8]>::to_vec),
            batch_count: 1,
            ..Default::default()
        }),
        ..Default::default()
    };
    PreparedInvocation {
        id: "symmetry/0".to_string(),
        state: MessageField::some(WorkflowState {
            type_name: CALIBRATION_STATE.to_string(),
            payload: state.encode_to_vec(),
            ..Default::default()
        }),
        complete: true,
        stages: 1,
        ..Default::default()
    }
}

/// An invocation of another type than a calibration whose state's bytes
/// are a calibration's, bound to `identity_digest`.
fn other_invocation(identity_digest: &[u8]) -> PreparedInvocation {
    let mut other = calibration_invocation(identity_digest, 1, None);
    other.id = "other/0".to_string();
    other.state.get_or_insert_default().type_name = "operating_point".to_string();
    other
}

/// A plan of the calibration of `samples` samples, bound to
/// `identity_digest`, its batch to its plan, beside an invocation of
/// another type (`other_invocation`).
fn calibration_plan(identity_digest: &[u8], samples: u32) -> Preparation {
    let calibration = calibration_invocation(identity_digest, samples, None);
    sample_plan(
        "identity",
        &[],
        &[],
        vec![],
        vec![calibration, other_invocation(b"identity")],
    )
}

#[test]
fn unbound_plan_digest_ignores_only_what_binds_a_calibration_to_its_identity() {
    let unbound = |plan: &Preparation| plan_without_bound_identity_sha256(plan).unwrap();
    let plan = calibration_plan(b"identity a", 8);
    let mut renamed = plan.clone();
    renamed.identity = "another identity".to_string();
    assert_eq!(unbound(&plan), unbound(&renamed));
    // Rebound: the calibration's identity digest, and so its plan's digest.
    let rebound = calibration_plan(b"identity b", 8);
    assert_ne!(
        plan_without_identity_sha256(&plan),
        plan_without_identity_sha256(&rebound)
    );
    assert_eq!(unbound(&plan), unbound(&rebound));
    // Another calibration, and a state of another type of the same bytes.
    let resampled = calibration_plan(b"identity a", 9);
    assert_ne!(unbound(&plan), unbound(&resampled));
    let mut other_rebound = plan.clone();
    other_rebound.invocations[1] = other_invocation(b"another identity");
    assert_ne!(unbound(&plan), unbound(&other_rebound));
    // A calibration state that doesn't decode (its plan longer than its
    // bytes) is refused rather than silently skipped.
    let mut garbled = plan.clone();
    garbled.invocations[0].state.get_or_insert_default().payload = vec![0x12, 0x05, 0x01];
    let garbled_err = plan_without_bound_identity_sha256(&garbled).unwrap_err();
    assert!(
        garbled_err.contains("invocation symmetry/0: cannot decode ledare.CalibrationState"),
        "{garbled_err}"
    );
}

/// A rebound plan beside a batch that kept the previous plan's digest,
/// which the symmetry readings refuse ("calibration batch belongs to
/// another plan"), is no plan that differs only in its identity: its
/// unbound digest, and so the strict listing of its pool, are refused.
#[test]
fn a_calibration_batch_of_another_plan_is_refused() {
    let previous = calibration_invocation(b"identity a", 8, None);
    let state = build_decode::decode::<CalibrationState>(&previous.state.payload).unwrap();
    let stale_digest = state.batch.plan_digest.clone();
    let mut stale = calibration_plan(b"identity b", 8);
    stale.invocations[0] = calibration_invocation(b"identity b", 8, Some(&stale_digest));
    let refused = plan_without_bound_identity_sha256(&stale).unwrap_err();
    assert_eq!(
        refused,
        "invocation symmetry/0: its calibration batch's plan_digest isn't its plan's: a batch of another plan"
    );
    // The batch of the plan before it is its own plan's.
    assert!(plan_without_bound_identity_sha256(&calibration_plan(b"identity a", 8)).is_ok());

    let dir = TestDir::new("stale-batch");
    let pool_dir = dir.path().join("b_symmetry_simulations");
    write_plan(&pool_dir.join("stage_0.binpb"), &stale);
    let listed = inspect_pool(
        "//blocks/b:b_symmetry_simulations",
        PoolKind::SYMMETRY_SIMULATIONS,
        &pool_dir,
        0,
    )
    .unwrap_err();
    assert_eq!(
        listed,
        format!("//blocks/b:b_symmetry_simulations stage_0: {refused}")
    );
}

/// An older pairing listing (with embedded `Stage.plan`, even with no recorded
/// `unbound_plan_sha256` or with arbitrary recorded hashes) holding a stale
/// symmetry calibration batch must be refused by `validate_listing` and by
/// `compare_listings` — even when compared with itself in strict or pairing mode.
#[test]
fn compare_refuses_a_stale_calibration_batch_compared_with_itself() {
    let previous = calibration_invocation(b"identity a", 8, None);
    let state = build_decode::decode::<CalibrationState>(&previous.state.payload).unwrap();
    let stale_digest = state.batch.plan_digest.clone();

    let mut stale_plan = calibration_plan(b"identity b", 8);
    stale_plan.identity.clear();
    stale_plan.invocations[0] = calibration_invocation(b"identity b", 8, Some(&stale_digest));
    let stale_plan_sha = sha256_hex(&stale_plan.encode_to_vec());

    let mut valid_plan = calibration_plan(b"identity b", 8);
    valid_plan.identity.clear();
    let valid_plan_sha = sha256_hex(&valid_plan.encode_to_vec());
    let valid_unbound_sha = plan_without_bound_identity_sha256(&valid_plan).unwrap();

    let make_listing = |plan: Preparation, plan_sha: &str, unbound_sha: &str| {
        let stage = Stage {
            stage: Some(0),
            identity: "id-sym".to_string(),
            plan_sha256: plan_sha.to_string(),
            unbound_plan_sha256: unbound_sha.to_string(),
            plan: MessageField::some(plan),
            ..Default::default()
        };
        let pool = make_pool(
            "//blocks/b:b_symmetry_simulations",
            PoolKind::SYMMETRY_SIMULATIONS,
            vec![stage],
        );
        make_pairing_listing(vec![pool], "inv-stale", vec![])
    };

    // Valid listing compares cleanly with itself in both modes.
    let valid = make_listing(valid_plan, &valid_plan_sha, &valid_unbound_sha);
    validate_listing(&valid).unwrap();
    assert!(
        compare_listings(
            &valid,
            &valid,
            &AllowIdentityChanges::none(),
            &AllowDealtMismatch::none(),
        )
        .unwrap()
        .passed()
    );
    assert!(
        compare_listings(
            &valid,
            &valid,
            &AllowIdentityChanges::none(),
            &allow_dealt(&["symmetry"]),
        )
        .unwrap()
        .passed()
    );

    // Crafted older listing (unbound_plan_sha256 empty) and listing with a
    // recorded unbound_plan_sha256: both refused when compared with themselves.
    for recorded_unbound in ["", valid_unbound_sha.as_str()] {
        let stale = make_listing(stale_plan.clone(), &stale_plan_sha, recorded_unbound);
        let err = validate_listing(&stale).unwrap_err();
        assert!(
            err.contains(
                "//blocks/b:b_symmetry_simulations stage_0: invocation symmetry/0: \
                 its calibration batch's plan_digest isn't its plan's: a batch of another plan"
            ),
            "{err}"
        );
        let strict_err = compare_listings(
            &stale,
            &stale,
            &AllowIdentityChanges::none(),
            &AllowDealtMismatch::none(),
        )
        .unwrap_err();
        assert!(
            strict_err.contains("a batch of another plan"),
            "{strict_err}"
        );
        let pairing_err = compare_listings(
            &stale,
            &stale,
            &AllowIdentityChanges::none(),
            &allow_dealt(&["symmetry"]),
        )
        .unwrap_err();
        assert!(
            pairing_err.contains("a batch of another plan"),
            "{pairing_err}"
        );
    }
}

/// Protobuf merges repeated occurrences of singular message field 2 (`plan`) in
/// `CalibrationState`. The gate must hash the merged decoded plan in the exact
/// canonical form (`symmetry_plan::plan_digest`, including upb map key order)
/// that `symmetry_readings::reduce` checks, so the gate and the symmetry reader
/// agree on split `plan` fields and prefix-colliding map keys.
#[test]
fn calibration_batch_digest_hashes_merged_plan_as_symmetry_reader_does() {
    use signoff_prepared::Process;
    use symmetry_measure::symmetry_plan::{
        calibration_state, identity_digest, plan_digest as reader_plan_digest,
    };
    use symmetry_measure::symmetry_readings::reduce;

    fn append_delimited(field_number: u32, payload: &[u8], out: &mut Vec<u8>) {
        fn push_varint(mut v: u64, out: &mut Vec<u8>) {
            while v >= 0x80 {
                out.push((v as u8) | 0x80);
                v >>= 7;
            }
            out.push(v as u8);
        }
        push_varint(u64::from(field_number << 3 | 2), out);
        push_varint(payload.len() as u64, out);
        out.extend_from_slice(payload);
    }

    let process = Process::default();
    let package = Package::default();
    let spice: &[u8] = b"";
    let expected_identity = identity_digest(&process, &package, spice);

    // First `plan` occurrence: samples, operating point, and prefix-colliding
    // map keys ("b" vs "body", "g" vs "gate", "d" vs "drain") where upb order
    // differs from BTreeMap lexicographical order.
    let mut currents = BTreeMap::new();
    currents.insert(
        "b".to_string(),
        TerminalCurrents {
            amperes: BTreeMap::from([("g".to_string(), 1e-6), ("gate".to_string(), 2e-6)]),
            ..Default::default()
        },
    );
    currents.insert(
        "body".to_string(),
        TerminalCurrents {
            amperes: BTreeMap::from([("g".to_string(), 3e-6), ("gate".to_string(), 4e-6)]),
            ..Default::default()
        },
    );
    let mut voltages = BTreeMap::new();
    voltages.insert(
        "d".to_string(),
        TerminalVoltages {
            volts: BTreeMap::from([("s".to_string(), 0.5), ("source".to_string(), 0.6)]),
            ..Default::default()
        },
    );
    voltages.insert(
        "drain".to_string(),
        TerminalVoltages {
            volts: BTreeMap::from([("s".to_string(), 0.7), ("source".to_string(), 0.8)]),
            ..Default::default()
        },
    );
    let first_plan = CalibrationPlan {
        samples: 2,
        has_operating_point: true,
        currents,
        voltages,
        ..Default::default()
    };
    // Second `plan` occurrence: sets only `identity_digest`.
    let second_plan = CalibrationPlan {
        identity_digest: expected_identity.clone(),
        ..Default::default()
    };
    let first_bytes = first_plan.encode_to_vec();
    let second_bytes = second_plan.encode_to_vec();

    let state_with_two_plans = |batch_digest: Vec<u8>| -> (Preparation, WorkflowState) {
        let mut raw = vec![1 << 3, 3]; // phase = 3
        append_delimited(2, &first_bytes, &mut raw);
        append_delimited(2, &second_bytes, &mut raw);
        let batch = CalibrationBatch {
            plan_digest: batch_digest,
            batch_index: 0,
            batch_count: 1,
            ..Default::default()
        };
        append_delimited(3, &batch.encode_to_vec(), &mut raw);
        let wf = WorkflowState {
            type_name: CALIBRATION_STATE.to_string(),
            payload: raw,
            ..Default::default()
        };
        let inv = PreparedInvocation {
            id: "symmetry/0".to_string(),
            state: MessageField::some(wf.clone()),
            complete: true,
            stages: 1,
            ..Default::default()
        };
        let prep = sample_plan("identity", &[], &[], vec![], vec![inv]);
        (prep, wf)
    };

    // Decode the merged plan through the symmetry reader's own decoder.
    let (_, probe_wf) = state_with_two_plans(Vec::new());
    let merged_state = calibration_state(&probe_wf).unwrap();
    let merged_plan = merged_state.plan.as_option().unwrap();
    assert_eq!(merged_plan.samples, 2);
    assert_eq!(merged_plan.identity_digest, expected_identity);
    assert_eq!(merged_plan.currents.len(), 2);
    assert_eq!(merged_plan.voltages.len(), 2);

    let second_only_digest = <sha2::Sha256 as sha2::Digest>::digest(&second_bytes).to_vec();
    let buffa_order_digest =
        <sha2::Sha256 as sha2::Digest>::digest(merged_plan.encode_to_vec()).to_vec();
    let reader_digest = reader_plan_digest(merged_plan);
    assert_ne!(buffa_order_digest, reader_digest);

    // 1. Batch hashed against only the second `plan` occurrence: both gate and reader refuse.
    let (partial_prep, partial_wf) = state_with_two_plans(second_only_digest);
    assert!(
        plan_without_bound_identity_sha256(&partial_prep)
            .unwrap_err()
            .contains("a batch of another plan")
    );
    let partial_state = calibration_state(&partial_wf).unwrap();
    let partial_err = reduce(
        &partial_state.plan,
        std::slice::from_ref(partial_state.batch.as_option().unwrap()),
        &process,
        &package,
        spice,
    )
    .unwrap_err();
    assert!(
        partial_err
            .to_string()
            .contains("calibration batch belongs to another plan"),
        "{partial_err}"
    );

    // 2. Batch hashed against buffa BTreeMap order (wrong for prefix-colliding keys):
    //    both gate and reader refuse.
    let (buffa_prep, buffa_wf) = state_with_two_plans(buffa_order_digest);
    assert!(
        plan_without_bound_identity_sha256(&buffa_prep)
            .unwrap_err()
            .contains("a batch of another plan")
    );
    let buffa_state = calibration_state(&buffa_wf).unwrap();
    let buffa_err = reduce(
        &buffa_state.plan,
        std::slice::from_ref(buffa_state.batch.as_option().unwrap()),
        &process,
        &package,
        spice,
    )
    .unwrap_err();
    assert!(
        buffa_err
            .to_string()
            .contains("calibration batch belongs to another plan"),
        "{buffa_err}"
    );

    // 3. Batch hashed against the merged plan's canonical digest (`plan_digest`):
    //    both gate and reader accept.
    let (merged_prep, merged_wf) = state_with_two_plans(reader_digest);
    assert!(plan_without_bound_identity_sha256(&merged_prep).is_ok());
    let decoded_merged = calibration_state(&merged_wf).unwrap();
    reduce(
        &decoded_merged.plan,
        std::slice::from_ref(decoded_merged.batch.as_option().unwrap()),
        &process,
        &package,
        spice,
    )
    .unwrap();
}

/// Whenever a stage embeds `Stage.plan`, `validate_listing` and `compare` must
/// recompute both `plan_sha256` and `unbound_plan_sha256` from the embedded
/// plan and refuse a mismatch with either recorded value — even in strict
/// comparison or with `--allow-identity-changes=signoff`.
#[test]
fn strict_compare_refuses_stale_plan_sha256_and_unbound_plan_sha256() {
    let make_listing =
        |identity: &str, plan: Preparation, plan_sha: String, unbound_sha: String| {
            let stage = Stage {
                stage: Some(0),
                identity: identity.to_string(),
                plan_sha256: plan_sha,
                unbound_plan_sha256: unbound_sha,
                plan: MessageField::some(plan),
                ..Default::default()
            };
            let pool = make_pool(
                "//blocks/b:b_symmetry_simulations",
                PoolKind::SYMMETRY_SIMULATIONS,
                vec![stage],
            );
            make_pairing_listing(vec![pool], "inv-hashes", vec![])
        };

    let mut before_plan = calibration_plan(b"identity a", 2);
    before_plan.identity.clear();
    let before_plan_sha = sha256_hex(&before_plan.encode_to_vec());
    let before_unbound_sha = plan_without_bound_identity_sha256(&before_plan).unwrap();
    let before = make_listing(
        "id-before",
        before_plan,
        before_plan_sha.clone(),
        before_unbound_sha.clone(),
    );

    let mut after_plan = calibration_plan(b"identity b", 3);
    after_plan.identity.clear();
    let after_plan_sha = sha256_hex(&after_plan.encode_to_vec());
    let after_unbound_sha = plan_without_bound_identity_sha256(&after_plan).unwrap();
    assert_ne!(before_plan_sha, after_plan_sha);
    assert_ne!(before_unbound_sha, after_unbound_sha);

    // Case 1: 2 -> 3 samples with updated batch digest and plan_sha256, but
    // stale unbound_plan_sha256 and changed pool identity. Must be refused, not
    // accepted as identity-only under --allow-identity-changes=signoff.
    let stale_unbound = make_listing(
        "id-after",
        after_plan.clone(),
        after_plan_sha.clone(),
        before_unbound_sha.clone(),
    );
    let err = compare_listings(
        &before,
        &stale_unbound,
        &allow_scopes(&["signoff"]),
        &AllowDealtMismatch::none(),
    )
    .unwrap_err();
    assert!(
        err.contains("differs from unbound_plan_sha256"),
        "expected stale unbound_plan_sha256 refusal, got: {err}"
    );

    // Case 2: 2 -> 3 samples with stale plan_sha256 (matching `before`'s).
    // Must be refused in ordinary strict comparison instead of hidden.
    let stale_plan_hash = make_listing("id-before", after_plan, before_plan_sha, after_unbound_sha);
    let err = compare_listings(
        &before,
        &stale_plan_hash,
        &AllowIdentityChanges::none(),
        &AllowDealtMismatch::none(),
    )
    .unwrap_err();
    assert!(
        err.contains("differs from plan_sha256"),
        "expected stale plan_sha256 refusal, got: {err}"
    );
}

/// Calibration states that the symmetry reader rejects — undecodable payloads
/// (such as a truncated varint inside `CalibrationState.batch`) and batches
/// failing `symmetry_readings::reduce`'s batch/sample/operating-point checks —
/// must also be refused by `pool_gate`, including when compared with themselves
/// in strict or pairing mode.
#[test]
fn calibration_state_decode_errors_and_invalid_batch_are_refused() {
    use signoff_prepared::Process;
    use symmetry_measure::symmetry_plan::{
        calibration_state, identity_digest, plan_digest as reader_plan_digest,
    };
    use symmetry_measure::symmetry_readings::reduce;

    let process = Process::default();
    let package = Package::default();
    let spice: &[u8] = b"";
    let expected_identity = identity_digest(&process, &package, spice);

    let make_listing_from_payload = |payload: Vec<u8>| -> (Preparation, PoolListing) {
        let inv = PreparedInvocation {
            id: "symmetry/0".to_string(),
            state: MessageField::some(WorkflowState {
                type_name: CALIBRATION_STATE.to_string(),
                payload,
                ..Default::default()
            }),
            complete: true,
            stages: 1,
            ..Default::default()
        };
        let mut plan = sample_plan("", &[], &[], vec![], vec![inv]);
        plan.identity.clear();
        let plan_sha = sha256_hex(&plan.encode_to_vec());
        let stage = Stage {
            stage: Some(0),
            identity: "id-sym".to_string(),
            plan_sha256: plan_sha,
            plan: MessageField::some(plan.clone()),
            ..Default::default()
        };
        let pool = make_pool(
            "//blocks/b:b_symmetry_simulations",
            PoolKind::SYMMETRY_SIMULATIONS,
            vec![stage],
        );
        (
            plan,
            make_pairing_listing(vec![pool], "inv-bad-cal", vec![]),
        )
    };

    // 1. Truncated varint inside `CalibrationState.batch` (field 3):
    //    phase = 3, then field 3 (len 2) containing batch_index field tag (2 << 3)
    //    followed by a dangling continuation byte 0x80.
    let truncated_batch_payload = vec![1 << 3, 3, 3 << 3 | 2, 2, 2 << 3, 0x80];
    let (trunc_plan, trunc_listing) = make_listing_from_payload(truncated_batch_payload.clone());
    assert!(
        calibration_state(&WorkflowState {
            type_name: CALIBRATION_STATE.to_string(),
            payload: truncated_batch_payload,
            ..Default::default()
        })
        .is_err()
    );
    let err = plan_without_bound_identity_sha256(&trunc_plan).unwrap_err();
    assert!(
        err.contains("cannot decode ledare.CalibrationState"),
        "{err}"
    );
    assert!(
        compare_listings(
            &trunc_listing,
            &trunc_listing,
            &AllowIdentityChanges::none(),
            &AllowDealtMismatch::none(),
        )
        .unwrap_err()
        .contains("cannot decode ledare.CalibrationState")
    );
    assert!(
        compare_listings(
            &trunc_listing,
            &trunc_listing,
            &AllowIdentityChanges::none(),
            &allow_dealt(&["symmetry"]),
        )
        .unwrap_err()
        .contains("cannot decode ledare.CalibrationState")
    );

    // Helper: build a CalibrationState whose batch carries the valid plan_digest
    // for `cal_plan`, then assert both the gate and `symmetry_readings::reduce`
    // refuse it with `expected_err`.
    let assert_both_refuse =
        |cal_plan: CalibrationPlan, mut batch: CalibrationBatch, expected_err: &str| {
            batch.plan_digest = reader_plan_digest(&cal_plan);
            let state = CalibrationState {
                phase: 3,
                plan: MessageField::some(cal_plan.clone()),
                batch: MessageField::some(batch.clone()),
                ..Default::default()
            };
            let reader_err = reduce(&cal_plan, &[batch], &process, &package, spice)
                .unwrap_err()
                .to_string();
            assert!(
                reader_err.contains(expected_err),
                "reader: expected {expected_err:?}, got {reader_err:?}"
            );
            let (prep, listing) = make_listing_from_payload(state.encode_to_vec());
            let gate_err = plan_without_bound_identity_sha256(&prep).unwrap_err();
            assert!(
                gate_err.contains(expected_err),
                "gate: expected {expected_err:?}, got {gate_err:?}"
            );
            assert!(
                compare_listings(
                    &listing,
                    &listing,
                    &AllowIdentityChanges::none(),
                    &AllowDealtMismatch::none(),
                )
                .unwrap_err()
                .contains(expected_err)
            );
            assert!(
                compare_listings(
                    &listing,
                    &listing,
                    &AllowIdentityChanges::none(),
                    &allow_dealt(&["symmetry"]),
                )
                .unwrap_err()
                .contains(expected_err)
            );
        };

    let base_plan = || CalibrationPlan {
        identity_digest: expected_identity.clone(),
        samples: 2,
        ..Default::default()
    };

    // 2. Correctly hashed batch with batch_index == 1 and batch_count == 1.
    assert_both_refuse(
        base_plan(),
        CalibrationBatch {
            batch_index: 1,
            batch_count: 1,
            ..Default::default()
        },
        "inconsistent calibration batch coordinates",
    );

    // 3. batch_count == 0 (missing batches).
    assert_both_refuse(
        base_plan(),
        CalibrationBatch {
            batch_index: 0,
            batch_count: 0,
            ..Default::default()
        },
        "invalid calibration plan or missing batches",
    );

    // 4. batch_count == 2 with a single batch in CalibrationState (missing batch 1).
    assert_both_refuse(
        base_plan(),
        CalibrationBatch {
            batch_index: 0,
            batch_count: 2,
            ..Default::default()
        },
        "missing calibration batches",
    );

    // 5. samples < 2.
    assert_both_refuse(
        CalibrationPlan {
            samples: 1,
            ..base_plan()
        },
        CalibrationBatch {
            batch_index: 0,
            batch_count: 1,
            ..Default::default()
        },
        "invalid calibration plan or missing batches",
    );

    // 6. Out-of-range sample index.
    assert_both_refuse(
        base_plan(),
        CalibrationBatch {
            batch_index: 0,
            batch_count: 1,
            differences: vec![Difference {
                calibration_index: 0,
                sample: 1,
                ..Default::default()
            }],
            ..Default::default()
        },
        "unexpected calibration sample",
    );

    // 7. Duplicate sample.
    let one_unit_plan = CalibrationPlan {
        has_operating_point: true,
        calibrations: vec![CalibrationUnit::default()],
        ..base_plan()
    };
    assert_both_refuse(
        one_unit_plan.clone(),
        CalibrationBatch {
            batch_index: 0,
            batch_count: 1,
            differences: vec![
                Difference {
                    calibration_index: 0,
                    sample: 1,
                    ..Default::default()
                },
                Difference {
                    calibration_index: 0,
                    sample: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        "duplicate or misassigned calibration sample",
    );

    // 8. Missing sample (only sample 1 of 2 present).
    assert_both_refuse(
        one_unit_plan,
        CalibrationBatch {
            batch_index: 0,
            batch_count: 1,
            differences: vec![Difference {
                calibration_index: 0,
                sample: 1,
                ..Default::default()
            }],
            ..Default::default()
        },
        "missing calibration samples",
    );

    // 9. Calibration data (currents) without an operating point.
    assert_both_refuse(
        CalibrationPlan {
            has_operating_point: false,
            currents: BTreeMap::from([("M1".to_string(), TerminalCurrents::default())]),
            ..base_plan()
        },
        CalibrationBatch {
            batch_index: 0,
            batch_count: 1,
            ..Default::default()
        },
        "calibration data without an operating point",
    );
}

#[test]
fn compare_listings_reports_plans_that_differ_only_where_they_bind_identity_apart() {
    let stage = |identity: &str, plan: &str, unbound: &str| Stage {
        unbound_plan_sha256: unbound.to_string(),
        ..make_stage(0, identity, plan, &[("r.binpb", "h")], &[])
    };
    let pool = |identity: &str, plan: &str, unbound: &str| {
        listing_of(vec![make_pool(
            "//blocks/b:b_symmetry_simulations",
            PoolKind::SYMMETRY_SIMULATIONS,
            vec![stage(identity, plan, unbound)],
        )])
    };
    let before = pool("old", "bound-old", "unbound");
    let after = pool("new", "bound-new", "unbound");
    let none = AllowIdentityChanges::none();
    let signoff = allow_scopes(&["signoff"]);

    // Rebound with its identity: allowed with the identity's change alone.
    let strict = compare_listings(&before, &after, &none, &AllowDealtMismatch::none()).unwrap();
    assert!(!strict.passed());
    assert!(strict.plan_diffs.is_empty());
    assert_eq!(
        strict.bound_plan_diffs,
        vec![BoundPlanDiff {
            pool: "//blocks/b:b_symmetry_simulations".to_string(),
            stage: 0,
            before: "bound-old".to_string(),
            after: "bound-new".to_string(),
            allowed: false,
        }]
    );
    let allowed = compare_listings(&before, &after, &signoff, &AllowDealtMismatch::none()).unwrap();
    assert!(allowed.passed());
    assert!(allowed.bound_plan_diffs[0].allowed);
    assert_eq!(
        allowed.format_report(),
        "plan changed only where it binds its pool's identity (allowed): \
         //blocks/b:b_symmetry_simulations stage_0: bound-old -> bound-new\n\
         identity changed (allowed): //blocks/b:b_symmetry_simulations \
         (symmetry_simulations): old -> new\n\
         Summary: 0 pool, 0 kind, 0 stage, 0 request, 0 plan, 1 identity difference(s) \
         (1 allowed, 0 disallowed), 1 identity-bound plan difference(s) (1 allowed, 0 \
         disallowed).\n"
    );

    // Rebound though its identity is the same: never allowed.
    let same_identity = pool("old", "bound-new", "unbound");
    let unmoved = compare_listings(
        &before,
        &same_identity,
        &signoff,
        &AllowDealtMismatch::none(),
    )
    .unwrap();
    assert!(!unmoved.passed());
    assert!(unmoved.identity_changes.is_empty());
    assert_eq!(unmoved.bound_plan_diffs.len(), 1);
    assert!(!unmoved.bound_plan_diffs[0].allowed);

    // Another plan, or a listing written before the unbound digest: a plan
    // difference.
    for other in [
        pool("new", "bound-new", "another"),
        pool("new", "bound-new", ""),
    ] {
        let found =
            compare_listings(&before, &other, &signoff, &AllowDealtMismatch::none()).unwrap();
        assert!(!found.passed());
        assert!(found.bound_plan_diffs.is_empty());
        assert_eq!(found.plan_diffs.len(), 1);
    }
    let old = pool("old", "bound-old", "");
    let found = compare_listings(&old, &after, &signoff, &AllowDealtMismatch::none()).unwrap();
    assert_eq!(found.plan_diffs.len(), 1);

    // The unbound digest round-trips through the text listing.
    let text = format_listing(&after);
    assert!(
        text.contains("    unbound_plan_sha256: \"unbound\"\n"),
        "{text}"
    );
    assert_eq!(parse_listing(&text).unwrap(), after);
    assert!(!format_listing(&old).contains("unbound_plan_sha256"));
}
