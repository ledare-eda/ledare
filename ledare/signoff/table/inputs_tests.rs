// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the table reads of a process, on files of the test's own: the
//! refusals of table.py's `_binary` and `_package`, what the block lists and
//! takes, and the Rust table's own files.

use std::path::PathBuf;

use buffa::Message;
use exceptions_rust_proto::ledare::{CheckExceptions, ExtractedItem};
use list_rust_proto::ledare::{CheckEntry, PoolEntry, check_entry::Kind as CheckKind};

use super::*;
use crate::arguments::{Estimate, parse};

/// A directory of the test's own.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let found = root.join(name);
    let _ = std::fs::remove_dir_all(&found);
    std::fs::create_dir_all(&found).expect("made");
    found
}

/// `message` written to `name` in `at`, by its absolute path.
fn written(at: &Path, name: &str, message: &impl Message) -> String {
    let path = at.join(name);
    std::fs::write(&path, message.encode_to_vec()).expect("written");
    path.to_string_lossy().into_owned()
}

fn nothing(_: &str) -> Option<PathBuf> {
    None
}

fn drc(cell: &str) -> DrcReport {
    DrcReport {
        cell: cell.to_string(),
        ..Default::default()
    }
}

/// A process of `reports`, by check.
fn process(reports: &[(&str, Vec<String>)]) -> Process {
    let mut found = Process::new("sky130A");
    for (check, paths) in reports {
        found.reports.push((check.to_string(), paths.clone()));
    }
    found
}

#[test]
fn a_check_writes_one_report_that_names_its_cell() {
    let at = directory("one_report");
    let named = written(&at, "drc.binpb", &drc("inverter_f6005fb69efb"));
    let unnamed = written(&at, "lvs.binpb", &LvsReport::default());
    let reports = read(&process(&[("drc", vec![named.clone()])]), &nothing).expect("read");
    assert_eq!(reports.drc.expect("DRC's").cell, "inverter_f6005fb69efb");
    assert!(reports.lvs.is_none() && reports.spec.is_empty() && reports.circuit.is_none());
    assert_eq!(
        read(
            &process(&[("drc", vec![named.clone(), named.clone()])]),
            &nothing
        ),
        Err("2 reports where a check writes one".to_string())
    );
    assert_eq!(
        read(
            &process(&[("drc", vec![named.clone()]), ("lvs", vec![unnamed.clone()])]),
            &nothing
        ),
        Err(format!("{unnamed} is no LvsReport: it names no cell"))
    );
    let missing = at.join("missing.binpb").to_string_lossy().into_owned();
    assert_eq!(
        read(&process(&[("drc", vec![missing.clone()])]), &nothing),
        Err(format!("{missing}: No such file or directory (os error 2)"))
    );
    let corrupt = at.join("corrupt.binpb");
    std::fs::write(&corrupt, b"\xff\xff").expect("written");
    let corrupt = corrupt.to_string_lossy().into_owned();
    assert!(
        read(&process(&[("drc", vec![corrupt.clone()])]), &nothing)
            .expect_err("refused")
            .starts_with(&format!("{corrupt} is no DrcReport: "))
    );
}

/// The first refusal is in table.py's order: DRC's before LVS's.
#[test]
fn the_first_refusal_in_the_pythons_order() {
    let at = directory("order");
    let unnamed_drc = written(&at, "drc.binpb", &DrcReport::default());
    let unnamed_lvs = written(&at, "lvs.binpb", &LvsReport::default());
    assert_eq!(
        read(
            &process(&[
                ("lvs", vec![unnamed_lvs]),
                ("drc", vec![unnamed_drc.clone()])
            ]),
            &nothing
        ),
        Err(format!("{unnamed_drc} is no DrcReport: it names no cell"))
    );
}

#[test]
fn a_layout_writes_one_circuit_that_names_its_top() {
    let at = directory("circuit");
    let top = Package {
        top: "inverter".to_string(),
        ..Default::default()
    };
    let named = written(&at, "circuit.binpb", &top);
    let unnamed = written(&at, "unnamed.binpb", &Package::default());
    let reports = read(&process(&[("circuit", vec![named.clone()])]), &nothing).expect("read");
    assert_eq!(reports.circuit.expect("the circuit").top, "inverter");
    assert_eq!(
        read(
            &process(&[("circuit", vec![named.clone(), named])]),
            &nothing
        ),
        Err("2 circuits where a layout writes one".to_string())
    );
    assert_eq!(
        read(&process(&[("circuit", vec![unnamed.clone()])]), &nothing),
        Err(format!("{unnamed} is no Package: it names no top module"))
    );
}

