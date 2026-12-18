// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Recorded tests of `signoff_judge` on recorded conformance/pool golden
//! reports across all check families: its sign-off entries held to the
//! verdicts that the answers program's whole-report mode gave the recorded
//! reports before it was deleted (`RECORDED_SIGNOFF_FAILURES`), and its DRC
//! and pool entries to today's `answers_program` (`answers_tests`) `drc` and
//! `reading_program` (`reading_tests`), using independently declared PDK
//! lists, real PDK descriptors, DRC decks and the DRC and sign-off tools'
//! configurations, and real exception inputs (estimate declines & overrides,
//! inherited opt-outs, guideline declines, known violations on unfinished
//! blocks, and circuit-only runs).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use answers_reading::ProblemKind::{StatedCuts, Unlisted};
use answers_reading::{Problem, ProblemKind};
use buffa::Message;
use drc_proto::drc::{Rule, Violation};
use drc_report_rust_proto::ledare::{DrcDeck, DrcReport, DrcRule, GuidelineOrigin};
use exceptions_rust_proto::ledare::{
    CheckExceptions, EstimateReasons, ExtractedEstimateDecline, ExtractedEstimateFigure,
    ExtractedEstimateOverride, ExtractedGuideline, ExtractedItem, GuidelineDeclines,
    GuidelineOutput,
};
use list_rust_proto::ledare::{
    CheckBasis, CheckEntry, CheckTool, CheckToolShape, PdkList, UnimplementedCheck,
    check_entry::Kind as CheckKind,
};
use manifest_rust_proto::ledare::{PdkManifest, pdk_manifest::PathKind};
use report_golden_rust_proto::ledare::ReportGoldens;
use report_rust_proto::ledare::{
    G13LineFinding, SignoffError, SignoffReport, StatedMatchedCuts, StatedSingleCuts,
};
use runfiles::{Runfiles, rlocation};
use signoff_judge::filter::Filter;
use signoff_judge::junit::{CaseOutcome, Suite};

const GF180_MANIFEST: &str = "_main/pdks/gf180mcuD/gf180mcuD_manifest.binpb";
const SKY130_MANIFEST: &str = "_main/pdks/sky130A/sky130A_manifest.binpb";
const GF180_DECKS: &str = "_main/third_party/drc/gf180mcuD/decks.binpb";
const SKY130_DECKS: &str = "_main/third_party/drc/sky130A/decks.binpb";
const GF180_JUDGE: &str = "_main/pdks/gf180mcuD/drc_tool_judge.binpb";
const SKY130_JUDGE: &str = "_main/pdks/sky130A/drc_tool_judge.binpb";
const GF180_SIGNOFF_CONFIG: &str = "_main/pdks/gf180mcuD/signoff_tool_config.binpb";
const SKY130_SIGNOFF_CONFIG: &str = "_main/pdks/sky130A/signoff_tool_config.binpb";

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

/// Test harness holding a runfiles manifest preloaded with both real PDKs'
/// descriptors, DRC deck configs, and the DRC and sign-off tools'
/// configurations.
struct Harness {
    dir: PathBuf,
    manifest: PathBuf,
    entries: Vec<(String, PathBuf)>,
    counter: usize,
}

impl Harness {
    fn new(name: &str) -> Self {
        let dir = directory(name);
        let mut h = Self {
            manifest: dir.join("MANIFEST"),
            dir,
            entries: Vec::new(),
            counter: 0,
        };
        for (pdk, prefix) in [("gf180mcuD", "GF180"), ("sky130A", "SKY130")] {
            let desc_rloc = format!("_main/pdks/{pdk}/{pdk}.binpb");
            let manifest_rloc = format!("_main/pdks/{pdk}/{pdk}_manifest.binpb");
            for (rloc, var) in [
                (desc_rloc.clone(), "DESCRIPTOR"),
                (format!("_main/third_party/drc/{pdk}/decks.binpb"), "DECKS"),
                (format!("_main/pdks/{pdk}/drc_tool_judge.binpb"), "JUDGE"),
                (
                    format!("_main/pdks/{pdk}/signoff_tool_config.binpb"),
                    "SIGNOFF_CONFIG",
                ),
            ] {
                h.entries
                    .push((rloc, load_runfile_path(&format!("{prefix}_{var}"))));
            }
            h.write_proto(
                &manifest_rloc,
                &PdkManifest {
                    name: pdk.into(),
                    path_kind: PathKind::RLOCATION_PATH.into(),
                    descriptor: desc_rloc,
                    ..Default::default()
                },
            );
        }
        h
    }

    fn write_bytes(&mut self, rloc: &str, bytes: &[u8]) -> String {
        let path = self.dir.join(rloc.replace('/', "_"));
        std::fs::write(&path, bytes).unwrap();
        if let Some(slot) = self.entries.iter_mut().find(|(r, _)| r == rloc) {
            slot.1 = path;
        } else {
            self.entries.push((rloc.to_owned(), path));
        }
        rloc.to_owned()
    }

    fn write_proto<M: Message>(&mut self, rloc: &str, msg: &M) -> String {
        self.write_bytes(rloc, &msg.encode_to_vec())
    }

    fn write_dir_file(&mut self, dir_rloc: &str, rel: &str, content: &str) -> String {
        let local = self.dir.join(dir_rloc.replace('/', "_"));
        std::fs::create_dir_all(&local).unwrap();
        std::fs::write(local.join(rel), content).unwrap();
        if !self.entries.iter().any(|(r, _)| r == dir_rloc) {
            self.entries.push((dir_rloc.to_owned(), local));
        }
        dir_rloc.to_owned()
    }

    fn flush_manifest(&self) -> String {
        let text: String = self
            .entries
            .iter()
            .map(|(r, p)| format!("{r} {}\n", p.display()))
            .collect();
        std::fs::write(&self.manifest, text).unwrap();
        self.manifest.display().to_string()
    }

    fn next_out_dir(&mut self) -> String {
        self.counter += 1;
        let d = self.dir.join(format!("out_{}", self.counter));
        std::fs::create_dir_all(&d).unwrap();
        d.display().to_string()
    }

    fn run_answers_full(&mut self, argv: &[String]) -> (i32, String) {
        let m = self.flush_manifest();
        let out = self.next_out_dir();
        let os: Vec<OsString> = argv.iter().map(OsString::from).collect();
        let ended = with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&m)),
                ("RUNFILES_DIR", None),
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out)),
            ],
            || answers_program::run(&os),
        );
        (
            ended.status,
            String::from_utf8_lossy(&ended.stdout).into_owned(),
        )
    }

    fn run_answers(&mut self, argv: &[String]) -> i32 {
        self.run_answers_full(argv).0
    }

    fn run_reading(&mut self, argv: &[String]) -> i32 {
        let m = self.flush_manifest();
        let out = self.next_out_dir();
        let os: Vec<OsString> = argv.iter().map(OsString::from).collect();
        with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&m)),
                ("RUNFILES_DIR", None),
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out)),
            ],
            || reading_program::run(&os).status,
        )
    }

    fn run_judge_raw(&mut self, argv: &[String]) -> (i32, String, String) {
        let m = self.flush_manifest();
        let out = self.next_out_dir();
        let os: Vec<OsString> = argv.iter().map(OsString::from).collect();
        let ended = with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&m)),
                ("RUNFILES_DIR", None),
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out)),
                ("TESTBRIDGE_TEST_ONLY", None),
                ("XML_OUTPUT_FILE", None),
            ],
            || signoff_judge::run(&os),
        );
        (
            ended.status,
            String::from_utf8_lossy(&ended.stdout).into_owned(),
            String::from_utf8_lossy(&ended.stderr).into_owned(),
        )
    }

    /// The judge on `argv` in the test's process, by `pdk_list`: its suite,
    /// each case with its outcome and, of a failing entry, the problems
    /// that its entry gave, each with its kind (`CaseOutcome::Failed`'s
    /// `signoff`).
    fn run_judge_suite(&mut self, pdk_list: &PdkList, argv: &[String]) -> Result<Suite, String> {
        let args = signoff_judge::arguments::parse_slice(argv)?;
        let outputs = PathBuf::from(self.next_out_dir());
        self.in_runfiles(|| {
            signoff_judge::judge_list(
                pdk_list,
                &args,
                &Filter::default(),
                &outputs,
                &mut Vec::new(),
            )
        })
        .map_err(|raised| raised.line())
    }

    /// `f` run in the harness's runfiles, as the judge's runs see them.
    fn in_runfiles<T>(&mut self, f: impl FnOnce() -> T) -> T {
        let m = self.flush_manifest();
        with_env(
            &[("RUNFILES_MANIFEST_FILE", Some(&m)), ("RUNFILES_DIR", None)],
            f,
        )
    }

    fn run_judge_filtered(&mut self, argv: &[String], filter: Option<&str>) -> (i32, Outcomes) {
        let m = self.flush_manifest();
        let out = self.next_out_dir();
        let xml = self.dir.join(format!("test_{}.xml", self.counter));
        let xml_s = xml.display().to_string();
        let os: Vec<OsString> = argv.iter().map(OsString::from).collect();
        let status = with_env(
            &[
                ("RUNFILES_MANIFEST_FILE", Some(&m)),
                ("RUNFILES_DIR", None),
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(&out)),
                ("TESTBRIDGE_TEST_ONLY", filter),
                ("XML_OUTPUT_FILE", Some(&xml_s)),
            ],
            || signoff_judge::run(&os).status,
        );
        (status, parse_outcomes(&xml))
    }

    fn run_judge(
        &mut self,
        argv: &[String],
    ) -> (i32, BTreeMap<String, (&'static str, Option<String>)>) {
        self.run_judge_filtered(argv, None)
    }
}

