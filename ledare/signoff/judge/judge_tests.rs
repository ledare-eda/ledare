// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for the sign-off judge: filter semantics, argument parsing,
//! JUnit XML schema validation (via `roxmltree`), every entry kind
//! (`Tool` across DRC/signoff/pool shapes, `Unimplemented`, `SpecHeld`),
//! `--decks` DRC deck verification, the optional DRC judge configuration,
//! circuit-only mode, opt-outs (including absent devices and missing reports),
//! estimate ownership scoping, and decision 22 (unlisted filter key).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use buffa::{Message, MessageField};
use decks_rust_proto::drc::{
    Deck as ConfiguredDeck, Decks as ConfiguredDecks, KlayoutDrc, MagicAntenna, Variable,
    deck::Runner, klayout_drc::Source as KlayoutSource,
};
use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
use drc_report_rust_proto::ledare::{DrcDeck, DrcReport};
use electromigration_report_rust_proto::ledare::{
    ElectromigrationReport, LayerCurrent, NetCurrent, WireCurrent,
};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use exceptions_rust_proto::ledare::{
    CheckExceptions, EstimateReasons, ExtractedEstimateDecline, ExtractedEstimateFigure,
    ExtractedEstimateOverride, ExtractedGuideline, ExtractedItem, GuidelineDeclines,
    GuidelineOutput,
};
use holds_rust_proto::ledare::Holds;
use judge_config_rust_proto::ledare::{DeckHazard, DrcJudgeConfig};
use list_rust_proto::ledare::{
    CheckBasis, CheckEntry, CheckTool, CheckToolShape, PdkList, SpecHeldCheck, UnimplementedCheck,
    check_entry::Kind as CheckKind,
};
use manifest_rust_proto::ledare::{PdkManifest, pdk_manifest::PathKind};
use pdk_rust_proto::ledare::{DeckRules, LayoutRules, Pdk};
use report_rust_proto::ledare::{SignoffError, SignoffFinding, SignoffReport, UncheckedHazard};
use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
use signoff_rust_proto::ledare::{PackageGuidelines, WellBias};
use signoff_tool_rust_proto::ledare::SignoffToolConfig;
use voltages_report_rust_proto::ledare::VoltagesReport;

use super::*;
use crate::arguments::{ParseFailure, parse_slice};
use crate::filter::Filter;
use crate::junit::{Case, CaseOutcome, Suite};

/// The toy PDK's DRC tool's judge configuration (`Workspace::write_toy_pdk`).
const TOY_JUDGE: &str = "_main/pdks/toy/drc_tool_judge.binpb";

fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(format!("signoff_judge_{name}"));
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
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
        let path = self.dir.join(rlocation.replace('/', "_"));
        std::fs::write(&path, bytes).unwrap();
        if !self.entries.iter().any(|(r, _)| r == rlocation) {
            self.entries.push((rlocation.to_owned(), path));
        }
        rlocation.to_owned()
    }

    fn write_proto<M: Message>(&mut self, rlocation: &str, msg: &M) -> String {
        self.write_bytes(rlocation, &msg.encode_to_vec())
    }

    /// Writes the toy PDK's manifest, and returns its rlocation; with
    /// `with_judge`, also its DRC tool's judge configuration (`TOY_JUDGE`):
    /// the antenna by `antenna_deck`'s `antenna_rules` where the deck is
    /// given, and `package_guidelines`.
    fn write_toy_pdk(
        &mut self,
        antenna_deck: i32,
        antenna_rules: &[&str],
        package_guidelines: PackageGuidelines,
        with_judge: bool,
    ) -> String {
        let desc = Pdk {
            name: "toy".into(),
            ..Default::default()
        };
        let desc_rloc = self.write_proto("_main/pdks/toy/toy.binpb", &desc);
        if with_judge {
            let mut judge = DrcJudgeConfig::default();
            if antenna_deck != 0 {
                judge.hazards.push(DeckHazard {
                    key: "antenna".into(),
                    deck: MessageField::some(DeckRules {
                        id: signoff_configs::deck_id(antenna_deck)
                            .unwrap_or("")
                            .to_owned(),
                        rules: antenna_rules.iter().map(|s| (*s).to_owned()).collect(),
                        ..Default::default()
                    }),
                    ..Default::default()
                });
            }
            *judge.package_guidelines.get_or_insert_default() = package_guidelines;
            self.write_proto(TOY_JUDGE, &judge);
        }
        self.write_proto(
            "_main/pdks/toy/toy_manifest.binpb",
            &PdkManifest {
                name: "toy".into(),
                path_kind: PathKind::RLOCATION_PATH.into(),
                descriptor: desc_rloc,
                ..Default::default()
            },
        )
    }

    /// The judge's result of `argv` by `pdk_list`, run in the test's process
    /// (`judge_list`) in the workspace's runfiles, each case with its
    /// outcome and, of a failing sign-off entry, its typed problems.
    fn suite(&self, pdk_list: &PdkList, argv: &[String]) -> Suite {
        let manifest = self.dir.join("MANIFEST");
        let mut text = String::new();
        for (rloc, path) in &self.entries {
            text.push_str(&format!("{rloc} {}\n", path.display()));
        }
        std::fs::write(&manifest, text).unwrap();
        let outputs = self.dir.join("suite_outputs");
        let _ = std::fs::remove_dir_all(&outputs);
        std::fs::create_dir_all(&outputs).unwrap();
        let args = parse_slice(argv).unwrap();
        let manifest_s = manifest.display().to_string();
        with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                ("RUNFILES_DIR", None),
            ],
            || {
                judge_list(
                    pdk_list,
                    &args,
                    &Filter::default(),
                    &outputs,
                    &mut Vec::new(),
                )
            },
        )
        .unwrap_or_else(|raised| panic!("{}", raised.line()))
    }

    fn run_reading(&self, argv: &[String]) -> (i32, String, String) {
        let manifest = self.dir.join("MANIFEST");
        let mut text = String::new();
        for (rloc, path) in &self.entries {
            text.push_str(&format!("{rloc} {}\n", path.display()));
        }
        std::fs::write(&manifest, text).unwrap();
        let outputs = self.dir.join("reading_outputs");
        let _ = std::fs::remove_dir_all(&outputs);
        std::fs::create_dir_all(&outputs).unwrap();
        let manifest_s = manifest.display().to_string();
        let outputs_s = outputs.display().to_string();
        let os_argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
        let ended = with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
                ("RUNFILES_DIR", None),
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&outputs_s)),
            ],
            || reading_program::run(&os_argv),
        );
        (
            ended.status,
            String::from_utf8_lossy(&ended.stdout).into_owned(),
            String::from_utf8_lossy(&ended.stderr).into_owned(),
        )
    }

    fn run_judge(
        &self,
        argv: &[String],
        filter_env: Option<&str>,
        xml_path: Option<&Path>,
    ) -> (i32, String, String) {
        let manifest = self.dir.join("MANIFEST");
        let mut text = String::new();
        for (rloc, path) in &self.entries {
            text.push_str(&format!("{rloc} {}\n", path.display()));
        }
        std::fs::write(&manifest, text).unwrap();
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
        circuit_mode: true,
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

/// Parses JUnit XML at `path` and returns `(name, outcome_tag, optional_message)`
/// per `<testcase>` in order.
fn parse_xml_cases(path: &Path) -> Vec<(String, &'static str, Option<String>)> {
    let xml = std::fs::read_to_string(path).unwrap();
    let doc = roxmltree::Document::parse(&xml).expect("valid JUnit XML");
    let suite = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("testsuite"))
        .expect("testsuite child");
    suite
        .children()
        .filter(|n| n.has_tag_name("testcase"))
        .map(|tc| {
            let name = tc.attribute("name").unwrap().to_owned();
            if let Some(f) = tc.children().find(|n| n.has_tag_name("failure")) {
                (name, "failure", f.attribute("message").map(str::to_owned))
            } else if let Some(e) = tc.children().find(|n| n.has_tag_name("error")) {
                (name, "error", e.attribute("message").map(str::to_owned))
            } else if let Some(s) = tc.children().find(|n| n.has_tag_name("skipped")) {
                (name, "skipped", s.attribute("message").map(str::to_owned))
            } else {
                (name, "passed", None)
            }
        })
        .collect()
}

// =========================================================================
// 1. Filter, argument parsing, and JUnit XML
// =========================================================================

#[test]
fn filter_parsing_matching_and_none_judged_messages() {
    let empty = Filter::parse("  ");
    assert!(!empty.is_active());
    assert!(empty.matches("drc"));

    let pos = Filter::parse("drc, antenna");
    assert!(pos.matches("drc") && pos.matches("antenna") && !pos.matches("voltages"));

    let neg = Filter::parse("-drc,-antenna");
    assert!(!neg.matches("drc") && !neg.matches("antenna") && neg.matches("voltages"));

    let mixed = Filter::parse("drc,antenna,-antenna");
    assert!(mixed.matches("drc") && !mixed.matches("antenna"));

    assert_eq!(
        Filter::parse("nonesuch").none_judged_message(2, "toy", &["drc", "antenna"]),
        "judged none of the 2 entries of toy: the filter `nonesuch` names no entry that it lists"
    );
    assert_eq!(
        Filter::parse("drc").none_judged_message(0, "empty", &[]),
        "judged none of the 0 entries of empty: the filter `drc` names no entry that it lists"
    );
}

#[test]
fn arguments_parse_expansion_and_refusals() {
    let raw: Vec<String> = [
        "--pdk-list=_main/toy_list.binpb",
        "--block=//blocks/inv:inv",
        "--pdk-manifest=_main/toy_manifest.binpb",
        "--circuit-only",
        "--entry=contact_coverage",
        "--report=_main/signoff.binpb",
        "--estimates=toy|_main/est.binpb",
        "--owns-estimate=estimated_contact_resistance",
        "--entry=drc",
        "--report=_main/drc.binpb",
        "--decks=_main/decks.binpb",
        "--config=_main/judge.binpb",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let parsed = parse_slice(&raw).expect("parse");
    assert!(parsed.global.circuit_only);
    assert_eq!(parsed.entries.len(), 2);
    assert_eq!(
        parsed.entry("contact_coverage").unwrap().owns_estimate,
        vec!["estimated_contact_resistance"]
    );
    assert_eq!(
        parsed.entry("drc").unwrap().decks.as_deref(),
        Some("_main/decks.binpb")
    );
    assert_eq!(
        parsed.entry("drc").unwrap().config,
        vec!["_main/judge.binpb"]
    );

    // Refusals: missing required, entry flags before --entry (including global
    // --estimates and --owns-estimate), duplicate --entry, global flag after --entry.
    for bad in [
        vec!["--block=//b:b"],
        vec!["--pdk-list=_main/l"],
        vec![
            "--pdk-list=_main/l",
            "--block=//b:b",
            "--estimates=toy|_main/e",
        ],
        vec!["--pdk-list=_main/l", "--block=//b:b", "--owns-estimate=est"],
        vec!["--pdk-list=_main/l", "--block=//b:b", "--report=_main/r"],
        vec![
            "--pdk-list=_main/l",
            "--block=//b:b",
            "--entry=drc",
            "--entry=drc",
        ],
        vec![
            "--pdk-list=_main/l",
            "--block=//b:b",
            "--entry=drc",
            "--circuit-only",
        ],
        vec!["--pdk-list=_main/l", "--block=//b:b", "--help"],
    ] {
        let owned: Vec<String> = bad.into_iter().map(str::to_owned).collect();
        assert!(
            parse_slice(&owned).is_err(),
            "expected refusal for {owned:?}"
        );
    }

    // @<rlocation> argument-file expansion.
    let mut ws = Workspace::new("argfile");
    let args_rloc = ws.write_bytes(
        "_main/args.txt",
        b"--pdk-list=_main/list.binpb\n--block=//b:b\n--entry=drc\n--report=_main/drc.binpb\n",
    );
    let manifest = ws.dir.join("MANIFEST");
    let mut text = String::new();
    for (r, p) in &ws.entries {
        text.push_str(&format!("{r} {}\n", p.display()));
    }
    std::fs::write(&manifest, text).unwrap();
    let manifest_s = manifest.display().to_string();
    let parsed = with_env(
        &[
            ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
            ("RUNFILES_DIR", None),
        ],
        || arguments::parse_os(&[OsString::from(format!("@{args_rloc}"))]),
    )
    .expect("expand @file");
    assert_eq!(parsed.entries.len(), 1);
    assert_eq!(parsed.entries[0].key, "drc");

    let missing = with_env(
        &[
            ("RUNFILES_MANIFEST_FILE", Some(&manifest_s)),
            ("RUNFILES_DIR", None),
        ],
        || arguments::parse_os(&[OsString::from("@_main/missing.txt")]),
    );
    assert!(matches!(missing, Err(ParseFailure::Raised(_))));
}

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
                name: "antenna".into(),
                duration: Duration::from_millis(5),
                outcome: CaseOutcome::Failed {
                    message: "rule <ANT.1> & \"quote\"".into(),
                    details: "bad <line> ]]> here".into(),
                    signoff: Vec::new(),
                },
            },
            Case {
                name: "voltages".into(),
                duration: Duration::ZERO,
                outcome: CaseOutcome::Skipped {
                    reason: "unimplemented: no tool yet".into(),
                },
            },
            Case {
                name: "well_bias".into(),
                duration: Duration::from_millis(2),
                outcome: CaseOutcome::Errored {
                    class: "ValueError".into(),
                    message: "corrupt report".into(),
                    details: "ValueError: corrupt report".into(),
                },
            },
        ],
    };
    let xml = suite.render_xml();
    let doc = roxmltree::Document::parse(&xml).expect("valid XML");
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "testsuites");
    let ts = root
        .children()
        .find(|n| n.has_tag_name("testsuite"))
        .expect("testsuite");
    assert_eq!(ts.attribute("tests"), Some("4"));
    assert_eq!(ts.attribute("failures"), Some("1"));
    assert_eq!(ts.attribute("errors"), Some("1"));
    assert_eq!(ts.attribute("skipped"), Some("1"));
    let tcs: Vec<_> = ts
        .children()
        .filter(|n| n.has_tag_name("testcase"))
        .collect();
    assert_eq!(tcs.len(), 4);
    assert_eq!(
        tcs[1]
            .children()
            .find(|n| n.has_tag_name("failure"))
            .unwrap()
            .attribute("message"),
        Some("rule <ANT.1> & \"quote\"")
    );
    assert_eq!(
        tcs[3]
            .children()
            .find(|n| n.has_tag_name("error"))
            .unwrap()
            .attribute("type"),
        Some("ValueError")
    );
}

// =========================================================================
// 2. Entry kinds, circuit-only mode, decision 22, and validation
// =========================================================================

#[test]
fn unimplemented_spec_held_circuit_only_and_decision_22() {
    let mut ws = Workspace::new("entry_kinds");
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                unimplemented_entry("latchup", "no tool yet"),
                spec_held_entry("resistor_size", Holds::RESISTOR_SIZE, "Manual §4.2"),
                CheckEntry {
                    circuit_mode: false,
                    ..tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC)
                },
            ],
            ..Default::default()
        },
    );

    // Circuit-only skips layout-only `drc` and passes; 1:1 XML cases (3/3).
    let xml = ws.dir.join("circuit.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:b".into(),
            "--circuit-only".into(),
        ],
        None,
        Some(&xml),
    );
    assert_eq!(status, 0);
    let cases = parse_xml_cases(&xml);
    assert_eq!(cases.len(), 3);
    assert!(cases.iter().all(|(_, kind, _)| *kind == "skipped"));
    assert_eq!(cases[0].2.as_deref(), Some("unimplemented: no tool yet"));
    assert!(cases[1].2.as_deref().unwrap().contains("RESISTOR_SIZE"));
    assert!(cases[2].2.as_deref().unwrap().contains("circuit-only"));

    // Decision 22: unlisted filter key passes with exact last-line message.
    let xml2 = ws.dir.join("d22.xml");
    let (status, stdout, _) = ws.run_judge(
        &[format!("--pdk-list={list_rloc}"), "--block=//b:b".into()],
        Some("nonesuch"),
        Some(&xml2),
    );
    assert_eq!(status, 0);
    assert_eq!(
        stdout.lines().last().unwrap(),
        "judged none of the 3 entries of toy: the filter `nonesuch` names no entry that it lists"
    );
    assert_eq!(parse_xml_cases(&xml2).len(), 3);

    // Unknown --entry and --report on non-tool entry are refused.
    let (s1, _, err1) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:b".into(),
            "--entry=unknown".into(),
        ],
        None,
        None,
    );
    assert_eq!(s1, 1);
    assert!(err1.contains("names no check in toy's list"));

    let (s2, _, err2) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:b".into(),
            "--entry=latchup".into(),
            "--report=_main/x.binpb".into(),
        ],
        None,
        None,
    );
    assert_eq!(s2, 1);
    assert!(err2.contains("cannot take --report"));
}

// =========================================================================
// 3. DRC: split by key, --decks deck validation (Finding 1), the optional
//    judge configuration (Finding 2), guidelines, count integrity
// =========================================================================

