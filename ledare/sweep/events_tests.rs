// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The reader of a sweep's build event file (events.rs), of event files
//! written as Bazel 9.3.3 writes them (`--build_event_json_file`): each
//! entry's report where it built; each failure in the report of each entry
//! whose own events name it, a shared action's in each; the analysis
//! failure, or the failed action, of a variant's own target as its error,
//! once; another sweep's entries none of its; and a failed action's words
//! from its stderr, or after Bazel's message in the console where its file
//! is gone. The cases of events_test.py, which this crate replaced.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sweep_rust_proto::ledare::{SweepEntry, SweepManifest, SweepOwnTarget};

use crate::events::{Read, canonical, read};
use crate::record::{Loaded, Own};
use crate::sweep_table_tests::Directory;

const PACKAGE: &str = "//p";

fn configuration() -> Value {
    json!({"id": "c0ffee"})
}

/// A sweep `s` of variants `a`, `b` and `c`, each with a DRC and an LVS
/// entry, `b` a spec check before layout too.
fn manifest() -> SweepManifest {
    let mut manifest = SweepManifest {
        sweep: "@@//p:s".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        variants: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()],
        ..Default::default()
    };
    for (variant, checks) in [
        ("a", &["drc", "lvs"][..]),
        ("b", &["drc", "lvs", "schematic"][..]),
        ("c", &["drc", "lvs"][..]),
    ] {
        for check in checks {
            manifest.entries.push(SweepEntry {
                label: format!("@@{PACKAGE}:s_{variant}_{check}_entry"),
                variant: variant.to_owned(),
                check: (*check).to_owned(),
                ..Default::default()
            });
        }
        for own in ["", "_gf180mcuD_parameters"] {
            manifest.own.push(SweepOwnTarget {
                label: format!("@@{PACKAGE}:s_{variant}{own}"),
                variant: variant.to_owned(),
                ..Default::default()
            });
        }
    }
    manifest
}

/// A path as Python's `Path.as_uri` writes it, of the plain paths of a
/// test's temporary directory.
pub fn uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

fn built(label: &str, named: &str) -> Value {
    json!({
        "id": {"targetCompleted": {"label": label, "configuration": configuration()}},
        "completed": {
            "success": true,
            "outputGroup": [{"name": "default", "fileSets": [{"id": named}]}],
        },
    })
}

/// The SHA-256 of the bytes at `path`, and their length, as Bazel records
/// a file that it built, or none of a file that isn't there.
pub fn recorded(path: &Path) -> Option<(String, String)> {
    let bytes = std::fs::read(path).ok()?;
    Some((crate::record::sha256_hex(&bytes), bytes.len().to_string()))
}

/// A named set of `files`, each with the digest and the length of its
/// bytes, as Bazel records the files that it built.
fn named(named: &str, files: &[PathBuf]) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|file| {
            let mut found = json!({
                "name": file.file_name().unwrap().to_string_lossy(),
                "uri": uri(file),
            });
            if let Some((digest, length)) = recorded(file) {
                found["digest"] = json!(digest);
                found["length"] = json!(length);
            }
            found
        })
        .collect();
    json!({"id": {"namedSet": {"id": named}}, "namedSetOfFiles": {"files": files}})
}

fn failed(label: &str, actions: &[&str]) -> Value {
    let children: Vec<Value> = actions
        .iter()
        .map(|action| {
            json!({"actionCompleted": {
                "primaryOutput": format!("bazel-out/k8-fastbuild/bin/p/{action}.binpb"),
                "label": format!("{PACKAGE}:{action}"),
                "configuration": configuration(),
            }})
        })
        .collect();
    json!({
        "id": {"targetCompleted": {"label": label, "configuration": configuration()}},
        "children": children,
        "completed": {"failureDetail": {"message": "its action failed"}},
    })
}

fn message(action: &str) -> String {
    format!(
        "bash failed: error executing Genrule command (from genrule rule target {PACKAGE}:{action}) \
         /bin/bash -c 'exit 1'\n\nUse --sandbox_debug to see verbose messages from the sandbox and \
         retain the sandbox build root for debugging"
    )
}

fn action(action: &str, stderr: &Path) -> Value {
    json!({
        "id": {"actionCompleted": {
            "primaryOutput": format!("bazel-out/k8-fastbuild/bin/p/{action}.binpb"),
            "label": format!("{PACKAGE}:{action}"),
            "configuration": configuration(),
        }},
        "action": {
            "exitCode": 1,
            "stderr": {"name": "stderr", "uri": uri(stderr)},
            "label": format!("{PACKAGE}:{action}"),
            "type": "Genrule",
            "failureDetail": {"message": message(action)},
        },
    })
}

/// What Bazel's console printed of a failed action: where, its message,
/// the action's stderr, and Bazel's next line.
fn console(action: &str, said: &str) -> Value {
    json!({
        "id": {"progress": {"opaqueCount": 1}},
        "progress": {"stderr": format!(
            "\x1b[31m\x1b[1mERROR: \x1b[0m/w/p/BUILD.bazel:1:1: Executing genrule {PACKAGE}:{action} \
             failed: (Exit 1): {}\n{said}\n\x1b[32mINFO: \x1b[0mElapsed time: 1.0s\n",
            message(action)
        )},
    })
}

fn aborted(label: &str, causes: &[&str], configuration: Value, reason: &str) -> Value {
    let mut event = json!({
        "id": {"targetConfigured": {"label": label}},
        "aborted": {"reason": reason},
    });
    if !causes.is_empty() {
        event["children"] = Value::Array(
            causes
                .iter()
                .map(|cause| json!({"configuredLabel": {"label": cause, "configuration": configuration}}))
                .collect(),
        );
    }
    event
}

fn analysis(label: &str, words: &str, configuration: Value) -> Value {
    json!({
        "id": {"configuredLabel": {"label": label, "configuration": configuration}},
        "aborted": {
            "reason": "ANALYSIS_FAILURE",
            "description": format!(
                "in broken rule {label}: \nTraceback (most recent call last):\n\tFile \
                 \"/w/p/broken.bzl\", line 1\nError in fail: {words}"
            ),
        },
    })
}

fn reading(directory: &Directory, written: &[Value]) -> Read {
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let path = directory.write("events.json", lines.as_bytes());
    read(&path, &manifest()).expect("the event file reads")
}