fn tool_entry(key: &str, shape: CheckToolShape, circuit_mode: bool) -> CheckEntry {
    CheckEntry {
        key: key.into(),
        title: key.into(),
        reads_layout: true,
        circuit_mode,
        basis: CheckBasis::CHECK_BASIS_RULE.into(),
        kind: Some(CheckKind::Tool(Box::new(CheckTool {
            label: format!("//test:{key}_tool"),
            shape: shape.into(),
            circuit_mode,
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

/// Independently declared sign-off `PdkList` for each real PDK (NOT built from
/// any recorded report's `checked` / `errors` fields).
fn declared_signoff_list(pdk: &str) -> PdkList {
    let circuit_keys = [
        "device_sizes",
        "mos_capacitor_area",
        "speed_critical_fanout",
    ];
    let checks = [
        "tap_distance",
        "well_bias",
        "tap_contacts",
        "contact_coverage",
        "redundant_cuts",
        "matched_cuts",
        "routing_over_resistors",
        "device_sizes",
        "mos_capacitor_area",
        "speed_critical_fanout",
    ]
    .into_iter()
    .map(|key| {
        if pdk == "gf180mcuD" && key == "routing_over_resistors" {
            unimpl_entry(key, "checked by matching on matched resistors")
        } else {
            tool_entry(
                key,
                CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF,
                circuit_keys.contains(&key),
            )
        }
    })
    .collect();
    PdkList {
        name: pdk.into(),
        checks,
        ..Default::default()
    }
}

/// Each case of a run's JUnit XML, by its name: its outcome, and its
/// message where it has one.
type Outcomes = BTreeMap<String, (&'static str, Option<String>)>;

/// The single cuts that the block states, each item with its count summed
/// over its statements, as the redundant cuts' problems carry them
/// (`Problem::stated`), of `problems`, that entry's.
fn stated_cuts(problems: &[Problem]) -> BTreeSet<(String, i64)> {
    problems
        .iter()
        .filter_map(|problem| problem.stated.clone())
        .collect()
}

fn parse_outcomes(xml_path: &Path) -> BTreeMap<String, (&'static str, Option<String>)> {
    let xml = std::fs::read_to_string(xml_path).expect("read test.xml");
    let doc = roxmltree::Document::parse(&xml).expect("valid JUnit XML");
    let suite = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("testsuite"))
        .expect("testsuite child");
    let mut map = BTreeMap::new();
    for tc in suite.children().filter(|n| n.has_tag_name("testcase")) {
        let name = tc.attribute("name").unwrap().to_owned();
        let entry = if let Some(f) = tc.children().find(|n| n.has_tag_name("failure")) {
            ("failure", f.attribute("message").map(str::to_owned))
        } else if let Some(e) = tc.children().find(|n| n.has_tag_name("error")) {
            ("error", e.attribute("message").map(str::to_owned))
        } else if let Some(s) = tc.children().find(|n| n.has_tag_name("skipped")) {
            ("skipped", s.attribute("message").map(str::to_owned))
        } else {
            ("passed", None)
        };
        assert!(
            map.insert(name.clone(), entry).is_none(),
            "duplicate case {name}"
        );
    }
    map
}

/// Whether the failure of each failing entry of `name`, `problems`, names
/// as many problems of each kind as `expected` gives it, each problem's kind
/// as the judge's entry gave it where it built it.
fn check_problem_kinds(
    name: &str,
    expected: Failing,
    problems: &BTreeMap<String, Vec<Problem>>,
) -> Result<(), String> {
    for &(hazard, kinds) in expected {
        let mut named: BTreeMap<ProblemKind, usize> = BTreeMap::new();
        for problem in problems.get(hazard).map_or(&[][..], Vec::as_slice) {
            *named.entry(problem.kind).or_default() += 1;
        }
        let wanted: BTreeMap<ProblemKind, usize> = kinds.iter().copied().collect();
        if named != wanted {
            return Err(format!(
                "{hazard} on {name}: its failure names the problems {named:?}, expected {wanted:?}"
            ));
        }
    }
    Ok(())
}

/// What a failing entry's failure names: how many problems of each kind.
type Kinds = &'static [(ProblemKind, usize)];

/// The entries that a recorded report fails, each with its problems by
/// kind.
type Failing = &'static [(&'static str, Kinds)];

/// Independently recorded expected failing hazards for every one of the 32
/// recorded `SignoffReport` goldens in `conformance_reports_golden.txtpb`:
/// exactly the hazards that the answers program's whole-report `signoff`
/// mode failed of each, judged by the PDK's sign-off tool's configuration
/// alone, which held them to this table until it was deleted (c46abda93);
/// the judge printed every one of that mode's problems of them too. Each
/// hazard has how many problems of each kind the judge's failure of its
/// entry names, on the declared list, so that a failing entry's problems can
/// neither shrink nor grow, nor one kind stand for another, unseen.
const RECORDED_SIGNOFF_FAILURES: &[(&str, Failing)] = &[
    (
        "contact_coverage_gf180mcuD",
        &[
            ("contact_coverage", &[(Unlisted, 1)]),
            ("redundant_cuts", &[(StatedCuts, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "contact_coverage_sky130A",
        &[
            ("contact_coverage", &[(Unlisted, 2)]),
            ("redundant_cuts", &[(StatedCuts, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "device_sizes_gf180mcuD",
        &[
            ("device_sizes", &[(Unlisted, 1)]),
            ("redundant_cuts", &[(StatedCuts, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "device_sizes_sky130A",
        &[
            ("device_sizes", &[(Unlisted, 1)]),
            ("redundant_cuts", &[(StatedCuts, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "matched_cuts_gf180mcuD",
        &[
            ("matched_cuts", &[(Unlisted, 2)]),
            ("redundant_cuts", &[(StatedCuts, 3)]),
            ("well_bias", &[(Unlisted, 2)]),
        ],
    ),
    (
        "matched_cuts_sky130A",
        &[
            ("matched_cuts", &[(Unlisted, 2)]),
            ("redundant_cuts", &[(StatedCuts, 3)]),
            ("well_bias", &[(Unlisted, 2)]),
        ],
    ),
    (
        "mos_capacitor_area_gf180mcuD",
        &[
            ("mos_capacitor_area", &[(Unlisted, 1)]),
            ("tap_contacts", &[(Unlisted, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "mos_capacitor_area_sky130A",
        &[
            ("mos_capacitor_area", &[(Unlisted, 1)]),
            ("tap_contacts", &[(Unlisted, 1)]),
            ("tap_distance", &[(Unlisted, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "redundant_cuts_gf180mcuD",
        &[
            ("redundant_cuts", &[(StatedCuts, 1), (Unlisted, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "redundant_cuts_sky130A",
        &[
            ("redundant_cuts", &[(StatedCuts, 1), (Unlisted, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    ("routing_over_resistors_gf180mcuD", &[]),
    (
        "routing_over_resistors_sky130A",
        &[("routing_over_resistors", &[(Unlisted, 1)])],
    ),
    (
        "speed_critical_fanout_gf180mcuD",
        &[
            ("redundant_cuts", &[(StatedCuts, 11)]),
            ("speed_critical_fanout", &[(Unlisted, 1)]),
            ("well_bias", &[(Unlisted, 11)]),
        ],
    ),
    (
        "speed_critical_fanout_sky130A",
        &[
            ("redundant_cuts", &[(StatedCuts, 11)]),
            ("speed_critical_fanout", &[(Unlisted, 1)]),
            ("well_bias", &[(Unlisted, 11)]),
        ],
    ),
    (
        "tap_contacts_gf180mcuD",
        &[
            ("tap_contacts", &[(Unlisted, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "tap_contacts_sky130A",
        &[
            ("tap_contacts", &[(Unlisted, 1)]),
            ("tap_distance", &[(Unlisted, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "tap_distance_gf180mcuD",
        &[
            ("redundant_cuts", &[(StatedCuts, 1)]),
            ("tap_distance", &[(Unlisted, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "tap_distance_sky130A",
        &[
            ("redundant_cuts", &[(StatedCuts, 1)]),
            ("tap_distance", &[(Unlisted, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "well_bias_gf180mcuD",
        &[
            ("redundant_cuts", &[(StatedCuts, 3), (Unlisted, 2)]),
            ("well_bias", &[(Unlisted, 4)]),
        ],
    ),
    (
        "well_bias_sky130A",
        &[
            ("redundant_cuts", &[(StatedCuts, 3), (Unlisted, 2)]),
            ("well_bias", &[(Unlisted, 4)]),
        ],
    ),
    (
        "antenna_gf180mcuD",
        &[
            ("redundant_cuts", &[(StatedCuts, 1), (Unlisted, 2)]),
            ("well_bias", &[(Unlisted, 2)]),
        ],
    ),
    (
        "antenna_sky130A",
        &[
            ("redundant_cuts", &[(StatedCuts, 1), (Unlisted, 2)]),
            ("well_bias", &[(Unlisted, 2)]),
        ],
    ),
    (
        "matched_cuts_unmatched_gf180mcuD",
        &[
            ("redundant_cuts", &[(StatedCuts, 3)]),
            ("well_bias", &[(Unlisted, 2)]),
        ],
    ),
    (
        "matched_cuts_unmatched_sky130A",
        &[
            ("redundant_cuts", &[(StatedCuts, 3)]),
            ("well_bias", &[(Unlisted, 2)]),
        ],
    ),
    (
        "redundant_cuts_stated_gf180mcuD",
        &[
            ("redundant_cuts", &[(StatedCuts, 2)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "redundant_cuts_stated_sky130A",
        &[
            ("redundant_cuts", &[(StatedCuts, 2)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "redundant_cuts_two_gf180mcuD",
        &[
            ("redundant_cuts", &[(StatedCuts, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "redundant_cuts_two_sky130A",
        &[
            ("redundant_cuts", &[(StatedCuts, 1)]),
            ("well_bias", &[(Unlisted, 1)]),
        ],
    ),
    (
        "repaired_in_cell_gf180mcuD",
        &[
            ("redundant_cuts", &[(StatedCuts, 1), (Unlisted, 2)]),
            ("well_bias", &[(Unlisted, 3)]),
        ],
    ),
    (
        "repaired_in_cell_sky130A",
        &[
            ("redundant_cuts", &[(StatedCuts, 1), (Unlisted, 2)]),
            ("well_bias", &[(Unlisted, 3)]),
        ],
    ),
    (
        "repaired_in_child_gf180mcuD",
        &[
            ("redundant_cuts", &[(StatedCuts, 1), (Unlisted, 2)]),
            ("well_bias", &[(Unlisted, 3)]),
        ],
    ),
    (
        "repaired_in_child_sky130A",
        &[
            ("redundant_cuts", &[(StatedCuts, 1), (Unlisted, 2)]),
            ("well_bias", &[(Unlisted, 3)]),
        ],
    ),
];

/// The single cuts that the block states, or that the rows' sizes set, in
/// each recorded report that holds any, each item with its count, summed
/// over its reasons, exactly as the redundant cuts' failure names them; none
/// of every other recorded report.
const RECORDED_STATED_CUTS: &[(&str, &[(&str, i64)])] = &[
    ("contact_coverage_gf180mcuD", &[("b: contact", 2)]),
    ("contact_coverage_sky130A", &[("b: mcon", 2)]),
    ("device_sizes_gf180mcuD", &[("b: contact", 2)]),
    ("device_sizes_sky130A", &[("b: mcon", 2)]),
    (
        "matched_cuts_gf180mcuD",
        &[("b: contact", 1), ("d1: contact", 1), ("d2: contact", 1)],
    ),
    (
        "matched_cuts_sky130A",
        &[("b: mcon", 1), ("d1: mcon", 1), ("d2: mcon", 1)],
    ),
    ("redundant_cuts_gf180mcuD", &[("b: contact", 2)]),
    ("redundant_cuts_sky130A", &[("b: mcon", 2)]),
    (
        "speed_critical_fanout_gf180mcuD",
        &[
            ("b: contact", 2),
            ("n10: contact", 1),
            ("n1: contact", 1),
            ("n2: contact", 1),
            ("n3: contact", 1),
            ("n4: contact", 1),
            ("n5: contact", 1),
            ("n6: contact", 1),
            ("n7: contact", 1),
            ("n8: contact", 1),
            ("n9: contact", 1),
        ],
    ),
    (
        "speed_critical_fanout_sky130A",
        &[
            ("b: mcon", 2),
            ("n10: mcon", 1),
            ("n1: mcon", 1),
            ("n2: mcon", 1),
            ("n3: mcon", 1),
            ("n4: mcon", 1),
            ("n5: mcon", 1),
            ("n6: mcon", 1),
            ("n7: mcon", 1),
            ("n8: mcon", 1),
            ("n9: mcon", 1),
        ],
    ),
    ("tap_distance_gf180mcuD", &[("b: contact", 2)]),
    ("tap_distance_sky130A", &[("b: mcon", 2)]),
    (
        "well_bias_gf180mcuD",
        &[("vb: contact", 1), ("vdd: contact", 3), ("w: contact", 2)],
    ),
    (
        "well_bias_sky130A",
        &[("vb: mcon", 1), ("vdd: mcon", 2), ("w: mcon", 2)],
    ),
    ("antenna_gf180mcuD", &[("b: contact", 2)]),
    ("antenna_sky130A", &[("b: mcon", 2)]),
    (
        "matched_cuts_unmatched_gf180mcuD",
        &[("b: contact", 1), ("d1: contact", 1), ("d2: contact", 1)],
    ),
    (
        "matched_cuts_unmatched_sky130A",
        &[("b: mcon", 1), ("d1: mcon", 1), ("d2: mcon", 1)],
    ),
    (
        "redundant_cuts_stated_gf180mcuD",
        &[("b: contact", 2), ("b: via1", 1)],
    ),
    (
        "redundant_cuts_stated_sky130A",
        &[("b: mcon", 2), ("b: via1", 1)],
    ),
    ("redundant_cuts_two_gf180mcuD", &[("b: contact", 2)]),
    ("redundant_cuts_two_sky130A", &[("b: mcon", 2)]),
    ("repaired_in_cell_gf180mcuD", &[("b: contact", 2)]),
    ("repaired_in_cell_sky130A", &[("b: mcon", 2)]),
    ("repaired_in_child_gf180mcuD", &[("b: contact", 2)]),
    ("repaired_in_child_sky130A", &[("b: mcon", 2)]),
];

/// The errors of measuring that each recorded report that carries any
/// carries, each its hazard and its reason; none of every other recorded
/// report, so that an error can't stand for a finding unseen. None of
/// today's 32 carries one.
const RECORDED_ERRORS: &[(&str, &[(&str, &str)])] = &[];

/// The keys of `pdk_list`'s sign-off tool entries, which the judge runs of a
/// sign-off report; an unimplemented entry is skipped, whatever the report
/// holds of it.
fn judged_signoff_keys(pdk_list: &PdkList) -> BTreeSet<&str> {
    pdk_list
        .checks
        .iter()
        .filter(|c| {
            matches!(&c.kind, Some(CheckKind::Tool(tool))
                if tool.shape.as_known() == Some(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF))
        })
        .map(|c| c.key.as_str())
        .collect()
}

/// The hazards of `report` that can carry a verdict: each that ran, fell
/// short, erred or held an estimate, the redundant cuts where the block
/// states single cuts, and the matched cuts where it states matched
/// devices' cuts, as each can fail its check.
fn verdict_hazards(report: &SignoffReport) -> BTreeSet<&str> {
    let mut held: BTreeSet<&str> = report
        .checked
        .iter()
        .map(String::as_str)
        .chain(report.findings.iter().map(|f| f.hazard.as_str()))
        .chain(report.errors.iter().map(|e| e.hazard.as_str()))
        .chain(report.estimated.iter().map(|e| e.hazard.as_str()))
        .collect();
    if !report.stated.is_empty() {
        held.insert("redundant_cuts");
    }
    if !report.stated_matched_cuts.is_empty() {
        held.insert("matched_cuts");
    }
    held
}

/// Runs one recorded `SignoffReport` through `signoff_judge` on `pdk_list`
/// (`judge_recorded`) and checks its result (`check_recorded_outcome`),
/// giving the problems of each entry that failed, each with its kind as the
/// judge's entry gave it.
///
/// Called by `recorded_signoff_reports_keep_their_verdicts_per_entry` for
/// every recorded report, and directly exercised by
/// `recorded_verdicts_catch_an_extra_failing_hazard` so the check itself is
/// held to reject an extra failing hazard and a hazard that the judge
/// doesn't run.
#[allow(clippy::too_many_arguments)]
fn verify_recorded_signoff_verdicts(
    h: &mut Harness,
    name: &str,
    tag: &str,
    report: &SignoffReport,
    expected_failing: &BTreeSet<&str>,
    pdk_list: &PdkList,
    list_rloc: &str,
    pdk_manifest: &str,
    signoff_config: &str,
) -> Result<BTreeMap<String, Vec<Problem>>, String> {
    let suite = judge_recorded(
        h,
        name,
        tag,
        report,
        expected_failing,
        pdk_list,
        list_rloc,
        pdk_manifest,
        signoff_config,
    )?;
    check_recorded_outcome(name, expected_failing, pdk_list, &suite)
}

/// The judge's result of one recorded `SignoffReport` on `pdk_list`, run in
/// the test's process (`judge_list`), after asserting that every hazard that
/// can carry a verdict of the report (`verdict_hazards`), and every one of
/// `expected_failing`, is one of the list's sign-off tool entries, which the
/// judge runs, so that none of its verdicts goes unjudged, or is skipped as
/// an unimplemented entry is; and that the report says that each of those
/// entries ran, its hazard checked, so that an expected failure is a verdict
/// of the check's and not the judge's of a check that never ran ("did not
/// report it"), nor an error of measuring it in a finding's place, which the
/// judge takes as a run too.
#[allow(clippy::too_many_arguments)]
fn judge_recorded(
    h: &mut Harness,
    name: &str,
    tag: &str,
    report: &SignoffReport,
    expected_failing: &BTreeSet<&str>,
    pdk_list: &PdkList,
    list_rloc: &str,
    pdk_manifest: &str,
    signoff_config: &str,
) -> Result<Suite, String> {
    let judged = judged_signoff_keys(pdk_list);
    let mut held = verdict_hazards(report);
    held.extend(expected_failing.iter().copied());
    let unjudged: Vec<&&str> = held.difference(&judged).collect();
    if !unjudged.is_empty() {
        return Err(format!(
            "{name} holds hazards that no sign-off tool entry of the declared list judges: \
             {unjudged:?}"
        ));
    }
    let unreported: Vec<&&str> = judged
        .iter()
        .filter(|key| !report.checked.iter().any(|c| c == **key))
        .collect();
    if !unreported.is_empty() {
        return Err(format!(
            "{name} doesn't say that these judged checks ran, by `checked`: {unreported:?}"
        ));
    }
    let rep_rloc = h.write_proto(&format!("_main/rep_{tag}.binpb"), report);
    let mut argv = vec![
        format!("--pdk-list={list_rloc}"),
        "--block=//test:block".into(),
        format!("--pdk-manifest={pdk_manifest}"),
    ];
    for key in &judged {
        argv.push(format!("--entry={key}"));
        argv.push(format!("--report={rep_rloc}"));
        argv.push(format!("--config={signoff_config}"));
    }
    h.run_judge_suite(pdk_list, &argv)
}

/// The problems of each entry that failed in the judge's result, `suite`,
/// of the recorded report `name` on `pdk_list`, each with its kind and, of a
/// stated cut, its item and count, as the judge's entry gave them
/// (`CaseOutcome::Failed`'s `signoff`), after checking the run's status, one
/// case of each of the list's entries, and each entry's outcome: `skipped`
/// of an unimplemented one, `failure` of one of `expected_failing`, else
/// `passed`; and that each failure's words, its message and its details, are
/// its problems' words, whole and in order.
fn check_recorded_outcome(
    name: &str,
    expected_failing: &BTreeSet<&str>,
    pdk_list: &PdkList,
    suite: &Suite,
) -> Result<BTreeMap<String, Vec<Problem>>, String> {
    let status = i32::from(suite.failures() + suite.errors() != 0);
    let outcomes: BTreeMap<&str, &CaseOutcome> = suite
        .cases
        .iter()
        .map(|case| (case.name.as_str(), &case.outcome))
        .collect();
    let expected_status = if expected_failing.is_empty() { 0 } else { 1 };
    if status != expected_status {
        return Err(format!(
            "status on {name}: got {status}, expected {expected_status}"
        ));
    }
    // One case of each entry: a repeated case name would overwrite its
    // first outcome in the map.
    if outcomes.len() != suite.cases.len() {
        return Err(format!(
            "repeated case on {name}: {} cases of {} names",
            suite.cases.len(),
            outcomes.len()
        ));
    }
    if outcomes.len() != pdk_list.checks.len() {
        return Err(format!(
            "case count mismatch on {name}: got {}, expected {}",
            outcomes.len(),
            pdk_list.checks.len()
        ));
    }
    for c in &pdk_list.checks {
        let expected = if matches!(c.kind, Some(CheckKind::Unimplemented(_))) {
            "skipped"
        } else if expected_failing.contains(c.key.as_str()) {
            "failure"
        } else {
            "passed"
        };
        let actual = match outcomes.get(c.key.as_str()) {
            Some(CaseOutcome::Passed) => "passed",
            Some(CaseOutcome::Failed { .. }) => "failure",
            Some(CaseOutcome::Errored { .. }) => "error",
            Some(CaseOutcome::Skipped { .. }) => "skipped",
            None => "absent",
        };
        if actual != expected {
            return Err(format!(
                "{} on {name}: got {actual:?}, expected {expected:?}",
                c.key
            ));
        }
    }
    let mut problems = BTreeMap::new();
    for (key, outcome) in outcomes {
        let CaseOutcome::Failed {
            message,
            details,
            signoff,
        } = outcome
        else {
            continue;
        };
        let words: Vec<&str> = signoff
            .iter()
            .map(|problem| problem.text.as_str())
            .collect();
        if words.is_empty() || words[0] != message || words.join("\n") != *details {
            return Err(format!(
                "{key} on {name}: the failure's words, {message:?} and {details:?}, aren't its \
                 sign-off problems', {words:?}"
            ));
        }
        problems.insert(key.to_owned(), signoff.clone());
    }
    Ok(problems)
}

// =========================================================================
// 1. Recorded SignoffReports against independently declared PDK lists
// =========================================================================

/// Runs every recorded `SignoffReport` of `goldens` through
/// `verify_recorded_signoff_verdicts` on its PDK's declared list, each held
/// to its own expectation of `RECORDED_SIGNOFF_FAILURES`, which it takes once:
/// a report of a name that the table doesn't name, or that another report
/// took already, is refused, and so is a name of the table that no report
/// takes, a report whose payload repeats another's byte for byte, one of
/// another PDK than its name's suffix, and one whose errors of measuring
/// aren't exactly those that `RECORDED_ERRORS` gives it. Each failing
/// entry's failure names as many problems of each kind as the table gives
/// it (`check_problem_kinds`), and the redundant cuts' names exactly the
/// single cuts that `RECORDED_STATED_CUTS` gives the report, each item with
/// its count. Two cases whose expectations are all alike may still swap
/// payloads under their names, a failing finding may be swapped for another
/// of its kind in its entry, and a passing entry's findings may still change
/// within their figures: none changes a verdict, and holding them would pin
/// the reports' words and places.
fn verify_recorded_signoff_set(h: &mut Harness, goldens: &ReportGoldens) -> Result<(), String> {
    let mut expected_by_name: BTreeMap<&str, Failing> =
        RECORDED_SIGNOFF_FAILURES.iter().copied().collect();
    if expected_by_name.len() != RECORDED_SIGNOFF_FAILURES.len() {
        return Err("RECORDED_SIGNOFF_FAILURES names a report twice".to_owned());
    }
    if let Some(stray) = RECORDED_STATED_CUTS
        .iter()
        .map(|(name, _)| name)
        .chain(RECORDED_ERRORS.iter().map(|(name, _)| name))
        .find(|name| !expected_by_name.contains_key(*name))
    {
        return Err(format!(
            "RECORDED_STATED_CUTS or RECORDED_ERRORS names {stray}, which no expectation names"
        ));
    }
    let gf_list = declared_signoff_list("gf180mcuD");
    let sky_list = declared_signoff_list("sky130A");
    let gf_list_rloc = h.write_proto("_main/gf_list.binpb", &gf_list);
    let sky_list_rloc = h.write_proto("_main/sky_list.binpb", &sky_list);
    let mut payloads: BTreeMap<Vec<u8>, &str> = BTreeMap::new();
    for (idx, golden) in goldens.reports.iter().enumerate() {
        let name = golden.name.as_str();
        let report = golden
            .report
            .as_option()
            .ok_or_else(|| format!("{name} holds no SignoffReport"))?;
        let expected = expected_by_name.remove(name).ok_or_else(|| {
            format!(
                "{name} has no expectation left: RECORDED_SIGNOFF_FAILURES doesn't name it, or \
                 another recorded report took it"
            )
        })?;
        if let Some(other) = payloads.insert(report.encode_to_vec(), name) {
            return Err(format!(
                "{name}'s report is {other}'s, byte for byte: one recorded case stands for \
                 another"
            ));
        }
        if !name.ends_with(&format!("_{}", report.pdk)) {
            return Err(format!("{name}'s report is of {}", report.pdk));
        }
        let (pdk_list, list_rloc, pdk_manifest, signoff_config) = if report.pdk == "gf180mcuD" {
            (
                &gf_list,
                &gf_list_rloc,
                GF180_MANIFEST,
                GF180_SIGNOFF_CONFIG,
            )
        } else {
            (
                &sky_list,
                &sky_list_rloc,
                SKY130_MANIFEST,
                SKY130_SIGNOFF_CONFIG,
            )
        };
        let failing: BTreeSet<&str> = expected.iter().map(|&(hazard, _)| hazard).collect();
        let problems = verify_recorded_signoff_verdicts(
            h,
            name,
            &idx.to_string(),
            report,
            &failing,
            pdk_list,
            list_rloc,
            pdk_manifest,
            signoff_config,
        )?;
        let errors: BTreeSet<(&str, &str)> = report
            .errors
            .iter()
            .map(|e| (e.hazard.as_str(), e.reason.as_str()))
            .collect();
        let expected_errors: BTreeSet<(&str, &str)> = RECORDED_ERRORS
            .iter()
            .find(|(errors_name, _)| *errors_name == name)
            .map_or(&[][..], |(_, errors)| errors)
            .iter()
            .copied()
            .collect();
        if errors != expected_errors || errors.len() != report.errors.len() {
            return Err(format!(
                "{name} carries the errors of measuring {errors:?}, expected {expected_errors:?}"
            ));
        }
        let stated = stated_cuts(problems.get("redundant_cuts").map_or(&[], Vec::as_slice));
        let expected_stated: BTreeSet<(String, i64)> = RECORDED_STATED_CUTS
            .iter()
            .find(|(stated_name, _)| *stated_name == name)
            .map_or(&[][..], |(_, cuts)| cuts)
            .iter()
            .map(|&(item, count)| (item.to_owned(), count))
            .collect();
        if stated != expected_stated {
            return Err(format!(
                "redundant_cuts on {name}: its failure names the stated single cuts \
                 {stated:?}, expected {expected_stated:?}"
            ));
        }
        check_problem_kinds(name, expected, &problems)?;
    }
    if !expected_by_name.is_empty() {
        return Err(format!(
            "no recorded report took these expectations: {:?}",
            expected_by_name.keys().collect::<Vec<_>>()
        ));
    }
    Ok(())
}

#[test]
fn recorded_signoff_reports_keep_their_verdicts_per_entry() {
    let goldens = load_goldens("CONFORMANCE_REPORTS");
    assert_eq!(RECORDED_SIGNOFF_FAILURES.len(), 32);
    let mut h = Harness::new("signoff_conformance");
    verify_recorded_signoff_set(&mut h, &goldens).unwrap_or_else(|err| panic!("{err}"));
    let sky_list = declared_signoff_list("sky130A");
    let sky_list_rloc = h.write_proto("_main/sky_list.binpb", &sky_list);

    // Independent list catches a missing required hazard (`tap_distance`).
    let mut dropped = goldens
        .reports
        .iter()
        .filter_map(|g| g.report.as_option())
        .find(|r| r.pdk == "sky130A")
        .unwrap()
        .clone();
    dropped.checked.retain(|k| k != "tap_distance");
    dropped.findings.retain(|f| f.hazard != "tap_distance");
    dropped.errors.retain(|e| e.hazard != "tap_distance");
    let drop_rloc = h.write_proto("_main/dropped.binpb", &dropped);
    let mut argv = vec![
        format!("--pdk-list={sky_list_rloc}"),
        "--block=//test:block".into(),
        format!("--pdk-manifest={SKY130_MANIFEST}"),
    ];
    for c in &sky_list.checks {
        argv.push(format!("--entry={}", c.key));
        argv.push(format!("--report={drop_rloc}"));
        argv.push(format!("--config={SKY130_SIGNOFF_CONFIG}"));
    }
    let (status, outcomes) = h.run_judge(&argv);
    assert_eq!(status, 1);
    assert_eq!(outcomes["tap_distance"].0, "failure");
    assert!(
        outcomes["tap_distance"]
            .1
            .as_deref()
            .unwrap()
            .contains("did not report it")
    );
}

// =========================================================================
// 2. Real exceptions: estimate declines/overrides, known violations, and
//    circuit-only runs on recorded reports
// =========================================================================

#[test]
fn signoff_exceptions_estimates_and_circuit_only_verdicts() {
    let goldens = load_goldens("CONFORMANCE_REPORTS");
    let report = goldens
        .reports
        .iter()
        .find(|g| g.name == "contact_coverage_gf180mcuD")
        .and_then(|g| g.report.as_option())
        .expect("contact_coverage_gf180mcuD golden");

    let mut h = Harness::new("signoff_exceptions");
    let pdk_list = declared_signoff_list("gf180mcuD");
    let rep_rloc = h.write_proto("_main/report.binpb", report);
    let list_rloc = h.write_proto("_main/list.binpb", &pdk_list);

    // Waive every non-estimated failing finding (unfinished block scenario).
    let mut by_hazard: BTreeMap<String, Vec<ExtractedItem>> = BTreeMap::new();
    for f in &report.findings {
        let fails = if f.limit == 0.0 && f.value == 0.0 {
            true
        } else if f.at_least {
            f.value < f.limit
        } else {
            f.value > f.limit
        };
        if fails && f.estimate.is_empty() {
            by_hazard
                .entry(f.hazard.clone())
                .or_default()
                .push(ExtractedItem {
                    name: f.item.clone(),
                    why: "unfinished block".into(),
                    at_most: (f.limit > 0.0).then_some(f.ratio * 1.1),
                    ..Default::default()
                });
        }
    }
    // And pin the single cuts that its rows' sizes set, each item's count
    // summed over its reasons, as a stated cut's decline does.
    let mut stated: BTreeMap<String, i32> = BTreeMap::new();
    for s in &report.stated {
        *stated.entry(s.item.clone()).or_default() += s.cuts;
    }
    for (item, cuts) in stated {
        by_hazard
            .entry("redundant_cuts".into())
            .or_default()
            .push(ExtractedItem {
                name: item,
                why: "unfinished block".into(),
                at_most: Some(f64::from(cuts)),
                ..Default::default()
            });
    }
    let mut listed_by_hazard: BTreeMap<String, String> = BTreeMap::new();
    for (hz, items) in by_hazard {
        let rloc = h.write_proto(
            &format!("_main/listed_{hz}.binpb"),
            &CheckExceptions {
                check: hz.clone(),
                items,
                ..Default::default()
            },
        );
        listed_by_hazard.insert(hz, rloc);
    }

    let est_decline = h.write_proto(
        "_main/est_decline.binpb",
        &EstimateReasons {
            declined: vec![ExtractedEstimateDecline {
                estimate: "estimated_contact_coverage".into(),
                why: "waived".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let est_override_pass = h.write_proto(
        "_main/est_override_pass.binpb",
        &EstimateReasons {
            overridden: vec![ExtractedEstimateOverride {
                estimate: "estimated_contact_coverage".into(),
                why: "relaxed limit".into(),
                figures: vec![ExtractedEstimateFigure {
                    value: 20.0,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let est_override_fail = h.write_proto(
        "_main/est_override_fail.binpb",
        &EstimateReasons {
            overridden: vec![ExtractedEstimateOverride {
                estimate: "estimated_contact_coverage".into(),
                why: "tight limit".into(),
                figures: vec![ExtractedEstimateFigure {
                    value: 5.0,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    for (label, est_rloc, expected_cc, expected_status) in [
        ("decline", &est_decline, "passed", 0),
        ("override_pass", &est_override_pass, "passed", 0),
        ("override_fail", &est_override_fail, "failure", 1),
    ] {
        let mut argv = vec![
            format!("--pdk-list={list_rloc}"),
            "--block=//test:block".into(),
            format!("--pdk-manifest={GF180_MANIFEST}"),
        ];
        for c in &pdk_list.checks {
            if matches!(c.kind, Some(CheckKind::Tool(_))) {
                argv.push(format!("--entry={}", c.key));
                argv.push(format!("--report={rep_rloc}"));
                argv.push(format!("--config={GF180_SIGNOFF_CONFIG}"));
                argv.push(format!("--estimates=gf180mcuD|{est_rloc}"));
                if let Some(rloc) = listed_by_hazard.get(&c.key) {
                    argv.push(format!("--listed={}|{rloc}", c.key));
                }
            }
        }
        let (status, outcomes) = h.run_judge(&argv);
        assert_eq!(status, expected_status, "status {label}");
        assert_eq!(outcomes["contact_coverage"].0, expected_cc, "cc {label}");
        assert_eq!(outcomes["routing_over_resistors"].0, "skipped");
        assert_eq!(outcomes["tap_distance"].0, "passed");
    }

    // Circuit-only mode: layout-only hazards skip; circuit-mode hazards judge and pass.
    let mut co_argv = vec![
        format!("--pdk-list={list_rloc}"),
        "--block=//test:block".into(),
        format!("--pdk-manifest={GF180_MANIFEST}"),
        "--circuit-only".into(),
    ];
    for c in &pdk_list.checks {
        if matches!(c.kind, Some(CheckKind::Tool(_))) && c.circuit_mode {
            co_argv.push(format!("--entry={}", c.key));
            co_argv.push(format!("--report={rep_rloc}"));
            co_argv.push(format!("--config={GF180_SIGNOFF_CONFIG}"));
        }
    }
    let (co_status, co_outcomes) = h.run_judge(&co_argv);
    assert_eq!(co_status, 0);
    assert_eq!(co_outcomes["device_sizes"].0, "passed");
    assert_eq!(co_outcomes["mos_capacitor_area"].0, "passed");
    assert_eq!(co_outcomes["speed_critical_fanout"].0, "passed");
    assert_eq!(co_outcomes["contact_coverage"].0, "skipped");
    assert_eq!(co_outcomes["tap_distance"].0, "skipped");
}

// =========================================================================
// 3. Recorded pool reports (all 58 fixtures, including the 5 unanswered ones)
//    + inherited opt-out parity on a 0-resistor report
// =========================================================================

#[test]
fn recorded_pool_reports_match_reading_program() {
    let mut h = Harness::new("pool_parity");
    let mut compared_checks = BTreeSet::new();
    let mut total_compared = 0usize;
    let mut unanswered_compared = 0usize;

    for env_var in [
        "CONFORMANCE_POOL_REPORTS",
        "ELECTROMIGRATION_POOL_REPORTS",
        "HOT_CARRIERS_POOL_REPORTS",
        "DIODE_BIAS_POOL_REPORTS",
    ] {
        let goldens = load_goldens(env_var);
        for (idx, golden) in goldens.reports.iter().enumerate() {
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

            let rep_rloc = h.write_bytes(&format!("_main/{env_var}_{idx}.binpb"), &bytes);
            let list_tool = h.write_proto(
                "_main/pool_tool.binpb",
                &PdkList {
                    name: pdk.clone(),
                    checks: vec![tool_entry(
                        check,
                        CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
                        false,
                    )],
                    ..Default::default()
                },
            );

            // Always call `reading_program` on every fixture (including unanswered).
            let old_status = h.run_reading(&[
                check.into(),
                format!("--report={rep_rloc}"),
                "--block=//test:block".into(),
            ]);
            let (new_status, outcomes) = h.run_judge(&[
                format!("--pdk-list={list_tool}"),
                "--block=//test:block".into(),
                format!("--entry={check}"),
                format!("--report={rep_rloc}"),
            ]);

            if unanswered {
                assert_eq!(
                    old_status, 0,
                    "old reading_program on unanswered {}",
                    golden.name
                );
                assert_eq!(
                    new_status, 1,
                    "unanswered Tool must fail on {}",
                    golden.name
                );
                assert_eq!(outcomes[check].0, "failure");
                assert!(outcomes[check].1.as_deref().unwrap().contains("unanswered"));

                let list_unimpl = h.write_proto(
                    "_main/pool_unimpl.binpb",
                    &PdkList {
                        name: pdk,
                        checks: vec![unimpl_entry(check, &unchecked)],
                        ..Default::default()
                    },
                );
                let (u_status, u_outcomes) = h.run_judge(&[
                    format!("--pdk-list={list_unimpl}"),
                    "--block=//test:block".into(),
                ]);
                assert_eq!(u_status, 0);
                assert_eq!(u_outcomes[check].0, "skipped");
                unanswered_compared += 1;
            } else {
                assert_eq!(
                    new_status, old_status,
                    "pool parity mismatch on {}",
                    golden.name
                );
                assert_eq!(
                    outcomes[check].0,
                    if old_status == 0 { "passed" } else { "failure" }
                );
            }

            compared_checks.insert(check.to_owned());
            total_compared += 1;
        }
    }

    let expected: BTreeSet<String> = [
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
        total_compared >= 50,
        "compared {total_compared} pool reports"
    );
    assert!(unanswered_compared >= 1);

    // Inherited opt-out parity on a recorded 0-resistor report (`declared: []`):
    // both exit 0, and `signoff_judge` marks `resistor_currents` as `skipped`.
    let mut res_report = load_goldens("CONFORMANCE_POOL_REPORTS")
        .reports
        .iter()
        .filter_map(|g| g.resistor_currents.as_option())
        .find(|r| !r.unanswered)
        .unwrap()
        .clone();
    res_report.declared.clear();
    res_report.resistor_count = 0;
    res_report.resistors.clear();
    let rep_rloc = h.write_proto("_main/zero_res.binpb", &res_report);
    let exc_rloc = h.write_proto(
        "_main/res_opt.binpb",
        &CheckExceptions {
            check: "resistor_currents".into(),
            unchecked_why: Some("no operating point".into()),
            ..Default::default()
        },
    );
    let list_rloc = h.write_proto(
        "_main/res_list.binpb",
        &PdkList {
            name: res_report.pdk,
            checks: vec![tool_entry(
                "resistor_currents",
                CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK,
                false,
            )],
            ..Default::default()
        },
    );
    assert_eq!(
        h.run_reading(&[
            "resistor_currents".into(),
            format!("--report={rep_rloc}"),
            "--block=//test:passive".into(),
            format!("--listed=resistor_currents|{exc_rloc}"),
        ]),
        0
    );
    let (status, outcomes) = h.run_judge(&[
        format!("--pdk-list={list_rloc}"),
        "--block=//test:passive".into(),
        "--entry=resistor_currents".into(),
        format!("--report={rep_rloc}"),
        format!("--listed=resistor_currents|{exc_rloc}"),
    ]);
    assert_eq!(status, 0);
    assert_eq!(outcomes["resistor_currents"].0, "skipped");
    assert_eq!(
        outcomes["resistor_currents"].1.as_deref(),
        Some("opted out: no operating point")
    );
}

// =========================================================================
// 4. Real-PDK DRC parity: Finding 1 (`--decks` on real sky130A & gf180mcuD
//    decks, beside their judge configurations), known violations, and
//    package guideline declines
// =========================================================================

#[test]
fn drc_real_pdk_decks_config_and_guideline_decline_parity() {
    let mut h = Harness::new("drc_real_pdk");
    let drc_list = |pdk: &str| PdkList {
        name: pdk.into(),
        checks: vec![
            tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC, false),
            tool_entry("antenna", CheckToolShape::CHECK_TOOL_SHAPE_DRC, false),
        ],
        ..Default::default()
    };
    let sky_list = h.write_proto("_main/sky_list.binpb", &drc_list("sky130A"));
    let gf_list = h.write_proto("_main/gf_list.binpb", &drc_list("gf180mcuD"));

    let only_own = |pdk: &str| DrcReport {
        cell: "inv".into(),
        pdk: pdk.into(),
        decks: vec![DrcDeck {
            kind: signoff_configs::OWN.into(),
            deck: "own.drc".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let sky_only_own = h.write_proto("_main/sky_own.binpb", &only_own("sky130A"));
    let gf_only_own = h.write_proto("_main/gf_own.binpb", &only_own("gf180mcuD"));
    let sky_complete = h.write_proto(
        "_main/sky_full.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "sky130A".into(),
            decks: vec![
                DrcDeck {
                    kind: signoff_configs::KLAYOUT_DRC.into(),
                    deck: "sky130A_mr.drc".into(),
                    options: vec![
                        "feol=true".into(),
                        "beol=true".into(),
                        "offgrid=true".into(),
                        "seal=false".into(),
                        "thr=1".into(),
                    ],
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

    let drc_args = |list: &str, manifest: &str, rep: &str, decks: &str, judge: &str| {
        vec![
            format!("--pdk-list={list}"),
            "--block=//test:inv".into(),
            format!("--pdk-manifest={manifest}"),
            "--entry=drc".into(),
            format!("--report={rep}"),
            format!("--decks={decks}"),
            format!("--config={judge}"),
            "--entry=antenna".into(),
            format!("--report={rep}"),
            format!("--decks={decks}"),
            format!("--config={judge}"),
        ]
    };

    // sky130A with only own.drc: drc FAILS (missing sky130A_mr.drc), antenna PASSES.
    let (s, out) = h.run_judge(&drc_args(
        &sky_list,
        SKY130_MANIFEST,
        &sky_only_own,
        SKY130_DECKS,
        SKY130_JUDGE,
    ));
    assert_eq!(s, 1);
    assert_eq!(out["drc"].0, "failure");
    assert!(out["drc"].1.as_deref().unwrap().contains("sky130A_mr.drc"));
    assert_eq!(out["antenna"].0, "passed");

    // sky130A complete report passes both.
    let (s, out) = h.run_judge(&drc_args(
        &sky_list,
        SKY130_MANIFEST,
        &sky_complete,
        SKY130_DECKS,
        SKY130_JUDGE,
    ));
    assert_eq!(s, 0);
    assert_eq!((out["drc"].0, out["antenna"].0), ("passed", "passed"));

    // Item 1 on real sky130A: omitted --decks and empty protobuf both fail.
    let (s_no_cfg, out_no_cfg) = h.run_judge(&[
        format!("--pdk-list={sky_list}"),
        "--block=//test:inv".into(),
        format!("--pdk-manifest={SKY130_MANIFEST}"),
        "--entry=drc".into(),
        format!("--report={sky_only_own}"),
        "--entry=antenna".into(),
        format!("--report={sky_only_own}"),
    ]);
    assert_eq!(s_no_cfg, 1);
    assert_eq!(
        (out_no_cfg["drc"].0, out_no_cfg["antenna"].0),
        ("error", "error")
    );
    assert!(
        out_no_cfg["drc"]
            .1
            .as_deref()
            .unwrap()
            .contains("requires --decks")
    );

    let empty_decks = h.write_bytes("_main/empty_sky_decks.binpb", b"");
    let (s_empty, out_empty) = h.run_judge(&drc_args(
        &sky_list,
        SKY130_MANIFEST,
        &sky_only_own,
        &empty_decks,
        SKY130_JUDGE,
    ));
    assert_eq!(s_empty, 1);
    assert_eq!(
        (out_empty["drc"].0, out_empty["antenna"].0),
        ("error", "error")
    );

    // Item 2 on real PDKs: gf180mcuD list with a complete sky130A report,
    // config, and manifest MUST fail with PDK mismatch.
    let (s_cross, _, err_cross) = h.run_judge_raw(&drc_args(
        &gf_list,
        SKY130_MANIFEST,
        &sky_complete,
        SKY130_DECKS,
        SKY130_JUDGE,
    ));
    assert_eq!(s_cross, 1);
    assert!(err_cross.contains("PDK mismatch"), "stderr={err_cross}");

    // gf180mcuD with only own.drc: BOTH drc and antenna FAIL (missing gf180mcu.drc).
    let (s, out) = h.run_judge(&drc_args(
        &gf_list,
        GF180_MANIFEST,
        &gf_only_own,
        GF180_DECKS,
        GF180_JUDGE,
    ));
    assert_eq!(s, 1);
    assert_eq!((out["drc"].0, out["antenna"].0), ("failure", "failure"));
    assert!(out["drc"].1.as_deref().unwrap().contains("gf180mcu.drc"));
    assert!(
        out["antenna"]
            .1
            .as_deref()
            .unwrap()
            .contains("gf180mcu.drc")
    );

    // gf180mcuD known violation (`ANT.1`) + guideline decline (`DFM.2`) parity.
    let gf_gl = h.write_proto(
        "_main/gf_gl.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "gf180mcuD".into(),
            violations: 1,
            decks: vec![
                DrcDeck {
                    kind: signoff_configs::KLAYOUT_DRC.into(),
                    deck: "gf180mcu.drc".into(),
                    options: vec!["variant=D".into(), "decks=all,-density".into()],
                    violations: 1,
                    rules: vec![DrcRule {
                        name: "ANT.1".into(),
                        description: "antenna ratio".into(),
                        violations: 1,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                DrcDeck {
                    kind: signoff_configs::OWN.into(),
                    deck: "own.drc".into(),
                    ..Default::default()
                },
            ],
            guidelines: vec![Rule {
                name: "dfm2_m1".into(),
                guideline: "DFM.2".into(),
                kind: 1.into(),
                violations: vec![Violation::default()],
                ..Default::default()
            }],
            guideline_findings: 1,
            guideline_origins: vec![GuidelineOrigin::default()],
            ..Default::default()
        },
    );
    let gf_files = h.write_dir_file(
        "_main/gf_files",
        "drc.lyrdb",
        "<report-database><categories><category><name>ANT.1</name></category>\
         </categories></report-database>",
    );
    let ant_exc = h.write_proto(
        "_main/ant_exc.binpb",
        &CheckExceptions {
            check: "antenna".into(),
            items: vec![ExtractedItem {
                name: "ANT.1".into(),
                why: "waived".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let gl_decline = h.write_proto(
        "_main/gl_decline.binpb",
        &GuidelineDeclines {
            declines: vec![ExtractedGuideline {
                guideline: "DFM.2".into(),
                why: "relaxed width declined".into(),
                outputs: vec![GuidelineOutput {
                    name: Some("dfm2_m1".into()),
                    count: Some(1),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );

    let gf_clean_signoff = h.write_proto(
        "_main/gf_clean_signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "gf180mcuD".into(),
            ..Default::default()
        },
    );

    for (with_decline, expected_status, expected_drc) in
        [(false, 1, "failure"), (true, 0, "passed")]
    {
        let mut old_argv = vec![
            "drc".into(),
            format!("--report={gf_gl}"),
            format!("--config={GF180_JUDGE}"),
            format!("--files={gf_files}"),
            format!("--listed=antenna|{ant_exc}"),
            format!("--signoff-report={gf_clean_signoff}"),
        ];
        if with_decline {
            old_argv.push(format!("--listed-guidelines={gl_decline}"));
        }
        let old_status = h.run_answers(&old_argv);

        let mut new_argv = vec![
            format!("--pdk-list={gf_list}"),
            "--block=//test:inv".into(),
            format!("--pdk-manifest={GF180_MANIFEST}"),
            "--entry=drc".into(),
            format!("--report={gf_gl}"),
            format!("--files={gf_files}"),
            format!("--decks={GF180_DECKS}"),
            format!("--config={GF180_JUDGE}"),
            format!("--signoff-report={gf_clean_signoff}"),
        ];
        if with_decline {
            new_argv.push(format!("--listed-guidelines={gl_decline}"));
        }
        new_argv.extend([
            "--entry=antenna".into(),
            format!("--report={gf_gl}"),
            format!("--listed=antenna|{ant_exc}"),
            format!("--decks={GF180_DECKS}"),
            format!("--config={GF180_JUDGE}"),
        ]);
        let (new_status, outcomes) = h.run_judge(&new_argv);
        assert_eq!(old_status, expected_status);
        assert_eq!(new_status, old_status);
        assert_eq!(
            (outcomes["drc"].0, outcomes["antenna"].0),
            (expected_drc, "passed")
        );
    }
}

/// `report` with its matched cuts' findings taken out and as many statements
/// in their place that waive no cut, so that its entry still fails with as
/// many problems, each a stale statement's.
fn stale_statements_for_findings(report: &mut SignoffReport) {
    let taken = report
        .findings
        .iter()
        .filter(|f| f.hazard == "matched_cuts")
        .count();
    report.findings.retain(|f| f.hazard != "matched_cuts");
    for at in 0..taken {
        report.stated_matched_cuts.push(StatedMatchedCuts {
            path: format!("X{at}"),
            devices: vec![format!("X{at}/M1")],
            why: "a stale statement".into(),
            ..Default::default()
        });
    }
}

/// `report` with its device sizes' findings taken out and an error of
/// measuring in each one's place, its `checked` kept.
fn errors_for_findings(report: &mut SignoffReport) {
    let taken = report
        .findings
        .iter()
        .filter(|f| f.hazard == "device_sizes")
        .count();
    report.findings.retain(|f| f.hazard != "device_sizes");
    for at in 0..taken {
        report.errors.push(SignoffError {
            hazard: "device_sizes".into(),
            reason: format!("an error in finding {at}'s place"),
            ..Default::default()
        });
    }
}

/// `report` with its redundant cuts' findings taken out and a stated single
/// cut in each one's place.
fn stated_cuts_for_findings(report: &mut SignoffReport) {
    let taken = report
        .findings
        .iter()
        .filter(|f| f.hazard == "redundant_cuts")
        .count();
    report.findings.retain(|f| f.hazard != "redundant_cuts");
    for at in 0..taken {
        report.stated.push(StatedSingleCuts {
            item: format!("n{at}: via1"),
            cuts: 1,
            why: "a stated cut".into(),
            ..Default::default()
        });
    }
}

/// A recorded case, the failing entry whose problems it substitutes, and
/// the substitution.
type Substitution = (&'static str, &'static str, fn(&mut SignoffReport));

/// One kind of problem in another's place, as many of them, in a failing
/// entry of a recorded case, whose verdicts the judge keeps: an error of
/// measuring for each finding (its `checked` kept), a stated single cut for
/// each unlisted redundant cut, and a stale matched-cuts statement for each
/// matched cuts' finding. The per-kind counts refuse each, apart from the
/// other checks of a recorded report (the pinned errors, the stated cuts).
#[test]
fn each_substitution_is_refused_by_its_problem_kinds() {
    let goldens = load_goldens("CONFORMANCE_REPORTS");
    let mut h = Harness::new("substitutions");
    let substitutions: [Substitution; 3] = [
        (
            "device_sizes_gf180mcuD",
            "device_sizes",
            errors_for_findings,
        ),
        (
            "redundant_cuts_gf180mcuD",
            "redundant_cuts",
            stated_cuts_for_findings,
        ),
        (
            "matched_cuts_gf180mcuD",
            "matched_cuts",
            stale_statements_for_findings,
        ),
    ];
    for (case, hazard, substitute) in substitutions {
        let (_, expected) = *RECORDED_SIGNOFF_FAILURES
            .iter()
            .find(|(name, _)| *name == case)
            .expect("the case's expectation");
        let mut report = goldens
            .reports
            .iter()
            .find(|g| g.name == case)
            .and_then(|g| g.report.as_option())
            .expect("the recorded report")
            .clone();
        substitute(&mut report);
        let pdk = report.pdk.clone();
        let list = declared_signoff_list(&pdk);
        let list_rloc = h.write_proto(&format!("_main/{case}_list.binpb"), &list);
        let (manifest, config) = if pdk == "gf180mcuD" {
            (GF180_MANIFEST, GF180_SIGNOFF_CONFIG)
        } else {
            (SKY130_MANIFEST, SKY130_SIGNOFF_CONFIG)
        };
        let failing: BTreeSet<&str> = expected.iter().map(|&(hazard, _)| hazard).collect();
        // The verdicts, the report's marks and the problems' total stand.
        let problems = verify_recorded_signoff_verdicts(
            &mut h, case, case, &report, &failing, &list, &list_rloc, manifest, config,
        )
        .unwrap_or_else(|err| panic!("{case}: {err}"));
        let (_, kinds) = expected
            .iter()
            .find(|(entry, _)| *entry == hazard)
            .expect("its entry");
        let total: usize = kinds.iter().map(|&(_, n)| n).sum();
        assert_eq!(
            problems[hazard].len(),
            total,
            "{case}: {:?}",
            problems[hazard]
        );
        let err = check_problem_kinds(case, expected, &problems)
            .expect_err("one kind of problem in another's place must be refused");
        assert!(
            err.starts_with(&format!(
                "{hazard} on {case}: its failure names the problems"
            )),
            "{err}"
        );
    }
}

/// The kinds are the judge's own result's: one problem's kind changed in it,
/// its words kept, as a stale listing's and an unmeasured item's words can
/// be the same, passes every check of the failure's words and is refused by
/// the kinds' counts.
#[test]
fn a_kind_changed_in_the_judge_s_result_is_refused() {
    let goldens = load_goldens("CONFORMANCE_REPORTS");
    let case = "matched_cuts_gf180mcuD";
    let (_, expected) = *RECORDED_SIGNOFF_FAILURES
        .iter()
        .find(|(name, _)| *name == case)
        .expect("the case's expectation");
    let report = goldens
        .reports
        .iter()
        .find(|g| g.name == case)
        .and_then(|g| g.report.as_option())
        .expect("the recorded report")
        .clone();
    let mut h = Harness::new("kind_changed");
    let list = declared_signoff_list("gf180mcuD");
    let list_rloc = h.write_proto("_main/list.binpb", &list);
    let failing: BTreeSet<&str> = expected.iter().map(|&(hazard, _)| hazard).collect();
    let suite = judge_recorded(
        &mut h,
        case,
        case,
        &report,
        &failing,
        &list,
        &list_rloc,
        GF180_MANIFEST,
        GF180_SIGNOFF_CONFIG,
    )
    .unwrap_or_else(|err| panic!("{err}"));
    let problems =
        check_recorded_outcome(case, &failing, &list, &suite).unwrap_or_else(|err| panic!("{err}"));
    check_problem_kinds(case, expected, &problems).unwrap_or_else(|err| panic!("{err}"));

    let mut changed = suite.clone();
    let matched = changed
        .cases
        .iter_mut()
        .find(|c| c.name == "matched_cuts")
        .expect("the matched cuts' case");
    let CaseOutcome::Failed { signoff, .. } = &mut matched.outcome else {
        panic!("{:?}", matched.outcome);
    };
    assert_eq!(signoff[0].kind, ProblemKind::Unlisted);
    signoff[0].kind = ProblemKind::StaleListing;
    let problems = check_recorded_outcome(case, &failing, &list, &changed)
        .unwrap_or_else(|err| panic!("its words are the judge's: {err}"));
    let err = check_problem_kinds(case, expected, &problems)
        .expect_err("a kind changed in the judge's result must be refused");
    assert!(
        err.starts_with(&format!(
            "matched_cuts on {case}: its failure names the problems {{Unlisted: 1, StaleListing: \
             1}}, expected {{Unlisted: 2}}"
        )),
        "{err}"
    );
}

/// Each problem of a failing entry counts once, whatever its words hold: a
/// line break and the words of another kind's problem in a stale
/// matched-cuts statement's reason, or in a finding's item, which a count of
/// the judge's printed lines would count as problems of their own. The
/// matched cuts' two unlisted findings taken out for two stale statements so
/// written are two stale statements; one of the findings taken out and the
/// other named as two unlisted findings is one unlisted finding. Nor does a
/// copy of the entry's failure, as the judge prints it, in the report's cell
/// name, which the judge prints too, stand for the entry's own problems.
#[test]
fn a_problem_counts_once_whatever_its_words() {
    let goldens = load_goldens("CONFORMANCE_REPORTS");
    let case = "matched_cuts_gf180mcuD";
    let (_, expected) = *RECORDED_SIGNOFF_FAILURES
        .iter()
        .find(|(name, _)| *name == case)
        .expect("the case's expectation");
    let original = goldens
        .reports
        .iter()
        .find(|g| g.name == case)
        .and_then(|g| g.report.as_option())
        .expect("the recorded report")
        .clone();
    let unlisted = "M9: 1.000 um, 2.00 of 0.5 um, which known_violations doesn't list on gf180mcuD";
    let mut statements = original.clone();
    stale_statements_for_findings(&mut statements);
    for statement in &mut statements.stated_matched_cuts {
        statement.why = format!("a)\n  matched_cuts: {unlisted}\n  matched_cuts: {unlisted}\n  (b");
    }
    let original_copy = original.clone();
    let mut renamed = original;
    let short: Vec<usize> = renamed
        .findings
        .iter()
        .enumerate()
        .filter(|(_, f)| f.hazard == "matched_cuts" && answers_reading::falls_short(f))
        .map(|(at, _)| at)
        .collect();
    let [kept, gone] = short[..] else {
        panic!("{case}'s matched cuts fall short twice: {short:?}");
    };
    renamed.findings[kept].item = format!("{unlisted}\n  matched_cuts: M8");
    renamed.findings.remove(gone);

    let mut h = Harness::new("counts_once");
    let list = declared_signoff_list("gf180mcuD");
    let list_rloc = h.write_proto("_main/list.binpb", &list);
    let failing: BTreeSet<&str> = expected.iter().map(|&(hazard, _)| hazard).collect();
    // A copy of the heading and the problems of the matched cuts' failure as
    // the judge prints them of the recorded report, in the cell's name, which
    // the summary prints, with one of the entry's findings taken out: the
    // problems are the entry's own, apart from what else the judge prints.
    let given = verify_recorded_signoff_verdicts(
        &mut h,
        case,
        "recorded",
        &original_copy,
        &failing,
        &list,
        &list_rloc,
        GF180_MANIFEST,
        GF180_SIGNOFF_CONFIG,
    )
    .unwrap_or_else(|err| panic!("{err}"));
    let mut celled = original_copy.clone();
    celled.cell = std::iter::once(format!(
        "{}\n\nThe matched_cuts check fails:\n",
        celled.cell
    ))
    .chain(
        given["matched_cuts"]
            .iter()
            .map(|p| format!("  {}\n", p.text)),
    )
    .collect();
    let gone = celled
        .findings
        .iter()
        .position(|f| f.hazard == "matched_cuts" && answers_reading::falls_short(f))
        .expect("a matched cut that falls short");
    celled.findings.remove(gone);
    for (tag, report, named) in [
        ("statements", &statements, "{StaleStatement: 2}"),
        ("renamed", &renamed, "{Unlisted: 1}"),
        ("celled", &celled, "{Unlisted: 1}"),
    ] {
        let problems = verify_recorded_signoff_verdicts(
            &mut h,
            case,
            tag,
            report,
            &failing,
            &list,
            &list_rloc,
            GF180_MANIFEST,
            GF180_SIGNOFF_CONFIG,
        )
        .unwrap_or_else(|err| panic!("{tag}: {err}"));
        let err = check_problem_kinds(case, expected, &problems)
            .expect_err("a problem's words must not count as problems of their own");
        assert!(
            err.starts_with(&format!(
                "matched_cuts on {case}: its failure names the problems {named}, expected \
                 {{Unlisted: 2}}"
            )),
            "{tag}: {err}"
        );
    }
}

/// Each recorded case is tested once and whole: a second copy of one
/// recorded report in another's place is refused, as is a recorded report
/// left out, another case's payload under a case's own name, a stated single
/// cut taken out or its count changed, an error of measuring in a finding's
/// place, with or without its `checked`, a failing entry's finding taken
/// out, and stale matched-cuts statements in its findings' place, though
/// each failing entry still fails.
#[test]
fn recorded_reports_are_each_tested_once() {
    let goldens = load_goldens("CONFORMANCE_REPORTS");
    let at = |name: &str| {
        goldens
            .reports
            .iter()
            .position(|g| g.name == name)
            .unwrap_or_else(|| panic!("recorded report {name}"))
    };
    let mut h = Harness::new("each_once");

    let mut copied = goldens.clone();
    copied.reports[at("contact_coverage_sky130A")] =
        goldens.reports[at("contact_coverage_gf180mcuD")].clone();
    let err = verify_recorded_signoff_set(&mut h, &copied)
        .expect_err("a second copy of one recorded case must be refused");
    assert!(
        err.contains("contact_coverage_gf180mcuD has no expectation left"),
        "{err}"
    );

    let mut short = goldens.clone();
    short.reports.remove(at("tap_distance_sky130A"));
    let err = verify_recorded_signoff_set(&mut h, &short)
        .expect_err("a recorded case left out must be refused");
    assert!(
        err.contains("no recorded report took") && err.contains("tap_distance_sky130A"),
        "{err}"
    );

    // Another case's payload under the case's own name: both reports name
    // the same cell, so only their payloads tell them apart.
    let mut relabelled = goldens.clone();
    relabelled.reports[at("redundant_cuts_stated_gf180mcuD")].report = goldens.reports
        [at("redundant_cuts_gf180mcuD")]
    .report
    .clone();
    let err = verify_recorded_signoff_set(&mut h, &relabelled)
        .expect_err("another case's payload under a case's name must be refused");
    assert!(
        err.contains("redundant_cuts_stated_gf180mcuD's report is redundant_cuts_gf180mcuD's"),
        "{err}"
    );

    // A changed recorded case, whose failing entries still fail: a stated
    // single cut taken out, while another still fails the redundant cuts; a
    // stated count changed; and a finding of a failing entry taken out.
    let changed = |edit: &dyn Fn(&mut SignoffReport), case: &str| {
        let mut changed = goldens.clone();
        edit(changed.reports[at(case)].report.get_or_insert_default());
        changed
    };
    let stated = "redundant_cuts_stated_gf180mcuD";
    for (tag, edited) in [
        (
            "a statement taken out",
            changed(&|r| r.stated.retain(|s| s.item != "b: contact"), stated),
        ),
        (
            "a stated count changed",
            changed(
                &|r| {
                    for s in r.stated.iter_mut().filter(|s| s.item == "b: contact") {
                        s.cuts = 19;
                    }
                },
                stated,
            ),
        ),
        // Its item renamed to carry the words that a stated cut's problem
        // writes after an item, and its count changed: the problem's item
        // and count are the statement's, whatever the words read.
        (
            "a stated item renamed with a count's words",
            changed(
                &|r| {
                    for s in r.stated.iter_mut().filter(|s| s.item == "b: contact") {
                        s.item = "b: contact has 2 stated single cuts".into();
                        s.cuts = 19;
                    }
                },
                stated,
            ),
        ),
    ] {
        let err = verify_recorded_signoff_set(&mut h, &edited)
            .expect_err("a changed stated single cut must be refused");
        assert!(
            err.starts_with(&format!(
                "redundant_cuts on {stated}: its failure names the stated single cuts"
            )),
            "{tag}: {err}"
        );
    }
    // An error of measuring in a finding's place, whose entry still fails
    // with as many problems: with its `checked` taken out too, which the
    // judge would take the error for, and with it kept.
    let sizes = "device_sizes_gf180mcuD";
    let in_place = |r: &mut SignoffReport| {
        r.findings.retain(|f| f.hazard != "device_sizes");
        r.errors.push(SignoffError {
            hazard: "device_sizes".into(),
            reason: "an error in a finding's place".into(),
            ..Default::default()
        });
    };
    let unchecked = changed(
        &|r| {
            in_place(r);
            r.checked.retain(|c| c != "device_sizes");
        },
        sizes,
    );
    let err = verify_recorded_signoff_set(&mut h, &unchecked)
        .expect_err("an error in a finding's and `checked`'s place must be refused");
    assert!(
        err.starts_with(&format!(
            "{sizes} doesn't say that these judged checks ran, by `checked`: [\"device_sizes\"]"
        )),
        "{err}"
    );
    let checked = changed(&in_place, sizes);
    let err = verify_recorded_signoff_set(&mut h, &checked)
        .expect_err("an error that no expectation pins must be refused");
    assert!(
        err.starts_with(&format!("{sizes} carries the errors of measuring")),
        "{err}"
    );

    let fewer = changed(
        &|r| {
            let at = r
                .findings
                .iter()
                .position(|f| f.hazard == "well_bias")
                .expect("a well bias finding");
            r.findings.remove(at);
        },
        "well_bias_gf180mcuD",
    );
    let err = verify_recorded_signoff_set(&mut h, &fewer)
        .expect_err("a failing entry's finding taken out must be refused");
    assert!(
        err.starts_with(
            "well_bias on well_bias_gf180mcuD: its failure names the problems {Unlisted: 3}, \
             expected {Unlisted: 4}"
        ),
        "{err}"
    );
    let stale = changed(&stale_statements_for_findings, "matched_cuts_gf180mcuD");
    let err = verify_recorded_signoff_set(&mut h, &stale)
        .expect_err("stale statements in the matched cuts' findings' place must be refused");
    assert!(
        err.starts_with(
            "matched_cuts on matched_cuts_gf180mcuD: its failure names the problems \
             {StaleStatement: 2}, expected {Unlisted: 2}"
        ),
        "{err}"
    );
}

#[test]
fn recorded_verdicts_catch_an_extra_failing_hazard() {
    let goldens = load_goldens("CONFORMANCE_REPORTS");
    // A failing gf180mcuD report, whose declared list holds an unimplemented
    // entry (`routing_over_resistors`) beside its sign-off tool entries.
    let (base_name, base_expected) = RECORDED_SIGNOFF_FAILURES
        .iter()
        .find(|(name, failing)| !failing.is_empty() && name.ends_with("_gf180mcuD"))
        .expect("at least one failing recorded gf180mcuD signoff report");
    let base_report = goldens
        .reports
        .iter()
        .find(|g| g.name == *base_name)
        .and_then(|g| g.report.as_option())
        .expect("recorded report")
        .clone();
    let (pdk_manifest, signoff_config) = if base_report.pdk == "gf180mcuD" {
        (GF180_MANIFEST, GF180_SIGNOFF_CONFIG)
    } else {
        (SKY130_MANIFEST, SKY130_SIGNOFF_CONFIG)
    };
    let expected_set: BTreeSet<&str> = base_expected.iter().map(|&(hazard, _)| hazard).collect();
    let extra_hazard = ["well_bias", "tap_distance", "tap_contacts"]
        .into_iter()
        .find(|h| !expected_set.contains(h))
        .expect("spare hazard not already failing");

    let mut h = Harness::new("extra_hazard");
    let pdk_list = declared_signoff_list(&base_report.pdk);
    let list_rloc = h.write_proto("_main/pdk_list.binpb", &pdk_list);

    verify_recorded_signoff_verdicts(
        &mut h,
        base_name,
        "base",
        &base_report,
        &expected_set,
        &pdk_list,
        &list_rloc,
        pdk_manifest,
        signoff_config,
    )
    .expect("baseline recorded report must keep its verdicts");

    // Inject an unexpected extra failing hazard onto the already-failing report:
    // exit status stays 1, yet the per-entry check rejects it.
    let mut augmented = base_report.clone();
    augmented.errors.push(SignoffError {
        hazard: extra_hazard.into(),
        reason: "unexpected injected failure".into(),
        ..Default::default()
    });
    let err = verify_recorded_signoff_verdicts(
        &mut h,
        base_name,
        "aug_reject",
        &augmented,
        &expected_set,
        &pdk_list,
        &list_rloc,
        pdk_manifest,
        signoff_config,
    )
    .expect_err("the per-entry check must reject an extra failing hazard");
    assert!(
        err.starts_with(&format!("{extra_hazard} on {base_name}: got \"failure\"")),
        "expected the extra hazard {extra_hazard} rejected, got: {err}"
    );

    // Adding the injected hazard to the expected set passes the check again.
    let mut expected_with_extra = expected_set;
    expected_with_extra.insert(extra_hazard);
    verify_recorded_signoff_verdicts(
        &mut h,
        base_name,
        "aug_accept",
        &augmented,
        &expected_with_extra,
        &pdk_list,
        &list_rloc,
        pdk_manifest,
        signoff_config,
    )
    .expect("augmented report must pass the check when the extra hazard is expected");

    // A hazard that no sign-off tool entry of the declared list judges is
    // refused before the judge runs, so that no recorded verdict goes
    // unjudged: one that the list doesn't name; an error under the listed
    // but unimplemented `routing_over_resistors`, which the judge skips, so
    // that the run's status and every judged entry's outcome stay as they
    // were; and an expected failure of that entry.
    let unimplemented = "routing_over_resistors";
    assert!(
        pdk_list
            .checks
            .iter()
            .any(|c| c.key == unimplemented && matches!(c.kind, Some(CheckKind::Unimplemented(_)))),
        "the declared gf180mcuD list holds {unimplemented} unimplemented"
    );
    let refused = |h: &mut Harness,
                   tag: &str,
                   report: &SignoffReport,
                   expected: &BTreeSet<&str>,
                   list: &PdkList,
                   list_rloc: &str,
                   hazard: &str| {
        let err = verify_recorded_signoff_verdicts(
            h,
            base_name,
            tag,
            report,
            expected,
            list,
            list_rloc,
            pdk_manifest,
            signoff_config,
        )
        .expect_err("a hazard that no sign-off tool entry judges must be refused");
        assert!(
            err.contains("no sign-off tool entry") && err.contains(hazard),
            "expected {hazard} refused ({tag}), got: {err}"
        );
    };
    let mut unlisted = augmented.clone();
    unlisted.checked.push("butted_taps".into());
    refused(
        &mut h,
        "unlisted",
        &unlisted,
        &expected_with_extra,
        &pdk_list,
        &list_rloc,
        "butted_taps",
    );
    let mut skipped = augmented;
    skipped.errors.push(SignoffError {
        hazard: unimplemented.into(),
        reason: "an error under an unimplemented entry".into(),
        ..Default::default()
    });
    refused(
        &mut h,
        "unimplemented_error",
        &skipped,
        &expected_with_extra,
        &pdk_list,
        &list_rloc,
        unimplemented,
    );
    let mut expected_skipped = expected_with_extra.clone();
    expected_skipped.insert(unimplemented);
    refused(
        &mut h,
        "unimplemented_expected",
        &base_report,
        &expected_skipped,
        &pdk_list,
        &list_rloc,
        unimplemented,
    );

    // An expected failure of a check that never ran: its findings, its
    // estimates and its `checked` taken out of the report, so that the
    // judge fails its entry as one that "did not report it", which the
    // expectation alone would match; the check refuses the report instead.
    let (gone, _) = *base_expected.first().expect("an expected failure");
    let mut unreported = base_report.clone();
    unreported.checked.retain(|c| c != gone);
    unreported.findings.retain(|f| f.hazard != gone);
    unreported.errors.retain(|e| e.hazard != gone);
    unreported.estimated.retain(|e| e.hazard != gone);
    let expected_base: BTreeSet<&str> = base_expected.iter().map(|&(hazard, _)| hazard).collect();
    let err = verify_recorded_signoff_verdicts(
        &mut h,
        base_name,
        "unreported",
        &unreported,
        &expected_base,
        &pdk_list,
        &list_rloc,
        pdk_manifest,
        signoff_config,
    )
    .expect_err("an expected failure of a check that never ran must be refused");
    assert!(
        err.contains("doesn't say that these judged checks ran") && err.contains(gone),
        "expected {gone} refused as unreported, got: {err}"
    );

    // The block's statements fail the redundant cuts and the matched cuts,
    // so each needs its sign-off tool entry, even of a report that holds
    // nothing else of them.
    for (field, hazard) in [
        ("stated", "redundant_cuts"),
        ("stated_matched_cuts", "matched_cuts"),
    ] {
        let mut statements = SignoffReport {
            cell: "toy".into(),
            pdk: base_report.pdk.clone(),
            ..Default::default()
        };
        if field == "stated" {
            statements.stated.push(StatedSingleCuts::default());
        } else {
            statements
                .stated_matched_cuts
                .push(StatedMatchedCuts::default());
        }
        let mut without = pdk_list.clone();
        without.checks.retain(|c| c.key != hazard);
        let without_rloc = h.write_proto(&format!("_main/without_{hazard}.binpb"), &without);
        refused(
            &mut h,
            field,
            &statements,
            &BTreeSet::new(),
            &without,
            &without_rloc,
            hazard,
        );
    }
}

#[test]
fn drc_rejects_foreign_signoff_report_for_guidelines() {
    let mut h = Harness::new("drc_foreign_signoff");
    let gf_list = h.write_proto(
        "_main/gf_list.binpb",
        &PdkList {
            name: "gf180mcuD".into(),
            checks: vec![
                tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC, false),
                tool_entry("antenna", CheckToolShape::CHECK_TOOL_SHAPE_DRC, false),
            ],
            ..Default::default()
        },
    );
    let gf_drc_report = h.write_proto(
        "_main/gf_drc.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "gf180mcuD".into(),
            decks: vec![
                DrcDeck {
                    kind: signoff_configs::KLAYOUT_DRC.into(),
                    deck: "gf180mcu.drc".into(),
                    options: vec!["variant=D".into(), "decks=all,-density".into()],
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
    let gf_files = h.write_dir_file("_main/gf_files", "empty.txt", "");
    let gf_g13_signoff = h.write_proto(
        "_main/gf_g13_signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "gf180mcuD".into(),
            g13_lines: vec![G13LineFinding {
                layer: "m1".into(),
                kind: cell_rust_proto::ledare::RelaxedKind::RELAXED_WIDTH.into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let sky_clean_signoff = h.write_proto(
        "_main/sky_clean_signoff.binpb",
        &SignoffReport {
            cell: "inv".into(),
            pdk: "sky130A".into(),
            ..Default::default()
        },
    );

    // Baseline: with its own gf180mcuD sign-off report, both legacy
    // `answers_reading drc` and `signoff_judge` fail G13.
    let (old_status, old_stdout) = h.run_answers_full(&[
        "drc".into(),
        format!("--report={gf_drc_report}"),
        format!("--config={GF180_JUDGE}"),
        format!("--files={gf_files}"),
        format!("--signoff-report={gf_g13_signoff}"),
    ]);
    assert_eq!(old_status, 1, "legacy drc should fail G13:\n{old_stdout}");
    assert!(old_stdout.contains("G13:"), "legacy stdout:\n{old_stdout}");

    let (own_status, own_outcomes) = h.run_judge(&[
        format!("--pdk-list={gf_list}"),
        "--block=//test:inv".into(),
        format!("--pdk-manifest={GF180_MANIFEST}"),
        "--entry=drc".into(),
        format!("--report={gf_drc_report}"),
        format!("--files={gf_files}"),
        format!("--decks={GF180_DECKS}"),
        format!("--config={GF180_JUDGE}"),
        format!("--signoff-report={gf_g13_signoff}"),
        "--entry=antenna".into(),
        format!("--report={gf_drc_report}"),
        format!("--decks={GF180_DECKS}"),
        format!("--config={GF180_JUDGE}"),
    ]);
    assert_eq!(own_status, 1);
    assert_eq!(own_outcomes["drc"].0, "failure");
    assert!(own_outcomes["drc"].1.as_deref().unwrap().contains("G13:"));

    // Substituting a clean sky130A sign-off report MUST NOT pass: the judge
    // must reject the foreign secondary report's PDK before using its evidence.
    let (foreign_status, foreign_outcomes) = h.run_judge(&[
        format!("--pdk-list={gf_list}"),
        "--block=//test:inv".into(),
        format!("--pdk-manifest={GF180_MANIFEST}"),
        "--entry=drc".into(),
        format!("--report={gf_drc_report}"),
        format!("--files={gf_files}"),
        format!("--decks={GF180_DECKS}"),
        format!("--config={GF180_JUDGE}"),
        format!("--signoff-report={sky_clean_signoff}"),
        "--entry=antenna".into(),
        format!("--report={gf_drc_report}"),
        format!("--decks={GF180_DECKS}"),
        format!("--config={GF180_JUDGE}"),
    ]);
    assert_eq!(foreign_status, 1);
    assert_eq!(foreign_outcomes["drc"].0, "error");
    assert!(
        foreign_outcomes["drc"]
            .1
            .as_deref()
            .unwrap()
            .contains("PDK mismatch"),
        "expected PDK mismatch error, got {:?}",
        foreign_outcomes["drc"]
    );
}

#[test]
fn drc_entry_manifest_override_is_validated_with_and_without_filter() {
    let mut h = Harness::new("drc_entry_manifest_override");
    let sky_list = h.write_proto(
        "_main/sky_list.binpb",
        &PdkList {
            name: "sky130A".into(),
            checks: vec![
                tool_entry("drc", CheckToolShape::CHECK_TOOL_SHAPE_DRC, false),
                tool_entry("antenna", CheckToolShape::CHECK_TOOL_SHAPE_DRC, false),
            ],
            ..Default::default()
        },
    );
    let sky_complete = h.write_proto(
        "_main/sky_full.binpb",
        &DrcReport {
            cell: "inv".into(),
            pdk: "sky130A".into(),
            decks: vec![
                DrcDeck {
                    kind: signoff_configs::KLAYOUT_DRC.into(),
                    deck: "sky130A_mr.drc".into(),
                    options: vec![
                        "feol=true".into(),
                        "beol=true".into(),
                        "offgrid=true".into(),
                        "seal=false".into(),
                        "thr=1".into(),
                    ],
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
    let argv = vec![
        format!("--pdk-list={sky_list}"),
        "--block=//test:inv".into(),
        format!("--pdk-manifest={SKY130_MANIFEST}"),
        "--entry=drc".into(),
        format!("--report={sky_complete}"),
        format!("--decks={SKY130_DECKS}"),
        format!("--config={SKY130_JUDGE}"),
        "--entry=antenna".into(),
        format!("--report={sky_complete}"),
        format!("--decks={SKY130_DECKS}"),
        format!("--config={SKY130_JUDGE}"),
        format!("--pdk-manifest={GF180_MANIFEST}"),
    ];

    for (tag, filter, expected_drc) in [
        ("unfiltered", None, "passed"),
        ("filtered", Some("antenna"), "skipped"),
    ] {
        let (status, outcomes) = h.run_judge_filtered(&argv, filter);
        assert_eq!(status, 1, "foreign entry manifest must fail ({tag})");
        assert_eq!(outcomes["drc"].0, expected_drc, "{tag}");
        assert_eq!(outcomes["antenna"].0, "error", "{tag}");
        assert!(
            outcomes["antenna"]
                .1
                .as_deref()
                .unwrap()
                .contains("PDK mismatch"),
            "expected PDK mismatch on antenna ({tag}), got {:?}",
            outcomes["antenna"]
        );
    }
}
