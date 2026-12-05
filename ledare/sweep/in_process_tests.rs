// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The in-process sweep's cases of its table, its columns, its quantities
//! and its counts (ledare/sweep/sweep_test.py's `TableTest`, and the
//! columns and counts of its `ElectromigrationTest`, `PoolChecksTest` and
//! `SignoffTest`), recorded from the Python before it went
//! (proposals/done/bazel_sweeps.md, step 3): each record that a case rendered,
//! with the table that sweep.py's `table` wrote of it, which this crate's
//! renderer writes byte for byte; each column that a case read of a report,
//! in the table of one variant that holds it; each quantity's words; and
//! each count of a report's shortfalls by the tests' program, run as a
//! process, as sweep.py's `counted` ran it, its words where it fails. A
//! record of cells that no target declares, which only the in-process
//! sweep recorded, the renderer refuses. The records and the tables are
//! the test's data, in_process_testdata/, whose README.md says where they
//! came from; the cases below give each one's other inputs.

use buffa::Message;
use shortfalls_rust_proto::ledare::{BlockTransientFigure, BlockTransientFigures};
use sweep_rust_proto::ledare::{SweepReport, VariantReport};

use crate::record;
use crate::render::{self, Counting, PoolCheck};
use crate::sweep_table_tests::Directory;
use crate::{ANSWERS, READING, own_runfile};

/// A record that a case rendered, `tables/<stem>.txtpb`, the checks that
/// read the pool and the block's figures for its transients that it gave,
/// whether its sweep had a layout, and the table that sweep.py wrote of
/// them, `tables/<stem>.txt`.
struct TableCase {
    stem: &'static str,
    pool: &'static [&'static str],
    figures: Figures,
    layout: bool,
}

/// A report whose column a case read, in a variant of its own,
/// `columns/<stem>.txtpb`, and what sweep.py's column showed of it.
struct ColumnCase {
    stem: &'static str,
    column: &'static str,
    pool: &'static [&'static str],
    figures: Figures,
    shown: &'static str,
}

