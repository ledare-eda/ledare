// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for the sign-off judge: filter semantics, argument parsing,
//! JUnit XML schema validation (via `roxmltree`), every entry kind
//! (`Tool` across DRC/signoff/pool shapes, `Unimplemented`, `SpecHeld`),
//! circuit-only mode, opt-outs, missing/unreported checks, estimates, and
//! decision 22 (unlisted filter key).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use buffa::{Message, MessageField};
use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
use drc_proto::drc::{Rule, Violation};
use drc_report_rust_proto::ledare::{DrcDeck, DrcReport, DrcRule, GuidelineOrigin};
use electromigration_report_rust_proto::ledare::{
    ElectromigrationReport, LayerCurrent, NetCurrent, WireCurrent,
};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use exceptions_rust_proto::ledare::{
    CheckExceptions, EstimateReasons, ExtractedEstimateDecline, ExtractedEstimateFigure,
    ExtractedEstimateOverride, ExtractedGuideline, ExtractedItem, ExtractedTransientFigure,
    GuidelineDeclines, GuidelineOutput, TransientFigures,
};
use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
use high_voltage_wells_report_rust_proto::ledare::{HighVoltageWellsReport, WellFinding};
use holds_rust_proto::ledare::Holds;
use hot_carriers_report_rust_proto::ledare::{
    HotCarrierDevice, HotCarrierFinding, HotCarrierPoint, HotCarriersReport,
};
use list_rust_proto::ledare::{
    CheckBasis, CheckEntry, CheckTool, CheckToolShape, PdkList, SpecHeldCheck, UnimplementedCheck,
    check_entry::Kind as CheckKind,
};
use manifest_rust_proto::ledare::{PdkManifest, pdk_manifest::PathKind};
use pdk_rust_proto::ledare::{DeckRules, Pdk};
use poly_currents_report_rust_proto::ledare::{PolyCurrentsReport, PolyNet, PolyRun};
use quantity_rust_proto::ledare::Quantity;
use report_rust_proto::ledare::{
    SignoffError, SignoffFinding, SignoffReport, StatedMatchedCuts, StatedSingleCuts,
    UncheckedHazard,
};
use resistor_currents_report_rust_proto::ledare::{ResistorCurrentFinding, ResistorCurrentsReport};
use signoff_rust_proto::ledare::{
    Hazard, PackageGuidelines, Signoff, hazard::Answer as HazardAnswer,
};
use voltages_report_rust_proto::ledare::{TimePast, VoltageFinding, VoltagesReport};

use super::*;
use crate::arguments::{ParseFailure, parse_slice};
use crate::filter::Filter;
use crate::junit::{Case, CaseOutcome, Suite};

/// Creates a clean per-test directory under `TEST_TMPDIR`.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(format!("signoff_judge_{name}"));
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// Runs `f` with controlled environment variables, restoring them afterward.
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

/// Helper building a runfiles workspace with a manifest mapping rlocations to
/// files written inside `dir`.
struct Workspace {
    dir: PathBuf,
    entries: Vec<(String, PathBuf)>,
}

impl Workspace {
    fn new(name: &str) -> Self {
        Self {
            dir: directory(name),
            entries: Vec::new(),
        }
    }

    fn write_bytes(&mut self, rlocation: &str, bytes: &[u8]) -> String {
        let local_name = rlocation.replace('/', "_");
        let path = self.dir.join(local_name);
        std::fs::write(&path, bytes).unwrap();
        self.entries.push((rlocation.to_owned(), path));
        rlocation.to_owned()
    }

    fn write_proto<M: Message>(&mut self, rlocation: &str, msg: &M) -> String {
        self.write_bytes(rlocation, &msg.encode_to_vec())
    }

    fn write_dir_file(&mut self, dir_rlocation: &str, rel_file: &str, content: &str) -> String {
        let local_dir = self.dir.join(dir_rlocation.replace('/', "_"));
        std::fs::create_dir_all(&local_dir).unwrap();
        std::fs::write(local_dir.join(rel_file), content).unwrap();
        if !self.entries.iter().any(|(r, _)| r == dir_rlocation) {
            self.entries.push((dir_rlocation.to_owned(), local_dir));
        }
        dir_rlocation.to_owned()
    }

    fn write_manifest(&self) -> PathBuf {
        let manifest = self.dir.join("MANIFEST");
        let mut text = String::new();
        for (rloc, path) in &self.entries {
            text.push_str(&format!("{rloc} {}\n", path.display()));
        }
        std::fs::write(&manifest, text).unwrap();
        manifest
    }

    fn write_toy_pdk(
        &mut self,
        antenna_rules: &[&str],
        package_guidelines: PackageGuidelines,
    ) -> String {
        let desc = Pdk {
            name: "toy".into(),
            ..Default::default()
        };
        let mut signoff = Signoff::default();
        if !antenna_rules.is_empty() {
            *signoff.antenna.get_or_insert_default() = Hazard {
                answer: Some(HazardAnswer::Deck(Box::new(DeckRules {
                    deck: catalogue::KLAYOUT_DRC.into(),
                    rules: antenna_rules.iter().map(|s| (*s).to_owned()).collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            };
        }
        *signoff.package_guidelines.get_or_insert_default() = package_guidelines;
        let desc_rloc = self.write_proto("_main/pdks/toy/toy.binpb", &desc);
        let signoff_rloc = self.write_proto("_main/pdks/toy/toy_signoff.binpb", &signoff);
        self.write_proto(
            "_main/pdks/toy/toy_manifest.binpb",
            &PdkManifest {
                name: "toy".into(),
                path_kind: PathKind::RLOCATION_PATH.into(),
                descriptor: desc_rloc,
                signoff: signoff_rloc,
                ..Default::default()
            },
        )
    }

    fn run_judge(
        &self,
        argv: &[String],
        filter_env: Option<&str>,
        xml_path: Option<&Path>,
    ) -> (i32, String, String) {
        let manifest = self.write_manifest();
        let outputs = self.dir.join("outputs");
        let _ = std::fs::remove_dir_all(&outputs);
        std::fs::create_dir_all(&outputs).unwrap();
        let manifest_s = manifest.display().to_string();
        let outputs_s = outputs.display().to_string();
        let xml_s = xml_path.map(|p| p.display().to_string());
        let os_argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
        let ended = with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                ("RUNFILES_DIR", None),
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&outputs_s)),
                ("TESTBRIDGE_TEST_ONLY", filter_env),
                ("XML_OUTPUT_FILE", xml_s.as_deref()),
            ],
            || run(&os_argv),
        );
        (
            ended.status,
            String::from_utf8(ended.stdout).unwrap(),
            String::from_utf8(ended.stderr).unwrap(),
        )
    }
}