fn failures(pairs: &[((&str, &str), &str)]) -> BTreeMap<(String, String), String> {
    pairs
        .iter()
        .map(|((variant, check), words)| {
            (
                ((*variant).to_owned(), (*check).to_owned()),
                (*words).to_owned(),
            )
        })
        .collect()
}

fn report(variant: &str, check: &str, path: &Path) -> (String, String, PathBuf) {
    (variant.to_owned(), check.to_owned(), path.to_path_buf())
}

/// The paths of the files that the reader found, each (variant, check,
/// path).
fn paths(found: &[(String, String, Loaded)]) -> Vec<(String, String, PathBuf)> {
    found
        .iter()
        .map(|(variant, check, file)| (variant.clone(), check.clone(), file.path.clone()))
        .collect()
}

/// The entries whose own files the reader parsed, each (variant, check).
fn owned(found: &[(String, String, Own)]) -> Vec<(String, String)> {
    found
        .iter()
        .map(|(variant, check, _)| (variant.clone(), check.clone()))
        .collect()
}

fn place(variant: &str, check: &str) -> (String, String) {
    (variant.to_owned(), check.to_owned())
}

#[test]
fn each_failure_is_its_reports_or_its_variants() {
    let directory = Directory::new();
    let drc = directory.write("s_a_gf180mcuD_drc_report.binpb", b"");
    let kept = directory.write("stderr-1", b"netgen stopped: an LVS action that fails\n");
    let found = reading(
        &directory,
        &[
            named(
                "0",
                &[drc.clone(), directory.path().join("s_a_drc_entry.sh")],
            ),
            built("//p:s_a_drc_entry", "0"),
            // An aspect's events of an entry are none of its own.
            json!({
                "id": {"targetCompleted": {
                    "label": "//p:s_a_lvs_entry",
                    "aspect": "//t:ty.bzl%ty_aspect",
                    "configuration": configuration(),
                }},
                "completed": {"success": true},
            }),
            action("lvs_fails", &kept),
            failed("//p:s_a_lvs_entry", &["lvs_fails"]),
            // A stage that `b`'s two reports share, whose label names no
            // variant, and whose stderr's file the next command deleted.
            console("stage", "ngspice stopped: a stage that they share"),
            action("stage", &directory.path().join("stderr-gone")),
            failed("//p:s_b_drc_entry", &["stage"]),
            failed("//p:s_b_schematic_entry", &["stage"]),
            // `b`'s LVS report's analysis fails, sent twice, once without
            // the target that failed it.
            analysis(
                "//p:broken",
                "an LVS report whose analysis fails",
                configuration(),
            ),
            aborted(
                "//p:s_b_lvs_entry",
                &["//p:broken"],
                configuration(),
                "ANALYSIS_FAILURE",
            ),
            aborted(
                "//p:s_b_lvs_entry",
                &[],
                configuration(),
                "ANALYSIS_FAILURE",
            ),
            // `c`'s own target fails to analyse, which each of its reports
            // names.
            analysis("//p:s_c", "the variant's own target", configuration()),
            aborted(
                "//p:s_c_drc_entry",
                &["//p:s_c"],
                configuration(),
                "ANALYSIS_FAILURE",
            ),
            aborted(
                "//p:s_c_lvs_entry",
                &["//p:s_c"],
                configuration(),
                "ANALYSIS_FAILURE",
            ),
            // Another sweep's entry, whose name has `s_`'s prefix.
            failed("//p:s_other_bad_drc_entry", &["stage"]),
        ],
    );
    assert_eq!(paths(&found.reports), vec![report("a", "drc", &drc)]);
    assert_eq!(
        found.failures,
        failures(&[
            (
                ("a", "lvs"),
                "//p:lvs_fails's Genrule failed:\nnetgen stopped: an LVS action that fails"
            ),
            (
                ("b", "drc"),
                "//p:stage's Genrule failed:\nngspice stopped: a stage that they share"
            ),
            (
                ("b", "schematic"),
                "//p:stage's Genrule failed:\nngspice stopped: a stage that they share"
            ),
            (
                ("b", "lvs"),
                "the analysis of //p:broken failed: Error in fail: an LVS report whose analysis fails"
            ),
        ])
    );
    assert_eq!(
        found.errors,
        BTreeMap::from([(
            "c".to_owned(),
            "the analysis of //p:s_c failed: Error in fail: the variant's own target".to_owned()
        )])
    );
}

#[test]
fn an_own_targets_failed_action_is_the_variants() {
    let directory = Directory::new();
    let found = reading(
        &directory,
        &[
            console("s_a_gf180mcuD_parameters", "an unexposed field"),
            action("s_a_gf180mcuD_parameters", &directory.path().join("gone")),
            failed("//p:s_a_drc_entry", &["s_a_gf180mcuD_parameters"]),
            failed("//p:s_a_lvs_entry", &["s_a_gf180mcuD_parameters"]),
        ],
    );
    assert_eq!(found.failures, BTreeMap::new());
    assert_eq!(
        found.errors,
        BTreeMap::from([(
            "a".to_owned(),
            "//p:s_a_gf180mcuD_parameters's Genrule failed:\nan unexposed field".to_owned()
        )])
    );
}

/// A variant's own target that fails, as its requirements' merge, while a
/// report of it builds, as its layout's, which reads its parameters and not
/// that merge: each report that it kept is its failure, and the variant's
/// other reports stand.
#[test]
fn an_own_targets_failure_where_a_report_built() {
    let directory = Directory::new();
    let drc = directory.write("s_a_gf180mcuD_drc_report.binpb", b"");
    let found = reading(
        &directory,
        &[
            named("0", std::slice::from_ref(&drc)),
            built("//p:s_a_drc_entry", "0"),
            console("s_a_gf180mcuD_parameters", "the merge stopped"),
            action("s_a_gf180mcuD_parameters", &directory.path().join("gone")),
            failed("//p:s_a_lvs_entry", &["s_a_gf180mcuD_parameters"]),
        ],
    );
    assert_eq!(found.errors, BTreeMap::new());
    assert_eq!(paths(&found.reports), vec![report("a", "drc", &drc)]);
    assert_eq!(
        found.failures,
        failures(&[(
            ("a", "lvs"),
            "//p:s_a_gf180mcuD_parameters's Genrule failed:\nthe merge stopped"
        )])
    );
}

