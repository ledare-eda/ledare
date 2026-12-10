// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Integration tests for the native `merge_parameters` CLI binary.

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
        "ledare_merge_cli_test_{}_{}_{}",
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
        .arg("--allow_extensions")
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

fn run_cli(args: &[String]) -> Output {
    Command::new(runfile("MERGE_PARAMETERS"))
        .args(args)
        .output()
        .expect("run merge_parameters")
}

#[test]
fn cli_parameters_with_file_and_child() {
    let dir = temp_dir("params_child");
    let fds = runfile("TEST_DESCRIPTORS");
    let parent_bin = compile_txtpb(
        &dir,
        "parent",
        "ledare.parameters_test.Parameters",
        r#"tail { w { um: 1 } } input_pair: QUAD gains { key: "b" value: 2 } gains { key: "a" value: 1 }"#,
    );
    let child_bin = compile_txtpb(
        &dir,
        "child",
        "ledare.parameters_test.Size",
        r#"w { um: 2 } fingers: 3"#,
    );
    let out_bin = dir.join("merged.binpb");

    let output = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.Parameters".to_owned(),
        "--source=//p:parent on pdk".to_owned(),
        format!("--file-binpb={}", parent_bin.display()),
        "--file-path=p/parent.txtpb".to_owned(),
        format!(
            "--child=input|//c:input|ledare.parameters_test.Size|{}",
            child_bin.display()
        ),
        format!("--out-binpb={}", out_bin.display()),
    ]);
    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let actual = fs::read(&out_bin).expect("read out_bin");
    let expected_bin = compile_txtpb(
        &dir,
        "expected",
        "ledare.parameters_test.Parameters",
        r#"
        input { w { um: 2 } fingers: 3 }
        tail { w { um: 1 } }
        input_pair: QUAD
        gains { key: "a" value: 1 }
        gains { key: "b" value: 2 }
        "#,
    );
    assert_eq!(actual, fs::read(&expected_bin).unwrap());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_variant_exposure_and_error_leaves_no_output() {
    let dir = temp_dir("variant");
    let fds = runfile("TEST_DESCRIPTORS");
    let base_bin = compile_txtpb(
        &dir,
        "base",
        "ledare.parameters_test.Parameters",
        r#"input { w { um: 2 } } tail { w { um: 1 } }"#,
    );
    let var_ok = compile_txtpb(
        &dir,
        "var_ok",
        "ledare.parameters_test.Parameters",
        r#"tail { w { um: 5 } } [ledare.parameters_test.widened]: 3"#,
    );
    let var_bad = compile_txtpb(
        &dir,
        "var_bad",
        "ledare.parameters_test.Parameters",
        r#"name: "not_exposed""#,
    );
    let out_ok = dir.join("out_ok.binpb");
    let out_bad = dir.join("out_bad.binpb");

    let ok = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.Parameters".to_owned(),
        "--source=//v:var on pdk".to_owned(),
        format!("--file-binpb={}", var_ok.display()),
        "--file-path=v/var.txtpb".to_owned(),
        format!("--base-binpb={}", base_bin.display()),
        "--base-path=a/base.txtpb".to_owned(),
        "--variant-of=//a:block".to_owned(),
        "--exposed-by=//a:block".to_owned(),
        format!("--out-binpb={}", out_ok.display()),
    ]);
    assert!(
        ok.status.success(),
        "expected success: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(out_ok.exists());

    let bad = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.Parameters".to_owned(),
        "--source=//v:var on pdk".to_owned(),
        format!("--file-binpb={}", var_bad.display()),
        "--file-path=v/var.txtpb".to_owned(),
        format!("--base-binpb={}", base_bin.display()),
        "--base-path=a/base.txtpb".to_owned(),
        "--variant-of=//a:block".to_owned(),
        "--exposed-by=//a:block".to_owned(),
        format!("--out-binpb={}", out_bad.display()),
    ]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("doesn't expose it"),
        "stderr: {}",
        String::from_utf8_lossy(&bad.stderr)
    );
    assert!(
        !out_bad.exists(),
        "output file must not be created on validation failure"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_requirements_basic_variant_and_errors() {
    let dir = temp_dir("reqs");
    let fds = runfile("TEST_DESCRIPTORS");
    let base_bin = compile_txtpb(
        &dir,
        "base",
        "ledare.requirements_test.Requirements",
        r#"load { value: 1 unit: "pF" } max_area { value: 10 unit: "um^2" }"#,
    );
    let overlay_bin = compile_txtpb(
        &dir,
        "overlay",
        "ledare.requirements_test.Requirements",
        r#"load { value: 2 unit: "pF" } factor: 4"#,
    );
    let out_bin = dir.join("reqs.binpb");

    let ok = run_cli(&[
        "--kind=requirements".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.requirements_test.Requirements".to_owned(),
        "--source=//r:var on pdk".to_owned(),
        format!("--file-binpb={}", overlay_bin.display()),
        format!("--base-binpb={}", base_bin.display()),
        "--base-path=r/base.txtpb".to_owned(),
        "--variant-of=//r:block".to_owned(),
        format!("--out-binpb={}", out_bin.display()),
    ]);
    assert!(
        ok.status.success(),
        "requirements CLI failed: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let expected_bin = compile_txtpb(
        &dir,
        "expected",
        "ledare.requirements_test.Requirements",
        r#"load { value: 2 unit: "pF" } max_area { value: 10 unit: "um^2" } factor: 4"#,
    );
    assert_eq!(
        fs::read(&out_bin).unwrap(),
        fs::read(&expected_bin).unwrap()
    );

    // Missing required field fails without writing output.
    let missing_out = dir.join("missing.binpb");
    let fail = run_cli(&[
        "--kind=requirements".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.requirements_test.Requirements".to_owned(),
        "--source=//r:block on pdk".to_owned(),
        format!("--out-binpb={}", missing_out.display()),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&fail.stderr).contains(
            "//r:block on pdk, which has no requirement file: required fields are not set"
        ),
        "stderr: {}",
        String::from_utf8_lossy(&fail.stderr)
    );
    assert!(!missing_out.exists());

    // --child rejected on --kind=requirements.
    let bad_flag = run_cli(&[
        "--kind=requirements".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.requirements_test.Requirements".to_owned(),
        "--source=//r:block on pdk".to_owned(),
        "--child=a|//b:c|x.Y|/dev/null".to_owned(),
        format!("--out-binpb={}", missing_out.display()),
    ]);
    assert_eq!(bad_flag.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad_flag.stderr).contains("--child"));

    let _ = fs::remove_dir_all(&dir);
}

