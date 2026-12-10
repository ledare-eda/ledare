// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A grid's axis of a field in a unit of another kind than its field's, as
//! a sweep's BUILD file writes it, `grid(bias_current = [{"unit": "dB", ...}])`
//! of the OTA, whose `bias_current` is of A: the variant's fields, as `grid`
//! gives them (BUILD.bazel passes them), are the dict that the sweep's values
//! action passes to `write_values` (`--values`, which
//! //ledare/tests/variant_test/elsewhere:sized_any_values_test pins), which
//! refuses them, naming the field and both kinds, and writes nothing; the
//! same axis in µA passes.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use runfiles::Runfiles;

fn runfile(env_var: &str) -> PathBuf {
    let r = Runfiles::create().expect("runfiles");
    let rel = std::env::var(env_var).unwrap_or_else(|e| panic!("missing env {env_var}: {e}"));
    runfiles::rlocation!(r, &rel).expect("resolve runfile")
}

fn values(env_var: &str) -> String {
    std::env::var(env_var).unwrap_or_else(|e| panic!("missing env {env_var}: {e}"))
}

/// `write_values` run as a sweep's values action runs it, on the OTA's
/// parameters, with `values`, writing `out`.
fn write_values(values: &str, out: &Path) -> Output {
    std::process::Command::new(runfile("WRITE_VALUES"))
        .arg(format!(
            "--descriptor-set={}",
            runfile("DESCRIPTORS").display()
        ))
        .arg("--message=blocks.ota.OtaParameters")
        .arg("--source=//framework_tests/private/sweeps:grid on gf180mcuD")
        .arg("--kind=parameters")
        .arg(format!("--values={values}"))
        .arg(format!("--out-binpb={}", out.display()))
        .output()
        .expect("run write_values")
}

#[test]
fn an_axis_of_another_kind_is_refused_where_the_sweep_writes_its_values() {
    let dir = std::env::temp_dir().join(format!("grid_kinds_test_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");

    let in_db = values("IN_DB");
    assert_eq!(in_db, r#"{"bias_current":{"unit":"dB","value":3}}"#);
    let out = dir.join("in_db.binpb");
    let output = write_values(&in_db, &out);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains(
            "//framework_tests/private/sweeps:grid on gf180mcuD, parameters: bias_current: \"dB\" \
             is no unit of dimension \"A\": a field of \"A\" takes linear units, and \"dB\" is a \
             ratio in dB"
        ),
        "{stderr}"
    );
    assert!(!out.exists(), "a refused variant's values leave no output");

    let out = dir.join("in_ua.binpb");
    let output = write_values(&values("IN_UA"), &out);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(out.exists());
    let _ = fs::remove_dir_all(&dir);
}