/// The text of the test's data file `name`, in in_process_testdata/.
fn recorded(name: &str) -> String {
    let path = own_runfile(&format!("ledare/ledare/sweep/in_process_testdata/{name}"))
        .unwrap_or_else(|| panic!("{name} is not in the test's data"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// The block's figures for its devices' transients, by device class: its
/// peak, its duty and why.
type Figures = &'static [(&'static str, f64, f64, &'static str)];

fn figures_file(figures: &[(&str, f64, f64, &str)]) -> Vec<u8> {
    BlockTransientFigures {
        figures: figures
            .iter()
            .map(|(class, peak, duty, why)| BlockTransientFigure {
                device_class: (*class).to_owned(),
                peak: *peak,
                duty: *duty,
                why: (*why).to_owned(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec()
}

fn counting(figures: &[(&str, f64, f64, &str)]) -> Counting {
    Counting {
        reading: own_runfile(READING).expect("the tests' program"),
        answers: own_runfile(ANSWERS).expect("the answers' program"),
        figures: figures_file(figures),
    }
}

fn pool(checks: &[&str]) -> Vec<PoolCheck> {
    checks
        .iter()
        .map(|check| PoolCheck::parse(check).expect("a check of the listing"))
        .collect()
}

/// Each case's record, rendered as sweep.py rendered it; a record of cells
/// that no target declares refused.
#[test]
fn each_tables_bytes_are_the_pythons() {
    for case in TABLES {
        let record = recorded(&format!("tables/{}.txtpb", case.stem));
        // The table and the newline that its file ends with.
        let written = recorded(&format!("tables/{}.txt", case.stem));
        let written = written
            .strip_suffix('\n')
            .unwrap_or_else(|| panic!("{}: no newline after the table", case.stem));
        let found: SweepReport = record::parsed("ledare.SweepReport", &record, case.stem)
            .unwrap_or_else(|error| panic!("{}: {error}", case.stem));
        let table = render::table(
            &found,
            &pool(case.pool),
            &counting(case.figures),
            case.layout,
        );
        if found
            .variants
            .iter()
            .any(|variant| !variant.undeclared.is_empty())
        {
            let refused = table.expect_err(case.stem).0;
            assert!(
                refused.contains("cells that no target declares"),
                "{refused}"
            );
            continue;
        }
        assert_eq!(
            table.unwrap_or_else(|error| panic!("{}: {error}", case.stem)),
            written,
            "{}",
            case.stem
        );
    }
}

/// The words of `column` in the first row of `table`, as its header places
/// the column: its characters from the column's start in the header to the
/// next's, as the table pads each column to its widest.
fn column_of(table: &str, column: &str) -> String {
    let mut lines = table.lines();
    let header: Vec<char> = lines.next().expect("a header").chars().collect();
    let row: Vec<char> = lines.next().expect("a row").chars().collect();
    let names: Vec<(usize, String)> = {
        let mut found = Vec::new();
        let mut at = 0;
        while at < header.len() {
            if header[at] == ' ' {
                at += 1;
                continue;
            }
            let start = at;
            while at < header.len() && !(header[at] == ' ' && header.get(at + 1) == Some(&' ')) {
                at += 1;
            }
            found.push((start, header[start..at].iter().collect::<String>()));
        }
        found
    };
    let index = names
        .iter()
        .position(|(_, name)| name == column)
        .unwrap_or_else(|| panic!("no column {column} in {table}"));
    let start = names[index].0;
    let end = names.get(index + 1).map_or(row.len(), |(next, _)| *next);
    row[start.min(row.len())..end.min(row.len())]
        .iter()
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Each column that a case read of a report, as sweep.py's column showed
/// it, in the table of a record of the one variant that holds the report.
#[test]
fn each_column_is_the_pythons() {
    for case in COLUMNS {
        let text = recorded(&format!("columns/{}.txtpb", case.stem));
        let variant: VariantReport = record::parsed("ledare.VariantReport", &text, case.stem)
            .unwrap_or_else(|error| panic!("{}: {error}", case.stem));
        let found = SweepReport {
            variants: vec![variant],
            ..Default::default()
        };
        let table = render::table(&found, &pool(case.pool), &counting(case.figures), true)
            .unwrap_or_else(|error| panic!("{}: {error}", case.stem));
        assert_eq!(
            column_of(&table, case.column),
            case.shown,
            "{}: {table}",
            case.stem
        );
    }
}

/// Each quantity's words, as sweep.py's `quantity` wrote them.
#[test]
fn each_quantity_is_the_pythons() {
    for (value, unit, of_quantity, shown) in QUANTITIES {
        assert_eq!(
            render::quantity(*value, unit, *of_quantity),
            *shown,
            "{value} {unit}"
        );
    }
}

/// A report of `field`, a field of a variant's record, of the text format
/// `text`, as its bytes.
fn report_of(field: &str, text: &str) -> Vec<u8> {
    let variant: VariantReport = record::parsed(
        "ledare.VariantReport",
        &format!("{field} {{\n{text}}}\n"),
        field,
    )
    .unwrap_or_else(|error| panic!("{field}: {error}"));
    match field {
        "matching" => variant.matching.encode_to_vec(),
        "resistor_currents" => variant.resistor_currents.encode_to_vec(),
        "voltages" => variant.voltages.encode_to_vec(),
        other => panic!("no report of {other} here"),
    }
}

fn reading() -> std::path::PathBuf {
    own_runfile(READING).expect("the tests' program")
}

/// A program of the script `body`, in `directory`.
fn script(directory: &Directory, name: &str, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = directory.write(name, format!("#!/bin/sh\n{body}\n").as_bytes());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("a script's mode");
    path
}

/// A report whose shortfalls the tests' program can't count, of a check
/// that it doesn't know, is the count's error, in its words.
#[test]
fn a_count_that_fails_is_its_error() {
    let error = render::counted(&reading(), "lvs", &[], Some(&figures_file(&[])))
        .expect_err("a check that the program doesn't count");
    assert_eq!(
        error.0,
        r#"the shortfalls of lvs's report couldn't be counted: ValueError: --check=lvs: not one of the checks whose shortfalls a sweep counts: electromigration, voltages, resistor_currents, preferred_resistor_currents, high_voltage_wells, poly_currents, narrow_poly, hot_carriers, diode_bias, symmetry, matching"#
    );
}

/// A count whose program a signal stopped, or that exited saying nothing,
/// names the signal or the status.
#[test]
fn a_count_stopped_by_a_signal_names_it() {
    let directory = Directory::new();
    for (name, body, said) in [
        (
            "killed.sh",
            "kill -KILL $$",
            "the tests' program was stopped by SIGKILL",
        ),
        ("exited.sh", "exit 3", "the tests' program exited with 3"),
    ] {
        let error = render::counted(
            &script(&directory, name, body),
            "resistor_currents",
            &[],
            Some(&figures_file(&[])),
        )
        .expect_err(name);
        assert_eq!(
            error.0,
            format!("the shortfalls of resistor_currents's report couldn't be counted: {said}")
        );
    }
}

/// A count's program that wrote bytes of no UTF-8 before a signal stopped
/// it, that isn't there, or that exited 0 and wrote no counts, is the
/// count's error, its words as UTF-8 can show them.
#[test]
fn a_count_that_crashed_or_wrote_nothing_is_its_error() {
    let directory = Directory::new();
    let report = report_of("matching", "cell: \"pair\"\n");
    let crashed = script(
        &directory,
        "crashed.sh",
        "printf 'a\\377b' >&2\nkill -TERM $$",
    );
    let silent = script(&directory, "silent.sh", "exit 0");
    for (program, said) in [
        (
            crashed,
            "the tests' program was stopped by SIGTERM: a\u{fffd}b",
        ),
        (
            directory.path().join("no_such_program"),
            "the tests' program couldn't run: ",
        ),
        (
            silent,
            "the tests' program exited with 0 and wrote no counts",
        ),
    ] {
        let error = render::counted(&program, "matching", &report, None).expect_err(said);
        assert!(
            error.0.starts_with(&format!(
                "the shortfalls of matching's report couldn't be counted: {said}"
            )),
            "{}",
            error.0
        );
    }
}

/// A count whose temporary directory's name isn't UTF-8, as the system's
/// may be, counts as any other. Where the file system refuses such a name,
/// as APFS does, no directory has one, and the case is skipped, as
/// sweep_test.py skipped it; on Linux, whose file systems take any bytes
/// but `/` and NUL, it runs.
#[test]
fn a_count_in_a_directory_of_any_name() {
    use std::os::unix::ffi::OsStrExt;
    let directory = Directory::new();
    let undecodable = directory
        .path()
        .join(std::ffi::OsStr::from_bytes(b"counts-\xff"));
    if let Err(error) = std::fs::create_dir_all(&undecodable) {
        if cfg!(target_os = "linux") {
            panic!("a directory of a name of no UTF-8: {error}");
        }
        eprintln!("skipped: the file system refuses a name of no UTF-8: {error}");
        return;
    }
    let before = std::env::var_os("TMPDIR");
    // SAFETY: the crate's tests run one at a time (`--test-threads=1`), so
    // no other thread reads the environment meanwhile.
    unsafe { std::env::set_var("TMPDIR", &undecodable) };
    let matching = render::counted(
        &reading(),
        "matching",
        &report_of(
            "matching",
            r#"cell: "pair"
groups {
  name: "M1/M2"
  rules {
    rule: "end_dummies"
  }
}
"#,
        ),
        None,
    );
    let resistors = render::counted(
        &reading(),
        "resistor_currents",
        &[],
        Some(&figures_file(&[])),
    );
    // SAFETY: as above.
    unsafe {
        match before {
            Some(found) => std::env::set_var("TMPDIR", found),
            None => std::env::remove_var("TMPDIR"),
        }
    };
    assert_eq!(
        matching.expect("the matching's count").keys,
        vec!["M1/M2: end_dummies".to_owned()]
    );
    assert!(resistors.expect("the resistors' count").keys.is_empty());
}

/// The block's own figures reach the voltages' count whatever their
/// reasons, one too long for a command line and one of a NUL among them,
/// and no other check's count reads them.
#[test]
fn a_figure_holds_whatever_its_reason() {
    let voltages = report_of(
        "voltages",
        r#"cell: "b"
pdk: "sky130A"
supply_v: 1.9494
transients {
  item: "M1: V_GS"
  device: "M1"
  device_class: "core"
  kind: "nmos"
  quantity: "V_GS"
  volts: 2.1
  state: "cycling"
  limit_v: 1.95
  ratio: 1.076923076923077
  over: true
  time_s: 2.5e-10
  causes {
    node: "y"
    beyond_v: 0.15
    volts: 2.099
  }
  beyond_v: 2.096
  past {
    fraction: 0.03
    seconds: 6e-11
  }
}
"#,
    );
    let resistors = report_of(
        "resistor_currents",
        r#"resistors {
  item: "R1"
  over: true
}
"#,
    );
    let keys = |check: &str, report: &[u8], figures: &[(&str, f64, f64, &str)]| {
        render::counted(&reading(), check, report, Some(&figures_file(figures)))
            .unwrap_or_else(|error| panic!("{check}: {error}"))
            .keys
    };
    assert_eq!(
        keys("voltages", &voltages, &[]),
        vec!["y: overshoot".to_owned()]
    );
    let long = "x".repeat(131072);
    for why in [long.as_str(), "a\0b"] {
        let figures = [("core", 1.1, 0.05, why)];
        assert!(
            keys("voltages", &voltages, &figures).is_empty(),
            "{}",
            why.len()
        );
        assert_eq!(
            keys("resistor_currents", &resistors, &figures),
            vec!["R1".to_owned()]
        );
    }
}

/// The checks that read the pool that the in-process sweep ran, as its
/// `PoolCheck`s gave them, which most of its cases with a pool gave.
const SWEPT: &[&str] = &[
    "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
    "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
    "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
    "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
    "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
    "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
    "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
    "voltages|ledare.signoff.voltages.voltages_program|",
];

const TABLES: &[TableCase] = &[
    TableCase {
        stem: "01_test_a_sweep_file_declines_or_overrides_in_the_blocks_place",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "02_test_a_sweep_file_declines_or_overrides_in_the_blocks_place",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "03_test_electromigration_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "04_test_electromigration_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "05_test_electromigration_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "06_test_electromigration_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "07_test_electromigration_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "08_test_matching_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "09_test_matching_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "10_test_matching_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "11_test_matching_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "12_test_signoff_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "13_test_signoff_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "14_test_signoff_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "15_test_signoff_column",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "16_test_spec_errors_are_listed_below_the_table",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "17_test_table_names_the_chosen_mismatches_once",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "18_test_table_shows_worst_values_and_failures",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "19_test_table_states_the_cap_on_the_supplies_once",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "20_test_table_states_the_cap_on_the_supplies_once",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "21_test_the_legend_names_the_estimates_that_the_columns_count",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "22_test_undeclared_instances",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "23_test_undeclared_instances",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "24_test_undeclared_instances",
        pool: &[],
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "25_test_volts_column",
        pool: SWEPT,
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "26_test_volts_column",
        pool: SWEPT,
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "27_test_volts_column",
        pool: SWEPT,
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "28_test_volts_column",
        pool: SWEPT,
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "29_test_volts_column",
        pool: SWEPT,
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "30_test_volts_column",
        pool: SWEPT,
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "31_test_volts_holds_the_blocks_own_figure_for_its_transients",
        pool: SWEPT,
        figures: &[],
        layout: true,
    },
    TableCase {
        stem: "32_test_volts_holds_the_blocks_own_figure_for_its_transients",
        pool: SWEPT,
        figures: &[("core", 1.1, 0.05, "a test's")],
        layout: true,
    },
    TableCase {
        stem: "33_test_volts_holds_the_blocks_own_figure_for_its_transients",
        pool: SWEPT,
        figures: &[("core", 1.1, 0.3, "a test's")],
        layout: true,
    },
];

const COLUMNS: &[ColumnCase] = &[
    ColumnCase {
        stem: "01_test_a_variants_wires_and_cuts",
        column: "em",
        pool: &[],
        figures: &[],
        shown: "8",
    },
    ColumnCase {
        stem: "02_test_a_variants_wires_and_cuts",
        column: "em",
        pool: &[],
        figures: &[],
        shown: "-",
    },
    ColumnCase {
        stem: "03_test_a_variants_wires_and_cuts",
        column: "em",
        pool: &[],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        stem: "04_test_a_variants_wires_and_cuts",
        column: "em",
        pool: &[],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        stem: "05_test_a_check_that_fails_is_its_reports_error",
        column: "volts",
        pool: &["voltages|__main__|"],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        stem: "06_test_a_pool_that_fails_is_each_checks_error",
        column: "volts",
        pool: SWEPT,
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        stem: "07_test_a_schematic_only_sweep_simulates_the_pool_for_them",
        column: "volts",
        pool: SWEPT,
        figures: &[],
        shown: "2",
    },
    ColumnCase {
        stem: "08_test_they_read_what_the_electromigration_check_simulated",
        column: "volts",
        pool: SWEPT,
        figures: &[],
        shown: "2",
    },
    ColumnCase {
        stem: "09_test_what_keeps_the_pool_from_simulating_is_each_checks_error",
        column: "volts",
        pool: SWEPT,
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        stem: "10_test_a_schematic_only_sweep_checks_the_device_sizes",
        column: "signoff",
        pool: &[],
        figures: &[],
        shown: "2",
    },
    ColumnCase {
        stem: "11_test_a_schematic_only_sweep_checks_the_well_bias",
        column: "signoff",
        pool: &[],
        figures: &[],
        shown: "ok",
    },
    ColumnCase {
        stem: "12_test_a_schematic_only_sweep_checks_the_well_bias",
        column: "signoff",
        pool: &[],
        figures: &[],
        shown: "ok",
    },
    ColumnCase {
        stem: "13_test_the_matched_cuts_are_counted_by_device_and_cut_layer",
        column: "signoff",
        pool: &[],
        figures: &[],
        shown: "9",
    },
    ColumnCase {
        stem: "14_test_the_matched_cuts_are_counted_by_device_and_cut_layer",
        column: "signoff",
        pool: &[],
        figures: &[],
        shown: "7",
    },
    ColumnCase {
        stem: "15_test_the_matched_cuts_are_counted_by_device_and_cut_layer",
        column: "signoff",
        pool: &[],
        figures: &[],
        shown: "7",
    },
    ColumnCase {
        stem: "16_test_the_matched_cuts_are_counted_by_device_and_cut_layer",
        column: "signoff",
        pool: &[],
        figures: &[],
        shown: "5",
    },
    ColumnCase {
        stem: "17_test_what_keeps_the_checks_from_measuring_is_their_error",
        column: "signoff",
        pool: &[],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        stem: "18_test_what_keeps_the_checks_from_measuring_is_their_error",
        column: "signoff",
        pool: &[],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        stem: "19_test_symmetry_counts_rules_compared",
        column: "sym",
        pool: &[],
        figures: &[],
        shown: "-",
    },
    ColumnCase {
        stem: "20_test_symmetry_counts_rules_compared",
        column: "sym",
        pool: &[],
        figures: &[],
        shown: "-",
    },
    ColumnCase {
        stem: "21_test_symmetry_counts_rules_compared",
        column: "sym",
        pool: &[],
        figures: &[],
        shown: "ok",
    },
    ColumnCase {
        stem: "22_test_symmetry_counts_rules_compared",
        column: "sym",
        pool: &[],
        figures: &[],
        shown: "ok",
    },
    ColumnCase {
        stem: "23_test_symmetry_counts_rules_compared",
        column: "sym",
        pool: &[],
        figures: &[],
        shown: "2 short",
    },
    ColumnCase {
        stem: "24_test_symmetry_counts_rules_compared",
        column: "sym",
        pool: &[],
        figures: &[],
        shown: "1 unchecked",
    },
    ColumnCase {
        stem: "25_test_symmetry_counts_rules_compared",
        column: "sym",
        pool: &[],
        figures: &[],
        shown: "3 off, 1 short, 1 unchecked",
    },
];

const QUANTITIES: &[(f64, &str, bool, &str)] = &[
    (1.0, "", false, "1"),
    (0.0, "", false, "0"),
    (1.34e-09, "s", true, "1.34ns"),
    (3.3, "V", true, "3.3V"),
    (0.5, "mV", true, "500uV"),
    (2.5, "um^2", true, "2.5um^2"),
    (4.3015e-10, "m^2", true, "430um^2"),
    (3.5362e-09, "m^2", true, "3536um^2"),
    (2.76e-05, "V/(%/mm)", true, "27.6uV/(%/mm)"),
    (0.5, "dBm", true, "0.5dBm"),
    (0.5, "V/V", true, "0.5V/V"),
    (40.0, "dB", true, "40dB"),
    (0.3, "LSB", true, "0.3LSB"),
    (0.002, "m^(1/2)", true, "0.002m^(1/2)"),
    (1e-15, "V*qm^13", true, "1e-15V*qm^13"),
    (1e-310, "m^34", true, "1e-310m^34"),
    (1e+308, "km", true, "1e+308km"),
    (f64::NAN, "V", true, "nanV"),
    (0.025, "1", true, "0.025"),
    (0.5, "1/K", true, "0.5 1/K"),
];
