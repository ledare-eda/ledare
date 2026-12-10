// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the `check_quantities` binary: a compiled file passes unchanged
//! where its quantities are of their fields' kinds and dimensions, and is
//! refused, leaving no output, where one isn't.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use runfiles::Runfiles;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn runfile(env_var: &str) -> PathBuf {
    let r = Runfiles::create().expect("runfiles");
    let rel = std::env::var(env_var).unwrap_or_else(|e| panic!("missing env {env_var}: {e}"));
    runfiles::rlocation!(r, &rel).expect("resolve runfile")
}

fn temp_dir(tag: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ledare_check_quantities_test_{}_{}_{}",
        std::process::id(),
        tag,
        id
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn compile_txtpb(dir: &Path, name: &str, message: &str, text: &str) -> PathBuf {
    let txt = dir.join(format!("{name}.txtpb"));
    let bin = dir.join(format!("{name}.binpb"));
    fs::write(&txt, text).expect("write txtpb");
    let out = Command::new(runfile("BINARY_PROTO"))
        .arg(format!("--message={message}"))
        .arg(format!("--source={name}.txtpb"))
        .arg(format!(
            "--descriptor_set={}",
            runfile("TEST_DESCRIPTORS").display()
        ))
        .arg("--allow_partial")
        .arg(&txt)
        .arg(&bin)
        .output()
        .expect("run binary_proto");
    assert!(
        out.status.success(),
        "binary_proto failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    bin
}

fn run_cli(input: &Path, output: &Path) -> Output {
    run_message(input, output, "ledare.quantity_test.Kinds")
}

fn run_message(input: &Path, output: &Path, message: &str) -> Output {
    Command::new(runfile("CHECK_QUANTITIES"))
        .arg(format!(
            "--descriptor-set={}",
            runfile("TEST_DESCRIPTORS").display()
        ))
        .arg(format!("--message={message}"))
        .arg("--source=pdk/descriptor.txtpb")
        .arg(input)
        .arg(output)
        .output()
        .expect("run check_quantities")
}

#[test]
fn a_file_of_its_fields_kinds_passes_unchanged() {
    let dir = temp_dir("passes");
    let input = compile_txtpb(
        &dir,
        "kinds",
        "ledare.quantity_test.Kinds",
        r#"
        gain { value: 100 unit: "mV/V" }
        loss { value: 3 unit: "dB" }
        power { value: -30 unit: "dBW" }
        "#,
    );
    let out = dir.join("out.binpb");
    let output = run_cli(&input, &out);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(&out).unwrap(), fs::read(&input).unwrap());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_quantity_of_another_kind_is_refused_and_nothing_written() {
    let dir = temp_dir("refused");
    for (name, text, expected) in [
        (
            "level",
            r#"gain { value: 0 unit: "dBV" }"#,
            "pdk/descriptor.txtpb: gain: \"dBV\" is no unit of dimension \"V/V\"",
        ),
        (
            "linear",
            r#"power { value: 1 unit: "mW" }"#,
            "pdk/descriptor.txtpb: power: \"mW\" is no unit of dimension \"dBm\": a field of \
             \"dBm\" takes levels, and \"mW\" is a linear unit",
        ),
        (
            "half",
            r#"loss { value: 3 }"#,
            "pdk/descriptor.txtpb: loss is a quantity without its unit",
        ),
    ] {
        let input = compile_txtpb(&dir, name, "ledare.quantity_test.Kinds", text);
        let out = dir.join(format!("{name}_out.binpb"));
        let output = run_cli(&input, &out);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{name}: {stderr}");
        assert!(stderr.contains(expected), "{name}: {stderr}");
        assert!(!out.exists(), "{name}: a refused file leaves no output");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// A PDK's descriptor, as `ledare_pdk`'s validation checks it: a device
/// class's nominal supply, of `V`, in a level of volts, which converts to
/// volts but would make `0.9 * pdk().device_classes["core"].nominal_supply`
/// a scaling of a level, is refused, and in millivolts passes.
#[test]
fn a_pdk_descriptor_states_its_supply_in_its_fields_kind() {
    let dir = temp_dir("pdk");
    let pass = compile_txtpb(
        &dir,
        "millivolts",
        "ledare.Pdk",
        r#"name: "x" device_classes { name: "core" nominal_supply { value: 1800 unit: "mV" } }"#,
    );
    let out = dir.join("millivolts_out.binpb");
    let output = run_message(&pass, &out, "ledare.Pdk");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let level = compile_txtpb(
        &dir,
        "level",
        "ledare.Pdk",
        r#"name: "x" device_classes { name: "core" nominal_supply { value: 5 unit: "dBV" } }"#,
    );
    let out = dir.join("level_out.binpb");
    let output = run_message(&level, &out, "ledare.Pdk");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains(
            "pdk/descriptor.txtpb: device_classes[0].nominal_supply: \"dBV\" is no unit of \
             dimension \"V\": a field of \"V\" takes linear units, and \"dBV\" is a level"
        ),
        "{stderr}"
    );
    assert!(!out.exists());
    let _ = fs::remove_dir_all(&dir);
}
