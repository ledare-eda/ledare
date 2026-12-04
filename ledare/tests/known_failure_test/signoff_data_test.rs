// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Verifies the `LedareSignoffData` build action (`name_<pdk>_signoff_data`)
//! on Ledare's own fixtures (`unfinished` on two PDKs, and `mismatched` on
//! `gf180mcuD`):
//! - Each built `.binpb` decodes as `SignoffTable` and contains only its own
//!   PDK's `ProcessTable`.
//! - Its `ProcessTable` (and `target` / `block`) is message-for-message
//!   identical to what `//ledare/signoff/table:signoff_table` composes for
//!   that PDK.
//! - Data builds for both an unfinished block and a block failing checks on
//!   purpose, carrying their `NOT_OK` lines.
//! - `//ledare/signoff/table:signoff_data` writes nothing to stdout.

use std::path::PathBuf;
use std::process::Command;

use buffa::Message;
use runfiles::Runfiles;
use signoff_table_rust_proto::ledare::signoff::table::{Rating, SignoffTable};

fn locate(rf: &Runfiles, env_var: &str) -> PathBuf {
    let rlocation = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} is set"));
    rf.rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{rlocation} not in runfiles"))
}

fn read_table(path: &PathBuf) -> SignoffTable {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    SignoffTable::decode_from_slice(&bytes)
        .unwrap_or_else(|e| panic!("decode {}: {e}", path.display()))
}

fn assert_introduction(table: &SignoffTable, expect_estimates: bool, expect_own_transients: bool) {
    let has_estimates = table
        .processes
        .iter()
        .flat_map(|p| &p.parts)
        .flat_map(|part| &part.lines)
        .any(|line| line.rests_on_figure);
    let has_own_transients = table
        .processes
        .iter()
        .flat_map(|p| &p.parts)
        .flat_map(|part| &part.lines)
        .any(|line| line.own_transients);
    assert_eq!(has_estimates, expect_estimates);
    assert_eq!(has_own_transients, expect_own_transients);
    let expected_len = 1 + usize::from(expect_estimates) + usize::from(expect_own_transients);
    assert_eq!(
        table.introduction.len(),
        expected_len,
        "unexpected introduction parts: {:?}",
        table.introduction
    );
    assert!(
        table.introduction[0].starts_with("A line per check that a foundry's sign-off asks"),
        "unexpected base intro: {:?}",
        table.introduction[0]
    );
    let mut next = 1;
    if expect_estimates {
        assert!(
            table.introduction[next].starts_with("A line against the PDK package's estimate"),
            "unexpected estimates intro: {:?}",
            table.introduction[next]
        );
        next += 1;
    }
    if expect_own_transients {
        assert!(
            table.introduction[next]
                .starts_with("A line with transients against the block's own figure"),
            "unexpected own-transients intro: {:?}",
            table.introduction[next]
        );
    }
}