/// The sweep of `manifest` with each variant's entry of its merged
/// parameters, `parameters`, and its requirements' merge among its own
/// targets.
fn manifest_with_parameters() -> SweepManifest {
    let mut found = manifest();
    for variant in ["a", "b", "c"] {
        found.entries.push(SweepEntry {
            label: format!("@@{PACKAGE}:s_{variant}_parameters_entry"),
            variant: variant.to_owned(),
            check: "parameters".to_owned(),
            ..Default::default()
        });
        found.own.push(SweepOwnTarget {
            label: format!("@@{PACKAGE}:s_{variant}_gf180mcuD_requirements"),
            variant: variant.to_owned(),
            ..Default::default()
        });
    }
    found
}

/// A variant whose merged parameters built, its entry `parameters`, which
/// is no report, but whose own target failed before any report did: its
/// own target's analysis (`a`), as the attribution fixture's `whole`, or
/// its requirements' merge (`b`). Each failed whole, its error once, and
/// its parameters' file still reaches the record.
#[test]
fn a_variant_whose_parameters_alone_built_failed_whole() {
    let directory = Directory::new();
    let parameters: Vec<PathBuf> = ["a", "b"]
        .iter()
        .map(|variant| directory.write(&format!("s_{variant}_gf180mcuD_parameters.binpb"), b"p"))
        .collect();
    let written = [
        named("0", std::slice::from_ref(&parameters[0])),
        built("//p:s_a_parameters_entry", "0"),
        named("1", std::slice::from_ref(&parameters[1])),
        built("//p:s_b_parameters_entry", "1"),
        analysis("//p:s_a", "the variant's own target", configuration()),
        aborted(
            "//p:s_a_drc_entry",
            &["//p:s_a"],
            configuration(),
            "ANALYSIS_FAILURE",
        ),
        aborted(
            "//p:s_a_lvs_entry",
            &["//p:s_a"],
            configuration(),
            "ANALYSIS_FAILURE",
        ),
        console("s_b_gf180mcuD_requirements", "a requirement out of range"),
        action("s_b_gf180mcuD_requirements", &directory.path().join("gone")),
        failed("//p:s_b_drc_entry", &["s_b_gf180mcuD_requirements"]),
        failed("//p:s_b_lvs_entry", &["s_b_gf180mcuD_requirements"]),
        failed("//p:s_b_schematic_entry", &["s_b_gf180mcuD_requirements"]),
    ];
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let path = directory.write("events.json", lines.as_bytes());
    let found = read(&path, &manifest_with_parameters()).expect("the event file reads");
    assert_eq!(
        paths(&found.reports),
        vec![
            report("a", "parameters", &parameters[0]),
            report("b", "parameters", &parameters[1]),
        ]
    );
    assert_eq!(found.failures, BTreeMap::new());
    assert_eq!(
        found.errors,
        BTreeMap::from([
            (
                "a".to_owned(),
                "the analysis of //p:s_a failed: Error in fail: the variant's own target"
                    .to_owned()
            ),
            (
                "b".to_owned(),
                "//p:s_b_gf180mcuD_requirements's Genrule failed:\na requirement out of range"
                    .to_owned()
            ),
        ])
    );
}

/// The entries of keys of the PDK's list: each names its own file after
/// itself, `<name>.txtpb`, apart from the report of the run that answers
/// it, which two keys of one run name alike; a key that no run answers is
/// its own file alone, a status, no report, so that a variant of which only
/// such entries built, whose own target failed, failed whole, its error
/// once; and the sweep's entry of its PDK, of no variant, its own file and
/// the block's figures, a report.
#[test]
fn the_entries_of_keys_and_their_statuses() {
    let directory = Directory::new();
    let mut manifest = manifest();
    for (variant, check) in [
        ("a", "antenna"),
        ("a", "high_voltage_wells"),
        ("c", "high_voltage_wells"),
        ("", "pdk"),
    ] {
        let name = if variant.is_empty() {
            format!("s_{check}_entry")
        } else {
            format!("s_{variant}_{check}_entry")
        };
        manifest.entries.push(SweepEntry {
            label: format!("@@{PACKAGE}:{name}"),
            variant: variant.to_owned(),
            check: check.to_owned(),
            ..Default::default()
        });
    }
    let drc = directory.write("s_a_gf180mcuD_drc_report.binpb", b"");
    let own = |name: &str, text: &str| directory.write(&format!("{name}.txtpb"), text.as_bytes());
    let a_drc = own(
        "s_a_drc_entry",
        "key: \"drc\"\nstatus: \"run\"\nruns { tool: \"//pdk:drc_tool\" field: \"drc\" keys: \"drc\" keys: \"antenna\" }\n",
    );
    let a_antenna = own(
        "s_a_antenna_entry",
        "key: \"antenna\"\nstatus: \"run\"\nruns { tool: \"//pdk:drc_tool\" field: \"drc\" keys: \"drc\" keys: \"antenna\" }\n",
    );
    let unimplemented =
        "key: \"high_voltage_wells\"\nstatus: \"unimplemented\"\nreason: \"none\"\n";
    let a_wells = own("s_a_high_voltage_wells_entry", unimplemented);
    let c_wells = own("s_c_high_voltage_wells_entry", unimplemented);
    let pdk = own("s_pdk_entry", "pdk: \"gf180mcuD\"\nblock: \"//b:block\"\n");
    let figures = directory.write("transient_figures.binpb", b"");
    let written = [
        named("0", &[a_drc.clone(), drc.clone()]),
        built("//p:s_a_drc_entry", "0"),
        named("1", &[a_antenna.clone(), drc.clone()]),
        built("//p:s_a_antenna_entry", "1"),
        named("2", std::slice::from_ref(&a_wells)),
        built("//p:s_a_high_voltage_wells_entry", "2"),
        named("3", std::slice::from_ref(&c_wells)),
        built("//p:s_c_high_voltage_wells_entry", "3"),
        named("4", &[pdk.clone(), figures.clone()]),
        built("//p:s_pdk_entry", "4"),
        analysis("//p:s_c", "the variant's own target", configuration()),
        aborted(
            "//p:s_c_drc_entry",
            &["//p:s_c"],
            configuration(),
            "ANALYSIS_FAILURE",
        ),
        aborted(
            "//p:s_c_lvs_entry",
            &["//p:s_c"],
            configuration(),
            "ANALYSIS_FAILURE",
        ),
    ];
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let path = directory.write("events.json", lines.as_bytes());
    let found = read(&path, &manifest).expect("the event file reads");
    assert_eq!(
        paths(&found.reports),
        vec![
            report("a", "drc", &drc),
            report("a", "antenna", &drc),
            report("", "pdk", &figures),
        ]
    );
    assert_eq!(
        owned(&found.entries),
        vec![
            place("a", "drc"),
            place("a", "antenna"),
            place("a", "high_voltage_wells"),
            place("c", "high_voltage_wells"),
            place("", "pdk"),
        ]
    );
    assert_eq!(found.failures, BTreeMap::new());
    assert_eq!(
        found.errors,
        BTreeMap::from([(
            "c".to_owned(),
            "the analysis of //p:s_c failed: Error in fail: the variant's own target".to_owned()
        )])
    );
}