/// The spec's shards, each compiled to binary, in their order.
#[test]
fn the_specs_shards() {
    let at = directory("spec");
    let shard = |module: &str| SpecReport {
        module: module.to_string(),
        ..Default::default()
    };
    let first = written(&at, "spec_0.binpb", &shard("a"));
    let second = written(&at, "spec_1.binpb", &shard("b"));
    let after = written(&at, "postlayout_0.binpb", &shard("c"));
    let reports = read(
        &process(&[("spec", vec![first, second]), ("postlayout", vec![after])]),
        &nothing,
    )
    .expect("read");
    let cells = |found: &[SpecReport]| found.iter().map(|r| r.module.clone()).collect::<Vec<_>>();
    assert_eq!(cells(&reports.spec), ["a", "b"]);
    assert_eq!(cells(&reports.postlayout), ["c"]);
}

/// KLayout's rules, of each directory of DRC's files that holds its report;
/// none of one that doesn't.
#[test]
fn klayouts_rules_of_drcs_files() {
    let at = directory("lyrdb");
    let files = at.join("drc_files");
    std::fs::create_dir_all(&files).expect("made");
    std::fs::write(
        files.join("drc.lyrdb"),
        "<report-database><categories><category><name>M1.1</name></category>\
         </categories></report-database>",
    )
    .expect("written");
    let empty = at.join("empty");
    std::fs::create_dir_all(&empty).expect("made");
    let paths = [
        files.to_string_lossy().into_owned(),
        empty.to_string_lossy().into_owned(),
    ];
    let reports = read(&process(&[("drc_files", paths.to_vec())]), &nothing).expect("read");
    assert_eq!(reports.drc_rules, ["M1.1"]);
}

/// A file is found in the runfiles where they have it, else read as it is.
#[test]
fn a_file_by_its_path_in_the_runfiles() {
    let at = directory("runfiles");
    let path = PathBuf::from(written(&at, "drc.binpb", &drc("x")));
    let find = |rlocation: &str| (rlocation == "_main/drc.binpb").then(|| path.clone());
    assert_eq!(located("_main/drc.binpb", &find), path);
    assert_eq!(located("_main/other", &find), PathBuf::from("_main/other"));
    assert_eq!(
        located("/abs/drc.binpb", &find),
        PathBuf::from("/abs/drc.binpb")
    );
    let reports = read(
        &process(&[("drc", vec!["_main/drc.binpb".to_string()])]),
        &find,
    )
    .expect("read");
    assert_eq!(reports.drc.expect("DRC's").cell, "x");
}

/// `runfiles_or_path` locates files and directories by direct relative path
/// when no runfiles entry matches, as a Bazel build action passes execroot
/// paths.
#[test]
fn exec_paths_are_located_without_runfiles() {
    let at = directory("exec_paths");
    let drc_abs = PathBuf::from(written(&at, "drc.binpb", &drc("exec_cell")));
    let cwd = std::env::current_dir().expect("cwd");
    let rel = |target: &Path| -> String {
        let mut up = PathBuf::new();
        for _ in cwd.components() {
            up.push("..");
        }
        let joined = up.join(target.strip_prefix("/").unwrap_or(target));
        assert!(!joined.is_absolute(), "expected relative path: {joined:?}");
        joined.to_string_lossy().into_owned()
    };
    let drc_rel = rel(&drc_abs);
    let args_abs = at.join("table.args");
    std::fs::write(
        &args_abs,
        format!("--process=sky130A\n--report=drc|{drc_rel}\n"),
    )
    .expect("written");
    let args_rel = rel(&args_abs);
    let dir_rel = rel(&at);
    let missing_rel = rel(&at.join("missing.binpb"));

    let find = runfiles_or_path();
    assert_eq!(find(&drc_rel), Some(PathBuf::from(&drc_rel)));
    assert_eq!(find(&dir_rel), Some(PathBuf::from(&dir_rel)));
    assert_eq!(find(&missing_rel), None);
    let argv = vec!["--target=//t:t".to_string(), format!("@{args_rel}")];
    let (_, block) = crate::arguments::read_command(&argv, &find).expect("expanded");
    let reports = read(&block.processes[0], &find).expect("read");
    assert_eq!(reports.drc.expect("DRC's").cell, "exec_cell");
}

