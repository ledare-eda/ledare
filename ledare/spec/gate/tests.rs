// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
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
use gate_rust_proto::ledare::spec::gate::{Pool, PoolKind, PoolListing, RequestDigest, Stage};
use preparation_rust_proto::ledare::spec::{
    Preparation, PreparedInvocation, Simulated, WorkflowState,
};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};

use crate::cli::{Action, Context, DEFAULT_TIMEOUT_SECS, MAX_TIMEOUT_SECS, execute, parse_args};
use crate::{
    AllowIdentityChanges, BoundPlanDiff, CALIBRATION_STATE, DEFAULT_SCOPE, DOWNLOAD_REGEX,
    EXCLUDE_TAG, IdentityChange, PlanDiff, PoolKindDiff, PoolLocation, RequestChange, RequestDiff,
    UNLISTED_ASPECT, UNLISTED_MARKER_FILENAME, UNLISTED_OUTPUT_GROUP, compare_listings,
    file_uri_to_path, format_listing, inspect_pool, load_listing, normalize_label,
    parse_build_events, parse_listing, parse_query_label_kind, plan_without_bound_identity_sha256,
    plan_without_identity_sha256, pool_output_prefix, query_expression, sha256_hex,
    unnamed_simulations_sha256, validate_listing,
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

fn sample_plan(identity: &str, invocations: Vec<PreparedInvocation>) -> Preparation {
    Preparation {
        identity: identity.to_string(),
        invocations,
        ..Default::default()
    }
}

/// An invocation `id` of one stage that simulated its file's simulation at
/// `position`.
fn sample_invocation(id: &str, position: u32, complete: bool) -> PreparedInvocation {
    PreparedInvocation {
        id: id.to_string(),
        state: MessageField::some(WorkflowState {
            type_name: "operating_point".to_string(),
            payload: b"state".to_vec(),
            ..Default::default()
        }),
        complete,
        stages: 1,
        history: vec![Simulated {
            stage: 0,
            simulations: vec![position],
            ..Default::default()
        }],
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
        file_uri_to_path("file:///tmp/bazel-bin/blocks/ota/stage_1_plan.binpb"),
        Some(PathBuf::from(
            "/tmp/bazel-bin/blocks/ota/stage_1_plan.binpb"
        ))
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
        r#"{"id":{"namedSet":{"id":"1"}},"namedSetOfFiles":{"files":[{"name":"blocks/ota/ota_simulations/stage_2_plan.binpb","uri":"file:///out/blocks/ota/ota_simulations/stage_2_plan.binpb"},{"name":"blocks/ota/ota_simulations/sub/stage_0_plan.binpb","uri":"file:///out/blocks/ota/ota_simulations/sub/stage_0_plan.binpb"},{"name":"blocks/ota/ota_simulations/stage_01_plan.binpb","uri":"file:///out/blocks/ota/ota_simulations/stage_01_plan.binpb"},{"name":"blocks/ota/ota_simulations/results_0","uri":"file:///out/blocks/ota/ota_simulations/results_0"}]}}"#,
        // Parent set referencing set 1 (and testing deduplication).
        r#"{"id":{"namedSet":{"id":"2"}},"namedSetOfFiles":{"fileSets":[{"id":"1"},{"id":"1"}]}}"#,
        // A different output group's set that must be ignored.
        r#"{"id":{"namedSet":{"id":"3"}},"namedSetOfFiles":{"files":[{"name":"blocks/ota/ota_simulations/stage_99_plan.binpb","uri":"file:///out/blocks/ota/ota_simulations/stage_99_plan.binpb"}]}}"#,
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
            r#"{"id":{"namedSet":{"id":"0"}},"namedSetOfFiles":{"files":[{"name":"a/p/stage_0_plan.binpb","uri":"bytestream://cas/deadbeef"}]}}"#,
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
            r#"{"id":{"namedSet":{"id":"0"}},"namedSetOfFiles":{"files":[{"name":"a/p/stage_0_plan.binpb","uri":"file:///out/a/p/stage_0_plan.binpb"},{"name":"a/p/stage_1_plan.binpb","uri":"file:///out/a/p/stage_1_plan.binpb"}]}}"#,
            r#"{"id":{"targetCompleted":{"label":"//a:p"}},"completed":{"success":true,"outputGroup":[{"name":"default","fileSets":[{"id":"0"}]}]}}"#,
        ]
        .join("\n"),
    )
    .unwrap();
    let err = parse_build_events(&two, &strings(&["//a:p"])).unwrap_err();
    assert!(err.contains("expected one stage_<N>_plan.binpb"), "{err}");
}

