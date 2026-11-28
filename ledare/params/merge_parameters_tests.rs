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
fn cli_parameters_with_values_and_child() {
    let dir = temp_dir("params_child");
    let fds = runfile("TEST_DESCRIPTORS");
    let parent_bin = compile_txtpb(
        &dir,
        "parent",
        "ledare.parameters_test.Parameters",
        r#"tail { w { um: 1 } }"#,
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
        r#"--values={"input_pair": "QUAD", "gains": {"b": 2, "a": 1}}"#.to_owned(),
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
    let out_bin = dir.join("reqs.binpb");

    let ok = run_cli(&[
        "--kind=requirements".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.requirements_test.Requirements".to_owned(),
        "--source=//r:var on pdk".to_owned(),
        r#"--values={"load": {"value": 2, "unit": "pF"}, "factor": 4}"#.to_owned(),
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

#[test]
fn cli_exact_float_roundtrip_and_large_integer_rejection() {
    let dir = temp_dir("exact_json");
    let fds = runfile("TEST_DESCRIPTORS");
    let out_ok = dir.join("exact_ok.binpb");
    let out_bad = dir.join("bigint_bad.binpb");

    let ok = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.params_test.ReviewCases".to_owned(),
        "--source=//r:exact on pdk".to_owned(),
        r#"--values={"exact_bound": 0.20609823213950174}"#.to_owned(),
        format!("--out-binpb={}", out_ok.display()),
    ]);
    assert!(
        ok.status.success(),
        "exact float right on at_most should pass: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let expected = compile_txtpb(
        &dir,
        "exact_expected",
        "ledare.params_test.ReviewCases",
        "exact_bound: 0.20609823213950174",
    );
    assert_eq!(fs::read(&out_ok).unwrap(), fs::read(&expected).unwrap());

    let fail = run_cli(&[
        "--kind=parameters".to_owned(),
        format!("--descriptor-set={}", fds.display()),
        "--message=ledare.params_test.ReviewCases".to_owned(),
        "--source=//r:bigint on pdk".to_owned(),
        r#"--values={"big_u": 18446744073709551616}"#.to_owned(),
        format!("--out-binpb={}", out_bad.display()),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&fail.stderr).contains("out of range for uint64"),
        "stderr: {}",
        String::from_utf8_lossy(&fail.stderr)
    );
    assert!(!out_bad.exists());

    let _ = fs::remove_dir_all(&dir);
}