/// A variant's entry of the other runs that builds a run, the voltages'
/// family's under `supply_voltage` alone: a report, not a status, so that a
/// variant of which it built, whose own target failed, failed in its other
/// entries alone, not whole.
#[test]
fn an_entry_of_other_runs_that_builds_one_is_a_report() {
    let directory = Directory::new();
    let mut manifest = manifest();
    manifest.entries.push(SweepEntry {
        label: format!("@@{PACKAGE}:s_c+_runs_entry"),
        variant: "c".to_owned(),
        check: "_runs".to_owned(),
        ..Default::default()
    });
    let voltages = directory.write("s_c_gf180mcuD_voltages_report.binpb", b"");
    let own = directory.write(
        "s_c+_runs_entry.txtpb",
        b"key: \"_runs\"\nstatus: \"run\"\nruns { tool: \"//pdk:voltages_tool\" \
          field: \"voltages\" keys: \"supply_voltage\" }\n",
    );
    let written = [
        named("0", &[own.clone(), voltages.clone()]),
        built("//p:s_c+_runs_entry", "0"),
        analysis("//p:s_c", "the variant's own target", configuration()),
        aborted(
            "//p:s_c_drc_entry",
            &["//p:s_c"],
            configuration(),
            "ANALYSIS_FAILURE",
        ),
    ];
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let path = directory.write("events.json", lines.as_bytes());
    let found = read(&path, &manifest).expect("the event file reads");
    assert_eq!(paths(&found.reports), vec![report("c", "_runs", &voltages)]);
    assert_eq!(owned(&found.entries), vec![place("c", "_runs")]);
    assert_eq!(found.errors, BTreeMap::new());
    assert_eq!(
        found.failures,
        failures(&[(
            ("c", "drc"),
            "the analysis of //p:s_c failed: Error in fail: the variant's own target"
        )])
    );
}

/// A report of an entry of the sign-off is placed only where it is the one
/// that the build wrote: `a`'s DRC report, which a later build replaced at
/// its path, of another length and digest than the event file records, is
/// its entry's failure, not a report; and `b`'s, of an entry that failed,
/// which the build wrote and a clean removed, is its failure, with why, not
/// left out without a word.
#[test]
fn a_sign_off_report_is_the_builds() {
    let directory = Directory::new();
    let own = |variant: &str| {
        directory.write(
            &format!("s_{variant}_drc_entry.txtpb"),
            format!(
                "key: \"drc\"\nstatus: \"run\"\nruns {{ tool: \"drc_tool\" field: \"drc\" \
                 keys: \"drc\" report: \"s_{variant}_gf180mcuD_drc_report.binpb\" }}\n"
            )
            .as_bytes(),
        )
    };
    let own_a = own("a");
    let own_b = own("b");
    let (digest_a, digest_b) = (recorded(&own_a).unwrap().0, recorded(&own_b).unwrap().0);
    let replaced = directory.write("s_a_gf180mcuD_drc_report.binpb", b"later!");
    let removed = directory.path().join("s_b_gf180mcuD_drc_report.binpb");
    let built_digest = crate::record::sha256_hex(b"built");
    let written = [
        named_with(
            "0",
            &[
                (&own_a, Some(&digest_a), None),
                (&replaced, Some(&built_digest), Some("5")),
            ],
        ),
        built("//p:s_a_drc_entry", "0"),
        named_with(
            "1",
            &[(&own_b, Some(&digest_b), None), (&removed, None, None)],
        ),
        json!({
            "id": {"targetCompleted": {"label": "//p:s_b_drc_entry", "configuration": configuration()}},
            "completed": {
                "outputGroup": [{"name": "default", "fileSets": [{"id": "1"}], "incomplete": true}],
                "failureDetail": {"message": "its build failed"},
            },
        }),
    ];
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let path = directory.write("events.json", lines.as_bytes());
    let found = read(&path, &manifest()).expect("the event file reads");
    assert_eq!(paths(&found.reports), Vec::new());
    assert!(
        found.failures[&("a".to_owned(), "drc".to_owned())]
            .contains("isn't the one that the build wrote: 6 bytes, not the build's 5"),
        "{:?}",
        found.failures
    );
    assert!(
        found.failures[&("b".to_owned(), "drc".to_owned())].contains("is no longer at"),
        "{:?}",
        found.failures
    );
}

/// What a failed entry of another kind than the sign-off's built, as a spec
/// check's passing shard beside a failed one, is no report, as before the
/// entries were a key's, so that the check shows its failure alone, never a
/// shard's passing value as the worst.
#[test]
fn a_failed_spec_checks_shards_stand_as_before() {
    let directory = Directory::new();
    let shard = directory.write("s_b_report_0.txtpb", b"");
    let stderr = directory.write("stderr-shard", b"ngspice stopped: the second shard");
    let written = [
        named("0", std::slice::from_ref(&shard)),
        action("shard_1", &stderr),
        json!({
            "id": {"targetCompleted": {"label": "//p:s_b_schematic_entry", "configuration": configuration()}},
            "children": [{"actionCompleted": {
                "primaryOutput": "bazel-out/k8-fastbuild/bin/p/shard_1.binpb",
                "label": "//p:shard_1",
                "configuration": configuration(),
            }}],
            "completed": {
                "outputGroup": [{"name": "default", "fileSets": [{"id": "0"}], "incomplete": true}],
                "failureDetail": {"message": "its action failed"},
            },
        }),
    ];
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let path = directory.write("events.json", lines.as_bytes());
    let found = read(&path, &manifest()).expect("the event file reads");
    assert_eq!(paths(&found.reports), Vec::new());
    assert_eq!(owned(&found.entries), Vec::new());
    assert_eq!(
        found.failures,
        failures(&[(
            ("b", "schematic"),
            "//p:shard_1's Genrule failed:\nngspice stopped: the second shard"
        )])
    );
}

