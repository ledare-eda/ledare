// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table program of a sweep of Bazel targets (sweep_table.rs), of
//! reports of its own: its record holds each report, and each check that
//! failed to build in its report's field for why, or in `check_errors` for
//! a report without one, DRC's and the layout's, so that the table shows
//! `error` in that column alone and lists the words under it, the variant's
//! other columns standing; the variant's own failure is its error; and the
//! block's figures for its devices' transients are read from its
//! extraction's file. The cases of sweep_table_test.py, which this crate
//! replaced, and the record's maps, which the text writer writes as
//! Python's protobuf does.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use buffa::Message;
use drc_report_rust_proto::ledare::DrcReport;
use exceptions_rust_proto::ledare::{ExtractedTransientFigure, TransientFigures};
use lvs_report_rust_proto::ledare::LvsReport;
use serde_json::{Value, json};
use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};
use sweep_rust_proto::ledare::{SweepEntry, SweepManifest, SweepReport, VariantReport};

use crate::events_tests::uri;
use crate::record::{self, Holder};
use crate::render::{self, Counting, PoolCheck, UNBUILT};
use crate::{figures_of, own_runfile, parse, run};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A test's directory of its own files, removed when dropped.
pub struct Directory(PathBuf);

impl Directory {
    pub fn new() -> Directory {
        let base = std::env::var_os("TEST_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let path = base.join(format!(
            "sweep_table_{}_{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("a test's directory");
        Directory(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn write(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, data).expect("a test's file");
        path
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pool() -> Vec<PoolCheck> {
    vec![PoolCheck::parse("voltages|ledare.signoff.voltages.voltages_program|").unwrap()]
}

fn counting() -> Counting {
    Counting {
        reading: own_runfile(crate::READING).expect("the tests' program"),
        answers: own_runfile(crate::ANSWERS).expect("the answers' program"),
        figures: Vec::new(),
    }
}

fn table(record: &SweepReport, layout: bool) -> String {
    render::table(record, &pool(), &counting(), layout).expect("the table renders")
}

type Reports = Vec<(String, String, PathBuf)>;

/// `reports`, each file read once, as the reader reads them (`record::Loaded`).
fn loaded(reports: &[(String, String, PathBuf)]) -> record::Reports {
    reports
        .iter()
        .map(|(variant, check, path)| {
            (
                variant.clone(),
                check.clone(),
                record::Loaded::given(path.clone()),
            )
        })
        .collect()
}

/// The paths of `reports`, each (variant, check, path).
fn paths_of(reports: &record::Reports) -> Reports {
    reports
        .iter()
        .map(|(variant, check, file)| (variant.clone(), check.clone(), file.path.clone()))
        .collect()
}

/// A variant's spec report before layout, its DRC and its LVS.
fn reports(directory: &Directory, variant: &str) -> Reports {
    let spec = SpecReport {
        block: format!("//p:s_{variant}"),
        pdk: "gf180mcuD".to_owned(),
        expectations: vec![ExpectationSummary {
            test: "test_delay".to_owned(),
            label: "delay".to_owned(),
            passed: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let drc = DrcReport {
        cell: "c".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        ..Default::default()
    };
    let lvs = LvsReport {
        cell: "c".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        netlists_match: true,
        properties_match: true,
        ..Default::default()
    };
    vec![
        (
            variant.to_owned(),
            "schematic".to_owned(),
            directory.write(
                &format!("{variant}_report_0.txtpb"),
                reports::text_format::spec_report(&spec).as_bytes(),
            ),
        ),
        (
            variant.to_owned(),
            "drc".to_owned(),
            directory.write(&format!("{variant}_drc.binpb"), &drc.encode_to_vec()),
        ),
        (
            variant.to_owned(),
            "lvs".to_owned(),
            directory.write(&format!("{variant}_lvs.binpb"), &lvs.encode_to_vec()),
        ),
    ]
}

fn without(reports: Reports, check: &str) -> Reports {
    reports
        .into_iter()
        .filter(|found| found.1 != check)
        .collect()
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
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

fn assembled(
    variants: &[&str],
    reports: &record::Reports,
    failures: &BTreeMap<(String, String), String>,
    errors: &BTreeMap<String, String>,
) -> SweepReport {
    record::assemble(
        "//b:block",
        "gf180mcuD",
        &names(variants),
        reports,
        failures,
        errors,
        &[],
        &[],
    )
    .expect("the record assembles")
}

fn split(line: &str) -> Vec<&str> {
    line.split_whitespace().collect()
}

fn variant<'a>(record: &'a SweepReport, name: &str) -> &'a VariantReport {
    record
        .variants
        .iter()
        .find(|variant| variant.name == name)
        .expect("the variant")
}

#[test]
fn each_failure_in_its_own_column() {
    let directory = Directory::new();
    let mut found = reports(&directory, "ok");
    found.extend(without(reports(&directory, "drc"), "drc"));
    found.extend(without(reports(&directory, "lvs"), "lvs"));
    found.extend(reports(&directory, "sized"));
    found.extend(reports(&directory, "volts"));
    let record = assembled(
        &["ok", "drc", "lvs", "sized", "volts", "lost"],
        &loaded(&found),
        &failures(&[
            (("drc", "drc"), "//p:drc's DrcCheck failed:\nmagic stopped"),
            (("lvs", "lvs"), "//p:lvs's Lvs failed:\nnetgen stopped"),
            (
                ("sized", "layout"),
                "//p:layout's Layout failed:\ndraw stopped",
            ),
            (
                ("volts", "voltages"),
                "//p:volts's Voltages failed:\nreadings lost",
            ),
            (
                ("volts", "signoff"),
                "//p:signoff's Signoff failed:\nmeasure stopped",
            ),
            (
                ("ok", "extracted"),
                "//p:stage's Simulate failed:\nngspice stopped",
            ),
        ]),
        &BTreeMap::from([(
            "lost".to_owned(),
            "the analysis of //p:s_lost failed: an own target".to_owned(),
        )]),
    );
    let order: Vec<&str> = record
        .variants
        .iter()
        .map(|found| found.name.as_str())
        .collect();
    assert_eq!(order, ["ok", "drc", "lvs", "sized", "volts", "lost"]);
    assert_eq!(record.block, "//b:block");

    // DRC's report has no field for why: the record's `check_errors`, and
    // no DRC report.
    let drc = variant(&record, "drc");
    assert_eq!(
        drc.check_errors,
        BTreeMap::from([(
            "drc".to_owned(),
            "//p:drc's DrcCheck failed:\nmagic stopped".to_owned()
        )])
    );
    assert!(!drc.drc.is_set());
    assert!(drc.lvs.netlists_match);

    // LVS's report holds it in its `result`, which fails its column.
    let lvs = variant(&record, "lvs");
    assert_eq!(lvs.lvs.result, "//p:lvs's Lvs failed:\nnetgen stopped");
    assert_eq!(lvs.lvs.pdk, "gf180mcuD");
    assert!(!lvs.lvs.netlists_match);
    assert!(lvs.check_errors.is_empty());

    // The layout's, which gives the size, is a check error too.
    assert_eq!(
        variant(&record, "sized").check_errors,
        BTreeMap::from([(
            "layout".to_owned(),
            "//p:layout's Layout failed:\ndraw stopped".to_owned()
        )])
    );

    // A pool check's report and the sign-off report hold theirs.
    let volts = variant(&record, "volts");
    assert_eq!(
        volts.voltages.error,
        "//p:volts's Voltages failed:\nreadings lost"
    );
    let reasons: Vec<&str> = volts
        .signoff
        .errors
        .iter()
        .map(|error| error.reason.as_str())
        .collect();
    assert_eq!(reasons, ["//p:signoff's Signoff failed:\nmeasure stopped"]);

    // A spec report's is a test error of none of its tests.
    let ok = variant(&record, "ok");
    assert_eq!(ok.extracted.errors.len(), 1);
    assert_eq!(ok.extracted.errors[0].test, UNBUILT);
    assert_eq!(
        ok.extracted.errors[0].message,
        "//p:stage's Simulate failed:\nngspice stopped"
    );
    assert_eq!(
        variant(&record, "lost").error,
        "the analysis of //p:s_lost failed: an own target"
    );

    let text = table(&record, true);
    let rows: BTreeMap<&str, Vec<&str>> = text
        .lines()
        .skip(1)
        .take(6)
        .map(|line| (split(line)[0], split(line)))
        .collect();
    // variant, size, DRC, LVS, sym, match, em, signoff, volts, delay
    assert_eq!(rows["ok"][1..9], ["-", "0", "ok", "-", "-", "-", "-", "-"]);
    // Its spec check after layout failed to build: its half of each
    // measurement's cell.
    assert_eq!(rows["ok"][9..], ["0", "/", "error"]);
    assert_eq!(rows["drc"][1..4], ["-", "error", "ok"]);
    assert_eq!(rows["lvs"][1..4], ["-", "0", "FAIL"]);
    assert_eq!(rows["sized"][1..4], ["error", "0", "ok"]);
    assert_eq!(rows["volts"][7..9], ["error", "error"]);
    assert_eq!(rows["lost"][1..3], ["error:", "the"]);
    assert!(
        text.contains("  ok, post-layout: (its build): ngspice stopped"),
        "{text}"
    );
    assert!(
        text.contains("Check errors:\n  drc, DRC: magic stopped\n  sized, size µm: draw stopped"),
        "{text}"
    );
}

/// A spec report that failed to build shows `error` in each of its
/// measurements' cells, beside a variant that measured them; and where no
/// variant's spec check built, which leaves no measurement's column, a
/// `spec` column says so, before layout and after it.
#[test]
fn a_spec_check_that_failed_to_build() {
    let directory = Directory::new();
    let mut found = reports(&directory, "measured");
    found.extend(without(reports(&directory, "unbuilt"), "schematic"));
    let record = assembled(
        &["measured", "unbuilt"],
        &loaded(&found),
        &failures(&[(
            ("unbuilt", "schematic"),
            "//p:stage's Simulate failed:\nngspice stopped",
        )]),
        &BTreeMap::new(),
    );
    let text = table(&record, true);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(split(lines[0]).last(), Some(&"delay"));
    assert!(!split(lines[0]).contains(&"spec"));
    assert_eq!(split(lines[1]).last(), Some(&"0"));
    assert_eq!(split(lines[2]).last(), Some(&"error"));

    let record = assembled(
        &["unbuilt"],
        &loaded(&without(reports(&directory, "unbuilt"), "schematic")),
        &failures(&[
            (
                ("unbuilt", "schematic"),
                "//p:stage's Simulate failed:\nngspice stopped",
            ),
            (
                ("unbuilt", "extracted"),
                "//p:after's Simulate failed:\nngspice stopped",
            ),
        ]),
        &BTreeMap::new(),
    );
    let text = table(&record, true);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(split(lines[0]).last(), Some(&"spec"));
    let row = split(lines[1]);
    assert_eq!(row[row.len() - 3..], ["error", "/", "error"]);
}

#[test]
fn a_record_without_check_errors_lists_none() {
    let directory = Directory::new();
    let record = assembled(
        &["ok"],
        &loaded(&reports(&directory, "ok")),
        &BTreeMap::new(),
        &BTreeMap::new(),
    );
    assert!(!table(&record, true).contains("Check errors:"));
}

/// The tests that the checks before layout leave out, as they need the
/// drawn layout, below the table: left to the checks after layout of a
/// sweep that draws its layout, and unchecked of one that draws none, which
/// promises no check after layout; and a test that only the check after
/// layout runs, capped there, said in the variant's one sentence of the cap
/// with the others.
#[test]
fn the_tests_that_need_the_drawn_layout() {
    use spec_report_rust_proto::ledare::{CappedTest, LeftToLayout, SupplyCap};
    let directory = Directory::new();
    let mut record = assembled(
        &["ok"],
        &loaded(&reports(&directory, "ok")),
        &BTreeMap::new(),
        &BTreeMap::new(),
    );
    let cap = |tests: &[&str]| SupplyCap {
        device_class: "core".to_owned(),
        nominal: 1.8,
        highest: 1.95,
        scale: 1.083_333_333,
        source: "the models".to_owned(),
        capped: tests
            .iter()
            .map(|test| CappedTest {
                test: (*test).to_owned(),
                stated: vec![1.1],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let variant = &mut record.variants[0];
    variant.schematic.get_or_insert_default().left_to_layout = vec![LeftToLayout {
        test: "test_area".to_owned(),
        labels: vec!["area".to_owned()],
        why: "it reads the drawn cell's size, layout().area or layout().width".to_owned(),
        ..Default::default()
    }];
    variant.schematic.get_or_insert_default().supply_cap =
        buffa::MessageField::some(cap(&["test_delay"]));
    let pdk = variant.schematic.pdk.clone();
    let extracted = variant.extracted.get_or_insert_default();
    extracted.pdk = pdk;
    extracted.supply_cap = buffa::MessageField::some(cap(&["test_delay", "test_area"]));
    let drawn = table(&record, true);
    assert!(
        drawn.contains(
            "\nUnchecked before layout: the checks before layout read none of the layout, so \
             they leave the tests that need the drawn layout to the checks after layout:\n  \
             test_area needs the drawn layout, which a check before layout doesn't read: it \
             reads the drawn cell's size, layout().area or layout().width"
        ),
        "{drawn}"
    );
    assert_eq!(drawn.matches("a supply above 1.95 V").count(), 1, "{drawn}");
    assert!(
        drawn.contains("delay and area state 1.1 of nominal."),
        "{drawn}"
    );
    let variant = &mut record.variants[0];
    variant.extracted = buffa::MessageField::none();
    let none = table(&record, false);
    assert!(
        none.contains(
            "\nUnchecked: the checks before layout read none of the layout, and the sweep draws \
             none, so nothing judges the tests that need the drawn layout:\n  test_area"
        ),
        "{none}"
    );
    assert!(!none.contains("checks after layout"), "{none}");
}

#[test]
fn the_blocks_figures_for_its_transients() {
    let directory = Directory::new();
    let path = directory.write(
        "transient_figures.binpb",
        &TransientFigures {
            figures: vec![ExtractedTransientFigure {
                device_class: "core".to_owned(),
                peak: 1.2,
                duty: 0.1,
                why: "a logic block's".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let figures = figures_of(Some((&path, &std::fs::read(&path).unwrap()))).unwrap();
    assert_eq!(figures.figures.len(), 1);
    let core = &figures.figures[0];
    assert_eq!(
        (
            core.device_class.as_str(),
            core.peak,
            core.duty,
            core.why.as_str()
        ),
        ("core", 1.2, 0.1, "a logic block's")
    );
    assert!(figures_of(None).unwrap().figures.is_empty());
}

fn arguments(found: &[String]) -> crate::Arguments {
    parse(found).expect("the arguments parse")
}

/// The file of an entry of `check`, `<name>.txtpb`, as a sweep's entry of a
/// key writes it: a run that answers it and fills its field, the field named
/// `check`, of `report`, by which the reader places the report.
fn key_file(directory: &Directory, name: &str, check: &str, report: &Path) -> PathBuf {
    directory.write(
        &format!("{name}.txtpb"),
        format!(
            "key: \"{check}\"\nstatus: \"run\"\nruns {{ tool: \"{check}_tool\" field: \"{check}\" \
             keys: \"{check}\" report: \"{}\" }}\n",
            report.file_name().unwrap().to_string_lossy()
        )
        .as_bytes(),
    )
}

/// `<name>_all`'s arguments of `reports`: each report, and of each that isn't
/// a report of Ledare's own (`schematic`, `lvs`), its entry's file.
fn given_reports(directory: &Directory, reports: &[(String, String, PathBuf)]) -> Vec<String> {
    let mut given = Vec::new();
    for (variant, check, path) in reports {
        given.push(format!("--report={variant}|{check}|{}", path.display()));
        if !["schematic", "lvs"].contains(&check.as_str()) {
            let own = key_file(directory, &format!("{variant}_{check}_entry"), check, path);
            given.push(format!("--entry={variant}|{check}|{}", own.display()));
        }
    }
    given
}

/// What `<name>_all`'s action runs: its record and its table of the
/// reports that it is given, in the sweep's order of its variants.
#[test]
fn its_action() {
    let directory = Directory::new();
    let table = directory.path().join("all.txt");
    let record = directory.path().join("all.txtpb");
    let mut found = vec![
        "--block=//b:block".to_owned(),
        "--pdk=gf180mcuD".to_owned(),
        "--variant=second".to_owned(),
        "--variant=first".to_owned(),
        format!("--table={}", table.display()),
        format!("--record={}", record.display()),
    ];
    let given: Reports = reports(&directory, "first")
        .into_iter()
        .chain(reports(&directory, "second"))
        .collect();
    found.extend(given_reports(&directory, &given));
    run(&arguments(&found), &mut Vec::new()).expect("it runs");
    let written: SweepReport = record::parsed(
        "ledare.SweepReport",
        &std::fs::read_to_string(&record).unwrap(),
        "record",
    )
    .unwrap();
    let order: Vec<&str> = written
        .variants
        .iter()
        .map(|found| found.name.as_str())
        .collect();
    assert_eq!(order, ["second", "first"]);
    assert_eq!(written.variants[0].schematic.block, "//p:s_second");
    assert!(
        std::fs::read_to_string(&table)
            .unwrap()
            .starts_with("variant  size µm  DRC  LVS")
    );
}

/// `<name>_all`'s action of entries of keys of the PDK's list, each with its
/// own file (`--entry`): each run's report fills the field that its key's
/// file names once, though two keys of the run built it; a key whose run's
/// family another run fills, nothing; the variant's entry of the other runs,
/// a run that no tabulated key answers, as the resistor currents' family's
/// under a key of the PDK's own, its run's field, so that the key
/// `resistor_currents`, which the PDK doesn't list, carries no status; a key
/// that the PDK lists as unimplemented carries its status into the field that
/// it names, which holds why it had nothing to measure, no report, and one of
/// another field nothing; and the sweep's entry of its PDK gives the block's
/// own label, which the record names, and the block's figures for its
/// transients.
#[test]
fn the_entries_of_keys() {
    let directory = Directory::new();
    let table = directory.path().join("keys.txt");
    let record_path = directory.path().join("keys.txtpb");
    let mut given = vec![
        "--block=//b:alias".to_owned(),
        "--pdk=gf180mcuD".to_owned(),
        "--pool-check=voltages|ledare.signoff.voltages.voltages_program|".to_owned(),
        "--variant=v".to_owned(),
        format!("--table={}", table.display()),
        format!("--record={}", record_path.display()),
    ];
    let mut found = reports(&directory, "v");
    let drc = found.remove(1).2;
    for (variant, check, path) in found {
        given.push(format!("--report={variant}|{check}|{}", path.display()));
    }
    let voltages = directory.write("v_voltages.binpb", b"");
    let currents = directory.write("v_resistor_currents.binpb", b"");
    let drc_run = "runs { tool: \"drc_tool\" field: \"drc\" keys: \"drc\" keys: \"antenna\" \
                   report: \"v_drc.binpb\" }";
    let currents_run = "runs { tool: \"currents_tool\" field: \"resistor_currents\" \
                        keys: \"currents\" report: \"v_resistor_currents.binpb\" }";
    let drc_text = format!("key: \"drc\"\nstatus: \"run\"\n{drc_run}\n");
    let antenna_text = format!("key: \"antenna\"\nstatus: \"run\"\n{drc_run}\n");
    let runs_text = format!("key: \"_runs\"\nstatus: \"run\"\n{currents_run}\n");
    for (key, text, report) in [
        ("drc", drc_text.as_str(), Some(&drc)),
        ("antenna", antenna_text.as_str(), Some(&drc)),
        (
            "voltages",
            "key: \"voltages\"\nstatus: \"run\"\nruns { tool: \"second_voltages_tool\" keys: \"voltages\" \
             report: \"v_voltages.binpb\" }\n",
            Some(&voltages),
        ),
        ("_runs", runs_text.as_str(), Some(&currents)),
        (
            "resistor_currents",
            "key: \"resistor_currents\"\nstatus: \"unlisted\"\n",
            None,
        ),
        (
            "high_voltage_wells",
            "key: \"high_voltage_wells\"\nstatus: \"unimplemented\"\nreason: \"no rule\"\n",
            None,
        ),
        (
            "butted_taps",
            "key: \"butted_taps\"\nstatus: \"unimplemented\"\n",
            None,
        ),
        (
            "poly_currents",
            "key: \"poly_currents\"\nstatus: \"not_run\"\n",
            None,
        ),
        (
            "diode_bias",
            "key: \"diode_bias\"\nstatus: \"unlisted\"\n",
            None,
        ),
    ] {
        let own = directory.write(&format!("v_{key}_entry.txtpb"), text.as_bytes());
        given.push(format!("--entry=v|{key}|{}", own.display()));
        if let Some(path) = report {
            given.push(format!("--report=v|{key}|{}", path.display()));
        }
    }
    let figures = directory.write(
        "transient_figures.binpb",
        &TransientFigures::default().encode_to_vec(),
    );
    let pdk = directory.write(
        "s_pdk_entry.txtpb",
        format!(
            "pdk: \"gf180mcuD\"\nblock: \"//b:block\"\nkeys {{ key: \"drc\" status: \"run\" \
             {drc_run} }}\nothers {{ tool: \"currents_tool\" field: \"resistor_currents\" \
             keys: \"currents\" }}\n"
        )
        .as_bytes(),
    );
    given.push(format!("--entry=|pdk|{}", pdk.display()));
    given.push(format!("--report=|pdk|{}", figures.display()));
    run(&arguments(&given), &mut Vec::new()).expect("it runs");
    let written: SweepReport = record::parsed(
        "ledare.SweepReport",
        &std::fs::read_to_string(&record_path).unwrap(),
        "record",
    )
    .unwrap();
    assert_eq!(written.block, "//b:block");
    assert_eq!(written.pdk_error, "");
    let only = variant(&written, "v");
    assert_eq!(only.drc.cell, "c");
    assert!(only.check_errors.is_empty());
    assert!(!only.voltages.is_set());
    assert!(!only.poly_currents.is_set());
    assert_eq!(
        (
            only.high_voltage_wells.pdk.as_str(),
            only.high_voltage_wells.unchecked.as_str(),
            only.high_voltage_wells.cell.as_str(),
        ),
        (
            "gf180mcuD",
            "gf180mcuD lists it as unimplemented: no rule",
            ""
        )
    );
    assert_eq!(only.diode_bias.unchecked, "gf180mcuD doesn't list it");
    assert!(only.resistor_currents.is_set());
    assert_eq!(only.resistor_currents.unchecked, "");
    let text = std::fs::read_to_string(&table).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        split(lines[1]),
        ["v", "-", "0", "ok", "-", "-", "-", "-", "-", "0"]
    );
}

/// A sweep's PDK's entry of every key that the sweep tabulates and of the
/// runs that none answers: DRC's under `drc` and `antenna`, the sign-off
/// program's under `tap_distance` and `well_bias`, a fieldless geometric run
/// under `device_sizes` and `guard_rings`, the voltages' family's run under
/// `supply_voltage` alone and a custom geometric run under `custom_geometry`
/// alone, none of which a key of the sweep answers, and statuses.
fn pdk_of_runs() -> sweep_rust_proto::ledare::SweepPdk {
    record::parsed(
        "ledare.SweepPdk",
        &[
            "pdk: \"gf180mcuD\"",
            "keys { key: \"drc\" status: \"run\" runs { tool: \"drc\" field: \"drc\" keys: \"drc\" keys: \"antenna\" } }",
            "keys { key: \"antenna\" status: \"run\" runs { tool: \"drc\" field: \"drc\" keys: \"drc\" keys: \"antenna\" } }",
            "keys { key: \"tap_distance\" status: \"run\" runs { tool: \"signoff\" field: \"signoff\" keys: \"tap_distance\" keys: \"well_bias\" } }",
            "keys { key: \"well_bias\" status: \"run\" runs { tool: \"signoff\" field: \"signoff\" keys: \"tap_distance\" keys: \"well_bias\" } }",
            "keys { key: \"device_sizes\" status: \"run\" runs { tool: \"geometry\" keys: \"device_sizes\" keys: \"guard_rings\" } }",
            "keys { key: \"guard_rings\" status: \"run\" runs { tool: \"geometry\" keys: \"device_sizes\" keys: \"guard_rings\" } }",
            "keys { key: \"voltages\" status: \"unlisted\" }",
            "keys { key: \"high_voltage_wells\" status: \"unimplemented\" }",
            "keys { key: \"butted_taps\" status: \"unimplemented\" }",
            "others { tool: \"voltages\" field: \"voltages\" keys: \"supply_voltage\" }",
            "others { tool: \"custom\" keys: \"custom_geometry\" }",
        ]
        .join("\n"),
        "pdk",
    )
    .unwrap()
}

/// Each failure of a key's entry in the field that its one run's report
/// fills, as the PDK's entry names it where the key's own file didn't build,
/// once, though each key of the run failed alike; a run's that fills no field
/// once, named by its keys together; the entry of the other runs' failure,
/// of several runs, named by all their keys together, never in a field, as
/// which of them failed can't be told; a status entry's failure, of no run,
/// named by the status keys together where no other entry says it; and,
/// where nothing names an entry's runs, as the PDK's entry didn't build
/// either, the key by itself, never in the field that the key's name names,
/// the table listing it under "Check errors" and saying under it that the
/// PDK's entry failed.
#[test]
fn a_keys_failure_in_its_runs_field() {
    let keyed = record::Keyed {
        pdk: Some(pdk_of_runs()),
        ..Default::default()
    };
    let given = failures(&[
        (("v", "drc"), "magic stopped"),
        (("v", "antenna"), "magic stopped"),
        (("v", "tap_distance"), "signoff stopped"),
        (("v", "well_bias"), "signoff stopped"),
        (("v", "device_sizes"), "geometry stopped"),
        (("v", "guard_rings"), "geometry stopped"),
        (("v", "_runs"), "supply stopped"),
        (("v", "high_voltage_wells"), "the reports' analysis failed"),
        (("v", "butted_taps"), "the reports' analysis failed"),
        (("v", "lvs"), "netgen stopped"),
    ]);
    let placed = record::by_field(Vec::new(), given.clone(), &BTreeMap::new(), &keyed);
    assert_eq!(
        placed.failures,
        failures(&[
            (("v", "drc"), "magic stopped"),
            (("v", "lvs"), "netgen stopped"),
            (("v", "signoff"), "signoff stopped"),
        ])
    );
    assert_eq!(
        placed.named,
        failures(&[
            (
                ("v", "entries of butted_taps and high_voltage_wells"),
                "the reports' analysis failed"
            ),
            (
                ("v", "run of device_sizes and guard_rings"),
                "geometry stopped"
            ),
            (
                ("v", "runs of supply_voltage and custom_geometry"),
                "supply stopped"
            ),
        ])
    );

    // Without the PDK's entry: each entry by itself, in no field.
    let placed = record::by_field(
        Vec::new(),
        given,
        &BTreeMap::new(),
        &record::Keyed::default(),
    );
    assert_eq!(
        placed.failures,
        failures(&[(("v", "lvs"), "netgen stopped")])
    );
    let mut record = assembled(&["v"], &Vec::new(), &placed.failures, &BTreeMap::new());
    record::name_failures(&mut record, &placed.named);
    let only = &record.variants[0];
    assert_eq!(only.check_errors["entry of drc"], "magic stopped");
    assert_eq!(only.check_errors["entry of antenna"], "magic stopped");
    assert_eq!(
        only.check_errors["entry of tap_distance"],
        "signoff stopped"
    );
    assert_eq!(only.check_errors["entry of other runs"], "supply stopped");
    assert!(!only.check_errors.contains_key("drc"));
    assert!(!only.high_voltage_wells.is_set());
    record.pdk_error = "the analysis of //pdk:pdk failed".to_owned();
    let text = table(&record, true);
    for line in [
        "\n  v, entry of antenna: magic stopped\n",
        "\n  v, entry of drc: magic stopped\n",
        "\n  v, entry of tap_distance: signoff stopped\n",
    ] {
        assert!(text.contains(line), "{text}");
    }
    assert!(record::pdk_lines(&record).join("\n").contains(
        "PDK: the sweep's entry of its PDK failed to build, so a check that failed to build is \
             named by its entry"
    ));
}

/// The entry of the other runs of one run, the voltages' family's under
/// `supply_voltage` alone, beside a healthy geometric run under `voltages`:
/// the voltages' run's failure is its own field's alone, and the sign-off
/// report that the `voltages` entry built stands, no failure in its column.
#[test]
fn a_runs_failure_is_never_a_healthy_runs() {
    let directory = Directory::new();
    let signoff = directory.write("v_signoff.binpb", b"");
    let geometric = "runs { tool: \"signoff_tool\" field: \"signoff\" keys: \"voltages\" \
                     report: \"v_signoff.binpb\" }";
    let keyed = record::Keyed {
        keys: BTreeMap::from([(
            ("v".to_owned(), "voltages".to_owned()),
            record::parsed(
                "ledare.SweepKey",
                &format!("key: \"voltages\" status: \"run\" {geometric}"),
                "key",
            )
            .unwrap(),
        )]),
        pdk: Some(
            record::parsed(
                "ledare.SweepPdk",
                &format!(
                    "pdk: \"gf180mcuD\" keys {{ key: \"voltages\" status: \"run\" {geometric} }} \
                     others {{ tool: \"greedy_voltages_tool\" field: \"voltages\" \
                     keys: \"supply_voltage\" }}"
                ),
                "pdk",
            )
            .unwrap(),
        ),
        prefix: None,
    };
    let placed = record::by_field(
        loaded(&[("v".to_owned(), "voltages".to_owned(), signoff.clone())]),
        failures(&[(("v", "_runs"), "it reserves 768 MB")]),
        &BTreeMap::new(),
        &keyed,
    );
    assert_eq!(
        paths_of(&placed.reports),
        vec![("v".to_owned(), "signoff".to_owned(), signoff)]
    );
    assert_eq!(
        placed.failures,
        failures(&[(("v", "voltages"), "it reserves 768 MB")])
    );
    assert!(placed.named.is_empty());
    let record = assembled(&["v"], &placed.reports, &placed.failures, &BTreeMap::new());
    let only = &record.variants[0];
    assert!(only.signoff.is_set() && only.signoff.errors.is_empty());
    assert_eq!(only.voltages.error, "it reserves 768 MB");
}

/// A failure of a run that fills no field, a secondary geometric tool's
/// under the key `voltages`, beside the voltages' family's run under
/// `supply_voltage`, which built: named `run of voltages`, which no field is,
/// so that the `volts` column stands on the report that built, never
/// `error`.
#[test]
fn a_fieldless_runs_failure_is_no_fields() {
    let directory = Directory::new();
    let voltages = directory.write("v_voltages.binpb", b"");
    let keyed = record::Keyed {
        keys: BTreeMap::from([
            (
                ("v".to_owned(), "voltages".to_owned()),
                record::parsed(
                    "ledare.SweepKey",
                    "key: \"voltages\" status: \"run\" runs { tool: \"geometric\" keys: \"voltages\" \
                     report: \"v_geometric/voltages/report.binpb\" }",
                    "key",
                )
                .unwrap(),
            ),
            (
                ("v".to_owned(), "_runs".to_owned()),
                record::parsed(
                    "ledare.SweepKey",
                    "key: \"_runs\" status: \"run\" runs { tool: \"voltages_tool\" \
                     field: \"voltages\" keys: \"supply_voltage\" report: \"v_voltages.binpb\" }",
                    "key",
                )
                .unwrap(),
            ),
        ]),
        pdk: None,
        prefix: None,
    };
    let placed = record::by_field(
        loaded(&[("v".to_owned(), "_runs".to_owned(), voltages.clone())]),
        failures(&[(("v", "voltages"), "geometry stopped")]),
        &BTreeMap::new(),
        &keyed,
    );
    assert_eq!(
        paths_of(&placed.reports),
        vec![("v".to_owned(), "voltages".to_owned(), voltages)]
    );
    assert!(placed.failures.is_empty(), "{:?}", placed.failures);
    let mut record = assembled(&["v"], &placed.reports, &placed.failures, &BTreeMap::new());
    record::name_failures(&mut record, &placed.named);
    let only = &record.variants[0];
    assert!(only.voltages.is_set() && only.voltages.error.is_empty());
    assert_eq!(only.check_errors["run of voltages"], "geometry stopped");
    assert!(!only.check_errors.contains_key("voltages"));
    let text = table(&record, true);
    let row = split(text.lines().nth(1).unwrap());
    assert_ne!(row[8], "error", "{text}");
    assert!(
        text.contains("\n  v, run of voltages: geometry stopped"),
        "{text}"
    );
}

/// A variant's entry of the other runs that failed, read of a build's
/// events: its runs' reports that built, which Bazel names in the entry's
/// incomplete output group, placed as any other, as the geometric run's that
/// fills `signoff`; and the failure in the field of the one run whose report
/// didn't build, the voltages' run's under `supply_voltage`. Of a variant
/// whose two runs failed, each failed action of its sign-off reports target
/// the failure of the run that writes its output; of one whose failure no
/// action of the target tells, each failed run's the entry's whole failure.
#[test]
fn a_failed_entrys_runs_that_built_stand() {
    let directory = Directory::new();
    std::fs::create_dir_all(directory.path().join("p")).unwrap();
    let mut manifest = SweepManifest {
        sweep: "@@//p:s".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        variants: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()],
        ..Default::default()
    };
    let configuration = json!({"id": "c0ffee"});
    let mut written: Vec<Value> = Vec::new();
    let file = |path: &Path| file_event(path, None);
    let failed_action = |variant: &str, family: &str, said: &str| {
        let output =
            format!("bazel-out/k8-fastbuild/bin/p/s_{variant}_gf180mcuD_{family}_report.binpb");
        let owner = format!("//p:s_{variant}_gf180mcuD_signoff_reports");
        let stderr = directory.write(&format!("stderr-{variant}-{family}"), said.as_bytes());
        (
            json!({
                "id": {"actionCompleted": {
                    "primaryOutput": output,
                    "label": owner,
                    "configuration": configuration,
                }},
                "action": {
                    "exitCode": 1,
                    "stderr": {"name": "stderr", "uri": uri(&stderr)},
                    "label": owner,
                    "type": "LedareSignoffFault",
                    "failureDetail": {"message": "its action failed"},
                },
            }),
            json!({"actionCompleted": {
                "primaryOutput": output,
                "label": owner,
                "configuration": configuration,
            }}),
        )
    };
    for variant in ["a", "b", "c"] {
        let label = format!("//p:s_{variant}+_runs_entry");
        manifest.entries.push(SweepEntry {
            label: format!("@@{label}"),
            variant: variant.to_owned(),
            check: "_runs".to_owned(),
            ..Default::default()
        });
        let own = directory.write(
            &format!("s_{variant}+_runs_entry.txtpb"),
            format!(
                "key: \"_runs\"\nstatus: \"run\"\n\
                 reports: \"@@//p:s_{variant}_gf180mcuD_signoff_reports\"\n\
                 runs {{ tool: \"custom\" field: \"signoff\" keys: \"custom_geometry\" \
                 report: \"p/s_{variant}_gf180mcuD_signoff_report.binpb\" }}\n\
                 runs {{ tool: \"greedy\" field: \"voltages\" keys: \"supply_voltage\" \
                 report: \"p/s_{variant}_gf180mcuD_voltages_report.binpb\" }}\n"
            )
            .as_bytes(),
        );
        let mut built = vec![file(&own)];
        let mut children = Vec::new();
        match variant {
            // The geometric run built; the voltages' run faulted.
            "a" => {
                let signoff = directory.write("p/s_a_gf180mcuD_signoff_report.binpb", b"");
                built.push(file(&signoff));
                let (action, child) = failed_action("a", "voltages", "it reserves 768 MB");
                written.push(action);
                children.push(child);
            }
            // Both faulted, each by an action of its own.
            "b" => {
                for (family, said) in [
                    ("signoff", "geometry stopped"),
                    ("voltages", "it reserves 768 MB"),
                ] {
                    let (action, child) = failed_action("b", family, said);
                    written.push(action);
                    children.push(child);
                }
            }
            // Both failed by a stage that is no action of the target.
            _ => {
                let stderr = directory.write("stderr-stage", b"ngspice stopped");
                let output = "bazel-out/k8-fastbuild/bin/q/stage.binpb";
                written.push(json!({
                    "id": {"actionCompleted": {
                        "primaryOutput": output,
                        "label": "//q:stage",
                        "configuration": configuration,
                    }},
                    "action": {
                        "exitCode": 1,
                        "stderr": {"name": "stderr", "uri": uri(&stderr)},
                        "label": "//q:stage",
                        "type": "LedareSimulate",
                        "failureDetail": {"message": "its action failed"},
                    },
                }));
                children.push(json!({"actionCompleted": {
                    "primaryOutput": output,
                    "label": "//q:stage",
                    "configuration": configuration,
                }}));
            }
        }
        written.push(json!({
            "id": {"namedSet": {"id": variant}},
            "namedSetOfFiles": {"files": built},
        }));
        written.push(json!({
            "id": {"targetCompleted": {"label": label, "configuration": configuration}},
            "children": children,
            "completed": {
                "outputGroup": [{"name": "default", "fileSets": [{"id": variant}], "incomplete": true}],
                "failureDetail": {"message": "its action failed"},
            },
        }));
    }
    let manifest_path = directory.write(
        "s_manifest.txtpb",
        record::text("ledare.SweepManifest", &manifest).as_bytes(),
    );
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let events = directory.write("events.json", lines.as_bytes());
    let table = directory.path().join("s.txt");
    let record_path = directory.path().join("s.txtpb");
    run(
        &arguments(&[
            "--block=//b:block".to_owned(),
            "--pdk=gf180mcuD".to_owned(),
            "--pool-check=voltages|ledare.signoff.voltages.voltages_program|".to_owned(),
            format!("--events={}", events.display()),
            format!("--manifest={}", manifest_path.display()),
            format!("--table={}", table.display()),
            format!("--record={}", record_path.display()),
        ]),
        &mut Vec::new(),
    )
    .expect("it runs");
    let found: SweepReport = record::parsed(
        "ledare.SweepReport",
        &std::fs::read_to_string(&record_path).unwrap(),
        "record",
    )
    .unwrap();
    let a = variant(&found, "a");
    assert_eq!(a.error, "");
    assert!(a.signoff.is_set() && a.signoff.errors.is_empty(), "{a:?}");
    assert!(a.voltages.error.contains("it reserves 768 MB"), "{a:?}");
    assert!(a.check_errors.is_empty(), "{:?}", a.check_errors);
    let b = variant(&found, "b");
    assert!(b.voltages.error.contains("it reserves 768 MB"), "{b:?}");
    assert!(!b.voltages.error.contains("geometry stopped"));
    assert_eq!(b.signoff.errors.len(), 1, "{b:?}");
    assert!(b.signoff.errors[0].reason.contains("geometry stopped"));
    assert!(!b.signoff.errors[0].reason.contains("768 MB"));
    let c = variant(&found, "c");
    assert!(
        c.signoff.errors[0].reason.contains("ngspice stopped"),
        "{c:?}"
    );
    assert!(c.voltages.error.contains("ngspice stopped"), "{c:?}");
    assert!(c.check_errors.is_empty(), "{:?}", c.check_errors);
    let text = std::fs::read_to_string(&table).unwrap();
    let row = split(text.lines().nth(1).unwrap());
    assert_eq!((row[0], row[8]), ("a", "error"), "{text}");
}

/// Which runs of an entry failed is which runs' reports it didn't build,
/// whatever failed action the build names: of an entry of two runs, the
/// electromigration check's and the voltages' family's, and a dependency
/// that they share, their pool's planned answers, whose output's name is the
/// electromigration run's, each combination of failed actions fails exactly
/// the runs whose reports are absent, each in its field, and places every
/// report that built; a run's own failed action its failure's words, else the
/// entry's whole failure, as the shared answers' failure fails both.
#[test]
fn failed_runs_are_those_whose_reports_are_absent() {
    let directory = Directory::new();
    std::fs::create_dir_all(directory.path().join("p")).unwrap();
    let owner = "//p:v_gf180mcuD_signoff_reports";
    let em = "p/v_gf180mcuD_electromigration_report.binpb";
    let volts = "p/v_gf180mcuD_voltages_report.binpb";
    let keyed = record::Keyed {
        keys: BTreeMap::from([(
            ("v".to_owned(), "_runs".to_owned()),
            record::parsed(
                "ledare.SweepKey",
                &format!(
                    "key: \"_runs\" status: \"run\" reports: \"@@{owner}\" \
                     runs {{ tool: \"em\" field: \"electromigration\" keys: \"em_key\" report: \"{em}\" }} \
                     runs {{ tool: \"volts\" field: \"voltages\" keys: \"supply_voltage\" report: \"{volts}\" }}"
                ),
                "key",
            )
            .unwrap(),
        )]),
        pdk: None,
        prefix: None,
    };
    let em_path = directory.write(em, b"");
    let volts_path = directory.write(volts, b"");
    // Each action, its output, and which runs' reports it keeps from
    // building: each run's own, and the answers that both read.
    let actions = [
        (
            "bazel-out/k8-fastbuild/bin/p/v_gf180mcuD_electromigration_report.binpb",
            "em stopped",
            [true, false],
        ),
        (
            "bazel-out/k8-fastbuild/bin/p/v_gf180mcuD_voltages_report.binpb",
            "volts stopped",
            [false, true],
        ),
        (
            "bazel-out/k8-fastbuild/bin/p/v_gf180mcuD_electromigration_answers.binpb",
            "answers stopped",
            [true, true],
        ),
    ];
    for mask in 1..(1 << actions.len()) {
        let failing: Vec<_> = actions
            .iter()
            .enumerate()
            .filter(|(at, _)| mask & (1 << at) != 0)
            .map(|(_, action)| action)
            .collect();
        let absent = [
            failing.iter().any(|(_, _, keeps)| keeps[0]),
            failing.iter().any(|(_, _, keeps)| keeps[1]),
        ];
        let mut reports: Reports = Vec::new();
        for (path, gone) in [(&em_path, absent[0]), (&volts_path, absent[1])] {
            if !gone {
                reports.push(("v".to_owned(), "_runs".to_owned(), path.clone()));
            }
        }
        let said: Vec<crate::events::Said> = failing
            .iter()
            .map(|(output, words, _)| crate::events::Said {
                action: Some((owner.to_owned(), (*output).to_owned())),
                words: (*words).to_owned(),
            })
            .collect();
        let whole = said
            .iter()
            .map(|found| found.words.clone())
            .collect::<Vec<_>>()
            .join("\n");
        let placed = record::by_field(
            loaded(&reports),
            BTreeMap::from([(("v".to_owned(), "_runs".to_owned()), whole.clone())]),
            &BTreeMap::from([(("v".to_owned(), "_runs".to_owned()), said)]),
            &keyed,
        );
        let failed: Vec<&str> = placed
            .failures
            .keys()
            .map(|(_, field)| field.as_str())
            .collect();
        let expected: Vec<&str> = [("electromigration", absent[0]), ("voltages", absent[1])]
            .iter()
            .filter(|(_, gone)| *gone)
            .map(|(field, _)| *field)
            .collect();
        assert_eq!(failed, expected, "mask {mask}: {placed:?}");
        let placed_fields: Vec<&str> = placed
            .reports
            .iter()
            .map(|(_, field, _)| field.as_str())
            .collect();
        let built: Vec<&str> = [("electromigration", absent[0]), ("voltages", absent[1])]
            .iter()
            .filter(|(_, gone)| !*gone)
            .map(|(field, _)| *field)
            .collect();
        assert_eq!(placed_fields, built, "mask {mask}");
        assert!(placed.named.is_empty(), "mask {mask}: {placed:?}");
        // The shared answers alone: both runs fail, the voltages' run by the
        // entry's whole failure, as no action of it names its outputs.
        if mask == 0b100 {
            assert_eq!(
                placed.failures[&("v".to_owned(), "voltages".to_owned())],
                "answers stopped"
            );
        }
        // Each run's own action: each its own words.
        if mask == 0b011 {
            assert_eq!(
                placed.failures[&("v".to_owned(), "voltages".to_owned())],
                "volts stopped"
            );
            assert_eq!(
                placed.failures[&("v".to_owned(), "electromigration".to_owned())],
                "em stopped"
            );
        }
    }
}

/// A variant's entry's own file, its file of its runs, that isn't the
/// build's is a diagnostic, never a run's failure: of `a`'s entry of
/// `tap_distance`, which a later build with another title replaced, and
/// `b`'s of `well_bias`, removed, the sign-off report, the build's, stands in
/// `signoff`, placed by the PDK's entry's name of its run, no error in its
/// column; of `c`'s entry of the other runs, of two runs, removed, each
/// report stands in its run's field by its path of the PDK's entry's stem;
/// and each entry is named under "Check errors" with why.
#[test]
fn a_variants_metadata_that_isnt_the_builds_is_a_diagnostic() {
    let directory = Directory::new();
    std::fs::create_dir_all(
        directory
            .path()
            .join("p/s_c_gf180mcuD_signoff_reports/custom_geometry"),
    )
    .unwrap();
    let configuration = json!({"id": "c0ffee"});
    let mut manifest = SweepManifest {
        sweep: "@@//p:s".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        variants: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()],
        ..Default::default()
    };
    for (variant, check) in [
        ("a", "tap_distance"),
        ("b", "well_bias"),
        ("c", "_runs"),
        ("", "pdk"),
    ] {
        let name = if variant.is_empty() {
            "s_pdk_entry".to_owned()
        } else {
            format!("s_{variant}+{check}_entry")
        };
        manifest.entries.push(SweepEntry {
            label: format!("@@//p:{name}"),
            variant: variant.to_owned(),
            check: check.to_owned(),
            ..Default::default()
        });
    }
    let signoff_run = "runs { tool: \"signoff_tool\" field: \"signoff\" keys: \"tap_distance\" \
                       keys: \"well_bias\" stem: \"_signoff_report.binpb\" }";
    let pdk = directory.write(
        "s_pdk_entry.txtpb",
        format!(
            "pdk: \"gf180mcuD\"\nblock: \"//b:block\"\n\
             keys {{ key: \"tap_distance\" status: \"run\" {signoff_run} }}\n\
             keys {{ key: \"well_bias\" status: \"run\" {signoff_run} }}\n\
             others {{ tool: \"custom\" keys: \"custom_geometry\" \
             stem: \"_signoff_reports/custom_geometry/report.binpb\" }}\n\
             others {{ tool: \"greedy\" field: \"voltages\" keys: \"supply_voltage\" \
             stem: \"_voltages_report.binpb\" }}\n"
        )
        .as_bytes(),
    );
    // `a`'s own file, which a later build with another title replaced.
    let own_a = directory.write(
        "s_a+tap_distance_entry.txtpb",
        b"key: \"tap_distance\"\nstatus: \"run\"\ntitle: \"Another title\"\n",
    );
    let built_own = crate::record::sha256_hex(b"key: \"tap_distance\"\nstatus: \"run\"\n");
    let own_b = directory.path().join("s_b+well_bias_entry.txtpb");
    let own_c = directory.path().join("s_c+_runs_entry.txtpb");
    let signoff_a = directory.write("p/s_a_gf180mcuD_signoff_report.binpb", b"");
    let signoff_b = directory.write("p/s_b_gf180mcuD_signoff_report.binpb", b"");
    let custom_c = directory.write(
        "p/s_c_gf180mcuD_signoff_reports/custom_geometry/report.binpb",
        b"",
    );
    let voltages_c = directory.write("p/s_c_gf180mcuD_voltages_report.binpb", b"");
    let empty = crate::record::sha256_hex(b"");
    let written = [
        named_with_digests(
            "0",
            &[(&own_a, Some(&built_own)), (&signoff_a, Some(&empty))],
        ),
        json!({"id": {"targetCompleted": {"label": "//p:s_a+tap_distance_entry", "configuration": configuration}},
               "completed": {"success": true, "outputGroup": [{"name": "default", "fileSets": [{"id": "0"}]}]}}),
        named_with_digests("1", &[(&own_b, None), (&signoff_b, Some(&empty))]),
        json!({"id": {"targetCompleted": {"label": "//p:s_b+well_bias_entry", "configuration": configuration}},
               "completed": {"success": true, "outputGroup": [{"name": "default", "fileSets": [{"id": "1"}]}]}}),
        named_with_digests(
            "2",
            &[
                (&own_c, None),
                (&custom_c, Some(&empty)),
                (&voltages_c, Some(&empty)),
            ],
        ),
        json!({"id": {"targetCompleted": {"label": "//p:s_c+_runs_entry", "configuration": configuration}},
               "completed": {"success": true, "outputGroup": [{"name": "default", "fileSets": [{"id": "2"}]}]}}),
        named_with_digests("3", &[(&pdk, None)]),
        json!({"id": {"targetCompleted": {"label": "//p:s_pdk_entry", "configuration": configuration}},
               "completed": {"success": true, "outputGroup": [{"name": "default", "fileSets": [{"id": "3"}]}]}}),
    ];
    let manifest_path = directory.write(
        "s_manifest.txtpb",
        record::text("ledare.SweepManifest", &manifest).as_bytes(),
    );
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let events = directory.write("events.json", lines.as_bytes());
    let table = directory.path().join("s.txt");
    let record_path = directory.path().join("s.txtpb");
    run(
        &arguments(&[
            "--block=//b:block".to_owned(),
            "--pdk=gf180mcuD".to_owned(),
            "--pool-check=voltages|ledare.signoff.voltages.voltages_program|".to_owned(),
            format!("--events={}", events.display()),
            format!("--manifest={}", manifest_path.display()),
            format!("--table={}", table.display()),
            format!("--record={}", record_path.display()),
        ]),
        &mut Vec::new(),
    )
    .expect("it runs");
    let found: SweepReport = record::parsed(
        "ledare.SweepReport",
        &std::fs::read_to_string(&record_path).unwrap(),
        "record",
    )
    .unwrap();
    for (name, check, words) in [
        (
            "a",
            "entry of tap_distance",
            "isn't the one that the build wrote",
        ),
        ("b", "entry of well_bias", "is no longer at"),
    ] {
        let found = variant(&found, name);
        assert!(
            found.signoff.is_set() && found.signoff.errors.is_empty(),
            "{found:?}"
        );
        assert!(
            found.check_errors[check].contains(words),
            "{:?}",
            found.check_errors
        );
        assert_eq!(found.check_errors.len(), 1, "{:?}", found.check_errors);
    }
    let c = variant(&found, "c");
    assert!(c.voltages.is_set() && c.voltages.error.is_empty(), "{c:?}");
    assert!(
        c.check_errors["entry of other runs"].contains("is no longer at"),
        "{:?}",
        c.check_errors
    );
    assert_eq!(c.check_errors.len(), 1, "{:?}", c.check_errors);
    let text = std::fs::read_to_string(&table).unwrap();
    for line in text.lines().skip(1).take(3) {
        let row = split(line);
        assert!(!row[7].starts_with("error") && row[8] != "error", "{text}");
    }
}

/// A failed entry of the other runs whose events name the report of its run
/// that built, the build's, but not the entry's own file: the report is read
/// all the same and placed in its field by the PDK's entry's names of the
/// runs' reports (`SweepRun.stem`), and only the run whose report is absent,
/// the electromigration check's, fails; the file that the events leave out is
/// the entry's diagnostic.
#[test]
fn a_failed_runs_entry_without_its_file_keeps_its_built_report() {
    let directory = Directory::new();
    std::fs::create_dir_all(directory.path().join("p")).unwrap();
    let configuration = json!({"id": "c0ffee"});
    let mut manifest = SweepManifest {
        sweep: "@@//p:s".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        variants: vec!["c".to_owned()],
        ..Default::default()
    };
    for (variant, check, name) in [
        ("c", "_runs", "s_c+_runs_entry"),
        ("", "pdk", "s_pdk_entry"),
    ] {
        manifest.entries.push(SweepEntry {
            label: format!("@@//p:{name}"),
            variant: variant.to_owned(),
            check: check.to_owned(),
            ..Default::default()
        });
    }
    let pdk = directory.write(
        "s_pdk_entry.txtpb",
        b"pdk: \"gf180mcuD\"\nblock: \"//b:block\"\n\
          others { tool: \"greedy\" field: \"voltages\" keys: \"supply_voltage\" \
          stem: \"_voltages_report.binpb\" }\n\
          others { tool: \"em\" field: \"electromigration\" keys: \"current_density\" \
          stem: \"_electromigration_report.binpb\" }\n",
    );
    let voltages = directory.write("p/s_c_gf180mcuD_voltages_report.binpb", b"");
    let empty = crate::record::sha256_hex(b"");
    let written = [
        named_with_digests("0", &[(&voltages, Some(&empty))]),
        json!({
            "id": {"targetCompleted": {"label": "//p:s_c+_runs_entry", "configuration": configuration}},
            "children": [{"actionCompleted": {
                "primaryOutput": "bazel-out/k8-fastbuild/bin/p/s_c_gf180mcuD_electromigration_report.binpb",
                "label": "//p:s_c_gf180mcuD_signoff_reports",
                "configuration": configuration,
            }}],
            "completed": {
                "outputGroup": [{"name": "default", "fileSets": [{"id": "0"}], "incomplete": true}],
                "failureDetail": {"message": "its action failed"},
            },
        }),
        named_with_digests("1", &[(&pdk, None)]),
        json!({"id": {"targetCompleted": {"label": "//p:s_pdk_entry", "configuration": configuration}},
               "completed": {"success": true, "outputGroup": [{"name": "default", "fileSets": [{"id": "1"}]}]}}),
    ];
    let manifest_path = directory.write(
        "s_manifest.txtpb",
        record::text("ledare.SweepManifest", &manifest).as_bytes(),
    );
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let events = directory.write("events.json", lines.as_bytes());
    let record_path = directory.path().join("s.txtpb");
    run(
        &arguments(&[
            "--block=//b:block".to_owned(),
            "--pdk=gf180mcuD".to_owned(),
            "--pool-check=voltages|ledare.signoff.voltages.voltages_program|".to_owned(),
            format!("--events={}", events.display()),
            format!("--manifest={}", manifest_path.display()),
            format!("--record={}", record_path.display()),
        ]),
        &mut Vec::new(),
    )
    .expect("it runs");
    let found: SweepReport = record::parsed(
        "ledare.SweepReport",
        &std::fs::read_to_string(&record_path).unwrap(),
        "record",
    )
    .unwrap();
    let c = variant(&found, "c");
    assert!(c.voltages.is_set() && c.voltages.error.is_empty(), "{c:?}");
    assert!(
        c.electromigration
            .error
            .contains("s_c_gf180mcuD_signoff_reports"),
        "{c:?}"
    );
    assert!(
        c.check_errors["entry of other runs"]
            .contains("the event file names no file s_c+_runs_entry.txtpb of it"),
        "{:?}",
        c.check_errors
    );
    assert_eq!(c.check_errors.len(), 1, "{:?}", c.check_errors);
}

/// A failed entry of the other runs whose events name a report that is the
/// build's but not the entry's own file, of a sweep whose PDK's entry failed
/// too, so that no file names the report's run: the reader can't tell which
/// field the report fills, and leaves it out, never guessing, but names it,
/// by its path, with why, in the record and on a line of the table's list of
/// check errors of its own.
#[test]
fn a_report_that_no_file_places_is_named_in_the_table() {
    let directory = Directory::new();
    std::fs::create_dir_all(directory.path().join("p")).unwrap();
    let configuration = json!({"id": "c0ffee"});
    let mut manifest = SweepManifest {
        sweep: "@@//p:s".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        variants: vec!["c".to_owned()],
        ..Default::default()
    };
    for (variant, check, name) in [
        ("c", "_runs", "s_c+_runs_entry"),
        ("", "pdk", "s_pdk_entry"),
    ] {
        manifest.entries.push(SweepEntry {
            label: format!("@@//p:{name}"),
            variant: variant.to_owned(),
            check: check.to_owned(),
            ..Default::default()
        });
    }
    let voltages = directory.write("p/s_c_gf180mcuD_voltages_report.binpb", b"");
    let written = [
        named_with_digests("0", &[(&voltages, None)]),
        json!({
            "id": {"targetCompleted": {"label": "//p:s_c+_runs_entry", "configuration": configuration}},
            "completed": {
                "outputGroup": [{"name": "default", "fileSets": [{"id": "0"}], "incomplete": true}],
                "failureDetail": {"message": "its action failed"},
            },
        }),
        json!({
            "id": {"targetCompleted": {"label": "//p:s_pdk_entry", "configuration": configuration}},
            "completed": {"failureDetail": {"message": "the PDK's entry failed"}},
        }),
    ];
    let manifest_path = directory.write(
        "s_manifest.txtpb",
        record::text("ledare.SweepManifest", &manifest).as_bytes(),
    );
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let events = directory.write("events.json", lines.as_bytes());
    let table = directory.path().join("s.txt");
    let record_path = directory.path().join("s.txtpb");
    run(
        &arguments(&[
            "--block=//b:block".to_owned(),
            "--pdk=gf180mcuD".to_owned(),
            "--pool-check=voltages|ledare.signoff.voltages.voltages_program|".to_owned(),
            format!("--events={}", events.display()),
            format!("--manifest={}", manifest_path.display()),
            format!("--table={}", table.display()),
            format!("--record={}", record_path.display()),
        ]),
        &mut Vec::new(),
    )
    .expect("it runs");
    let found: SweepReport = record::parsed(
        "ledare.SweepReport",
        &std::fs::read_to_string(&record_path).unwrap(),
        "record",
    )
    .unwrap();
    let c = variant(&found, "c");
    assert!(!c.voltages.is_set(), "{c:?}");
    let said = format!(
        "the reader can't tell which field of the record each report that the entry built \
         fills, and leaves it out: {}, as no file, the entry's own, the PDK's entry's nor another \
         variant's, names its run",
        voltages.display()
    );
    assert_eq!(c.check_errors["reports of other runs"], said);
    assert!(
        c.check_errors["entry of other runs"].contains("its action failed"),
        "{:?}",
        c.check_errors
    );
    let text = std::fs::read_to_string(&table).unwrap();
    assert!(
        text.lines()
            .any(|line| line == format!("  c, reports of other runs: {said}")),
        "{text}"
    );
}

/// The reader parses only bytes that it holds to the build's digests: after
/// it read the events, a later build put at their paths a valid file of the
/// other runs' entry that names each run's report as the other's, and another
/// DRC report of the same size. The entry's file, parsed of the bytes that
/// the reader verified when it read the events, places each report in the
/// field of its run as the build's file names it; the DRC report, whose bytes
/// the record holds to the build's digest again when it reads them to parse
/// them, is its check's failure, never the later build's report.
#[test]
fn the_reader_parses_the_bytes_that_it_verified() {
    let directory = Directory::new();
    let mut manifest = SweepManifest {
        sweep: "@@//p:s".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        variants: vec!["v".to_owned()],
        ..Default::default()
    };
    manifest.entries.push(SweepEntry {
        label: "@@//p:s_v+_runs_entry".to_owned(),
        variant: "v".to_owned(),
        check: "_runs".to_owned(),
        ..Default::default()
    });
    let runs = |drc: &str, voltages: &str| {
        format!(
            "key: \"_runs\"\nstatus: \"run\"\nruns {{ tool: \"drc_tool\" field: \"{drc}\" \
             keys: \"drc\" report: \"s_v_gf180mcuD_drc_report.binpb\" }}\nruns {{ tool: \
             \"voltages_tool\" field: \"{voltages}\" keys: \"supply_voltage\" report: \
             \"s_v_gf180mcuD_voltages_report.binpb\" }}\n"
        )
    };
    let drc_report = |cell: &str| {
        DrcReport {
            cell: cell.to_owned(),
            pdk: "gf180mcuD".to_owned(),
            ..Default::default()
        }
        .encode_to_vec()
    };
    let (built_runs, built_drc) = (runs("drc", "voltages"), drc_report("built"));
    let own = directory.write("s_v+_runs_entry.txtpb", built_runs.as_bytes());
    let drc = directory.write("s_v_gf180mcuD_drc_report.binpb", &built_drc);
    let voltages = directory.write("s_v_gf180mcuD_voltages_report.binpb", b"");
    let digests = [
        crate::record::sha256_hex(built_runs.as_bytes()),
        crate::record::sha256_hex(&built_drc),
        crate::record::sha256_hex(b""),
    ];
    let written = [
        named_with_digests(
            "0",
            &[
                (&own, Some(&digests[0])),
                (&drc, Some(&digests[1])),
                (&voltages, Some(&digests[2])),
            ],
        ),
        json!({"id": {"targetCompleted": {"label": "//p:s_v+_runs_entry", "configuration": {"id": "c0ffee"}}},
               "completed": {"success": true, "outputGroup": [{"name": "default", "fileSets": [{"id": "0"}]}]}}),
    ];
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let events = directory.write("events.json", lines.as_bytes());
    let found = crate::events::read(&events, &manifest).expect("the event file reads");

    // A later build's files at the paths that the reader verified.
    std::fs::write(&own, runs("voltages", "drc")).unwrap();
    std::fs::write(&drc, drc_report("later")).unwrap();

    let keyed = record::Keyed::of(found.entries);
    let placed = record::by_field(found.reports, found.failures, &found.causes, &keyed);
    assert!(placed.named.is_empty(), "{placed:?}");
    assert_eq!(
        paths_of(&placed.reports),
        vec![
            ("v".to_owned(), "drc".to_owned(), drc.clone()),
            ("v".to_owned(), "voltages".to_owned(), voltages.clone()),
        ]
    );
    let record = assembled(&["v"], &placed.reports, &placed.failures, &BTreeMap::new());
    let only = &record.variants[0];
    assert!(!only.drc.is_set(), "{only:?}");
    assert!(
        only.check_errors["drc"].contains(&format!(
            "its file s_v_gf180mcuD_drc_report.binpb at {} isn't the one that the build wrote: \
             its sha256 {}, not the build's digest {}",
            drc.display(),
            crate::record::sha256_hex(&drc_report("later")),
            digests[1]
        )),
        "{:?}",
        only.check_errors
    );
    assert!(
        only.voltages.is_set() && only.voltages.error.is_empty(),
        "{only:?}"
    );
}

/// The event of the file at `path`, as Bazel records a file that it built:
/// with `digest`, where one is given, as the build's of a file that a later
/// build replaced; else the SHA-256 of its bytes, and their length, where it
/// is there.
fn file_event(path: &Path, digest: Option<&str>) -> Value {
    let mut found = json!({
        "name": path.file_name().unwrap().to_string_lossy(),
        "uri": uri(path),
    });
    match (digest, crate::events_tests::recorded(path)) {
        (Some(digest), _) => found["digest"] = json!(digest),
        (None, Some((digest, length))) => {
            found["digest"] = json!(digest);
            found["length"] = json!(length);
        }
        (None, None) => {}
    }
    found
}

/// A named set of `files`, each with the digest that the event file records
/// of it, or, where none is given, its own (`file_event`).
fn named_with_digests(named: &str, files: &[(&Path, Option<&str>)]) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|(file, digest)| file_event(file, *digest))
        .collect();
    json!({"id": {"namedSet": {"id": named}}, "namedSetOfFiles": {"files": files}})
}

/// A report of a key's entry whose own file didn't build, or the event file
/// doesn't name: in the field of the run that the PDK's entry, or another
/// variant's entry, names of the key, once beside its run's other keys'; and
/// where no file names it, the key named by itself with why, the report
/// never read as the message that the key's name names, as a geometric
/// sign-off report given as `voltages`', and the reader goes on, every other
/// report in its field.
#[test]
fn a_report_whose_entrys_file_is_missing() {
    let directory = Directory::new();
    let mut found = reports(&directory, "v");
    let drc = found.remove(1).2;
    let drc_run = "runs { tool: \"drc\" field: \"drc\" keys: \"drc\" keys: \"antenna\" }";
    let parse = |text: &str| -> sweep_rust_proto::ledare::SweepKey {
        record::parsed("ledare.SweepKey", text, "key").unwrap()
    };
    let given: Reports = found
        .into_iter()
        .chain([
            ("v".to_owned(), "drc".to_owned(), drc.clone()),
            ("v".to_owned(), "antenna".to_owned(), drc.clone()),
        ])
        .collect();

    // The PDK's entry names the key's run; or another variant's entry does.
    let pdk: sweep_rust_proto::ledare::SweepPdk = record::parsed(
        "ledare.SweepPdk",
        &format!("pdk: \"gf180mcuD\"\nkeys {{ key: \"antenna\" status: \"run\" {drc_run} }}\n"),
        "pdk",
    )
    .unwrap();
    let mut keys = BTreeMap::new();
    keys.insert(
        ("v".to_owned(), "drc".to_owned()),
        parse(&format!("key: \"drc\" status: \"run\" {drc_run}")),
    );
    let mut sibling = keys.clone();
    sibling.insert(
        ("w".to_owned(), "antenna".to_owned()),
        parse(&format!("key: \"antenna\" status: \"run\" {drc_run}")),
    );
    for keyed in [
        record::Keyed {
            keys: keys.clone(),
            pdk: Some(pdk),
            prefix: None,
        },
        record::Keyed {
            keys: sibling,
            pdk: None,
            prefix: None,
        },
    ] {
        let placed = record::by_field(loaded(&given), BTreeMap::new(), &BTreeMap::new(), &keyed);
        assert!(
            placed.failures.is_empty() && placed.named.is_empty(),
            "{placed:?}"
        );
        assert_eq!(
            placed
                .reports
                .iter()
                .filter(|(_, field, _)| field == "drc")
                .count(),
            1,
            "{placed:?}"
        );
        assert!(
            !placed
                .reports
                .iter()
                .any(|(_, field, _)| field == "antenna")
        );
    }

    // Nothing names it: the report left out, by its path, with why, under
    // its key's reports' name, and the record of the others, as
    // `<name>_all`'s action writes it of a report given without its entry's
    // file. Of `voltages`, a sign-off report whose strings
    // aren't a voltages report's, which is never decoded as one.
    let not_voltages = directory.write("v_signoff.binpb", &[0x0a, 0x02, 0xff, 0xfe]);
    let table = directory.path().join("missing.txt");
    let record_path = directory.path().join("missing.txtpb");
    let mut argv = vec![
        "--block=//b:block".to_owned(),
        "--pdk=gf180mcuD".to_owned(),
        "--variant=v".to_owned(),
        format!("--table={}", table.display()),
        format!("--record={}", record_path.display()),
        format!("--report=v|voltages|{}", not_voltages.display()),
    ];
    argv.extend(
        given
            .iter()
            .filter(|(_, check, _)| check != "drc")
            .map(|(variant, check, path)| format!("--report={variant}|{check}|{}", path.display())),
    );
    run(&arguments(&argv), &mut Vec::new()).expect("it runs");
    let written: SweepReport = record::parsed(
        "ledare.SweepReport",
        &std::fs::read_to_string(&record_path).unwrap(),
        "record",
    )
    .unwrap();
    let only = variant(&written, "v");
    assert!(only.lvs.netlists_match);
    assert!(!only.drc.is_set());
    assert!(!only.voltages.is_set());
    for (key, path) in [
        ("reports of antenna", &drc),
        ("reports of voltages", &not_voltages),
    ] {
        assert!(
            only.check_errors[key].contains(&format!(
                "the reader can't tell which field of the record each report that the entry \
                 built fills, and leaves it out: {}, as no file, the entry's own, the PDK's \
                 entry's nor another variant's, names its run",
                path.display()
            )),
            "{:?}",
            only.check_errors
        );
    }
}

/// Of a sweep that draws no layout (`--no-layout`): no column of a layout's
/// checks, `signoff` and `volts` beside the measurements, each of which is
/// the schematic's alone; a check of the circuit that failed to build in
/// its own column, as of a sweep that draws one.
#[test]
fn a_sweep_without_layout() {
    let directory = Directory::new();
    let table = directory.path().join("none.txt");
    let mut found: Reports = reports(&directory, "base")
        .into_iter()
        .filter(|found| found.1 == "schematic")
        .collect();
    found.push((
        "base".to_owned(),
        "signoff".to_owned(),
        directory.write("base_signoff.binpb", b""),
    ));
    let mut given = vec![
        "--block=//b:block".to_owned(),
        "--pdk=gf180mcuD".to_owned(),
        "--no-layout".to_owned(),
        "--pool-check=voltages|ledare.signoff.voltages.voltages_program|".to_owned(),
        "--variant=base".to_owned(),
        "--variant=failed".to_owned(),
        format!("--table={}", table.display()),
    ];
    given.extend(given_reports(&directory, &found));
    run(&arguments(&given), &mut Vec::new()).expect("it runs");
    let text = std::fs::read_to_string(&table).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(split(lines[0]), ["variant", "signoff", "volts", "delay"]);
    assert_eq!(split(lines[1]), ["base", "-", "-", "0"]);
    assert!(text.contains("conditions: schematic, as no layout is drawn;"));

    let record = assembled(
        &["base"],
        &loaded(&found),
        &failures(&[(
            ("base", "voltages"),
            "//p:volts's Voltages failed:\nreadings lost",
        )]),
        &BTreeMap::new(),
    );
    let text = self::table(&record, false);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(split(lines[1]), ["base", "-", "error", "0"]);
}

/// The reader of a sweep with an exceptions file of its own, whose
/// extraction failed, as an estimate that no PDK has fails it: it reads the
/// sweep's estimates by the build's events, as a report, not from its
/// runfiles, so that it runs, renders every check that built, and says why
/// the estimates didn't build.
#[test]
fn the_reader_renders_the_others_where_the_estimates_failed() {
    let directory = Directory::new();
    let mut manifest = SweepManifest {
        sweep: "@@//p:s".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        variants: vec!["a".to_owned()],
        ..Default::default()
    };
    for (variant, check) in [("a", "drc"), ("a", "lvs"), ("", "estimates")] {
        let entry = if variant.is_empty() {
            format!("s_{check}_entry")
        } else {
            format!("s_{variant}_{check}_entry")
        };
        manifest.entries.push(SweepEntry {
            label: format!("@@//p:{entry}"),
            variant: variant.to_owned(),
            check: check.to_owned(),
            ..Default::default()
        });
    }
    let manifest_path = directory.write(
        "s_manifest.txtpb",
        record::text("ledare.SweepManifest", &manifest).as_bytes(),
    );
    let paths: BTreeMap<String, PathBuf> = reports(&directory, "a")
        .into_iter()
        .map(|(_, check, path)| (check, path))
        .collect();
    let configuration = json!({"id": "c0ffee"});
    let named = |id: &str, paths: &[&PathBuf]| {
        let files: Vec<Value> = paths.iter().map(|path| file_event(path, None)).collect();
        json!({
            "id": {"namedSet": {"id": id}},
            "namedSetOfFiles": {"files": files},
        })
    };
    let output = "bazel-out/k8-fastbuild/bin/p/s_exceptions_extract/electromigration_opt_out.binpb";
    // DRC's entry's file, which names its run, beside its report.
    let drc_file = key_file(&directory, "s_a_drc_entry", "drc", &paths["drc"]);
    let mut written: Vec<Value> = vec![
        named("0", &[&drc_file, &paths["drc"]]),
        named("1", &[&paths["lvs"]]),
    ];
    for (check, id) in [("drc", "0"), ("lvs", "1")] {
        written.push(json!({
            "id": {"targetCompleted": {
                "label": format!("//p:s_a_{check}_entry"),
                "configuration": configuration,
            }},
            "completed": {
                "success": true,
                "outputGroup": [{"name": "default", "fileSets": [{"id": id}]}],
            },
        }));
    }
    written.push(json!({
        "id": {"actionCompleted": {
            "primaryOutput": output,
            "label": "//p:s_exceptions_extract",
            "configuration": configuration,
        }},
        "action": {
            "exitCode": 1,
            "label": "//p:s_exceptions_extract",
            "type": "LedareExceptions",
            "failureDetail": {"message": "s_exceptions.txtpb:9: estimate_decline: no estimate \
                'estimated_nothing' on gf180mcuD"},
        },
    }));
    written.push(json!({
        "id": {"targetCompleted": {"label": "//p:s_estimates_entry", "configuration": configuration}},
        "children": [{"actionCompleted": {
            "primaryOutput": output,
            "label": "//p:s_exceptions_extract",
            "configuration": configuration,
        }}],
        "completed": {"failureDetail": {"message": "its action failed"}},
    }));
    let lines: String = written
        .iter()
        .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
        .collect();
    let events = directory.write("events.json", lines.as_bytes());
    let table = directory.path().join("s.txt");
    let record_path = directory.path().join("s.txtpb");
    let mut printed = Vec::new();
    run(
        &arguments(&[
            "--block=//b:block".to_owned(),
            "--pdk=gf180mcuD".to_owned(),
            format!("--events={}", events.display()),
            format!("--manifest={}", manifest_path.display()),
            format!("--table={}", table.display()),
            format!("--record={}", record_path.display()),
        ]),
        &mut printed,
    )
    .expect("it runs");
    let found: SweepReport = record::parsed(
        "ledare.SweepReport",
        &std::fs::read_to_string(&record_path).unwrap(),
        "record",
    )
    .unwrap();
    assert_eq!(found.variants.len(), 1);
    let only = &found.variants[0];
    assert_eq!(only.name, "a");
    assert_eq!(only.error, "");
    assert!(only.drc.is_set());
    assert!(only.lvs.netlists_match);
    assert!(found.declined_estimates.is_empty());
    assert!(
        found
            .estimates_error
            .contains("no estimate 'estimated_nothing' on gf180mcuD")
    );
    let text = std::fs::read_to_string(&table).unwrap();
    assert!(text.starts_with("variant  size µm  DRC  LVS"));
    assert!(text.contains("\na        -        0    ok"), "{text}");
    assert!(text.contains(
        "Estimates: the sweep's own declines and overrides of the PDK package's estimates failed to build, \
         so the legend can't say which are the sweep's:\n  s_exceptions.txtpb:9: estimate_decline: \
         no estimate 'estimated_nothing' on gf180mcuD\n"
    ));
    // The reader prints the table it writes.
    assert_eq!(String::from_utf8(printed).unwrap(), text);
}

/// The record's maps, a variant's child variants and check errors and the
/// sweep's overrides, in the text format as Python's protobuf writes them:
/// each entry a message of its key and its value, in the keys' order.
#[test]
fn the_records_maps() {
    let mut variant = VariantReport {
        name: "a".to_owned(),
        ..Default::default()
    };
    variant
        .children
        .insert("stage".to_owned(), "//p:s_a_child_stage-".to_owned());
    variant
        .children
        .insert("load".to_owned(), "//p:s_a_child_load-".to_owned());
    variant
        .check_errors
        .insert("drc".to_owned(), "magic stopped".to_owned());
    let mut report = SweepReport {
        block: "//b:block".to_owned(),
        variants: vec![variant],
        ..Default::default()
    };
    report
        .estimate_overrides
        .insert("estimated_well".to_owned(), 0.25);
    assert_eq!(
        record::text("ledare.SweepReport", &report),
        "block: \"//b:block\"\nvariants {\n  name: \"a\"\n  check_errors {\n    key: \"drc\"\n    \
         value: \"magic stopped\"\n  }\n  children {\n    key: \"load\"\n    value: \
         \"//p:s_a_child_load-\"\n  }\n  children {\n    key: \"stage\"\n    value: \
         \"//p:s_a_child_stage-\"\n  }\n}\nestimate_overrides {\n  key: \"estimated_well\"\n  \
         value: 0.25\n}\n"
    );
}

/// Each check's holder of why its report failed to build, as
/// sweep_table.py's `_holder` found it by the report's descriptor: its
/// `error` string, an LVS report's `result`, its repeated `errors`, else
/// none, of every report field of the record.
#[test]
fn each_checks_holder_is_its_descriptors() {
    use buffa_descriptor::{FieldKind, ScalarType, SingularKind};
    let pool = &*record::POOL;
    let variant = pool.message_by_name("ledare.VariantReport").unwrap();
    let mut checked = 0;
    for field in variant.fields() {
        let FieldKind::Singular(SingularKind::Message(index)) = field.kind() else {
            continue;
        };
        let report = pool.message(index);
        let named = |name: &str| report.field_by_name(name).map(|found| found.kind());
        let expected = if named("error")
            == Some(FieldKind::Singular(SingularKind::Scalar(
                ScalarType::String,
            ))) {
            Holder::Error
        } else if named("result").is_some() {
            Holder::Result
        } else if let Some(FieldKind::List(SingularKind::Message(_))) = named("errors") {
            if field.name() == "signoff" {
                Holder::SignoffErrors
            } else {
                Holder::TestErrors
            }
        } else {
            Holder::None
        };
        assert_eq!(
            record::holder(field.name()),
            Ok(expected),
            "{}",
            field.name()
        );
        checked += 1;
    }
    assert_eq!(checked, 16);
    assert_eq!(record::holder("layout"), Ok(Holder::None));
    assert!(record::holder("name").is_err());
}

/// The quantity of a cell, to three significant digits, with the prefix
/// that the library chooses, as the in-process sweep's `quantity`.
#[test]
fn quantities() {
    assert_eq!(render::quantity(1.34e-9, "s", true), "1.34ns");
    assert_eq!(render::quantity(0.5, "mV", true), "500uV");
    assert_eq!(render::quantity(0.5, "dBm", true), "0.5dBm");
    assert_eq!(render::quantity(12345.0, "um^2", true), "12345um^2");
    assert_eq!(render::quantity(0.5, "1/K", true), "0.5 1/K");
    assert_eq!(render::quantity(1.0, "1", false), "1");
    assert_eq!(render::quantity(0.0, "", false), "0");
}

/// A string's `\u` and `\U` escapes, as Python's protobuf reads them:
/// exactly four hex digits, or eight, of a character, never a surrogate,
/// which is a parse error, as a short or a malformed escape is, never a
/// panic.
#[test]
fn unicode_escapes() {
    let wire = |text: &str| {
        crate::textproto::wire(
            &record::POOL,
            "ledare.SweepManifest",
            &format!("sweep: \"{text}\""),
        )
    };
    let sweep = |text: &str| -> String {
        let bytes = wire(text).expect("the text reads");
        buffa::DecodeOptions::new()
            .decode_from_slice::<SweepManifest>(&bytes)
            .unwrap()
            .sweep
    };
    assert_eq!(sweep("\\u00b5m"), "µm");
    assert_eq!(sweep("\\U0001F600"), "\u{1F600}");
    for refused in [
        "\\uDBFF\\u0000",
        "\\uD83D\\uDE00",
        "\\uDC00",
        "\\u1z",
        "\\u12",
        "\\U0001F60",
        "\\U00110000",
    ] {
        assert!(wire(refused).is_err(), "{refused}");
    }
}

/// A unit that starts with a digit as Python's `str.isdigit` counts one, of
/// any script, has a space before it; one that starts with another numeric
/// character, as a fraction, has none.
#[test]
fn a_unit_that_starts_with_a_digit() {
    assert_eq!(render::quantity(0.5, "٢nd", false), "0.5 ٢nd");
    assert_eq!(render::quantity(0.5, "²x", false), "0.5 ²x");
    assert_eq!(render::quantity(0.5, "①x", false), "0.5 ①x");
    assert_eq!(render::quantity(0.5, "½x", false), "0.5½x");
    assert!(render::is_digit('9') && render::is_digit('\u{1D7FF}'));
    assert!(!render::is_digit('a') && !render::is_digit('Ⅷ'));
}

/// A layout whose span is past 64 bits, `2^63` nm, which Python's ints
/// divide: its size as a float, never a panic.
#[test]
fn a_layout_past_64_bits() {
    let directory = Directory::new();
    let shapes = [
        cell_library::Shape {
            layer: "m1",
            net: "",
            rect: cell_library::Rect {
                x0: -(1 << 62),
                y0: 0,
                x1: 0,
                y1: 1000,
            },
            source: 0,
            relaxed_strip: false,
            scope: "",
        },
        cell_library::Shape {
            layer: "m1",
            net: "",
            rect: cell_library::Rect {
                x0: 0,
                y0: 0,
                x1: 1 << 62,
                y1: 2000,
            },
            source: 0,
            relaxed_strip: false,
            scope: "",
        },
    ];
    let library = cell_library::library(
        &[cell_library::cell(
            "top",
            &cell_library::drawn(&shapes, &[], &[]),
            &[],
        )],
        "top",
        "gf180mcuD",
    );
    let cells = directory.write("top_cells.binpb", &library);
    let record = assembled(
        &["wide"],
        &loaded(&[("wide".to_owned(), "layout".to_owned(), cells)]),
        &BTreeMap::new(),
        &BTreeMap::new(),
    );
    // 2^63 / 1000, as Python divides the ints.
    assert_eq!(record.variants[0].width_um, 9_223_372_036_854_776.0);
    assert_eq!(record.variants[0].height_um, 2.0);
}

/// The reader's file of arguments, which `bazel run` names in its
/// environment, before the arguments that it is given.
#[test]
fn the_readers_file_of_arguments() {
    let argv = vec!["--events=e.json".to_owned()];
    assert_eq!(
        crate::given(&argv, Some("_main/p/s_table_arguments.args".to_owned())),
        ["@_main/p/s_table_arguments.args", "--events=e.json"]
    );
    assert_eq!(crate::given(&argv, None), argv);
    assert_eq!(crate::given(&argv, Some(String::new())), argv);
}

#[test]
fn sweep_table_says_which_variants_have_reduced_wiring() {
    use buffa::MessageField;
    use spec_report_rust_proto::ledare::{Pex, pex::Level};

    let variant = |name: &str, used: Option<Level>| VariantReport {
        name: name.to_owned(),
        schematic: MessageField::some(SpecReport::default()),
        extracted: MessageField::some(SpecReport {
            pex: used.map_or_else(MessageField::none, |used| {
                MessageField::some(Pex {
                    stated: Level::REDUCED.into(),
                    used: used.into(),
                    extracted_nodes: 729,
                    simulated_nodes: 35,
                    ..Default::default()
                })
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    let rendered = |variants: Vec<VariantReport>| {
        table(
            &SweepReport {
                block: "//b:block".to_owned(),
                pdk: "sky130A".to_owned(),
                variants,
                ..Default::default()
            },
            true,
        )
    };
    let reduced = rendered(vec![
        variant("wide", Some(Level::REDUCED)),
        variant("tiny", Some(Level::FULL)),
    ]);
    assert!(
        reduced.contains(
            "approximations where it reduces the extracted wiring: wide has its extracted wiring \
             reduced, from 729 nodes to 35, tiny has its full extraction."
        ),
        "{reduced}"
    );
    let coarse = rendered(vec![variant("wide", Some(Level::AGGRESSIVELY_REDUCED))]);
    assert!(
        coarse.contains("wide has its extracted wiring aggressively reduced, from"),
        "{coarse}"
    );
    // A sweep that states a level that no variant's wiring was worth.
    let kept = rendered(vec![variant("tiny", Some(Level::FULL))]);
    assert!(kept.contains("each variant's full extraction"), "{kept}");
    assert!(!kept.contains("approximations"), "{kept}");
    let full = rendered(vec![variant("wide", None)]);
    assert!(!full.contains("pex"), "{full}");
}

#[test]
fn sweep_table_says_which_variants_have_which_extractions() {
    use buffa::MessageField;
    use spec_report_rust_proto::ledare::{ChildForm, TestError, child_form::Form};

    let variant = |name: &str, extracted: &[&str]| VariantReport {
        name: name.to_owned(),
        schematic: MessageField::some(SpecReport {
            child_forms: extracted
                .iter()
                .map(|field| ChildForm {
                    field: (*field).to_owned(),
                    target: "//b:switch".to_owned(),
                    form: Form::EXTRACTED.into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let rendered = |variants: Vec<VariantReport>| {
        table(
            &SweepReport {
                block: "//b:block".to_owned(),
                pdk: "sky130A".to_owned(),
                variants,
                ..Default::default()
            },
            true,
        )
    };
    const A_AND_B: &str = "Simulated with the extracted wiring of a (//b:switch) in full and b \
                           (//b:switch) in full, by `pex_overrides`; the rest is schematic.";
    let alike = rendered(vec![
        variant("base", &["a", "b"]),
        variant("wide", &["a", "b"]),
    ]);
    assert_eq!(alike.matches(A_AND_B).count(), 1, "{alike}");
    assert!(!alike.contains(&format!(": {A_AND_B}")), "{alike}");
    let differing = rendered(vec![
        variant("base", &["a", "b"]),
        variant("wide", &["b"]),
        variant("none", &[]),
    ]);
    for line in [
        format!("base: {A_AND_B}"),
        "wide: Simulated with the extracted wiring of b (//b:switch) in full, by `pex_overrides`; \
         the rest is schematic."
            .to_owned(),
        "none: Simulated with no extracted wiring.".to_owned(),
    ] {
        assert!(differing.contains(&line), "{line}: {differing}");
    }
    // One whose check failed to build simulated nothing.
    let mut bad = variant("bad", &[]);
    bad.schematic
        .get_or_insert_default()
        .errors
        .push(TestError {
            test: UNBUILT.to_owned(),
            ..Default::default()
        });
    let mut missing = variant("missing", &[]);
    missing.schematic = MessageField::none();
    let failed = rendered(vec![variant("base", &["a", "b"]), bad, missing]);
    assert!(failed.contains(A_AND_B), "{failed}");
    assert!(!failed.contains(&format!(": {A_AND_B}")), "{failed}");
    assert!(!failed.contains("no extracted wiring"), "{failed}");
    let schematic = rendered(vec![variant("base", &[])]);
    assert!(!schematic.contains("extracted wiring"), "{schematic}");
}

#[test]
fn sweep_table_lists_postlayout_subsets_once() {
    use buffa::MessageField;
    use spec_report_rust_proto::ledare::{ExpectationSummary, PostlayoutSubset};

    let summary = |test: &str, label: &str, value: f64, unit: &str| {
        let mut s = ExpectationSummary {
            test: test.to_owned(),
            label: label.to_owned(),
            passed: true,
            ..Default::default()
        };
        let worst = s.worst.get_or_insert_default();
        worst.value = value;
        worst.unit = unit.to_owned();
        s
    };

    let schematic = SpecReport {
        block: "//b:block".to_owned(),
        pdk: "sky130A".to_owned(),
        expectations: vec![
            summary("test_slewing", "slew", 12.0, "ns"),
            summary("test_dc", "gain", 60.0, "dB"),
        ],
        ..Default::default()
    };
    let mut extracted = SpecReport {
        block: "//b:block".to_owned(),
        pdk: "sky130A".to_owned(),
        expectations: vec![
            summary("test_slewing", "slew", 14.0, "ns"),
            summary("test_dc", "gain", 59.0, "dB"),
        ],
        ..Default::default()
    };
    extracted.postlayout_subsets.push(PostlayoutSubset {
        test: "test_slewing".to_owned(),
        full_conditions: 225,
        subset_conditions: 25,
        why: "extracted transient budget".to_owned(),
        ..Default::default()
    });
    let variant = VariantReport {
        name: "v1".to_owned(),
        schematic: MessageField::some(schematic.clone()),
        extracted: MessageField::some(extracted.clone()),
        ..Default::default()
    };
    let mut second = variant.clone();
    second.name = "v2".to_owned();
    let record = SweepReport {
        block: "//b:block".to_owned(),
        pdk: "sky130A".to_owned(),
        variants: vec![variant.clone(), second],
        ..Default::default()
    };
    let rendered = table(&record, true);
    let note = "† test_slewing ran a post-layout subset of 25 of 225 conditions, leaving 200 \
                unchecked after layout: extracted transient budget";
    assert_eq!(rendered.matches(note).count(), 1, "{rendered}");
    assert!(
        rendered.contains("Worst value over checked conditions: schematic / post-layout"),
        "legend must say checked conditions when a subset applies:\n{rendered}"
    );
    assert!(
        !rendered.contains("Worst value over the spec's conditions:"),
        "{rendered}"
    );
    // Both variants share the subset on test_slewing, while test_dc stays unmarked.
    assert_eq!(rendered.matches("12ns / 14ns†").count(), 2, "{rendered}");
    assert_eq!(rendered.matches("60dB / 59dB").count(), 2, "{rendered}");
    assert!(!rendered.contains("59dB†"), "{rendered}");

    // Mixed sweep: v1 has a 25/225 subset, v2 runs full conditions, v3 has a 10/225 subset.
    let mut full_extracted = extracted.clone();
    full_extracted.postlayout_subsets.clear();
    let v2_full = VariantReport {
        name: "v2".to_owned(),
        schematic: MessageField::some(schematic.clone()),
        extracted: MessageField::some(full_extracted),
        ..Default::default()
    };
    let mut v3_extracted = extracted;
    v3_extracted.postlayout_subsets[0].subset_conditions = 10;
    let v3_smaller = VariantReport {
        name: "v3".to_owned(),
        schematic: MessageField::some(schematic.clone()),
        extracted: MessageField::some(v3_extracted),
        ..Default::default()
    };
    let mixed = SweepReport {
        block: "//b:block".to_owned(),
        pdk: "sky130A".to_owned(),
        variants: vec![variant, v2_full, v3_smaller],
        ..Default::default()
    };
    let mixed_rendered = table(&mixed, true);
    assert!(
        mixed_rendered.contains("Worst value over checked conditions:"),
        "{mixed_rendered}"
    );
    assert!(
        mixed_rendered.contains(
            "† (v1): test_slewing ran a post-layout subset of 25 of 225 conditions, leaving 200 \
             unchecked after layout: extracted transient budget"
        ),
        "mixed sweep must name variants for partial-coverage footnotes:\n{mixed_rendered}"
    );
    assert!(
        mixed_rendered.contains(
            "‡ (v3): test_slewing ran a post-layout subset of 10 of 225 conditions, leaving 215 \
             unchecked after layout: extracted transient budget"
        ),
        "{mixed_rendered}"
    );
    let mixed_lines: Vec<&str> = mixed_rendered.lines().collect();
    assert!(
        mixed_lines[1].contains("12ns / 14ns†"),
        "{}",
        mixed_lines[1]
    );
    assert!(
        mixed_lines[2].contains("12ns / 14ns")
            && !mixed_lines[2].contains("14ns†")
            && !mixed_lines[2].contains("14ns‡"),
        "{}",
        mixed_lines[2]
    );
    assert!(
        mixed_lines[3].contains("12ns / 14ns‡"),
        "{}",
        mixed_lines[3]
    );

    // Without any post-layout subset, the legend keeps "the spec's conditions".
    let mut no_subset = mixed;
    for v in &mut no_subset.variants {
        v.extracted
            .get_or_insert_default()
            .postlayout_subsets
            .clear();
    }
    let clean = table(&no_subset, true);
    assert!(
        clean.contains("Worst value over the spec's conditions: schematic / post-layout"),
        "{clean}"
    );
    assert!(!clean.contains('†'), "{clean}");
}

/// A column of an expectation that reduces over its test's conditions, held
/// at groups of them, says so in the legend, whose failures are of groups;
/// a table of none says nothing of groups.
#[test]
fn a_column_of_a_reduction_over_conditions_counts_groups() {
    let directory = Directory::new();
    let found = reports(&directory, "base");
    let record = assembled(
        &["base"],
        &loaded(&found),
        &BTreeMap::new(),
        &BTreeMap::new(),
    );
    let plain = self::table(&record, false);
    assert!(!plain.contains("groups"), "{plain}");
    let mut record = record;
    let schematic = record.variants[0].schematic.get_or_insert_default();
    let summary = &mut schematic.expectations[0];
    summary.passed = false;
    summary.failures = 2;
    summary
        .worst
        .get_or_insert_default()
        .group
        .get_or_insert_default()
        .kept = vec!["corner".to_owned()];
    let text = self::table(&record, false);
    assert!(
        text.contains(
            "Of an expectation that reduces over its test's conditions, its worst group's value, and '!n': fails at n groups."
        ),
        "{text}"
    );
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(split(lines[1]).last(), Some(&"0!2"));
}

#[test]
fn pool_check_parse_accepts_two_and_three_part_forms() {
    assert_eq!(
        PoolCheck::parse("voltages|").unwrap(),
        PoolCheck {
            check: "voltages".to_owned(),
            cells: false,
        }
    );
    assert_eq!(
        PoolCheck::parse("poly_currents|cells").unwrap(),
        PoolCheck {
            check: "poly_currents".to_owned(),
            cells: true,
        }
    );
    assert_eq!(
        PoolCheck::parse("voltages|legacy.module|").unwrap(),
        PoolCheck {
            check: "voltages".to_owned(),
            cells: false,
        }
    );
    assert!(PoolCheck::parse("voltages|other").is_err());
    assert!(PoolCheck::parse("|cells").is_err());
}

#[test]
fn labelled_spec_errors_mark_covered_columns_and_name_labels_in_footer() {
    use spec_report_rust_proto::ledare::TestError;

    let summary = |label: &str, value: f64| {
        let mut s = ExpectationSummary {
            test: "test_gain".to_owned(),
            label: label.to_owned(),
            passed: true,
            evaluations: 1,
            ..Default::default()
        };
        let worst = s.worst.get_or_insert_default();
        worst.test = "test_gain".to_owned();
        worst.label = label.to_owned();
        worst.value = value;
        worst.unit = "V/V".to_owned();
        worst.quantity = true;
        worst.passed = true;
        s
    };
    let mut record = SweepReport {
        block: "//blocks/amp:amp".to_owned(),
        pdk: "sky130A".to_owned(),
        ..Default::default()
    };
    // Variant `ok` establishes the three expectation columns (`exact`, `k_item`, `other`).
    let mut ok = VariantReport {
        name: "ok".to_owned(),
        ..Default::default()
    };
    ok.schematic.get_or_insert_default().expectations = vec![
        summary("exact", 10.0),
        summary("k_item", 5.0),
        summary("other", 2.0),
    ];
    // Variant `erred` has no summaries for those three, a condition-scoped exact
    // error for `exact`, a condition-scoped `{}` template error covering `k_item`,
    // and a condition-less mixed-unit refusal (which must keep `test:` without
    // duplicating `test/label`). `other` has no covering error and renders `-`.
    let mut erred = VariantReport {
        name: "erred".to_owned(),
        ..Default::default()
    };
    let cond_error = |label: &str, expectation: i32, message: &str| {
        let mut e = TestError {
            test: "test_gain".to_owned(),
            label: label.to_owned(),
            expectation: Some(expectation),
            message: message.to_owned(),
            ..Default::default()
        };
        let cond = e.condition.get_or_insert_default();
        cond.corner = "tt".to_owned();
        let temp = cond.temperature.get_or_insert_default();
        temp.value = Some(27.0);
        temp.unit = Some("degC".to_owned());
        let vdd = cond.vdd.get_or_insert_default();
        vdd.value = Some(1.8);
        vdd.unit = Some("V".to_owned());
        e
    };
    erred.schematic.get_or_insert_default().errors = vec![
        cond_error("exact", 0, "test.spec:10:5: field isn't set"),
        cond_error("{}_item", 1, "test.spec:11:5: k_item don't spread"),
        TestError {
            test: "test_other".to_owned(),
            label: "unit_mix".to_owned(),
            message: "test_other/unit_mix is recorded in V and in mV".to_owned(),
            ..Default::default()
        },
    ];
    record.variants = vec![ok, erred];
    let text = self::table(&record, false);
    let lines: Vec<&str> = text.lines().collect();
    // Header order: Variant, exact, k_item, other.
    let header = split(lines[0]);
    let exact_col = header
        .iter()
        .position(|h| h.contains("exact"))
        .expect("exact");
    let item_col = header
        .iter()
        .position(|h| h.contains("k_item"))
        .expect("k_item");
    let other_col = header
        .iter()
        .position(|h| h.contains("other"))
        .expect("other");
    let erred_row = split(lines[2]);
    assert_eq!(erred_row[exact_col], "error", "{text}");
    assert_eq!(erred_row[item_col], "error", "{text}");
    assert_eq!(erred_row[other_col], "-", "{text}");
    let error_lines: Vec<&str> = text.lines().collect();
    assert!(
        error_lines
            .contains(&"  erred, schematic: test_gain/exact: test.spec:10:5: field isn't set"),
        "{text}"
    );
    assert!(
        error_lines.contains(
            &"  erred, schematic: test_gain/{}_item: test.spec:11:5: k_item don't spread"
        ),
        "{text}"
    );
    assert!(
        error_lines.contains(
            &"  erred, schematic: test_other: test_other/unit_mix is recorded in V and in mV"
        ),
        "{text}"
    );
}