#[test]
fn plan_digest_ignores_only_identity() {
    let p1 = sample_plan("identity-a", vec![sample_invocation("t/0/m/0", 0, false)]);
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

/// A stage's file of simulations of one simulation of the call `t/0/m/0`
/// at `position`, which its type named `name`.
fn simulations_file(position: u32, name: &str) -> Vec<u8> {
    StageSimulations {
        simulations: vec![StageSimulation {
            invocation: "t/0/m/0".to_string(),
            position,
            name: name.to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec()
}

/// A pool's stage's compile action's files in `pool_dir`, of stage
/// `stage`: its simulations, index and state, and each set's requests and
/// its plots' markers.
fn write_compiled_stage(pool_dir: &Path, stage: u32, requests: &[(&str, &[u8])]) {
    write_bytes(
        &pool_dir.join(format!("simulations_{stage}.binpb")),
        &simulations_file(0, ""),
    );
    write_bytes(&pool_dir.join(format!("compiled_{stage}.binpb")), b"index");
    write_bytes(
        &pool_dir.join(format!("compile_state_{stage}.binpb")),
        b"state",
    );
    for (path, bytes) in requests {
        write_bytes(&pool_dir.join(path), bytes);
    }
    write_bytes(&pool_dir.join(format!("plots_{stage}/s1/0_0.arrow")), b"");
}

#[test]
fn inspect_pool_lists_each_stages_plan_and_compile_actions_files() {
    let dir = TestDir::new("inspect");
    let pool_dir = dir.path().join("ota_simulations");

    let s0 = sample_plan("pool-id-0", vec![sample_invocation("t/0/m/0", 0, false)]);
    let s1 = sample_plan("pool-id-0", vec![sample_invocation("t/0/m/0", 0, true)]);

    write_plan(&pool_dir.join("stage_0_plan.binpb"), &s0);
    write_plan(&pool_dir.join("stage_1_plan.binpb"), &s1);
    write_compiled_stage(
        &pool_dir,
        0,
        &[
            ("ordinary_requests_0/r_solo.binpb", b"solo bytes"),
            ("ordinary_requests_0/r_comb.binpb", b"combined bytes"),
            ("mismatch_requests_0/mm_solo.binpb", b"mismatch bytes"),
        ],
    );
    // A stage that the pool doesn't reach isn't listed.
    write_bytes(
        &pool_dir.join("stage_99_plan.binpb"),
        b"corrupt stale stage",
    );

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

    let stage = &pool.stages[0];
    assert_eq!(stage.stage, Some(0));
    assert_eq!(stage.identity, "pool-id-0");
    assert_eq!(stage.plan_sha256, plan_without_identity_sha256(&s0));
    assert_eq!(
        stage.requests,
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
        stage.mismatch_requests,
        vec![RequestDigest {
            name: "mm_solo.binpb".to_string(),
            sha256: sha256_hex(b"mismatch bytes"),
            ..Default::default()
        }]
    );
    assert_eq!(
        (
            stage.simulations_sha256.as_str(),
            stage.compiled_sha256.as_str(),
            stage.state_sha256.as_str()
        ),
        (
            sha256_hex(&simulations_file(0, "")).as_str(),
            sha256_hex(b"index").as_str(),
            sha256_hex(b"state").as_str()
        )
    );
    assert_eq!(
        stage.unnamed_simulations_sha256,
        unnamed_simulations_sha256(&simulations_file(0, "")).unwrap()
    );
    assert_eq!(
        stage.plots,
        vec![RequestDigest {
            name: "s1/0_0.arrow".to_string(),
            sha256: sha256_hex(b""),
            ..Default::default()
        }]
    );

    // The last stage compiles nothing.
    let last = &pool.stages[1];
    assert_eq!(last.stage, Some(1));
    assert_eq!(last.plan_sha256, plan_without_identity_sha256(&s1));
    assert!(last.requests.is_empty() && last.mismatch_requests.is_empty());
    assert!(last.compiled_sha256.is_empty() && last.plots.is_empty());
}

/// A stage's files of simulations that differ only in their simulations'
/// names, which no compile program reads, pass the gate and are reported
/// apart: where both listings give the unnamed digest and it is equal, or
/// where one listing, written before the unnamed digest was, gives none and
/// its raw digest equals the other's unnamed digest, its file holding no
/// name. Files that differ otherwise fail it, and so does a change where
/// neither listing gives the unnamed digest (proposals/done/looks.md, step 10).
#[test]
fn files_of_simulations_that_differ_only_in_names_pass_and_others_fail() {
    let dir = TestDir::new("names");
    let plan = sample_plan("pool-id", vec![sample_invocation("t/0/m/0", 0, true)]);
    // The pool's one stage that compiles, of a file of simulations `file`,
    // inspected and listed as `list` writes it and `compare` reads it.
    let listed = |tag: &str, file: Vec<u8>| -> PoolListing {
        let pool_dir = dir.path().join(tag);
        write_plan(&pool_dir.join("stage_0_plan.binpb"), &plan);
        write_plan(&pool_dir.join("stage_1_plan.binpb"), &plan);
        write_compiled_stage(&pool_dir, 0, &[("ordinary_requests_0/r.binpb", b"request")]);
        write_bytes(&pool_dir.join("simulations_0.binpb"), &file);
        let pool = inspect_pool("//blocks/a:p", PoolKind::SPEC_SIMULATIONS, &pool_dir, 1)
            .expect("inspected");
        parse_listing(&format_listing(&listing_of(vec![pool]))).expect("round trip")
    };
    let before = listed("before", simulations_file(0, ""));
    let named = listed("named", simulations_file(0, "code 7"));
    let renamed = listed("renamed", simulations_file(0, "code 6"));
    let moved = listed("moved", simulations_file(1, "code 7"));
    let (b, n) = (&before.pools[0].stages[0], &named.pools[0].stages[0]);
    assert_ne!(b.simulations_sha256, n.simulations_sha256);
    assert_eq!(b.unnamed_simulations_sha256, n.unnamed_simulations_sha256);
    assert!(!b.unnamed_simulations_sha256.is_empty());

    for (after, what) in [(&named, "named"), (&renamed, "renamed")] {
        let cmp = compare_listings(&before, after, &AllowIdentityChanges::none()).unwrap();
        assert!(cmp.passed(), "{what}: {}", cmp.format_report());
        assert!(cmp.compile_diffs.is_empty(), "{what}");
        assert_eq!(cmp.name_diffs.len(), 1, "{what}");
        let report = cmp.format_report();
        assert!(
            report.contains(
                "simulations changed only in their names (allowed): //blocks/a:p stage_0"
            ),
            "{report}"
        );
        assert!(
            report.contains("1 file(s) of simulations changed only in their names (allowed)"),
            "{report}"
        );
    }
    // Another difference of the file fails, a name changed with it or not.
    let cmp = compare_listings(&named, &moved, &AllowIdentityChanges::none()).unwrap();
    assert!(!cmp.passed());
    assert!(cmp.name_diffs.is_empty());
    assert_eq!(cmp.compile_diffs.len(), 1);
    assert!(
        cmp.compile_diffs[0].contains("its simulations"),
        "{:?}",
        cmp.compile_diffs
    );
    let cmp = compare_listings(&before, &moved, &AllowIdentityChanges::none()).unwrap();
    assert!(!cmp.passed());
    // A listing written by a tool before the unnamed digest, as a base
    // listed by main's: its text, without the field, reads, and its file of
    // no names is the named file with names cleared, which passes, both
    // ways round.
    let older_of = |listing: &PoolListing| -> PoolListing {
        let mut older = listing.clone();
        older.pools[0].stages[0].unnamed_simulations_sha256.clear();
        let text = format_listing(&older);
        assert!(!text.contains("unnamed_simulations_sha256"), "{text}");
        parse_listing(&text).expect("an older listing reads")
    };
    let older = older_of(&before);
    for (b, a, what) in [(&older, &named, "named"), (&named, &older, "unnamed")] {
        let cmp = compare_listings(b, a, &AllowIdentityChanges::none()).unwrap();
        assert!(cmp.passed(), "{what}: {}", cmp.format_report());
        assert_eq!(cmp.name_diffs.len(), 1, "{what}");
        assert!(cmp.compile_diffs.is_empty(), "{what}");
    }
    // Another difference still fails against an older listing, and so does
    // a rename against an older listing of a named file, whose own digest
    // isn't of a file of no names, and any change where neither listing has
    // the digest.
    for (b, a, what) in [
        (older.clone(), moved.clone(), "moved"),
        (older_of(&named), renamed.clone(), "renamed"),
        (older.clone(), older_of(&named), "neither"),
    ] {
        let cmp = compare_listings(&b, &a, &AllowIdentityChanges::none()).unwrap();
        assert!(!cmp.passed(), "{what}");
        assert!(cmp.name_diffs.is_empty(), "{what}");
        assert_eq!(cmp.compile_diffs.len(), 1, "{what}");
    }
    // A file that isn't one of simulations, here a field cut short, is
    // refused, not hashed as one.
    assert!(
        unnamed_simulations_sha256(&[0x12, 0x05, 0x01])
            .unwrap_err()
            .contains("can't decode a file of simulations")
    );
}

#[test]
fn inspect_pool_rejects_a_missing_compile_output_and_unknown_proto_fields() {
    let dir = TestDir::new("inspect-err");
    let pool_dir = dir.path().join("p");

    let s0 = sample_plan("id", vec![]);
    write_plan(&pool_dir.join("stage_0_plan.binpb"), &s0);
    write_plan(&pool_dir.join("stage_1_plan.binpb"), &s0);
    let err = inspect_pool("//a:p", PoolKind::SPEC_SIMULATIONS, &pool_dir, 1).unwrap_err();
    assert!(err.contains("simulations_0.binpb"), "{err}");

    // Append an unknown protobuf field (field 99, wire type 0 = varint, value 1)
    // to a valid Preparation.
    let mut with_unknown = sample_plan("id", vec![]).encode_to_vec();
    with_unknown.extend_from_slice(&[0x98, 0x06, 0x01]);
    write_bytes(&pool_dir.join("stage_0_plan.binpb"), &with_unknown);
    let err = inspect_pool("//a:p", PoolKind::SPEC_SIMULATIONS, &pool_dir, 0).unwrap_err();
    assert!(err.contains("unknown protobuf field"), "{err}");

    // Unknown field inside a nested PreparedInvocation.
    let mut inv_bytes = sample_invocation("i", 0, true).encode_to_vec();
    inv_bytes.extend_from_slice(&[0x98, 0x06, 0x01]);
    let mut outer = Vec::new();
    outer.push(0x12);
    outer.push(u8::try_from(inv_bytes.len()).unwrap());
    outer.extend_from_slice(&inv_bytes);
    write_bytes(&pool_dir.join("stage_0_plan.binpb"), &outer);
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
        compare_listings(&empty, &empty, &AllowIdentityChanges::none(),)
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
        compare_listings(&no_stages, &no_stages, &AllowIdentityChanges::none(),)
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
    assert!(
        report.contains("request changed: //blocks/ota:p ordinary_requests_0/a.binpb: h1 -> h2\n")
    );
    assert!(report.contains("request added: //blocks/ota:p ordinary_requests_0/b.binpb (hb)\n"));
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

    // Populate two pools (one spec, one sign-off), and a stage that neither
    // reaches, which must be ignored.
    let pool_a = out_root.join("blocks/ota/ota_simulations");
    let pool_b = out_root.join("blocks/ota/ota_symmetry_simulations");

    let a_s0 = sample_plan("id-ota-1", vec![sample_invocation("t/0/m/0", 0, false)]);
    let a_s1 = sample_plan("id-ota-1", vec![sample_invocation("t/0/m/0", 0, true)]);
    write_plan(&pool_a.join("stage_0_plan.binpb"), &a_s0);
    write_plan(&pool_a.join("stage_1_plan.binpb"), &a_s1);
    write_compiled_stage(
        &pool_a,
        0,
        &[
            ("ordinary_requests_0/req_a.binpb", b"ota request"),
            ("mismatch_requests_0/mm_a.binpb", b"ota mm"),
        ],
    );
    write_bytes(&pool_a.join("stage_5_plan.binpb"), b"ignore stage");

    let b_s0 = sample_plan("id-sym-1", vec![]);
    write_plan(&pool_b.join("stage_0_plan.binpb"), &b_s0);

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
{{"id":{{"namedSet":{{"id":"1"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/ota_simulations/stage_1_plan.binpb","uri":"file://{out}/blocks/ota/ota_simulations/stage_1_plan.binpb"}}]}}}}{nl}{{"id":{{"namedSet":{{"id":"2"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/ota_symmetry_simulations/stage_0_plan.binpb","uri":"file://{out}/blocks/ota/ota_symmetry_simulations/stage_0_plan.binpb"}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"@@//blocks/ota:ota_simulations"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"1"}}]}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_symmetry_simulations"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"2"}}]}}]}}}}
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
    write_plan(&pool_a.join("stage_0_plan.binpb"), &a_s0_drift);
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
    write_plan(&pool_a.join("stage_0_plan.binpb"), &a_s0_id);
    write_plan(&pool_a.join("stage_1_plan.binpb"), &a_s1_id);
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
    write_plan(&pool_b.join("stage_0_plan.binpb"), &b_s0_id);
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
        &pool_a.join("ordinary_requests_0/req_a.binpb"),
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
    assert!(String::from_utf8_lossy(&req_out).contains(
        "request changed: //blocks/ota:ota_simulations ordinary_requests_0/req_a.binpb:"
    ));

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
// Unlisted pools
// ============================================================================

#[test]
fn parse_build_events_skips_unlisted_pool_and_refuses_active_missing_plan() {
    let dir = TestDir::new("bep-unlisted");

    // 1. Active pool listed, unlisted pool (with aspect marker) skipped.
    let mixed = dir.path().join("mixed.json");
    fs::write(
        &mixed,
        [
            r#"{"id":{"namedSet":{"id":"active"}},"namedSetOfFiles":{"files":[{"name":"a/active/stage_0_plan.binpb","uri":"file:///out/a/active/stage_0_plan.binpb"}]}}"#.to_string(),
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
        err.contains("expected one stage_<N>_plan.binpb in default outputs, found 0"),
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
        err.contains("expected one stage_<N>_plan.binpb in default outputs, found 0"),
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
            r#"{"id":{"namedSet":{"id":"s"}},"namedSetOfFiles":{"files":[{"name":"a/p/stage_0_plan.binpb","uri":"file:///out/a/p/stage_0_plan.binpb"}]}}"#.to_string(),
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
fn cli_list_skips_unlisted_pools_and_refuses_active_missing_plan() {
    let dir = TestDir::new("cli-unlisted");
    let workspace = dir.path().join("ws");
    let workdir = dir.path().join("cwd");
    let out_root = dir.path().join("bazel-bin");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&workdir).unwrap();

    let active_dir = out_root.join("blocks/ota/ota_simulations");
    let s0 = sample_plan("id-ota-1", vec![]);
    let s0_bytes = s0.encode_to_vec();
    let s0_sha = sha256_hex(&s0_bytes);
    write_bytes(&active_dir.join("stage_0_plan.binpb"), &s0_bytes);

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
{{"id":{{"started":{{}}}},"started":{{"uuid":"uuid-cli-unlisted"}}}}{nl}{{"id":{{"namedSet":{{"id":"def"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/ota_simulations/stage_0_plan.binpb","uri":"file://{out}/blocks/ota/ota_simulations/stage_0_plan.binpb","digest":"{sha}"}}]}}}}{nl}{{"id":{{"namedSet":{{"id":"u"}}}},"namedSetOfFiles":{{"files":[{{"name":"blocks/ota/unlisted_em_pool/{marker}","uri":"file://{out}/blocks/ota/unlisted_em_pool/{marker}"}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_simulations"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"default","fileSets":[{{"id":"def"}}]}},{{"name":"gate_artifacts","fileSets":[{{"id":"def"}}]}}]}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:ota_simulations","aspect":"{aspect}"}}}},"completed":{{"success":true}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:unlisted_em_pool_results_0"}}}},"completed":{{"success":true}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:unlisted_em_pool"}}}},"completed":{{"success":true}}}}{nl}{{"id":{{"targetCompleted":{{"label":"//blocks/ota:unlisted_em_pool","aspect":"{aspect}"}}}},"completed":{{"success":true,"outputGroup":[{{"name":"{og}","fileSets":[{{"id":"u"}}]}}]}}}}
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

    // 2. Active pool that writes no plan MUST be refused.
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
            .contains("expected one stage_<N>_plan.binpb in default outputs, found 0"),
        "{}",
        String::from_utf8_lossy(&err_missing_strict)
    );
    assert!(!workdir.join("missing_strict.txtpb").exists());

    // 3. A scope whose every pool is unlisted is refused, writing no listing
    //    that `compare` would refuse as empty.
    let all_unlisted_env = [(OsString::from("FAKE_MODE"), OsString::from("all_unlisted"))];
    let all_unlisted_ctx = Context {
        workspace: Some(dir.path().join("ws")),
        working_dir: workdir.clone(),
        bazel: fake_bazel.as_os_str().to_os_string(),
        extra_env: &all_unlisted_env,
        kill_grace: Duration::from_secs(5),
    };
    {
        let (args, output) = (
            &["list", "--output=none_strict.txtpb"][..],
            "none_strict.txtpb",
        );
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
    sample_plan("identity", vec![calibration, other_invocation(b"identity")])
}

/// A symmetry plan bound to the layout's cells, as a block's is, or to
/// cells whose unit has another owner at the same place, is the plan of no
/// cells apart from what binds it: the gate compares them alike.
#[test]
fn a_calibration_bound_to_other_cells_is_the_same_unbound_plan() {
    use signoff_prepared::Process;
    use symmetry_measure::symmetry_plan::identity_digest;

    let (process, package) = (Process::default(), Package::default());
    let bound = |cells: Option<&[u8]>| identity_digest(&process, &package, b"", cells);
    let digests = [bound(None), bound(Some(b"R1's")), bound(Some(b"R2's"))];
    assert_ne!(digests[0], digests[1]);
    assert_ne!(digests[1], digests[2]);
    let unbound: Vec<String> = (digests.iter())
        .map(|digest| plan_without_bound_identity_sha256(&calibration_plan(digest, 8)).unwrap())
        .collect();
    assert_eq!(unbound[0], unbound[1]);
    assert_eq!(unbound[1], unbound[2]);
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
    write_plan(&pool_dir.join("stage_0_plan.binpb"), &stale);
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
    let expected_identity = identity_digest(&process, &package, spice, None);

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
        let prep = sample_plan("identity", vec![inv]);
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
        None,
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
        None,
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
        None,
    )
    .unwrap();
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
    let expected_identity = identity_digest(&process, &package, spice, None);

    let plan_of_payload = |payload: Vec<u8>| -> Preparation {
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
        let mut plan = sample_plan("", vec![inv]);
        plan.identity.clear();
        plan
    };

    // 1. Truncated varint inside `CalibrationState.batch` (field 3):
    //    phase = 3, then field 3 (len 2) containing batch_index field tag (2 << 3)
    //    followed by a dangling continuation byte 0x80.
    let truncated_batch_payload = vec![1 << 3, 3, 3 << 3 | 2, 2, 2 << 3, 0x80];
    let trunc_plan = plan_of_payload(truncated_batch_payload.clone());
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
            let reader_err = reduce(&cal_plan, &[batch], &process, &package, spice, None)
                .unwrap_err()
                .to_string();
            assert!(
                reader_err.contains(expected_err),
                "reader: expected {expected_err:?}, got {reader_err:?}"
            );
            let prep = plan_of_payload(state.encode_to_vec());
            let gate_err = plan_without_bound_identity_sha256(&prep).unwrap_err();
            assert!(
                gate_err.contains(expected_err),
                "gate: expected {expected_err:?}, got {gate_err:?}"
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
    let strict = compare_listings(&before, &after, &none).unwrap();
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
    let allowed = compare_listings(&before, &after, &signoff).unwrap();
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
    let unmoved = compare_listings(&before, &same_identity, &signoff).unwrap();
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
        let found = compare_listings(&before, &other, &signoff).unwrap();
        assert!(!found.passed());
        assert!(found.bound_plan_diffs.is_empty());
        assert_eq!(found.plan_diffs.len(), 1);
    }
    let old = pool("old", "bound-old", "");
    let found = compare_listings(&old, &after, &signoff).unwrap();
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