/// A block of a process: its descriptor, its matching configuration and
/// its PDK list given, and what else `arguments` give.
fn block_of_list(at: &Path, list: &PdkList, arguments: &[&str]) -> (Block, Process) {
    let descriptor = Pdk {
        name: "sky130A".to_string(),
        ..Default::default()
    };
    let descriptor = written(at, "sky130A.binpb", &descriptor);
    let matching = written(
        at,
        "matching_config.binpb",
        &matching_config_rust_proto::ledare::MatchingConfig::default(),
    );
    let list_path = written(at, "sky130A_list.binpb", list);
    let mut argv: Vec<String> = vec![format!("--list=sky130A|{list_path}")];
    argv.extend(arguments.iter().map(|a| a.to_string()));
    argv.extend([
        "--process=sky130A".to_string(),
        format!("--matching-config={matching}"),
        format!("--descriptor={descriptor}"),
    ]);
    let (_, block) = parse(&argv).expect("parsed");
    let process = block.processes[0].clone();
    (block, process)
}

fn default_list() -> PdkList {
    PdkList {
        name: "sky130A".to_string(),
        checks: vec![
            CheckEntry {
                key: "drc".to_string(),
                title: "DRC".to_string(),
                unfinished: true,
                kind: Some(CheckKind::Tool(Box::default())),
                ..Default::default()
            },
            CheckEntry {
                key: "tap_distance".to_string(),
                title: "Tap distance".to_string(),
                unfinished: true,
                kind: Some(CheckKind::Tool(Box::default())),
                ..Default::default()
            },
            CheckEntry {
                key: "spec_held_example".to_string(),
                title: "Spec held".to_string(),
                kind: Some(CheckKind::SpecHeld(Box::default())),
                ..Default::default()
            },
        ],
        pools: vec![PoolEntry {
            opt_out_key: "pool_opt_out".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn block_of(at: &Path, arguments: &[&str]) -> (Block, Process) {
    block_of_list(at, &default_list(), arguments)
}

/// What the block lists, by check, and why it opts out, of its extracted
/// files; unknown keys (and keys omitted from `PdkList`) are refused when
/// reading the process, with unfinishing keys derived from `PdkList`.
#[test]
fn what_the_block_lists() {
    let at = directory("listed");
    let item = ExtractedItem {
        name: "M1".to_string(),
        why: "a reason".to_string(),
        at_most: Some(1.25),
        ..Default::default()
    };
    let listing = CheckExceptions {
        check: "tap_distance".to_string(),
        items: vec![item],
        ..Default::default()
    };
    let entries = written(&at, "tap_distance.binpb", &listing);
    let opted = CheckExceptions {
        check: "drops".to_string(),
        unchecked_why: Some("a | in it".to_string()),
        ..Default::default()
    };
    let opted = written(&at, "drops.binpb", &opted);
    let pool_opted = CheckExceptions {
        check: "pool_opt_out".to_string(),
        unchecked_why: Some("pool opt out".to_string()),
        ..Default::default()
    };
    let pool_opted = written(&at, "pool_opt_out.binpb", &pool_opted);
    let (block, mut process) = block_of(&at, &[]);
    process.listed = vec![
        format!("tap_distance|{entries}"),
        format!("drops|{opted}"),
        format!("pool_opt_out|{pool_opted}"),
    ];
    let found = read_process(&block, &process, &nothing)
        .expect("read")
        .listed;
    let tap = found.entries("tap_distance");
    assert_eq!(
        tap.get("M1"),
        Some(&Entry {
            why: "a reason".to_string(),
            at_most: Some(1.25)
        })
    );
    assert!(found.entries("drc").is_empty() && found.entries("nothing").is_empty());
    assert_eq!(found.why_unchecked("drops"), "a | in it");
    assert_eq!(found.why_unchecked("pool_opt_out"), "pool opt out");
    assert_eq!(found.why_unchecked("drc"), "");
    assert_eq!(
        found.unfinishing,
        BTreeSet::from([
            "drc".to_string(),
            "postlayout".to_string(),
            "tap_distance".to_string(),
        ])
    );

    // An unknown check key (or one omitted from PdkList) is refused, quoted
    // as Python's repr.
    let mut bogus = process.clone();
    bogus.listed = vec!["it's|/tmp/bogus.binpb".to_string()];
    let refusal = read_process(&block, &bogus, &nothing).expect_err("refused");
    assert!(
        refusal.contains("names 'it\\'s', which this test doesn't read:"),
        "{refusal}"
    );

    // A spec-held entry is not a valid --listed key.
    let mut spec_held = process.clone();
    spec_held.listed = vec!["spec_held_example|/tmp/x.binpb".to_string()];
    let refusal = read_process(&block, &spec_held, &nothing).expect_err("refused");
    assert!(refusal.contains("names 'spec_held_example'"), "{refusal}");
}

/// Why the block declines or overrides each estimate, the latter of the
/// process alone; what it takes of the estimates of a check's figures that
/// the process has; and its own figures for its transients there.
#[test]
fn what_the_block_takes_of_ledares_estimates() {
    use exceptions_rust_proto::ledare::{
        EstimateReasons, ExtractedEstimateDecline, ExtractedEstimateFigure,
        ExtractedEstimateOverride, ExtractedTransientFigure, TransientFigures,
    };
    let at = directory("taken");
    let tf = written(
        &at,
        "transient_figures.binpb",
        &TransientFigures {
            figures: vec![ExtractedTransientFigure {
                device_class: "core".into(),
                peak: 1.1,
                duty: 0.05,
                why: "brief".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    // The extraction's file of the process's: of an estimate that the
    // table reads on it and of one that it doesn't, which it leaves out of
    // what the block takes there.
    let decline = |estimate: &str, why: &str| ExtractedEstimateDecline {
        estimate: estimate.into(),
        why: why.into(),
        ..Default::default()
    };
    let reasons = written(
        &at,
        "estimates_table.binpb",
        &EstimateReasons {
            declined: vec![
                decline("estimated_well_bias", "not for it"),
                decline("estimated_gf_only", "elsewhere"),
            ],
            overridden: vec![ExtractedEstimateOverride {
                estimate: "estimated_tap_contacts".into(),
                why: "its own".into(),
                figures: vec![ExtractedEstimateFigure {
                    name: String::new(),
                    value: 2.5,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let (mut block, mut process) = block_of(&at, &[]);
    process.transient_figures = vec![tf];
    process.estimates = vec![reasons];
    let estimate = |name: &str, pdks: &[&str], answers: &str| Estimate {
        name: name.to_string(),
        pdks: pdks.iter().map(|p| p.to_string()).collect(),
        answers: answers.to_string(),
        unit: String::new(),
    };
    block.estimates = vec![
        estimate("estimated_gf_only", &["gf180mcuD"], "well_bias"),
        estimate("estimated_tap_contacts", &["sky130A"], "tap_contacts"),
        estimate("estimated_unread", &["sky130A"], "nothing"),
        estimate("estimated_well_bias", &["sky130A"], "well_bias"),
    ];
    block.readers = vec![(
        "signoff".to_string(),
        vec!["tap_contacts".to_string(), "well_bias".to_string()],
    )];
    let found = read_process(&block, &process, &nothing)
        .expect("read")
        .listed;
    let names = |dict: &Dict<String>| -> Vec<String> {
        dict.items.iter().map(|(k, _)| k.clone()).collect()
    };
    assert_eq!(
        names(&found.estimates),
        [
            "estimated_well_bias",
            "estimated_gf_only",
            "estimated_tap_contacts"
        ]
    );
    assert_eq!(names(&found.taken.declined), ["estimated_well_bias"]);
    assert_eq!(names(&found.taken.overridden), ["estimated_tap_contacts"]);
    assert_eq!(
        found
            .taken
            .figures
            .get("estimated_tap_contacts")
            .and_then(|f| f.get("")),
        Some(&2.5)
    );
    let core = found.transient_figures.get("core").expect("sky130A's");
    assert_eq!((core.peak, core.duty), (1.1, 0.05));
    assert_eq!(found.transient_figures.len(), 1);
}

/// The Rust table's own files: each process's PDK list, descriptor, and
/// matching configuration, whose figures are none where it is empty.
#[test]
fn the_rust_tables_own_files() {
    let at = directory("own");
    let (block, process) = block_of(&at, &[]);
    let inputs = read_process(&block, &process, &nothing).expect("read");
    assert_eq!(inputs.list.name, "sky130A");
    assert_eq!(inputs.descriptor.name, "sky130A");
    assert_eq!(inputs.matching, MatchingFigures::default());
    assert_eq!(inputs.signoff_tool, SignoffToolConfig::default());
    assert_eq!(inputs.drc_judge, DrcJudgeConfig::default());

    let mut no_list = block.clone();
    no_list.lists.clear();
    assert_eq!(
        read_process(&no_list, &process, &nothing),
        Err(
            "--process=sky130A has no --list: the Rust table's file of arguments gives it"
                .to_string()
        )
    );

    let wrong_list = written(
        &at,
        "wrong_list.binpb",
        &PdkList {
            name: "gf180mcuD".to_string(),
            ..Default::default()
        },
    );
    let mut mismatched = block.clone();
    mismatched.lists = vec![("sky130A".to_string(), wrong_list.clone())];
    assert_eq!(
        read_process(&mismatched, &process, &nothing),
        Err(format!("{wrong_list} is gf180mcuD's list, not sky130A's"))
    );

    let mut other_block = block.clone();
    let gf_list = written(
        &at,
        "gf180mcuD_list.binpb",
        &PdkList {
            name: "gf180mcuD".to_string(),
            ..Default::default()
        },
    );
    other_block.lists.push(("gf180mcuD".to_string(), gf_list));
    let mut other = process.clone();
    other.pdk = "gf180mcuD".to_string();
    assert_eq!(
        read_process(&other_block, &other, &nothing),
        Err(format!(
            "{} is sky130A's descriptor, not gf180mcuD's",
            process.descriptor.as_deref().expect("given")
        ))
    );
    // A PDK that declares no matching configuration: its figures none.
    let mut bare = process.clone();
    bare.matching = None;
    let unmatched = read_process(&block, &bare, &nothing).expect("read");
    assert_eq!(unmatched.matching, MatchingFigures::default());
}

/// What Ledare's planning reads of the PDK's simulator, where the table is
/// given it, as read; none of a PDK that names no simulator; refused where
/// its file can't be read or isn't a `SimulatorFacts`.
#[test]
fn the_simulators_facts() {
    let at = directory("facts");
    let (block, process) = block_of(&at, &[]);
    assert_eq!(
        read_process(&block, &process, &nothing)
            .expect("read")
            .facts,
        SimulatorFacts::default()
    );
    let given = SimulatorFacts {
        samples: 8,
        mismatch_cells: vec!["drawn_res".to_string()],
        ..Default::default()
    };
    let mut with_facts = process.clone();
    with_facts.facts = Some(written(&at, "facts.binpb", &given));
    assert_eq!(
        read_process(&block, &with_facts, &nothing)
            .expect("read")
            .facts,
        given
    );
    let missing = at.join("missing.binpb").to_string_lossy().into_owned();
    with_facts.facts = Some(missing.clone());
    assert_eq!(
        read_process(&block, &with_facts, &nothing),
        Err(format!("{missing}: No such file or directory (os error 2)"))
    );
    let corrupt = at.join("corrupt.binpb");
    std::fs::write(&corrupt, [0xff_u8, 0xff, 0xff]).expect("written");
    with_facts.facts = Some(corrupt.to_string_lossy().into_owned());
    let refused = read_process(&block, &with_facts, &nothing).expect_err("refused");
    assert!(
        refused.starts_with(&format!("{} is no SimulatorFacts: ", corrupt.display())),
        "{refused}"
    );
}

/// The first refusal of a process, in table.py's order: what the block
/// lists (`listing.listed`, before its lines), then the reports, DRC's
/// before KLayout's rules and KLayout's before LVS's (`read`), then the
/// extraction's file of the estimates that the block takes
/// (`--estimates`); each fixed in turn gives the next.
#[test]
fn the_first_refusal_across_the_inputs() {
    let at = directory("first_refusal");
    let unnamed_drc = written(&at, "drc.binpb", &DrcReport::default());
    let named_drc = written(&at, "named_drc.binpb", &drc("x"));
    let unnamed_lvs = written(&at, "lvs.binpb", &LvsReport::default());
    let files = at.join("drc_files");
    std::fs::create_dir_all(&files).expect("made");
    std::fs::write(files.join("drc.lyrdb"), "<report-database><categories>").expect("written");
    let missing = at.join("missing.binpb").to_string_lossy().into_owned();
    let (block, mut process) = block_of(&at, &[]);
    process.listed = vec![format!("drc|{missing}")];
    process.estimates = vec![missing.clone()];
    process.reports = vec![
        ("drc".to_string(), vec![unnamed_drc.clone()]),
        (
            "drc_files".to_string(),
            vec![files.to_string_lossy().into_owned()],
        ),
        ("lvs".to_string(), vec![unnamed_lvs.clone()]),
    ];
    let first = |block: &Block, process: &Process| {
        read_process(block, process, &nothing).expect_err("refused")
    };
    assert_eq!(
        first(&block, &process),
        format!(
            "cannot read CheckExceptions for drc from {missing}: {missing}: No such file or \
             directory (os error 2)"
        )
    );
    process.listed.clear();
    assert_eq!(
        first(&block, &process),
        format!("{unnamed_drc} is no DrcReport: it names no cell")
    );
    process.reports[0].1 = vec![named_drc];
    assert!(
        first(&block, &process).starts_with(&format!("{}: ", files.join("drc.lyrdb").display())),
        "{}",
        first(&block, &process)
    );
    std::fs::write(
        files.join("drc.lyrdb"),
        "<report-database><categories/></report-database>",
    )
    .expect("written");
    assert_eq!(
        first(&block, &process),
        format!("{unnamed_lvs} is no LvsReport: it names no cell")
    );
    process.reports.pop();
    assert_eq!(
        first(&block, &process),
        format!(
            "cannot read EstimateReasons from {missing}: {missing}: No such file or \
             directory (os error 2)"
        )
    );
    process.estimates.clear();
    assert!(read_process(&block, &process, &nothing).is_ok());
}

/// The block's guideline declines, file after file, as
/// `guidelines.listed_declines` reads them, or the words of its refusal: of
/// a file that can't be read, of one that doesn't decode, and of a
/// guideline declined in two files.
#[test]
fn the_blocks_guideline_declines() {
    use exceptions_rust_proto::ledare::{ExtractedGuideline, GuidelineDeclines, GuidelineOutput};
    let at = directory("guideline_declines");
    let decline = |name: &str, why: &str| ExtractedGuideline {
        guideline: name.into(),
        why: why.into(),
        outputs: vec![GuidelineOutput {
            name: Some(format!("{name}_Metal1")),
            count: Some(2),
            ..Default::default()
        }],
        ..Default::default()
    };
    let first = written(
        &at,
        "first.binpb",
        &GuidelineDeclines {
            declines: vec![decline("DFM.2", "compact"), decline("G13", "measured")],
            ..Default::default()
        },
    );
    let second = written(
        &at,
        "second.binpb",
        &GuidelineDeclines {
            declines: vec![decline("DFM.2", "again")],
            ..Default::default()
        },
    );
    let mut of = Process::new("gf180mcuD");
    of.listed_guidelines = vec![first.clone()];
    assert_eq!(
        declines(&of, &nothing),
        Ok(vec![
            (
                "DFM.2".to_string(),
                vec![("DFM.2_Metal1".to_string(), 2)],
                "compact".to_string()
            ),
            (
                "G13".to_string(),
                vec![("G13_Metal1".to_string(), 2)],
                "measured".to_string()
            ),
        ])
    );
    of.listed_guidelines.push(second);
    assert_eq!(
        declines(&of, &nothing),
        Err("duplicate guideline decline: DFM.2".to_string())
    );
    let missing = at.join("missing.binpb").to_string_lossy().into_owned();
    of.listed_guidelines = vec![missing.clone()];
    assert_eq!(
        declines(&of, &nothing),
        Err(format!(
            "cannot read GuidelineDeclines from {missing}: {missing}: No such file or \
             directory (os error 2)"
        ))
    );
    let corrupt = at.join("corrupt.binpb");
    std::fs::write(&corrupt, b"\xff\xff").expect("written");
    let corrupt = corrupt.to_string_lossy().into_owned();
    of.listed_guidelines = vec![corrupt.clone()];
    assert_eq!(
        declines(&of, &nothing),
        Err(format!(
            "corrupt GuidelineDeclines in {corrupt}: Error parsing message with type \
             'ledare.GuidelineDeclines'"
        ))
    );
}
