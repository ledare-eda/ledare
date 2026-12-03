// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The in-process sweep's cases of its table, its columns, its quantities
//! and its counts (ledare/sweep/sweep_test.py's `TableTest`, and the
//! columns and counts of its `ElectromigrationTest`, `PoolChecksTest` and
//! `SignoffTest`), recorded from the Python before it went
//! (proposals/bazel_sweeps.md, step 3): each record that a case rendered,
//! with the table that sweep.py's `table` wrote of it, which this crate's
//! renderer writes byte for byte; each column that a case read of a report,
//! in the table of one variant that holds it; each quantity's words; and
//! each count of a report's shortfalls by the tests' program, run as a
//! process, as sweep.py's `counted` ran it, its words where it fails. A
//! record of cells that no target declares, which only the in-process
//! sweep recorded, the renderer refuses.

use buffa::Message;
use shortfalls_rust_proto::ledare::{BlockTransientFigure, BlockTransientFigures};
use sweep_rust_proto::ledare::{SweepReport, VariantReport};

use crate::record;
use crate::render::{self, Counting, PoolCheck};
use crate::sweep_table_tests::Directory;
use crate::{ANSWERS, READING, own_runfile};

/// A record that a case rendered, the checks that read the pool and the
/// block's figures for its transients that it gave, and the table that
/// sweep.py wrote of them.
struct TableCase {
    test: &'static str,
    record: &'static str,
    pool: &'static [&'static str],
    figures: Figures,
    layout: bool,
    table: &'static str,
}

