// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Parity tests comparing `signoff_judge` directly against today's
//! `answers_program` (`answers_tests`) and `reading_program` (`reading_tests`)
//! on recorded conformance/pool golden reports across all check families and
//! real PDK catalogues.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::Message;
use drc_report_rust_proto::ledare::{DrcDeck, DrcReport, DrcRule};
use exceptions_rust_proto::ledare::{CheckExceptions, ExtractedItem};
use list_rust_proto::ledare::{
    CheckBasis, CheckEntry, CheckTool, CheckToolShape, PdkList, UnimplementedCheck,
    check_entry::Kind as CheckKind,
};
use manifest_rust_proto::ledare::{PdkManifest, pdk_manifest::PathKind};
use report_golden_rust_proto::ledare::ReportGoldens;
use runfiles::{Runfiles, rlocation};

fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(format!("recorded_parity_{name}"));
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

fn load_runfile_path(env_var: &str) -> PathBuf {
    let rloc = std::env::var(env_var).unwrap_or_else(|e| panic!("missing {env_var}: {e}"));
    let rf = Runfiles::create().expect("create runfiles");
    rlocation!(rf, &rloc).expect("resolve runfile")
}

fn load_goldens(env_var: &str) -> ReportGoldens {
    let path = load_runfile_path(env_var);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    ReportGoldens::decode_from_slice(&bytes).expect("decode ReportGoldens")
}