/// A named set of `files`, each with the digest and the length that the
/// event file records of it, as Bazel writes them, or none.
fn named_with(named: &str, files: &[(&Path, Option<&str>, Option<&str>)]) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|(file, digest, length)| {
            let mut found = json!({
                "name": file.file_name().unwrap().to_string_lossy(),
                "uri": uri(file),
            });
            if let Some(digest) = digest {
                found["digest"] = json!(digest);
            }
            if let Some(length) = length {
                found["length"] = json!(length);
            }
            found
        })
        .collect();
    json!({"id": {"namedSet": {"id": named}}, "namedSetOfFiles": {"files": files}})
}

/// A variant's merged parameters' file is held to what the event file
/// records of the build's: `a`'s, replaced at its path after the build, is
/// its entry's failure, of no digest; `b`'s, whose bytes are the build's,
/// gives the digest of those bytes; and `c`'s, of an event file that
/// records no digest of it, can't be verified, its entry's failure, never
/// the bytes at its path taken.
#[test]
fn a_parameters_file_is_the_builds() {
    let directory = Directory::new();
    let a = directory.write("s_a_gf180mcuD_parameters.binpb", b"later!");
    let b = directory.write("s_b_gf180mcuD_parameters.binpb", b"b-params");
    let c = directory.write("s_c_gf180mcuD_parameters.binpb", b"c-params");
    let built_a = crate::record::sha256_hex(b"built");
    let later_a = crate::record::sha256_hex(b"later!");
    let digest_b = crate::record::sha256_hex(b"b-params");
    let written = [
        named_with("0", &[(&a, Some(&built_a), Some("5"))]),
        built("//p:s_a_parameters_entry", "0"),
        named_with("1", &[(&b, Some(&digest_b), Some("8"))]),
        built("//p:s_b_parameters_entry", "1"),
        named_with("2", &[(&c, None, None)]),
        built("//p:s_c_parameters_entry", "2"),
    ];
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let path = directory.write("events.json", lines.as_bytes());
    let found = read(&path, &manifest_with_parameters()).expect("the event file reads");
    assert_eq!(paths(&found.reports), vec![report("b", "parameters", &b)]);
    // The record's digest is of the bytes that the reader reads of it,
    // held to the build's digest.
    assert_eq!(
        found
            .reports
            .iter()
            .map(|(_, _, file)| crate::record::sha256_hex(&file.bytes().unwrap()))
            .collect::<Vec<_>>(),
        vec![digest_b]
    );
    assert_eq!(
        found.failures,
        failures(&[
            (
                ("a", "parameters"),
                &format!(
                    "//p:s_a_parameters_entry built, but the reader can't read it: its file \
                     s_a_gf180mcuD_parameters.binpb at {} isn't the one that the build wrote: 6 \
                     bytes, not the build's 5, its sha256 {later_a}, not the build's digest \
                     {built_a}; a later build may have replaced it: build the sweep again",
                    a.display()
                )
            ),
            (
                ("c", "parameters"),
                &format!(
                    "//p:s_c_parameters_entry built, but the reader can't read it: its file \
                     s_c_gf180mcuD_parameters.binpb at {} can't be verified: the event file \
                     records no digest of it",
                    c.display()
                )
            ),
        ])
    );
    assert_eq!(found.errors, BTreeMap::new());
}

/// Of a build whose digest function is none that the reader computes, as
/// BLAKE3, which the options' event names, a file is never taken by its
/// length alone: `a`'s parameters, intact, and `c`'s, replaced by one of the
/// same size, can't be verified, which is each entry's failure, no digest
/// in the record; `b`'s, replaced by one of another length, isn't the
/// build's.
#[test]
fn a_parameters_file_of_another_digest_function() {
    let directory = Directory::new();
    let a = directory.write("s_a_gf180mcuD_parameters.binpb", b"a-params");
    let b = directory.write("s_b_gf180mcuD_parameters.binpb", b"b-params, later");
    let c = directory.write("s_c_gf180mcuD_parameters.binpb", b"c-PARAMS");
    let blake3 = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";
    let written = [
        json!({
            "id": {"optionsParsed": {}},
            "optionsParsed": {
                "startupOptions": ["--max_idle_secs=10800", "--digest_function=blake3"],
                "explicitStartupOptions": ["--digest_function=blake3"],
            },
        }),
        named_with("0", &[(&a, Some(blake3), Some("8"))]),
        built("//p:s_a_parameters_entry", "0"),
        named_with("1", &[(&b, Some(blake3), Some("8"))]),
        built("//p:s_b_parameters_entry", "1"),
        named_with("2", &[(&c, Some(blake3), Some("8"))]),
        built("//p:s_c_parameters_entry", "2"),
    ];
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let path = directory.write("events.json", lines.as_bytes());
    let found = read(&path, &manifest_with_parameters()).expect("the event file reads");
    assert_eq!(paths(&found.reports), Vec::new());
    let unverified = |variant: &str, path: &Path| {
        format!(
            "//p:s_{variant}_parameters_entry built, but the reader can't read it: its file \
             s_{variant}_gf180mcuD_parameters.binpb at {} can't be verified: the build's digest \
             function, blake3, is none that the reader computes (SHA-256, SHA-384, SHA-512): \
             build the sweep with --digest_function=sha256",
            path.display()
        )
    };
    assert_eq!(
        found.failures,
        BTreeMap::from([
            (
                ("a".to_owned(), "parameters".to_owned()),
                unverified("a", &a)
            ),
            (
                ("b".to_owned(), "parameters".to_owned()),
                format!(
                    "//p:s_b_parameters_entry built, but the reader can't read it: its file \
                     s_b_gf180mcuD_parameters.binpb at {} isn't the one that the build wrote: 15 \
                     bytes, not the build's 8; a later build may have replaced it: build the \
                     sweep again",
                    b.display()
                )
            ),
            (
                ("c".to_owned(), "parameters".to_owned()),
                unverified("c", &c)
            ),
        ])
    );
}