fn tool_entry(key: &str, shape: CheckToolShape) -> CheckEntry {
    CheckEntry {
        key: key.into(),
        title: key.into(),
        reads_layout: true,
        basis: CheckBasis::CHECK_BASIS_RULE.into(),
        kind: Some(CheckKind::Tool(Box::new(CheckTool {
            label: format!("//pdks/toy:{key}_tool"),
            shape: shape.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn unimplemented_entry(key: &str, reason: &str) -> CheckEntry {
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

fn spec_held_entry(key: &str, holds: Holds, source: &str) -> CheckEntry {
    CheckEntry {
        key: key.into(),
        title: key.into(),
        reads_spec: true,
        basis: CheckBasis::CHECK_BASIS_GUIDELINE.into(),
        source: source.into(),
        kind: Some(CheckKind::SpecHeld(Box::new(SpecHeldCheck {
            holds: holds.into(),
            source: source.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn check_exceptions(
    check: &str,
    items: &[(&str, &str, Option<f64>)],
    unchecked_why: Option<&str>,
) -> CheckExceptions {
    CheckExceptions {
        check: check.into(),
        items: items
            .iter()
            .map(|&(name, why, at_most)| ExtractedItem {
                name: name.into(),
                why: why.into(),
                at_most,
                ..Default::default()
            })
            .collect(),
        unchecked_why: unchecked_why.map(str::to_owned),
        ..Default::default()
    }
}

// =========================================================================
// 1. Filter tests
// =========================================================================

#[test]
fn filter_parsing_and_matching_forms() {
    let empty = Filter::parse("");
    assert!(!empty.is_active());
    assert!(empty.matches("drc"));
    assert!(empty.matches("anything"));

    let spaces = Filter::parse("   ");
    assert!(!spaces.is_active());

    // Positive keys.
    let positive = Filter::parse("drc, antenna");
    assert!(positive.is_active());
    assert!(positive.matches("drc"));
    assert!(positive.matches("antenna"));
    assert!(!positive.matches("voltages"));

    // Leading `+` prefix accepted.
    let plus = Filter::parse("+drc,+voltages");
    assert!(plus.matches("drc"));
    assert!(plus.matches("voltages"));
    assert!(!plus.matches("antenna"));

    // Exclusion-only filter matches everything except excluded keys.
    let excl = Filter::parse("-drc,-antenna");
    assert!(excl.is_active());
    assert!(!excl.matches("drc"));
    assert!(!excl.matches("antenna"));
    assert!(excl.matches("voltages"));
    assert!(excl.matches("electromigration"));

    // Mixed inclusion and exclusion: exclusion wins.
    let mixed = Filter::parse("drc,antenna,-antenna");
    assert!(mixed.matches("drc"));
    assert!(!mixed.matches("antenna"));
    assert!(!mixed.matches("voltages"));

    // Unlisted exclusion still allows all listed entries.
    let excl_unlisted = Filter::parse("-nonesuch");
    assert!(excl_unlisted.matches("drc"));

    // Degenerate punctuation filter selects nothing.
    let degenerate = Filter::parse(",-,");
    assert!(degenerate.is_active());
    assert!(!degenerate.matches("drc"));
}

#[test]
fn filter_none_judged_messages() {
    let listed = ["drc", "antenna", "voltages"];

    let unlisted = Filter::parse("nonesuch");
    assert_eq!(
        unlisted.none_judged_message(3, "toy", &listed),
        "judged none of the 3 entries of toy: the filter `nonesuch` names no entry that it lists"
    );

    let all_excluded = Filter::parse("-drc,-antenna,-voltages");
    assert_eq!(
        all_excluded.none_judged_message(3, "toy", &listed),
        "judged none of the 3 entries of toy: the filter `-drc,-antenna,-voltages` excludes every \
         entry that it lists"
    );

    let self_cancelled = Filter::parse("drc,-drc");
    assert_eq!(
        self_cancelled.none_judged_message(3, "toy", &listed),
        "judged none of the 3 entries of toy: the filter `drc,-drc` excludes every entry that it \
         lists"
    );
}

// =========================================================================
// 2. Arguments parser tests
// =========================================================================

#[test]
fn arguments_parse_and_refusals() {
    let args = parse_slice(&[
        "--pdk-list=_main/list.binpb".into(),
        "--block=//blocks/inv:inv".into(),
        "--pdk-manifest=_main/manifest.binpb".into(),
        "--circuit-only".into(),
        "--entry=drc".into(),
        "--report=_main/drc.binpb".into(),
        "--files=_main/drc_files".into(),
        "--listed=drc|_main/drc_listed.binpb".into(),
        "--listed-guidelines=_main/guides.binpb".into(),
        "--config=_main/cfg.binpb".into(),
        "--entry=voltages".into(),
        "--report=_main/voltages.binpb".into(),
        "--transient-figures=_main/trans.binpb".into(),
        "--estimates=toy|_main/est.binpb".into(),
        "--pool-check=voltages".into(),
    ])
    .expect("valid args");

    assert_eq!(args.global.pdk_list, "_main/list.binpb");
    assert_eq!(args.global.block, "//blocks/inv:inv");
    assert!(args.global.circuit_only);
    assert_eq!(args.entries.len(), 2);
    assert_eq!(args.entry("drc").unwrap().config, vec!["_main/cfg.binpb"]);
    assert_eq!(
        args.entry("voltages").unwrap().pool_check.as_deref(),
        Some("voltages")
    );

    // Missing required flags.
    assert!(
        parse_slice(&["--block=//b:b".into()])
            .unwrap_err()
            .contains("--pdk-list")
    );
    assert!(
        parse_slice(&["--pdk-list=x".into()])
            .unwrap_err()
            .contains("--block")
    );

    // Duplicate --entry.
    assert!(
        parse_slice(&[
            "--pdk-list=x".into(),
            "--block=//b:b".into(),
            "--entry=drc".into(),
            "--entry=drc".into(),
        ])
        .unwrap_err()
        .contains("twice")
    );

    // Entry flag before --entry.
    assert!(
        parse_slice(&[
            "--pdk-list=x".into(),
            "--block=//b:b".into(),
            "--report=r".into(),
        ])
        .unwrap_err()
        .contains("give --entry=<key> first")
    );

    // Global flag after --entry.
    assert!(
        parse_slice(&[
            "--pdk-list=x".into(),
            "--block=//b:b".into(),
            "--entry=drc".into(),
            "--circuit-only".into(),
        ])
        .unwrap_err()
        .contains("before any --entry")
    );

    // Help refused.
    assert!(parse_slice(&["--help".into()]).is_err());

    // Bare `@` refused.
    assert!(matches!(
        arguments::parse_os(&[OsString::from("@")]),
        Err(ParseFailure::Usage(_))
    ));
}

#[test]
fn arguments_file_expansion_works() {
    let mut ws = Workspace::new("argfile");
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![unimplemented_entry("aging", "no model")],
            ..Default::default()
        },
    );
    let argfile_rloc = ws.write_bytes(
        "_main/judge.args",
        format!("--pdk-list={list_rloc}\n--block=//blocks/inv:inv\n").as_bytes(),
    );
    let (status, stdout, stderr) = ws.run_judge(&[format!("@{argfile_rloc}")], None, None);
    assert_eq!(status, 0, "stderr: {stderr}\nstdout: {stdout}");
    assert!(stdout.contains("aging: skipped (unimplemented: no model)"));
}

// =========================================================================
// 3. JUnit XML schema validation with roxmltree
// =========================================================================

#[test]
fn junit_xml_schema_and_escaping() {
    let suite = Suite {
        name: "//blocks/inv:inv (toy)".into(),
        cases: vec![
            Case {
                name: "drc".into(),
                duration: Duration::from_millis(12),
                outcome: CaseOutcome::Passed,
            },
            Case {
                name: "voltages".into(),
                duration: Duration::from_millis(25),
                outcome: CaseOutcome::Failed {
                    message: "M1: |V_GS| > 1.8 V & \"hot\" <tag> 'x' ]]>".into(),
                    details: "line 1 <tag> & ]]> \x01 ctrl\nline 2".into(),
                },
            },
            Case {
                name: "hot_carriers".into(),
                duration: Duration::from_millis(3),
                outcome: CaseOutcome::Errored {
                    class: "ValueError".into(),
                    message: "corrupt report".into(),
                    details: "ValueError: corrupt report".into(),
                },
            },
            Case {
                name: "aging".into(),
                duration: Duration::ZERO,
                outcome: CaseOutcome::Skipped {
                    reason: "unimplemented: not published\nmultiline".into(),
                },
            },
        ],
    };

    let xml = suite.render_xml();
    let doc = roxmltree::Document::parse(&xml).expect("valid XML 1.0");
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "testsuites");
    assert_eq!(root.attribute("tests"), Some("4"));
    assert_eq!(root.attribute("failures"), Some("1"));
    assert_eq!(root.attribute("errors"), Some("1"));
    assert_eq!(root.attribute("skipped"), Some("1"));
    assert_eq!(root.attribute("disabled"), Some("0"));
    assert_eq!(root.attribute("time"), Some("0.040"));

    let suites: Vec<_> = root
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "testsuite")
        .collect();
    assert_eq!(suites.len(), 1);
    let ts = suites[0];
    assert_eq!(ts.attribute("name"), Some("//blocks/inv:inv (toy)"));
    assert_eq!(ts.attribute("tests"), Some("4"));
    assert_eq!(ts.attribute("failures"), Some("1"));
    assert_eq!(ts.attribute("errors"), Some("1"));
    assert_eq!(ts.attribute("skipped"), Some("1"));

    let cases: Vec<_> = ts
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "testcase")
        .collect();
    assert_eq!(cases.len(), 4);

    // 0: Passed
    assert_eq!(cases[0].attribute("name"), Some("drc"));
    assert_eq!(cases[0].attribute("status"), Some("run"));
    assert_eq!(cases[0].attribute("result"), Some("completed"));
    assert_eq!(cases[0].attribute("time"), Some("0.012"));
    assert_eq!(cases[0].children().filter(|n| n.is_element()).count(), 0);

    // 1: Failed with special characters round-tripped cleanly
    assert_eq!(cases[1].attribute("name"), Some("voltages"));
    let failure = cases[1]
        .children()
        .find(|n| n.has_tag_name("failure"))
        .expect("failure element");
    assert_eq!(
        failure.attribute("message"),
        Some("M1: |V_GS| > 1.8 V & \"hot\" <tag> 'x' ]]>")
    );
    assert_eq!(failure.attribute("type"), Some("CheckFailure"));
    assert_eq!(
        failure.text(),
        Some("line 1 <tag> & ]]> \u{FFFD} ctrl\nline 2")
    );

    // 2: Errored
    assert_eq!(cases[2].attribute("name"), Some("hot_carriers"));
    let err = cases[2]
        .children()
        .find(|n| n.has_tag_name("error"))
        .expect("error element");
    assert_eq!(err.attribute("type"), Some("ValueError"));
    assert_eq!(err.attribute("message"), Some("corrupt report"));

    // 3: Skipped
    assert_eq!(cases[3].attribute("name"), Some("aging"));
    assert_eq!(cases[3].attribute("status"), Some("notrun"));
    assert_eq!(cases[3].attribute("result"), Some("skipped"));
    let skipped = cases[3]
        .children()
        .find(|n| n.has_tag_name("skipped"))
        .expect("skipped element");
    assert_eq!(
        skipped.attribute("message"),
        Some("unimplemented: not published\nmultiline")
    );
}

// =========================================================================
// 4. Entry kinds: unimplemented, spec_held, decision 22 (unlisted filter key)
// =========================================================================

#[test]
fn unimplemented_spec_held_and_unlisted_filter_key() {
    let mut ws = Workspace::new("kinds_and_filter");
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                unimplemented_entry("aging", "foundry publishes no aging model"),
                spec_held_entry(
                    "resistor_size_for_accuracy",
                    Holds::RESISTOR_SIZE,
                    "Toy manual 5.1",
                ),
                spec_held_entry("top_metal_supply", Holds::SUPPLY_WIRING, "Toy manual 5.2"),
            ],
            ..Default::default()
        },
    );

    // Unfiltered: all 3 skipped with their respective reasons, exits 0.
    let xml_all = ws.dir.join("all.xml");
    let argv = vec![
        format!("--pdk-list={list_rloc}"),
        "--block=//blocks/inv:inv".into(),
    ];
    let (status, stdout, stderr) = ws.run_judge(&argv, None, Some(&xml_all));
    assert_eq!(status, 0, "stderr: {stderr}");
    assert!(stdout.contains("aging: skipped (unimplemented: foundry publishes no aging model)"));
    assert!(stdout.contains(
        "resistor_size_for_accuracy: skipped (held by the block's spec (RESISTOR_SIZE; Toy manual 5.1))"
    ));
    assert!(stdout.contains(
        "top_metal_supply: skipped (held by the block's spec (SUPPLY_WIRING; Toy manual 5.2))"
    ));
    let xml_all_text = std::fs::read_to_string(&xml_all).unwrap();
    let doc = roxmltree::Document::parse(&xml_all_text).unwrap();
    assert_eq!(doc.root_element().attribute("tests"), Some("3"));
    assert_eq!(doc.root_element().attribute("skipped"), Some("3"));
    assert_eq!(doc.root_element().attribute("failures"), Some("0"));

    // Decision 22: filter naming a key not listed on this PDK judges nothing,
    // prints the exact last log line, marks all cases skipped in test.xml, and
    // exits 0.
    let xml_unlisted = ws.dir.join("unlisted.xml");
    let (status, stdout, stderr) = ws.run_judge(&argv, Some("drc"), Some(&xml_unlisted));
    assert_eq!(status, 0, "stderr: {stderr}");
    assert_eq!(
        stdout.lines().last(),
        Some("judged none of the 3 entries of toy: the filter `drc` names no entry that it lists")
    );
    let xml_unlisted_text = std::fs::read_to_string(&xml_unlisted).unwrap();
    let doc = roxmltree::Document::parse(&xml_unlisted_text).unwrap();
    assert_eq!(doc.root_element().attribute("tests"), Some("3"));
    assert_eq!(doc.root_element().attribute("skipped"), Some("3"));
    assert_eq!(doc.root_element().attribute("failures"), Some("0"));
    for tc in doc.descendants().filter(|n| n.has_tag_name("testcase")) {
        let sk = tc
            .children()
            .find(|n| n.has_tag_name("skipped"))
            .expect("skipped");
        assert_eq!(sk.attribute("message"), Some("filtered out by `drc`"));
    }

    // Excluding every listed entry also reports judged none and exits 0.
    let (status, stdout, _) = ws.run_judge(
        &argv,
        Some("-aging,-resistor_size_for_accuracy,-top_metal_supply"),
        None,
    );
    assert_eq!(status, 0);
    assert_eq!(
        stdout.lines().last(),
        Some(
            "judged none of the 3 entries of toy: the filter \
             `-aging,-resistor_size_for_accuracy,-top_metal_supply` excludes every entry that it \
             lists"
        )
    );
}

#[test]
fn refuses_unknown_entry_and_report_on_non_tool_entry() {
    let mut ws = Workspace::new("bad_entries");
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![unimplemented_entry("aging", "no model")],
            ..Default::default()
        },
    );

    let (status, _, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:b".into(),
            "--entry=bogus".into(),
        ],
        None,
        None,
    );
    assert_eq!(status, 1);
    assert!(stderr.contains("--entry=bogus names no check in toy's list"));

    let (status, _, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:b".into(),
            "--entry=aging".into(),
            "--report=_main/some.binpb".into(),
        ],
        None,
        None,
    );
    assert_eq!(status, 1);
    assert!(stderr.contains("has no tool in toy's list, so it cannot take --report"));
}

// =========================================================================
// 5. DRC tool shape: split by key (`drc` vs `antenna`), guidelines, missing deck
// =========================================================================

#[test]
fn drc_split_by_key_filters_exceptions_and_guidelines() {
    let mut ws = Workspace::new("drc_split");
    let manifest_rloc = ws.write_toy_pdk(
        &["ANT.1"],
        PackageGuidelines {
            redundant_cuts: vec!["RC.1".into()],
            ..Default::default()
        },
    );
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC),
                tool_entry("antenna", CheckToolShape::CHECK_TOOL_SHAPE_DRC),
            ],
            ..Default::default()
        },
    );
    let files_rloc = ws.write_dir_file(
        "_main/drc_files",
        "drc.lyrdb",
        "<report-database><categories>\
         <category><name>M1.1</name></category>\
         <category><name>ANT.1</name></category>\
         </categories></report-database>",
    );

    // Report with an M1.1 (drc) violation and NO antenna violation.
    let drc_only_fail = ws.write_proto(
        "_main/drc_only_fail.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            violations: 2,
            decks: vec![DrcDeck {
                kind: catalogue::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                violations: 2,
                rules: vec![DrcRule {
                    name: "M1.1".into(),
                    description: "metal width".into(),
                    violations: 2,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    let base_argv = vec![
        format!("--pdk-list={list_rloc}"),
        "--block=//blocks/inv:inv".into(),
        format!("--pdk-manifest={manifest_rloc}"),
        "--entry=drc".into(),
        format!("--report={drc_only_fail}"),
        format!("--files={files_rloc}"),
        "--entry=antenna".into(),
        format!("--report={drc_only_fail}"),
        format!("--files={files_rloc}"),
    ];

    // Unfiltered: `drc` fails, `antenna` passes!
    let xml = ws.dir.join("drc_split.xml");
    let (status, _, stderr) = ws.run_judge(&base_argv, None, Some(&xml));
    assert_eq!(status, 1, "stderr: {stderr}");
    let xml_text = std::fs::read_to_string(&xml).unwrap();
    let doc = roxmltree::Document::parse(&xml_text).unwrap();
    let cases: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("testcase"))
        .collect();
    assert_eq!(cases[0].attribute("name"), Some("drc"));
    assert!(cases[0].children().any(|n| n.has_tag_name("failure")));
    assert_eq!(cases[1].attribute("name"), Some("antenna"));
    assert_eq!(cases[1].children().filter(|n| n.is_element()).count(), 0);

    // Filtering to `antenna` skips `drc` and passes!
    let (status, _, stderr) = ws.run_judge(&base_argv, Some("antenna"), None);
    assert_eq!(status, 0, "stderr: {stderr}");

    // Excluding `drc` (`-drc`) judges `antenna` only and passes!
    let (status, _, stderr) = ws.run_judge(&base_argv, Some("-drc"), None);
    assert_eq!(status, 0, "stderr: {stderr}");

    // Listing M1.1 under `drc` makes both pass.
    let drc_listed = ws.write_proto(
        "_main/drc_listed.binpb",
        &check_exceptions("drc", &[("M1.1", "known", None)], None),
    );
    let mut with_known = base_argv.clone();
    with_known.insert(6, format!("--listed=drc|{drc_listed}"));
    let (status, _, stderr) = ws.run_judge(&with_known, None, None);
    assert_eq!(status, 0, "stderr: {stderr}");

    // Antenna violation misfiled under `drc` fails `antenna` with cross-key message.
    let ant_fail = ws.write_proto(
        "_main/ant_fail.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            violations: 1,
            decks: vec![DrcDeck {
                kind: catalogue::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                violations: 1,
                rules: vec![DrcRule {
                    name: "ANT.1".into(),
                    description: "antenna ratio".into(),
                    violations: 1,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let misfiled_drc = ws.write_proto(
        "_main/misfiled_drc.binpb",
        &check_exceptions("drc", &[("ANT.1", "wrong key", None)], None),
    );
    let xml_ant = ws.dir.join("ant_misfiled.xml");
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/inv:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={ant_fail}"),
            format!("--files={files_rloc}"),
            format!("--listed=drc|{misfiled_drc}"),
            "--entry=antenna".into(),
            format!("--report={ant_fail}"),
            format!("--files={files_rloc}"),
        ],
        None,
        Some(&xml_ant),
    );
    assert_eq!(status, 1);
    assert!(stdout.contains("list it under antenna"), "{stdout}");
    let xml_ant_text = std::fs::read_to_string(&xml_ant).unwrap();
    let doc = roxmltree::Document::parse(&xml_ant_text).unwrap();
    let cases: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("testcase"))
        .collect();
    assert_eq!(cases[0].children().filter(|n| n.is_element()).count(), 0);
    assert!(cases[1].children().any(|n| n.has_tag_name("failure")));

    // Package guideline finding fails `drc` alone, and passes once declined.
    let guide_report = ws.write_proto(
        "_main/guide_report.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            violations: 0,
            decks: vec![DrcDeck {
                kind: catalogue::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                ..Default::default()
            }],
            guidelines: vec![Rule {
                name: "g1".into(),
                guideline: "G.1".into(),
                kind: 1.into(),
                violations: vec![Violation::default()],
                ..Default::default()
            }],
            guideline_findings: 1,
            guideline_origins: vec![GuidelineOrigin::default()],
            ..Default::default()
        },
    );
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/inv:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={guide_report}"),
            "--entry=antenna".into(),
            format!("--report={guide_report}"),
        ],
        Some("antenna"),
        None,
    );
    assert_eq!(status, 0);

    let decline_rloc = ws.write_proto(
        "_main/decline.binpb",
        &GuidelineDeclines {
            declines: vec![ExtractedGuideline {
                guideline: "G.1".into(),
                outputs: vec![GuidelineOutput {
                    name: Some("g1".into()),
                    count: Some(1),
                    ..Default::default()
                }],
                why: "accepted".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, _, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/inv:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={guide_report}"),
            format!("--listed-guidelines={decline_rloc}"),
            "--entry=antenna".into(),
            format!("--report={guide_report}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0, "stderr: {stderr}");

    // Empty decks in DrcReport fails both `drc` and `antenna` as unreported.
    let empty_drc = ws.write_proto(
        "_main/empty_drc.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            ..Default::default()
        },
    );
    let xml_empty = ws.dir.join("empty_drc.xml");
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/inv:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={empty_drc}"),
            "--entry=antenna".into(),
            format!("--report={empty_drc}"),
        ],
        None,
        Some(&xml_empty),
    );
    assert_eq!(status, 1);
    assert!(stdout.contains("contains no deck runs"), "{stdout}");
    assert!(stdout.contains("contains no run of that deck"), "{stdout}");
    let xml_empty_text = std::fs::read_to_string(&xml_empty).unwrap();
    let doc = roxmltree::Document::parse(&xml_empty_text).unwrap();
    assert_eq!(doc.root_element().attribute("failures"), Some("2"));
}

// =========================================================================
// 6. Signoff tool shape: split by hazard, estimates, stated cuts, unreported
// =========================================================================

#[test]
fn signoff_split_by_hazard_verdicts_estimates_and_unreported() {
    let mut ws = Workspace::new("signoff_split");
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                tool_entry("tap_distance", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("well_bias", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("redundant_cuts", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("matched_cuts", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry(
                    "u_shaped_diffusion",
                    CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF,
                ),
                tool_entry("contact_coverage", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("missing_hazard", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
            ],
            ..Default::default()
        },
    );

    let report_rloc = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            checked: vec![
                "tap_distance".into(),
                "redundant_cuts".into(),
                "matched_cuts".into(),
                "u_shaped_diffusion".into(),
                "contact_coverage".into(),
            ],
            errors: vec![SignoffError {
                hazard: "well_bias".into(),
                reason: "SPICE subcircuit".into(),
                ..Default::default()
            }],
            unchecked: vec![UncheckedHazard {
                hazard: "missing_hazard".into(),
                reason: "left unchecked by tool".into(),
                ..Default::default()
            }],
            findings: vec![
                // tap_distance within limit -> passes
                SignoffFinding {
                    hazard: "tap_distance".into(),
                    item: "M1".into(),
                    value: 5.0,
                    limit: 20.0,
                    ratio: 0.25,
                    unit: "um".into(),
                    ..Default::default()
                },
                // u_shaped_diffusion with count 2
                SignoffFinding {
                    hazard: "u_shaped_diffusion".into(),
                    item: "M1/M2".into(),
                    value: 2.0,
                    limit: 0.0,
                    ..Default::default()
                },
                // contact_coverage held by an estimate and failing
                SignoffFinding {
                    hazard: "contact_coverage".into(),
                    item: "vdd: diff".into(),
                    value: 0.5,
                    limit: 0.3,
                    ratio: 0.5 / 0.3,
                    unit: "um".into(),
                    estimate: "estimated_contact_coverage".into(),
                    ..Default::default()
                },
            ],
            stated: vec![StatedSingleCuts {
                item: "inn: via1".into(),
                cuts: 1,
                why: "tight".into(),
                ..Default::default()
            }],
            stated_matched_cuts: vec![StatedMatchedCuts {
                path: "".into(),
                devices: vec!["M1".into()],
                cuts: 0,
                why: "unused waiver".into(),
                ..Default::default()
            }],
            estimated: vec![EstimatedFigure {
                hazard: "contact_coverage".into(),
                estimate: "estimated_contact_coverage".into(),
                held: 1,
                firmness: "rough".into(),
                basis: "rule of thumb".into(),
                source: "toy".into(),
                missing: "not published".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    // Pin redundant_cuts and u_shaped_diffusion; decline contact_coverage estimate.
    let rc_listed = ws.write_proto(
        "_main/rc_listed.binpb",
        &check_exceptions("redundant_cuts", &[("inn: via1", "tight", Some(1.0))], None),
    );
    let u_listed = ws.write_proto(
        "_main/u_listed.binpb",
        &check_exceptions(
            "u_shaped_diffusion",
            &[("M1/M2", "compact", Some(2.0))],
            None,
        ),
    );
    let est_declined = ws.write_proto(
        "_main/est_declined.binpb",
        &EstimateReasons {
            declined: vec![ExtractedEstimateDecline {
                estimate: "estimated_contact_coverage".into(),
                why: "not applicable".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    let xml = ws.dir.join("signoff.xml");
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/inv:inv".into(),
            "--entry=tap_distance".into(),
            format!("--report={report_rloc}"),
            "--entry=well_bias".into(),
            format!("--report={report_rloc}"),
            "--entry=redundant_cuts".into(),
            format!("--report={report_rloc}"),
            format!("--listed=redundant_cuts|{rc_listed}"),
            "--entry=matched_cuts".into(),
            format!("--report={report_rloc}"),
            "--entry=u_shaped_diffusion".into(),
            format!("--report={report_rloc}"),
            format!("--listed=u_shaped_diffusion|{u_listed}"),
            "--entry=contact_coverage".into(),
            format!("--report={report_rloc}"),
            format!("--estimates=toy|{est_declined}"),
            "--entry=missing_hazard".into(),
            format!("--report={report_rloc}"),
        ],
        None,
        Some(&xml),
    );
    assert_eq!(status, 1, "stderr: {stderr}");

    let xml_text = std::fs::read_to_string(&xml).unwrap();
    let doc = roxmltree::Document::parse(&xml_text).unwrap();
    let by_name = |name: &str| {
        doc.descendants()
            .find(|n| n.has_tag_name("testcase") && n.attribute("name") == Some(name))
            .unwrap()
    };
    // Passing: tap_distance, redundant_cuts, u_shaped_diffusion, contact_coverage (declined estimate)
    for pass in [
        "tap_distance",
        "redundant_cuts",
        "u_shaped_diffusion",
        "contact_coverage",
    ] {
        assert_eq!(
            by_name(pass).children().filter(|n| n.is_element()).count(),
            0,
            "{pass} should pass:\n{stdout}"
        );
    }
    // Failing: well_bias (error), matched_cuts (unused waiver), missing_hazard (unreported)
    for fail in ["well_bias", "matched_cuts", "missing_hazard"] {
        assert!(
            by_name(fail).children().any(|n| n.has_tag_name("failure")),
            "{fail} should fail:\n{stdout}"
        );
    }
    assert!(stdout.contains("marked it unchecked (left unchecked by tool)"));

    // Overriding contact_coverage estimate to 0.0 triggers ZeroDivisionError -> Errored in JUnit XML.
    let est_zero = ws.write_proto(
        "_main/est_zero.binpb",
        &EstimateReasons {
            overridden: vec![ExtractedEstimateOverride {
                estimate: "estimated_contact_coverage".into(),
                why: "zero".into(),
                figures: vec![ExtractedEstimateFigure {
                    name: "".into(),
                    value: 0.0,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let xml_err = ws.dir.join("signoff_zero.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/inv:inv".into(),
            "--entry=contact_coverage".into(),
            format!("--report={report_rloc}"),
            format!("--estimates=toy|{est_zero}"),
        ],
        Some("contact_coverage"),
        Some(&xml_err),
    );
    assert_eq!(status, 1);
    let xml_err_text = std::fs::read_to_string(&xml_err).unwrap();
    let doc = roxmltree::Document::parse(&xml_err_text).unwrap();
    assert_eq!(doc.root_element().attribute("errors"), Some("1"));
    let err = doc
        .descendants()
        .find(|n| n.has_tag_name("error"))
        .expect("error element");
    assert_eq!(err.attribute("type"), Some("ZeroDivisionError"));
}

// =========================================================================
// 7. Pool checks: all 9 families, opt-outs, unanswered, missing report, circuit-only
// =========================================================================

#[test]
fn all_nine_pool_checks_verdicts_opt_outs_and_unanswered() {
    let mut ws = Workspace::new("pool_all");

    let make_pool_entry = |key: &str, circuit_mode: bool| {
        let mut e = tool_entry(key, CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK);
        e.opt_out = true;
        e.circuit_mode = circuit_mode;
        e
    };

    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                make_pool_entry("electromigration", false),
                make_pool_entry("voltages", true),
                make_pool_entry("resistor_currents", true),
                make_pool_entry("preferred_resistor_currents", true),
                make_pool_entry("high_voltage_wells", false),
                make_pool_entry("poly_currents", false),
                make_pool_entry("narrow_poly", false),
                make_pool_entry("hot_carriers", true),
                make_pool_entry("diode_bias", true),
            ],
            ..Default::default()
        },
    );

    // 1. electromigration: passing
    let em_report = ws.write_proto(
        "_main/em.binpb",
        &ElectromigrationReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state op".into()],
            states: vec!["op".into()],
            nets: vec![NetCurrent {
                net: "vdd".into(),
                amperes: 1e-4,
                layers: vec![LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(WireCurrent {
                        value_ma: 0.4,
                        limit_ma: 1.0,
                        ratio: 0.4,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    // 2. voltages: failing transient unless held by transient figure
    let v_report = ws.write_proto(
        "_main/voltages.binpb",
        &VoltagesReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            declared: vec!["the activity cycling".into()],
            activities: vec!["cycling".into()],
            device_count: 1,
            transients: vec![VoltageFinding {
                item: "M1: V_GS".into(),
                device: "M1".into(),
                device_class: "core".into(),
                kind: "nmos".into(),
                quantity: "V_GS".into(),
                volts: 2.0,
                beyond_v: 2.0,
                limit_v: 1.8,
                ratio: 2.0 / 1.8,
                over: true,
                state: "cycling".into(),
                past: MessageField::some(TimePast {
                    fraction: 0.05,
                    seconds: 5e-10,
                    state: "cycling".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let v_trans = ws.write_proto(
        "_main/v_trans.binpb",
        &TransientFigures {
            figures: vec![ExtractedTransientFigure {
                device_class: "core".into(),
                peak: 1.2,
                duty: 0.1,
                why: "short overshoot".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    // 3. resistor_currents: passing
    let rc_report = ws.write_proto(
        "_main/rc.binpb",
        &ResistorCurrentsReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state op".into()],
            states: vec!["op".into()],
            resistor_count: 1,
            resistors: vec![ResistorCurrentFinding {
                item: "R1".into(),
                device_class: "poly_r".into(),
                width_um: 1.0,
                ma: 0.1,
                ma_per_um: 0.1,
                limit_ma_per_um: 1.0,
                ratio: 0.1,
                over: false,
                state: "op".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    // 4. preferred_resistor_currents: valid opt-out -> Skipped!
    let prc_report = ws.write_proto(
        "_main/prc.binpb",
        &ResistorCurrentsReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            no_operating_point: "passive only".into(),
            no_activity: "passive only".into(),
            resistor_count: 1,
            ..Default::default()
        },
    );
    let prc_opt_out = ws.write_proto(
        "_main/prc_opt_out.binpb",
        &check_exceptions("preferred_resistor_currents", &[], Some("passive only")),
    );

    // 5. high_voltage_wells: passing
    let hvw_report = ws.write_proto(
        "_main/hvw.binpb",
        &HighVoltageWellsReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state op".into()],
            states: vec!["op".into()],
            well_count: 1,
            rule: MessageField::some(HighVoltageWellRule {
                well: "nwell".into(),
                above: MessageField::some(Quantity {
                    value: Some(1.8),
                    unit: Some("V".into()),
                    ..Default::default()
                }),
                marker: "hvi".into(),
                supply_scale: 1.0,
                ..Default::default()
            }),
            wells: vec![WellFinding {
                item: "vdd".into(),
                wells: 1,
                marked: 1,
                volts: 1.8,
                above_v: 1.8,
                high: false,
                falls_short: false,
                state: "op".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    // 6. poly_currents: passing
    let poly_report = ws.write_proto(
        "_main/poly.binpb",
        &PolyCurrentsReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state op".into()],
            states: vec!["op".into()],
            poly_shapes: 1,
            nets: vec![PolyNet {
                item: "in".into(),
                runs: vec![PolyRun {
                    width_um: 0.5,
                    ma: 0.05,
                    ma_per_um: 0.1,
                    ratio: 0.1,
                    over: false,
                    state: "op".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    // 7. narrow_poly: unanswered: true on a Tool entry without opt-out -> Fails!
    let np_unanswered = ws.write_proto(
        "_main/np.binpb",
        &PolyCurrentsReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state op".into()],
            poly_shapes: 1,
            unanswered: true,
            unchecked: "toy answers it unchecked".into(),
            ..Default::default()
        },
    );

    // 8. hot_carriers: passing
    let hc_report = ws.write_proto(
        "_main/hc.binpb",
        &HotCarriersReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            declared: vec!["the activity cycling".into()],
            activities: vec!["cycling".into()],
            fraction: 0.5,
            na_per_square: 100.0,
            mosfets: 1,
            devices: vec![HotCarrierDevice {
                device: "M1".into(),
                device_class: "core".into(),
                kind: "nmos".into(),
                length_um: 0.15,
                width_um: 1.0,
                forward: vec![HotCarrierPoint {
                    current_ua: 10.0,
                    volts: 0.5,
                    beyond_v: 0.497,
                    state: "cycling".into(),
                    ..Default::default()
                }],
                drain: MessageField::some(HotCarrierFinding {
                    item: "M1: V_DS".into(),
                    value: 0.5,
                    limit: 1.0,
                    ratio: 0.5,
                    over: false,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    // 9. diode_bias: 0 diodes -> passing ("nothing at risk")
    let db_report = ws.write_proto(
        "_main/db.binpb",
        &DiodeBiasReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state op".into()],
            diodes: 0,
            ..Default::default()
        },
    );

    let argv = vec![
        format!("--pdk-list={list_rloc}"),
        "--block=//blocks/inv:inv".into(),
        "--entry=electromigration".into(),
        format!("--report={em_report}"),
        "--entry=voltages".into(),
        format!("--report={v_report}"),
        format!("--transient-figures={v_trans}"),
        "--entry=resistor_currents".into(),
        format!("--report={rc_report}"),
        "--entry=preferred_resistor_currents".into(),
        format!("--report={prc_report}"),
        format!("--listed=preferred_resistor_currents|{prc_opt_out}"),
        "--entry=high_voltage_wells".into(),
        format!("--report={hvw_report}"),
        "--entry=poly_currents".into(),
        format!("--report={poly_report}"),
        "--entry=narrow_poly".into(),
        format!("--report={np_unanswered}"),
        "--entry=hot_carriers".into(),
        format!("--report={hc_report}"),
        "--entry=diode_bias".into(),
        format!("--report={db_report}"),
    ];

    let xml = ws.dir.join("pool_all.xml");
    let (status, stdout, stderr) = ws.run_judge(&argv, None, Some(&xml));
    assert_eq!(status, 1, "stderr: {stderr}");
    let xml_pool_text = std::fs::read_to_string(&xml).unwrap();
    let doc = roxmltree::Document::parse(&xml_pool_text).unwrap();
    assert_eq!(doc.root_element().attribute("tests"), Some("9"));
    assert_eq!(doc.root_element().attribute("failures"), Some("1"));
    assert_eq!(doc.root_element().attribute("skipped"), Some("1"));
    let by_name = |name: &str| {
        doc.descendants()
            .find(|n| n.has_tag_name("testcase") && n.attribute("name") == Some(name))
            .unwrap()
    };
    // narrow_poly failed because unanswered on an implemented Tool entry.
    assert!(
        by_name("narrow_poly")
            .children()
            .any(|n| n.has_tag_name("failure"))
    );
    assert!(stdout.contains("its report was unanswered"), "{stdout}");
    // preferred_resistor_currents skipped as validly opted out.
    let sk = by_name("preferred_resistor_currents")
        .children()
        .find(|n| n.has_tag_name("skipped"))
        .expect("opted out skipped");
    assert_eq!(sk.attribute("message"), Some("opted out: passive only"));

    // Excluding narrow_poly makes the whole suite pass!
    let (status, _, stderr) = ws.run_judge(&argv, Some("-narrow_poly"), None);
    assert_eq!(status, 0, "stderr: {stderr}");

    // Circuit-only mode skips all layout-only entries (including narrow_poly)
    // and passes!
    let mut circuit_argv = vec!["--circuit-only".to_owned()];
    circuit_argv.extend(argv);
    let xml_circuit = ws.dir.join("circuit.xml");
    let (status, _, stderr) = ws.run_judge(&circuit_argv, None, Some(&xml_circuit));
    assert_eq!(status, 0, "stderr: {stderr}");
    let xml_circuit_text = std::fs::read_to_string(&xml_circuit).unwrap();
    let doc = roxmltree::Document::parse(&xml_circuit_text).unwrap();
    // 4 layout-only entries skipped + 1 opted-out entry skipped = 5 skipped, 4 passed.
    assert_eq!(doc.root_element().attribute("skipped"), Some("5"));
    assert_eq!(doc.root_element().attribute("failures"), Some("0"));
}

#[test]
fn missing_report_fails_implemented_but_skips_valid_opt_out() {
    let mut ws = Workspace::new("missing_report");
    let mut em = tool_entry(
        "electromigration",
        CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
    );
    em.opt_out = true;
    let mut volts = tool_entry("voltages", CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK);
    volts.opt_out = true;
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![em, volts],
            ..Default::default()
        },
    );
    let em_opt_out = ws.write_proto(
        "_main/em_opt_out.binpb",
        &check_exceptions("electromigration", &[], Some("no DC state")),
    );

    let xml = ws.dir.join("missing.xml");
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/inv:inv".into(),
            "--entry=electromigration".into(),
            format!("--listed=electromigration|{em_opt_out}"),
            "--entry=voltages".into(),
        ],
        None,
        Some(&xml),
    );
    assert_eq!(status, 1);
    assert!(
        stdout.contains("no report was provided for implemented check voltages"),
        "{stdout}"
    );
    let xml_missing_text = std::fs::read_to_string(&xml).unwrap();
    let doc = roxmltree::Document::parse(&xml_missing_text).unwrap();
    assert_eq!(doc.root_element().attribute("tests"), Some("2"));
    assert_eq!(doc.root_element().attribute("skipped"), Some("1"));
    assert_eq!(doc.root_element().attribute("failures"), Some("1"));
}

#[test]
fn invalid_opt_out_when_spec_declares_hooks_fails() {
    let mut ws = Workspace::new("invalid_opt_out");
    let mut em = tool_entry(
        "electromigration",
        CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
    );
    em.opt_out = true;
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![em],
            ..Default::default()
        },
    );
    let em_report = ws.write_proto(
        "_main/em.binpb",
        &ElectromigrationReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state op".into()],
            states: vec!["op".into()],
            ..Default::default()
        },
    );
    let em_opt_out = ws.write_proto(
        "_main/em_opt_out.binpb",
        &check_exceptions("electromigration", &[], Some("claims no DC state")),
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/inv:inv".into(),
            "--entry=electromigration".into(),
            format!("--report={em_report}"),
            format!("--listed=electromigration|{em_opt_out}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1);
    assert!(
        stdout.contains("but its spec declares the DC state op"),
        "{stdout}"
    );
}

#[test]
fn shared_and_global_estimates_and_em_listed_child() {
    let mut ws = Workspace::new("estimates_and_children");
    let mut em = tool_entry(
        "electromigration",
        CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
    );
    em.opt_out = true;
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                tool_entry("tap_distance", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("contact_coverage", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                em,
            ],
            ..Default::default()
        },
    );

    let signoff_report = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "top".into(),
            pdk: "toy".into(),
            checked: vec!["tap_distance".into(), "contact_coverage".into()],
            findings: vec![SignoffFinding {
                hazard: "contact_coverage".into(),
                item: "vdd: diff".into(),
                value: 0.5,
                limit: 0.3,
                ratio: 0.5 / 0.3,
                unit: "um".into(),
                estimate: "estimated_contact_coverage".into(),
                ..Default::default()
            }],
            estimated: vec![EstimatedFigure {
                hazard: "contact_coverage".into(),
                estimate: "estimated_contact_coverage".into(),
                held: 1,
                firmness: "rough".into(),
                basis: "rule of thumb".into(),
                source: "toy".into(),
                missing: "not published".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    let em_report = ws.write_proto(
        "_main/em.binpb",
        &ElectromigrationReport {
            cell: "top".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state op".into()],
            states: vec!["op".into()],
            nets: vec![NetCurrent {
                net: "vdd".into(),
                amperes: 1e-4,
                layers: vec![LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(WireCurrent {
                        value_ma: 0.4,
                        limit_ma: 1.0,
                        ratio: 0.4,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    let est_declined = ws.write_proto(
        "_main/est_declined.binpb",
        &EstimateReasons {
            declined: vec![ExtractedEstimateDecline {
                estimate: "estimated_contact_coverage".into(),
                why: "declined".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    let child_listed = ws.write_proto(
        "_main/child_em.binpb",
        &check_exceptions(
            "electromigration",
            &[("vdd: m1", "child accepts", Some(1.5))],
            None,
        ),
    );

    // 1. Shared `--estimates` passed on both sign-off entries (2.8 shape) +
    //    `--listed-child` on electromigration: tap_distance does not complain
    //    about contact_coverage's estimate, contact_coverage declines it and
    //    passes, and electromigration accepts the child listing.
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/top:top".into(),
            "--entry=tap_distance".into(),
            format!("--report={signoff_report}"),
            format!("--estimates=toy|{est_declined}"),
            "--entry=contact_coverage".into(),
            format!("--report={signoff_report}"),
            format!("--estimates=toy|{est_declined}"),
            "--entry=electromigration".into(),
            format!("--report={em_report}"),
            format!("--listed-child=//blocks/child:child|electromigration|{child_listed}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0, "stderr: {stderr}\nstdout: {stdout}");

    // 2. Global `--estimates` (2.12 shape) scopes cleanly to contact_coverage
    //    and passes when held.
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/top:top".into(),
            format!("--estimates=toy|{est_declined}"),
            "--entry=tap_distance".into(),
            format!("--report={signoff_report}"),
            "--entry=contact_coverage".into(),
            format!("--report={signoff_report}"),
            "--entry=electromigration".into(),
            format!("--report={em_report}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0, "stderr: {stderr}\nstdout: {stdout}");

    // 3. Stale global `--estimates` (not held by any report) fails cleanly.
    let est_stale = ws.write_proto(
        "_main/est_stale.binpb",
        &EstimateReasons {
            declined: vec![ExtractedEstimateDecline {
                estimate: "estimated_unused".into(),
                why: "stale".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let xml_stale = ws.dir.join("stale_global.xml");
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/top:top".into(),
            format!("--estimates=toy|{est_stale}"),
            "--entry=tap_distance".into(),
            format!("--report={signoff_report}"),
            "--entry=contact_coverage".into(),
            format!("--report={signoff_report}"),
            format!("--estimates=toy|{est_declined}"),
            "--entry=electromigration".into(),
            format!("--report={em_report}"),
        ],
        None,
        Some(&xml_stale),
    );
    assert_eq!(status, 1);
    assert!(
        stdout.contains(
            "the target declines estimated_unused on toy, which the sign-off check didn't hold"
        ),
        "{stdout}"
    );
    let xml_stale_text = std::fs::read_to_string(&xml_stale).unwrap();
    let doc = roxmltree::Document::parse(&xml_stale_text).unwrap();
    assert_eq!(doc.root_element().attribute("failures"), Some("1"));
}

#[test]
fn antenna_only_pdk_still_catches_drc_report_count_mismatch() {
    let mut ws = Workspace::new("antenna_only");
    let manifest_rloc = ws.write_toy_pdk(&["ANT.1"], PackageGuidelines::default());
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![tool_entry("antenna", CheckToolShape::CHECK_TOOL_SHAPE_DRC)],
            ..Default::default()
        },
    );
    let corrupt_drc = ws.write_proto(
        "_main/corrupt_drc.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            violations: 5,
            decks: vec![DrcDeck {
                kind: catalogue::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                violations: 0,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/inv:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=antenna".into(),
            format!("--report={corrupt_drc}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1);
    assert!(
        stdout.contains("the report counts 5 violation(s)"),
        "{stdout}"
    );
}