fn with_env<T>(vars: &[(&str, Option<&str>)], f: impl FnOnce() -> T) -> T {
    let saved: Vec<(&str, Option<OsString>)> = vars
        .iter()
        .map(|(k, _)| (*k, std::env::var_os(k)))
        .collect();
    // SAFETY: rust_test runs with `--test-threads=1`.
    unsafe {
        for (k, v) in vars {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
    }
    let result = f();
    // SAFETY: as above.
    unsafe {
        for (k, v) in saved {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
    }
    result
}

/// Builds a runfiles manifest mapping real compiled PDK descriptors/signoff
/// files and any extra files in `extra`.
fn write_manifest(dir: &Path, extra: &[(&str, PathBuf)]) -> (PathBuf, String, String) {
    let gf_desc = load_runfile_path("GF180_DESCRIPTOR");
    let gf_signoff = load_runfile_path("GF180_SIGNOFF");
    let sky_desc = load_runfile_path("SKY130_DESCRIPTOR");
    let sky_signoff = load_runfile_path("SKY130_SIGNOFF");

    let gf_manifest_path = dir.join("gf180mcuD_manifest.binpb");
    std::fs::write(
        &gf_manifest_path,
        PdkManifest {
            name: "gf180mcuD".into(),
            path_kind: PathKind::RLOCATION_PATH.into(),
            descriptor: "_main/pdks/gf180mcuD/gf180mcuD.binpb".into(),
            signoff: "_main/pdks/gf180mcuD/gf180mcuD_signoff.binpb".into(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();

    let sky_manifest_path = dir.join("sky130A_manifest.binpb");
    std::fs::write(
        &sky_manifest_path,
        PdkManifest {
            name: "sky130A".into(),
            path_kind: PathKind::RLOCATION_PATH.into(),
            descriptor: "_main/pdks/sky130A/sky130A.binpb".into(),
            signoff: "_main/pdks/sky130A/sky130A_signoff.binpb".into(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();

    let mut lines = vec![
        format!(
            "_main/pdks/gf180mcuD/gf180mcuD_manifest.binpb {}",
            gf_manifest_path.display()
        ),
        format!("_main/pdks/gf180mcuD/gf180mcuD.binpb {}", gf_desc.display()),
        format!(
            "_main/pdks/gf180mcuD/gf180mcuD_signoff.binpb {}",
            gf_signoff.display()
        ),
        format!(
            "_main/pdks/sky130A/sky130A_manifest.binpb {}",
            sky_manifest_path.display()
        ),
        format!("_main/pdks/sky130A/sky130A.binpb {}", sky_desc.display()),
        format!(
            "_main/pdks/sky130A/sky130A_signoff.binpb {}",
            sky_signoff.display()
        ),
    ];
    for (rloc, path) in extra {
        lines.push(format!("{rloc} {}", path.display()));
    }
    let manifest_path = dir.join("MANIFEST");
    std::fs::write(&manifest_path, lines.join("\n") + "\n").unwrap();
    (
        manifest_path,
        "_main/pdks/gf180mcuD/gf180mcuD_manifest.binpb".into(),
        "_main/pdks/sky130A/sky130A_manifest.binpb".into(),
    )
}

fn tool_entry(key: &str, shape: CheckToolShape) -> CheckEntry {
    CheckEntry {
        key: key.into(),
        title: key.into(),
        reads_layout: true,
        basis: CheckBasis::CHECK_BASIS_RULE.into(),
        kind: Some(CheckKind::Tool(Box::new(CheckTool {
            label: format!("//test:{key}_tool"),
            shape: shape.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn unimpl_entry(key: &str, reason: &str) -> CheckEntry {
    CheckEntry {
        key: key.into(),
        title: key.into(),
        basis: CheckBasis::CHECK_BASIS_RULE.into(),
        kind: Some(CheckKind::Unimplemented(Box::new(UnimplementedCheck {
            reason: reason.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn os_args(args: &[String]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

/// Every recorded `SignoffReport` in `conformance_reports_golden.txtpb` reaches
/// the exact same pass/fail verdict in `signoff_judge` as in `answers_program`.
#[test]
fn recorded_signoff_reports_match_answers_program() {
    let goldens = load_goldens("CONFORMANCE_REPORTS");
    assert!(
        goldens.reports.len() >= 20,
        "expected recorded conformance signoff reports, got {}",
        goldens.reports.len()
    );
    let dir = directory("signoff_conformance");
    let mut compared = 0usize;

    for (idx, golden) in goldens.reports.iter().enumerate() {
        let Some(report) = golden.report.as_option() else {
            continue;
        };
        let case_dir = dir.join(format!("case_{idx}"));
        std::fs::create_dir_all(&case_dir).unwrap();
        let report_path = case_dir.join("report.binpb");
        std::fs::write(&report_path, report.encode_to_vec()).unwrap();

        // Build PdkList matching the hazards that ran/errored and those marked
        // unchecked in this recorded report.
        let mut checks: Vec<CheckEntry> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for h in &report.checked {
            if seen.insert(h.clone()) {
                checks.push(tool_entry(h, CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF));
            }
        }
        for e in &report.errors {
            if seen.insert(e.hazard.clone()) {
                checks.push(tool_entry(
                    &e.hazard,
                    CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF,
                ));
            }
        }
        let unchecked_count = report.unchecked.len();
        for u in &report.unchecked {
            if seen.insert(u.hazard.clone()) {
                checks.push(unimpl_entry(&u.hazard, &u.reason));
            }
        }

        let list_path = case_dir.join("list.binpb");
        std::fs::write(
            &list_path,
            PdkList {
                name: report.pdk.clone(),
                checks: checks.clone(),
                ..Default::default()
            }
            .encode_to_vec(),
        )
        .unwrap();

        let (manifest_path, gf_manifest, sky_manifest) = write_manifest(
            &case_dir,
            &[
                ("_main/report.binpb", report_path),
                ("_main/list.binpb", list_path),
            ],
        );
        let pdk_manifest = if report.pdk == "gf180mcuD" {
            gf_manifest
        } else {
            sky_manifest
        };
        let manifest_s = manifest_path.display().to_string();

        // 1. Today's answers_program::signoff.
        let out_old = case_dir.join("out_old");
        std::fs::create_dir_all(&out_old).unwrap();
        let out_old_s = out_old.display().to_string();
        let old_argv = os_args(&[
            "signoff".into(),
            "--report=_main/report.binpb".into(),
            format!("--pdk-manifest={pdk_manifest}"),
        ]);
        let old = with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                ("RUNFILES_DIR", None),
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out_old_s)),
            ],
            || answers_program::run(&old_argv),
        );

        // 2. New signoff_judge.
        let out_new = case_dir.join("out_new");
        std::fs::create_dir_all(&out_new).unwrap();
        let out_new_s = out_new.display().to_string();
        let xml_path = case_dir.join("test.xml");
        let xml_s = xml_path.display().to_string();
        let mut new_argv: Vec<String> = vec![
            "--pdk-list=_main/list.binpb".into(),
            "--block=//test:block".into(),
            format!("--pdk-manifest={pdk_manifest}"),
        ];
        for c in &checks {
            if matches!(c.kind, Some(CheckKind::Tool(_))) {
                new_argv.push(format!("--entry={}", c.key));
                new_argv.push("--report=_main/report.binpb".into());
            }
        }
        let new_os = os_args(&new_argv);
        let new = with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                ("RUNFILES_DIR", None),
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out_new_s)),
                ("TESTBRIDGE_TEST_ONLY", None),
                ("XML_OUTPUT_FILE", Some(&xml_s)),
            ],
            || signoff_judge::run(&new_os),
        );

        assert_eq!(
            new.status,
            old.status,
            "mismatch on recorded signoff report {}:\nold stdout:\n{}\nold stderr:\n{}\nnew stdout:\n{}\nnew stderr:\n{}",
            golden.name,
            String::from_utf8_lossy(&old.stdout),
            String::from_utf8_lossy(&old.stderr),
            String::from_utf8_lossy(&new.stdout),
            String::from_utf8_lossy(&new.stderr),
        );

        let xml = std::fs::read_to_string(&xml_path).expect("test.xml written");
        let doc = roxmltree::Document::parse(&xml).expect("valid JUnit XML");
        assert_eq!(
            doc.root_element().attribute("tests"),
            Some(checks.len().to_string().as_str())
        );
        assert_eq!(
            doc.root_element().attribute("skipped"),
            Some(unchecked_count.to_string().as_str())
        );
        compared += 1;
    }

    assert!(
        compared >= 20,
        "compared too few signoff reports: {compared}"
    );
}

/// Every recorded pool report across all 9 pool check families reaches the
/// exact same pass/fail verdict in `signoff_judge` as in `reading_program`.
#[test]
fn recorded_pool_reports_match_reading_program() {
    let env_vars = [
        "CONFORMANCE_POOL_REPORTS",
        "ELECTROMIGRATION_POOL_REPORTS",
        "HOT_CARRIERS_POOL_REPORTS",
        "DIODE_BIAS_POOL_REPORTS",
    ];
    let dir = directory("pool_parity");
    let mut compared_checks = std::collections::BTreeSet::new();
    let mut total_compared = 0usize;

    for env_var in env_vars {
        let goldens = load_goldens(env_var);
        for (idx, golden) in goldens.reports.iter().enumerate() {
            // Fixture name ends with `:<check>` (or uses the populated oneof field).
            let check = golden
                .name
                .rsplit_once(':')
                .map(|(_, c)| c)
                .unwrap_or_else(|| {
                    if golden.electromigration.is_set() {
                        "electromigration"
                    } else if golden.voltages.is_set() {
                        "voltages"
                    } else if golden.resistor_currents.is_set() {
                        "resistor_currents"
                    } else if golden.high_voltage_wells.is_set() {
                        "high_voltage_wells"
                    } else if golden.poly_currents.is_set() {
                        "poly_currents"
                    } else if golden.hot_carriers.is_set() {
                        "hot_carriers"
                    } else if golden.diode_bias.is_set() {
                        "diode_bias"
                    } else {
                        panic!("no pool report field set in {}", golden.name);
                    }
                });

            let (pdk, bytes, unanswered, unchecked) =
                if let Some(r) = golden.electromigration.as_option() {
                    (r.pdk.clone(), r.encode_to_vec(), false, r.unchecked.clone())
                } else if let Some(r) = golden.voltages.as_option() {
                    (
                        r.pdk.clone(),
                        r.encode_to_vec(),
                        r.unanswered,
                        r.unchecked.clone(),
                    )
                } else if let Some(r) = golden.resistor_currents.as_option() {
                    (
                        r.pdk.clone(),
                        r.encode_to_vec(),
                        r.unanswered,
                        r.unchecked.clone(),
                    )
                } else if let Some(r) = golden.high_voltage_wells.as_option() {
                    (
                        r.pdk.clone(),
                        r.encode_to_vec(),
                        r.unanswered,
                        r.unchecked.clone(),
                    )
                } else if let Some(r) = golden.poly_currents.as_option() {
                    (
                        r.pdk.clone(),
                        r.encode_to_vec(),
                        r.unanswered,
                        r.unchecked.clone(),
                    )
                } else if let Some(r) = golden.hot_carriers.as_option() {
                    (
                        r.pdk.clone(),
                        r.encode_to_vec(),
                        r.unanswered,
                        r.unchecked.clone(),
                    )
                } else if let Some(r) = golden.diode_bias.as_option() {
                    (
                        r.pdk.clone(),
                        r.encode_to_vec(),
                        r.unanswered,
                        r.unchecked.clone(),
                    )
                } else {
                    continue;
                };

            let case_dir = dir.join(format!("{env_var}_{idx}"));
            std::fs::create_dir_all(&case_dir).unwrap();
            let report_path = case_dir.join("report.binpb");
            std::fs::write(&report_path, &bytes).unwrap();

            // When the recorded report has `unanswered: true`, verify both:
            // (a) listed as Unimplemented -> skipped & passes;
            // (b) listed as Tool -> fails as unreported.
            if unanswered {
                let list_unimpl = case_dir.join("list_unimpl.binpb");
                std::fs::write(
                    &list_unimpl,
                    PdkList {
                        name: pdk.clone(),
                        checks: vec![unimpl_entry(check, &unchecked)],
                        ..Default::default()
                    }
                    .encode_to_vec(),
                )
                .unwrap();
                let list_tool = case_dir.join("list_tool.binpb");
                std::fs::write(
                    &list_tool,
                    PdkList {
                        name: pdk.clone(),
                        checks: vec![tool_entry(
                            check,
                            CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
                        )],
                        ..Default::default()
                    }
                    .encode_to_vec(),
                )
                .unwrap();
                let (manifest_path, _, _) = write_manifest(
                    &case_dir,
                    &[
                        ("_main/report.binpb", report_path),
                        ("_main/list_unimpl.binpb", list_unimpl),
                        ("_main/list_tool.binpb", list_tool),
                    ],
                );
                let manifest_s = manifest_path.display().to_string();
                let out_u = case_dir.join("out_u");
                std::fs::create_dir_all(&out_u).unwrap();
                let out_u_s = out_u.display().to_string();

                let skipped = with_env(
                    &[
                        ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                        ("RUNFILES_DIR", None),
                        ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out_u_s)),
                        ("TESTBRIDGE_TEST_ONLY", None),
                        ("XML_OUTPUT_FILE", None),
                    ],
                    || {
                        signoff_judge::run(&os_args(&[
                            "--pdk-list=_main/list_unimpl.binpb".into(),
                            "--block=//test:block".into(),
                        ]))
                    },
                );
                assert_eq!(skipped.status, 0);

                let failed = with_env(
                    &[
                        ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                        ("RUNFILES_DIR", None),
                        ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out_u_s)),
                        ("TESTBRIDGE_TEST_ONLY", None),
                        ("XML_OUTPUT_FILE", None),
                    ],
                    || {
                        signoff_judge::run(&os_args(&[
                            "--pdk-list=_main/list_tool.binpb".into(),
                            "--block=//test:block".into(),
                            format!("--entry={check}"),
                            "--report=_main/report.binpb".into(),
                        ]))
                    },
                );
                assert_eq!(
                    failed.status, 1,
                    "unanswered tool entry should fail for {}",
                    golden.name
                );
                compared_checks.insert(check.to_owned());
                total_compared += 1;
                continue;
            }

            let list_path = case_dir.join("list.binpb");
            std::fs::write(
                &list_path,
                PdkList {
                    name: pdk.clone(),
                    checks: vec![tool_entry(
                        check,
                        CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
                    )],
                    ..Default::default()
                }
                .encode_to_vec(),
            )
            .unwrap();
            let (manifest_path, _, _) = write_manifest(
                &case_dir,
                &[
                    ("_main/report.binpb", report_path),
                    ("_main/list.binpb", list_path),
                ],
            );
            let manifest_s = manifest_path.display().to_string();

            // 1. Today's reading_program.
            let out_old = case_dir.join("out_old");
            std::fs::create_dir_all(&out_old).unwrap();
            let out_old_s = out_old.display().to_string();
            let old = with_env(
                &[
                    ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                    ("RUNFILES_DIR", None),
                    ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out_old_s)),
                ],
                || {
                    reading_program::run(&os_args(&[
                        check.into(),
                        "--report=_main/report.binpb".into(),
                        "--block=//test:block".into(),
                    ]))
                },
            );

            // 2. New signoff_judge.
            let out_new = case_dir.join("out_new");
            std::fs::create_dir_all(&out_new).unwrap();
            let out_new_s = out_new.display().to_string();
            let new = with_env(
                &[
                    ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                    ("RUNFILES_DIR", None),
                    ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out_new_s)),
                    ("TESTBRIDGE_TEST_ONLY", None),
                    ("XML_OUTPUT_FILE", None),
                ],
                || {
                    signoff_judge::run(&os_args(&[
                        "--pdk-list=_main/list.binpb".into(),
                        "--block=//test:block".into(),
                        format!("--entry={check}"),
                        "--report=_main/report.binpb".into(),
                    ]))
                },
            );

            assert_eq!(
                new.status,
                old.status,
                "mismatch on recorded pool report {} ({check}):\nold stdout:\n{}\nold stderr:\n{}\nnew stdout:\n{}\nnew stderr:\n{}",
                golden.name,
                String::from_utf8_lossy(&old.stdout),
                String::from_utf8_lossy(&old.stderr),
                String::from_utf8_lossy(&new.stdout),
                String::from_utf8_lossy(&new.stderr),
            );
            compared_checks.insert(check.to_owned());
            total_compared += 1;
        }
    }

    // Confirm all 9 pool check families were exercised on recorded golden reports.
    let expected: std::collections::BTreeSet<String> = [
        "diode_bias",
        "electromigration",
        "high_voltage_wells",
        "hot_carriers",
        "narrow_poly",
        "poly_currents",
        "preferred_resistor_currents",
        "resistor_currents",
        "voltages",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(compared_checks, expected);
    assert!(
        total_compared >= 20,
        "compared {total_compared} pool reports"
    );
}

/// DRC parity on real `gf180mcuD` catalogue: compares `signoff_judge` against
/// `answers_program::drc` on clean, DRC-failing, antenna-failing, and known-
/// violation `DrcReport`s.
#[test]
fn drc_verdicts_match_answers_program_on_real_pdk_catalogue() {
    let dir = directory("drc_parity");
    let list_path = dir.join("list.binpb");
    std::fs::write(
        &list_path,
        PdkList {
            name: "gf180mcuD".into(),
            checks: vec![
                tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC),
                tool_entry("antenna", CheckToolShape::CHECK_TOOL_SHAPE_DRC),
            ],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();

    let files_dir = dir.join("drc_files");
    std::fs::create_dir_all(&files_dir).unwrap();
    std::fs::write(
        files_dir.join("drc.lyrdb"),
        "<report-database><categories>\
         <category><name>M1.1</name></category>\
         <category><name>ANT.1</name></category>\
         </categories></report-database>",
    )
    .unwrap();

    let make_report = |rules: Vec<DrcRule>| {
        let total: i64 = rules.iter().map(|r| r.violations).sum();
        DrcReport {
            cell: "inv".into(),
            pdk: "gf180mcuD".into(),
            violations: total,
            decks: vec![DrcDeck {
                kind: catalogue::KLAYOUT_DRC.into(),
                deck: "gf180mcu.drc".into(),
                violations: total,
                rules,
                ..Default::default()
            }],
            ..Default::default()
        }
    };

    struct DrcScenario {
        label: &'static str,
        report: DrcReport,
        listed: Vec<(&'static str, &'static str)>,
        expected_status: i32,
    }
    let scenarios = vec![
        DrcScenario {
            label: "clean",
            report: make_report(vec![]),
            listed: vec![],
            expected_status: 0,
        },
        DrcScenario {
            label: "drc_fail",
            report: make_report(vec![DrcRule {
                name: "M1.1".into(),
                description: "metal1 width".into(),
                violations: 1,
                ..Default::default()
            }]),
            listed: vec![],
            expected_status: 1,
        },
        DrcScenario {
            label: "antenna_fail",
            report: make_report(vec![DrcRule {
                name: "ANT.1".into(),
                description: "antenna ratio".into(),
                violations: 1,
                ..Default::default()
            }]),
            listed: vec![],
            expected_status: 1,
        },
        DrcScenario {
            label: "antenna_known",
            report: make_report(vec![DrcRule {
                name: "ANT.1".into(),
                description: "antenna ratio".into(),
                violations: 1,
                ..Default::default()
            }]),
            listed: vec![("antenna", "ANT.1")],
            expected_status: 0,
        },
        DrcScenario {
            label: "stale_known",
            report: make_report(vec![]),
            listed: vec![("drc", "M1.1")],
            expected_status: 1,
        },
    ];

    for DrcScenario {
        label,
        report,
        listed,
        expected_status,
    } in scenarios
    {
        let case_dir = dir.join(label);
        std::fs::create_dir_all(&case_dir).unwrap();
        let report_path = case_dir.join("drc.binpb");
        std::fs::write(&report_path, report.encode_to_vec()).unwrap();

        let mut extra = vec![
            ("_main/list.binpb", list_path.clone()),
            ("_main/drc.binpb", report_path),
            ("_main/drc_files", files_dir.clone()),
        ];
        let mut old_listed_args = Vec::new();
        let mut drc_listed_args = Vec::new();
        let mut ant_listed_args = Vec::new();
        for (k, item) in listed {
            let p = case_dir.join(format!("listed_{k}.binpb"));
            std::fs::write(
                &p,
                CheckExceptions {
                    check: k.into(),
                    items: vec![ExtractedItem {
                        name: item.into(),
                        why: "waived".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }
                .encode_to_vec(),
            )
            .unwrap();
            let rloc = format!("_main/listed_{k}.binpb");
            let flag = format!("--listed={k}|{rloc}");
            old_listed_args.push(flag.clone());
            if k == "drc" {
                drc_listed_args.push(flag);
            } else {
                ant_listed_args.push(flag);
            }
            extra.push((Box::leak(rloc.into_boxed_str()), p));
        }

        let (manifest_path, gf_manifest, _) = write_manifest(&case_dir, &extra);
        let manifest_s = manifest_path.display().to_string();

        // 1. Today's answers_program::drc.
        let out_old = case_dir.join("out_old");
        std::fs::create_dir_all(&out_old).unwrap();
        let out_old_s = out_old.display().to_string();
        let mut old_argv = vec![
            "drc".into(),
            "--report=_main/drc.binpb".into(),
            format!("--pdk-manifest={gf_manifest}"),
            "--files=_main/drc_files".into(),
        ];
        old_argv.extend(old_listed_args);
        let old = with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                ("RUNFILES_DIR", None),
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out_old_s)),
            ],
            || answers_program::run(&os_args(&old_argv)),
        );

        // 2. New signoff_judge.
        let out_new = case_dir.join("out_new");
        std::fs::create_dir_all(&out_new).unwrap();
        let out_new_s = out_new.display().to_string();
        let mut new_argv = vec![
            "--pdk-list=_main/list.binpb".into(),
            "--block=//test:block".into(),
            format!("--pdk-manifest={gf_manifest}"),
            "--entry=drc".into(),
            "--report=_main/drc.binpb".into(),
            "--files=_main/drc_files".into(),
        ];
        new_argv.extend(drc_listed_args);
        new_argv.extend([
            "--entry=antenna".into(),
            "--report=_main/drc.binpb".into(),
            "--files=_main/drc_files".into(),
        ]);
        new_argv.extend(ant_listed_args);
        let new = with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                ("RUNFILES_DIR", None),
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out_new_s)),
                ("TESTBRIDGE_TEST_ONLY", None),
                ("XML_OUTPUT_FILE", None),
            ],
            || signoff_judge::run(&os_args(&new_argv)),
        );

        assert_eq!(old.status, expected_status, "old DRC scenario {label}");
        assert_eq!(
            new.status,
            old.status,
            "DRC parity mismatch on {label}:\nold:\n{}\nnew:\n{}",
            String::from_utf8_lossy(&old.stdout),
            String::from_utf8_lossy(&new.stdout),
        );
    }
}