/// Of a build whose digest function is one that the reader computes but
/// SHA-256's, as SHA-512, a file is held to its digest by it: an intact
/// report of an entry of the sign-off stands, and one replaced by another
/// of the same size is its entry's failure.
#[test]
fn a_sign_off_report_of_another_digest_function() {
    use sha2::Digest;
    let directory = Directory::new();
    let own = |variant: &str| {
        directory.write(
            &format!("s_{variant}_drc_entry.txtpb"),
            format!(
                "key: \"drc\"\nstatus: \"run\"\nruns {{ tool: \"drc_tool\" field: \"drc\" \
                 keys: \"drc\" report: \"s_{variant}_gf180mcuD_drc_report.binpb\" }}\n"
            )
            .as_bytes(),
        )
    };
    let hex = |bytes: &[u8]| -> String {
        sha2::Sha512::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    };
    let intact = directory.write("s_a_gf180mcuD_drc_report.binpb", b"drc-a");
    let replaced = directory.write("s_b_gf180mcuD_drc_report.binpb", b"drc-B");
    let (own_a, own_b) = (own("a"), own("b"));
    let written = [
        json!({
            "id": {"optionsParsed": {}},
            "optionsParsed": {"startupOptions": ["--digest_function=SHA512"]},
        }),
        named_with(
            "0",
            &[
                (&own_a, Some(&hex(&std::fs::read(&own_a).unwrap())), None),
                (&intact, Some(&hex(b"drc-a")), Some("5")),
            ],
        ),
        built("//p:s_a_drc_entry", "0"),
        named_with(
            "1",
            &[
                (&own_b, Some(&hex(&std::fs::read(&own_b).unwrap())), None),
                (&replaced, Some(&hex(b"drc-b")), Some("5")),
            ],
        ),
        built("//p:s_b_drc_entry", "1"),
    ];
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let path = directory.write("events.json", lines.as_bytes());
    let found = read(&path, &manifest()).expect("the event file reads");
    assert_eq!(paths(&found.reports), vec![report("a", "drc", &intact)]);
    assert!(
        found.failures[&("b".to_owned(), "drc".to_owned())]
            .contains("isn't the one that the build wrote: its sha512"),
        "{:?}",
        found.failures
    );
}

/// What the reader says of `variant`'s DRC entry whose events name no own
/// file of it, its file of its runs.
fn names_none(variant: &str) -> String {
    format!("the event file names no file s_{variant}_drc_entry.txtpb of it")
}

/// Events of an entry of the sign-off that name its report but not its own
/// file, its file of its runs, of a SHA-256 build: each file that they name
/// is held to what they record of it, whatever else they name of the entry,
/// so that `a`'s DRC report, replaced at its path by another of the same
/// size, is its entry's failure, never a report; and the file that they
/// leave out is the entry's diagnostic.
#[test]
fn a_replaced_report_without_its_entrys_file_is_refused() {
    let directory = Directory::new();
    let replaced = directory.write("s_a_gf180mcuD_drc_report.binpb", b"later");
    let built_digest = crate::record::sha256_hex(b"built");
    let found = reading(
        &directory,
        &[
            named_with("0", &[(&replaced, Some(&built_digest), Some("5"))]),
            built("//p:s_a_drc_entry", "0"),
        ],
    );
    assert_eq!(paths(&found.reports), Vec::new());
    assert!(
        found.failures[&("a".to_owned(), "drc".to_owned())].contains(&format!(
            "isn't the one that the build wrote: its sha256 {}, not the build's digest \
             {built_digest}",
            crate::record::sha256_hex(b"later")
        )),
        "{:?}",
        found.failures
    );
    assert!(
        found.diagnostics[&("a".to_owned(), "drc".to_owned())].contains(&names_none("a")),
        "{:?}",
        found.diagnostics
    );
}

/// The same of a BLAKE3 build, whose digests the reader can't verify: `b`'s
/// DRC report, intact, is its entry's failure, never a report taken by its
/// length alone, and the file that the events leave out its diagnostic.
#[test]
fn a_blake3_report_without_its_entrys_file_is_refused() {
    let directory = Directory::new();
    let intact = directory.write("s_b_gf180mcuD_drc_report.binpb", b"built");
    let blake3 = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";
    let found = reading(
        &directory,
        &[
            json!({
                "id": {"optionsParsed": {}},
                "optionsParsed": {"startupOptions": ["--digest_function=blake3"]},
            }),
            named_with("0", &[(&intact, Some(blake3), Some("5"))]),
            built("//p:s_b_drc_entry", "0"),
        ],
    );
    assert_eq!(paths(&found.reports), Vec::new());
    assert!(
        found.failures[&("b".to_owned(), "drc".to_owned())].contains(
            "can't be verified: the build's digest function, blake3, is none that the reader \
             computes"
        ),
        "{:?}",
        found.failures
    );
    assert!(
        found.diagnostics[&("b".to_owned(), "drc".to_owned())].contains(&names_none("b")),
        "{:?}",
        found.diagnostics
    );
}

/// A report whose event records its length but no digest can't be
/// verified, and is refused, never placed, as one of a digest function that
/// the reader doesn't compute, of an entry that built and of one that failed
/// alike: `a`'s DRC report and `b`'s, each replaced by another of the same
/// size, are each entry's failure, never a report taken by its length alone.
#[test]
fn a_same_size_report_without_a_digest_is_refused() {
    let directory = Directory::new();
    let own = |variant: &str| {
        directory.write(
            &format!("s_{variant}_drc_entry.txtpb"),
            format!(
                "key: \"drc\"\nstatus: \"run\"\nruns {{ tool: \"drc_tool\" field: \"drc\" \
                 keys: \"drc\" report: \"s_{variant}_gf180mcuD_drc_report.binpb\" }}\n"
            )
            .as_bytes(),
        )
    };
    let (own_a, own_b) = (own("a"), own("b"));
    let (digest_a, digest_b) = (recorded(&own_a).unwrap().0, recorded(&own_b).unwrap().0);
    let report_a = directory.write("s_a_gf180mcuD_drc_report.binpb", b"later");
    let report_b = directory.write("s_b_gf180mcuD_drc_report.binpb", b"LATER");
    let found = reading(
        &directory,
        &[
            named_with(
                "0",
                &[
                    (&own_a, Some(&digest_a), None),
                    (&report_a, None, Some("5")),
                ],
            ),
            built("//p:s_a_drc_entry", "0"),
            named_with(
                "1",
                &[
                    (&own_b, Some(&digest_b), None),
                    (&report_b, None, Some("5")),
                ],
            ),
            json!({
                "id": {"targetCompleted": {"label": "//p:s_b_drc_entry", "configuration": configuration()}},
                "completed": {
                    "outputGroup": [{"name": "default", "fileSets": [{"id": "1"}], "incomplete": true}],
                    "failureDetail": {"message": "its build failed"},
                },
            }),
        ],
    );
    assert_eq!(paths(&found.reports), Vec::new());
    for (variant, path) in [("a", &report_a), ("b", &report_b)] {
        assert!(
            found.failures[&place(variant, "drc")].contains(&format!(
                "its file s_{variant}_gf180mcuD_drc_report.binpb at {} can't be verified: the \
                 event file records no digest of it",
                path.display()
            )),
            "{:?}",
            found.failures
        );
    }
}