#[test]
fn drc_config_deck_validation_missing_and_mismatched_options() {
    let mut ws = Workspace::new("drc_config");
    // Antenna answered by OWN deck (mirroring sky130A's split).
    let manifest_rloc = ws.write_toy_pdk(
        signoff_configs::OWN,
        &[".poly.1"],
        PackageGuidelines::default(),
        true,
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
    let decks_rloc = ws.write_proto(
        "_main/decks.binpb",
        &ConfiguredDecks {
            pdk: "toy".into(),
            decks: vec![
                ConfiguredDeck {
                    id: "klayout_drc".into(),
                    runner: Some(Runner::KlayoutDrc(Box::new(KlayoutDrc {
                        source: Some(KlayoutSource::Deck("toy/drc/main_mr.drc".into())),
                        variables: vec![
                            Variable {
                                name: "feol".into(),
                                value: "true".into(),
                                ..Default::default()
                            },
                            Variable {
                                name: "beol".into(),
                                value: "true".into(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                ConfiguredDeck {
                    id: "own".into(),
                    runner: Some(Runner::KlayoutDrc(Box::new(KlayoutDrc {
                        source: Some(KlayoutSource::PackageDeck("toy/own.drc".into())),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                // Guidelines deck adapts into DrcReport.guidelines, not decks.
                ConfiguredDeck {
                    id: "guidelines".into(),
                    runner: Some(Runner::KlayoutDrc(Box::new(KlayoutDrc {
                        source: Some(KlayoutSource::PackageDeck("toy/guidelines.drc".into())),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );

    // 1. Report with ONLY own.drc: drc MUST FAIL (missing main_mr.drc), antenna PASSES.
    let only_own = ws.write_proto(
        "_main/only_own.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            decks: vec![DrcDeck {
                kind: signoff_configs::OWN.into(),
                deck: "own.drc".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let xml1 = ws.dir.join("only_own.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={only_own}"),
            format!("--decks={decks_rloc}"),
            format!("--config={TOY_JUDGE}"),
            "--entry=antenna".into(),
            format!("--report={only_own}"),
            format!("--decks={decks_rloc}"),
            format!("--config={TOY_JUDGE}"),
        ],
        None,
        Some(&xml1),
    );
    assert_eq!(status, 1);
    let c1 = parse_xml_cases(&xml1);
    assert_eq!(c1[0].0, "drc");
    assert_eq!(c1[0].1, "failure");
    assert!(
        c1[0].2.as_deref().unwrap().contains("main_mr.drc"),
        "expected missing main_mr.drc, got {:?}",
        c1[0].2
    );
    assert_eq!(c1[1].0, "antenna");
    assert_eq!(c1[1].1, "passed");

    // 2. Report with main_mr.drc but wrong options: drc FAILS naming option mismatch.
    let bad_opts = ws.write_proto(
        "_main/bad_opts.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            decks: vec![
                DrcDeck {
                    kind: signoff_configs::KLAYOUT_DRC.into(),
                    deck: "main_mr.drc".into(),
                    options: vec!["feol=false".into(), "beol=true".into()],
                    ..Default::default()
                },
                DrcDeck {
                    kind: signoff_configs::OWN.into(),
                    deck: "own.drc".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let xml2 = ws.dir.join("bad_opts.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={bad_opts}"),
            format!("--decks={decks_rloc}"),
            format!("--config={TOY_JUDGE}"),
            "--entry=antenna".into(),
            format!("--report={bad_opts}"),
            format!("--decks={decks_rloc}"),
            format!("--config={TOY_JUDGE}"),
        ],
        None,
        Some(&xml2),
    );
    assert_eq!(status, 1);
    let c2 = parse_xml_cases(&xml2);
    assert_eq!(c2[0].1, "failure");
    assert!(c2[0].2.as_deref().unwrap().contains("options"));
    assert_eq!(c2[1].1, "passed");

    // 3. Complete report with matching decks and options passes (guidelines not required in decks).
    let full = ws.write_proto(
        "_main/full.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            decks: vec![
                DrcDeck {
                    kind: signoff_configs::KLAYOUT_DRC.into(),
                    deck: "main_mr.drc".into(),
                    options: vec!["feol=true".into(), "beol=true".into()],
                    ..Default::default()
                },
                DrcDeck {
                    kind: signoff_configs::OWN.into(),
                    deck: "own.drc".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={full}"),
            format!("--decks={decks_rloc}"),
            format!("--config={TOY_JUDGE}"),
            "--entry=antenna".into(),
            format!("--report={full}"),
            format!("--decks={decks_rloc}"),
            format!("--config={TOY_JUDGE}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0);

    // 4. Missing WHOLE deck (magic_antenna) fails ONLY antenna, not drc.
    let mut ws2 = Workspace::new("drc_whole_antenna");
    let m2 = ws2.write_toy_pdk(
        signoff_configs::MAGIC_ANTENNA,
        &[],
        PackageGuidelines::default(),
        true,
    );
    let l2 = ws2.write_proto(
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
    let cfg2 = ws2.write_proto(
        "_main/decks.binpb",
        &ConfiguredDecks {
            pdk: "toy".into(),
            decks: vec![
                ConfiguredDeck {
                    id: "klayout_drc".into(),
                    runner: Some(Runner::KlayoutDrc(Box::new(KlayoutDrc {
                        source: Some(KlayoutSource::Deck("toy/main.drc".into())),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                ConfiguredDeck {
                    id: "magic_antenna".into(),
                    runner: Some(Runner::MagicAntenna(Box::new(MagicAntenna {
                        style: "drc(full)".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let rep2 = ws2.write_proto(
        "_main/rep.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            decks: vec![DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "main.drc".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let xml3 = ws2.dir.join("whole.xml");
    let (status, _, _) = ws2.run_judge(
        &[
            format!("--pdk-list={l2}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={m2}"),
            "--entry=drc".into(),
            format!("--report={rep2}"),
            format!("--decks={cfg2}"),
            format!("--config={TOY_JUDGE}"),
            "--entry=antenna".into(),
            format!("--report={rep2}"),
            format!("--decks={cfg2}"),
            format!("--config={TOY_JUDGE}"),
        ],
        None,
        Some(&xml3),
    );
    assert_eq!(status, 1);
    let c3 = parse_xml_cases(&xml3);
    assert_eq!(c3[0].1, "passed");
    assert_eq!(c3[1].1, "failure");
    assert!(c3[1].2.as_deref().unwrap().contains("antennacheck"));

    // 5. Item 1: Omitted --decks and empty drc.Decks protobuf both fail clearly.
    let xml_no_cfg = ws.dir.join("no_cfg.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={only_own}"),
            "--entry=antenna".into(),
            format!("--report={only_own}"),
        ],
        None,
        Some(&xml_no_cfg),
    );
    assert_eq!(status, 1);
    let c_no_cfg = parse_xml_cases(&xml_no_cfg);
    assert_eq!((c_no_cfg[0].1, c_no_cfg[1].1), ("error", "error"));
    assert!(
        c_no_cfg[0]
            .2
            .as_deref()
            .unwrap()
            .contains("requires --decks")
    );

    let empty_cfg = ws.write_proto(
        "_main/empty_decks.binpb",
        &ConfiguredDecks {
            pdk: "toy".into(),
            ..Default::default()
        },
    );
    let xml_empty_cfg = ws.dir.join("empty_cfg.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={only_own}"),
            format!("--decks={empty_cfg}"),
            format!("--config={TOY_JUDGE}"),
            "--entry=antenna".into(),
            format!("--report={only_own}"),
            format!("--decks={empty_cfg}"),
            format!("--config={TOY_JUDGE}"),
        ],
        None,
        Some(&xml_empty_cfg),
    );
    assert_eq!(status, 1);
    let c_empty = parse_xml_cases(&xml_empty_cfg);
    assert_eq!((c_empty[0].1, c_empty[1].1), ("error", "error"));
    assert!(
        c_empty[0]
            .2
            .as_deref()
            .unwrap()
            .contains("no non-guideline decks")
    );
}

fn toy_single_deck_config(ws: &mut Workspace) -> String {
    ws.write_proto(
        "_main/toy_decks.binpb",
        &ConfiguredDecks {
            pdk: "toy".into(),
            decks: vec![ConfiguredDeck {
                id: "klayout_drc".into(),
                runner: Some(Runner::KlayoutDrc(Box::new(KlayoutDrc {
                    source: Some(KlayoutSource::Deck("toy/toy.drc".into())),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

#[test]
fn drc_works_without_a_judge_configuration() {
    // Finding 2: a DRC tool that names no judge configuration, of a PDK
    // whose list answers nothing but `drc` by it, must not fail generic DRC.
    let mut ws = Workspace::new("drc_no_judge");
    let manifest_rloc = ws.write_toy_pdk(0, &[], PackageGuidelines::default(), false);
    let decks_rloc = toy_single_deck_config(&mut ws);
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC)],
            ..Default::default()
        },
    );
    let report_rloc = ws.write_proto(
        "_main/drc.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            decks: vec![DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={report_rloc}"),
            format!("--decks={decks_rloc}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
}

#[test]
fn antenna_only_pdk_catches_drc_report_count_mismatch() {
    let mut ws = Workspace::new("drc_ant_only");
    let manifest_rloc = ws.write_toy_pdk(
        signoff_configs::KLAYOUT_DRC,
        &["ANT.1"],
        PackageGuidelines::default(),
        true,
    );
    let decks_rloc = toy_single_deck_config(&mut ws);
    let ant_only_list = ws.write_proto(
        "_main/ant_only_list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![tool_entry("antenna", CheckToolShape::CHECK_TOOL_SHAPE_DRC)],
            ..Default::default()
        },
    );
    let mismatched = ws.write_proto(
        "_main/mismatched.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            violations: 99,
            decks: vec![DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                violations: 0,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={ant_only_list}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=antenna".into(),
            format!("--report={mismatched}"),
            format!("--decks={decks_rloc}"),
            format!("--config={TOY_JUDGE}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1);
    assert!(stdout.contains("the report counts"));
}

#[test]
fn circuit_only_preserves_unimplemented_and_spec_held_skip_reasons() {
    let mut ws = Workspace::new("circuit_only_skip_reasons");
    // Match real PdkList entries (e.g. gf180mcuD): both unimplemented and
    // spec_held entries carry `circuit_mode = false`.
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                CheckEntry {
                    circuit_mode: false,
                    ..unimplemented_entry("latchup", "no tool yet")
                },
                CheckEntry {
                    circuit_mode: false,
                    ..spec_held_entry("resistor_size", Holds::RESISTOR_SIZE, "Manual §4.2")
                },
                CheckEntry {
                    circuit_mode: false,
                    ..tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC)
                },
            ],
            ..Default::default()
        },
    );

    let xml = ws.dir.join("circuit_skip_reasons.xml");
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:b".into(),
            "--circuit-only".into(),
        ],
        None,
        Some(&xml),
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
    let cases = parse_xml_cases(&xml);
    assert_eq!(cases.len(), 3);
    assert_eq!(
        cases[0],
        (
            "latchup".into(),
            "skipped",
            Some("unimplemented: no tool yet".into())
        )
    );
    assert_eq!(
        cases[1],
        (
            "resistor_size".into(),
            "skipped",
            Some("held by the block's spec (RESISTOR_SIZE; Manual §4.2)".into())
        )
    );
    assert_eq!(
        cases[2],
        (
            "drc".into(),
            "skipped",
            Some("requires a layout (circuit-only sign-off)".into())
        )
    );
    assert!(
        stdout.contains("latchup: skipped (unimplemented: no tool yet)"),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains(
            "resistor_size: skipped (held by the block's spec (RESISTOR_SIZE; Manual §4.2))"
        ),
        "stdout={stdout}"
    );
}

#[test]
fn split_drc_and_antenna_runs_catch_antenna_report_count_mismatch() {
    let mut ws = Workspace::new("split_drc_antenna_count");
    let manifest_rloc = ws.write_toy_pdk(
        signoff_configs::MAGIC_ANTENNA,
        &[],
        PackageGuidelines::default(),
        true,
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
    let drc_decks = toy_single_deck_config(&mut ws);
    let antenna_decks = ws.write_proto(
        "_main/antenna_decks.binpb",
        &ConfiguredDecks {
            pdk: "toy".into(),
            decks: vec![ConfiguredDeck {
                id: "magic_antenna".into(),
                runner: Some(Runner::MagicAntenna(Box::new(MagicAntenna {
                    style: "drc(full)".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let clean_drc = ws.write_proto(
        "_main/clean_drc.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            violations: 0,
            decks: vec![DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                violations: 0,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    // Separate antenna run claiming 99 violations while its deck reports none.
    let bad_antenna = ws.write_proto(
        "_main/bad_antenna.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            violations: 99,
            decks: vec![DrcDeck {
                kind: signoff_configs::MAGIC_ANTENNA.into(),
                deck: "antennacheck".into(),
                options: vec!["style=drc(full)".into()],
                violations: 0,
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    let split_argv = vec![
        format!("--pdk-list={list_rloc}"),
        "--block=//b:inv".into(),
        format!("--pdk-manifest={manifest_rloc}"),
        "--entry=drc".into(),
        format!("--report={clean_drc}"),
        format!("--decks={drc_decks}"),
        format!("--config={TOY_JUDGE}"),
        "--entry=antenna".into(),
        format!("--report={bad_antenna}"),
        format!("--decks={antenna_decks}"),
        format!("--config={TOY_JUDGE}"),
    ];

    // Unfiltered: clean `drc` passes, corrupt separate `antenna` fails.
    let xml = ws.dir.join("split.xml");
    let (status, stdout, _) = ws.run_judge(&split_argv, None, Some(&xml));
    assert_eq!(status, 1, "split antenna mismatch must fail:\n{stdout}");
    let cases = parse_xml_cases(&xml);
    assert_eq!((cases[0].0.as_str(), cases[0].1), ("drc", "passed"));
    assert_eq!((cases[1].0.as_str(), cases[1].1), ("antenna", "failure"));
    assert!(
        cases[1]
            .2
            .as_deref()
            .unwrap()
            .contains("the report counts 99 violation(s), but its decks' rules 0"),
        "unexpected antenna failure: {:?}",
        cases[1].2
    );

    // Filtered to `antenna` alone: still catches the count mismatch.
    let xml_filt = ws.dir.join("split_filt.xml");
    let (status_f, stdout_f, _) = ws.run_judge(&split_argv, Some("antenna"), Some(&xml_filt));
    assert_eq!(
        status_f, 1,
        "filtered antenna mismatch must fail:\n{stdout_f}"
    );
    let cf = parse_xml_cases(&xml_filt);
    assert_eq!((cf[0].0.as_str(), cf[0].1), ("drc", "skipped"));
    assert_eq!((cf[1].0.as_str(), cf[1].1), ("antenna", "failure"));
    assert!(
        cf[1]
            .2
            .as_deref()
            .unwrap()
            .contains("the report counts 99 violation(s), but its decks' rules 0")
    );
}

/// A run that answers `drc` and `antenna`, as the real PDKs' DRC tool does,
/// reports its count integrity failure once, on `drc`; a filter that selects
/// `antenna` alone reports it there.
#[test]
fn shared_drc_and_antenna_run_reports_its_count_mismatch_once() {
    let mut ws = Workspace::new("shared_drc_antenna_count");
    let manifest_rloc = ws.write_toy_pdk(
        signoff_configs::MAGIC_ANTENNA,
        &[],
        PackageGuidelines::default(),
        true,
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
    let drc_decks = toy_single_deck_config(&mut ws);
    let antenna_decks = ws.write_proto(
        "_main/antenna_decks.binpb",
        &ConfiguredDecks {
            pdk: "toy".into(),
            decks: vec![ConfiguredDeck {
                id: "magic_antenna".into(),
                runner: Some(Runner::MagicAntenna(Box::new(MagicAntenna {
                    style: "drc(full)".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    // One report of both decks, claiming 99 violations while they report none.
    let shared = ws.write_proto(
        "_main/shared_drc.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            violations: 99,
            decks: vec![
                DrcDeck {
                    kind: signoff_configs::KLAYOUT_DRC.into(),
                    deck: "toy.drc".into(),
                    violations: 0,
                    ..Default::default()
                },
                DrcDeck {
                    kind: signoff_configs::MAGIC_ANTENNA.into(),
                    deck: "antennacheck".into(),
                    options: vec!["style=drc(full)".into()],
                    violations: 0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let mut argv = vec![
        format!("--pdk-list={list_rloc}"),
        "--block=//b:inv".into(),
        format!("--pdk-manifest={manifest_rloc}"),
    ];
    for key in ["drc", "antenna"] {
        argv.push(format!("--entry={key}"));
        argv.push(format!("--report={shared}"));
        argv.push(format!("--decks={drc_decks}"));
        argv.push(format!("--config={TOY_JUDGE}"));
        argv.push(format!("--decks={antenna_decks}"));
        argv.push(format!("--config={TOY_JUDGE}"));
    }
    let mismatch = "the report counts 99 violation(s), but its decks' rules 0";

    let xml = ws.dir.join("shared.xml");
    let (status, stdout, _) = ws.run_judge(&argv, None, Some(&xml));
    assert_eq!(status, 1, "the shared run's mismatch must fail:\n{stdout}");
    let cases = parse_xml_cases(&xml);
    assert_eq!((cases[0].0.as_str(), cases[0].1), ("drc", "failure"));
    assert!(
        cases[0].2.as_deref().unwrap().contains(mismatch),
        "unexpected drc failure: {:?}",
        cases[0].2
    );
    assert_eq!(
        (cases[1].0.as_str(), cases[1].1),
        ("antenna", "passed"),
        "the mismatch is reported once, on drc:\n{stdout}"
    );

    let xml_filt = ws.dir.join("shared_filt.xml");
    let (status_f, stdout_f, _) = ws.run_judge(&argv, Some("antenna"), Some(&xml_filt));
    assert_eq!(
        status_f, 1,
        "filtered to antenna, it must fail:\n{stdout_f}"
    );
    let cf = parse_xml_cases(&xml_filt);
    assert_eq!((cf[0].0.as_str(), cf[0].1), ("drc", "skipped"));
    assert_eq!((cf[1].0.as_str(), cf[1].1), ("antenna", "failure"));
    assert!(cf[1].2.as_deref().unwrap().contains(mismatch));
}

#[test]
fn drc_fails_when_g13_needs_signoff_report_and_none_provided() {
    let mut ws = Workspace::new("drc_missing_g13_signoff");
    let decks_rloc = toy_single_deck_config(&mut ws);
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC)],
            ..Default::default()
        },
    );
    let clean_drc = ws.write_proto(
        "_main/drc.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            decks: vec![DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let clean_signoff = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            ..Default::default()
        },
    );
    let g13_decline = ws.write_proto(
        "_main/g13_decline.binpb",
        &GuidelineDeclines {
            declines: vec![ExtractedGuideline {
                guideline: "G13".into(),
                why: "stale G13 decline".into(),
                outputs: vec![GuidelineOutput {
                    name: Some("G13_m1".into()),
                    count: Some(99),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    // 1. Block declines G13 on a PDK with no relaxed-width rules, and no
    //    `--signoff-report` is supplied -> must FAIL (not silently pass).
    let plain_manifest = ws.write_toy_pdk(0, &[], PackageGuidelines::default(), true);
    let xml1 = ws.dir.join("g13_decline_no_report.xml");
    let (s1, out1, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={plain_manifest}"),
            "--entry=drc".into(),
            format!("--report={clean_drc}"),
            format!("--decks={decks_rloc}"),
            format!("--config={TOY_JUDGE}"),
            format!("--listed-guidelines={g13_decline}"),
        ],
        None,
        Some(&xml1),
    );
    assert_eq!(
        s1, 1,
        "G13 decline without sign-off report must fail:\n{out1}"
    );
    let c1 = parse_xml_cases(&xml1);
    assert_eq!((c1[0].0.as_str(), c1[0].1), ("drc", "failure"));
    assert!(
        c1[0]
            .2
            .as_deref()
            .unwrap()
            .contains("G13: the geometric sign-off it needs has no report"),
        "unexpected message: {:?}",
        c1[0].2
    );

    // 2. PDK configures G13 relaxed dimensions (`relaxed_line_width_percent`),
    //    even with no G13 decline, and no `--signoff-report` is supplied -> must FAIL.
    let g13_desc = ws.write_proto(
        "_main/pdks/toy_g13/toy.binpb",
        &Pdk {
            name: "toy".into(),
            layout: MessageField::some(LayoutRules {
                relaxed_line_width_percent: Some(10),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let g13_judge = ws.write_proto(
        "_main/pdks/toy_g13/drc_tool_judge.binpb",
        &DrcJudgeConfig {
            package_guidelines: MessageField::some(PackageGuidelines {
                relaxed_widths: vec!["DFM.2".into()],
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let g13_manifest = ws.write_proto(
        "_main/pdks/toy_g13/toy_manifest.binpb",
        &PdkManifest {
            name: "toy".into(),
            path_kind: PathKind::RLOCATION_PATH.into(),
            descriptor: g13_desc,
            ..Default::default()
        },
    );

    let xml2 = ws.dir.join("g13_pdk_no_report.xml");
    let (s2, out2, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={g13_manifest}"),
            "--entry=drc".into(),
            format!("--report={clean_drc}"),
            format!("--decks={decks_rloc}"),
            format!("--config={g13_judge}"),
        ],
        None,
        Some(&xml2),
    );
    assert_eq!(
        s2, 1,
        "G13-enabled PDK without sign-off report must fail:\n{out2}"
    );
    let c2 = parse_xml_cases(&xml2);
    assert_eq!((c2[0].0.as_str(), c2[0].1), ("drc", "failure"));
    assert!(
        c2[0]
            .2
            .as_deref()
            .unwrap()
            .contains("G13: the geometric sign-off it needs has no report"),
        "unexpected message: {:?}",
        c2[0].2
    );

    // Providing a clean `--signoff-report` lets the G13-enabled PDK pass.
    let (s3, out3, err3) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={g13_manifest}"),
            "--entry=drc".into(),
            format!("--report={clean_drc}"),
            format!("--decks={decks_rloc}"),
            format!("--config={g13_judge}"),
            format!("--signoff-report={clean_signoff}"),
        ],
        None,
        None,
    );
    assert_eq!(
        s3, 0,
        "with clean sign-off report must pass:\n{out3}\n{err3}"
    );
}

#[test]
fn pdk_mismatch_across_list_manifest_config_and_reports_fails() {
    let mut ws = Workspace::new("pdk_mismatch");
    let toy_manifest = ws.write_toy_pdk(0, &[], PackageGuidelines::default(), true);
    let toy_decks = toy_single_deck_config(&mut ws);
    let other_list = ws.write_proto(
        "_main/other_list.binpb",
        &PdkList {
            name: "other_pdk".into(),
            checks: vec![
                tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC),
                tool_entry("well_bias", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("voltages", CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK),
            ],
            ..Default::default()
        },
    );
    let toy_drc = ws.write_proto(
        "_main/toy_drc.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            decks: vec![DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let toy_signoff = ws.write_proto(
        "_main/toy_signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            checked: vec!["well_bias".into()],
            ..Default::default()
        },
    );
    let toy_volts = ws.write_proto(
        "_main/toy_volts.binpb",
        &VoltagesReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state nom".into()],
            ..Default::default()
        },
    );

    // 1. Global manifest mismatch fails immediately with PDK mismatch.
    let (status, _, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={other_list}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={toy_manifest}"),
            "--entry=drc".into(),
            format!("--report={toy_drc}"),
            format!("--decks={toy_decks}"),
            format!("--config={TOY_JUDGE}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1);
    assert!(stderr.contains("PDK mismatch"), "stderr={stderr}");

    // 2. Without global manifest, sign-off and pool reports from `toy` fail under `other_pdk`.
    let xml = ws.dir.join("mismatch_reports.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={other_list}"),
            "--block=//b:inv".into(),
            "--entry=well_bias".into(),
            format!("--report={toy_signoff}"),
            "--entry=voltages".into(),
            format!("--report={toy_volts}"),
        ],
        Some("well_bias,voltages"),
        Some(&xml),
    );
    assert_eq!(status, 1);
    let cases = parse_xml_cases(&xml);
    assert_eq!((cases[1].0.as_str(), cases[1].1), ("well_bias", "error"));
    let wb_msg = cases[1].2.as_deref().unwrap();
    assert!(
        wb_msg.starts_with("well_bias: ") && wb_msg.contains("PDK mismatch"),
        "expected entry key and PDK mismatch in <error message>, got {wb_msg:?}"
    );
    assert_eq!((cases[2].0.as_str(), cases[2].1), ("voltages", "error"));
    let v_msg = cases[2].2.as_deref().unwrap();
    assert!(
        v_msg.starts_with("voltages: ") && v_msg.contains("PDK mismatch"),
        "expected entry key and PDK mismatch in <error message>, got {v_msg:?}"
    );
    let raw_xml = std::fs::read_to_string(&xml).unwrap();
    assert!(
        raw_xml.contains("ValueError: well_bias: PDK mismatch"),
        "expected entry key in <error> details:\n{raw_xml}"
    );
    assert!(
        raw_xml.contains("ValueError: voltages: PDK mismatch"),
        "expected entry key in <error> details:\n{raw_xml}"
    );
    assert!(
        !raw_xml.contains("well_bias: well_bias:"),
        "entry key must not be duplicated:\n{raw_xml}"
    );
}

// =========================================================================
// 4. Sign-off split by hazard & scoped estimate ownership (Finding 4)
// =========================================================================

#[test]
fn signoff_split_unreported_and_scoped_estimate_ownership() {
    let mut ws = Workspace::new("signoff_split");
    let manifest_rloc = ws.write_toy_pdk(0, &[], PackageGuidelines::default(), true);
    let decks_rloc = toy_single_deck_config(&mut ws);
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC),
                tool_entry("well_bias", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("contact_coverage", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("tap_contacts", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
            ],
            ..Default::default()
        },
    );
    let drc_rloc = ws.write_proto(
        "_main/drc.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            decks: vec![DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "toy.drc".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let signoff_rloc = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            checked: vec!["well_bias".into(), "contact_coverage".into()],
            unchecked: vec![UncheckedHazard {
                hazard: "tap_contacts".into(),
                reason: "not run".into(),
                ..Default::default()
            }],
            findings: vec![SignoffFinding {
                hazard: "contact_coverage".into(),
                item: "m1/m2".into(),
                value: 2.0,
                limit: 1.0,
                ratio: 2.0,
                unit: "A".into(),
                estimate: "est_contact".into(),
                ..Default::default()
            }],
            estimated: vec![EstimatedFigure {
                hazard: "contact_coverage".into(),
                estimate: "est_contact".into(),
                held: 1,
                ..Default::default()
            }],
            errors: vec![SignoffError {
                hazard: "well_bias".into(),
                reason: "floating well".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    // Shared sign-off estimates file: declines `est_contact` (active on
    // contact_coverage) AND `est_stale` (owned by contact_coverage, not in report).
    let est_rloc = ws.write_proto(
        "_main/est.binpb",
        &EstimateReasons {
            declined: vec![
                ExtractedEstimateDecline {
                    estimate: "est_contact".into(),
                    why: "declined".into(),
                    ..Default::default()
                },
                ExtractedEstimateDecline {
                    estimate: "est_stale".into(),
                    why: "stale".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );

    let xml = ws.dir.join("signoff.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={drc_rloc}"),
            format!("--decks={decks_rloc}"),
            format!("--config={TOY_JUDGE}"),
            "--entry=well_bias".into(),
            format!("--report={signoff_rloc}"),
            format!("--estimates=toy|{est_rloc}"),
            "--entry=contact_coverage".into(),
            format!("--report={signoff_rloc}"),
            format!("--estimates=toy|{est_rloc}"),
            "--owns-estimate=est_stale".into(),
            "--entry=tap_contacts".into(),
            format!("--report={signoff_rloc}"),
        ],
        None,
        Some(&xml),
    );
    assert_eq!(status, 1);
    let cases = parse_xml_cases(&xml);
    // Strict 1:1 with PdkList.checks (no synthetic "estimates" case).
    assert_eq!(cases.len(), 4);
    // Clean DRC MUST pass (never mislabeled with stale estimate).
    assert_eq!((cases[0].0.as_str(), cases[0].1), ("drc", "passed"));
    // well_bias fails ONLY on its own SignoffError, not est_stale.
    assert_eq!((cases[1].0.as_str(), cases[1].1), ("well_bias", "failure"));
    assert!(cases[1].2.as_deref().unwrap().contains("floating well"));
    assert!(!cases[1].2.as_deref().unwrap().contains("est_stale"));
    // contact_coverage owns est_stale -> fails on est_stale.
    assert_eq!(
        (cases[2].0.as_str(), cases[2].1),
        ("contact_coverage", "failure")
    );
    assert!(cases[2].2.as_deref().unwrap().contains("est_stale"));
    // tap_contacts was unchecked in report but listed as Tool -> fails as unreported.
    assert_eq!(
        (cases[3].0.as_str(), cases[3].1),
        ("tap_contacts", "failure")
    );
    assert!(cases[3].2.as_deref().unwrap().contains("unchecked"));

    // Passing --estimates to a DRC entry raises ValueError on that entry.
    let xml2 = ws.dir.join("drc_est.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=drc".into(),
            format!("--report={drc_rloc}"),
            format!("--decks={decks_rloc}"),
            format!("--config={TOY_JUDGE}"),
            format!("--estimates=toy|{est_rloc}"),
        ],
        Some("drc"),
        Some(&xml2),
    );
    assert_eq!(status, 1);
    let c2 = parse_xml_cases(&xml2);
    assert_eq!((c2[0].0.as_str(), c2[0].1), ("drc", "error"));

    // Item 3: Unowned stale estimate in a shared --estimates file is refused
    // identically whether unfiltered or filtered (never misattributed to an
    // unrelated entry like tap_distance), whereas explicit --owns-estimate
    // routes strictly to its owner regardless of filter or list order.
    let clean_signoff = ws.write_proto(
        "_main/clean_signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            checked: vec!["tap_distance".into(), "contact_coverage".into()],
            ..Default::default()
        },
    );
    let stale_only = ws.write_proto(
        "_main/stale_only.binpb",
        &EstimateReasons {
            declined: vec![ExtractedEstimateDecline {
                estimate: "estimated_contact_coverage".into(),
                why: "stale".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let two_list = ws.write_proto(
        "_main/two_list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                tool_entry("tap_distance", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("contact_coverage", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
            ],
            ..Default::default()
        },
    );

    // Without --owns-estimate on a shared file: refused unfiltered AND filtered.
    let unowned_args = vec![
        format!("--pdk-list={two_list}"),
        "--block=//b:inv".into(),
        format!("--pdk-manifest={manifest_rloc}"),
        "--entry=tap_distance".into(),
        format!("--report={clean_signoff}"),
        format!("--estimates=toy|{stale_only}"),
        "--entry=contact_coverage".into(),
        format!("--report={clean_signoff}"),
        format!("--estimates=toy|{stale_only}"),
    ];
    for (tag, filt) in [
        ("unfiltered", None),
        ("filt_cc", Some("contact_coverage")),
        ("filt_td", Some("tap_distance")),
    ] {
        let xml_u = ws.dir.join(format!("unowned_{tag}.xml"));
        let (s, _, _) = ws.run_judge(&unowned_args, filt, Some(&xml_u));
        assert_eq!(s, 1, "unowned {tag} must fail");
        let cu = parse_xml_cases(&xml_u);
        assert!(
            cu.iter().any(|(_, k, m)| *k == "error"
                && m.as_deref()
                    .is_some_and(|s| s.contains("no --owns-estimate owner"))),
            "expected unowned ValueError for {tag}, got {cu:?}"
        );
    }

    // With --owns-estimate=estimated_contact_coverage on contact_coverage:
    // tap_distance passes and contact_coverage fails with stale estimate,
    // both unfiltered and filtered.
    let owned_args = vec![
        format!("--pdk-list={two_list}"),
        "--block=//b:inv".into(),
        format!("--pdk-manifest={manifest_rloc}"),
        "--entry=tap_distance".into(),
        format!("--report={clean_signoff}"),
        format!("--estimates=toy|{stale_only}"),
        "--entry=contact_coverage".into(),
        format!("--report={clean_signoff}"),
        format!("--estimates=toy|{stale_only}"),
        "--owns-estimate=estimated_contact_coverage".into(),
    ];
    let xml_all = ws.dir.join("owned_all.xml");
    let (s, _, _) = ws.run_judge(&owned_args, None, Some(&xml_all));
    assert_eq!(s, 1);
    let ca = parse_xml_cases(&xml_all);
    assert_eq!((ca[0].0.as_str(), ca[0].1), ("tap_distance", "passed"));
    assert_eq!((ca[1].0.as_str(), ca[1].1), ("contact_coverage", "failure"));
    assert!(
        ca[1]
            .2
            .as_deref()
            .unwrap()
            .contains("estimated_contact_coverage")
    );

    let xml_cc = ws.dir.join("owned_cc.xml");
    let (s, _, _) = ws.run_judge(&owned_args, Some("contact_coverage"), Some(&xml_cc));
    assert_eq!(s, 1);
    let ccc = parse_xml_cases(&xml_cc);
    assert_eq!((ccc[0].0.as_str(), ccc[0].1), ("tap_distance", "skipped"));
    assert_eq!(
        (ccc[1].0.as_str(), ccc[1].1),
        ("contact_coverage", "failure")
    );

    let xml_td = ws.dir.join("owned_td.xml");
    let (s, _, _) = ws.run_judge(&owned_args, Some("tap_distance"), Some(&xml_td));
    assert_eq!(s, 0);
    let ctd = parse_xml_cases(&xml_td);
    assert_eq!((ctd[0].0.as_str(), ctd[0].1), ("tap_distance", "passed"));
    assert_eq!(
        (ctd[1].0.as_str(), ctd[1].1),
        ("contact_coverage", "skipped")
    );
}

/// A sign-off entry's failure names the part of the exceptions file that
/// the list gives each item, as the exceptions' validation reads it: a
/// guideline's check's item in `guideline_declines`, and an item that the
/// list gives a rule's basis (`item_basis`) in `known_violations`, also where
/// the tool's configuration doesn't state a guideline.
#[test]
fn signoff_failure_names_each_item_s_part_by_the_list() {
    let mut ws = Workspace::new("signoff_item_basis");
    let manifest_rloc = ws.write_toy_pdk(0, &[], PackageGuidelines::default(), true);
    let mut well_bias = tool_entry("well_bias", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF);
    well_bias.basis = CheckBasis::CHECK_BASIS_GUIDELINE.into();
    well_bias
        .item_basis
        .insert("M5".into(), CheckBasis::CHECK_BASIS_RULE.into());
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![well_bias],
            ..Default::default()
        },
    );
    let breaks = |item: &str| SignoffFinding {
        hazard: "well_bias".into(),
        item: item.into(),
        ..Default::default()
    };
    let signoff_rloc = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            checked: vec!["well_bias".into()],
            findings: vec![breaks("M4"), breaks("M5")],
            ..Default::default()
        },
    );
    // The tool's configuration states no guideline of the hazard, which the
    // list's basis overrules.
    let config_rloc = ws.write_proto(
        "_main/pdks/toy/signoff_tool_config.binpb",
        &SignoffToolConfig {
            well_bias: MessageField::some(WellBias {
                source: "toy's rules".into(),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            format!("--pdk-manifest={manifest_rloc}"),
            "--entry=well_bias".into(),
            format!("--report={signoff_rloc}"),
            format!("--config={config_rloc}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "{stdout}");
    assert!(
        stdout.contains(
            "well_bias: M4: breaks the rule, which guideline_declines doesn't list on toy"
        ),
        "{stdout}"
    );
    assert!(
        stdout
            .contains("well_bias: M5: breaks the rule, which known_violations doesn't list on toy"),
        "{stdout}"
    );
    // The entry to paste declines the guideline's item alone.
    assert_eq!(
        entries_to_paste(&stdout),
        [
            "guideline_decline { check: \"well_bias\" pdk: \"toy\" target: \"<target>\" why: \
             \"<why>\" item { name: \"M4\" } }"
        ],
        "{stdout}"
    );
}

/// The class that each errored case of the JUnit XML at `path` names, its
/// `<error>` element's `type`, by the case's name, in order.
fn xml_error_types(path: &Path) -> Vec<(String, String)> {
    let xml = std::fs::read_to_string(path).unwrap();
    let doc = roxmltree::Document::parse(&xml).expect("valid JUnit XML");
    doc.descendants()
        .filter(|node| node.has_tag_name("testcase"))
        .filter_map(|case| {
            let error = case.children().find(|n| n.has_tag_name("error"))?;
            Some((
                case.attribute("name").unwrap().to_owned(),
                error.attribute("type").unwrap_or_default().to_owned(),
            ))
        })
        .collect()
}

/// What a sign-off entry's target takes of Ledare's estimates is applied
/// after the report is written to the outputs as the action wrote it: a
/// declined estimate drops its hazard's findings, so a finding over its
/// figure fails nothing, and its estimate is printed with the decline; an
/// estimate that the target gives its own figure for holds its findings to
/// that figure, printed in the unit of the estimate's findings; and an own
/// figure of nought raises `apply_taken`'s ZeroDivisionError, an error of the
/// entry, the report written before it with the action's limit and ratio.
#[test]
fn signoff_takes_estimates_after_writing_the_report() {
    let mut ws = Workspace::new("signoff_taken");
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![tool_entry(
                "tap_distance",
                CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF,
            )],
            ..Default::default()
        },
    );
    // A finding of the tap distance over its figure, which the estimate `e`
    // that the check held gives.
    let report_rloc = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "cell".into(),
            pdk: "toy".into(),
            checked: vec!["tap_distance".into()],
            findings: vec![SignoffFinding {
                hazard: "tap_distance".into(),
                item: "M1".into(),
                value: 7.0,
                limit: 6.0,
                ratio: 7.0 / 6.0,
                unit: "um".into(),
                estimate: "e".into(),
                ..Default::default()
            }],
            estimated: vec![EstimatedFigure {
                hazard: "tap_distance".into(),
                figure: "6 um".into(),
                estimate: "e".into(),
                held: 1,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let reasons = |ws: &mut Workspace, name: &str, reasons: EstimateReasons| {
        ws.write_proto(&format!("_main/{name}.binpb"), &reasons)
    };
    let declined = reasons(
        &mut ws,
        "declined",
        EstimateReasons {
            declined: vec![ExtractedEstimateDecline {
                estimate: "e".into(),
                why: "the block's".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let overridden = |ws: &mut Workspace, name: &str, value: f64| {
        reasons(
            ws,
            name,
            EstimateReasons {
                overridden: vec![ExtractedEstimateOverride {
                    estimate: "e".into(),
                    why: "ours".into(),
                    figures: vec![ExtractedEstimateFigure {
                        value,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
        )
    };
    let own = overridden(&mut ws, "own", 8.0);
    let nought = overridden(&mut ws, "nought", 0.0);
    let run = |ws: &Workspace, estimates: Option<&str>| {
        let mut argv = vec![
            format!("--pdk-list={list_rloc}"),
            "--block=//b:cell".into(),
            "--entry=tap_distance".into(),
            format!("--report={report_rloc}"),
        ];
        argv.extend(estimates.map(|rloc| format!("--estimates=toy|{rloc}")));
        let xml = ws.dir.join("taken.xml");
        let (status, stdout, _) = ws.run_judge(&argv, None, Some(&xml));
        let written = std::fs::read_to_string(ws.dir.join("outputs/signoff_report.txtpb"))
            .unwrap_or_else(|e| panic!("the report written: {e}\n{stdout}"));
        (
            status,
            stdout,
            parse_xml_cases(&xml),
            xml_error_types(&xml),
            written,
        )
    };

    // Not declined, the finding fails.
    let (status, stdout, _, _, _) = run(&ws, None);
    assert_eq!(status, 1, "{stdout}");

    let (status, stdout, _, _, written) = run(&ws, Some(&declined));
    assert_eq!(status, 0, "{stdout}");
    assert!(
        stdout
            .lines()
            .any(|line| line == "  tap_distance: declined"),
        "{stdout}"
    );
    assert!(stdout.contains("; declined: the block's"), "{stdout}");
    assert!(written.contains("item: \"M1\""), "{written}");

    let (status, stdout, _, _, _) = run(&ws, Some(&own));
    assert_eq!(status, 0, "{stdout}");
    assert!(stdout.contains("; its own figure, 8 um: ours"), "{stdout}");

    let (status, stdout, cases, types, written) = run(&ws, Some(&nought));
    assert_eq!(status, 1, "{stdout}");
    assert!(
        matches!(&cases[..], [(name, "error", Some(message))]
            if name == "tap_distance" && message.contains("float division by zero")),
        "{cases:?}\n{stdout}"
    );
    assert_eq!(
        types,
        [("tap_distance".to_owned(), "ZeroDivisionError".to_owned())],
        "{stdout}"
    );
    assert!(written.contains("limit: 6"), "{written}");
    assert!(
        written.contains(&format!("ratio: {}", 7.0_f64 / 6.0)),
        "{written}"
    );
}

/// A problem's kind is the judge's own result's, given where the judge
/// builds it, not read from its words: in the judge's result of one run, a
/// counted finding whose item holds the words of a stated cut's pin is a
/// count's pin; and the target's stale listing and its listing of an item of
/// a check that it opted out of are a stale listing and an unmeasured item,
/// though their words are the same.
#[test]
fn a_problem_s_kind_is_given_where_it_is_built() {
    use answers_reading::ProblemKind;

    let mut ws = Workspace::new("problem_kinds");
    let mut opted = tool_entry("well_bias", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF);
    opted.opt_out = true;
    let list = PdkList {
        name: "toy".into(),
        checks: vec![
            tool_entry(
                "u_shaped_diffusion",
                CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF,
            ),
            tool_entry("tap_distance", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
            opted,
        ],
        ..Default::default()
    };
    let list_rloc = ws.write_proto("_main/list.binpb", &list);
    let item = "n has 2 stated single cuts, not the 1";
    let report_rloc = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            checked: vec!["u_shaped_diffusion".into(), "tap_distance".into()],
            findings: vec![SignoffFinding {
                hazard: "u_shaped_diffusion".into(),
                item: item.into(),
                value: 2.0,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let pinned = ws.write_proto(
        "_main/u_shaped_diffusion.binpb",
        &check_exceptions("u_shaped_diffusion", &[(item, "why", Some(1.0))], None),
    );
    let stale = ws.write_proto(
        "_main/tap_distance.binpb",
        &check_exceptions(
            "tap_distance",
            &[(
                "M9 on toy, which the check doesn't measure on toy: x",
                "why",
                None,
            )],
            None,
        ),
    );
    let unmeasured = ws.write_proto(
        "_main/well_bias.binpb",
        &check_exceptions(
            "well_bias",
            &[("tap_distance's M9 on toy", "why", None)],
            Some("x on toy, which doesn't fall short, or is nothing that the check measures: remove it"),
        ),
    );
    let mut argv = vec![format!("--pdk-list={list_rloc}"), "--block=//b:inv".into()];
    for (key, listed) in [
        ("u_shaped_diffusion", &pinned),
        ("tap_distance", &stale),
        ("well_bias", &unmeasured),
    ] {
        argv.push(format!("--entry={key}"));
        argv.push(format!("--report={report_rloc}"));
        argv.push(format!("--listed={key}|{listed}"));
    }
    let suite = ws.suite(&list, &argv);
    let problems = |key: &str| -> Vec<answers_reading::Problem> {
        match suite
            .cases
            .iter()
            .find(|c| c.name == key)
            .map(|c| &c.outcome)
        {
            Some(CaseOutcome::Failed { signoff, .. }) => signoff.clone(),
            other => panic!("{key}: {other:?}"),
        }
    };
    let [count] = &problems("u_shaped_diffusion")[..] else {
        panic!("{:?}", problems("u_shaped_diffusion"));
    };
    assert_eq!(count.kind, ProblemKind::CountPin, "{}", count.text);
    assert!(
        count.text.contains(" stated single cuts, not the "),
        "{}",
        count.text
    );
    let [stale] = &problems("tap_distance")[..] else {
        panic!("{:?}", problems("tap_distance"));
    };
    let [unmeasured] = &problems("well_bias")[..] else {
        panic!("{:?}", problems("well_bias"));
    };
    assert_eq!(stale.text, unmeasured.text);
    assert_eq!(
        (stale.kind, unmeasured.kind),
        (ProblemKind::StaleListing, ProblemKind::Unmeasured)
    );
}

/// A real PDK's list bytes and message, read from the test's runfiles before a
/// run replaces their manifest.
fn pdk_list_from_env(var: &str, expected_pdk: &str) -> (Vec<u8>, PdkList) {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = std::env::var(var).unwrap_or_else(|_| panic!("missing {var}"));
    let path = runfiles
        .rlocation(&rlocation)
        .unwrap_or_else(|| panic!("runfile {rlocation} not found"));
    let bytes = std::fs::read(&path).unwrap();
    let list = PdkList::decode_from_slice(&bytes).unwrap();
    assert_eq!(list.name, expected_pdk);
    (bytes, list)
}

/// The real gf180mcuD list's bytes and its message, read from the test's
/// runfiles before a run of the judge replaces their manifest.
fn gf180mcud_list() -> (Vec<u8>, PdkList) {
    pdk_list_from_env("GF180MCUD_LIST", "gf180mcuD")
}

/// The real sky130A list's bytes and its message.
fn sky130a_list() -> (Vec<u8>, PdkList) {
    pdk_list_from_env("SKY130A_LIST", "sky130A")
}

/// The entries to paste that a run of the judge printed, each from
/// `guideline_decline {` to the end of its problem's line.
fn entries_to_paste(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter_map(|line| line.find("guideline_decline { ").map(|at| &line[at..]))
        .collect()
}

/// A failing sign-off entry's entry to paste is one that the exceptions'
/// validation accepts on gf180mcuD's real list, whose extraction the judge
/// then passes: of a check that holds a figure (the tap contacts), with
/// each ratio rounded up; of a guideline without one (the well bias), with
/// no bound; and of a counted check (the U-shaped diffusion), with its
/// exact count.
#[test]
fn signoff_entry_to_paste_is_valid_and_accepted() {
    use ledare_exceptions::{PdkChecks, TargetSpec, ValidationContext};
    use std::collections::{BTreeMap, BTreeSet};

    const CHECKS: [&str; 3] = ["tap_contacts", "well_bias", "u_shaped_diffusion"];
    let (bytes, list) = gf180mcud_list();
    let mut ws = Workspace::new("signoff_entry_to_paste");
    let list_rloc = ws.write_bytes("_main/list.binpb", &bytes);
    let found = |hazard: &str, item: &str, value: f64, limit: f64, ratio: f64| SignoffFinding {
        hazard: hazard.into(),
        item: item.into(),
        value,
        limit,
        ratio,
        ..Default::default()
    };
    let signoff_rloc = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "gf180mcuD".into(),
            checked: CHECKS.iter().map(|c| (*c).into()).collect(),
            findings: vec![
                found("tap_contacts", "n-well of MP", 30.4, 40.0, 1.315),
                found("tap_contacts", "substrate", 50.0, 60.0, 1.2000000000000002),
                found("well_bias", "M4", 0.0, 0.0, 0.0),
                found("well_bias", "X1/M5", 0.0, 0.0, 0.0),
                found("u_shaped_diffusion", "M7+MD7", 2.0, 0.0, 0.0),
            ],
            ..Default::default()
        },
    );
    let run = |ws: &Workspace, listed: &[(&str, String)]| {
        let mut argv = vec![format!("--pdk-list={list_rloc}"), "--block=//b:inv".into()];
        for check in CHECKS {
            argv.push(format!("--entry={check}"));
            argv.push(format!("--report={signoff_rloc}"));
            if let Some((_, rloc)) = listed.iter().find(|(c, _)| *c == check) {
                argv.push(format!("--listed={check}|{rloc}"));
            }
        }
        ws.run_judge(&argv, Some(CHECKS.join(",").as_str()), None)
    };

    let (status, stdout, _) = run(&ws, &[]);
    assert_eq!(status, 1, "{stdout}");
    // In the list's order of the checks.
    let pasted = entries_to_paste(&stdout);
    assert_eq!(
        pasted,
        [
            "guideline_decline { check: \"well_bias\" pdk: \"gf180mcuD\" target: \"<target>\" \
             why: \"<why>\" item { name: \"M4\" } item { name: \"X1/M5\" } }",
            "guideline_decline { check: \"tap_contacts\" pdk: \"gf180mcuD\" target: \
             \"<target>\" why: \"<why>\" item { name: \"n-well of MP\" at_most: 1.32 } item { \
             name: \"substrate\" at_most: 1.21 } }",
            "guideline_decline { check: \"u_shaped_diffusion\" pdk: \"gf180mcuD\" target: \
             \"<target>\" why: \"<why>\" item { name: \"M7+MD7\" at_most: 2 } }",
        ],
        "{stdout}"
    );

    // The file that a block's author makes of them, its target and its
    // reason in place of theirs, validated as its extraction validates it.
    let text = std::iter::once("target: \"t\"".to_string())
        .chain(pasted.iter().map(|entry| {
            entry
                .replace("\"<target>\"", "\"t\"")
                .replace("\"<why>\"", "\"a test of the entry to paste\"")
        }))
        .collect::<Vec<_>>()
        .join("\n");
    let pdk_checks = BTreeMap::from([(
        "gf180mcuD".to_string(),
        PdkChecks::from_pdk_list(&list).expect("gf180mcuD's checks"),
    )]);
    let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(["gf180mcuD"]))]);
    let known_pdks = BTreeSet::from(["gf180mcuD".to_string()]);
    let ctx = ValidationContext {
        source: "pasted_exceptions.txtpb",
        target: "t",
        readers: &readers,
        pdk_checks: &pdk_checks,
        known_pdks: Some(&known_pdks),
        unfinished_pdks: &BTreeSet::new(),
        item_checks: None,
        estimates: None,
    };
    let extracted = ledare_exceptions::parse_and_extract(&text, &ctx)
        .unwrap_or_else(|refused| panic!("{text}\n{refused}"));

    // The judge passes each check with its extraction.
    let listed: Vec<(&str, String)> = CHECKS
        .iter()
        .map(|check| {
            let file = &extracted.checks[&("gf180mcuD".to_string(), (*check).to_string())];
            (
                *check,
                ws.write_proto(&format!("_main/{check}_exceptions.binpb"), file),
            )
        })
        .collect();
    let (status, stdout, _) = run(&ws, &listed);
    assert_eq!(status, 0, "{stdout}");
    assert!(entries_to_paste(&stdout).is_empty(), "{stdout}");
}

#[test]
fn signoff_refuses_doubly_claimed_report_estimate() {
    let mut ws = Workspace::new("doubly_claimed_report_estimate");
    let manifest_rloc = ws.write_toy_pdk(
        signoff_configs::KLAYOUT_DRC,
        &[],
        PackageGuidelines::default(),
        true,
    );
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                tool_entry("well_bias", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("tap_contacts", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
            ],
            ..Default::default()
        },
    );
    // Malformed report attributing the same shared estimate to both `well_bias`
    // and `tap_contacts`.
    let report_rloc = ws.write_proto(
        "_main/doubly_claimed.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            checked: vec!["well_bias".into(), "tap_contacts".into()],
            estimated: vec![
                EstimatedFigure {
                    hazard: "well_bias".into(),
                    estimate: "est_shared".into(),
                    phrase: "well bias".into(),
                    held: 1,
                    ..Default::default()
                },
                EstimatedFigure {
                    hazard: "tap_contacts".into(),
                    estimate: "est_shared".into(),
                    phrase: "tap contacts".into(),
                    held: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let est_rloc = ws.write_proto(
        "_main/est_shared.binpb",
        &EstimateReasons {
            declined: vec![ExtractedEstimateDecline {
                estimate: "est_shared".into(),
                why: "declined for test".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let argv = vec![
        format!("--pdk-list={list_rloc}"),
        "--block=//b:inv".into(),
        format!("--pdk-manifest={manifest_rloc}"),
        "--entry=well_bias".into(),
        format!("--report={report_rloc}"),
        format!("--estimates=toy|{est_rloc}"),
        "--entry=tap_contacts".into(),
        format!("--report={report_rloc}"),
        format!("--estimates=toy|{est_rloc}"),
    ];

    for (tag, filt) in [
        ("unfiltered", None),
        ("well_bias", Some("well_bias")),
        ("tap_contacts", Some("tap_contacts")),
    ] {
        let xml = ws.dir.join(format!("doubly_claimed_{tag}.xml"));
        let (status, _, _) = ws.run_judge(&argv, filt, Some(&xml));
        assert_eq!(status, 1, "doubly claimed estimate must fail ({tag})");
        let cases = parse_xml_cases(&xml);
        assert!(
            cases.iter().any(|(_, kind, msg)| *kind == "error"
                && msg.as_deref().is_some_and(|m| m.contains("est_shared")
                    && m.contains("well_bias")
                    && m.contains("tap_contacts"))),
            "expected conflicting-owner ValueError ({tag}), got {cases:?}"
        );
    }
}

// =========================================================================
// 5. Pool checks: all 9 families, Finding 3 (missing report + opt-out),
//    Finding 6 (inherited opt-out on 0-resistor block), --listed-child
// =========================================================================

#[test]
fn pool_checks_dispatch_opt_outs_missing_report_and_children() {
    let mut ws = Workspace::new("pool_checks");

    // 1. Missing pool report WITH unchecked_why MUST FAIL (Finding 3).
    let list_missing = ws.write_proto(
        "_main/list_missing.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![CheckEntry {
                opt_out: true,
                ..tool_entry(
                    "electromigration",
                    CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
                )
            }],
            ..Default::default()
        },
    );
    let opt_out = ws.write_proto(
        "_main/opt_out.binpb",
        &check_exceptions("electromigration", &[], Some("passive block")),
    );
    let xml1 = ws.dir.join("missing_opt_out.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_missing}"),
            "--block=//b:b".into(),
            "--entry=electromigration".into(),
            format!("--listed=electromigration|{opt_out}"),
        ],
        None,
        Some(&xml1),
    );
    assert_eq!(status, 1);
    let c1 = parse_xml_cases(&xml1);
    assert_eq!(c1[0].1, "failure");
    assert!(
        c1[0]
            .2
            .as_deref()
            .unwrap()
            .contains("no report was provided")
    );

    // 2. Inherited opt-out on a block with 0 resistors MUST be Skipped (Finding 6),
    //    NOT Passed; and invalid opt-out with declared hooks MUST FAIL.
    let list_res = ws.write_proto(
        "_main/list_res.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                CheckEntry {
                    opt_out_follows: "electromigration".into(),
                    ..tool_entry(
                        "resistor_currents",
                        CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
                    )
                },
                CheckEntry {
                    opt_out_follows: "electromigration".into(),
                    ..tool_entry("voltages", CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK)
                },
            ],
            ..Default::default()
        },
    );
    let zero_resistors = ws.write_proto(
        "_main/zero_res.binpb",
        &ResistorCurrentsReport {
            cell: "passive".into(),
            pdk: "toy".into(),
            resistor_count: 0,
            declared: vec![],
            ..Default::default()
        },
    );
    let declared_volts = ws.write_proto(
        "_main/decl_volts.binpb",
        &VoltagesReport {
            cell: "active".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state nominal".into()],
            device_count: 1,
            ..Default::default()
        },
    );
    let res_opt_out = ws.write_proto(
        "_main/res_opt.binpb",
        &check_exceptions("resistor_currents", &[], Some("passive block")),
    );
    let volts_opt_out = ws.write_proto(
        "_main/volts_opt.binpb",
        &check_exceptions("voltages", &[], Some("passive block")),
    );
    let xml2 = ws.dir.join("inherited_opt_out.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_res}"),
            "--block=//b:b".into(),
            "--entry=resistor_currents".into(),
            format!("--report={zero_resistors}"),
            format!("--listed=resistor_currents|{res_opt_out}"),
            "--entry=voltages".into(),
            format!("--report={declared_volts}"),
            format!("--listed=voltages|{volts_opt_out}"),
        ],
        None,
        Some(&xml2),
    );
    assert_eq!(status, 1);
    let c2 = parse_xml_cases(&xml2);
    assert_eq!(
        (c2[0].0.as_str(), c2[0].1),
        ("resistor_currents", "skipped")
    );
    assert_eq!(c2[0].2.as_deref(), Some("opted out: passive block"));
    assert_eq!((c2[1].0.as_str(), c2[1].1), ("voltages", "failure"));
    assert!(c2[1].2.as_deref().unwrap().contains("the DC state nominal"));

    // 3. electromigration + unanswered Tool failure (legacy --listed-child is
    //    retired from signoff_judge).
    let em_rep = ws.write_proto(
        "_main/em.binpb",
        &ElectromigrationReport {
            cell: "top".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state nom".into()],
            states: vec!["nom".into()],
            nets: vec![NetCurrent {
                net: "child/vdd".into(),
                layers: vec![LayerCurrent {
                    layer: "m1".into(),
                    over: vec![WireCurrent {
                        value_ma: 2.0,
                        limit_ma: 1.0,
                        ratio: 2.0,
                        ..Default::default()
                    }],
                    worst: MessageField::some(WireCurrent {
                        value_ma: 2.0,
                        limit_ma: 1.0,
                        ratio: 2.0,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let em_listed = ws.write_proto(
        "_main/em_listed.binpb",
        &check_exceptions(
            "electromigration",
            &[("child/vdd: m1", "known", Some(2.5))],
            None,
        ),
    );
    let unanswered_diode = ws.write_proto(
        "_main/d.binpb",
        &DiodeBiasReport {
            cell: "top".into(),
            pdk: "toy".into(),
            unanswered: true,
            unchecked: "no diode limit".into(),
            ..Default::default()
        },
    );
    let list_two = ws.write_proto(
        "_main/list_two.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                tool_entry(
                    "electromigration",
                    CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
                ),
                tool_entry("diode_bias", CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK),
            ],
            ..Default::default()
        },
    );
    let xml3 = ws.dir.join("em_and_diode.xml");
    let (status, _, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_two}"),
            "--block=//b:top".into(),
            "--entry=electromigration".into(),
            format!("--report={em_rep}"),
            format!("--listed=electromigration|{em_listed}"),
            "--entry=diode_bias".into(),
            format!("--report={unanswered_diode}"),
        ],
        None,
        Some(&xml3),
    );
    assert_eq!(status, 1);
    let c3 = parse_xml_cases(&xml3);
    assert_eq!((c3[0].0.as_str(), c3[0].1), ("electromigration", "passed"));
    assert_eq!((c3[1].0.as_str(), c3[1].1), ("diode_bias", "failure"));
    assert!(c3[1].2.as_deref().unwrap().contains("unanswered"));
}

#[test]
fn shared_pool_estimate_allowed_and_duplicate_signoff_estimate_refused() {
    use list_rust_proto::ledare::{EstimateEntry, EstimateFills};

    let mut ws = Workspace::new("shared_pool_and_dup_signoff_est");
    let shared_est = EstimateEntry {
        name: "estimated_forward_bias".into(),
        fills: EstimateFills::ESTIMATE_FILLS_SIGNOFF.into(),
        readers: vec!["diode_bias".into(), "voltages".into()],
        answers: "voltages".into(),
        unit: "V".into(),
        ..Default::default()
    };
    let list_pool = ws.write_proto(
        "_main/list_pool.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                tool_entry("voltages", CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK),
                tool_entry("diode_bias", CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK),
            ],
            estimates: vec![shared_est],
            ..Default::default()
        },
    );
    let clean_voltages = ws.write_proto(
        "_main/voltages.binpb",
        &VoltagesReport {
            cell: "top".into(),
            pdk: "toy".into(),
            device_count: 0,
            ..Default::default()
        },
    );
    let clean_diode = ws.write_proto(
        "_main/diode.binpb",
        &DiodeBiasReport {
            cell: "top".into(),
            pdk: "toy".into(),
            diodes: 0,
            ..Default::default()
        },
    );
    let empty_reasons = ws.write_proto("_main/reasons.binpb", &EstimateReasons::default());
    let xml_ok = ws.dir.join("shared_pool.xml");
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_pool}"),
            "--block=//b:top".into(),
            "--entry=voltages".into(),
            format!("--report={clean_voltages}"),
            format!("--estimates=toy|{empty_reasons}"),
            "--owns-estimate=estimated_forward_bias".into(),
            "--entry=diode_bias".into(),
            format!("--report={clean_diode}"),
            format!("--estimates=toy|{empty_reasons}"),
            "--owns-estimate=estimated_forward_bias".into(),
        ],
        None,
        Some(&xml_ok),
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");

    // Two signoff-shape entries claiming the same estimate are refused.
    let list_signoff = ws.write_proto(
        "_main/list_signoff.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![
                tool_entry("well_bias", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                tool_entry("tap_contacts", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
            ],
            ..Default::default()
        },
    );
    let clean_signoff = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "top".into(),
            pdk: "toy".into(),
            checked: vec!["well_bias".into(), "tap_contacts".into()],
            ..Default::default()
        },
    );
    let declined_well = ws.write_proto(
        "_main/declined_well.binpb",
        &EstimateReasons {
            declined: vec![ExtractedEstimateDecline {
                estimate: "estimated_well_bias".into(),
                why: "test duplicate claim".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_signoff}"),
            "--block=//b:top".into(),
            "--entry=well_bias".into(),
            format!("--report={clean_signoff}"),
            format!("--estimates=toy|{declined_well}"),
            "--owns-estimate=estimated_well_bias".into(),
            "--entry=tap_contacts".into(),
            format!("--report={clean_signoff}"),
            format!("--estimates=toy|{declined_well}"),
            "--owns-estimate=estimated_well_bias".into(),
        ],
        None,
        None,
    );
    assert_ne!(status, 0);
    let combined = format!("{stdout}\n{stderr}");
    assert!(
        combined.contains("well_bias") && combined.contains("tap_contacts"),
        "stdout={stdout}\nstderr={stderr}"
    );
}

#[test]
fn list_estimates_exempt_non_judge_entries_in_signoff_family() {
    use list_rust_proto::ledare::{EstimateEntry, EstimateFills};

    let mut ws = Workspace::new("list_estimates_exempt");
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![tool_entry(
                "well_bias",
                CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF,
            )],
            estimates: vec![
                EstimateEntry {
                    name: "estimated_well_bias".into(),
                    fills: EstimateFills::ESTIMATE_FILLS_SIGNOFF.into(),
                    readers: vec!["well_bias".into()],
                    answers: "well_bias".into(),
                    ..Default::default()
                },
                EstimateEntry {
                    name: "estimated_matched_sizes".into(),
                    fills: EstimateFills::ESTIMATE_FILLS_SIGNOFF.into(),
                    readers: vec!["matching".into()],
                    answers: "matching".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let clean_signoff = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "top".into(),
            pdk: "toy".into(),
            checked: vec!["well_bias".into()],
            ..Default::default()
        },
    );
    // Reasons file contains a matching estimate declined by the block;
    // well_bias does not own it, and PdkList.estimates says `matching` reads
    // it, so well_bias must not fail as an unclaimed estimate.
    let reasons = ws.write_proto(
        "_main/reasons.binpb",
        &EstimateReasons {
            declined: vec![ExtractedEstimateDecline {
                estimate: "estimated_matched_sizes".into(),
                why: "matching test judges this".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let xml = ws.dir.join("exempt.xml");
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:top".into(),
            "--entry=well_bias".into(),
            format!("--report={clean_signoff}"),
            format!("--estimates=toy|{reasons}"),
            "--owns-estimate=estimated_well_bias".into(),
        ],
        None,
        Some(&xml),
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
    let cases = parse_xml_cases(&xml);
    assert_eq!(cases, vec![("well_bias".into(), "passed", None)]);
}

#[test]
fn baseline_arguments_parse_and_refusals() {
    use crate::arguments::{ChildInputsArg, ChildReportArg};

    let raw: Vec<String> = [
        "--pdk-list=_main/toy_list.binpb",
        "--block=//blocks/buf:buf",
        "--self-inputs=_main/buf_inputs.binpb",
        "--child-inputs=first|//blocks/inv:inv|_main/inv_inputs.binpb",
        "--child-inputs=second|//blocks/buf:inv_x3|_main/inv_x3_inputs.binpb",
        "--entry=redundant_cuts",
        "--report=_main/buf_signoff.binpb",
        "--child-report=first|_main/inv_signoff.binpb",
        "--child-report=second|_main/inv_x3_signoff.binpb",
        "--entry=well_bias",
        "--report=_main/buf_signoff.binpb",
        "--child-report=first|_main/inv_signoff.binpb",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let parsed = parse_slice(&raw).expect("parse baselines");
    assert_eq!(
        parsed.global.self_inputs.as_deref(),
        Some("_main/buf_inputs.binpb")
    );
    assert_eq!(
        parsed.global.child_inputs,
        vec![
            ChildInputsArg {
                field: "first".into(),
                target: "//blocks/inv:inv".into(),
                path: "_main/inv_inputs.binpb".into(),
            },
            ChildInputsArg {
                field: "second".into(),
                target: "//blocks/buf:inv_x3".into(),
                path: "_main/inv_x3_inputs.binpb".into(),
            },
        ]
    );
    assert_eq!(
        parsed.entry("redundant_cuts").unwrap().child_reports,
        vec![
            ChildReportArg {
                field: "first".into(),
                path: "_main/inv_signoff.binpb".into(),
            },
            ChildReportArg {
                field: "second".into(),
                path: "_main/inv_x3_signoff.binpb".into(),
            },
        ]
    );
    assert_eq!(
        parsed.entry("well_bias").unwrap().child_reports,
        vec![ChildReportArg {
            field: "first".into(),
            path: "_main/inv_signoff.binpb".into(),
        }]
    );

    for bad in [
        // Empty or duplicate --self-inputs.
        vec!["--pdk-list=l", "--block=//b:b", "--self-inputs="],
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--self-inputs=a",
            "--self-inputs=b",
        ],
        // Malformed or duplicate --child-inputs.
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--self-inputs=a",
            "--child-inputs=only_two|//b:c",
        ],
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--self-inputs=a",
            "--child-inputs=f||p",
        ],
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--self-inputs=a",
            "--child-inputs=f|//b:c|p1",
            "--child-inputs=f|//b:c|p2",
        ],
        // --child-inputs without --self-inputs.
        vec!["--pdk-list=l", "--block=//b:b", "--child-inputs=f|//b:c|p"],
        // Global baseline flags after --entry.
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--entry=well_bias",
            "--self-inputs=a",
        ],
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--self-inputs=a",
            "--entry=well_bias",
            "--child-inputs=f|//b:c|p",
        ],
        // --child-report before --entry, malformed, duplicate, or undeclared child.
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--self-inputs=a",
            "--child-inputs=f|//b:c|p",
            "--child-report=f|r",
        ],
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--self-inputs=a",
            "--child-inputs=f|//b:c|p",
            "--entry=well_bias",
            "--child-report=f",
        ],
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--self-inputs=a",
            "--child-inputs=f|//b:c|p",
            "--entry=well_bias",
            "--child-report=f|",
        ],
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--self-inputs=a",
            "--child-inputs=f|//b:c|p",
            "--entry=well_bias",
            "--child-report=f|r1",
            "--child-report=f|r2",
        ],
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--self-inputs=a",
            "--entry=well_bias",
            "--child-report=unknown|r1",
        ],
        // Child baselines forbidden in --circuit-only mode.
        vec![
            "--pdk-list=l",
            "--block=//b:b",
            "--circuit-only",
            "--self-inputs=a",
            "--child-inputs=f|//b:c|p",
        ],
    ] {
        let owned: Vec<String> = bad.into_iter().map(str::to_owned).collect();
        assert!(
            parse_slice(&owned).is_err(),
            "expected refusal for {owned:?}"
        );
    }
}

#[test]
fn tree_arguments_parse_and_refusals() {
    use crate::arguments::{Command, TreeTargetArgs, parse_command_slice};

    let raw: Vec<String> = [
        "--tree",
        "--target-args=@@//blocks/inv:inv|_main/inv.args",
        "--target-args=@@+ext//cell:cell|+ext/cell.args",
        "--filter=well_bias",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let Command::Tree(tree) = parse_command_slice(&raw).expect("parse tree") else {
        panic!("expected Command::Tree");
    };
    assert_eq!(tree.filter.as_deref(), Some("well_bias"));
    assert_eq!(
        tree.targets,
        vec![
            TreeTargetArgs {
                label: "@@//blocks/inv:inv".into(),
                args_path: "_main/inv.args".into(),
            },
            TreeTargetArgs {
                label: "@@+ext//cell:cell".into(),
                args_path: "+ext/cell.args".into(),
            },
        ]
    );

    for bad in [
        // --tree without any --target-args.
        vec!["--tree"],
        // Duplicate --tree.
        vec!["--tree", "--tree", "--target-args=@@//a:a|_main/a.args"],
        // Duplicate canonical label refused.
        vec![
            "--tree",
            "--target-args=@@//a:a|_main/a.args",
            "--target-args=@@//a:a|_main/a2.args",
        ],
        // Malformed --target-args.
        vec!["--tree", "--target-args=@@//a:a"],
        vec!["--tree", "--target-args=|a.args"],
        vec!["--tree", "--target-args=@@//a:a|"],
        vec!["--tree", "--target-args=a|b|c"],
        // Non-tree flag mixed into --tree mode.
        vec![
            "--tree",
            "--block=//a:a",
            "--target-args=@@//a:a|_main/a.args",
        ],
        // --target-args without --tree.
        vec![
            "--pdk-list=l",
            "--block=//a:a",
            "--target-args=@@//a:a|_main/a.args",
        ],
    ] {
        let owned: Vec<String> = bad.into_iter().map(str::to_owned).collect();
        assert!(
            parse_command_slice(&owned).is_err(),
            "expected refusal for {owned:?}"
        );
    }

    // parse_slice refuses --tree inside a target's own .args file.
    assert!(parse_slice(&["--tree".to_owned()]).is_err());
}

#[test]
fn render_suites_xml_aggregates_multiple_suites() {
    let suites = vec![
        Suite {
            name: "//blocks/inv:inv (toy)".into(),
            cases: vec![
                Case {
                    name: "well_bias".into(),
                    duration: Duration::from_millis(10),
                    outcome: CaseOutcome::Passed,
                },
                Case {
                    name: "drc".into(),
                    duration: Duration::from_millis(5),
                    outcome: CaseOutcome::Skipped {
                        reason: "excluded by filter".into(),
                    },
                },
            ],
        },
        Suite {
            name: "@@+ext//cell:cell (toy)".into(),
            cases: vec![
                Case {
                    name: "well_bias".into(),
                    duration: Duration::from_millis(20),
                    outcome: CaseOutcome::Failed {
                        message: "bad well".into(),
                        details: "details here".into(),
                        signoff: Vec::new(),
                    },
                },
                Case {
                    name: "drc".into(),
                    duration: Duration::from_millis(15),
                    outcome: CaseOutcome::Errored {
                        class: "ValueError".into(),
                        message: "missing".into(),
                        details: "ValueError: missing".into(),
                    },
                },
            ],
        },
    ];
    let xml = junit::render_suites_xml(&suites);
    let doc = roxmltree::Document::parse(&xml).expect("valid multi-suite XML");
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "testsuites");
    assert_eq!(root.attribute("tests"), Some("4"));
    assert_eq!(root.attribute("failures"), Some("1"));
    assert_eq!(root.attribute("errors"), Some("1"));
    assert_eq!(root.attribute("skipped"), Some("1"));
    let ts: Vec<_> = root
        .children()
        .filter(|n| n.has_tag_name("testsuite"))
        .collect();
    assert_eq!(ts.len(), 2);
    assert_eq!(ts[0].attribute("name"), Some("//blocks/inv:inv (toy)"));
    assert_eq!(ts[0].attribute("tests"), Some("2"));
    assert_eq!(ts[0].attribute("failures"), Some("0"));
    assert_eq!(ts[0].attribute("skipped"), Some("1"));
    assert_eq!(ts[1].attribute("name"), Some("@@+ext//cell:cell (toy)"));
    assert_eq!(ts[1].attribute("tests"), Some("2"));
    assert_eq!(ts[1].attribute("failures"), Some("1"));
    assert_eq!(ts[1].attribute("errors"), Some("1"));
}

#[test]
fn tree_mode_judges_multiple_targets_with_isolated_outputs_and_mixed_verdicts() {
    let mut ws = Workspace::new("tree_mode");
    let mut wb_entry = tool_entry("well_bias", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF);
    wb_entry.circuit_mode = true;
    let rc_entry = tool_entry("redundant_cuts", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF);
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![wb_entry, rc_entry],
            ..Default::default()
        },
    );
    let clean_leaf = ws.write_proto(
        "_main/leaf_signoff.binpb",
        &SignoffReport {
            cell: "leaf_cell".into(),
            pdk: "toy".into(),
            checked: vec!["well_bias".into(), "redundant_cuts".into()],
            ..Default::default()
        },
    );
    let clean_top = ws.write_proto(
        "_main/top_signoff.binpb",
        &SignoffReport {
            cell: "top_cell".into(),
            pdk: "toy".into(),
            checked: vec!["well_bias".into()],
            ..Default::default()
        },
    );
    let failing_mid = ws.write_proto(
        "_main/mid_signoff.binpb",
        &SignoffReport {
            cell: "mid_cell".into(),
            pdk: "toy".into(),
            checked: vec!["well_bias".into(), "redundant_cuts".into()],
            findings: vec![SignoffFinding {
                hazard: "well_bias".into(),
                item: "M1".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    let leaf_args = ws.write_bytes(
        "_main/leaf.args",
        format!(
            "--pdk-list={list_rloc}\n--block=//cell:cell\n\
             --entry=well_bias\n--report={clean_leaf}\n\
             --entry=redundant_cuts\n--report={clean_leaf}\n"
        )
        .as_bytes(),
    );
    let top_circuit_args = ws.write_bytes(
        "_main/top.args",
        format!(
            "--pdk-list={list_rloc}\n--block=//blocks/top:top\n--circuit-only\n\
             --entry=well_bias\n--report={clean_top}\n"
        )
        .as_bytes(),
    );
    let mid_fail_args = ws.write_bytes(
        "_main/mid.args",
        format!(
            "--pdk-list={list_rloc}\n--block=//blocks/mid:mid\n\
             --entry=well_bias\n--report={failing_mid}\n\
             --entry=redundant_cuts\n--report={failing_mid}\n"
        )
        .as_bytes(),
    );

    // 1. All-passing tree with mixed layout + circuit-only targets and external repo label.
    let pass_tree_args = ws.write_bytes(
        "_main/pass_tree.args",
        format!(
            "--tree\n\
             --target-args=@@+ext//cell:cell|{leaf_args}\n\
             --target-args=@@//blocks/top:top|{top_circuit_args}\n"
        )
        .as_bytes(),
    );
    let pass_xml = ws.dir.join("tree_pass.xml");
    let (status, stdout, stderr) =
        ws.run_judge(&[format!("@{pass_tree_args}")], None, Some(&pass_xml));
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(
        stdout.contains("=== @@+ext//cell:cell ==="),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("=== //blocks/top:top ==="),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains(
            "PASS @@+ext//cell:cell (toy, layout): 2 passed, 0 failed, 0 errored, 0 skipped"
        ),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains(
            "PASS //blocks/top:top (toy, circuit-only): 1 passed, 0 failed, 0 errored, 1 skipped"
        ),
        "stdout={stdout}"
    );

    // Verify isolated output subdirectories hold distinct reports.
    let outputs = ws.dir.join("outputs");
    let leaf_dir = target_output_dir(&outputs, 0, "@@+ext//cell:cell");
    let top_dir = target_output_dir(&outputs, 1, "@@//blocks/top:top");
    assert_ne!(leaf_dir, top_dir);
    let leaf_txt = std::fs::read_to_string(leaf_dir.join("signoff_report.txtpb")).unwrap();
    let top_txt = std::fs::read_to_string(top_dir.join("signoff_report.txtpb")).unwrap();
    assert!(leaf_txt.contains("leaf_cell"), "leaf_txt={leaf_txt}");
    assert!(top_txt.contains("top_cell"), "top_txt={top_txt}");

    // Verify multi-suite JUnit XML.
    let xml_text = std::fs::read_to_string(&pass_xml).unwrap();
    let doc = roxmltree::Document::parse(&xml_text).unwrap();
    let root = doc.root_element();
    assert_eq!(root.attribute("tests"), Some("4"));
    assert_eq!(root.attribute("failures"), Some("0"));
    assert_eq!(root.attribute("skipped"), Some("1"));
    let suites: Vec<_> = root
        .children()
        .filter(|n| n.has_tag_name("testsuite"))
        .collect();
    assert_eq!(suites.len(), 2);
    assert_eq!(suites[0].attribute("name"), Some("@@+ext//cell:cell (toy)"));
    assert_eq!(suites[1].attribute("name"), Some("//blocks/top:top (toy)"));

    // 2. One target fails while others pass: all targets are judged, exit 1.
    let fail_tree_args = ws.write_bytes(
        "_main/fail_tree.args",
        format!(
            "--tree\n\
             --target-args=@@+ext//cell:cell|{leaf_args}\n\
             --target-args=@@//blocks/mid:mid|{mid_fail_args}\n\
             --target-args=@@//blocks/top:top|{top_circuit_args}\n"
        )
        .as_bytes(),
    );
    let fail_xml = ws.dir.join("tree_fail.xml");
    let (status, stdout, stderr) =
        ws.run_judge(&[format!("@{fail_tree_args}")], None, Some(&fail_xml));
    assert_eq!(status, 1, "stdout={stdout}\nstderr={stderr}");
    assert!(
        stdout.contains(
            "FAIL //blocks/mid:mid (toy, layout): 1 passed, 1 failed, 0 errored, 0 skipped"
        ),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains(
            "PASS //blocks/top:top (toy, circuit-only): 1 passed, 0 failed, 0 errored, 1 skipped"
        ),
        "stdout={stdout}"
    );
    let fail_xml_text = std::fs::read_to_string(&fail_xml).unwrap();
    let fail_doc = roxmltree::Document::parse(&fail_xml_text).unwrap();
    let fail_root = fail_doc.root_element();
    assert_eq!(fail_root.attribute("tests"), Some("6"));
    assert_eq!(fail_root.attribute("failures"), Some("1"));

    // 3. TESTBRIDGE_TEST_ONLY filter applies across every target in the tree:
    // filtering to `redundant_cuts` skips `well_bias` on mid, so the tree passes.
    let filtered_xml = ws.dir.join("tree_filtered.xml");
    let (status, stdout, stderr) = ws.run_judge(
        &[format!("@{fail_tree_args}")],
        Some("redundant_cuts"),
        Some(&filtered_xml),
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");

    // 4. Nested `@` inside a target's `.args` file is refused in tree mode.
    let nested_args = ws.write_bytes("_main/nested.args", b"@_main/leaf.args\n");
    let nested_tree = ws.write_bytes(
        "_main/nested_tree.args",
        format!("--tree\n--target-args=@@//a:a|{nested_args}\n").as_bytes(),
    );
    let (status, _, stderr) = ws.run_judge(&[format!("@{nested_tree}")], None, None);
    assert_eq!(status, 1);
    assert!(
        stderr.contains("a file of arguments names no other"),
        "stderr={stderr}"
    );
}

#[test]
fn judge_inherits_child_redundant_cuts_names_child_and_rejects_pdk_mismatch() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use exceptions_rust_proto::ledare::{CheckExceptions, EffectiveInputs, ExtractedItem};
    use report_rust_proto::ledare::{
        CellTransform, SignoffReport, StatedCutPart, StatedSingleCuts, TestedChild,
    };

    let mut ws = Workspace::new("judge_inheritance_rc");
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![CheckEntry {
                key: "redundant_cuts".into(),
                basis: CheckBasis::CHECK_BASIS_GUIDELINE.into(),
                kind: Some(CheckKind::Tool(Box::new(CheckTool {
                    shape: CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let cut = Rect {
        x0: 100,
        y0: 200,
        x1: 300,
        y1: 400,
        ..Default::default()
    };
    let child_report = ws.write_proto(
        "_main/child.binpb",
        &SignoffReport {
            cell: "child".into(),
            pdk: "toy".into(),
            checked: vec!["redundant_cuts".into()],
            stated: vec![StatedSingleCuts {
                item: "vdd: via1".into(),
                cuts: 1,
                why: "tight".into(),
                singles: vec![cut.clone()],
                parts: vec![StatedCutPart {
                    local_item: "vdd: via1".into(),
                    layer: "via1".into(),
                    cuts: vec![cut.clone()],
                    cell: "child".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let parent_report = ws.write_proto(
        "_main/parent.binpb",
        &SignoffReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            checked: vec!["redundant_cuts".into()],
            tested_children: vec![TestedChild {
                instance: "X1".into(),
                field: "x1".into(),
                target: "//blocks/child:child".into(),
                ..Default::default()
            }],
            stated: vec![StatedSingleCuts {
                item: "vdd: via1".into(),
                cuts: 1,
                why: "tight".into(),
                singles: vec![Rect {
                    x0: 1100,
                    y0: 200,
                    x1: 1300,
                    y1: 400,
                    ..Default::default()
                }],
                parts: vec![StatedCutPart {
                    instance: "X1".into(),
                    field: "x1".into(),
                    child: "//blocks/child:child".into(),
                    local_item: "vdd: via1".into(),
                    layer: "via1".into(),
                    cuts: vec![cut],
                    cell: "child".into(),
                    transform: MessageField::some(CellTransform {
                        x: 1000,
                        y: 0,
                        rotation: 0,
                        mirror: false,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let empty_inputs = ws.write_proto("_main/empty_inputs.binpb", &EffectiveInputs::default());

    // 1. Parent with no listing passes and stdout names the inherited child.
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/parent:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=x1|//blocks/child:child|{empty_inputs}"),
            "--entry=redundant_cuts".into(),
            format!("--report={parent_report}"),
            format!("--child-report=x1|{child_report}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(
        stdout.contains("takes `//blocks/child:child` (X1) as its own sign-off judges it"),
        "stdout={stdout}"
    );

    // 2. Parent listing the inherited item fails as StaleListing naming child.
    let listed = ws.write_proto(
        "_main/listed.binpb",
        &CheckExceptions {
            check: "redundant_cuts".into(),
            items: vec![ExtractedItem {
                name: "vdd: via1".into(),
                at_most: Some(1.0),
                why: "restated".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/parent:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=x1|//blocks/child:child|{empty_inputs}"),
            "--entry=redundant_cuts".into(),
            format!("--report={parent_report}"),
            format!("--listed=redundant_cuts|{listed}"),
            format!("--child-report=x1|{child_report}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "stdout={stdout}\nstderr={stderr}");
    assert!(
        stdout.contains("is `//blocks/child:child`'s, as its own sign-off finds it; remove it"),
        "stdout={stdout}"
    );

    // 3. Child report for a different PDK errors the entry.
    let wrong_pdk_child = ws.write_proto(
        "_main/wrong_pdk_child.binpb",
        &SignoffReport {
            cell: "child".into(),
            pdk: "other".into(),
            checked: vec!["redundant_cuts".into()],
            ..Default::default()
        },
    );
    let xml = ws.dir.join("pdk_mismatch.xml");
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//blocks/parent:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=x1|//blocks/child:child|{empty_inputs}"),
            "--entry=redundant_cuts".into(),
            format!("--report={parent_report}"),
            format!("--child-report=x1|{wrong_pdk_child}"),
        ],
        None,
        Some(&xml),
    );
    assert_eq!(status, 1, "stdout={stdout}\nstderr={stderr}");
    let cases = parse_xml_cases(&xml);
    assert_eq!(cases[0].1, "error");
    assert!(
        cases[0].2.as_deref().unwrap_or("").contains("PDK mismatch"),
        "{:?}",
        cases[0]
    );
}

#[test]
fn judge_three_level_matched_cuts_worse_in_middle_and_tree_verdict() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use exceptions_rust_proto::ledare::{CheckExceptions, EffectiveInputs, ExtractedItem};
    use report_rust_proto::ledare::{
        CellTransform, FindingPart, MatchedCutPart, SignoffFinding, SignoffReport, TestedChild,
        finding_part,
    };

    let mut ws = Workspace::new("judge_three_level_mc");
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![CheckEntry {
                key: "matched_cuts".into(),
                basis: CheckBasis::CHECK_BASIS_GUIDELINE.into(),
                shortfall_uses_figure: true,
                kind: Some(CheckKind::Tool(Box::new(CheckTool {
                    shape: CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let empty_inputs = ws.write_proto("_main/empty.binpb", &EffectiveInputs::default());
    let cut = Rect {
        x0: 0,
        y0: 0,
        x1: 100,
        y1: 100,
        ..Default::default()
    };
    let t0 = CellTransform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
        ..Default::default()
    };
    let mk_finding = |item: &str,
                      dev: &str,
                      inst: &str,
                      field: &str,
                      child: &str,
                      local_item: &str,
                      enc_nm: i64,
                      tr: Option<CellTransform>| SignoffFinding {
        hazard: "matched_cuts".into(),
        item: item.into(),
        value: (enc_nm as f64) / 1000.0,
        limit: 0.12,
        ratio: 120.0 / (enc_nm as f64),
        unit: "um".into(),
        at_least: true,
        may_equal: true,
        devices: vec![dev.into()],
        parts: vec![FindingPart {
            instance: inst.into(),
            field: field.into(),
            child: child.into(),
            local_item: local_item.into(),
            transform: tr.map_or_else(MessageField::none, MessageField::some),
            detail: Some(finding_part::Detail::MatchedCut(Box::new(MatchedCutPart {
                cut_layer: "contact".into(),
                conductor: "m1".into(),
                cut: MessageField::some(cut.clone()),
                enclosure_nm: enc_nm,
                required_nm: 120,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Leaf has M1: contact at 80 nm (listed at_most: 1.50).
    let leaf_report = ws.write_proto(
        "_main/leaf.binpb",
        &SignoffReport {
            cell: "leaf".into(),
            pdk: "toy".into(),
            checked: vec!["matched_cuts".into()],
            findings: vec![mk_finding(
                "M1: contact",
                "M1",
                "",
                "",
                "",
                "M1: contact",
                80,
                None,
            )],
            ..Default::default()
        },
    );
    let leaf_listed = ws.write_proto(
        "_main/leaf_listed.binpb",
        &CheckExceptions {
            check: "matched_cuts".into(),
            items: vec![ExtractedItem {
                name: "M1: contact".into(),
                at_most: Some(1.5),
                why: "leaf".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    // Middle worsens XL/M1: contact to 40 nm (ratio 3.0).
    let mid_report = ws.write_proto(
        "_main/mid.binpb",
        &SignoffReport {
            cell: "mid".into(),
            pdk: "toy".into(),
            checked: vec!["matched_cuts".into()],
            tested_children: vec![TestedChild {
                instance: "XL".into(),
                field: "xl".into(),
                target: "//b:leaf".into(),
                ..Default::default()
            }],
            findings: vec![mk_finding(
                "XL/M1: contact",
                "XL/M1",
                "XL",
                "xl",
                "//b:leaf",
                "M1: contact",
                40,
                Some(t0.clone()),
            )],
            ..Default::default()
        },
    );
    // Top leaves Middle unchanged (40 nm).
    let top_report = ws.write_proto(
        "_main/top.binpb",
        &SignoffReport {
            cell: "top".into(),
            pdk: "toy".into(),
            checked: vec!["matched_cuts".into()],
            tested_children: vec![TestedChild {
                instance: "XM".into(),
                field: "xm".into(),
                target: "//b:mid".into(),
                ..Default::default()
            }],
            findings: vec![mk_finding(
                "XM/XL/M1: contact",
                "XM/XL/M1",
                "XM",
                "xm",
                "//b:mid",
                "XL/M1: contact",
                40,
                Some(t0),
            )],
            ..Default::default()
        },
    );

    let leaf_args = ws.write_bytes(
        "_main/leaf.args",
        format!(
            "--pdk-list={list_rloc}\n\
             --block=//b:leaf\n\
             --self-inputs={empty_inputs}\n\
             --entry=matched_cuts\n\
             --report={leaf_report}\n\
             --listed=matched_cuts|{leaf_listed}\n"
        )
        .as_bytes(),
    );
    let mid_unlisted_args = ws.write_bytes(
        "_main/mid_unlisted.args",
        format!(
            "--pdk-list={list_rloc}\n\
             --block=//b:mid\n\
             --self-inputs={empty_inputs}\n\
             --child-inputs=xl|//b:leaf|{empty_inputs}\n\
             --entry=matched_cuts\n\
             --report={mid_report}\n\
             --child-report=xl|{leaf_report}\n"
        )
        .as_bytes(),
    );
    let top_args = ws.write_bytes(
        "_main/top.args",
        format!(
            "--pdk-list={list_rloc}\n\
             --block=//b:top\n\
             --self-inputs={empty_inputs}\n\
             --child-inputs=xm|//b:mid|{empty_inputs}\n\
             --entry=matched_cuts\n\
             --report={top_report}\n\
             --child-report=xm|{mid_report}\n"
        )
        .as_bytes(),
    );

    // Middle unlisted fails quoting leaf's 0.08 um figure.
    let (status, stdout, _) = ws.run_judge(&[format!("@{mid_unlisted_args}")], None, None);
    assert_eq!(status, 1, "stdout={stdout}");
    assert!(
        stdout.contains("worse than `//b:leaf`'s own sign-off, which measures 0.08 um"),
        "stdout={stdout}"
    );
    // Top's own sign-off passes (inherits from mid's report).
    let (status, stdout, _) = ws.run_judge(&[format!("@{top_args}")], None, None);
    assert_eq!(status, 0, "stdout={stdout}");
    // Top's --tree fails because mid fails!
    let tree_fail = ws.write_bytes(
        "_main/tree_fail.args",
        format!(
            "--tree\n\
             --target-args=@@//b:leaf|{leaf_args}\n\
             --target-args=@@//b:mid|{mid_unlisted_args}\n\
             --target-args=@@//b:top|{top_args}\n"
        )
        .as_bytes(),
    );
    let (status, stdout, _) = ws.run_judge(&[format!("@{tree_fail}")], None, None);
    assert_eq!(status, 1, "stdout={stdout}");

    // Once mid lists XL/M1: contact at_most: 3.0, all three pass in --tree!
    let mid_listed = ws.write_proto(
        "_main/mid_listed.binpb",
        &CheckExceptions {
            check: "matched_cuts".into(),
            items: vec![ExtractedItem {
                name: "XL/M1: contact".into(),
                at_most: Some(3.0),
                why: "mid narrowed metal".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let mid_listed_args = ws.write_bytes(
        "_main/mid_listed.args",
        format!(
            "--pdk-list={list_rloc}\n\
             --block=//b:mid\n\
             --self-inputs={empty_inputs}\n\
             --child-inputs=xl|//b:leaf|{empty_inputs}\n\
             --entry=matched_cuts\n\
             --report={mid_report}\n\
             --listed=matched_cuts|{mid_listed}\n\
             --child-report=xl|{leaf_report}\n"
        )
        .as_bytes(),
    );
    let tree_pass = ws.write_bytes(
        "_main/tree_pass.args",
        format!(
            "--tree\n\
             --target-args=@@//b:leaf|{leaf_args}\n\
             --target-args=@@//b:mid|{mid_listed_args}\n\
             --target-args=@@//b:top|{top_args}\n"
        )
        .as_bytes(),
    );
    let (status, stdout, stderr) = ws.run_judge(&[format!("@{tree_pass}")], None, None);
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
}

#[test]
fn judge_step_3_tap_contacts_inherited_with_pruned_fill_stale_and_worse() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use exceptions_rust_proto::ledare::{CheckExceptions, EffectiveInputs, ExtractedItem};
    use report_rust_proto::ledare::{
        CellTransform, FindingPart, RemovedFill, RemovedLayer, SignoffFinding, SignoffReport,
        TapContactsPart, TestedChild, finding_part,
    };

    let mut ws = Workspace::new("judge_step_3_tap_contacts");
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![CheckEntry {
                key: "tap_contacts".into(),
                basis: CheckBasis::CHECK_BASIS_RULE.into(),
                shortfall_uses_figure: true,
                kind: Some(CheckKind::Tool(Box::new(CheckTool {
                    shape: CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let empty_inputs = ws.write_proto("_main/empty.binpb", &EffectiveInputs::default());
    let contact = Rect {
        x0: 100,
        y0: 200,
        x1: 320,
        y1: 420,
        ..Default::default()
    };
    let child_report = ws.write_proto(
        "_main/child.binpb",
        &SignoffReport {
            cell: "child".into(),
            pdk: "toy".into(),
            checked: vec!["tap_contacts".into()],
            findings: vec![SignoffFinding {
                hazard: "tap_contacts".into(),
                item: "n-well of M1".into(),
                value: 2.5,
                limit: 3.0,
                ratio: 3.0 / 2.5,
                unit: "%".into(),
                at_least: true,
                parts: vec![FindingPart {
                    local_item: "n-well of M1".into(),
                    detail: Some(finding_part::Detail::TapContacts(Box::new(
                        TapContactsPart {
                            devices: vec!["M1".into()],
                            contacts: vec![contact.clone()],
                            tap_contact_area_nm2: "250".into(),
                            channel_area_nm2: "10000".into(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let parent_ok = ws.write_proto(
        "_main/parent_ok.binpb",
        &SignoffReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            checked: vec!["tap_contacts".into()],
            tested_children: vec![TestedChild {
                instance: "X1".into(),
                field: "x1".into(),
                target: "//b:child".into(),
                ..Default::default()
            }],
            removed_fill: vec![RemovedFill {
                path: "X1".into(),
                layers: vec![RemovedLayer {
                    layer: "m2".into(),
                    polygons: 6,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            findings: vec![SignoffFinding {
                hazard: "tap_contacts".into(),
                item: "n-well of X1/M1".into(),
                value: 2.5,
                limit: 3.0,
                ratio: 3.0 / 2.5,
                unit: "%".into(),
                at_least: true,
                parts: vec![FindingPart {
                    instance: "X1".into(),
                    field: "x1".into(),
                    child: "//b:child".into(),
                    local_item: "n-well of M1".into(),
                    transform: MessageField::some(CellTransform {
                        x: 1000,
                        y: 0,
                        rotation: 0,
                        mirror: true,
                        ..Default::default()
                    }),
                    detail: Some(finding_part::Detail::TapContacts(Box::new(
                        TapContactsPart {
                            devices: vec!["M1".into()],
                            contacts: vec![contact.clone()],
                            tap_contact_area_nm2: "250".into(),
                            channel_area_nm2: "10000".into(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    // 1. Parent with removed_fill on X1 still inherits tap_contacts cleanly.
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=x1|//b:child|{empty_inputs}"),
            "--entry=tap_contacts".into(),
            format!("--report={parent_ok}"),
            format!("--child-report=x1|{child_report}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(
        stdout.contains("tap_contacts: takes `//b:child` (X1) as its own sign-off judges it"),
        "stdout={stdout}"
    );

    // 2. Restating the inherited region fails StaleListing naming //b:child.
    let restated = ws.write_proto(
        "_main/restated.binpb",
        &CheckExceptions {
            check: "tap_contacts".into(),
            items: vec![ExtractedItem {
                name: "n-well of X1/M1".into(),
                at_most: Some(1.25),
                why: "restated".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=x1|//b:child|{empty_inputs}"),
            "--entry=tap_contacts".into(),
            format!("--report={parent_ok}"),
            format!("--listed=tap_contacts|{restated}"),
            format!("--child-report=x1|{child_report}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "stdout={stdout}");
    assert!(
        stdout.contains("is `//b:child`'s, as its own sign-off finds it; remove it"),
        "stdout={stdout}"
    );

    // 3. Strictly worse ratio in parent fails quoting child's 2.5 % figure.
    let parent_worse = ws.write_proto(
        "_main/parent_worse.binpb",
        &SignoffReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            checked: vec!["tap_contacts".into()],
            tested_children: vec![TestedChild {
                instance: "X1".into(),
                field: "x1".into(),
                target: "//b:child".into(),
                ..Default::default()
            }],
            findings: vec![SignoffFinding {
                hazard: "tap_contacts".into(),
                item: "n-well of X1/M1".into(),
                value: 2.0,
                limit: 3.0,
                ratio: 1.5,
                unit: "%".into(),
                at_least: true,
                parts: vec![FindingPart {
                    instance: "X1".into(),
                    field: "x1".into(),
                    child: "//b:child".into(),
                    local_item: "n-well of M1".into(),
                    transform: MessageField::some(CellTransform::default()),
                    detail: Some(finding_part::Detail::TapContacts(Box::new(
                        TapContactsPart {
                            devices: vec!["M1".into()],
                            contacts: vec![contact],
                            tap_contact_area_nm2: "200".into(),
                            channel_area_nm2: "10000".into(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=x1|//b:child|{empty_inputs}"),
            "--entry=tap_contacts".into(),
            format!("--report={parent_worse}"),
            format!("--child-report=x1|{child_report}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "stdout={stdout}");
    assert!(
        stdout.contains("worse than `//b:child`'s own sign-off, which measures 2.5 %"),
        "stdout={stdout}"
    );
}

#[test]
fn judge_step_4_pool_checks_inheritance_all_rules_and_tree() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use diode_bias_report_rust_proto::ledare::{DiodeBiasReport, DiodeFinding};
    use electromigration_report_rust_proto::ledare::{
        CrossSectionSpan, ElectromigrationReport, LayerCurrent, NetCurrent, WireCurrent,
    };
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    use exceptions_rust_proto::ledare::{
        CheckExceptions, EffectiveEstimateOverride, EffectiveInputs, EffectiveTransientFigure,
        EstimateReasons, ExtractedEstimateFigure, ExtractedEstimateOverride, ExtractedItem,
        ExtractedTransientFigure, TransientFigures,
    };
    use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
    use high_voltage_wells_report_rust_proto::ledare::{
        HighVoltageWellsReport, WellFinding, WellPart,
    };
    use hot_carriers_report_rust_proto::ledare::{
        HotCarrierDevice, HotCarrierFinding, HotCarriersReport,
    };
    use poly_currents_report_rust_proto::ledare::{PolyCurrentsReport, PolyNet, PolyRun};
    use quantity_rust_proto::ledare::Quantity;
    use report_rust_proto::ledare::{SignoffReport, TestedChild};
    use resistor_currents_report_rust_proto::ledare::{
        ResistorCurrentFinding, ResistorCurrentsReport,
    };
    use voltages_report_rust_proto::ledare::{TimePast, VoltageFinding, VoltagesReport};

    let mut ws = Workspace::new("judge_step_4_pool_checks");
    let pool_entry = |key: &str| CheckEntry {
        key: key.into(),
        basis: CheckBasis::CHECK_BASIS_RULE.into(),
        shortfall_uses_figure: key != "high_voltage_wells" && key != "diode_bias",
        kind: Some(CheckKind::Tool(Box::new(CheckTool {
            shape: CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let single_list = |ws: &mut Workspace, key: &str| {
        ws.write_proto(
            &format!("_main/list_{key}.binpb"),
            &PdkList {
                name: "toy".into(),
                checks: vec![pool_entry(key)],
                ..Default::default()
            },
        )
    };
    let list_em = single_list(&mut ws, "electromigration");
    let list_v = single_list(&mut ws, "voltages");
    let list_hc = single_list(&mut ws, "hot_carriers");
    let list_rc = single_list(&mut ws, "resistor_currents");
    let list_prc = single_list(&mut ws, "preferred_resistor_currents");
    let list_poly = single_list(&mut ws, "poly_currents");
    let list_np = single_list(&mut ws, "narrow_poly");
    let list_hvw = single_list(&mut ws, "high_voltage_wells");
    let list_db = single_list(&mut ws, "diode_bias");
    let empty_inputs = ws.write_proto("_main/empty_inputs.binpb", &EffectiveInputs::default());
    let parent_signoff = ws.write_proto(
        "_main/parent_signoff.binpb",
        &SignoffReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            tested_children: vec![
                TestedChild {
                    instance: "X1".into(),
                    field: "c1".into(),
                    target: "//b:child".into(),
                    ..Default::default()
                },
                TestedChild {
                    instance: "X2".into(),
                    field: "c2".into(),
                    target: "//b:child_var".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let bad_pdk_signoff = ws.write_proto(
        "_main/bad_pdk_signoff.binpb",
        &SignoffReport {
            cell: "parent".into(),
            pdk: "other".into(),
            ..Default::default()
        },
    );

    let span = |floor: i64| CrossSectionSpan {
        axis: "x".into(),
        at_nm: floor as f64,
        at_floor_nm: floor,
        at_rem: 0,
        at_den: 1,
        low_nm: 0,
        high_nm: 1000,
        ..Default::default()
    };
    let rect = |x0: i64, y0: i64, x1: i64, y1: i64| Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    let wire = |val: f64,
                inst: &str,
                field: &str,
                child: &str,
                inst_net: &str,
                r: Rect,
                sp: CrossSectionSpan| {
        WireCurrent {
            figure: "rms".into(),
            value_ma: val,
            limit_ma: 1.0,
            ratio: val,
            state: "dc".into(),
            condition: "tt".into(),
            instance: inst.into(),
            field: field.into(),
            child: child.into(),
            instance_net: inst_net.into(),
            local_shapes: vec![r],
            local_span: MessageField::some(sp),
            ..Default::default()
        }
    };
    let child_em_w = wire(1.5, "", "", "", "", rect(0, 0, 200, 1000), span(100));
    let child_em = ws.write_proto(
        "_main/child_em.binpb",
        &ElectromigrationReport {
            cell: "child".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            states: vec!["dc".into()],
            nets: vec![NetCurrent {
                net: "in".into(),
                layers: vec![LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(child_em_w.clone()),
                    over: vec![child_em_w],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let child_var_em_w = wire(1.2, "", "", "", "", rect(0, 0, 200, 1000), span(100));
    let child_var_em = ws.write_proto(
        "_main/child_var_em.binpb",
        &ElectromigrationReport {
            cell: "child_var".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            states: vec!["dc".into()],
            nets: vec![NetCurrent {
                net: "in".into(),
                layers: vec![LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(child_var_em_w.clone()),
                    over: vec![child_var_em_w],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    // 1. Electromigration: inherited passes, prints `takes`, and tree fails when child is unlisted.
    let parent_em_ok_w = wire(
        1.4,
        "X1",
        "c1",
        "//b:child",
        "in",
        rect(0, 0, 200, 1000),
        span(100),
    );
    let parent_em_ok = ws.write_proto(
        "_main/parent_em_ok.binpb",
        &ElectromigrationReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            states: vec!["dc".into()],
            nets: vec![NetCurrent {
                net: "n1".into(),
                layers: vec![LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(parent_em_ok_w.clone()),
                    over: vec![parent_em_ok_w],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_em}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=electromigration".into(),
            format!("--report={parent_em_ok}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_em}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(
        stdout.contains("electromigration: takes `//b:child` (X1) as its own sign-off judges it (1 finding inherited)"),
        "stdout={stdout}"
    );

    // Unlisted child passes parent above, but fails in --tree mode.
    let child_args = ws.write_bytes(
        "_main/child_em.args",
        format!(
            "--pdk-list={list_em}\n--block=//b:child\n--entry=electromigration\n--report={child_em}\n"
        )
        .as_bytes(),
    );
    let parent_args = ws.write_bytes(
        "_main/parent_em.args",
        format!(
            "--pdk-list={list_em}\n--block=//b:parent\n--self-inputs={empty_inputs}\n\
             --child-inputs=c1|//b:child|{empty_inputs}\n--entry=electromigration\n\
             --report={parent_em_ok}\n--signoff-report={parent_signoff}\n--child-report=c1|{child_em}\n"
        )
        .as_bytes(),
    );
    let tree_args = ws.write_bytes(
        "_main/tree_em.args",
        format!(
            "--tree\n--target-args=@@//b:child|{child_args}\n--target-args=@@//b:parent|{parent_args}\n"
        )
        .as_bytes(),
    );
    let (status, stdout, _) = ws.run_judge(&[format!("@{tree_args}")], None, None);
    assert_eq!(status, 1, "unlisted child must fail tree:\n{stdout}");
    assert!(stdout.contains("FAIL //b:child"), "stdout={stdout}");
    assert!(stdout.contains("PASS //b:parent"), "stdout={stdout}");

    // 2. Electromigration stale listing naming //b:child, worse current, moved cut, variant mismatch, child opt-out, PDK mismatch.
    let stale_em = ws.write_proto(
        "_main/stale_em.binpb",
        &CheckExceptions {
            check: "electromigration".into(),
            items: vec![ExtractedItem {
                name: "n1: m1".into(),
                at_most: Some(1.6),
                why: "restated".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_em}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=electromigration".into(),
            format!("--report={parent_em_ok}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--listed=electromigration|{stale_em}"),
            format!("--child-report=c1|{child_em}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "stdout={stdout}");
    assert!(
        stdout.contains("is `//b:child`'s, as its own sign-off finds it; remove it"),
        "stdout={stdout}"
    );

    // Harder current on X2 variant (1.3 > child_var's 1.2) fails quoting child_var, even though child (1.5) is higher!
    let parent_em_var_worse_w = wire(
        1.3,
        "X2",
        "c2",
        "//b:child_var",
        "in",
        rect(0, 0, 200, 1000),
        span(100),
    );
    let parent_em_var_worse = ws.write_proto(
        "_main/parent_em_var_worse.binpb",
        &ElectromigrationReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            states: vec!["dc".into()],
            nets: vec![NetCurrent {
                net: "n2".into(),
                layers: vec![LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(parent_em_var_worse_w.clone()),
                    over: vec![parent_em_var_worse_w],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_em}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            format!("--child-inputs=c2|//b:child_var|{empty_inputs}"),
            "--entry=electromigration".into(),
            format!("--report={parent_em_var_worse}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_em}"),
            format!("--child-report=c2|{child_var_em}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "stdout={stdout}");
    assert!(
        stdout.contains("worse than `//b:child_var`'s own sign-off"),
        "stdout={stdout}"
    );

    // Moved cut (different local_shapes) fails.
    let moved_w = wire(
        1.4,
        "X1",
        "c1",
        "//b:child",
        "in",
        rect(500, 0, 700, 1000),
        span(100),
    );
    let moved_em = ws.write_proto(
        "_main/moved_em.binpb",
        &ElectromigrationReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            states: vec!["dc".into()],
            nets: vec![NetCurrent {
                net: "n1".into(),
                layers: vec![LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(moved_w.clone()),
                    over: vec![moved_w],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_em}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=electromigration".into(),
            format!("--report={moved_em}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_em}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "moved cut must fail:\n{stdout}");

    // Child opted out of pool gives no baseline -> parent fails.
    let child_opt_out_inputs = ws.write_proto(
        "_main/child_opt_out_inputs.binpb",
        &EffectiveInputs {
            unchecked: vec!["electromigration".into()],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_em}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{child_opt_out_inputs}"),
            "--entry=electromigration".into(),
            format!("--report={parent_em_ok}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_em}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "child opt-out must fail parent:\n{stdout}");

    // PDK mismatch on --signoff-report or --child-report errors cleanly.
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_em}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=electromigration".into(),
            format!("--report={parent_em_ok}"),
            format!("--signoff-report={bad_pdk_signoff}"),
            format!("--child-report=c1|{child_em}"),
        ],
        None,
        None,
    );
    assert_ne!(status, 0, "bad signoff-report PDK must fail");
    assert!(
        stdout.contains("PDK mismatch") || stderr.contains("PDK mismatch"),
        "stdout={stdout}\nstderr={stderr}"
    );
    let bad_child_em = ws.write_proto(
        "_main/bad_child_em.binpb",
        &ElectromigrationReport {
            cell: "child".into(),
            pdk: "other".into(),
            ..Default::default()
        },
    );
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_em}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=electromigration".into(),
            format!("--report={parent_em_ok}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{bad_child_em}"),
        ],
        None,
        None,
    );
    assert_ne!(status, 0, "bad child-report PDK must fail");
    assert!(
        stdout.contains("PDK mismatch") || stderr.contains("PDK mismatch"),
        "stdout={stdout}\nstderr={stderr}"
    );

    // 3. Voltages: peak+duty, transient_figure mismatch, estimate decline, named override pass vs fail, unstated forward bias.
    let vf = |item: &str,
              dev: &str,
              qty: &str,
              est: &str,
              volts: f64,
              lim: f64,
              frac: Option<f64>,
              inst: &str| {
        VoltageFinding {
            item: item.into(),
            device: dev.into(),
            kind: "nmos".into(),
            device_class: "core".into(),
            quantity: qty.into(),
            estimate: est.into(),
            volts,
            limit_v: lim,
            ratio: volts / lim,
            beyond_v: volts - 0.002,
            over: volts > lim,
            state: "act".into(),
            condition: "tt".into(),
            past: match frac {
                Some(f) => MessageField::some(TimePast {
                    fraction: f,
                    seconds: f * 1e-9,
                    ..Default::default()
                }),
                None => MessageField::none(),
            },
            instance: inst.into(),
            field: if inst.is_empty() { "" } else { "c1" }.into(),
            child: if inst.is_empty() { "" } else { "//b:child" }.into(),
            local_device: if inst.is_empty() { "" } else { "MN" }.into(),
            local_item: if inst.is_empty() { "" } else { "MN: V_DS" }.into(),
            ..Default::default()
        }
    };
    let child_v_trans = ws.write_proto(
        "_main/child_v_trans.binpb",
        &VoltagesReport {
            cell: "child".into(),
            pdk: "toy".into(),
            declared: vec!["the activity act".into()],
            device_count: 1,
            activities: vec!["act".into()],
            transients: vec![
                vf("MN: V_DS", "MN", "V_DS", "", 2.2, 1.95, Some(0.05), ""),
                vf("MN: V_GS", "MN", "V_GS", "", 2.0, 1.95, Some(0.02), ""),
            ],
            ..Default::default()
        },
    );
    // Lower peak (2.1 <= 2.2) but longer duty (0.08 > 0.05) -> must FAIL quoting child.
    let parent_v_longer = ws.write_proto(
        "_main/parent_v_longer.binpb",
        &VoltagesReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the activity act".into()],
            device_count: 1,
            activities: vec!["act".into()],
            transients: vec![vf(
                "X1/MN: V_DS",
                "X1/MN",
                "V_DS",
                "",
                2.1,
                1.95,
                Some(0.08),
                "X1",
            )],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_v}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=voltages".into(),
            format!("--report={parent_v_longer}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_v_trans}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "higher duty must fail:\n{stdout}");
    assert!(
        stdout.contains("worse than `//b:child`'s own sign-off"),
        "stdout={stdout}"
    );

    // Child with transient_figure, parent without -> fails.
    let child_tf_inputs = ws.write_proto(
        "_main/child_tf_inputs.binpb",
        &EffectiveInputs {
            transient_figures: vec![EffectiveTransientFigure {
                device_class: "core".into(),
                peak: 1.05,
                duty: 0.05,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let parent_v_ok = ws.write_proto(
        "_main/parent_v_ok.binpb",
        &VoltagesReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the activity act".into()],
            device_count: 1,
            activities: vec!["act".into()],
            transients: vec![vf(
                "X1/MN: V_DS",
                "X1/MN",
                "V_DS",
                "",
                2.1,
                1.95,
                Some(0.04),
                "X1",
            )],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_v}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{child_tf_inputs}"),
            "--entry=voltages".into(),
            format!("--report={parent_v_ok}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_v_trans}"),
        ],
        None,
        None,
    );
    assert_eq!(
        status, 1,
        "mismatched transient_figure must fail:\n{stdout}"
    );

    // Both use the same figure. The child covers the highest peak even
    // over a longer parent period. Only the parent's high duty needs listing.
    let figures = ws.write_proto(
        "_main/core_figures.binpb",
        &TransientFigures {
            figures: vec![ExtractedTransientFigure {
                device_class: "core".into(),
                peak: 1.05,
                duty: 0.05,
                why: "brief excursions".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let mut transients = vec![
        vf(
            "X1/MN: V_DS",
            "X1/MN",
            "V_DS",
            "",
            2.2,
            1.95,
            Some(0.05),
            "X1",
        ),
        vf("M2: V_DS", "M2", "V_DS", "", 2.0, 1.95, Some(0.08), ""),
        vf("M2: V_GS", "M2", "V_GS", "", 2.0, 1.95, Some(0.02), ""),
    ];
    for finding in &mut transients {
        finding.past.get_or_insert_default().seconds *= 3.0;
    }
    let mixed = ws.write_proto(
        "_main/parent_mixed.binpb",
        &VoltagesReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the activity act".into()],
            device_count: 2,
            supply_v: 1.95,
            activities: vec!["act".into()],
            transients,
            ..Default::default()
        },
    );
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_v}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={child_tf_inputs}"),
            format!("--child-inputs=c1|//b:child|{child_tf_inputs}"),
            "--entry=voltages".into(),
            format!("--report={mixed}"),
            format!("--transient-figures={figures}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_v_trans}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "{stdout}\n{stderr}");
    assert_eq!(stdout.matches("item { name:").count(), 1, "{stdout}");
    assert!(stdout.contains("item { name: \"M2: V_DS\""), "{stdout}");
    assert!(
        stdout.contains("Changing the core figure stops inheritance"),
        "{stdout}"
    );
    assert!(
        stdout.contains(
            "3 items over DC, 2 beyond the stated figure, 1 inherited, 1 left for the parent"
        ),
        "{stdout}"
    );
    assert!(stdout.contains("peak: 1.14"), "{stdout}");
    assert!(stdout.contains("duty: 0.09"), "{stdout}");

    // Named override: child passes under 2.5 V -> no baseline; both fail under 2.0 V -> inherits!
    let est_meta = EstimatedFigure {
        estimate: "est_v".into(),
        field: "V_GB".into(),
        figure: "core: nmos".into(),
        held: 1,
        ..Default::default()
    };
    let child_v_est = ws.write_proto(
        "_main/child_v_est.binpb",
        &VoltagesReport {
            cell: "child".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            device_count: 1,
            states: vec!["dc".into()],
            estimated: vec![est_meta.clone()],
            terminals: vec![VoltageFinding {
                local_item: String::new(),
                ..vf("MN: V_GB", "MN", "V_GB", "est_v", 2.3, 1.95, None, "")
            }],
            ..Default::default()
        },
    );
    let parent_v_est = ws.write_proto(
        "_main/parent_v_est.binpb",
        &VoltagesReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            device_count: 1,
            states: vec!["dc".into()],
            estimated: vec![est_meta],
            terminals: vec![VoltageFinding {
                local_item: "MN: V_GB".into(),
                ..vf(
                    "X1/MN: V_GB",
                    "X1/MN",
                    "V_GB",
                    "est_v",
                    2.2,
                    1.95,
                    None,
                    "X1",
                )
            }],
            ..Default::default()
        },
    );
    let ovr_inputs = |val: f64| EffectiveInputs {
        overridden: vec![EffectiveEstimateOverride {
            estimate: "est_v".into(),
            figures: vec![ExtractedEstimateFigure {
                name: "core: nmos".into(),
                value: val,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_pass_ovr = ws.write_proto("_main/child_pass_ovr.binpb", &ovr_inputs(2.5));
    let both_fail_ovr = ws.write_proto("_main/both_fail_ovr.binpb", &ovr_inputs(2.0));
    let parent_est_ovr_file = ws.write_proto(
        "_main/parent_est_ovr.binpb",
        &EstimateReasons {
            overridden: vec![ExtractedEstimateOverride {
                estimate: "est_v".into(),
                why: "same".into(),
                figures: vec![ExtractedEstimateFigure {
                    name: "core: nmos".into(),
                    value: 2.0,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    // Child declines est_v -> fails parent.
    let child_decl_inputs = ws.write_proto(
        "_main/child_decl_inputs.binpb",
        &EffectiveInputs {
            declined: vec!["est_v".into()],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_v}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{child_decl_inputs}"),
            "--entry=voltages".into(),
            format!("--report={parent_v_est}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_v_est}"),
        ],
        None,
        None,
    );
    assert_eq!(
        status, 1,
        "child declining estimate must fail parent:\n{stdout}"
    );

    // Child passes under override 2.5 -> no baseline, parent fails.
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_v}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={both_fail_ovr}"),
            format!("--child-inputs=c1|//b:child|{child_pass_ovr}"),
            "--entry=voltages".into(),
            format!("--report={parent_v_est}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_v_est}"),
            format!("--estimates=toy|{parent_est_ovr_file}"),
            "--owns-estimate=est_v".into(),
        ],
        None,
        None,
    );
    assert_eq!(
        status, 1,
        "passing child override gives no baseline:\n{stdout}"
    );

    // Parent & child share override 2.0 where both still fail -> inherits!
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_v}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={both_fail_ovr}"),
            format!("--child-inputs=c1|//b:child|{both_fail_ovr}"),
            "--entry=voltages".into(),
            format!("--report={parent_v_est}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_v_est}"),
            format!("--estimates=toy|{parent_est_ovr_file}"),
            "--owns-estimate=est_v".into(),
        ],
        None,
        None,
    );
    assert_eq!(
        status, 0,
        "shared failing override must inherit:\nstdout={stdout}\nstderr={stderr}"
    );
    assert!(
        stdout.contains("voltages: takes `//b:child` (X1) as its own sign-off judges it"),
        "stdout={stdout}"
    );

    // Unstated forward-biased junction (`needs_statement`, when `latchup_marked`) NEVER inherits.
    let child_fb = ws.write_proto(
        "_main/child_fb.binpb",
        &VoltagesReport {
            cell: "child".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            device_count: 1,
            latchup_marked: true,
            states: vec!["dc".into()],
            terminals: vec![VoltageFinding {
                local_item: String::new(),
                ..vf(
                    "MN: forward V_DB",
                    "MN",
                    "forward V_DB",
                    "",
                    0.4,
                    0.1,
                    None,
                    "",
                )
            }],
            ..Default::default()
        },
    );
    let parent_fb = ws.write_proto(
        "_main/parent_fb.binpb",
        &VoltagesReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            device_count: 1,
            latchup_marked: true,
            states: vec!["dc".into()],
            terminals: vec![VoltageFinding {
                local_item: "MN: forward V_DB".into(),
                ..vf(
                    "X1/MN: forward V_DB",
                    "X1/MN",
                    "forward V_DB",
                    "",
                    0.35,
                    0.1,
                    None,
                    "X1",
                )
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_v}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=voltages".into(),
            format!("--report={parent_fb}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_fb}"),
        ],
        None,
        None,
    );
    assert_eq!(
        status, 1,
        "unstated forward-biased junction must fail parent:\n{stdout}"
    );

    // 4. Hot carriers: aging_critical_from_child true inherits, false fails.
    let hc_f = |item: &str, val: f64| HotCarrierFinding {
        item: item.into(),
        value: val,
        limit: 1.0,
        ratio: val,
        beyond_v: (val - 1.0).max(0.0),
        over: val > 1.0,
        state: "act".into(),
        condition: "tt".into(),
        ..Default::default()
    };
    let child_hc = ws.write_proto(
        "_main/child_hc.binpb",
        &HotCarriersReport {
            cell: "child".into(),
            pdk: "toy".into(),
            declared: vec!["the activity act".into()],
            mosfets: 1,
            fraction: 0.5,
            na_per_square: 100.0,
            aging_critical: vec!["MN".into()],
            devices: vec![HotCarrierDevice {
                device: "MN".into(),
                device_class: "core".into(),
                kind: "nmos".into(),
                aging_critical: MessageField::some(hc_f("MN: aging-critical", 1.5)),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let parent_hc = |from_child: bool| HotCarriersReport {
        cell: "parent".into(),
        pdk: "toy".into(),
        declared: vec!["the activity act".into()],
        mosfets: 1,
        fraction: 0.5,
        na_per_square: 100.0,
        aging_critical: vec!["X1/MN".into()],
        devices: vec![HotCarrierDevice {
            device: "X1/MN".into(),
            device_class: "core".into(),
            kind: "nmos".into(),
            instance: "X1".into(),
            field: "c1".into(),
            child: "//b:child".into(),
            local_device: "MN".into(),
            aging_critical_from_child: from_child,
            aging_critical: MessageField::some(hc_f("X1/MN: aging-critical", 1.4)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_hc_ok = ws.write_proto("_main/parent_hc_ok.binpb", &parent_hc(true));
    let parent_hc_own = ws.write_proto("_main/parent_hc_own.binpb", &parent_hc(false));
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_hc}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=hot_carriers".into(),
            format!("--report={parent_hc_ok}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_hc}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(
        stdout.contains("hot_carriers: takes `//b:child` (X1) as its own sign-off judges it"),
        "stdout={stdout}"
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_hc}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=hot_carriers".into(),
            format!("--report={parent_hc_own}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_hc}"),
        ],
        None,
        None,
    );
    assert_eq!(
        status, 1,
        "parent-stated aging_critical must not inherit:\n{stdout}"
    );

    // 5. Remaining participating pool checks: resistor_currents, preferred_resistor_currents, poly_currents, narrow_poly, high_voltage_wells.
    let child_rc = ws.write_proto(
        "_main/child_rc.binpb",
        &ResistorCurrentsReport {
            cell: "child".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            resistor_count: 1,
            states: vec!["dc".into()],
            resistors: vec![ResistorCurrentFinding {
                item: "R1".into(),
                device_class: "poly".into(),
                width_um: 1.0,
                ma_per_um: 0.6,
                limit_ma_per_um: 0.5,
                ratio: 1.2,
                beyond_ma_per_um: 0.1,
                over: true,
                state: "dc".into(),
                condition: "tt".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let parent_rc = ws.write_proto(
        "_main/parent_rc.binpb",
        &ResistorCurrentsReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            resistor_count: 1,
            states: vec!["dc".into()],
            resistors: vec![ResistorCurrentFinding {
                item: "X1/R1".into(),
                device_class: "poly".into(),
                width_um: 1.0,
                ma_per_um: 0.55,
                limit_ma_per_um: 0.5,
                ratio: 1.1,
                beyond_ma_per_um: 0.05,
                over: true,
                state: "dc".into(),
                condition: "tt".into(),
                instance: "X1".into(),
                field: "c1".into(),
                child: "//b:child".into(),
                local_item: "R1".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    for (check, list) in [
        ("resistor_currents", &list_rc),
        ("preferred_resistor_currents", &list_prc),
    ] {
        let (status, stdout, stderr) = ws.run_judge(
            &[
                format!("--pdk-list={list}"),
                "--block=//b:parent".into(),
                format!("--self-inputs={empty_inputs}"),
                format!("--child-inputs=c1|//b:child|{empty_inputs}"),
                format!("--entry={check}"),
                format!("--report={parent_rc}"),
                format!("--signoff-report={parent_signoff}"),
                format!("--child-report=c1|{child_rc}"),
            ],
            None,
            None,
        );
        assert_eq!(status, 0, "{check}: stdout={stdout}\nstderr={stderr}");
        assert!(
            stdout.contains(&format!(
                "{check}: takes `//b:child` (X1) as its own sign-off judges it"
            )),
            "{check}: stdout={stdout}"
        );
    }

    let child_poly = ws.write_proto(
        "_main/child_poly.binpb",
        &PolyCurrentsReport {
            cell: "child".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            poly_shapes: 1,
            states: vec!["dc".into()],
            least_um: 0.15,
            drop_limit_mv: 50.0,
            nets: vec![PolyNet {
                item: "g".into(),
                limit: 0.5,
                ratio: 1.4,
                over: true,
                runs: vec![PolyRun {
                    ma_per_um: 0.7,
                    narrowest_um: 0.18,
                    drop_mv: 60.0,
                    critical: true,
                    ratio: 1.4,
                    over: true,
                    state: "dc".into(),
                    condition: "tt".into(),
                    local_shapes: vec![rect(0, 0, 180, 1000)],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let parent_poly = ws.write_proto(
        "_main/parent_poly.binpb",
        &PolyCurrentsReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            poly_shapes: 1,
            states: vec!["dc".into()],
            least_um: 0.15,
            drop_limit_mv: 50.0,
            nets: vec![PolyNet {
                item: "sig".into(),
                limit: 0.5,
                ratio: 1.3,
                over: true,
                runs: vec![PolyRun {
                    ma_per_um: 0.65,
                    narrowest_um: 0.20,
                    drop_mv: 55.0,
                    critical: true,
                    ratio: 1.3,
                    over: true,
                    state: "dc".into(),
                    condition: "tt".into(),
                    instance: "X1".into(),
                    field: "c1".into(),
                    child: "//b:child".into(),
                    instance_net: "g".into(),
                    local_shapes: vec![rect(0, 0, 180, 1000)],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    for (check, list) in [("poly_currents", &list_poly), ("narrow_poly", &list_np)] {
        let (status, stdout, stderr) = ws.run_judge(
            &[
                format!("--pdk-list={list}"),
                "--block=//b:parent".into(),
                format!("--self-inputs={empty_inputs}"),
                format!("--child-inputs=c1|//b:child|{empty_inputs}"),
                format!("--entry={check}"),
                format!("--report={parent_poly}"),
                format!("--signoff-report={parent_signoff}"),
                format!("--child-report=c1|{child_poly}"),
            ],
            None,
            None,
        );
        assert_eq!(status, 0, "{check}: stdout={stdout}\nstderr={stderr}");
        assert!(
            stdout.contains(&format!(
                "{check}: takes `//b:child` (X1) as its own sign-off judges it"
            )),
            "{check}: stdout={stdout}"
        );
    }

    let hv_rule = HighVoltageWellRule {
        well: "nwell".into(),
        marker: "hv".into(),
        above: MessageField::some(Quantity {
            value: Some(1.8),
            unit: Some("V".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let child_hvw = ws.write_proto(
        "_main/child_hvw.binpb",
        &HighVoltageWellsReport {
            cell: "child".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            well_count: 1,
            states: vec!["dc".into()],
            rule: MessageField::some(hv_rule.clone()),
            wells: vec![WellFinding {
                item: "vdd".into(),
                volts: 3.3,
                above_v: 1.8,
                beyond_v: 1.5,
                high: true,
                wells: 1,
                marked: 0,
                falls_short: true,
                parts: vec![WellPart {
                    local_net: "vdd".into(),
                    rects: vec![rect(0, 0, 1000, 1000)],
                    marked: false,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let parent_hvw = ws.write_proto(
        "_main/parent_hvw.binpb",
        &HighVoltageWellsReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            well_count: 1,
            states: vec!["dc".into()],
            rule: MessageField::some(hv_rule),
            wells: vec![WellFinding {
                item: "vdd_top".into(),
                volts: 3.2,
                above_v: 1.8,
                beyond_v: 1.4,
                high: true,
                wells: 1,
                marked: 0,
                falls_short: true,
                parts: vec![WellPart {
                    instance: "X1".into(),
                    field: "c1".into(),
                    child: "//b:child".into(),
                    local_net: "vdd".into(),
                    rects: vec![rect(0, 0, 1000, 1000)],
                    marked: false,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_hvw}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=high_voltage_wells".into(),
            format!("--report={parent_hvw}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_hvw}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(
        stdout.contains("high_voltage_wells: takes `//b:child` (X1) as its own sign-off judges it"),
        "stdout={stdout}"
    );

    // 6. Diode bias NEVER inherits: a child's forward-biased diode fails parent too.
    let parent_diode = ws.write_proto(
        "_main/parent_diode.binpb",
        &DiodeBiasReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state dc".into()],
            diodes: 1,
            states: vec!["dc".into()],
            findings: vec![DiodeFinding {
                item: "X1/D1".into(),
                volts: 0.7,
                limit_v: 0.5,
                ratio: 1.4,
                beyond_v: 0.2,
                over: true,
                state: "dc".into(),
                condition: "tt".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_db}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=diode_bias".into(),
            format!("--report={parent_diode}"),
            format!("--signoff-report={parent_signoff}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "diode_bias must never inherit:\n{stdout}");
    assert!(!stdout.contains("diode_bias: takes"), "stdout={stdout}");
}

#[test]
fn step_5_child_signoff_report_argument_validation() {
    let base = vec![
        "--pdk-list=list.binpb".to_owned(),
        "--block=//b:parent".to_owned(),
        "--self-inputs=self.binpb".to_owned(),
        "--child-inputs=c1|//b:child|c1.binpb".to_owned(),
        "--entry=drc".to_owned(),
        "--child-signoff-report=c1|c1_so.binpb".to_owned(),
    ];
    let parsed = parse_slice(&base).expect("valid --child-signoff-report");
    assert_eq!(parsed.entries[0].child_signoff_reports.len(), 1);
    assert_eq!(parsed.entries[0].child_signoff_reports[0].field, "c1");
    assert_eq!(
        parsed.entries[0].child_signoff_reports[0].path,
        "c1_so.binpb"
    );

    // Before --entry refused.
    let before = vec![
        "--pdk-list=list.binpb".to_owned(),
        "--block=//b:parent".to_owned(),
        "--child-signoff-report=c1|c1_so.binpb".to_owned(),
    ];
    assert!(
        parse_slice(&before)
            .unwrap_err()
            .contains("give --entry=<key> first")
    );

    // Duplicate field refused.
    let mut dup = base.clone();
    dup.push("--child-signoff-report=c1|other.binpb".to_owned());
    assert!(parse_slice(&dup).unwrap_err().contains("given already"));

    // Missing --child-inputs for field refused.
    let no_ci = vec![
        "--pdk-list=list.binpb".to_owned(),
        "--block=//b:parent".to_owned(),
        "--self-inputs=self.binpb".to_owned(),
        "--entry=drc".to_owned(),
        "--child-signoff-report=c1|c1_so.binpb".to_owned(),
    ];
    assert!(
        parse_slice(&no_ci)
            .unwrap_err()
            .contains("requires --child-inputs for c1")
    );

    // --circuit-only refused.
    let circ = vec![
        "--pdk-list=list.binpb".to_owned(),
        "--block=//b:parent".to_owned(),
        "--circuit-only".to_owned(),
        "--entry=drc".to_owned(),
        "--child-signoff-report=c1|c1_so.binpb".to_owned(),
    ];
    assert!(
        parse_slice(&circ)
            .unwrap_err()
            .contains("--child-signoff-report cannot be used with --circuit-only")
    );
}

#[test]
fn step_5_drc_package_deck_guideline_and_g13_inheritance() {
    use cell_rust_proto::ledare::Rect as CellRect;
    use drc_proto::drc::{Place as DrcPlace, Rule as DrcRule, Violation as DrcViolation};
    use drc_report_rust_proto::ledare::{DirectPlacement, GuidelineOrigin};
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use placement_transform_rust_proto::ledare::PlacementTransform;
    use report_rust_proto::ledare::{G13LineFinding, RemovedFill, TestedChild};

    let mut ws = Workspace::new("step5_drc_guidelines");
    let manifest = ws.write_toy_pdk(0, &[], PackageGuidelines::default(), true);
    let decks = ws.write_proto(
        "_main/toy_decks.binpb",
        &ConfiguredDecks {
            pdk: "toy".into(),
            decks: vec![ConfiguredDeck {
                id: "klayout_drc".into(),
                runner: Some(Runner::KlayoutDrc(Box::new(KlayoutDrc {
                    source: Some(KlayoutSource::Deck("toy.drc".into())),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let list_path = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![CheckEntry {
                key: "drc".into(),
                kind: Some(CheckKind::Tool(Box::new(CheckTool {
                    shape: CheckToolShape::CHECK_TOOL_SHAPE_DRC.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let empty_inputs = ws.write_proto("_main/inputs.binpb", &EffectiveInputs::default());

    let klayout_deck = DrcDeck {
        kind: 2.into(),
        deck: "toy.drc".into(),
        ..Default::default()
    };
    let child_drc = ws.write_proto(
        "_main/child_drc.binpb",
        &DrcReport {
            pdk: "toy".into(),
            cell: "child_c".into(),
            decks: vec![klayout_deck.clone()],
            guidelines: vec![DrcRule {
                name: "PL.3b_LV".into(),
                guideline: "PL.3b".into(),
                kind: 1.into(),
                violations: vec![DrcViolation {
                    places: vec![DrcPlace {
                        cell: "child_c".into(),
                        role: "marker".into(),
                        value: "box: (0.1,0.2;0.3,0.4)".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            guideline_findings: 1,
            guideline_origins: vec![GuidelineOrigin {
                source: 2.into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let child_g13 = G13LineFinding {
        cell: "child_c".into(),
        net: "n1".into(),
        layer: "m1".into(),
        line: Some(CellRect {
            x0: 0,
            y0: 0,
            x1: 230,
            y1: 1000,
            ..Default::default()
        })
        .into(),
        target_width_nm: 300,
        drawn_width_nm: 230,
        kind: cell_rust_proto::ledare::RelaxedKind::RELAXED_WIDTH.into(),
        ..Default::default()
    };
    let child_so = ws.write_proto(
        "_main/child_so.binpb",
        &SignoffReport {
            pdk: "toy".into(),
            cell: "child_c".into(),
            g13_lines: vec![child_g13.clone()],
            ..Default::default()
        },
    );

    // Parent places child_c at XC with rot=180, mirror=true, translate=(1000, 2000).
    // Child box (100,200;300,400) nm maps to (700,2200;900,2400) nm = (0.7,2.2;0.9,2.4) um.
    let parent_drc = ws.write_proto(
        "_main/parent_drc.binpb",
        &DrcReport {
            pdk: "toy".into(),
            cell: "parent_c".into(),
            decks: vec![klayout_deck.clone()],
            guidelines: vec![DrcRule {
                name: "PL.3b_LV".into(),
                guideline: "PL.3b".into(),
                kind: 1.into(),
                violations: vec![DrcViolation {
                    places: vec![DrcPlace {
                        cell: "parent_c".into(),
                        role: "marker".into(),
                        value: "box: (0.7,2.2;0.9,2.4)".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            guideline_findings: 1,
            guideline_origins: vec![GuidelineOrigin {
                source: 2.into(),
                ..Default::default()
            }],
            placements: vec![DirectPlacement {
                instance: "XC".into(),
                cell: "child_c".into(),
                transform: Some(PlacementTransform {
                    x: 1000,
                    y: 2000,
                    rotation: 180,
                    mirror: true,
                    ..Default::default()
                })
                .into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let parent_so = ws.write_proto(
        "_main/parent_so.binpb",
        &SignoffReport {
            pdk: "toy".into(),
            cell: "parent_c".into(),
            tested_children: vec![TestedChild {
                instance: "XC".into(),
                field: "c1".into(),
                target: "//b:child".into(),
                ..Default::default()
            }],
            g13_lines: vec![child_g13.clone()],
            ..Default::default()
        },
    );

    // 1. Clean parent inherits BOTH PL.3b (1) and G13 (1) -> passes with 2 inherited.
    let (status, stdout, stderr) = ws.run_judge(
        &[
            format!("--pdk-list={list_path}"),
            "--block=//b:parent".into(),
            format!("--pdk-manifest={manifest}"),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=drc".into(),
            format!("--report={parent_drc}"),
            format!("--decks={decks}"),
            format!("--config={TOY_JUDGE}"),
            format!("--signoff-report={parent_so}"),
            format!("--child-report=c1|{child_drc}"),
            format!("--child-signoff-report=c1|{child_so}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(
        stdout.contains(
            "drc: takes `//b:child` (XC) as its own sign-off judges it (2 findings inherited)"
        ),
        "stdout={stdout}"
    );

    // 2. Stale parent declines for PL.3b and G13 fail naming `//b:child`.
    let stale_declines = ws.write_proto(
        "_main/stale_declines.binpb",
        &GuidelineDeclines {
            declines: vec![
                ExtractedGuideline {
                    guideline: "PL.3b".into(),
                    why: "restated".into(),
                    outputs: vec![GuidelineOutput {
                        name: Some("PL.3b_LV".into()),
                        count: Some(1),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                ExtractedGuideline {
                    guideline: "G13".into(),
                    why: "restated".into(),
                    outputs: vec![GuidelineOutput {
                        name: Some("G13_m1".into()),
                        count: Some(1),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_path}"),
            "--block=//b:parent".into(),
            format!("--pdk-manifest={manifest}"),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=drc".into(),
            format!("--report={parent_drc}"),
            format!("--decks={decks}"),
            format!("--config={TOY_JUDGE}"),
            format!("--listed-guidelines={stale_declines}"),
            format!("--signoff-report={parent_so}"),
            format!("--child-report=c1|{child_drc}"),
            format!("--child-signoff-report=c1|{child_so}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "stale declines must fail:\n{stdout}");
    assert!(
        stdout.contains(
            "PL.3b: decline has no own findings, which is `//b:child`'s, as its own sign-off \
             finds it; remove it"
        ),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains(
            "G13: decline has no own findings, which is `//b:child`'s, as its own sign-off \
             finds it; remove it"
        ),
        "stdout={stdout}"
    );

    // 3. Pruned fill on XC blocks PL.3b (fails parent!) while G13 still inherits (1 finding).
    let parent_so_pruned = ws.write_proto(
        "_main/parent_so_pruned.binpb",
        &SignoffReport {
            pdk: "toy".into(),
            cell: "parent_c".into(),
            tested_children: vec![TestedChild {
                instance: "XC".into(),
                field: "c1".into(),
                target: "//b:child".into(),
                ..Default::default()
            }],
            removed_fill: vec![RemovedFill {
                path: "XC".into(),
                ..Default::default()
            }],
            g13_lines: vec![child_g13],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_path}"),
            "--block=//b:parent".into(),
            format!("--pdk-manifest={manifest}"),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=drc".into(),
            format!("--report={parent_drc}"),
            format!("--decks={decks}"),
            format!("--config={TOY_JUDGE}"),
            format!("--signoff-report={parent_so_pruned}"),
            format!("--child-report=c1|{child_drc}"),
            format!("--child-signoff-report=c1|{child_so}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "pruned fill must block PL.3b:\n{stdout}");
    assert!(
        stdout.contains("PL.3b: 1 undeclined guideline finding(s)"),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains(
            "drc: takes `//b:child` (XC) as its own sign-off judges it (1 finding inherited)"
        ),
        "stdout={stdout}"
    );

    // 4. Configured `relaxed_widths` (DFM.2) and `end_pads` (DMF.5) stay
    // conservatively parent-owned even when matching the child's standalone
    // DRC markers.
    let pkg_cfg = ws.write_proto(
        "_main/pkg_judge.binpb",
        &DrcJudgeConfig {
            package_guidelines: Some(PackageGuidelines {
                relaxed_widths: vec!["DFM.2".into()],
                end_pads: vec!["DMF.5".into()],
                ..Default::default()
            })
            .into(),
            ..Default::default()
        },
    );
    let child_dfm_drc = ws.write_proto(
        "_main/child_dfm_drc.binpb",
        &DrcReport {
            pdk: "toy".into(),
            cell: "child_c".into(),
            decks: vec![klayout_deck.clone()],
            guidelines: vec![
                DrcRule {
                    name: "DFM.2_Metal1".into(),
                    guideline: "DFM.2".into(),
                    kind: 1.into(),
                    violations: vec![DrcViolation {
                        places: vec![DrcPlace {
                            cell: "child_c".into(),
                            role: "marker".into(),
                            value: "box: (0,0;0.23,1)".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                DrcRule {
                    name: "DMF.5_Via1_Metal1".into(),
                    guideline: "DMF.5".into(),
                    kind: 1.into(),
                    violations: vec![DrcViolation {
                        places: vec![DrcPlace {
                            cell: "child_c".into(),
                            role: "marker".into(),
                            value: "box: (0,0;0.26,0.26)".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            guideline_findings: 2,
            guideline_origins: vec![
                GuidelineOrigin {
                    source: 2.into(),
                    ..Default::default()
                };
                2
            ],
            ..Default::default()
        },
    );
    let parent_dfm_drc = ws.write_proto(
        "_main/parent_dfm_drc.binpb",
        &DrcReport {
            pdk: "toy".into(),
            cell: "parent_c".into(),
            decks: vec![klayout_deck],
            guidelines: vec![
                DrcRule {
                    name: "DFM.2_Metal1".into(),
                    guideline: "DFM.2".into(),
                    kind: 1.into(),
                    violations: vec![DrcViolation {
                        places: vec![DrcPlace {
                            cell: "parent_c".into(),
                            role: "marker".into(),
                            value: "box: (1,2;1.23,3)".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                DrcRule {
                    name: "DMF.5_Via1_Metal1".into(),
                    guideline: "DMF.5".into(),
                    kind: 1.into(),
                    violations: vec![DrcViolation {
                        places: vec![DrcPlace {
                            cell: "parent_c".into(),
                            role: "marker".into(),
                            value: "box: (1,2;1.26,2.26)".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            guideline_findings: 2,
            guideline_origins: vec![
                GuidelineOrigin {
                    source: 2.into(),
                    ..Default::default()
                };
                2
            ],
            placements: vec![DirectPlacement {
                instance: "XC".into(),
                cell: "child_c".into(),
                transform: Some(PlacementTransform {
                    x: 1000,
                    y: 2000,
                    rotation: 0,
                    mirror: false,
                    ..Default::default()
                })
                .into(),
                subtree_cells: vec!["child_c".into()],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let parent_so_no_g13 = ws.write_proto(
        "_main/parent_so_no_g13.binpb",
        &SignoffReport {
            pdk: "toy".into(),
            cell: "parent_c".into(),
            tested_children: vec![TestedChild {
                instance: "XC".into(),
                field: "c1".into(),
                target: "//b:child".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_path}"),
            "--block=//b:parent".into(),
            format!("--pdk-manifest={manifest}"),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=drc".into(),
            format!("--report={parent_dfm_drc}"),
            format!("--decks={decks}"),
            format!("--config={pkg_cfg}"),
            format!("--signoff-report={parent_so_no_g13}"),
            format!("--child-report=c1|{child_dfm_drc}"),
            format!("--child-signoff-report=c1|{child_so}"),
        ],
        None,
        None,
    );
    assert_eq!(status, 1, "DFM.2 & DMF.5 must stay parent-owned:\n{stdout}");
    assert!(
        stdout.contains("DFM.2: 1 undeclined guideline finding(s)"),
        "stdout={stdout}"
    );
    assert!(
        stdout.contains("DMF.5: 1 undeclined guideline finding(s)"),
        "stdout={stdout}"
    );
    assert!(!stdout.contains("drc: takes"), "stdout={stdout}");
}

/// Matching's guideline shortfalls name `guideline_declines` (both
/// `non_minimum_size` and the PDK's `guideline_matching_rules`), rule
/// shortfalls keep `known_violations`, and the pasteable `guideline_decline`
/// entry validates against the real PDK list and passes on re-run.
#[test]
fn matching_entry_to_paste_is_valid_and_accepted() {
    use ledare_exceptions::{PdkChecks, TargetSpec, ValidationContext};
    use matching_report_rust_proto::ledare::{MatchingGroup, MatchingReport, MatchingRule};
    use std::collections::{BTreeMap, BTreeSet};

    for (pdk, (_, list), expected_guideline_items) in [
        (
            "gf180mcuD",
            gf180mcud_list(),
            vec!["MNSN+MNSP: non_minimum_size", "M1+M2: same_well"],
        ),
        (
            "sky130A",
            sky130a_list(),
            vec!["MNSN+MNSP: non_minimum_size"],
        ),
    ] {
        let mut ws = Workspace::new(&format!("matching_entry_to_paste_{pdk}"));
        let report_rloc = ws.write_proto(
            "_main/matching.binpb",
            &MatchingReport {
                cell: "charge_pump".into(),
                pdk: pdk.into(),
                groups: vec![
                    MatchingGroup {
                        name: "MNSN+MNSP".into(),
                        level: "precise".into(),
                        meets: "none".into(),
                        members: vec!["MNSN".into(), "MNSP".into()],
                        rules: vec![MatchingRule {
                            rule: "non_minimum_size".into(),
                            value: 1.25,
                            limit: 2.0,
                            passed: false,
                            detail: "the L of MNSN and MNSP, 0.35 um, 1.25 times the least".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    MatchingGroup {
                        name: "M1+M2".into(),
                        level: "moderate".into(),
                        meets: "none".into(),
                        members: vec!["M1".into(), "M2".into()],
                        rules: vec![
                            MatchingRule {
                                rule: "same_well".into(),
                                value: 1.0,
                                limit: 0.0,
                                passed: false,
                                detail: "in 2 wells".into(),
                                ..Default::default()
                            },
                            MatchingRule {
                                rule: "end_dummies".into(),
                                value: 1.0,
                                limit: 0.0,
                                passed: false,
                                detail: "1 missing".into(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        );
        let run = |ws: &Workspace, listed: Option<&str>| {
            let mut argv = vec!["matching".into(), format!("--report={report_rloc}")];
            if let Some(rloc) = listed {
                argv.push(format!("--listed=matching|{rloc}"));
            }
            for rule in &list.guideline_matching_rules {
                argv.push(format!("--guideline-rule={rule}"));
            }
            ws.run_reading(&argv)
        };

        let (status, stdout, stderr) = run(&ws, None);
        assert_eq!(status, 1, "{pdk}:\nstdout={stdout}\nstderr={stderr}");
        assert!(
            stdout.contains(&format!(
                "MNSN+MNSP: non_minimum_size falls short, which guideline_declines doesn't \
                     list for matching on {pdk}"
            )),
            "{pdk}: {stdout}"
        );
        let same_well_section = if pdk == "gf180mcuD" {
            "guideline_declines"
        } else {
            "known_violations"
        };
        assert!(
            stdout.contains(&format!(
                "M1+M2: same_well falls short, which {same_well_section} doesn't list for \
                 matching on {pdk}"
            )),
            "{pdk}: {stdout}"
        );
        assert!(
            stdout.contains(&format!(
                "M1+M2: end_dummies falls short, which known_violations doesn't list for matching \
                 on {pdk}"
            )),
            "{pdk}: {stdout}"
        );
        let pasted = entries_to_paste(&stdout);
        assert_eq!(pasted.len(), 1, "{pdk}: {stdout}");
        let expected_items = expected_guideline_items
            .iter()
            .map(|item| format!("item {{ name: \"{item}\" }}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            pasted[0],
            format!(
                "guideline_decline {{ check: \"matching\" pdk: \"{pdk}\" target: \"<target>\" \
                 why: \"<why>\" {expected_items} }}"
            ),
            "{pdk}"
        );

        // Paste the emitted guideline_decline plus known_violation entries for
        // the rule shortfalls, validate against the real PDK list, and re-run.
        let mut rule_items = vec!["item { name: \"M1+M2: end_dummies\" }"];
        if pdk == "sky130A" {
            rule_items.push("item { name: \"M1+M2: same_well\" }");
        }
        let text = format!(
            "target: \"t\"\n{}\nknown_violation {{ check: \"matching\" pdk: \"{pdk}\" target: \
             \"t\" why: \"rule test\" {} }}\n",
            pasted[0]
                .replace("\"<target>\"", "\"t\"")
                .replace("\"<why>\"", "\"guideline test\""),
            rule_items.join(" ")
        );
        let pdk_checks = BTreeMap::from([(
            pdk.to_string(),
            PdkChecks::from_pdk_list(&list).expect("PDK checks"),
        )]);
        let readers = BTreeMap::from([("t".to_string(), TargetSpec::new([pdk]))]);
        let known_pdks = BTreeSet::from([pdk.to_string()]);
        let ctx = ValidationContext {
            source: "pasted_matching_exceptions.txtpb",
            target: "t",
            readers: &readers,
            pdk_checks: &pdk_checks,
            known_pdks: Some(&known_pdks),
            unfinished_pdks: &BTreeSet::new(),
            item_checks: None,
            estimates: None,
        };
        let extracted = ledare_exceptions::parse_and_extract(&text, &ctx)
            .unwrap_or_else(|refused| panic!("{pdk}:\n{text}\n{refused}"));
        let matching_rloc = ws.write_proto(
            "_main/matching_exc.binpb",
            &extracted.checks[&(pdk.to_string(), "matching".to_string())],
        );
        let (status, stdout, stderr) = run(&ws, Some(&matching_rloc));
        assert_eq!(status, 0, "{pdk}:\nstdout={stdout}\nstderr={stderr}");
        assert!(entries_to_paste(&stdout).is_empty(), "{pdk}: {stdout}");
    }
}

/// Pool guideline checks (`preferred_resistor_currents` on sky130A and
/// `narrow_poly` on gf180mcuD) name `guideline_declines` and print pasteable
/// `guideline_decline` entries that validate against the real PDK lists and
/// pass on re-run.
#[test]
fn pool_entries_to_paste_are_valid_and_accepted() {
    use ledare_exceptions::{PdkChecks, TargetSpec, ValidationContext};
    use poly_currents_report_rust_proto::ledare::{PolyCurrentsReport, PolyNet, PolyRun};
    use resistor_currents_report_rust_proto::ledare::ResistorCurrentFinding;
    use std::collections::{BTreeMap, BTreeSet};

    // 1. sky130A `preferred_resistor_currents`
    {
        let (bytes, list) = sky130a_list();
        let mut ws = Workspace::new("pool_paste_preferred_resistors");
        let list_rloc = ws.write_bytes("_main/sky130_list.binpb", &bytes);
        let report_rloc = ws.write_proto(
            "_main/pref_res.binpb",
            &ResistorCurrentsReport {
                cell: "bias".into(),
                pdk: "sky130A".into(),
                source: "SkyWater device details".into(),
                guideline: true,
                declared: vec!["the DC state typical".into()],
                states: vec!["typical".into()],
                conditions: "tt".into(),
                resistor_count: 1,
                resistors: vec![ResistorCurrentFinding {
                    item: "R1".into(),
                    width_um: 0.7,
                    ma: 0.406,
                    ma_per_um: 0.58,
                    limit_ma_per_um: 0.5,
                    ratio: 1.161,
                    over: true,
                    state: "typical".into(),
                    condition: "tt".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        let run = |ws: &Workspace, listed: Option<&str>| {
            let mut argv = vec![
                format!("--pdk-list={list_rloc}"),
                "--block=//b:bias".into(),
                "--entry=preferred_resistor_currents".into(),
                format!("--report={report_rloc}"),
            ];
            if let Some(rloc) = listed {
                argv.push(format!("--listed=preferred_resistor_currents|{rloc}"));
            }
            ws.run_judge(&argv, Some("preferred_resistor_currents"), None)
        };
        let (status, stdout, _) = run(&ws, None);
        assert_eq!(status, 1, "{stdout}");
        assert!(
            stdout.contains(
                "R1 is over its figure, which guideline_declines doesn't list on sky130A"
            ),
            "{stdout}"
        );
        let pasted = entries_to_paste(&stdout);
        assert_eq!(
            pasted,
            [
                "guideline_decline { check: \"preferred_resistor_currents\" pdk: \"sky130A\" \
                 target: \"<target>\" why: \"<why>\" item { name: \"R1\" at_most: 1.17 } }"
            ],
            "{stdout}"
        );
        let text = format!(
            "target: \"t\"\n{}\n",
            pasted[0]
                .replace("\"<target>\"", "\"t\"")
                .replace("\"<why>\"", "\"verified preferred current\"")
        );
        let pdk_checks = BTreeMap::from([(
            "sky130A".to_string(),
            PdkChecks::from_pdk_list(&list).expect("sky130A checks"),
        )]);
        let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(["sky130A"]))]);
        let known_pdks = BTreeSet::from(["sky130A".to_string()]);
        let ctx = ValidationContext {
            source: "pasted_pool_exceptions.txtpb",
            target: "t",
            readers: &readers,
            pdk_checks: &pdk_checks,
            known_pdks: Some(&known_pdks),
            unfinished_pdks: &BTreeSet::new(),
            item_checks: None,
            estimates: None,
        };
        let extracted = ledare_exceptions::parse_and_extract(&text, &ctx)
            .unwrap_or_else(|refused| panic!("{text}\n{refused}"));
        let exc_rloc = ws.write_proto(
            "_main/pref_res_exc.binpb",
            &extracted.checks[&(
                "sky130A".to_string(),
                "preferred_resistor_currents".to_string(),
            )],
        );
        let (status, stdout, _) = run(&ws, Some(&exc_rloc));
        assert_eq!(status, 0, "{stdout}");
        assert!(entries_to_paste(&stdout).is_empty(), "{stdout}");
    }

    // 2. gf180mcuD `narrow_poly`
    {
        let (bytes, list) = gf180mcud_list();
        let mut ws = Workspace::new("pool_paste_narrow_poly");
        let list_rloc = ws.write_bytes("_main/gf_list.binpb", &bytes);
        let report_rloc = ws.write_proto(
            "_main/narrow.binpb",
            &PolyCurrentsReport {
                cell: "bias".into(),
                pdk: "gf180mcuD".into(),
                source: "GF180MCU design manual".into(),
                guideline: true,
                declared: vec!["the DC state typical".into()],
                states: vec!["typical".into()],
                conditions: "tt".into(),
                poly_shapes: 1,
                least_um: 0.18,
                drop_limit_mv: 1.0,
                nets: vec![PolyNet {
                    item: "gate_bias".into(),
                    limit: 0.36,
                    ratio: 2.0,
                    over: true,
                    runs: vec![PolyRun {
                        narrowest_um: 0.18,
                        width_um: 0.18,
                        ma: 0.1,
                        ma_per_um: 0.5,
                        drop_mv: 2.0,
                        ratio: 2.0,
                        critical: true,
                        over: true,
                        state: "typical".into(),
                        condition: "tt".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        let run = |ws: &Workspace, listed: Option<&str>| {
            let mut argv = vec![
                format!("--pdk-list={list_rloc}"),
                "--block=//b:bias".into(),
                "--entry=narrow_poly".into(),
                format!("--report={report_rloc}"),
            ];
            if let Some(rloc) = listed {
                argv.push(format!("--listed=narrow_poly|{rloc}"));
            }
            ws.run_judge(&argv, Some("narrow_poly"), None)
        };
        let (status, stdout, _) = run(&ws, None);
        assert_eq!(status, 1, "{stdout}");
        assert!(
            stdout.contains(
                "gate_bias's poly is over its figure, which guideline_declines doesn't list on \
                 gf180mcuD"
            ),
            "{stdout}"
        );
        let pasted = entries_to_paste(&stdout);
        assert_eq!(
            pasted,
            [
                "guideline_decline { check: \"narrow_poly\" pdk: \"gf180mcuD\" target: \
                 \"<target>\" why: \"<why>\" item { name: \"gate_bias\" at_most: 2.00 } }"
            ],
            "{stdout}"
        );
        let text = format!(
            "target: \"t\"\n{}\n",
            pasted[0]
                .replace("\"<target>\"", "\"t\"")
                .replace("\"<why>\"", "\"narrow poly gate run\"")
        );
        let pdk_checks = BTreeMap::from([(
            "gf180mcuD".to_string(),
            PdkChecks::from_pdk_list(&list).expect("gf180mcuD checks"),
        )]);
        let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(["gf180mcuD"]))]);
        let known_pdks = BTreeSet::from(["gf180mcuD".to_string()]);
        let ctx = ValidationContext {
            source: "pasted_narrow_poly_exceptions.txtpb",
            target: "t",
            readers: &readers,
            pdk_checks: &pdk_checks,
            known_pdks: Some(&known_pdks),
            unfinished_pdks: &BTreeSet::new(),
            item_checks: None,
            estimates: None,
        };
        let extracted = ledare_exceptions::parse_and_extract(&text, &ctx)
            .unwrap_or_else(|refused| panic!("{text}\n{refused}"));
        let exc_rloc = ws.write_proto(
            "_main/narrow_exc.binpb",
            &extracted.checks[&("gf180mcuD".to_string(), "narrow_poly".to_string())],
        );
        let (status, stdout, _) = run(&ws, Some(&exc_rloc));
        assert_eq!(status, 0, "{stdout}");
        assert!(entries_to_paste(&stdout).is_empty(), "{stdout}");
    }
}

/// Pool checks honor `PdkList` `basis` and per-item `item_basis` (including
/// opted-out unmeasured items and excluding inherited child findings from
/// pasteable `guideline_decline` entries).
#[test]
fn pool_check_item_basis_and_inheritance_decline_entry() {
    use high_voltage_wells_report_rust_proto::ledare::{HighVoltageWellsReport, WellFinding};
    use resistor_currents_report_rust_proto::ledare::ResistorCurrentFinding;
    use std::collections::BTreeMap;

    let mut ws = Workspace::new("pool_item_basis_and_inheritance");
    let mut em_entry = tool_entry(
        "electromigration",
        CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
    );
    em_entry.shortfall_uses_figure = true;
    em_entry.item_basis =
        BTreeMap::from([("vdd: m1".into(), CheckBasis::CHECK_BASIS_GUIDELINE.into())]);
    let mut hvw_entry = tool_entry(
        "high_voltage_wells",
        CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
    );
    hvw_entry.basis = CheckBasis::CHECK_BASIS_GUIDELINE.into();
    hvw_entry.opt_out = true;
    let mut pref_entry = tool_entry(
        "preferred_resistor_currents",
        CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
    );
    pref_entry.basis = CheckBasis::CHECK_BASIS_GUIDELINE.into();
    pref_entry.shortfall_uses_figure = true;
    let list_rloc = ws.write_proto(
        "_main/list.binpb",
        &PdkList {
            name: "toy".into(),
            checks: vec![em_entry, hvw_entry, pref_entry],
            ..Default::default()
        },
    );

    // 1. EM with `item_basis` guideline override on `vdd: m1`, rule on `gnd: m1`.
    let em_rloc = ws.write_proto(
        "_main/em.binpb",
        &ElectromigrationReport {
            cell: "top".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state typical".into()],
            states: vec!["typical".into()],
            nets: vec![
                NetCurrent {
                    net: "vdd".into(),
                    layers: vec![LayerCurrent {
                        layer: "m1".into(),
                        worst: Some(WireCurrent {
                            limit_ma: 1.0,
                            ratio: 1.42,
                            value_ma: 1.42,
                            state: "typical".into(),
                            ..Default::default()
                        })
                        .into(),
                        over: vec![WireCurrent {
                            limit_ma: 1.0,
                            ratio: 1.42,
                            value_ma: 1.42,
                            state: "typical".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                NetCurrent {
                    net: "gnd".into(),
                    layers: vec![LayerCurrent {
                        layer: "m1".into(),
                        worst: Some(WireCurrent {
                            limit_ma: 1.0,
                            ratio: 1.5,
                            value_ma: 1.5,
                            state: "typical".into(),
                            ..Default::default()
                        })
                        .into(),
                        over: vec![WireCurrent {
                            limit_ma: 1.0,
                            ratio: 1.5,
                            value_ma: 1.5,
                            state: "typical".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:top".into(),
            "--entry=electromigration".into(),
            format!("--report={em_rloc}"),
        ],
        Some("electromigration"),
        None,
    );
    assert_eq!(status, 1, "{stdout}");
    assert!(
        stdout.contains("vdd: m1 is over its limit, which guideline_declines doesn't list on toy"),
        "{stdout}"
    );
    assert!(
        stdout.contains("gnd: m1 is over its limit, which known_violations doesn't list on toy"),
        "{stdout}"
    );
    assert_eq!(
        entries_to_paste(&stdout),
        [
            "guideline_decline { check: \"electromigration\" pdk: \"toy\" target: \"<target>\" \
             why: \"<why>\" item { name: \"vdd: m1\" at_most: 1.42 } }"
        ],
        "{stdout}"
    );

    // 2. Guideline `high_voltage_wells` when opted out with a stale listed item
    //    names `guideline_declines` in the unmeasured error.
    let hvw_rloc = ws.write_proto(
        "_main/hvw.binpb",
        &HighVoltageWellsReport {
            cell: "top".into(),
            pdk: "toy".into(),
            well_count: 1,
            wells: vec![WellFinding {
                item: "vhi".into(),
                falls_short: true,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let hvw_exc = ws.write_proto(
        "_main/hvw_exc.binpb",
        &CheckExceptions {
            check: "high_voltage_wells".into(),
            unchecked_why: Some("no operating point".into()),
            items: vec![ExtractedItem {
                name: "vhi".into(),
                why: "stale".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:top".into(),
            "--entry=high_voltage_wells".into(),
            format!("--report={hvw_rloc}"),
            format!("--listed=high_voltage_wells|{hvw_exc}"),
        ],
        Some("high_voltage_wells"),
        None,
    );
    assert_eq!(status, 1, "{stdout}");
    assert!(
        stdout.contains(
            "guideline_declines lists vhi, which the check doesn't measure on toy: no operating \
             point"
        ),
        "{stdout}"
    );
    assert!(entries_to_paste(&stdout).is_empty(), "{stdout}");

    // 3. Inherited child findings are excluded from parent's pasteable
    //    `guideline_decline` entry on `preferred_resistor_currents`.
    let empty_inputs = ws.write_proto(
        "_main/eff.binpb",
        &exceptions_rust_proto::ledare::EffectiveInputs::default(),
    );
    let parent_signoff = ws.write_proto(
        "_main/parent_so.binpb",
        &SignoffReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            tested_children: vec![report_rust_proto::ledare::TestedChild {
                instance: "X1".into(),
                field: "c1".into(),
                target: "//b:child".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let child_res = ws.write_proto(
        "_main/child_res.binpb",
        &ResistorCurrentsReport {
            cell: "child".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state typical".into()],
            states: vec!["typical".into()],
            conditions: "tt".into(),
            resistor_count: 1,
            resistors: vec![ResistorCurrentFinding {
                item: "R1".into(),
                width_um: 0.7,
                ma: 0.406,
                ma_per_um: 0.58,
                limit_ma_per_um: 0.5,
                ratio: 1.16,
                over: true,
                state: "typical".into(),
                condition: "tt".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let parent_res = ws.write_proto(
        "_main/parent_res.binpb",
        &ResistorCurrentsReport {
            cell: "parent".into(),
            pdk: "toy".into(),
            declared: vec!["the DC state typical".into()],
            states: vec!["typical".into()],
            conditions: "tt".into(),
            resistor_count: 2,
            resistors: vec![
                // Inherited from X1 at equal ratio -> must NOT appear in parent's paste!
                ResistorCurrentFinding {
                    item: "X1/R1".into(),
                    local_item: "R1".into(),
                    instance: "X1".into(),
                    field: "c1".into(),
                    child: "//b:child".into(),
                    width_um: 0.7,
                    ma: 0.406,
                    ma_per_um: 0.58,
                    limit_ma_per_um: 0.5,
                    ratio: 1.16,
                    over: true,
                    state: "typical".into(),
                    condition: "tt".into(),
                    ..Default::default()
                },
                // Parent's own resistor -> MUST appear in parent's paste!
                ResistorCurrentFinding {
                    item: "R_TOP".into(),
                    width_um: 0.7,
                    ma: 0.45,
                    ma_per_um: 0.64,
                    limit_ma_per_um: 0.5,
                    ratio: 1.28,
                    over: true,
                    state: "typical".into(),
                    condition: "tt".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:parent".into(),
            format!("--self-inputs={empty_inputs}"),
            format!("--child-inputs=c1|//b:child|{empty_inputs}"),
            "--entry=preferred_resistor_currents".into(),
            format!("--report={parent_res}"),
            format!("--signoff-report={parent_signoff}"),
            format!("--child-report=c1|{child_res}"),
        ],
        Some("preferred_resistor_currents"),
        None,
    );
    assert_eq!(status, 1, "{stdout}");
    assert_eq!(
        entries_to_paste(&stdout),
        [
            "guideline_decline { check: \"preferred_resistor_currents\" pdk: \"toy\" target: \
             \"<target>\" why: \"<why>\" item { name: \"R_TOP\" at_most: 1.28 } }"
        ],
        "{stdout}"
    );
}

/// An opted-out guideline sign-off check names `guideline_declines` when the
/// target still lists an item for it.
#[test]
fn opted_out_guideline_signoff_check_unmeasured_names_guideline_declines() {
    let mut ws = Workspace::new("opted_out_guideline_signoff");
    let mut opted = tool_entry("well_bias", CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF);
    opted.basis = CheckBasis::CHECK_BASIS_GUIDELINE.into();
    opted.opt_out = true;
    let list = PdkList {
        name: "toy".into(),
        checks: vec![opted],
        ..Default::default()
    };
    let list_rloc = ws.write_proto("_main/list.binpb", &list);
    let report_rloc = ws.write_proto(
        "_main/signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "toy".into(),
            ..Default::default()
        },
    );
    let listed = ws.write_proto(
        "_main/well_bias.binpb",
        &check_exceptions("well_bias", &[("nwell", "why", None)], Some("opted out")),
    );
    let (status, stdout, _) = ws.run_judge(
        &[
            format!("--pdk-list={list_rloc}"),
            "--block=//b:inv".into(),
            "--entry=well_bias".into(),
            format!("--report={report_rloc}"),
            format!("--listed=well_bias|{listed}"),
        ],
        Some("well_bias"),
        None,
    );
    assert_eq!(status, 1, "{stdout}");
    assert!(
        stdout.contains(
            "guideline_declines lists nwell, which the check doesn't measure on toy: opted out"
        ),
        "{stdout}"
    );
}