/// A report whose column a case read, in a variant of its own, and what
/// sweep.py's column showed of it.
struct ColumnCase {
    test: &'static str,
    column: &'static str,
    variant: &'static str,
    pool: &'static [&'static str],
    figures: Figures,
    shown: &'static str,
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
        let found: SweepReport = record::parsed("ledare.SweepReport", case.record, case.test)
            .unwrap_or_else(|error| panic!("{}: {error}", case.test));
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
            let refused = table.expect_err(case.test).0;
            assert!(
                refused.contains("cells that no target declares"),
                "{refused}"
            );
            continue;
        }
        assert_eq!(
            table.unwrap_or_else(|error| panic!("{}: {error}", case.test)),
            case.table,
            "{}",
            case.test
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
        let variant: VariantReport =
            record::parsed("ledare.VariantReport", case.variant, case.test)
                .unwrap_or_else(|error| panic!("{}: {error}", case.test));
        let found = SweepReport {
            variants: vec![variant],
            ..Default::default()
        };
        let table = render::table(&found, &pool(case.pool), &counting(case.figures), true)
            .unwrap_or_else(|error| panic!("{}: {error}", case.test));
        assert_eq!(
            column_of(&table, case.column),
            case.shown,
            "{}: {table}",
            case.test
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
/// may be, counts as any other.
#[test]
fn a_count_in_a_directory_of_any_name() {
    use std::os::unix::ffi::OsStrExt;
    let directory = Directory::new();
    let undecodable = directory
        .path()
        .join(std::ffi::OsStr::from_bytes(b"counts-\xff"));
    std::fs::create_dir_all(&undecodable).expect("a directory of a name of no UTF-8");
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
    rule: "dummies"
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
        vec!["M1/M2: dummies".to_owned()]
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

const TABLES: &[TableCase] = &[
    TableCase {
        test: "test_a_sweep_file_declines_or_overrides_in_the_blocks_place",
        record: r#"variants {
  name: "a"
  schematic {
    pdk: "gf180mcuD"
    chosen {
      estimate: "estimated_resistor_mismatch"
      phrase: "resistor mismatch"
      estimated: "Ledare\'s estimated"
      basis: "another PDK\'s figure"
      source: "SKY130\'s res_high_po"
      device_class: "poly_high"
      coefficient_percent_um: 3.47
      tests: "test_offset"
      declined: true
    }
  }
}
declined_estimates: "estimated_resistor_mismatch"
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
a        -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions.

On gf180mcuD, the Monte Carlo tests' samples leave `poly_high` at nominal, declining Ledare's estimated resistor mismatch, 3.47 % µm (another PDK's figure: SKY130's res_high_po): offset. The sweep's file declines it."#,
    },
    TableCase {
        test: "test_a_sweep_file_declines_or_overrides_in_the_blocks_place",
        record: r#"variants {
  name: "a"
  schematic {
    pdk: "gf180mcuD"
    chosen {
      estimate: "estimated_resistor_mismatch"
      phrase: "resistor mismatch"
      estimated: "Ledare\'s estimated"
      basis: "another PDK\'s figure"
      source: "SKY130\'s res_high_po"
      device_class: "poly_high"
      coefficient_percent_um: 3.47
      tests: "test_offset"
      declined: true
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
a        -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions.

On gf180mcuD, the Monte Carlo tests' samples leave `poly_high` at nominal, declining Ledare's estimated resistor mismatch, 3.47 % µm (another PDK's figure: SKY130's res_high_po): offset. Its exceptions file declines it."#,
    },
    TableCase {
        test: "test_electromigration_column",
        record: r#"variants {
  name: "v"
  drc {
  }
  electromigration {
    nets {
      net: "vdd"
      layers {
        layer: "m1"
        over {
          ratio: 1.5
        }
        over {
          ratio: 1.5
        }
      }
    }
    nets {
      net: "vss"
      layers {
        layer: "m1"
        over {
          ratio: 1.5
        }
      }
      layers {
        layer: "via1"
        over {
          ratio: 1.5
        }
      }
      layers {
        layer: "m2"
      }
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        0    -    -    -      3   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_electromigration_column",
        record: r#"variants {
  name: "v"
  drc {
  }
  electromigration {
    nets {
      net: "vdd"
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        0    -    -    -      ok  -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_electromigration_column",
        record: r#"variants {
  name: "v"
  drc {
  }
  electromigration {
    unchecked: "no DC state"
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        0    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_electromigration_column",
        record: r#"variants {
  name: "v"
  drc {
  }
  electromigration {
    error: "no lifetime"
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em     signoff  volts
v        -        0    -    -    -      error  -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_electromigration_column",
        record: r#"variants {
  name: "v"
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_matching_column",
        record: r#"variants {
  name: "v"
  drc {
  }
  matching {
    groups {
      name: "M1/M2"
      rules {
        rule: "distance"
        passed: true
      }
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        0    -    -    ok     -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_matching_column",
        record: r#"variants {
  name: "v"
  drc {
  }
  matching {
    groups {
      name: "C1/C2"
      unchecked: "capacitors"
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        0    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_matching_column",
        record: r#"variants {
  name: "v"
  drc {
  }
  matching {
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        0    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_matching_column",
        record: r#"variants {
  name: "v"
  drc {
  }
  matching {
    error: "fingers"
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        0    -    -    error  -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_signoff_column",
        record: r#"variants {
  name: "v"
  signoff {
    findings {
      hazard: "tap_distance"
      item: "M1"
      limit: 6.0
      ratio: 1.3
    }
    findings {
      hazard: "tap_distance"
      item: "M1"
      limit: 6.0
      ratio: 1.1
    }
    findings {
      hazard: "tap_distance"
      item: "M2"
      limit: 6.0
      ratio: 0.5
    }
    findings {
      hazard: "well_bias"
      item: "M3"
    }
    checked: "tap_distance"
    checked: "well_bias"
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   2        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_signoff_column",
        record: r#"variants {
  name: "v"
  signoff {
    findings {
      hazard: "tap_distance"
      item: "M2"
      limit: 6.0
      ratio: 0.5
    }
    checked: "tap_distance"
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   ok       -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_signoff_column",
        record: r#"variants {
  name: "v"
  signoff {
    unchecked {
      hazard: "well_bias"
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_signoff_column",
        record: r#"variants {
  name: "v"
  signoff {
    errors {
      hazard: "tap_distance"
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   error    -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_spec_errors_are_listed_below_the_table",
        record: r#"variants {
  name: "base"
  schematic {
    errors {
      test: "test_offset"
      message: "test_offset/offset is recorded in mV and in V: a label\'s measurements are in one unit at every condition, its limit\'s"
    }
    errors {
      test: "test_offset"
      message: "test_offset/offset is recorded in mV and in V: a label\'s measurements are in one unit at every condition, its limit\'s"
    }
  }
}
variants {
  name: "wide"
  schematic {
    errors {
      test: "test_offset"
      message: "test_offset/offset is recorded in mV and in V: a label\'s measurements are in one unit at every condition, its limit\'s"
    }
    errors {
      test: "test_offset"
      message: "test_offset/offset is recorded in mV and in V: a label\'s measurements are in one unit at every condition, its limit\'s"
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
base     -        -    -    -    -      -   -        -
wide     -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions.

Spec errors:
  base, schematic: test_offset: test_offset/offset is recorded in mV and in V: a label's measurements are in one unit at every condition, its limit's
  wide, schematic: test_offset: test_offset/offset is recorded in mV and in V: a label's measurements are in one unit at every condition, its limit's"#,
    },
    TableCase {
        test: "test_table_names_the_chosen_mismatches_once",
        record: r#"variants {
  name: "a"
  schematic {
    pdk: "gf180mcuD"
    chosen {
      estimate: "estimated_resistor_mismatch"
      phrase: "resistor mismatch"
      estimated: "Ledare\'s estimated"
      basis: "another PDK\'s figure"
      source: "SKY130\'s res_high_po"
      missing: "GF publishes none"
      device_class: "poly_high"
      coefficient_percent_um: 3.47
      tests: "test_offset"
    }
  }
  extracted {
    pdk: "gf180mcuD"
    chosen {
      estimate: "estimated_resistor_mismatch"
      phrase: "resistor mismatch"
      estimated: "Ledare\'s estimated"
      basis: "another PDK\'s figure"
      source: "SKY130\'s res_high_po"
      missing: "GF publishes none"
      device_class: "poly_high"
      coefficient_percent_um: 3.47
      tests: "test_offset"
    }
  }
}
variants {
  name: "b"
  schematic {
    pdk: "gf180mcuD"
    chosen {
      estimate: "estimated_resistor_mismatch"
      phrase: "resistor mismatch"
      estimated: "Ledare\'s estimated"
      basis: "another PDK\'s figure"
      source: "SKY130\'s res_high_po"
      missing: "GF publishes none"
      device_class: "poly_high"
      coefficient_percent_um: 3.47
      tests: "test_offset"
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
a        -        -    -    -    -      -   -        -
b        -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions.

On gf180mcuD, the Monte Carlo tests' samples vary `poly_high` by Ledare's estimated resistor mismatch, 3.47 % µm (another PDK's figure: SKY130's res_high_po), as GF publishes none: offset."#,
    },
    TableCase {
        test: "test_table_shows_worst_values_and_failures",
        record: r#"variants {
  name: "fast"
  schematic {
    expectations {
      test: "test_speed"
      label: "delay"
      passed: true
      worst {
        test: "test_speed"
        label: "delay"
        value: 1e-09
        unit: "s"
        quantity: true
      }
    }
  }
  width_um: 4.0
  height_um: 15.0
  drc {
    violations: 2
  }
  lvs {
    netlists_match: true
    properties_match: true
  }
  extracted {
    expectations {
      test: "test_speed"
      label: "delay"
      failures: 3
      worst {
        test: "test_speed"
        label: "delay"
        value: 2e-09
        unit: "s"
        quantity: true
      }
    }
  }
  symmetry {
    symmetric: true
    compared: 10
    mismatches {
      quantity: "capacitance between a and b"
    }
  }
  matching {
    groups {
      name: "M1/M2"
      rules {
        rule: "distance"
        passed: true
      }
      rules {
        rule: "dummies"
      }
    }
    groups {
      name: "X1:M1/M2"
      rules {
        rule: "dummies"
        inner: true
      }
      rules {
        rule: "same metal"
      }
    }
    groups {
      name: "R1/R2"
      unchecked: "resistors"
    }
  }
  electromigration {
    nets {
      net: "vdd"
      layers {
        layer: "m1"
        over {
          ratio: 1.2
        }
        over {
          ratio: 1.1
        }
      }
      layers {
        layer: "via1"
      }
    }
    nets {
      net: "vss"
      layers {
        layer: "m2"
        over {
          ratio: 2.0
        }
      }
    }
  }
}
variants {
  name: "grouped"
  schematic {
    expectations {
      test: "test_speed"
      label: "delay"
      passed: true
      worst {
        test: "test_speed"
        label: "delay"
        value: 1e-09
        unit: "s"
        quantity: true
      }
    }
  }
  width_um: 4.0
  height_um: 15.0
  drc {
  }
  lvs {
    netlists_match: true
    properties_match: true
  }
  extracted {
    expectations {
      test: "test_speed"
      label: "delay"
      passed: true
      worst {
        test: "test_speed"
        label: "delay"
        value: 1e-09
        unit: "s"
        quantity: true
      }
    }
  }
  symmetry {
    groups {
      group: "M1/M2"
      level: "moderate"
      rules {
        rule: "same drops"
        compared: 2
        shortfalls {
          net: "vss"
        }
      }
    }
  }
  electromigration {
    nets {
      net: "vdd"
      layers {
        layer: "m1"
      }
    }
  }
}
variants {
  name: "broken"
  error: "ValueError: no"
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm   DRC  LVS  sym      match  em  signoff  volts  delay
fast     4.0x15.0  2    ok   1 off    2      2   -        -      1ns / 2ns!3
grouped  4.0x15.0  0    ok   1 short  -      ok  -        -      1ns / 1ns
broken   error: ValueError: no

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_table_states_the_cap_on_the_supplies_once",
        record: r#"variants {
  name: "a"
  schematic {
    pdk: "sky130A"
    supply_cap {
      device_class: "core"
      nominal: 1.8
      highest: 1.95
      scale: 1.0833333333333333
      kind: MODEL_VALIDITY
      source: "the models"
      capped {
        test: "test_speed"
        stated: 1.1
      }
    }
  }
  extracted {
    pdk: "sky130A"
    supply_cap {
      device_class: "core"
      nominal: 1.8
      highest: 1.95
      scale: 1.0833333333333333
      kind: MODEL_VALIDITY
      source: "the models"
      capped {
        test: "test_speed"
        stated: 1.1
      }
    }
  }
}
variants {
  name: "b"
  schematic {
    pdk: "sky130A"
    supply_cap {
      device_class: "core"
      nominal: 1.8
      highest: 1.95
      scale: 1.0833333333333333
      kind: MODEL_VALIDITY
      source: "the models"
      capped {
        test: "test_speed"
        stated: 1.1
      }
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
a        -        -    -    -    -      -   -        -
b        -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions.

On sky130A, a supply above 1.95 V, 1.083 of the core devices' nominal 1.8 V, is capped there, the highest that sky130A's voltage figures allow them, where its models of them are valid (the models): speed states 1.1 of nominal."#,
    },
    TableCase {
        test: "test_table_states_the_cap_on_the_supplies_once",
        record: r#"variants {
  name: "a"
  schematic {
    pdk: "sky130A"
    supply_cap {
      device_class: "core"
      nominal: 1.8
      highest: 1.95
      scale: 1.0833333333333333
      kind: MODEL_VALIDITY
      source: "the models"
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
a        -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_the_legend_names_the_estimates_that_the_columns_count",
        record: r#"variants {
  name: "a"
  matching {
    estimated {
      estimate: "estimated_matched_sizes"
      phrase: "matched sizes"
      firmness: "Ledare\'s rough estimate"
      basis: "another PDK\'s rule"
    }
  }
  signoff {
    estimated {
      estimate: "estimated_well_bias"
      phrase: "well bias"
      firmness: "Ledare\'s rough estimate"
      basis: "another PDK\'s rule"
      source: "GF180MCU\'s LU.9 and LU.10"
      missing: "SkyWater\'s latch-up rules are under NDA"
      held: 4
    }
  }
  voltages {
    estimated {
      estimate: "estimated_gate_body_voltage"
      phrase: "gate-to-body voltage"
      firmness: "Ledare\'s rough estimate"
      basis: "another PDK\'s rule"
      source: "GF180MCU\'s gate maximum to any node"
      missing: "SkyWater\'s ranges give none"
      held: 2
    }
    estimated {
      estimate: "estimated_gate_body_voltage"
      phrase: "gate-to-body voltage"
      firmness: "Ledare\'s rough estimate"
      basis: "another PDK\'s rule"
      source: "GF180MCU\'s gate maximum to any node"
      missing: "SkyWater\'s ranges give none"
      held: 2
    }
  }
  hot_carriers {
    estimated {
      estimate: "estimated_hot_carriers"
      phrase: "hot carriers\' high V_DS"
      firmness: "Ledare\'s rough estimate"
      basis: "a rule of thumb"
      source: "half of the class\'s most |V_DS|"
      missing: "GF180MCU\'s 14.1.4.1 a gives no V_DS"
      held: 3
    }
  }
}
variants {
  name: "b"
  matching {
    estimated {
      estimate: "estimated_matched_sizes"
      phrase: "matched sizes"
      firmness: "Ledare\'s rough estimate"
      basis: "another PDK\'s rule"
    }
  }
  signoff {
    estimated {
      estimate: "estimated_well_bias"
      phrase: "well bias"
      firmness: "Ledare\'s rough estimate"
      basis: "another PDK\'s rule"
      source: "GF180MCU\'s LU.9 and LU.10"
      missing: "SkyWater\'s latch-up rules are under NDA"
      held: 4
    }
  }
  voltages {
    estimated {
      estimate: "estimated_gate_body_voltage"
      phrase: "gate-to-body voltage"
      firmness: "Ledare\'s rough estimate"
      basis: "another PDK\'s rule"
      source: "GF180MCU\'s gate maximum to any node"
      missing: "SkyWater\'s ranges give none"
      held: 2
    }
    estimated {
      estimate: "estimated_gate_body_voltage"
      phrase: "gate-to-body voltage"
      firmness: "Ledare\'s rough estimate"
      basis: "another PDK\'s rule"
      source: "GF180MCU\'s gate maximum to any node"
      missing: "SkyWater\'s ranges give none"
      held: 2
    }
  }
  hot_carriers {
    estimated {
      estimate: "estimated_hot_carriers"
      phrase: "hot carriers\' high V_DS"
      firmness: "Ledare\'s rough estimate"
      basis: "a rule of thumb"
      source: "half of the class\'s most |V_DS|"
      missing: "GF180MCU\'s 14.1.4.1 a gives no V_DS"
      held: 3
    }
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
a        -        -    -    -    -      -   -        -
b        -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions.

The `signoff` column counts shortfalls against Ledare's rough estimate of the well bias (another PDK's rule: GF180MCU's LU.9 and LU.10), as SkyWater's latch-up rules are under NDA.

The `volts` column counts shortfalls against Ledare's rough estimate of the gate-to-body voltage (another PDK's rule: GF180MCU's gate maximum to any node), as SkyWater's ranges give none.

The `volts` column counts shortfalls against Ledare's rough estimate of the hot carriers' high V_DS (a rule of thumb: half of the class's most |V_DS|), as GF180MCU's 14.1.4.1 a gives no V_DS."#,
    },
    TableCase {
        test: "test_undeclared_instances",
        record: r#"variants {
  name: "base"
}
variants {
  name: "wide"
  undeclared {
    instance: "X2"
    more_instances: 1
    generator: "blocks.inverter.inverter:inverter"
    child: "second"
    target: "//blocks/buffer:inverter_x3"
    differences: "wn.um: 3.0, not 2.52"
    differences: "l.um: 0.3, not 0.15"
  }
  undeclared {
    instance: "bench test_delay/0/delays/0/0: XL"
    generator: "blocks.load.load:load"
    target: "//blocks/load"
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts  undeclared
base     -        -    -    -    -      -   -        -      -
wide     -        -    -    -    -      -   -        -      2

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions.

Undeclared: cells that no target declares, which the block's children test would fail for. To adopt a variant that places one, make it a target first: a child's module at other parameters as a ledare_variant of the child, which the block names in children, and another block's module that is no child by naming its target in children (sweeps.md, "Children"):
  wide: X2: made by blocks.inverter.inverter:inverter at parameters that are no child's: they differ from second (//blocks/buffer:inverter_x3)'s in wn.um: 3.0, not 2.52; l.um: 0.3, not 0.15 (and 1 more instance)
  wide: bench test_delay/0/delays/0/0: XL: made by blocks.load.load:load, the code of //blocks/load, which is no child: name its target in children"#,
    },
    TableCase {
        test: "test_undeclared_instances",
        record: r#"variants {
  name: "base"
  undeclared_error: "Traceback\nValueError: no load"
}
variants {
  name: "wide"
  undeclared {
    instance: "X2"
    more_instances: 1
    generator: "blocks.inverter.inverter:inverter"
    child: "second"
    target: "//blocks/buffer:inverter_x3"
    differences: "wn.um: 3.0, not 2.52"
    differences: "l.um: 0.3, not 0.15"
  }
  undeclared {
    instance: "bench test_delay/0/delays/0/0: XL"
    generator: "blocks.load.load:load"
    target: "//blocks/load"
  }
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts  undeclared
base     -        -    -    -    -      -   -        -      error
wide     -        -    -    -    -      -   -        -      2

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions.

Undeclared: cells that no target declares, which the block's children test would fail for. To adopt a variant that places one, make it a target first: a child's module at other parameters as a ledare_variant of the child, which the block names in children, and another block's module that is no child by naming its target in children (sweeps.md, "Children"):
  wide: X2: made by blocks.inverter.inverter:inverter at parameters that are no child's: they differ from second (//blocks/buffer:inverter_x3)'s in wn.um: 3.0, not 2.52; l.um: 0.3, not 0.15 (and 1 more instance)
  wide: bench test_delay/0/delays/0/0: XL: made by blocks.load.load:load, the code of //blocks/load, which is no child: name its target in children
  base: couldn't be found: ValueError: no load"#,
    },
    TableCase {
        test: "test_undeclared_instances",
        record: r#"variants {
  name: "base"
}
variants {
  name: "wide"
}
"#,
        pool: &[],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
base     -        -    -    -    -      -   -        -
wide     -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_volts_column",
        record: r#"variants {
  name: "v"
  voltages {
    supply_v: 1.9
    transients {
      item: "M1: V_GS"
      quantity: "V_GS"
      volts: 2.0
      state: "cycling"
      condition: "ss"
      limit_v: 1.95
      ratio: 1.0256410256410258
      over: true
      time_s: 1e-09
      causes {
        node: "y"
        beyond_v: 0.2
        volts: 2.0
      }
    }
    transients {
      item: "M1: V_GD"
      quantity: "V_GD"
      volts: 2.0
      state: "cycling"
      condition: "ss"
      limit_v: 1.95
      ratio: 1.0256410256410258
      over: true
      time_s: 1e-09
      causes {
        node: "y"
        beyond_v: 0.2
        volts: 2.0
      }
    }
    transients {
      item: "M2: V_DS"
      quantity: "V_DS"
      volts: 2.0
      state: "cycling"
      condition: "ss"
      limit_v: 1.95
      ratio: 1.0256410256410258
      over: true
      time_s: 1e-09
    }
  }
  resistor_currents {
    resistors {
      item: "R1"
      over: true
    }
    resistors {
      item: "R2"
    }
  }
  high_voltage_wells {
    unchecked: "the PDK answers it unchecked"
  }
  preferred_resistor_currents {
    resistors {
      item: "R1"
      over: true
    }
    resistors {
      item: "R2"
      over: true
    }
    guideline: true
  }
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        5

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_volts_column",
        record: r#"variants {
  name: "v"
  voltages {
    cell: "c"
  }
  resistor_currents {
    cell: "c"
  }
  high_voltage_wells {
    unchecked: "the PDK answers it unchecked"
  }
  preferred_resistor_currents {
    resistors {
      item: "R1"
      over: true
    }
    resistors {
      item: "R2"
      over: true
    }
    guideline: true
  }
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        2

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_volts_column",
        record: r#"variants {
  name: "v"
  voltages {
    cell: "c"
  }
  resistor_currents {
    cell: "c"
  }
  high_voltage_wells {
    unchecked: "the PDK answers it unchecked"
  }
  preferred_resistor_currents {
    cell: "c"
  }
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        ok

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_volts_column",
        record: r#"variants {
  name: "v"
  voltages {
    cell: "c"
    unchecked: "its spec declares no DC state and no activity"
  }
  resistor_currents {
    cell: "c"
    unchecked: "its spec declares no DC state and no activity"
  }
  high_voltage_wells {
    unchecked: "the PDK answers it unchecked"
  }
  preferred_resistor_currents {
    cell: "c"
    unchecked: "its spec declares no DC state and no activity"
  }
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_volts_column",
        record: r#"variants {
  name: "v"
  voltages {
    cell: "c"
    unchecked: "its spec declares no DC state and no activity"
  }
  resistor_currents {
    cell: "c"
    unchecked: "its spec declares no DC state and no activity"
    error: "a use without a lifetime"
  }
  high_voltage_wells {
    unchecked: "the PDK answers it unchecked"
  }
  preferred_resistor_currents {
    cell: "c"
    unchecked: "its spec declares no DC state and no activity"
  }
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        error

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_volts_column",
        record: r#"variants {
  name: "v"
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        -

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_volts_holds_the_blocks_own_figure_for_its_transients",
        record: r#"variants {
  name: "v"
  voltages {
    supply_v: 1.9
    transients {
      item: "M1: V_GS"
      device_class: "core"
      quantity: "V_GS"
      volts: 2.0
      state: "cycling"
      condition: "ss"
      limit_v: 1.95
      ratio: 1.0256410256410258
      over: true
      time_s: 1e-09
      causes {
        node: "x"
        beyond_v: 0.2
        volts: 2.0
      }
      beyond_v: 1.996
      past {
        fraction: 0.02
        seconds: 4.0000000000000004e-11
      }
    }
    transients {
      item: "M2: V_DS"
      device_class: "core"
      quantity: "V_DS"
      volts: 2.0
      state: "cycling"
      condition: "ss"
      limit_v: 1.95
      ratio: 1.0256410256410258
      over: true
      time_s: 1e-09
      causes {
        node: "y"
        beyond_v: 0.2
        volts: 2.0
      }
      beyond_v: 1.996
      past {
        fraction: 0.2
        seconds: 4.0000000000000007e-10
      }
    }
  }
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        2

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_volts_holds_the_blocks_own_figure_for_its_transients",
        record: r#"variants {
  name: "v"
  voltages {
    supply_v: 1.9
    transients {
      item: "M1: V_GS"
      device_class: "core"
      quantity: "V_GS"
      volts: 2.0
      state: "cycling"
      condition: "ss"
      limit_v: 1.95
      ratio: 1.0256410256410258
      over: true
      time_s: 1e-09
      causes {
        node: "x"
        beyond_v: 0.2
        volts: 2.0
      }
      beyond_v: 1.996
      past {
        fraction: 0.02
        seconds: 4.0000000000000004e-11
      }
    }
    transients {
      item: "M2: V_DS"
      device_class: "core"
      quantity: "V_DS"
      volts: 2.0
      state: "cycling"
      condition: "ss"
      limit_v: 1.95
      ratio: 1.0256410256410258
      over: true
      time_s: 1e-09
      causes {
        node: "y"
        beyond_v: 0.2
        volts: 2.0
      }
      beyond_v: 1.996
      past {
        fraction: 0.2
        seconds: 4.0000000000000007e-10
      }
    }
  }
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[("core", 1.1, 0.05, "a test's")],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        1

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
    TableCase {
        test: "test_volts_holds_the_blocks_own_figure_for_its_transients",
        record: r#"variants {
  name: "v"
  voltages {
    supply_v: 1.9
    transients {
      item: "M1: V_GS"
      device_class: "core"
      quantity: "V_GS"
      volts: 2.0
      state: "cycling"
      condition: "ss"
      limit_v: 1.95
      ratio: 1.0256410256410258
      over: true
      time_s: 1e-09
      causes {
        node: "x"
        beyond_v: 0.2
        volts: 2.0
      }
      beyond_v: 1.996
      past {
        fraction: 0.02
        seconds: 4.0000000000000004e-11
      }
    }
    transients {
      item: "M2: V_DS"
      device_class: "core"
      quantity: "V_DS"
      volts: 2.0
      state: "cycling"
      condition: "ss"
      limit_v: 1.95
      ratio: 1.0256410256410258
      over: true
      time_s: 1e-09
      causes {
        node: "y"
        beyond_v: 0.2
        volts: 2.0
      }
      beyond_v: 1.996
      past {
        fraction: 0.2
        seconds: 4.0000000000000007e-10
      }
    }
  }
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[("core", 1.1, 0.3, "a test's")],
        layout: true,
        table: r#"variant  size µm  DRC  LVS  sym  match  em  signoff  volts
v        -        -    -    -    -      -   -        ok

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions."#,
    },
];

const COLUMNS: &[ColumnCase] = &[
    ColumnCase {
        test: "test_a_variants_wires_and_cuts",
        column: "em",
        variant: r#"name: "v"
electromigration {
cell: "inverter_2edc2e07017b"
pdk: "gf180mcuD"
temperature_c: 125.0
limits_c: 125.0
conditions: "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
states: "midway"
nets {
  net: "vdd"
  amperes: 0.0003509829547467118
  layers {
    layer: "m1"
    worst {
      value_ma: 1.526012403601549
      limit_ma: 0.67
      ratio: 2.27763045313664
      width_um: 0.23
      x_um: -0.4
      y_um: 8.685
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its middle"
      shapes: "(-0.53, 5.055)-(-0.27, 8.685) um"
      shapes: "(-0.515, 8.455)-(-0.285, 9.48) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.526012403601549
      limit_ma: 0.67
      ratio: 2.27763045313664
      width_um: 0.23
      x_um: -0.4
      y_um: 8.685
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its middle"
      shapes: "(-0.53, 5.055)-(-0.27, 8.685) um"
      shapes: "(-0.515, 8.455)-(-0.285, 9.48) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 0.7976885335155066
      limit_ma: 0.67
      ratio: 1.190579900769413
      width_um: 0.44
      x_um: -0.535
      y_um: 9.41
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its middle"
      shapes: "(-0.58, 9.25)-(0.58, 9.63) um"
      shapes: "(-0.915, 9.25)-(-0.2, 9.63) um"
      shapes: "(-0.925, 9.25)-(-0.525, 9.63) um"
      shapes: "(-0.915, 9.19)-(-0.535, 9.69) um"
      shapes: "(-0.535, 9.19)-(-0.515, 9.48) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "m2"
    worst {
      value_ma: 1.3989705451425864e-14
      limit_ma: 0.67
      ratio: 2.0880157390187856e-14
      width_um: 0.31
      x_um: -0.855
      y_um: 9.44
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its middle"
      shapes: "(-0.985, 9.3)-(-0.465, 9.58) um"
      shapes: "(-0.985, 9.285)-(-0.465, 9.3) um"
      shapes: "(-0.985, 9.58)-(-0.465, 9.595) um"
      condition: "tt, 125 °C, vdd 2.97 V"
      figure: "average"
      judged_value_ma: 3.3575293083422076e-13
      judged_limit_ma: 0.67
      judged_ratio: 5.011237773645086e-13
    }
  }
  layers {
    layer: "m3"
    worst {
      value_ma: 1.1322030798291731
      limit_ma: 0.67
      ratio: 1.6898553430286165
      width_um: 0.31
      x_um: -0.725
      y_um: 0.11676470588235292
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its lower end"
      shapes: "(-0.865, -0.16)-(-0.585, 9.78) um"
      shapes: "(-0.88, -0.16)-(-0.865, 9.78) um"
      shapes: "(-0.585, -0.16)-(-0.57, 9.78) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.1322030798291731
      limit_ma: 0.67
      ratio: 1.6898553430286165
      width_um: 0.31
      x_um: -0.725
      y_um: 0.11676470588235292
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its lower end"
      shapes: "(-0.865, -0.16)-(-0.585, 9.78) um"
      shapes: "(-0.88, -0.16)-(-0.865, 9.78) um"
      shapes: "(-0.585, -0.16)-(-0.57, 9.78) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "contact"
    worst {
      value_ma: 0.04387285660344207
      limit_ma: 0.18
      ratio: 0.24373809224134482
      cuts: 1
      below: "diff"
      x_um: -0.4
      y_um: 5.225
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via1"
    worst {
      value_ma: 0.3509829547471701
      limit_ma: 0.18
      ratio: 1.949905304150945
      cuts: 1
      below: "m1"
      x_um: -0.725
      y_um: 9.44
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 0.3509829547471701
      limit_ma: 0.18
      ratio: 1.949905304150945
      cuts: 1
      below: "m1"
      x_um: -0.725
      y_um: 9.44
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via2"
    worst {
      value_ma: 0.3509829547470928
      limit_ma: 0.18
      ratio: 1.9499053041505157
      cuts: 1
      below: "m2"
      x_um: -0.725
      y_um: 9.44
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 0.3509829547470928
      limit_ma: 0.18
      ratio: 1.9499053041505157
      cuts: 1
      below: "m2"
      x_um: -0.725
      y_um: 9.44
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (-0.865, -0.16)-(-0.585, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
}
nets {
  net: "vss"
  amperes: 0.00035098295475618466
  layers {
    layer: "m1"
    worst {
      value_ma: 1.376403739964886
      limit_ma: 0.67
      ratio: 2.0543339402460985
      width_um: 0.255
      x_um: -0.3975
      y_um: 0.37
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(-0.58, -0.01)-(0.58, 0.37) um"
      shapes: "(-0.515, 0.14)-(-0.285, 1.105) um"
      shapes: "(-0.525, 0.14)-(-0.515, 1.105) um"
      shapes: "(-0.285, 0.14)-(-0.27, 1.105) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.376403739964886
      limit_ma: 0.67
      ratio: 2.0543339402460985
      width_um: 0.255
      x_um: -0.3975
      y_um: 0.37
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(-0.58, -0.01)-(0.58, 0.37) um"
      shapes: "(-0.515, 0.14)-(-0.285, 1.105) um"
      shapes: "(-0.525, 0.14)-(-0.515, 1.105) um"
      shapes: "(-0.285, 0.14)-(-0.27, 1.105) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 0.9236393532189935
      limit_ma: 0.67
      ratio: 1.3785661988343185
      width_um: 0.38
      x_um: -0.125
      y_um: 0.18
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(-0.58, -0.01)-(0.58, 0.37) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
      judged_value_ma: 0.9236393546201616
      judged_limit_ma: 0.67
      judged_ratio: 1.378566200925614
    }
  }
  layers {
    layer: "m2"
    worst {
      value_ma: 0.0025987089274894337
      limit_ma: 0.67
      ratio: 0.003878670041029005
      width_um: 0.55
      x_um: 0.95
      y_um: 0.18
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(0.63, 0.04)-(1.53, 0.32) um"
      shapes: "(0.63, 0.025)-(1.53, 0.04) um"
      shapes: "(0.63, 0.32)-(1.53, 0.335) um"
      shapes: "(0.62, 0.025)-(1.02, 0.335) um"
      shapes: "(0.62, 0.025)-(1.02, 0.335) um"
      shapes: "(0.63, -0.095)-(1.01, 0.455) um"
      shapes: "(0.63, -0.095)-(1.01, 0.455) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "m3"
    worst {
      value_ma: 1.1322030798574632
      limit_ma: 0.67
      ratio: 1.6898553430708405
      width_um: 0.31
      x_um: 1.08
      y_um: 0.49
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(0.94, -0.16)-(1.22, 9.78) um"
      shapes: "(0.925, -0.16)-(0.94, 9.78) um"
      shapes: "(1.22, -0.16)-(1.235, 9.78) um"
      shapes: "(0.63, -0.13)-(1.01, 0.49) um"
      shapes: "(1.15, -0.13)-(1.53, 0.49) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.1322030798574632
      limit_ma: 0.67
      ratio: 1.6898553430708405
      width_um: 0.31
      x_um: 1.08
      y_um: 0.49
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(0.94, -0.16)-(1.22, 9.78) um"
      shapes: "(0.925, -0.16)-(0.94, 9.78) um"
      shapes: "(1.22, -0.16)-(1.235, 9.78) um"
      shapes: "(0.63, -0.13)-(1.01, 0.49) um"
      shapes: "(1.15, -0.13)-(1.53, 0.49) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "contact"
    worst {
      value_ma: 0.08774573842285527
      limit_ma: 0.18
      ratio: 0.48747632457141815
      cuts: 1
      below: "diff"
      x_um: -0.4
      y_um: 2.455
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via1"
    worst {
      value_ma: 0.1769350503201945
      limit_ma: 0.18
      ratio: 0.9829725017788583
      cuts: 1
      below: "m1"
      x_um: 0.82
      y_um: 0.18
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via2"
    worst {
      value_ma: 0.17550576040998267
      limit_ma: 0.18
      ratio: 0.9750320022776815
      cuts: 1
      below: "m2"
      x_um: 0.82
      y_um: 0.18
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
}
nets {
  net: "y"
  amperes: 0.0003509829547561847
  layers {
    layer: "m1"
    worst {
      value_ma: 1.0124508309998503
      limit_ma: 0.67
      ratio: 1.5111206432833586
      width_um: 0.26
      x_um: 0.4
      y_um: 5.86
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.27, 5.055)-(0.53, 8.685) um"
      shapes: "(0.27, 5.02)-(0.53, 5.92) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.0124508309998503
      limit_ma: 0.67
      ratio: 1.5111206432833586
      width_um: 0.26
      x_um: 0.4
      y_um: 5.86
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.27, 5.055)-(0.53, 8.685) um"
      shapes: "(0.27, 5.02)-(0.53, 5.92) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 0.6749672206830034
      limit_ma: 0.67
      ratio: 1.0074137622134378
      width_um: 0.26
      x_um: 0.4
      y_um: 1.625
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.27, 0.875)-(0.53, 2.625) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "m2"
    worst {
      value_ma: 0.008412074899200083
      limit_ma: 0.67
      ratio: 0.012555335670447884
      width_um: 0.4
      x_um: 0.4
      y_um: 5.34
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.21, 5.07)-(0.59, 5.87) um"
      shapes: "(0.21, 5.07)-(0.59, 5.87) um"
      shapes: "(0.2, 5.065)-(0.6, 5.41) um"
      shapes: "(0.2, 5.065)-(0.6, 5.41) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "m3"
    worst {
      value_ma: 1.1322030798557
      limit_ma: 0.67
      ratio: 1.6898553430682086
      width_um: 0.31
      x_um: 0.4
      y_um: 2.54
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.26, 2.01)-(0.54, 9.78) um"
      shapes: "(0.26, 1.7)-(0.54, 2.6) um"
      shapes: "(0.245, 1.7)-(0.26, 2.6) um"
      shapes: "(0.54, 1.7)-(0.555, 2.6) um"
      shapes: "(0.245, 2.01)-(0.26, 9.78) um"
      shapes: "(0.54, 2.01)-(0.555, 9.78) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.1322030798557
      limit_ma: 0.67
      ratio: 1.6898553430682086
      width_um: 0.31
      x_um: 0.4
      y_um: 2.54
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.26, 2.01)-(0.54, 9.78) um"
      shapes: "(0.26, 1.7)-(0.54, 2.6) um"
      shapes: "(0.245, 1.7)-(0.26, 2.6) um"
      shapes: "(0.54, 1.7)-(0.555, 2.6) um"
      shapes: "(0.245, 2.01)-(0.26, 9.78) um"
      shapes: "(0.54, 2.01)-(0.555, 9.78) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "contact"
    worst {
      value_ma: 0.08774573868910399
      limit_ma: 0.18
      ratio: 0.4874763260505777
      cuts: 1
      below: "diff"
      x_um: 0.4
      y_um: 2.455
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via1"
    worst {
      value_ma: 0.17657466766470034
      limit_ma: 0.18
      ratio: 0.9809703759150019
      cuts: 1
      below: "m1"
      x_um: 0.4
      y_um: 5.73
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via2"
    worst {
      value_ma: 0.17777311704198767
      limit_ma: 0.18
      ratio: 0.9876284280110427
      cuts: 1
      below: "m2"
      x_um: 0.4
      y_um: 5.21
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
}
no_activity: "the inverter held midway, biased at DC"
declared: "the DC state midway"
}
"#,
        pool: &[],
        figures: &[],
        shown: "8",
    },
    ColumnCase {
        test: "test_a_variants_wires_and_cuts",
        column: "em",
        variant: r#"name: "v"
electromigration {
cell: "inverter_2edc2e07017b"
pdk: "gf180mcuD"
unchecked: "its spec declares no DC state and no activity: CMOS logic: no current at rest but leakage; a fixture whose input nothing drives"
no_operating_point: "CMOS logic: no current at rest but leakage"
no_activity: "a fixture whose input nothing drives"
}
"#,
        pool: &[],
        figures: &[],
        shown: "-",
    },
    ColumnCase {
        test: "test_a_variants_wires_and_cuts",
        column: "em",
        variant: r#"name: "v"
electromigration {
cell: "inverter_2edc2e07017b"
pdk: "gf180mcuD"
error: "//t:inverter on gf180mcuD: its requirements don\'t set lifetime, the junction temperature at which its use\'s chip runs for its lifetime and the supplies that it runs at, which the electromigration and voltage checks need"
no_activity: "the inverter held midway, biased at DC"
declared: "the DC state midway"
}
"#,
        pool: &[],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        test: "test_a_variants_wires_and_cuts",
        column: "em",
        variant: r#"name: "v"
electromigration {
cell: "inverter_2edc2e07017b"
pdk: "gf180mcuD"
temperature_c: 125.0
limits_c: 125.0
conditions: "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
states: "midway"
nets {
  net: "vdd"
  amperes: 0.0003509829547467118
  layers {
    layer: "m1"
    worst {
      value_ma: 1.1811926851668157
      limit_ma: 0.67
      ratio: 1.7629741569653965
      width_um: 0.26
      x_um: -0.4
      y_um: 5.335
      state: "midway"
      resistances: "typical"
      exit: "no pin, so what enters it leaves through its other terminals"
      shapes: "(-0.53, 5.055)-(-0.27, 8.685) um"
      shapes: "(-0.53, 5.045)-(-0.27, 5.405) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.1811926851668157
      limit_ma: 0.67
      ratio: 1.7629741569653965
      width_um: 0.26
      x_um: -0.4
      y_um: 5.335
      state: "midway"
      resistances: "typical"
      exit: "no pin, so what enters it leaves through its other terminals"
      shapes: "(-0.53, 5.055)-(-0.27, 8.685) um"
      shapes: "(-0.53, 5.045)-(-0.27, 5.405) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "m2"
    worst {
      value_ma: 5.595882180570346e-15
      limit_ma: 0.67
      ratio: 8.352062956075142e-15
      width_um: 0.31
      x_um: -0.855
      y_um: 9.44
      state: "midway"
      resistances: "typical"
      exit: "no pin, so what enters it leaves through its other terminals"
      shapes: "(-0.985, 9.3)-(-0.465, 9.58) um"
      shapes: "(-0.985, 9.285)-(-0.465, 9.3) um"
      shapes: "(-0.985, 9.58)-(-0.465, 9.595) um"
      condition: "tt, 125 °C, vdd 2.97 V"
      figure: "average"
      judged_value_ma: 3.469446951953614e-13
      judged_limit_ma: 0.67
      judged_ratio: 5.178279032766588e-13
    }
  }
  layers {
    layer: "m3"
    worst {
      value_ma: 3.5601970734332864e-14
      limit_ma: 0.67
      ratio: 5.3137269752735614e-14
      width_um: 9.94
      x_um: -0.865
      y_um: 4.81
      state: "midway"
      resistances: "typical"
      exit: "no pin, so what enters it leaves through its other terminals"
      shapes: "(-0.865, -0.16)-(-0.585, 9.78) um"
      shapes: "(-0.865, 9.25)-(-0.585, 9.63) um"
      shapes: "(-0.88, -0.16)-(-0.865, 9.78) um"
      shapes: "(-0.88, 9.25)-(-0.865, 9.63) um"
      condition: "tt, 125 °C, vdd 2.97 V"
      figure: "average"
      judged_value_ma: 1.3351774882840846e-11
      judged_limit_ma: 0.67
      judged_ratio: 1.992802221319529e-11
    }
  }
  layers {
    layer: "contact"
    worst {
      value_ma: 0.3071100981432999
      limit_ma: 0.18
      ratio: 1.706167211907222
      cuts: 1
      below: "diff"
      x_um: -0.4
      y_um: 5.225
      state: "midway"
      resistances: "typical"
      exit: "no pin, so what enters it leaves through its other terminals"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 0.3071100981432999
      limit_ma: 0.18
      ratio: 1.706167211907222
      cuts: 1
      below: "diff"
      x_um: -0.4
      y_um: 5.225
      state: "midway"
      resistances: "typical"
      exit: "no pin, so what enters it leaves through its other terminals"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via1"
    worst {
      value_ma: 2.5722696542218593e-14
      limit_ma: 0.18
      ratio: 1.4290386967899218e-13
      cuts: 1
      below: "m1"
      x_um: -0.725
      y_um: 9.44
      state: "midway"
      resistances: "typical"
      exit: "no pin, so what enters it leaves through its other terminals"
      condition: "tt, 125 °C, vdd 2.97 V"
      figure: "average"
      judged_value_ma: 3.915325095388278e-12
      judged_limit_ma: 0.18
      judged_ratio: 2.1751806085490433e-11
    }
  }
  layers {
    layer: "via2"
    worst {
      value_ma: 4.7271214720367993e-14
      limit_ma: 0.18
      ratio: 2.626178595576e-13
      cuts: 1
      below: "m2"
      x_um: -0.725
      y_um: 9.44
      state: "midway"
      resistances: "typical"
      exit: "no pin, so what enters it leaves through its other terminals"
      condition: "tt, 125 °C, vdd 2.97 V"
      figure: "average"
      judged_value_ma: 3.712308238590367e-12
      judged_limit_ma: 0.18
      judged_ratio: 2.0623934658835375e-11
    }
  }
}
nets {
  net: "vss"
  amperes: 0.00035098295475618466
  layers {
    layer: "m1"
    worst {
      value_ma: 1.376403739964886
      limit_ma: 0.67
      ratio: 2.0543339402460985
      width_um: 0.255
      x_um: -0.3975
      y_um: 0.37
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(-0.58, -0.01)-(0.58, 0.37) um"
      shapes: "(-0.515, 0.14)-(-0.285, 1.105) um"
      shapes: "(-0.525, 0.14)-(-0.515, 1.105) um"
      shapes: "(-0.285, 0.14)-(-0.27, 1.105) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.376403739964886
      limit_ma: 0.67
      ratio: 2.0543339402460985
      width_um: 0.255
      x_um: -0.3975
      y_um: 0.37
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(-0.58, -0.01)-(0.58, 0.37) um"
      shapes: "(-0.515, 0.14)-(-0.285, 1.105) um"
      shapes: "(-0.525, 0.14)-(-0.515, 1.105) um"
      shapes: "(-0.285, 0.14)-(-0.27, 1.105) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 0.9236393532189935
      limit_ma: 0.67
      ratio: 1.3785661988343185
      width_um: 0.38
      x_um: -0.125
      y_um: 0.18
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(-0.58, -0.01)-(0.58, 0.37) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
      judged_value_ma: 0.9236393546201616
      judged_limit_ma: 0.67
      judged_ratio: 1.378566200925614
    }
  }
  layers {
    layer: "m2"
    worst {
      value_ma: 0.0025987089274894337
      limit_ma: 0.67
      ratio: 0.003878670041029005
      width_um: 0.55
      x_um: 0.95
      y_um: 0.18
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(0.63, 0.04)-(1.53, 0.32) um"
      shapes: "(0.63, 0.025)-(1.53, 0.04) um"
      shapes: "(0.63, 0.32)-(1.53, 0.335) um"
      shapes: "(0.62, 0.025)-(1.02, 0.335) um"
      shapes: "(0.62, 0.025)-(1.02, 0.335) um"
      shapes: "(0.63, -0.095)-(1.01, 0.455) um"
      shapes: "(0.63, -0.095)-(1.01, 0.455) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "m3"
    worst {
      value_ma: 1.1322030798574632
      limit_ma: 0.67
      ratio: 1.6898553430708405
      width_um: 0.31
      x_um: 1.08
      y_um: 0.49
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(0.94, -0.16)-(1.22, 9.78) um"
      shapes: "(0.925, -0.16)-(0.94, 9.78) um"
      shapes: "(1.22, -0.16)-(1.235, 9.78) um"
      shapes: "(0.63, -0.13)-(1.01, 0.49) um"
      shapes: "(1.15, -0.13)-(1.53, 0.49) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.1322030798574632
      limit_ma: 0.67
      ratio: 1.6898553430708405
      width_um: 0.31
      x_um: 1.08
      y_um: 0.49
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      shapes: "(0.94, -0.16)-(1.22, 9.78) um"
      shapes: "(0.925, -0.16)-(0.94, 9.78) um"
      shapes: "(1.22, -0.16)-(1.235, 9.78) um"
      shapes: "(0.63, -0.13)-(1.01, 0.49) um"
      shapes: "(1.15, -0.13)-(1.53, 0.49) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "contact"
    worst {
      value_ma: 0.08774573842285527
      limit_ma: 0.18
      ratio: 0.48747632457141815
      cuts: 1
      below: "diff"
      x_um: -0.4
      y_um: 2.455
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via1"
    worst {
      value_ma: 0.1769350503201945
      limit_ma: 0.18
      ratio: 0.9829725017788583
      cuts: 1
      below: "m1"
      x_um: 0.82
      y_um: 0.18
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via2"
    worst {
      value_ma: 0.17550576040998267
      limit_ma: 0.18
      ratio: 0.9750320022776815
      cuts: 1
      below: "m2"
      x_um: 0.82
      y_um: 0.18
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.94, -0.16)-(1.22, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
}
nets {
  net: "y"
  amperes: 0.0003509829547561847
  layers {
    layer: "m1"
    worst {
      value_ma: 1.0124508309998503
      limit_ma: 0.67
      ratio: 1.5111206432833586
      width_um: 0.26
      x_um: 0.4
      y_um: 5.86
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.27, 5.055)-(0.53, 8.685) um"
      shapes: "(0.27, 5.02)-(0.53, 5.92) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.0124508309998503
      limit_ma: 0.67
      ratio: 1.5111206432833586
      width_um: 0.26
      x_um: 0.4
      y_um: 5.86
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.27, 5.055)-(0.53, 8.685) um"
      shapes: "(0.27, 5.02)-(0.53, 5.92) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 0.6749672206830034
      limit_ma: 0.67
      ratio: 1.0074137622134378
      width_um: 0.26
      x_um: 0.4
      y_um: 1.625
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.27, 0.875)-(0.53, 2.625) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "m2"
    worst {
      value_ma: 0.008412074899200083
      limit_ma: 0.67
      ratio: 0.012555335670447884
      width_um: 0.4
      x_um: 0.4
      y_um: 5.34
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.21, 5.07)-(0.59, 5.87) um"
      shapes: "(0.21, 5.07)-(0.59, 5.87) um"
      shapes: "(0.2, 5.065)-(0.6, 5.41) um"
      shapes: "(0.2, 5.065)-(0.6, 5.41) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "m3"
    worst {
      value_ma: 1.1322030798557
      limit_ma: 0.67
      ratio: 1.6898553430682086
      width_um: 0.31
      x_um: 0.4
      y_um: 2.54
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.26, 2.01)-(0.54, 9.78) um"
      shapes: "(0.26, 1.7)-(0.54, 2.6) um"
      shapes: "(0.245, 1.7)-(0.26, 2.6) um"
      shapes: "(0.54, 1.7)-(0.555, 2.6) um"
      shapes: "(0.245, 2.01)-(0.26, 9.78) um"
      shapes: "(0.54, 2.01)-(0.555, 9.78) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
    over {
      value_ma: 1.1322030798557
      limit_ma: 0.67
      ratio: 1.6898553430682086
      width_um: 0.31
      x_um: 0.4
      y_um: 2.54
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      shapes: "(0.26, 2.01)-(0.54, 9.78) um"
      shapes: "(0.26, 1.7)-(0.54, 2.6) um"
      shapes: "(0.245, 1.7)-(0.26, 2.6) um"
      shapes: "(0.54, 1.7)-(0.555, 2.6) um"
      shapes: "(0.245, 2.01)-(0.26, 9.78) um"
      shapes: "(0.54, 2.01)-(0.555, 9.78) um"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "contact"
    worst {
      value_ma: 0.08774573868910399
      limit_ma: 0.18
      ratio: 0.4874763260505777
      cuts: 1
      below: "diff"
      x_um: 0.4
      y_um: 2.455
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via1"
    worst {
      value_ma: 0.17657466766470034
      limit_ma: 0.18
      ratio: 0.9809703759150019
      cuts: 1
      below: "m1"
      x_um: 0.4
      y_um: 5.73
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
  layers {
    layer: "via2"
    worst {
      value_ma: 0.17777311704198767
      limit_ma: 0.18
      ratio: 0.9876284280110427
      cuts: 1
      below: "m2"
      x_um: 0.4
      y_um: 5.21
      state: "midway"
      resistances: "typical"
      exit: "pin m3 (0.26, 2.01)-(0.54, 9.78) um alone, at its middle"
      condition: "ff, 125 °C, vdd 3.63 V"
      figure: "average"
    }
  }
}
error: "midway at tt, 125 °C, vdd 2.97 V: -160.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, 125 °C, vdd 3.3 V: -213.6 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, 125 °C, vdd 3.63 V: -271.3 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives ll, 125 °C, vdd 2.97 V: -160.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives ll, 125 °C, vdd 3.3 V: -213.6 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives ll, 125 °C, vdd 3.63 V: -271.3 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives hh, 125 °C, vdd 2.97 V: -160.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives hh, 125 °C, vdd 3.3 V: -213.6 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives hh, 125 °C, vdd 3.63 V: -271.3 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives hl, 125 °C, vdd 2.97 V: -160.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives hl, 125 °C, vdd 3.3 V: -213.6 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives hl, 125 °C, vdd 3.63 V: -271.3 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives lh, 125 °C, vdd 2.97 V: -160.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives lh, 125 °C, vdd 3.3 V: -213.6 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at tt, passives lh, 125 °C, vdd 3.63 V: -271.3 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, 125 °C, vdd 2.97 V: -222 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, 125 °C, vdd 3.3 V: -284.4 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, 125 °C, vdd 3.63 V: -351 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives ll, 125 °C, vdd 2.97 V: -222 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives ll, 125 °C, vdd 3.3 V: -284.4 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives ll, 125 °C, vdd 3.63 V: -351 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives hh, 125 °C, vdd 2.97 V: -222 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives hh, 125 °C, vdd 3.3 V: -284.4 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives hh, 125 °C, vdd 3.63 V: -351 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives hl, 125 °C, vdd 2.97 V: -222 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives hl, 125 °C, vdd 3.3 V: -284.4 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives hl, 125 °C, vdd 3.63 V: -351 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives lh, 125 °C, vdd 2.97 V: -222 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives lh, 125 °C, vdd 3.3 V: -284.4 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ff, passives lh, 125 °C, vdd 3.63 V: -351 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, 125 °C, vdd 2.97 V: -111.6 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, 125 °C, vdd 3.3 V: -155.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, 125 °C, vdd 3.63 V: -204.1 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives ll, 125 °C, vdd 2.97 V: -111.6 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives ll, 125 °C, vdd 3.3 V: -155.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives ll, 125 °C, vdd 3.63 V: -204.1 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives hh, 125 °C, vdd 2.97 V: -111.6 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives hh, 125 °C, vdd 3.3 V: -155.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives hh, 125 °C, vdd 3.63 V: -204.1 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives hl, 125 °C, vdd 2.97 V: -111.6 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives hl, 125 °C, vdd 3.3 V: -155.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives hl, 125 °C, vdd 3.63 V: -204.1 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives lh, 125 °C, vdd 2.97 V: -111.6 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives lh, 125 °C, vdd 3.3 V: -155.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at ss, passives lh, 125 °C, vdd 3.63 V: -204.1 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, 125 °C, vdd 2.97 V: -125.7 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, 125 °C, vdd 3.3 V: -173.1 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, 125 °C, vdd 3.63 V: -225.4 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives ll, 125 °C, vdd 2.97 V: -125.7 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives ll, 125 °C, vdd 3.3 V: -173.1 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives ll, 125 °C, vdd 3.63 V: -225.4 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives hh, 125 °C, vdd 2.97 V: -125.7 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives hh, 125 °C, vdd 3.3 V: -173.1 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives hh, 125 °C, vdd 3.63 V: -225.4 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives hl, 125 °C, vdd 2.97 V: -125.7 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives hl, 125 °C, vdd 3.3 V: -173.1 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives hl, 125 °C, vdd 3.63 V: -225.4 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives lh, 125 °C, vdd 2.97 V: -125.7 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives lh, 125 °C, vdd 3.3 V: -173.1 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at fs, passives lh, 125 °C, vdd 3.63 V: -225.4 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, 125 °C, vdd 2.97 V: -177.8 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, 125 °C, vdd 3.3 V: -229.3 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, 125 °C, vdd 3.63 V: -283.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives ll, 125 °C, vdd 2.97 V: -177.8 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives ll, 125 °C, vdd 3.3 V: -229.3 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives ll, 125 °C, vdd 3.63 V: -283.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives hh, 125 °C, vdd 2.97 V: -177.8 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives hh, 125 °C, vdd 3.3 V: -229.3 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives hh, 125 °C, vdd 3.63 V: -283.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives hl, 125 °C, vdd 2.97 V: -177.8 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives hl, 125 °C, vdd 3.3 V: -229.3 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives hl, 125 °C, vdd 3.63 V: -283.5 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives lh, 125 °C, vdd 2.97 V: -177.8 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives lh, 125 °C, vdd 3.3 V: -229.3 uA enters a piece of vdd\'s metal that no pin leads out of\nmidway at sf, passives lh, 125 °C, vdd 3.63 V: -283.5 uA enters a piece of vdd\'s metal that no pin leads out of"
no_activity: "the inverter held midway, biased at DC"
declared: "the DC state midway"
}
"#,
        pool: &[],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        test: "test_a_check_that_fails_is_its_reports_error",
        column: "volts",
        variant: r#"name: "v"
voltages {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  error: "ValueError: a broken check, given //t:inverter"
}
"#,
        pool: &["voltages|__main__|"],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        test: "test_a_pool_that_fails_is_each_checks_error",
        column: "volts",
        variant: r#"name: "v"
voltages {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  error: "the variant\'s DC states and activities, which the check reads, couldn\'t be simulated:\nledare.sim.kernel.SimulationError: a session of 3 requests failed, which fails each of them: bench/60, bench/61, bench/62, bench/63, bench/64, bench/65, bench/66, bench/67, bench/68, bench/69, bench/70, bench/71, bench/72, bench/73, bench/74; ngspice gave up"
}
resistor_currents {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  error: "the variant\'s DC states and activities, which the check reads, couldn\'t be simulated:\nledare.sim.kernel.SimulationError: a session of 3 requests failed, which fails each of them: bench/60, bench/61, bench/62, bench/63, bench/64, bench/65, bench/66, bench/67, bench/68, bench/69, bench/70, bench/71, bench/72, bench/73, bench/74; ngspice gave up"
}
high_voltage_wells {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  error: "the variant\'s DC states and activities, which the check reads, couldn\'t be simulated:\nledare.sim.kernel.SimulationError: a session of 3 requests failed, which fails each of them: bench/60, bench/61, bench/62, bench/63, bench/64, bench/65, bench/66, bench/67, bench/68, bench/69, bench/70, bench/71, bench/72, bench/73, bench/74; ngspice gave up"
}
preferred_resistor_currents {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  error: "the variant\'s DC states and activities, which the check reads, couldn\'t be simulated:\nledare.sim.kernel.SimulationError: a session of 3 requests failed, which fails each of them: bench/60, bench/61, bench/62, bench/63, bench/64, bench/65, bench/66, bench/67, bench/68, bench/69, bench/70, bench/71, bench/72, bench/73, bench/74; ngspice gave up"
}
poly_currents {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  error: "the variant\'s DC states and activities, which the check reads, couldn\'t be simulated:\nledare.sim.kernel.SimulationError: a session of 3 requests failed, which fails each of them: bench/60, bench/61, bench/62, bench/63, bench/64, bench/65, bench/66, bench/67, bench/68, bench/69, bench/70, bench/71, bench/72, bench/73, bench/74; ngspice gave up"
}
narrow_poly {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  error: "the variant\'s DC states and activities, which the check reads, couldn\'t be simulated:\nledare.sim.kernel.SimulationError: a session of 3 requests failed, which fails each of them: bench/60, bench/61, bench/62, bench/63, bench/64, bench/65, bench/66, bench/67, bench/68, bench/69, bench/70, bench/71, bench/72, bench/73, bench/74; ngspice gave up"
}
hot_carriers {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  error: "the variant\'s DC states and activities, which the check reads, couldn\'t be simulated:\nledare.sim.kernel.SimulationError: a session of 3 requests failed, which fails each of them: bench/60, bench/61, bench/62, bench/63, bench/64, bench/65, bench/66, bench/67, bench/68, bench/69, bench/70, bench/71, bench/72, bench/73, bench/74; ngspice gave up"
}
diode_bias {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  error: "the variant\'s DC states and activities, which the check reads, couldn\'t be simulated:\nledare.sim.kernel.SimulationError: a session of 3 requests failed, which fails each of them: bench/60, bench/61, bench/62, bench/63, bench/64, bench/65, bench/66, bench/67, bench/68, bench/69, bench/70, bench/71, bench/72, bench/73, bench/74; ngspice gave up"
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        test: "test_a_schematic_only_sweep_simulates_the_pool_for_them",
        column: "volts",
        variant: r#"name: "v"
voltages {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  kind: RELIABILITY
  source: "GF180MCU design manual, 14.1"
  conditions: "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
  supply_v: 3.63
  states: "midway"
  supplies {
    item: "core: supply"
    device: "core"
    device_class: "core"
    quantity: "supply"
    volts: 3.63
    limit_v: 3.63
    ratio: 1.0
    bound: "V_GS"
    bound: "V_GD"
    bound: "V_GB"
    bound: "V_DS"
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MN: V_GS"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "V_GS"
    volts: 1.815
    state: "midway"
    condition: "tt, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.5
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MN: V_GD"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "V_GD"
    volts: 1.3863166476691073
    state: "midway"
    condition: "fs, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.38190541258102134
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MN: V_GB"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "V_GB"
    volts: 1.815
    state: "midway"
    condition: "tt, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.5
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MN: V_DS"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "V_DS"
    volts: 2.488822872487533
    state: "midway"
    condition: "sf, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.6856261356714968
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MN: forward V_SB"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "forward V_SB"
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    limit_v: 0.3
    beyond_v: -2e-06
    estimate: "estimated_forward_bias"
  }
  terminals {
    item: "MN: forward V_DB"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "forward V_DB"
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    limit_v: 0.3
    beyond_v: -2.2723525730539516e-06
    estimate: "estimated_forward_bias"
  }
  terminals {
    item: "MN: reverse V_SB"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "reverse V_SB"
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    unchecked: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  terminals {
    item: "MN: reverse V_DB"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "reverse V_DB"
    volts: 2.488822872487533
    state: "midway"
    condition: "sf, 125 °C, vdd 3.63 V"
    unchecked: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  terminals {
    item: "MP: V_GS"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "V_GS"
    volts: 1.815
    state: "midway"
    condition: "tt, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.5
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MP: V_GD"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "V_GD"
    volts: 1.3863166476691073
    state: "midway"
    condition: "fs, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.38190541258102134
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MP: V_GB"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "V_GB"
    volts: 1.815
    state: "midway"
    condition: "tt, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.5
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MP: V_DS"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "V_DS"
    volts: 3.201316647669107
    state: "midway"
    condition: "fs, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.8819054125810213
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MP: forward V_SB"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "forward V_SB"
    volts: -0.0
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    limit_v: 0.1
    ratio: -0.0
    beyond_v: -7.939999999999999e-06
    estimate: "estimated_forward_bias"
  }
  terminals {
    item: "MP: forward V_DB"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "forward V_DB"
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    limit_v: 0.1
    beyond_v: -5.2423525730539515e-06
    estimate: "estimated_forward_bias"
  }
  terminals {
    item: "MP: reverse V_SB"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "reverse V_SB"
    volts: -0.0
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    unchecked: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  terminals {
    item: "MP: reverse V_DB"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "reverse V_DB"
    volts: 3.201316647669107
    state: "midway"
    condition: "fs, 125 °C, vdd 3.63 V"
    unchecked: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  estimated {
    hazard: "voltages"
    figure: "core: nmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
    held: 2
  }
  estimated {
    hazard: "voltages"
    figure: "core: pmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
    held: 2
  }
  estimated {
    hazard: "voltages"
    figure: "thick_oxide: nmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  estimated {
    hazard: "voltages"
    figure: "thick_oxide: pmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  estimated {
    hazard: "voltages"
    figure: "poly_high"
    field: "across"
    estimate: "estimated_poly_resistor_voltage"
    phrase: "poly resistors\' voltage"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s res_high_po"
    missing: "GF180MCU\'s electrical specifications give its poly resistors no voltage"
  }
  estimated {
    hazard: "voltages"
    figure: "poly_p"
    field: "across"
    estimate: "estimated_poly_resistor_voltage"
    phrase: "poly resistors\' voltage"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s res_high_po"
    missing: "GF180MCU\'s electrical specifications give its poly resistors no voltage"
  }
  latchup_marked: true
  device_count: 2
}
resistor_currents {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  kind: RELIABILITY
  source: "GF180MCU design manual, 10.1 (PRES.8) and 10.3 (HRES.11)"
}
preferred_resistor_currents {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  unchecked: "gf180mcuD answers it unchecked: GF180MCU\'s design manual states no preferred current for its resistors, only PRES.8\'s and HRES.11\'s limit of 1 mA per um, which the resistor current line holds"
  unanswered: true
}
hot_carriers {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  source: "GF180MCU design manual, 14.1.4.1 a, b and e"
  guideline: true
  conditions: "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
  states: "midway"
  fraction: 0.5
  na_per_square: 100.0
  mosfets: 2
  devices {
    device: "MN"
    device_class: "core"
    kind: "nmos"
    length_um: 0.28
    width_um: 2.0
    floor_ua: 0.7142857142857144
    drain {
      item: "MN: V_DS"
      value: 2.488822872487533
      limit: 1.815
      ratio: 1.3712522713429935
      over: true
      current_ua: 283.4884786905854
      state: "midway"
      condition: "sf, 125 °C, vdd 3.63 V"
      estimates: "estimated_hot_carriers"
      estimates: "estimated_hot_carriers_current"
      beyond_v: 2.4888183836646607
    }
    bidirectional {
      item: "MN: bidirectional"
      limit: 1.815
      estimates: "estimated_hot_carriers"
      estimates: "estimated_hot_carriers_current"
    }
    forward {
      current_ua: 350.9829536913112
      volts: 0.8453956460196521
      beyond_v: 0.8453928006240061
      state: "midway"
      condition: "ff, 125 °C, vdd 3.63 V"
    }
    forward {
      current_ua: 283.4884786905854
      volts: 2.488822872487533
      beyond_v: 2.4888183836646607
      state: "midway"
      condition: "sf, 125 °C, vdd 3.63 V"
    }
  }
  devices {
    device: "MP"
    device_class: "core"
    kind: "pmos"
    length_um: 0.28
    width_um: 4.0
    floor_ua: 1.4285714285714288
    drain {
      item: "MP: V_DS"
      value: 3.201316647669107
      limit: 1.815
      ratio: 1.7638108251620426
      over: true
      current_ua: 225.44095031198896
      state: "midway"
      condition: "fs, 125 °C, vdd 3.63 V"
      estimates: "estimated_hot_carriers"
      estimates: "estimated_hot_carriers_current"
      beyond_v: 3.2013105889857547
    }
    reverse {
      current_ua: 350.9828528278462
      volts: 2.784604353980348
      beyond_v: 2.784597878584702
      state: "midway"
      condition: "ff, 125 °C, vdd 3.63 V"
    }
    reverse {
      current_ua: 271.3222881747341
      volts: 2.9000950249975217
      beyond_v: 2.9000886650925466
      state: "midway"
      condition: "tt, 125 °C, vdd 3.63 V"
    }
    reverse {
      current_ua: 225.44095031198896
      volts: 3.201316647669107
      beyond_v: 3.2013105889857547
      state: "midway"
      condition: "fs, 125 °C, vdd 3.63 V"
    }
  }
  estimated {
    hazard: "hot_carriers"
    field: "drain"
    estimate: "estimated_hot_carriers"
    phrase: "hot carriers\' high V_DS"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "a rule of thumb"
    source: "half of a class\'s most V_DS"
    missing: "GF180MCU\'s design manual, 14.1.4.1 a, gives no V_DS at which a least-length FET is stressed"
    held: 3
  }
  estimated {
    hazard: "hot_carriers"
    field: "current"
    estimate: "estimated_hot_carriers_current"
    phrase: "conducting current"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "a rule of thumb"
    source: "the constant-current threshold, 100 nA a square"
    missing: "GF180MCU\'s design manual, 14.1.4.1 a, b and e, gives no current at which a FET conducts"
    held: 3
  }
}
diode_bias {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  source: "GF180MCU design manual, ANT.16"
  kind: RELIABILITY
  figures_source: "GF180MCU design manual, 14.1"
  rule: "ANT.16"
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        shown: "2",
    },
    ColumnCase {
        test: "test_they_read_what_the_electromigration_check_simulated",
        column: "volts",
        variant: r#"name: "v"
voltages {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  kind: RELIABILITY
  source: "GF180MCU design manual, 14.1"
  conditions: "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
  supply_v: 3.63
  states: "midway"
  supplies {
    item: "core: supply"
    device: "core"
    device_class: "core"
    quantity: "supply"
    volts: 3.63
    limit_v: 3.63
    ratio: 1.0
    bound: "V_GS"
    bound: "V_GD"
    bound: "V_GB"
    bound: "V_DS"
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MN: V_GS"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "V_GS"
    volts: 1.815
    state: "midway"
    condition: "tt, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.5
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MN: V_GD"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "V_GD"
    volts: 1.3863166476691073
    state: "midway"
    condition: "fs, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.38190541258102134
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MN: V_GB"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "V_GB"
    volts: 1.815
    state: "midway"
    condition: "tt, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.5
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MN: V_DS"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "V_DS"
    volts: 2.488822872487533
    state: "midway"
    condition: "sf, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.6856261356714968
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MN: forward V_SB"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "forward V_SB"
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    limit_v: 0.3
    beyond_v: -2e-06
    estimate: "estimated_forward_bias"
  }
  terminals {
    item: "MN: forward V_DB"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "forward V_DB"
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    limit_v: 0.3
    beyond_v: -2.2723525730539516e-06
    estimate: "estimated_forward_bias"
  }
  terminals {
    item: "MN: reverse V_SB"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "reverse V_SB"
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    unchecked: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  terminals {
    item: "MN: reverse V_DB"
    device: "MN"
    device_class: "core"
    kind: "nmos"
    quantity: "reverse V_DB"
    volts: 2.488822872487533
    state: "midway"
    condition: "sf, 125 °C, vdd 3.63 V"
    unchecked: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  terminals {
    item: "MP: V_GS"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "V_GS"
    volts: 1.815
    state: "midway"
    condition: "tt, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.5
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MP: V_GD"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "V_GD"
    volts: 1.3863166476691073
    state: "midway"
    condition: "fs, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.38190541258102134
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MP: V_GB"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "V_GB"
    volts: 1.815
    state: "midway"
    condition: "tt, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.5
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MP: V_DS"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "V_DS"
    volts: 3.201316647669107
    state: "midway"
    condition: "fs, 125 °C, vdd 3.63 V"
    limit_v: 3.63
    ratio: 0.8819054125810213
    sources: "GF180MCU design manual, 14.1"
  }
  terminals {
    item: "MP: forward V_SB"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "forward V_SB"
    volts: -0.0
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    limit_v: 0.1
    ratio: -0.0
    beyond_v: -7.939999999999999e-06
    estimate: "estimated_forward_bias"
  }
  terminals {
    item: "MP: forward V_DB"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "forward V_DB"
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    limit_v: 0.1
    beyond_v: -5.2423525730539515e-06
    estimate: "estimated_forward_bias"
  }
  terminals {
    item: "MP: reverse V_SB"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "reverse V_SB"
    volts: -0.0
    state: "midway"
    condition: "tt, 125 °C, vdd 2.97 V"
    unchecked: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  terminals {
    item: "MP: reverse V_DB"
    device: "MP"
    device_class: "core"
    kind: "pmos"
    quantity: "reverse V_DB"
    volts: 3.201316647669107
    state: "midway"
    condition: "fs, 125 °C, vdd 3.63 V"
    unchecked: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  estimated {
    hazard: "voltages"
    figure: "core: nmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
    held: 2
  }
  estimated {
    hazard: "voltages"
    figure: "core: pmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
    held: 2
  }
  estimated {
    hazard: "voltages"
    figure: "thick_oxide: nmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  estimated {
    hazard: "voltages"
    figure: "thick_oxide: pmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  estimated {
    hazard: "voltages"
    figure: "poly_high"
    field: "across"
    estimate: "estimated_poly_resistor_voltage"
    phrase: "poly resistors\' voltage"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s res_high_po"
    missing: "GF180MCU\'s electrical specifications give its poly resistors no voltage"
  }
  estimated {
    hazard: "voltages"
    figure: "poly_p"
    field: "across"
    estimate: "estimated_poly_resistor_voltage"
    phrase: "poly resistors\' voltage"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s res_high_po"
    missing: "GF180MCU\'s electrical specifications give its poly resistors no voltage"
  }
  latchup_marked: true
  device_count: 2
}
resistor_currents {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  kind: RELIABILITY
  source: "GF180MCU design manual, 10.1 (PRES.8) and 10.3 (HRES.11)"
}
high_voltage_wells {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  unchecked: "gf180mcuD answers it unchecked: GF180MCU marks 5/6 V wells by their devices, with Dualgate (DV.1 to DV.9, which its deck checks), and states no rule by a well\'s voltage"
  well_count: 1
  unanswered: true
}
preferred_resistor_currents {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  unchecked: "gf180mcuD answers it unchecked: GF180MCU\'s design manual states no preferred current for its resistors, only PRES.8\'s and HRES.11\'s limit of 1 mA per um, which the resistor current line holds"
  unanswered: true
}
poly_currents {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  source: "GF180MCU design manual, 7.7 (PL.10)"
  conditions: "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
  states: "midway"
  poly_typical_ohms: 7.3
  poly_high_ohms: 15.0
  poly_low_ohms: 1.0
  poly_shapes: 6
}
narrow_poly {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  source: "GF180MCU design manual, 5.3 item 4"
  guideline: true
  conditions: "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
  states: "midway"
  least_um: 0.18
  estimated {
    hazard: "narrow_poly"
    field: "figure"
    estimate: "estimated_narrow_poly"
    phrase: "narrow poly"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "the same PDK\'s figure"
    source: "GF180MCU\'s MP.9"
    missing: "GF180MCU\'s design manual, 5.3 item 4, gives no width below which poly is narrow"
  }
  estimated {
    hazard: "narrow_poly"
    field: "drop"
    estimate: "estimated_narrow_poly_drop"
    phrase: "critical DC drop"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "a rule of thumb"
    source: "a tenth of a small matched pair\'s random offset"
    missing: "GF180MCU\'s design manual, 5.3 item 4, gives no DC drop at which one is critical"
  }
  drop_limit_mv: 1.0
  poly_typical_ohms: 7.3
  poly_high_ohms: 15.0
  poly_low_ohms: 1.0
  poly_shapes: 6
}
hot_carriers {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  source: "GF180MCU design manual, 14.1.4.1 a, b and e"
  guideline: true
  conditions: "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
  states: "midway"
  fraction: 0.5
  na_per_square: 100.0
  mosfets: 2
  devices {
    device: "MN"
    device_class: "core"
    kind: "nmos"
    length_um: 0.28
    width_um: 2.0
    floor_ua: 0.7142857142857144
    drain {
      item: "MN: V_DS"
      value: 2.488822872487533
      limit: 1.815
      ratio: 1.3712522713429935
      over: true
      current_ua: 283.4884786905854
      state: "midway"
      condition: "sf, 125 °C, vdd 3.63 V"
      estimates: "estimated_hot_carriers"
      estimates: "estimated_hot_carriers_current"
      beyond_v: 2.4888183836646607
    }
    bidirectional {
      item: "MN: bidirectional"
      limit: 1.815
      estimates: "estimated_hot_carriers"
      estimates: "estimated_hot_carriers_current"
    }
    forward {
      current_ua: 350.9829536913112
      volts: 0.8453956460196521
      beyond_v: 0.8453928006240061
      state: "midway"
      condition: "ff, 125 °C, vdd 3.63 V"
    }
    forward {
      current_ua: 283.4884786905854
      volts: 2.488822872487533
      beyond_v: 2.4888183836646607
      state: "midway"
      condition: "sf, 125 °C, vdd 3.63 V"
    }
  }
  devices {
    device: "MP"
    device_class: "core"
    kind: "pmos"
    length_um: 0.28
    width_um: 4.0
    floor_ua: 1.4285714285714288
    drain {
      item: "MP: V_DS"
      value: 3.201316647669107
      limit: 1.815
      ratio: 1.7638108251620426
      over: true
      current_ua: 225.44095031198896
      state: "midway"
      condition: "fs, 125 °C, vdd 3.63 V"
      estimates: "estimated_hot_carriers"
      estimates: "estimated_hot_carriers_current"
      beyond_v: 3.2013105889857547
    }
    reverse {
      current_ua: 350.9828528278462
      volts: 2.784604353980348
      beyond_v: 2.784597878584702
      state: "midway"
      condition: "ff, 125 °C, vdd 3.63 V"
    }
    reverse {
      current_ua: 271.3222881747341
      volts: 2.9000950249975217
      beyond_v: 2.9000886650925466
      state: "midway"
      condition: "tt, 125 °C, vdd 3.63 V"
    }
    reverse {
      current_ua: 225.44095031198896
      volts: 3.201316647669107
      beyond_v: 3.2013105889857547
      state: "midway"
      condition: "fs, 125 °C, vdd 3.63 V"
    }
  }
  estimated {
    hazard: "hot_carriers"
    field: "drain"
    estimate: "estimated_hot_carriers"
    phrase: "hot carriers\' high V_DS"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "a rule of thumb"
    source: "half of a class\'s most V_DS"
    missing: "GF180MCU\'s design manual, 14.1.4.1 a, gives no V_DS at which a least-length FET is stressed"
    held: 3
  }
  estimated {
    hazard: "hot_carriers"
    field: "current"
    estimate: "estimated_hot_carriers_current"
    phrase: "conducting current"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "a rule of thumb"
    source: "the constant-current threshold, 100 nA a square"
    missing: "GF180MCU\'s design manual, 14.1.4.1 a, b and e, gives no current at which a FET conducts"
    held: 3
  }
}
diode_bias {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  source: "GF180MCU design manual, ANT.16"
  kind: RELIABILITY
  figures_source: "GF180MCU design manual, 14.1"
  rule: "ANT.16"
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        shown: "2",
    },
    ColumnCase {
        test: "test_what_keeps_the_pool_from_simulating_is_each_checks_error",
        column: "volts",
        variant: r#"name: "v"
voltages {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  error: "//t:inverter on gf180mcuD: its requirements don\'t set lifetime, the junction temperature at which its use\'s chip runs for its lifetime and the supplies that it runs at, which the electromigration and voltage checks need"
  kind: RELIABILITY
  source: "GF180MCU design manual, 14.1"
  estimated {
    hazard: "voltages"
    figure: "core: nmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  estimated {
    hazard: "voltages"
    figure: "core: pmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  estimated {
    hazard: "voltages"
    figure: "thick_oxide: nmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  estimated {
    hazard: "voltages"
    figure: "thick_oxide: pmos"
    field: "forward_bias"
    estimate: "estimated_forward_bias"
    phrase: "junctions\' forward bias"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s"
    missing: "GF180MCU\'s design manual gives no figure for a junction\'s bias"
  }
  estimated {
    hazard: "voltages"
    figure: "poly_high"
    field: "across"
    estimate: "estimated_poly_resistor_voltage"
    phrase: "poly resistors\' voltage"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s res_high_po"
    missing: "GF180MCU\'s electrical specifications give its poly resistors no voltage"
  }
  estimated {
    hazard: "voltages"
    figure: "poly_p"
    field: "across"
    estimate: "estimated_poly_resistor_voltage"
    phrase: "poly resistors\' voltage"
    firmness: "Ledare\'s rough estimate"
    estimated: "Ledare\'s roughly estimated"
    basis: "another PDK\'s model range"
    source: "SKY130\'s res_high_po"
    missing: "GF180MCU\'s electrical specifications give its poly resistors no voltage"
  }
  device_count: 2
}
resistor_currents {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  kind: RELIABILITY
  source: "GF180MCU design manual, 10.1 (PRES.8) and 10.3 (HRES.11)"
}
preferred_resistor_currents {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  unchecked: "gf180mcuD answers it unchecked: GF180MCU\'s design manual states no preferred current for its resistors, only PRES.8\'s and HRES.11\'s limit of 1 mA per um, which the resistor current line holds"
  unanswered: true
}
hot_carriers {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  error: "//t:inverter on gf180mcuD: its requirements don\'t set lifetime, the junction temperature at which its use\'s chip runs for its lifetime and the supplies that it runs at, which the electromigration and voltage checks need"
  source: "GF180MCU design manual, 14.1.4.1 a, b and e"
  guideline: true
  states: "midway"
  fraction: 0.5
  na_per_square: 100.0
  mosfets: 2
}
diode_bias {
  cell: "inverter_2edc2e07017b"
  pdk: "gf180mcuD"
  declared: "the DC state midway"
  no_activity: "the inverter held midway, biased at DC"
  source: "GF180MCU design manual, ANT.16"
  kind: RELIABILITY
  figures_source: "GF180MCU design manual, 14.1"
  rule: "ANT.16"
}
"#,
        pool: &[
            "diode_bias|ledare.signoff.diode_bias.diode_bias_program|",
            "high_voltage_wells|ledare.signoff.high_voltage_wells.high_voltage_wells_program|cells",
            "hot_carriers|ledare.signoff.hot_carriers.hot_carriers_program|",
            "narrow_poly|ledare.signoff.poly_currents.narrow_poly_program|cells",
            "poly_currents|ledare.signoff.poly_currents.poly_currents_program|cells",
            "preferred_resistor_currents|ledare.signoff.resistor_currents.preferred_resistor_currents_program|",
            "resistor_currents|ledare.signoff.resistor_currents.resistor_currents_program|",
            "voltages|ledare.signoff.voltages.voltages_program|",
        ],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        test: "test_a_schematic_only_sweep_checks_the_device_sizes",
        column: "signoff",
        variant: r#"name: "v"
signoff {
cell: "inverter_2edc2e07017b"
pdk: "gf180mcuD"
findings {
  hazard: "device_sizes"
  item: "MN"
  source: "GF180MCU\'s models: the bins of the cells\' models"
  context: "its fingers, 2 um wide and 60 um long, are in no bin of nfet_03v3\'s models, whose 16 bins hold fingers from 0.22 um to 100.001 um wide and from 0.28 um to 50.001 um long"
  devices: "MN"
}
findings {
  hazard: "device_sizes"
  item: "MP"
  source: "GF180MCU\'s models: the bins of the cells\' models"
  context: "its fingers, 4 um wide and 60 um long, are in no bin of pfet_03v3\'s models, whose 16 bins hold fingers from 0.22 um to 100.001 um wide and from 0.28 um to 50.001 um long"
  devices: "MP"
}
unchecked {
  hazard: "preferred_resistor_currents"
  reason: "GF180MCU\'s design manual states no preferred current for its resistors, only PRES.8\'s and HRES.11\'s limit of 1 mA per um, which the resistor current line holds"
}
unchecked {
  hazard: "high_voltage_wells"
  reason: "GF180MCU marks 5/6 V wells by their devices, with Dualgate (DV.1 to DV.9, which its deck checks), and states no rule by a well\'s voltage"
}
unchecked {
  hazard: "routing_over_resistors"
  reason: "GF180MCU asks it of matched resistors alone, in 10.6.2\'s MP.10 and 5.4 item 3, which the matching test holds by intent"
}
unchecked {
  hazard: "aging"
  reason: "GF180MCU gives qualitative advice on hot carriers, BTI and TDDB, citing R-QR-MI-008, which isn\'t published, and allows a gate excursions above its DC maximum at a duty cycle that TDDB lifetime sets, which it doesn\'t quantify (14.1), so the voltages hold every time point to the DC maximum; its models don\'t age"
}
unchecked {
  hazard: "stress_migration"
  reason: "GF180MCU publishes no rules for stress migration"
}
unchecked {
  hazard: "density_gradients"
  reason: "GF180MCU has no rule for density gradients"
}
unchecked {
  hazard: "self_heating"
  reason: "GF180MCU gives no thermal resistances; it states a design range of -40 to 125 C"
}
unchecked {
  hazard: "substrate_injection"
  reason: "GF180MCU publishes no data on injection into the substrate"
}
checked: "well_bias"
checked: "device_sizes"
checked: "mos_capacitor_area"
checked: "speed_critical_fanout"
estimated {
  hazard: "mos_capacitor_area"
  estimate: "estimated_mos_capacitor_area"
  phrase: "MOS capacitors\' gate area"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "a rule of thumb"
  source: "a gate oxide\'s defect density, 0.1 a cm^2, at a yield loss of Ledare\'s"
  missing: "GF180MCU\'s 5.3 item 5 recommends limiting MOS decoupling area. The manual gives neither an area limit nor an oxide defect density."
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "2",
    },
    ColumnCase {
        test: "test_a_schematic_only_sweep_checks_the_well_bias",
        column: "signoff",
        variant: r#"name: "v"
signoff {
cell: "inverter_2edc2e07017b"
pdk: "gf180mcuD"
unchecked {
  hazard: "preferred_resistor_currents"
  reason: "GF180MCU\'s design manual states no preferred current for its resistors, only PRES.8\'s and HRES.11\'s limit of 1 mA per um, which the resistor current line holds"
}
unchecked {
  hazard: "high_voltage_wells"
  reason: "GF180MCU marks 5/6 V wells by their devices, with Dualgate (DV.1 to DV.9, which its deck checks), and states no rule by a well\'s voltage"
}
unchecked {
  hazard: "routing_over_resistors"
  reason: "GF180MCU asks it of matched resistors alone, in 10.6.2\'s MP.10 and 5.4 item 3, which the matching test holds by intent"
}
unchecked {
  hazard: "aging"
  reason: "GF180MCU gives qualitative advice on hot carriers, BTI and TDDB, citing R-QR-MI-008, which isn\'t published, and allows a gate excursions above its DC maximum at a duty cycle that TDDB lifetime sets, which it doesn\'t quantify (14.1), so the voltages hold every time point to the DC maximum; its models don\'t age"
}
unchecked {
  hazard: "stress_migration"
  reason: "GF180MCU publishes no rules for stress migration"
}
unchecked {
  hazard: "density_gradients"
  reason: "GF180MCU has no rule for density gradients"
}
unchecked {
  hazard: "self_heating"
  reason: "GF180MCU gives no thermal resistances; it states a design range of -40 to 125 C"
}
unchecked {
  hazard: "substrate_injection"
  reason: "GF180MCU publishes no data on injection into the substrate"
}
checked: "well_bias"
checked: "device_sizes"
checked: "mos_capacitor_area"
checked: "speed_critical_fanout"
estimated {
  hazard: "mos_capacitor_area"
  estimate: "estimated_mos_capacitor_area"
  phrase: "MOS capacitors\' gate area"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "a rule of thumb"
  source: "a gate oxide\'s defect density, 0.1 a cm^2, at a yield loss of Ledare\'s"
  missing: "GF180MCU\'s 5.3 item 5 recommends limiting MOS decoupling area. The manual gives neither an area limit nor an oxide defect density."
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "ok",
    },
    ColumnCase {
        test: "test_a_schematic_only_sweep_checks_the_well_bias",
        column: "signoff",
        variant: r#"name: "v"
signoff {
cell: "inverter_f4c9e43976c3"
pdk: "sky130A"
unchecked {
  hazard: "poly_currents"
  reason: "SkyWater publishes no current limit for poly: periphery rule x.4 leaves electromigration to electrical design rules that it doesn\'t publish, and its standard cells\' tech LEF, the source of its metals\' limits, has no poly layer"
}
unchecked {
  hazard: "narrow_poly"
  reason: "SkyWater\'s published rules state no guideline on narrow poly whose DC drop is critical"
}
unchecked {
  hazard: "hot_carriers"
  reason: "SkyWater\'s published rules state no guideline on a least-length FET\'s hot carriers"
}
unchecked {
  hazard: "butted_taps"
  reason: "SkyWater publishes no guideline on butted taps: its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
}
unchecked {
  hazard: "guard_rings"
  reason: "SkyWater publishes no guideline on a guard ring\'s contacts or width: its rules name guard rings only for its BJTs, and its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
}
unchecked {
  hazard: "u_shaped_diffusion"
  reason: "SkyWater publishes no rule or guideline on U-shaped diffusion"
}
unchecked {
  hazard: "source_tap_distance"
  reason: "SkyWater publishes no guideline on a source\'s distance to its taps: its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
}
unchecked {
  hazard: "aging"
  reason: "SkyWater gives no figure for hot carriers, BTI or TDDB, and its models don\'t age"
}
unchecked {
  hazard: "stress_migration"
  reason: "SkyWater publishes no rules for stress migration"
}
unchecked {
  hazard: "density_gradients"
  reason: "SkyWater has no rule for density gradients"
}
unchecked {
  hazard: "self_heating"
  reason: "SkyWater gives no thermal resistances"
}
unchecked {
  hazard: "substrate_injection"
  reason: "SkyWater publishes no data on injection into the substrate"
}
checked: "well_bias"
checked: "device_sizes"
checked: "mos_capacitor_area"
checked: "speed_critical_fanout"
estimated {
  hazard: "well_bias"
  estimate: "estimated_well_bias"
  phrase: "well bias"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "another PDK\'s rule"
  source: "GF180MCU\'s LU.9 and LU.10"
  missing: "SkyWater\'s latch-up rules are under NDA (known_issues, \"Latchup and soft design rules\")"
  held: 2
}
estimated {
  hazard: "mos_capacitor_area"
  estimate: "estimated_mos_capacitor_area"
  phrase: "MOS capacitors\' gate area"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "a rule of thumb"
  source: "a gate oxide\'s defect density, 0.1 a cm^2, at a yield loss of Ledare\'s"
  missing: "SkyWater gives no guideline on a MOS capacitor\'s gate area, nor a defect density of its gate oxide"
}
estimated {
  hazard: "speed_critical_fanout"
  estimate: "estimated_speed_critical_fanout"
  phrase: "speed-critical fanout"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "another PDK\'s rule"
  source: "GF180MCU\'s 14.1.4.1 c"
  missing: "SkyWater gives no guideline on a net\'s fanout, nor on hot carriers"
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "ok",
    },
    ColumnCase {
        test: "test_the_matched_cuts_are_counted_by_device_and_cut_layer",
        column: "signoff",
        variant: r#"name: "v"
signoff {
cell: "matched_cuts_b8c0c1f7cd2f"
pdk: "gf180mcuD"
findings {
  hazard: "tap_distance"
  item: "M1"
  x_um: -0.98
  y_um: 1.11
  value: 0.8364358911476719
  limit: 20.0
  ratio: 0.04182179455738359
  unit: "um"
  source: "GF180MCU design manual, 7.5 (DF.13 and DF.14) and 14.3.1 (LU.3 and LU.4)"
  context: "no n-well near n-diffusion within 50 um"
  well_space_um: inf
  devices: "M1"
}
findings {
  hazard: "well_bias"
  item: "M1"
  source: "GF180MCU design manual, 14.3.1 (LU.9 and LU.10)"
  guideline: true
  context: "its body, the substrate, on b, no port; LU.10 asks for a GROUND port\'s net"
  devices: "M1"
  nets: "b"
}
findings {
  hazard: "well_bias"
  item: "M2"
  source: "GF180MCU design manual, 14.3.1 (LU.9 and LU.10)"
  guideline: true
  context: "its body, the substrate, on b, no port; LU.10 asks for a GROUND port\'s net"
  devices: "M2"
  nets: "b"
}
findings {
  hazard: "tap_contacts"
  item: "substrate"
  value: 96.03174603174604
  limit: 3.0
  ratio: 0.0312396694214876
  unit: "%"
  source: "GF180MCU design manual, 14.3.1 (LU.7)"
  guideline: true
  context: "4 contacts of 0.1936 um^2 on its taps, against 0.2016 um^2 of channels"
  at_least: true
}
findings {
  hazard: "butted_taps"
  item: "M1"
  x_um: -0.98
  y_um: 0.93
  source: "GF180MCU design manual, 14.3.1 (LU.8) and 14.3.4 item 3"
  guideline: true
  context: "its source on b, its body\'s net, stands at its row\'s left end, where the rows can butt a tap, and none butts it there; LU.8 asks for a butted tap wherever possible"
  devices: "M1"
}
findings {
  hazard: "butted_taps"
  item: "M2"
  x_um: 0.98
  y_um: 0.93
  source: "GF180MCU design manual, 14.3.1 (LU.8) and 14.3.4 item 3"
  guideline: true
  context: "its source on b, its body\'s net, stands at its row\'s right end, where the rows can butt a tap, and none butts it there; LU.8 asks for a butted tap wherever possible"
  devices: "M2"
}
findings {
  hazard: "contact_coverage"
  item: "b: diff"
  x_um: 0.0
  y_um: 0.785
  value: 0.07
  limit: 0.305
  ratio: 0.2295081967213115
  unit: "um"
  source: "GF180MCU design manual, 5.2 (DMF.4 and DFM.10)"
  guideline: true
  estimate: "estimated_contact_coverage"
}
findings {
  hazard: "contact_coverage"
  item: "d1: diff"
  x_um: -0.76
  y_um: 0.785
  value: 0.07
  limit: 0.305
  ratio: 0.2295081967213115
  unit: "um"
  source: "GF180MCU design manual, 5.2 (DMF.4 and DFM.10)"
  guideline: true
  estimate: "estimated_contact_coverage"
}
findings {
  hazard: "contact_coverage"
  item: "d2: diff"
  x_um: 0.76
  y_um: 0.785
  value: 0.07
  limit: 0.305
  ratio: 0.2295081967213115
  unit: "um"
  source: "GF180MCU design manual, 5.2 (DMF.4 and DFM.10)"
  guideline: true
  estimate: "estimated_contact_coverage"
}
findings {
  hazard: "redundant_cuts"
  item: "b: contact"
  x_um: 0.0
  y_um: 0.93
  source: "GF180MCU design manual, 7.12 (note 2) and 7.14 (note 3)"
  guideline: true
  context: "a connection by one contact, between diff or tap or poly and m1"
}
findings {
  hazard: "redundant_cuts"
  item: "d1: contact"
  x_um: -0.8
  y_um: 0.93
  source: "GF180MCU design manual, 7.12 (note 2) and 7.14 (note 3)"
  guideline: true
  context: "a connection by one contact, between diff or tap or poly and m1"
}
findings {
  hazard: "redundant_cuts"
  item: "d2: contact"
  x_um: 0.8
  y_um: 0.93
  source: "GF180MCU design manual, 7.12 (note 2) and 7.14 (note 3)"
  guideline: true
  context: "a connection by one contact, between diff or tap or poly and m1"
}
findings {
  hazard: "matched_cuts"
  item: "M1: contact"
  x_um: -0.4
  y_um: 1.485
  value: 0.005
  limit: 0.12
  ratio: 24.0
  unit: "um"
  source: "GF180MCU design manual, 7.12 (CO.6iii) and 7.14 (Vn.3iii and Vn.4iii, of Via1, the first via above a matched device\'s Metal1)"
  guideline: true
  context: "m1 reaches 0.005 um past a contact on its narrowest side"
  at_least: true
  may_equal: true
  devices: "M1"
}
findings {
  hazard: "matched_cuts"
  item: "M2: contact"
  x_um: 0.4
  y_um: 1.485
  value: 0.005
  limit: 0.12
  ratio: 24.0
  unit: "um"
  source: "GF180MCU design manual, 7.12 (CO.6iii) and 7.14 (Vn.3iii and Vn.4iii, of Via1, the first via above a matched device\'s Metal1)"
  guideline: true
  context: "m1 reaches 0.005 um past a contact on its narrowest side"
  at_least: true
  may_equal: true
  devices: "M2"
}
unchecked {
  hazard: "preferred_resistor_currents"
  reason: "GF180MCU\'s design manual states no preferred current for its resistors, only PRES.8\'s and HRES.11\'s limit of 1 mA per um, which the resistor current line holds"
}
unchecked {
  hazard: "high_voltage_wells"
  reason: "GF180MCU marks 5/6 V wells by their devices, with Dualgate (DV.1 to DV.9, which its deck checks), and states no rule by a well\'s voltage"
}
unchecked {
  hazard: "routing_over_resistors"
  reason: "GF180MCU asks it of matched resistors alone, in 10.6.2\'s MP.10 and 5.4 item 3, which the matching test holds by intent"
}
unchecked {
  hazard: "aging"
  reason: "GF180MCU gives qualitative advice on hot carriers, BTI and TDDB, citing R-QR-MI-008, which isn\'t published, and allows a gate excursions above its DC maximum at a duty cycle that TDDB lifetime sets, which it doesn\'t quantify (14.1), so the voltages hold every time point to the DC maximum; its models don\'t age"
}
unchecked {
  hazard: "stress_migration"
  reason: "GF180MCU publishes no rules for stress migration"
}
unchecked {
  hazard: "density_gradients"
  reason: "GF180MCU has no rule for density gradients"
}
unchecked {
  hazard: "self_heating"
  reason: "GF180MCU gives no thermal resistances; it states a design range of -40 to 125 C"
}
unchecked {
  hazard: "substrate_injection"
  reason: "GF180MCU publishes no data on injection into the substrate"
}
checked: "tap_distance"
checked: "well_bias"
checked: "tap_contacts"
checked: "butted_taps"
checked: "source_tap_distance"
checked: "guard_rings"
checked: "u_shaped_diffusion"
checked: "contact_coverage"
checked: "redundant_cuts"
checked: "matched_cuts"
checked: "device_sizes"
checked: "mos_capacitor_area"
checked: "speed_critical_fanout"
estimated {
  hazard: "contact_coverage"
  estimate: "estimated_contact_coverage"
  phrase: "contact coverage"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "the same PDK\'s figure"
  source: "GF180MCU\'s CO.4, CO.1 and CO.2a, a centred column of contacts at CO.2a\'s space"
  missing: "GF180MCU\'s DMF.4 ranks a column of contacts across a source or drain best and a contact at its corner worst, and its DFM.10 warns that a corner contact raises a drain\'s resistance, guidelines without a figure that its deck doesn\'t code; its contact rules, CO.1 to CO.11, bound no diffusion that a contact doesn\'t cover"
  held: 3
}
estimated {
  hazard: "mos_capacitor_area"
  estimate: "estimated_mos_capacitor_area"
  phrase: "MOS capacitors\' gate area"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "a rule of thumb"
  source: "a gate oxide\'s defect density, 0.1 a cm^2, at a yield loss of Ledare\'s"
  missing: "GF180MCU\'s 5.3 item 5 recommends limiting MOS decoupling area. The manual gives neither an area limit nor an oxide defect density."
}
matched_cut_guidelines {
  device: "M1"
  output: "CO.6iii"
  cut {
    x0: -910
    y0: 820
    x1: -690
    y1: 1040
  }
  enclosure_nm: 20
  required_nm: 120
}
matched_cut_guidelines {
  device: "M1"
  output: "CO.6iii"
  cut {
    x0: -110
    y0: 820
    x1: 110
    y1: 1040
  }
  enclosure_nm: 20
  required_nm: 120
}
matched_cut_guidelines {
  device: "M1"
  output: "CO.6iii"
  cut {
    x0: -510
    y0: 1375
    x1: -290
    y1: 1595
  }
  enclosure_nm: 5
  required_nm: 120
}
matched_cut_guidelines {
  device: "M1"
  output: "CO.6iii"
  cut {
    x0: -510
    y0: 1845
    x1: -290
    y1: 2065
  }
  enclosure_nm: 5
  required_nm: 120
}
matched_cut_guidelines {
  device: "M2"
  output: "CO.6iii"
  cut {
    x0: 690
    y0: 820
    x1: 910
    y1: 1040
  }
  enclosure_nm: 20
  required_nm: 120
}
matched_cut_guidelines {
  device: "M2"
  output: "CO.6iii"
  cut {
    x0: 290
    y0: 1375
    x1: 510
    y1: 1595
  }
  enclosure_nm: 5
  required_nm: 120
}
matched_cut_guidelines {
  device: "M2"
  output: "CO.6iii"
  cut {
    x0: 290
    y0: 1845
    x1: 510
    y1: 2065
  }
  enclosure_nm: 5
  required_nm: 120
}
end_pads {
  cell: "matched_cuts_b8c0c1f7cd2f"
  cut {
    layer: "contact"
    net: "g1"
    rect {
      x0: -510
      y0: 1845
      x1: -290
      y1: 2065
    }
  }
  metal: "poly"
  drawn: true
}
end_pads {
  cell: "matched_cuts_b8c0c1f7cd2f"
  cut {
    layer: "contact"
    net: "g2"
    rect {
      x0: 290
      y0: 1845
      x1: 510
      y1: 2065
    }
  }
  metal: "poly"
  drawn: true
}
unstated_least_widths {
  cell: "matched_cuts_b8c0c1f7cd2f"
  net: "b"
  layer: "m1"
  line {
    x0: -115
    y0: 65
    x1: 115
    y1: 1100
  }
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "9",
    },
    ColumnCase {
        test: "test_the_matched_cuts_are_counted_by_device_and_cut_layer",
        column: "signoff",
        variant: r#"name: "v"
signoff {
cell: "matched_cuts_b8c0c1f7cd2f"
pdk: "gf180mcuD"
findings {
  hazard: "tap_distance"
  item: "M1"
  x_um: -0.98
  y_um: 1.11
  value: 0.8364358911476719
  limit: 20.0
  ratio: 0.04182179455738359
  unit: "um"
  source: "GF180MCU design manual, 7.5 (DF.13 and DF.14) and 14.3.1 (LU.3 and LU.4)"
  context: "no n-well near n-diffusion within 50 um"
  well_space_um: inf
  devices: "M1"
}
findings {
  hazard: "well_bias"
  item: "M1"
  source: "GF180MCU design manual, 14.3.1 (LU.9 and LU.10)"
  guideline: true
  context: "its body, the substrate, on b, no port; LU.10 asks for a GROUND port\'s net"
  devices: "M1"
  nets: "b"
}
findings {
  hazard: "well_bias"
  item: "M2"
  source: "GF180MCU design manual, 14.3.1 (LU.9 and LU.10)"
  guideline: true
  context: "its body, the substrate, on b, no port; LU.10 asks for a GROUND port\'s net"
  devices: "M2"
  nets: "b"
}
findings {
  hazard: "tap_contacts"
  item: "substrate"
  value: 96.03174603174604
  limit: 3.0
  ratio: 0.0312396694214876
  unit: "%"
  source: "GF180MCU design manual, 14.3.1 (LU.7)"
  guideline: true
  context: "4 contacts of 0.1936 um^2 on its taps, against 0.2016 um^2 of channels"
  at_least: true
}
findings {
  hazard: "butted_taps"
  item: "M1"
  x_um: -0.98
  y_um: 0.93
  source: "GF180MCU design manual, 14.3.1 (LU.8) and 14.3.4 item 3"
  guideline: true
  context: "its source on b, its body\'s net, stands at its row\'s left end, where the rows can butt a tap, and none butts it there; LU.8 asks for a butted tap wherever possible"
  devices: "M1"
}
findings {
  hazard: "butted_taps"
  item: "M2"
  x_um: 0.98
  y_um: 0.93
  source: "GF180MCU design manual, 14.3.1 (LU.8) and 14.3.4 item 3"
  guideline: true
  context: "its source on b, its body\'s net, stands at its row\'s right end, where the rows can butt a tap, and none butts it there; LU.8 asks for a butted tap wherever possible"
  devices: "M2"
}
findings {
  hazard: "contact_coverage"
  item: "b: diff"
  x_um: 0.0
  y_um: 0.785
  value: 0.07
  limit: 0.305
  ratio: 0.2295081967213115
  unit: "um"
  source: "GF180MCU design manual, 5.2 (DMF.4 and DFM.10)"
  guideline: true
  estimate: "estimated_contact_coverage"
}
findings {
  hazard: "contact_coverage"
  item: "d1: diff"
  x_um: -0.76
  y_um: 0.785
  value: 0.07
  limit: 0.305
  ratio: 0.2295081967213115
  unit: "um"
  source: "GF180MCU design manual, 5.2 (DMF.4 and DFM.10)"
  guideline: true
  estimate: "estimated_contact_coverage"
}
findings {
  hazard: "contact_coverage"
  item: "d2: diff"
  x_um: 0.76
  y_um: 0.785
  value: 0.07
  limit: 0.305
  ratio: 0.2295081967213115
  unit: "um"
  source: "GF180MCU design manual, 5.2 (DMF.4 and DFM.10)"
  guideline: true
  estimate: "estimated_contact_coverage"
}
findings {
  hazard: "redundant_cuts"
  item: "b: contact"
  x_um: 0.0
  y_um: 0.93
  source: "GF180MCU design manual, 7.12 (note 2) and 7.14 (note 3)"
  guideline: true
  context: "a connection by one contact, between diff or tap or poly and m1"
}
findings {
  hazard: "redundant_cuts"
  item: "d1: contact"
  x_um: -0.8
  y_um: 0.93
  source: "GF180MCU design manual, 7.12 (note 2) and 7.14 (note 3)"
  guideline: true
  context: "a connection by one contact, between diff or tap or poly and m1"
}
findings {
  hazard: "redundant_cuts"
  item: "d2: contact"
  x_um: 0.8
  y_um: 0.93
  source: "GF180MCU design manual, 7.12 (note 2) and 7.14 (note 3)"
  guideline: true
  context: "a connection by one contact, between diff or tap or poly and m1"
}
unchecked {
  hazard: "preferred_resistor_currents"
  reason: "GF180MCU\'s design manual states no preferred current for its resistors, only PRES.8\'s and HRES.11\'s limit of 1 mA per um, which the resistor current line holds"
}
unchecked {
  hazard: "high_voltage_wells"
  reason: "GF180MCU marks 5/6 V wells by their devices, with Dualgate (DV.1 to DV.9, which its deck checks), and states no rule by a well\'s voltage"
}
unchecked {
  hazard: "routing_over_resistors"
  reason: "GF180MCU asks it of matched resistors alone, in 10.6.2\'s MP.10 and 5.4 item 3, which the matching test holds by intent"
}
unchecked {
  hazard: "aging"
  reason: "GF180MCU gives qualitative advice on hot carriers, BTI and TDDB, citing R-QR-MI-008, which isn\'t published, and allows a gate excursions above its DC maximum at a duty cycle that TDDB lifetime sets, which it doesn\'t quantify (14.1), so the voltages hold every time point to the DC maximum; its models don\'t age"
}
unchecked {
  hazard: "stress_migration"
  reason: "GF180MCU publishes no rules for stress migration"
}
unchecked {
  hazard: "density_gradients"
  reason: "GF180MCU has no rule for density gradients"
}
unchecked {
  hazard: "self_heating"
  reason: "GF180MCU gives no thermal resistances; it states a design range of -40 to 125 C"
}
unchecked {
  hazard: "substrate_injection"
  reason: "GF180MCU publishes no data on injection into the substrate"
}
checked: "tap_distance"
checked: "well_bias"
checked: "tap_contacts"
checked: "butted_taps"
checked: "source_tap_distance"
checked: "guard_rings"
checked: "u_shaped_diffusion"
checked: "contact_coverage"
checked: "redundant_cuts"
checked: "matched_cuts"
checked: "device_sizes"
checked: "mos_capacitor_area"
checked: "speed_critical_fanout"
estimated {
  hazard: "contact_coverage"
  estimate: "estimated_contact_coverage"
  phrase: "contact coverage"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "the same PDK\'s figure"
  source: "GF180MCU\'s CO.4, CO.1 and CO.2a, a centred column of contacts at CO.2a\'s space"
  missing: "GF180MCU\'s DMF.4 ranks a column of contacts across a source or drain best and a contact at its corner worst, and its DFM.10 warns that a corner contact raises a drain\'s resistance, guidelines without a figure that its deck doesn\'t code; its contact rules, CO.1 to CO.11, bound no diffusion that a contact doesn\'t cover"
  held: 3
}
estimated {
  hazard: "mos_capacitor_area"
  estimate: "estimated_mos_capacitor_area"
  phrase: "MOS capacitors\' gate area"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "a rule of thumb"
  source: "a gate oxide\'s defect density, 0.1 a cm^2, at a yield loss of Ledare\'s"
  missing: "GF180MCU\'s 5.3 item 5 recommends limiting MOS decoupling area. The manual gives neither an area limit nor an oxide defect density."
}
matched_cut_guidelines {
  device: "M1"
  output: "CO.6iii"
  cut {
    x0: -910
    y0: 820
    x1: -690
    y1: 1040
  }
  enclosure_nm: 20
  required_nm: 120
}
matched_cut_guidelines {
  device: "M1"
  output: "CO.6iii"
  cut {
    x0: -110
    y0: 820
    x1: 110
    y1: 1040
  }
  enclosure_nm: 20
  required_nm: 120
}
matched_cut_guidelines {
  device: "M1"
  output: "CO.6iii"
  cut {
    x0: -510
    y0: 1375
    x1: -290
    y1: 1595
  }
  enclosure_nm: 5
  required_nm: 120
}
matched_cut_guidelines {
  device: "M1"
  output: "CO.6iii"
  cut {
    x0: -510
    y0: 1845
    x1: -290
    y1: 2065
  }
  enclosure_nm: 5
  required_nm: 120
}
matched_cut_guidelines {
  device: "M2"
  output: "CO.6iii"
  cut {
    x0: 690
    y0: 820
    x1: 910
    y1: 1040
  }
  enclosure_nm: 20
  required_nm: 120
}
matched_cut_guidelines {
  device: "M2"
  output: "CO.6iii"
  cut {
    x0: 290
    y0: 1375
    x1: 510
    y1: 1595
  }
  enclosure_nm: 5
  required_nm: 120
}
matched_cut_guidelines {
  device: "M2"
  output: "CO.6iii"
  cut {
    x0: 290
    y0: 1845
    x1: 510
    y1: 2065
  }
  enclosure_nm: 5
  required_nm: 120
}
end_pads {
  cell: "matched_cuts_b8c0c1f7cd2f"
  cut {
    layer: "contact"
    net: "g1"
    rect {
      x0: -510
      y0: 1845
      x1: -290
      y1: 2065
    }
  }
  metal: "poly"
  drawn: true
}
end_pads {
  cell: "matched_cuts_b8c0c1f7cd2f"
  cut {
    layer: "contact"
    net: "g2"
    rect {
      x0: 290
      y0: 1845
      x1: 510
      y1: 2065
    }
  }
  metal: "poly"
  drawn: true
}
unstated_least_widths {
  cell: "matched_cuts_b8c0c1f7cd2f"
  net: "b"
  layer: "m1"
  line {
    x0: -115
    y0: 65
    x1: 115
    y1: 1100
  }
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "7",
    },
    ColumnCase {
        test: "test_the_matched_cuts_are_counted_by_device_and_cut_layer",
        column: "signoff",
        variant: r#"name: "v"
signoff {
cell: "matched_cuts_ed2283e02f2a"
pdk: "sky130A"
findings {
  hazard: "tap_distance"
  item: "M1"
  x_um: -0.61
  y_um: 0.86
  value: 0.714370352128362
  limit: 6.0
  ratio: 0.119061725354727
  unit: "um"
  source: "SkyWater\'s layer table, areaid.ld (81:14): 6 um outside it"
  devices: "M1"
}
findings {
  hazard: "well_bias"
  item: "M1"
  source: "GF180MCU design manual, 14.3.1 (LU.9 and LU.10)"
  guideline: true
  context: "its body, the substrate, on b, no port; LU.10 asks for a GROUND port\'s net"
  estimate: "estimated_well_bias"
  devices: "M1"
  nets: "b"
}
findings {
  hazard: "well_bias"
  item: "M2"
  source: "GF180MCU design manual, 14.3.1 (LU.9 and LU.10)"
  guideline: true
  context: "its body, the substrate, on b, no port; LU.10 asks for a GROUND port\'s net"
  estimate: "estimated_well_bias"
  devices: "M2"
  nets: "b"
}
findings {
  hazard: "tap_contacts"
  item: "substrate"
  value: 68.80952380952381
  limit: 3.0
  ratio: 0.04359861591695502
  unit: "%"
  source: "GF180MCU design manual, 14.3.1 (LU.7)"
  guideline: true
  context: "3 contacts of 0.0867 um^2 on its taps, against 0.126 um^2 of channels"
  at_least: true
  estimate: "estimated_tap_contacts"
}
findings {
  hazard: "contact_coverage"
  item: "b: diff"
  x_um: 0.0
  y_um: 0.5025
  value: 0.125
  limit: 5.7
  ratio: 0.021929824561403508
  unit: "um"
  source: "SkyWater\'s periphery rules, licon.12 and li.2"
  guideline: true
}
findings {
  hazard: "contact_coverage"
  item: "b: li"
  x_um: -0.17
  y_um: 0.085
  value: 1.0
  limit: 10.0
  ratio: 0.1
  unit: "squares"
  source: "SkyWater\'s periphery rules, licon.12 and li.2"
  guideline: true
  context: "over the li\'s width"
}
findings {
  hazard: "redundant_cuts"
  item: "b: mcon"
  x_um: 0.0
  y_um: 0.65
  source: "SkyWater\'s periphery rules, x.18"
  guideline: true
  context: "a connection by one mcon, between li and m1"
}
findings {
  hazard: "redundant_cuts"
  item: "d1: mcon"
  x_um: -0.485
  y_um: 0.65
  source: "SkyWater\'s periphery rules, x.18"
  guideline: true
  context: "a connection by one mcon, between li and m1"
}
findings {
  hazard: "redundant_cuts"
  item: "d2: mcon"
  x_um: 0.485
  y_um: 0.65
  source: "SkyWater\'s periphery rules, x.18"
  guideline: true
  context: "a connection by one mcon, between li and m1"
}
findings {
  hazard: "matched_cuts"
  item: "M1: mcon"
  x_um: -0.485
  y_um: 0.65
  limit: 0.12
  ratio: inf
  unit: "um"
  source: "SkyWater\'s criteria page, Table 4, \"Physical Criteria\" (assumptions/04-physical.csv, line 45): TCONOVLP, of the mcons between a matched device\'s li and its m1"
  guideline: true
  context: "li reaches 0 um past a mcon on its narrowest side"
  at_least: true
  may_equal: true
  devices: "M1"
}
findings {
  hazard: "matched_cuts"
  item: "M2: mcon"
  x_um: 0.485
  y_um: 0.65
  limit: 0.12
  ratio: inf
  unit: "um"
  source: "SkyWater\'s criteria page, Table 4, \"Physical Criteria\" (assumptions/04-physical.csv, line 45): TCONOVLP, of the mcons between a matched device\'s li and its m1"
  guideline: true
  context: "li reaches 0 um past a mcon on its narrowest side"
  at_least: true
  may_equal: true
  devices: "M2"
}
unchecked {
  hazard: "poly_currents"
  reason: "SkyWater publishes no current limit for poly: periphery rule x.4 leaves electromigration to electrical design rules that it doesn\'t publish, and its standard cells\' tech LEF, the source of its metals\' limits, has no poly layer"
}
unchecked {
  hazard: "narrow_poly"
  reason: "SkyWater\'s published rules state no guideline on narrow poly whose DC drop is critical"
}
unchecked {
  hazard: "hot_carriers"
  reason: "SkyWater\'s published rules state no guideline on a least-length FET\'s hot carriers"
}
unchecked {
  hazard: "butted_taps"
  reason: "SkyWater publishes no guideline on butted taps: its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
}
unchecked {
  hazard: "guard_rings"
  reason: "SkyWater publishes no guideline on a guard ring\'s contacts or width: its rules name guard rings only for its BJTs, and its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
}
unchecked {
  hazard: "u_shaped_diffusion"
  reason: "SkyWater publishes no rule or guideline on U-shaped diffusion"
}
unchecked {
  hazard: "source_tap_distance"
  reason: "SkyWater publishes no guideline on a source\'s distance to its taps: its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
}
unchecked {
  hazard: "aging"
  reason: "SkyWater gives no figure for hot carriers, BTI or TDDB, and its models don\'t age"
}
unchecked {
  hazard: "stress_migration"
  reason: "SkyWater publishes no rules for stress migration"
}
unchecked {
  hazard: "density_gradients"
  reason: "SkyWater has no rule for density gradients"
}
unchecked {
  hazard: "self_heating"
  reason: "SkyWater gives no thermal resistances"
}
unchecked {
  hazard: "substrate_injection"
  reason: "SkyWater publishes no data on injection into the substrate"
}
checked: "tap_distance"
checked: "well_bias"
checked: "tap_contacts"
checked: "contact_coverage"
checked: "redundant_cuts"
checked: "matched_cuts"
checked: "routing_over_resistors"
checked: "device_sizes"
checked: "mos_capacitor_area"
checked: "speed_critical_fanout"
estimated {
  hazard: "well_bias"
  estimate: "estimated_well_bias"
  phrase: "well bias"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "another PDK\'s rule"
  source: "GF180MCU\'s LU.9 and LU.10"
  missing: "SkyWater\'s latch-up rules are under NDA (known_issues, \"Latchup and soft design rules\")"
  held: 2
}
estimated {
  hazard: "tap_contacts"
  estimate: "estimated_tap_contacts"
  phrase: "tap contacts"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "another PDK\'s rule"
  source: "GF180MCU\'s LU.7"
  missing: "SkyWater publishes no guideline on a tap\'s contacts: its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
  held: 1
}
estimated {
  hazard: "mos_capacitor_area"
  estimate: "estimated_mos_capacitor_area"
  phrase: "MOS capacitors\' gate area"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "a rule of thumb"
  source: "a gate oxide\'s defect density, 0.1 a cm^2, at a yield loss of Ledare\'s"
  missing: "SkyWater gives no guideline on a MOS capacitor\'s gate area, nor a defect density of its gate oxide"
}
estimated {
  hazard: "speed_critical_fanout"
  estimate: "estimated_speed_critical_fanout"
  phrase: "speed-critical fanout"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "another PDK\'s rule"
  source: "GF180MCU\'s 14.1.4.1 c"
  missing: "SkyWater gives no guideline on a net\'s fanout, nor on hot carriers"
}
unstated_least_widths {
  cell: "matched_cuts_ed2283e02f2a"
  net: "b"
  layer: "m1"
  line {
    x0: -70
    y0: 15
    x1: 70
    y1: 795
  }
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "7",
    },
    ColumnCase {
        test: "test_the_matched_cuts_are_counted_by_device_and_cut_layer",
        column: "signoff",
        variant: r#"name: "v"
signoff {
cell: "matched_cuts_ed2283e02f2a"
pdk: "sky130A"
findings {
  hazard: "tap_distance"
  item: "M1"
  x_um: -0.61
  y_um: 0.86
  value: 0.714370352128362
  limit: 6.0
  ratio: 0.119061725354727
  unit: "um"
  source: "SkyWater\'s layer table, areaid.ld (81:14): 6 um outside it"
  devices: "M1"
}
findings {
  hazard: "well_bias"
  item: "M1"
  source: "GF180MCU design manual, 14.3.1 (LU.9 and LU.10)"
  guideline: true
  context: "its body, the substrate, on b, no port; LU.10 asks for a GROUND port\'s net"
  estimate: "estimated_well_bias"
  devices: "M1"
  nets: "b"
}
findings {
  hazard: "well_bias"
  item: "M2"
  source: "GF180MCU design manual, 14.3.1 (LU.9 and LU.10)"
  guideline: true
  context: "its body, the substrate, on b, no port; LU.10 asks for a GROUND port\'s net"
  estimate: "estimated_well_bias"
  devices: "M2"
  nets: "b"
}
findings {
  hazard: "tap_contacts"
  item: "substrate"
  value: 68.80952380952381
  limit: 3.0
  ratio: 0.04359861591695502
  unit: "%"
  source: "GF180MCU design manual, 14.3.1 (LU.7)"
  guideline: true
  context: "3 contacts of 0.0867 um^2 on its taps, against 0.126 um^2 of channels"
  at_least: true
  estimate: "estimated_tap_contacts"
}
findings {
  hazard: "contact_coverage"
  item: "b: diff"
  x_um: 0.0
  y_um: 0.5025
  value: 0.125
  limit: 5.7
  ratio: 0.021929824561403508
  unit: "um"
  source: "SkyWater\'s periphery rules, licon.12 and li.2"
  guideline: true
}
findings {
  hazard: "contact_coverage"
  item: "b: li"
  x_um: -0.17
  y_um: 0.085
  value: 1.0
  limit: 10.0
  ratio: 0.1
  unit: "squares"
  source: "SkyWater\'s periphery rules, licon.12 and li.2"
  guideline: true
  context: "over the li\'s width"
}
findings {
  hazard: "redundant_cuts"
  item: "b: mcon"
  x_um: 0.0
  y_um: 0.65
  source: "SkyWater\'s periphery rules, x.18"
  guideline: true
  context: "a connection by one mcon, between li and m1"
}
findings {
  hazard: "redundant_cuts"
  item: "d1: mcon"
  x_um: -0.485
  y_um: 0.65
  source: "SkyWater\'s periphery rules, x.18"
  guideline: true
  context: "a connection by one mcon, between li and m1"
}
findings {
  hazard: "redundant_cuts"
  item: "d2: mcon"
  x_um: 0.485
  y_um: 0.65
  source: "SkyWater\'s periphery rules, x.18"
  guideline: true
  context: "a connection by one mcon, between li and m1"
}
unchecked {
  hazard: "poly_currents"
  reason: "SkyWater publishes no current limit for poly: periphery rule x.4 leaves electromigration to electrical design rules that it doesn\'t publish, and its standard cells\' tech LEF, the source of its metals\' limits, has no poly layer"
}
unchecked {
  hazard: "narrow_poly"
  reason: "SkyWater\'s published rules state no guideline on narrow poly whose DC drop is critical"
}
unchecked {
  hazard: "hot_carriers"
  reason: "SkyWater\'s published rules state no guideline on a least-length FET\'s hot carriers"
}
unchecked {
  hazard: "butted_taps"
  reason: "SkyWater publishes no guideline on butted taps: its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
}
unchecked {
  hazard: "guard_rings"
  reason: "SkyWater publishes no guideline on a guard ring\'s contacts or width: its rules name guard rings only for its BJTs, and its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
}
unchecked {
  hazard: "u_shaped_diffusion"
  reason: "SkyWater publishes no rule or guideline on U-shaped diffusion"
}
unchecked {
  hazard: "source_tap_distance"
  reason: "SkyWater publishes no guideline on a source\'s distance to its taps: its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
}
unchecked {
  hazard: "aging"
  reason: "SkyWater gives no figure for hot carriers, BTI or TDDB, and its models don\'t age"
}
unchecked {
  hazard: "stress_migration"
  reason: "SkyWater publishes no rules for stress migration"
}
unchecked {
  hazard: "density_gradients"
  reason: "SkyWater has no rule for density gradients"
}
unchecked {
  hazard: "self_heating"
  reason: "SkyWater gives no thermal resistances"
}
unchecked {
  hazard: "substrate_injection"
  reason: "SkyWater publishes no data on injection into the substrate"
}
checked: "tap_distance"
checked: "well_bias"
checked: "tap_contacts"
checked: "contact_coverage"
checked: "redundant_cuts"
checked: "matched_cuts"
checked: "routing_over_resistors"
checked: "device_sizes"
checked: "mos_capacitor_area"
checked: "speed_critical_fanout"
estimated {
  hazard: "well_bias"
  estimate: "estimated_well_bias"
  phrase: "well bias"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "another PDK\'s rule"
  source: "GF180MCU\'s LU.9 and LU.10"
  missing: "SkyWater\'s latch-up rules are under NDA (known_issues, \"Latchup and soft design rules\")"
  held: 2
}
estimated {
  hazard: "tap_contacts"
  estimate: "estimated_tap_contacts"
  phrase: "tap contacts"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "another PDK\'s rule"
  source: "GF180MCU\'s LU.7"
  missing: "SkyWater publishes no guideline on a tap\'s contacts: its latch-up rules beyond the tap distance are under NDA (known_issues, \"Latchup and soft design rules\")"
  held: 1
}
estimated {
  hazard: "mos_capacitor_area"
  estimate: "estimated_mos_capacitor_area"
  phrase: "MOS capacitors\' gate area"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "a rule of thumb"
  source: "a gate oxide\'s defect density, 0.1 a cm^2, at a yield loss of Ledare\'s"
  missing: "SkyWater gives no guideline on a MOS capacitor\'s gate area, nor a defect density of its gate oxide"
}
estimated {
  hazard: "speed_critical_fanout"
  estimate: "estimated_speed_critical_fanout"
  phrase: "speed-critical fanout"
  firmness: "Ledare\'s rough estimate"
  estimated: "Ledare\'s roughly estimated"
  basis: "another PDK\'s rule"
  source: "GF180MCU\'s 14.1.4.1 c"
  missing: "SkyWater gives no guideline on a net\'s fanout, nor on hot carriers"
}
unstated_least_widths {
  cell: "matched_cuts_ed2283e02f2a"
  net: "b"
  layer: "m1"
  line {
    x0: -70
    y0: 15
    x1: 70
    y1: 795
  }
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "5",
    },
    ColumnCase {
        test: "test_what_keeps_the_checks_from_measuring_is_their_error",
        column: "signoff",
        variant: r#"name: "v"
signoff {
cell: "inverter_9cdce268eb0c"
pdk: "gf180mcuD"
errors {
  reason: "ValueError: the cells are of inverter_9cdce268eb0c, the circuit of inverter_2edc2e07017b"
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        test: "test_what_keeps_the_checks_from_measuring_is_their_error",
        column: "signoff",
        variant: r#"name: "v"
signoff {
cell: "no_such_module"
pdk: "gf180mcuD"
errors {
  reason: "KeyError: \'no_such_module\'"
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "error",
    },
    ColumnCase {
        test: "test_symmetry_counts_rules_compared",
        column: "sym",
        variant: r#"name: "v"
symmetry {
groups {
  group: "C1/C2"
  not_checked: "not compared yet"
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "-",
    },
    ColumnCase {
        test: "test_symmetry_counts_rules_compared",
        column: "sym",
        variant: r#"name: "v"
symmetry {
groups {
  group: "M1/M2"
  rules {
    rule: "same coupling"
  }
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "-",
    },
    ColumnCase {
        test: "test_symmetry_counts_rules_compared",
        column: "sym",
        variant: r#"name: "v"
symmetry {
symmetric: true
groups {
  group: "C1/C2"
  not_checked: "not compared yet"
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "ok",
    },
    ColumnCase {
        test: "test_symmetry_counts_rules_compared",
        column: "sym",
        variant: r#"name: "v"
symmetry {
groups {
  group: "M1/M2"
  rules {
    rule: "same drops"
    compared: 2
  }
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "ok",
    },
    ColumnCase {
        test: "test_symmetry_counts_rules_compared",
        column: "sym",
        variant: r#"name: "v"
symmetry {
groups {
  group: "M0/M1/M2"
  rules {
    rule: "same drops"
    compared: 4
    shortfalls {
      net: "vss"
    }
    shortfalls {
      net: "ibias"
    }
  }
  rules {
    rule: "same coupling"
    compared: 2
    shortfalls {
      net: "ibias"
    }
  }
}
groups {
  group: "M1/M2"
  rules {
    rule: "same drops"
    compared: 2
  }
  rules {
    rule: "same coupling"
  }
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "2 short",
    },
    ColumnCase {
        test: "test_symmetry_counts_rules_compared",
        column: "sym",
        variant: r#"name: "v"
symmetry {
groups {
  group: "M1/M2"
  rules {
    rule: "same drops"
    not_checked: "no operating point"
  }
}
}
"#,
        pool: &[],
        figures: &[],
        shown: "1 unchecked",
    },
    ColumnCase {
        test: "test_symmetry_counts_rules_compared",
        column: "sym",
        variant: r#"name: "v"
symmetry {
symmetric: true
mismatches {
  quantity: "q"
}
mismatches {
  quantity: "q"
}
mismatches {
  quantity: "q"
}
groups {
  group: "M1/M2"
  rules {
    rule: "same drops"
    not_checked: "no operating point"
  }
  rules {
    rule: "same coupling"
    compared: 2
    shortfalls {
      net: "ibias"
    }
  }
}
}
"#,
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