fn run_table_data(rf: &Runfiles, target: &str, args_env: &str, out_name: &str) -> SignoffTable {
    let bin = locate(rf, "SIGNOFF_TABLE_BIN");
    let args_rlocation = std::env::var(args_env).expect("args env set");
    let tmp = PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"));
    let out = tmp.join(out_name);
    let root = std::env::var("RUNFILES_DIR")
        .or_else(|_| std::env::var("TEST_SRCDIR"))
        .expect("runfiles root");
    let output = Command::new(&bin)
        .arg(format!("--target={target}"))
        .arg(format!("--data={}", out.display()))
        .arg(format!("@{args_rlocation}"))
        .env("RUNFILES_DIR", &root)
        .output()
        .expect("run signoff_table");
    assert!(
        output.status.success(),
        "signoff_table failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    read_table(&out)
}

#[test]
fn action_data_matches_table_binary_for_unfinished_two_pdk_fixture() {
    let rf = Runfiles::create().expect("runfiles");
    let target = "//ledare/tests/known_failure_test:unfinished_signoff_table";
    let block = "//ledare/tests/known_failure_test:unfinished";

    let full = run_table_data(&rf, target, "UNFINISHED_ARGS", "unfinished_full.binpb");
    assert_eq!(full.processes.len(), 2);
    assert_introduction(&full, true, false);

    let gf180 = read_table(&locate(&rf, "UNFINISHED_GF180_DATA"));
    assert_eq!(gf180.target, target);
    assert_eq!(gf180.block, block);
    assert_eq!(gf180.introduction, full.introduction);
    assert_introduction(&gf180, true, false);
    assert_eq!(gf180.processes.len(), 1);
    assert_eq!(gf180.processes[0].pdk, "gf180mcuD");
    assert_eq!(
        gf180.processes[0],
        *full
            .processes
            .iter()
            .find(|p| p.pdk == "gf180mcuD")
            .expect("gf180mcuD in table")
    );
    // Unfinished on gf180mcuD: DRC, Antenna, Tap distance and Spec are Not OK.
    let not_ok: Vec<&str> = gf180.processes[0]
        .parts
        .iter()
        .flat_map(|part| &part.lines)
        .filter(|line| line.rating.as_known() == Some(Rating::NOT_OK))
        .map(|line| line.key.as_str())
        .collect();
    for expected in ["drc", "antenna", "tap_distance", "spec"] {
        assert!(
            not_ok.contains(&expected),
            "expected {expected} to be NOT_OK on unfinished gf180mcuD, got {not_ok:?}"
        );
    }

    let sky130 = read_table(&locate(&rf, "UNFINISHED_SKY130_DATA"));
    assert_eq!(sky130.target, target);
    assert_eq!(sky130.block, block);
    assert_eq!(sky130.introduction, full.introduction);
    assert_introduction(&sky130, true, false);
    assert_eq!(sky130.processes.len(), 1);
    assert_eq!(sky130.processes[0].pdk, "sky130A");
    assert_eq!(
        sky130.processes[0],
        *full
            .processes
            .iter()
            .find(|p| p.pdk == "sky130A")
            .expect("sky130A in table")
    );
}

#[test]
fn action_data_matches_table_binary_for_mismatched_fixture() {
    let rf = Runfiles::create().expect("runfiles");
    let target = "//ledare/tests/known_failure_test:mismatched_signoff_table";
    let block = "//ledare/tests/known_failure_test:mismatched";

    let full = run_table_data(&rf, target, "MISMATCHED_ARGS", "mismatched_full.binpb");
    assert_eq!(full.processes.len(), 1);

    let gf180 = read_table(&locate(&rf, "MISMATCHED_GF180_DATA"));
    assert_eq!(gf180.target, target);
    assert_eq!(gf180.block, block);
    assert_eq!(gf180, full);
    assert_introduction(&gf180, true, false);

    let not_ok: Vec<&str> = gf180.processes[0]
        .parts
        .iter()
        .flat_map(|part| &part.lines)
        .filter(|line| line.rating.as_known() == Some(Rating::NOT_OK))
        .map(|line| line.key.as_str())
        .collect();
    assert!(not_ok.contains(&"matching"), "got {not_ok:?}");
    assert!(not_ok.contains(&"symmetry"), "got {not_ok:?}");
}

#[test]
fn signoff_data_binary_writes_nothing_to_stdout() {
    let rf = Runfiles::create().expect("runfiles");
    let bin = locate(&rf, "SIGNOFF_DATA_BIN");
    let args_rlocation = std::env::var("UNFINISHED_ARGS").expect("UNFINISHED_ARGS");
    let tmp = PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"));
    let out = tmp.join("direct_sky130A.binpb");
    let root = std::env::var("RUNFILES_DIR")
        .or_else(|_| std::env::var("TEST_SRCDIR"))
        .expect("runfiles root");
    let output = Command::new(&bin)
        .arg("--target=//ledare/tests/known_failure_test:unfinished_signoff_table")
        .arg(format!("--data={}", out.display()))
        .arg("--only-process=sky130A")
        .arg(format!("@{args_rlocation}"))
        .env("RUNFILES_DIR", &root)
        .output()
        .expect("run signoff_data");
    assert!(
        output.status.success(),
        "signoff_data failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.is_empty(),
        "signoff_data must never print markdown to stdout, got: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let direct = read_table(&out);
    let action = read_table(&locate(&rf, "UNFINISHED_SKY130_DATA"));
    assert_eq!(direct, action);
}