/// A requirement file, and a variant's over its block's, each of which
/// writes a quantity of another kind than its field's, are refused where the
/// build merges them, and nothing is written; within its kind a file
/// chooses its unit.
#[test]
fn cli_refuses_a_quantity_of_another_kind_than_its_fields() {
    let dir = temp_dir("kinds");
    let fds = runfile("TEST_DESCRIPTORS");
    let message = "ledare.quantity_test.Kinds";
    let block = compile_txtpb(&dir, "block", message, r#"loss { value: 3 unit: "dB" }"#);
    let other = compile_txtpb(&dir, "other", message, r#"loss { value: 2 unit: "V/V" }"#);
    let levels = compile_txtpb(
        &dir,
        "levels",
        message,
        r#"power { value: -30 unit: "dBW" }"#,
    );
    let run = |name: &str, file: &Path, base: Option<&Path>| {
        let out = dir.join(format!("{name}.binpb"));
        let mut args = vec![
            "--kind=requirements".to_owned(),
            format!("--descriptor-set={}", fds.display()),
            format!("--message={message}"),
            "--source=//r:block on pdk".to_owned(),
            format!("--file-binpb={}", file.display()),
            "--file-path=r/requirements/pdk.txtpb".to_owned(),
            format!("--out-binpb={}", out.display()),
        ];
        if let Some(base) = base {
            args.extend([
                format!("--base-binpb={}", base.display()),
                "--base-path=r/base.txtpb".to_owned(),
                "--variant-of=//r:base".to_owned(),
            ]);
        }
        (run_cli(&args), out)
    };
    let refused = r#"loss: "V/V" is no unit of dimension "dB": a field of "dB" takes dB alone"#;
    for (name, base) in [("file", None), ("variant", Some(block.as_path()))] {
        let (output, out) = run(name, &other, base);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{name}: {stderr}");
        assert!(stderr.contains(refused), "{name}: {stderr}");
        assert!(!out.exists(), "{name}");
    }
    let (output, _) = run("levels", &levels, Some(&block));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_takes_values_as_a_file_alone() {
    // A dict of values is merged over its file by `write_values`, which
    // `ledare_values` runs; the merge reads the file that it wrote.
    let dir = temp_dir("no_values");
    let out = dir.join("out.binpb");
    let fail = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", runfile("TEST_DESCRIPTORS").display()),
        "--message=ledare.params_test.ReviewCases".to_owned(),
        "--source=//r:exact on pdk".to_owned(),
        r#"--values={"exact_bound": 0.2}"#.to_owned(),
        format!("--out-binpb={}", out.display()),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&fail.stderr).contains("unknown argument \"--values\""),
        "stderr: {}",
        String::from_utf8_lossy(&fail.stderr)
    );
    assert!(!out.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_child_errors_unexposed_extension_and_partial_quantity_overrides() {
    let dir = temp_dir("edge_cases");
    let fds = runfile("TEST_DESCRIPTORS");

    // 1. Parent setting a child's field in its file fails cleanly.
    let parent_sets_input = compile_txtpb(
        &dir,
        "parent_sets_input",
        "ledare.parameters_test.Parameters",
        r#"input { w { um: 2 } }"#,
    );
    let child_ok = compile_txtpb(
        &dir,
        "child_ok",
        "ledare.parameters_test.Size",
        r#"w { um: 3 }"#,
    );
    let bad_out = dir.join("bad_child.binpb");
    let fail = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.Parameters".to_owned(),
        "--source=//a:b on sky130A".to_owned(),
        format!("--file-binpb={}", parent_sets_input.display()),
        "--file-path=a/sky130A.txtpb".to_owned(),
        format!(
            "--child=input|//c:input|ledare.parameters_test.Size|{}",
            child_ok.display()
        ),
        format!("--out-binpb={}", bad_out.display()),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&fail.stderr)
            .contains("//a:b on sky130A, children: input: the field is //c:input's parameters"),
        "stderr: {}",
        String::from_utf8_lossy(&fail.stderr)
    );
    assert!(!bad_out.exists());

    // 2. Child missing a required field fails cleanly.
    let child_incomplete = compile_txtpb(
        &dir,
        "child_incomplete",
        "ledare.parameters_test.Size",
        "fingers: 2",
    );
    let fail = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.Parameters".to_owned(),
        "--source=//a:b on sky130A".to_owned(),
        format!(
            "--child=input|//c:input|ledare.parameters_test.Size|{}",
            child_incomplete.display()
        ),
        format!("--out-binpb={}", bad_out.display()),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&fail.stderr).contains("required fields are not set: w"),
        "stderr: {}",
        String::from_utf8_lossy(&fail.stderr)
    );
    assert!(!bad_out.exists());

    // 3. Child of wrong message type or targeting non-message field fails.
    let child_pin = compile_txtpb(
        &dir,
        "child_pin",
        "ledare.parameters_test.Pin",
        r#"port: "a""#,
    );
    let fail = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.Parameters".to_owned(),
        "--source=//a:b on sky130A".to_owned(),
        format!(
            "--child=input|//c:input|ledare.parameters_test.Pin|{}",
            child_pin.display()
        ),
        format!("--out-binpb={}", bad_out.display()),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&fail.stderr).contains("ledare.parameters_test.Pin"),
        "stderr: {}",
        String::from_utf8_lossy(&fail.stderr)
    );
    assert!(!bad_out.exists());

    // 4. Variant setting a child's field fails; unexposed extension fails with
    // --exposed-by and succeeds without it.
    let base_bin = compile_txtpb(
        &dir,
        "base",
        "ledare.parameters_test.Parameters",
        r#"input { w { um: 2 } } tail { w { um: 1 } }"#,
    );
    let sets_tail = compile_txtpb(
        &dir,
        "sets_tail",
        "ledare.parameters_test.Parameters",
        r#"tail { fingers: 2 }"#,
    );
    let fail = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.Parameters".to_owned(),
        "--source=//b:v on sky130A".to_owned(),
        format!("--file-binpb={}", sets_tail.display()),
        format!("--base-binpb={}", base_bin.display()),
        "--base-path=a/base.binpb".to_owned(),
        "--variant-of=//a:block".to_owned(),
        format!(
            "--child=tail|//c:tail|ledare.parameters_test.Size|{}",
            child_ok.display()
        ),
        format!("--out-binpb={}", bad_out.display()),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&fail.stderr).contains("so a variant can't set it"),
        "stderr: {}",
        String::from_utf8_lossy(&fail.stderr)
    );
    assert!(!bad_out.exists());

    let unexposed_ext = compile_txtpb(
        &dir,
        "unexposed_ext",
        "ledare.parameters_test.Parameters",
        "[ledare.parameters_test.tail]: 3",
    );
    let fail = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.Parameters".to_owned(),
        "--source=//b:v on sky130A".to_owned(),
        format!("--file-binpb={}", unexposed_ext.display()),
        "--file-path=b/v.txtpb".to_owned(),
        format!("--base-binpb={}", base_bin.display()),
        "--base-path=a/base.binpb".to_owned(),
        "--variant-of=//a:block".to_owned(),
        "--exposed-by=//a:owner".to_owned(),
        format!("--out-binpb={}", bad_out.display()),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&fail.stderr)
            .contains("[ledare.parameters_test.tail]: //a:owner doesn't expose it"),
        "stderr: {}",
        String::from_utf8_lossy(&fail.stderr)
    );
    assert!(!bad_out.exists());

    let ok_ext = dir.join("ok_ext.binpb");
    let ok = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.Parameters".to_owned(),
        "--source=//a:v on sky130A".to_owned(),
        format!("--file-binpb={}", unexposed_ext.display()),
        "--file-path=a/v.txtpb".to_owned(),
        format!("--base-binpb={}", base_bin.display()),
        "--base-path=a/base.binpb".to_owned(),
        "--variant-of=//a:block".to_owned(),
        format!("--out-binpb={}", ok_ext.display()),
    ]);
    assert!(
        ok.status.success(),
        "same-package variant should accept unexposed extension: {}",
        String::from_utf8_lossy(&ok.stderr)
    );

    // 5. Partial quantity override in variant file or --values fails.
    let area_base = compile_txtpb(
        &dir,
        "area_base",
        "ledare.parameters_test.ExposedOneof",
        r#"area { value: 2 unit: "m^2" }"#,
    );
    let area_partial = compile_txtpb(
        &dir,
        "area_partial",
        "ledare.parameters_test.ExposedOneof",
        "area { value: 3 }",
    );
    let fail = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.ExposedOneof".to_owned(),
        "--source=//a:b on sky130A".to_owned(),
        format!("--file-binpb={}", area_partial.display()),
        "--file-path=a/partial.txtpb".to_owned(),
        format!("--base-binpb={}", area_base.display()),
        "--base-path=a/base.binpb".to_owned(),
        "--variant-of=//a:block".to_owned(),
        "--exposed-by=//a:o".to_owned(),
        format!("--out-binpb={}", bad_out.display()),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&fail.stderr)
            .contains("//a:b on sky130A (a/partial.txtpb): area is overridden without its unit"),
        "stderr: {}",
        String::from_utf8_lossy(&fail.stderr)
    );
    assert!(!bad_out.exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_variant_clear() {
    let dir = temp_dir("clear");
    let fds = runfile("TEST_DESCRIPTORS");
    let base_bin = compile_txtpb(
        &dir,
        "base",
        "ledare.parameters_test.Parameters",
        r#"input { w { um: 2 } fingers: 3 } tail { w { um: 1 } fingers: 4 } pins { port: "a" } dummies: true name: "x""#,
    );
    let var_bin = compile_txtpb(
        &dir,
        "var",
        "ledare.parameters_test.Parameters",
        r#"tail { w { um: 5 } }"#,
    );
    let child_bin = compile_txtpb(
        &dir,
        "child",
        "ledare.parameters_test.Size",
        r#"w { um: 7 } fingers: 2"#,
    );
    let variant_of =
        |file: &Path, clears: &[&str], exposed: bool, child: bool, out: &Path| -> Output {
            let mut args = vec![
                "--kind=parameters".to_owned(),
                format!("--descriptor-set={}", fds.display()),
                "--message=ledare.parameters_test.Parameters".to_owned(),
                "--source=//v:var on pdk".to_owned(),
                format!("--file-binpb={}", file.display()),
                "--file-path=v/var.txtpb".to_owned(),
                format!("--base-binpb={}", base_bin.display()),
                "--base-path=a/base.binpb".to_owned(),
                "--variant-of=//a:block".to_owned(),
            ];
            if exposed {
                args.push("--exposed-by=//a:block".to_owned());
            }
            if child {
                args.push(format!(
                    "--child=input|//c:input|ledare.parameters_test.Size|{}",
                    child_bin.display()
                ));
            }
            args.extend(clears.iter().map(|path| format!("--clear={path}")));
            args.push(format!("--out-binpb={}", out.display()));
            run_cli(&args)
        };
    let variant = |clears: &[&str], exposed: bool, child: bool, out: &Path| -> Output {
        variant_of(&var_bin, clears, exposed, child, out)
    };

    // A sub-field, a repeated field and a singular one, which a file can't
    // unset, cleared before the variant's file merges.
    let out = dir.join("out.binpb");
    let ok = variant(&["tail.fingers", "pins", "dummies"], false, false, &out);
    assert!(
        ok.status.success(),
        "clear failed: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let expected = compile_txtpb(
        &dir,
        "expected",
        "ledare.parameters_test.Parameters",
        r#"input { w { um: 2 } fingers: 3 } tail { w { um: 5 } } name: "x""#,
    );
    assert_eq!(fs::read(&out).unwrap(), fs::read(&expected).unwrap());

    // A required message, which no variant can clear, cleared and set
    // again (docs/sweeps.md, "The variants"): its fields that the variant's
    // file leaves unset cleared, so that the merge keeps none of the base's
    // `input`, whose `w` the file replaces.
    let input_bin = compile_txtpb(
        &dir,
        "input_var",
        "ledare.parameters_test.Parameters",
        r#"input { w { um: 9 } }"#,
    );
    let input_out = dir.join("input.binpb");
    let ok = variant_of(&input_bin, &["input.fingers"], false, false, &input_out);
    assert!(
        ok.status.success(),
        "required message's clear failed: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let expected = compile_txtpb(
        &dir,
        "input_expected",
        "ledare.parameters_test.Parameters",
        r#"input { w { um: 9 } } tail { w { um: 1 } fingers: 4 } pins { port: "a" } dummies: true name: "x""#,
    );
    assert_eq!(fs::read(&input_out).unwrap(), fs::read(&expected).unwrap());
    // Without the clear, the merge keeps the base's fingers.
    let kept_out = dir.join("kept.binpb");
    let ok = variant_of(&input_bin, &[], false, false, &kept_out);
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert_ne!(fs::read(&kept_out).unwrap(), fs::read(&expected).unwrap());

    // In another package, an exposed field's path, but no other.
    let exposed_out = dir.join("exposed.binpb");
    let ok = variant(&["tail.fingers"], true, false, &exposed_out);
    assert!(
        ok.status.success(),
        "exposed clear failed: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let refused = |clears: &[&str], exposed: bool, child: bool, words: &str| {
        let bad = dir.join("bad.binpb");
        let output = variant(clears, exposed, child, &bad);
        assert_eq!(output.status.code(), Some(1), "{clears:?} was not refused");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(words), "{clears:?}: stderr: {stderr}");
        assert!(!bad.exists(), "{clears:?} left an output");
    };
    refused(
        &["dummies"],
        true,
        false,
        "//v:var on pdk: clear 'dummies': //a:block doesn't expose dummies to variants in \
         other packages, which may set or clear only the fields of \
         ledare.parameters_test.Parameters with [(ledare.variant) = true] (tail, input_pair)",
    );
    refused(
        &["input.fingers"],
        false,
        true,
        "//v:var on pdk: clear 'input.fingers': input is //c:input's parameters, which the \
         build fills in from //a:block's children, so a variant can't clear it",
    );
    refused(
        &["input"],
        false,
        false,
        "//v:var on pdk: clear 'input': input is a required field of \
         ledare.parameters_test.Parameters, which the base would then lack",
    );
    refused(
        &["tail.w"],
        false,
        false,
        "//v:var on pdk: clear 'tail.w': w is a required field of \
         ledare.parameters_test.Size, which the base would then lack",
    );
    refused(
        &["nope"],
        false,
        false,
        "//v:var on pdk: clear 'nope': ledare.parameters_test.Parameters has no field nope",
    );

    // Only a variant's parameters clear a field of their base.
    let no_variant = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.parameters_test.Parameters".to_owned(),
        "--source=//a:block on pdk".to_owned(),
        format!("--file-binpb={}", base_bin.display()),
        "--clear=dummies".to_owned(),
        format!("--out-binpb={}", dir.join("no_variant.binpb").display()),
    ]);
    assert_eq!(no_variant.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&no_variant.stderr).contains("--clear requires --variant-of"));
    let requirements = run_cli(&[
        "--kind=requirements".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.requirements_test.Requirements".to_owned(),
        "--source=//a:block on pdk".to_owned(),
        format!("--base-binpb={}", base_bin.display()),
        "--variant-of=//a:block".to_owned(),
        "--clear=load".to_owned(),
        format!("--out-binpb={}", dir.join("requirements.binpb").display()),
    ]);
    assert_eq!(requirements.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&requirements.stderr)
            .contains("--clear is only valid with --kind=parameters")
    );
    let _ = fs::remove_dir_all(&dir);
}