/// The same of a BLAKE3 build whose event of a report records no digest: it
/// can't be verified, and is refused, never placed.
#[test]
fn a_blake3_report_without_a_digest_is_refused() {
    let directory = Directory::new();
    let report = directory.write("s_a_gf180mcuD_drc_report.binpb", b"built");
    let found = reading(
        &directory,
        &[
            json!({
                "id": {"optionsParsed": {}},
                "optionsParsed": {"startupOptions": ["--digest_function=blake3"]},
            }),
            named_with("0", &[(&report, None, Some("5"))]),
            built("//p:s_a_drc_entry", "0"),
        ],
    );
    assert_eq!(paths(&found.reports), Vec::new());
    assert!(
        found.failures[&place("a", "drc")].contains(
            "can't be verified: the event file records \
                                                    no digest of it"
        ),
        "{:?}",
        found.failures
    );
}

/// Each abort's words by its event's kind, label and configuration, as a
/// target's two configurations fail apart.
#[test]
fn two_configurations_of_one_label() {
    let directory = Directory::new();
    let (one, two) = (json!({"id": "one"}), json!({"id": "two"}));
    let found = reading(
        &directory,
        &[
            analysis("//p:stage", "the first stage's", one.clone()),
            analysis("//p:stage", "the second stage's", two.clone()),
            aborted("//p:s_a_drc_entry", &["//p:stage"], one, "ANALYSIS_FAILURE"),
            aborted("//p:s_a_lvs_entry", &["//p:stage"], two, "ANALYSIS_FAILURE"),
        ],
    );
    assert_eq!(
        found.failures,
        failures(&[
            (
                ("a", "drc"),
                "the analysis of //p:stage failed: Error in fail: the first stage's"
            ),
            (
                ("a", "lvs"),
                "the analysis of //p:stage failed: Error in fail: the second stage's"
            ),
        ])
    );
}

/// Two configurations of one action that fail with one message, which the
/// console prints twice, each with its own words, after the next command
/// deleted their stderr's files: neither is given the other's words, but
/// each the message.
#[test]
fn two_configurations_of_one_action_whose_stderr_is_gone() {
    let directory = Directory::new();
    let mut written = vec![
        console("stage", "ngspice stopped: fastbuild's"),
        console("stage", "ngspice stopped: opt's"),
    ];
    for (id, check) in [("one", "drc"), ("two", "lvs")] {
        let mut completed = action("stage", &directory.path().join(format!("gone-{id}")));
        completed["id"]["actionCompleted"]["configuration"] = json!({"id": id});
        let mut entry = failed(&format!("//p:s_a_{check}_entry"), &["stage"]);
        entry["children"][0]["actionCompleted"]["configuration"] = json!({"id": id});
        written.extend([completed, entry]);
    }
    let found = reading(&directory, &written);
    let first = message("stage");
    let words = format!(
        "//p:stage's Genrule failed:\n{}",
        first.lines().next().unwrap()
    );
    assert_eq!(
        found.failures,
        failures(&[(("a", "drc"), &words), (("a", "lvs"), &words)])
    );
}

/// A stage's compile action that fails, whose stderr's file the next command
/// deleted, as the console printed it: its message, Bazel's hint of
/// `--sandbox_debug`, and the program's words; and its message again, of the
/// solver's template expansion that its outputs feed, with no words after
/// it. The entry that waited on it is given the program's words.
#[test]
fn a_failure_printed_again_without_words_keeps_the_ones_printed_with_it() {
    let directory = Directory::new();
    let printed = |prefix: &str, after: &str| {
        json!({
            "id": {"progress": {"opaqueCount": 1}},
            "progress": {"stderr": format!(
                "\x1b[31m\x1b[1mERROR: \x1b[0m/w/p/BUILD.bazel:1:1: {prefix} failed: (Exit 1): {}\n\n\
                 Use --sandbox_debug to see verbose messages from the sandbox\n{after}",
                message("compile")
            )},
        })
    };
    let found = reading(
        &directory,
        &[
            printed(
                "Compiling the simulations of //p:pool_plan_0",
                "net 'all': ngspice can't save a net of that name\n",
            ),
            printed(
                "Expanding [solve/plots] into actions.",
                "\x1b[31m\x1b[1mERROR: \x1b[0mBuild did NOT complete successfully\n",
            ),
            action("compile", &directory.path().join("stderr-gone")),
            failed("//p:s_b_schematic_entry", &["compile"]),
        ],
    );
    assert_eq!(
        found.failures,
        failures(&[(
            ("b", "schematic"),
            "//p:compile's Genrule failed:\nnet 'all': ngspice can't save a net of that name"
        )])
    );
}

