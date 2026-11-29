// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use buffa::{EnumValue, Message, MessageField};
use gate_rust_proto::ledare::spec::gate::{Pool, PoolKind, PoolListing, RequestDigest, Stage};
use preparation_rust_proto::ledare::spec::{
    CombinedSession, Preparation, PreparedInvocation, PreparedSession, WorkflowState,
};

use crate::cli::{Action, Context, DEFAULT_TIMEOUT_SECS, MAX_TIMEOUT_SECS, execute, parse_args};
use crate::{
    AllowIdentityChanges, DEFAULT_SCOPE, DOWNLOAD_REGEX, IdentityChange, PlanDiff, PoolKindDiff,
    PoolLocation, RequestChange, RequestDiff, compare_listings, file_uri_to_path, format_listing,
    inspect_pool, normalize_label, parse_build_events, parse_listing, parse_query_label_kind,
    plan_without_identity_sha256, pool_output_prefix, query_expression, sha256_hex,
    stage_request_names, validate_listing,
};

struct TestDir(PathBuf);

impl TestDir {
    fn new(tag: &str) -> Self {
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

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_plan(path: &Path, plan: &Preparation) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, plan.encode_to_vec()).unwrap();
}

fn write_bytes(path: &Path, data: &[u8]) {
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

    let narrowed = query_expression(&strings(&["//blocks/ota/...", "//blocks/strongarm/..."]));
    assert_eq!(
        narrowed,
        r#"kind("^(spec|symmetry|electromigration|channel)_simulations rule$", (//blocks/ota/... + //blocks/strongarm/...)) - deps(kind("fails_to_build_test rule", (//blocks/ota/... + //blocks/strongarm/...)), 1)"#
    );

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
        r#"{"id":{"targetCompleted":{"label":"@@//blocks/ota:ota_simulations","aspect":"//tools/lint:ty.bzl%ty_aspect"}},"completed":{"success":false}}"#,
        // Real target completion with canonical @@// label.
        r#"{"id":{"targetCompleted":{"label":"@@//blocks/ota:ota_simulations"}},"completed":{"success":true,"outputGroup":[{"name":"_validation","fileSets":[{"id":"3"}]},{"name":"default","fileSets":[{"id":"2"}]}]}}"#,
    ]
    .join("\n");
    fs::write(&bep_path, bep).unwrap();

    let locs = parse_build_events(&bep_path, &strings(&["//blocks/ota:ota_simulations"])).unwrap();
    assert_eq!(locs.len(), 1);
    assert_eq!(
        locs["//blocks/ota:ota_simulations"],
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
        compare_listings(&empty, &empty, &AllowIdentityChanges::none())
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
        compare_listings(&no_stages, &no_stages, &AllowIdentityChanges::none())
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
    let err = compare_listings(&valid, &single_stage_drift, &allow_scopes(&["spec"])).unwrap_err();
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
    let same = compare_listings(&base, &base, &AllowIdentityChanges::none()).unwrap();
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
    let strict = compare_listings(&base, &spec_changed, &AllowIdentityChanges::none()).unwrap();
    assert!(!strict.passed());
    assert!(strict.format_report().contains(
        "identity changed: //blocks/ota:ota_simulations (spec_simulations): spec-old -> spec-new\n"
    ));

    let wrong_scope = compare_listings(&base, &spec_changed, &allow_scopes(&["signoff"])).unwrap();
    assert!(!wrong_scope.passed());

    let right_scope = compare_listings(&base, &spec_changed, &allow_scopes(&["spec"])).unwrap();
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
    let spec_only = compare_listings(&base, &both_changed, &allow_scopes(&["spec"])).unwrap();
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

    let cmp = compare_listings(&base, &changed, &allow_scopes(&["spec", "signoff"])).unwrap();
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
        &os_strings(&["list", "--output=timed_out.txtpb", "--timeout=1"]),
        &ctx_trap,
        &mut Vec::new(),
        &mut err1,
    );
    assert_eq!(code1, 1);
    let msg1 = String::from_utf8_lossy(&err1);
    assert!(msg1.contains("timed out after 1s (sent SIGINT)"), "{msg1}");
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
        &os_strings(&["list", "--output=killed.txtpb", "--timeout=1"]),
        &ctx_ignore,
        &mut Vec::new(),
        &mut err2,
    );
    assert_eq!(code2, 1);
    let msg2 = String::from_utf8_lossy(&err2);
    assert!(
        msg2.contains("timed out after 1s (sent SIGINT, then SIGKILL)"),
        "{msg2}"
    );

    // Case 3: a process that the child started holds its stdout open after the
    // child is stopped: `list` still returns within the grace, not when the
    // process lets the pipe go.
    let held_bazel = dir.path().join("held_bazel.sh");
    write_executable(
        &held_bazel,
        r#"#!/bin/sh
sleep 8 &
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
        &os_strings(&["list", "--output=held.txtpb", "--timeout=1"]),
        &ctx_held,
        &mut Vec::new(),
        &mut err3,
    );
    let took = started.elapsed();
    assert_eq!(code3, 1);
    let msg3 = String::from_utf8_lossy(&err3);
    assert!(msg3.contains("timed out after 1s"), "{msg3}");
    assert!(took < Duration::from_secs(5), "took {took:?}: {msg3}");
}
