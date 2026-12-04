// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end test (step 2.9) for a PDK listing `voltages` and
//! `electromigration_pool` without the `electromigration` check or
//! `channel_pool`: verifies the voltage report actually measures devices from
//! the simulated electromigration pool and the wired judge produces one passed
//! JUnit case (`voltages`).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use buffa::Message;
use runfiles::{Runfiles, rlocation};
use voltages_report_rust_proto::ledare::VoltagesReport;

fn runfile_path(rlocation_path: &str) -> PathBuf {
    let rf = Runfiles::create().expect("create runfiles");
    rlocation!(rf, rlocation_path).expect("resolve runfile path")
}

#[test]
fn voltages_report_measures_devices_without_electromigration_check() {
    let report_rloc = std::env::var("VOLTAGES_REPORT").expect("missing VOLTAGES_REPORT");
    let bytes = fs::read(runfile_path(&report_rloc)).expect("read voltages report");
    let report = VoltagesReport::decode_from_slice(&bytes).expect("decode VoltagesReport");

    assert_eq!(report.error, "", "unexpected voltages report error");
    assert_eq!(
        report.unchecked, "",
        "voltages check must run rather than be unchecked"
    );
    assert_eq!(
        report.device_count, 2,
        "inverter fixture must have 2 MOSFET devices"
    );
    assert_eq!(
        report.states,
        vec!["low".to_string()],
        "voltages check must read the simulated DC state"
    );
    assert!(
        !report.terminals.is_empty(),
        "voltages check must measure device terminal voltages from the electromigration pool"
    );
}

#[test]
fn wired_judge_runs_single_voltages_case() {
    let judge_rloc = std::env::var("JUDGE_BIN").expect("missing JUDGE_BIN");
    let args_rloc = std::env::var("SIGNOFF_ARGS").expect("missing SIGNOFF_ARGS");
    let judge_bin = runfile_path(&judge_rloc);
    let root = std::env::var("RUNFILES_DIR")
        .or_else(|_| std::env::var("TEST_SRCDIR"))
        .expect("runfiles root");
    let tmp = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let work = tmp.join("voltages_pool_judge");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    let xml_path = work.join("test.xml");
    let outputs_dir = work.join("outputs");
    fs::create_dir_all(&outputs_dir).unwrap();

    let out = Command::new(&judge_bin)
        .arg(format!("@{args_rloc}"))
        .env("RUNFILES_DIR", &root)
        .env("XML_OUTPUT_FILE", &xml_path)
        .env("TEST_UNDECLARED_OUTPUTS_DIR", &outputs_dir)
        .env_remove("TESTBRIDGE_TEST_ONLY")
        .output()
        .expect("run signoff judge");
    assert_eq!(
        out.status.code(),
        Some(0),
        "judge failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );

    let xml = fs::read_to_string(&xml_path).expect("read test.xml");
    let doc = roxmltree::Document::parse(&xml).expect("parse JUnit XML");
    let suite = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("testsuite"))
        .expect("testsuite");
    let mut outcomes = BTreeMap::new();
    for tc in suite.children().filter(|n| n.has_tag_name("testcase")) {
        let name = tc.attribute("name").unwrap().to_owned();
        let status = if tc.children().any(|n| n.has_tag_name("failure")) {
            "failure"
        } else if tc.children().any(|n| n.has_tag_name("error")) {
            "error"
        } else if tc.children().any(|n| n.has_tag_name("skipped")) {
            "skipped"
        } else {
            "passed"
        };
        outcomes.insert(name, status);
    }
    assert_eq!(
        outcomes,
        BTreeMap::from([("voltages".to_string(), "passed")]),
        "expected exactly one passed `voltages` JUnit case"
    );
}