/// A stage's compile action that fails, whose stderr's file the next command
/// deleted, and whose message another action's words quote, `note: earlier
/// command: <message>`, before that action's own line: none of the other
/// action's lines are the compile's words, but the compile's own, where the
/// console printed some after its failure's line, else its message's first
/// line.
#[test]
fn a_message_within_another_actions_words_gives_none_of_its_lines() {
    let quoted = || {
        json!({
            "id": {"progress": {"opaqueCount": 1}},
            "progress": {"stderr": format!(
                "\x1b[31m\x1b[1mERROR: \x1b[0m/w/p/BUILD.bazel:2:2: Executing genrule {PACKAGE}:other \
                 failed: (Exit 1): the other's message\nnote: earlier command: {}\n\
                 other action diagnostic\n\x1b[32mINFO: \x1b[0mElapsed time: 1.0s\n",
                message("compile")
            )},
        })
    };
    let own = |after: &str| {
        json!({
            "id": {"progress": {"opaqueCount": 1}},
            "progress": {"stderr": format!(
                "\x1b[31m\x1b[1mERROR: \x1b[0m/w/p/BUILD.bazel:1:1: Compiling the simulations of \
                 {PACKAGE}:pool_plan_0 failed: (Exit 1): {}\n{after}",
                message("compile")
            )},
        })
    };
    for (printed, words) in [
        (
            own("\x1b[31m\x1b[1mERROR: \x1b[0mBuild did NOT complete successfully\n"),
            message("compile").lines().next().unwrap().to_owned(),
        ),
        (
            own("net 'all': ngspice can't save a net of that name\n"),
            "net 'all': ngspice can't save a net of that name".to_owned(),
        ),
    ] {
        let directory = Directory::new();
        let found = reading(
            &directory,
            &[
                quoted(),
                printed,
                action("compile", &directory.path().join("stderr-gone")),
                failed("//p:s_b_schematic_entry", &["compile"]),
            ],
        );
        assert_eq!(
            found.failures,
            failures(&[(
                ("b", "schematic"),
                &format!("//p:compile's Genrule failed:\n{words}")
            )])
        );
    }
}

/// An entry that built whose event names no default outputs: its report's
/// absence is said, not lost.
#[test]
fn a_built_entry_that_names_no_default_outputs() {
    let directory = Directory::new();
    let found = reading(
        &directory,
        &[json!({
            "id": {"targetCompleted": {"label": "//p:s_a_drc_entry", "configuration": configuration()}},
            "completed": {"success": true},
        })],
    );
    assert_eq!(paths(&found.reports), vec![]);
    assert_eq!(
        found.failures,
        failures(&[(
            ("a", "drc"),
            "//p:s_a_drc_entry built, but the reader can't read it: the event file names no report of it"
        )])
    );
}

/// An entry that built whose report the event file names at a remote
/// cache's URI, or at a path that is gone: that report's failure, saying
/// what to do, never a report missing without a word.
#[test]
fn a_report_that_cant_be_read() {
    let directory = Directory::new();
    let remote = json!({
        "id": {"namedSet": {"id": "0"}},
        "namedSetOfFiles": {"files": [{
            "name": "s_a_gf180mcuD_drc_report.binpb",
            "uri": "bytestream://cache/blobs/0a1b/12",
        }]},
    });
    let found = reading(
        &directory,
        &[
            remote,
            built("//p:s_a_drc_entry", "0"),
            named("1", &[directory.path().join("gone_lvs_report.binpb")]),
            built("//p:s_a_lvs_entry", "1"),
        ],
    );
    assert_eq!(paths(&found.reports), vec![]);
    assert_eq!(found.errors, BTreeMap::new());
    let drc = &found.failures[&("a".to_owned(), "drc".to_owned())];
    assert!(
        drc.contains("--nobuild_event_json_file_path_conversion"),
        "{drc}"
    );
    assert!(
        drc.starts_with(
            "//p:s_a_drc_entry built, but the reader can't read it: the event file names its report \
             s_a_gf180mcuD_drc_report.binpb at bytestream://cache/blobs/0a1b/12"
        ),
        "{drc}"
    );
    assert!(found.failures[&("a".to_owned(), "lvs".to_owned())].contains("is no longer at"));
}

/// An abort that is no failure of analysis, as `SKIPPED`, is the entry's
/// status, which a report that it built overrides.
#[test]
fn bazels_reason_for_stopping_an_entry() {
    let directory = Directory::new();
    let drc = directory.write("s_a_gf180mcuD_drc_report.binpb", b"");
    let found = reading(
        &directory,
        &[
            aborted("//p:s_a_drc_entry", &[], configuration(), "SKIPPED"),
            named("0", std::slice::from_ref(&drc)),
            built("//p:s_a_drc_entry", "0"),
            aborted("//p:s_a_lvs_entry", &[], configuration(), "SKIPPED"),
        ],
    );
    assert_eq!(paths(&found.reports), vec![report("a", "drc", &drc)]);
    assert_eq!(
        found.failures,
        failures(&[(("a", "lvs"), "Bazel stopped it (SKIPPED)")])
    );
}

#[test]
fn an_abort_that_names_no_target() {
    let directory = Directory::new();
    let found = reading(
        &directory,
        &[aborted(
            "//p:s_a_drc_entry",
            &[],
            configuration(),
            "ANALYSIS_FAILURE",
        )],
    );
    assert_eq!(
        found.failures,
        failures(&[(("a", "drc"), "the analysis of its target failed: ")])
    );
}

#[test]
fn canonical_labels() {
    assert_eq!(canonical("@@//p:s"), "//p:s");
    assert_eq!(canonical("@@other+//p:s"), "@@other+//p:s");
}

/// A report whose name holds a `;`, which Bazel writes in its URI as it is
/// and Python's `urlparse` keeps in a `file` URI's path, and one whose
/// name's space the URI escapes, which `unquote` decodes.
#[test]
fn a_reports_name_as_its_uri_writes_it() {
    let directory = Directory::new();
    let drc = directory.write("report;variant.binpb", b"");
    let lvs = directory.write("s_a lvs.binpb", b"");
    let (digest, length) = recorded(&drc).unwrap();
    let files = json!({
        "id": {"namedSet": {"id": "0"}},
        "namedSetOfFiles": {"files": [
            {"name": "report;variant.binpb", "uri": uri(&drc), "digest": digest, "length": length},
        ]},
    });
    let escaped = json!({
        "id": {"namedSet": {"id": "1"}},
        "namedSetOfFiles": {"files": [{
            "name": "s_a lvs.binpb",
            "uri": format!("file://{}/s_a%20lvs.binpb", directory.path().display()),
            "digest": digest,
            "length": length,
        }]},
    });
    let found = reading(
        &directory,
        &[
            files,
            built("//p:s_a_drc_entry", "0"),
            escaped,
            built("//p:s_a_lvs_entry", "1"),
        ],
    );
    assert_eq!(found.failures, BTreeMap::new());
    assert_eq!(
        paths(&found.reports),
        vec![report("a", "drc", &drc), report("a", "lvs", &lvs)]
    );
}
