// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Integration tests for the native `write_values` CLI binary.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use ledare_params::{ChildInput, ParamValue, Schema, VariantInput, merge_parameters};
use runfiles::Runfiles;

use super::{Settable, VariantSets, check_variant_sets};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn runfile(env_var: &str) -> PathBuf {
    let r = Runfiles::create().expect("runfiles");
    let rel = std::env::var(env_var).unwrap_or_else(|e| panic!("missing env {env_var}: {e}"));
    runfiles::rlocation!(r, &rel).expect("resolve runfile")
}

fn temp_dir(tag: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ledare_write_values_test_{}_{}_{}",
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
    Command::new(runfile("WRITE_VALUES"))
        .args(args)
        .output()
        .expect("run write_values")
}

/// The arguments that every case passes: the test's descriptors, `message`,
/// `source` and the output.
fn common(message: &str, source: &str, out: &Path) -> Vec<String> {
    vec![
        format!("--descriptor-set={}", runfile("TEST_DESCRIPTORS").display()),
        format!("--message={message}"),
        format!("--source={source}"),
        format!("--out-binpb={}", out.display()),
    ]
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Fails with `expected` in its error and leaves no output.
fn assert_refused(output: &Output, out: &Path, expected: &str) {
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(output));
    assert!(
        stderr(output).contains(expected),
        "stderr: {}",
        stderr(output)
    );
    assert!(!out.exists(), "a refused run leaves no output");
}

#[test]
fn block_values_merge_over_the_file() {
    // A key replaces the file's value, a list too, an empty list empties
    // one, a dict merges field by field, and a string names an enum's
    // value; nothing checks the required fields, which a parent's children
    // may fill in after.
    let dir = temp_dir("block");
    let file = compile_txtpb(
        &dir,
        "file",
        "ledare.parameters_test.Parameters",
        r#"
        tail { w { um: 1 } fingers: 2 }
        weights: 1
        weights: 2
        pins { port: "a" }
        name: "kept"
        "#,
    );
    let out = dir.join("out.binpb");
    let mut args = common(
        "ledare.parameters_test.Parameters",
        "//p:values_block on pdk",
        &out,
    );
    args.extend([
        "--kind=parameters".to_owned(),
        format!("--file-binpb={}", file.display()),
        "--file-path=p/parameters/pdk.txtpb".to_owned(),
        r#"--values={"tail": {"fingers": 3}, "weights": [5], "pins": [], "input_pair": "QUAD", "gains": {"b": 2, "a": 1}}"#.to_owned(),
    ]);
    let output = run_cli(&args);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let expected = compile_txtpb(
        &dir,
        "expected",
        "ledare.parameters_test.Parameters",
        r#"
        tail { w { um: 1 } fingers: 3 }
        input_pair: QUAD
        weights: 5
        name: "kept"
        gains { key: "a" value: 1 }
        gains { key: "b" value: 2 }
        "#,
    );
    assert_eq!(fs::read(&out).unwrap(), fs::read(&expected).unwrap());

    // Without a file the dict is the whole of it, and without a dict the
    // file is.
    let dict_only = dir.join("dict_only.binpb");
    let mut args = common(
        "ledare.parameters_test.Parameters",
        "//p:values_block on pdk",
        &dict_only,
    );
    args.push(r#"--values={"name": "only"}"#.to_owned());
    let output = run_cli(&args);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let expected = compile_txtpb(
        &dir,
        "dict_expected",
        "ledare.parameters_test.Parameters",
        r#"name: "only""#,
    );
    assert_eq!(fs::read(&dict_only).unwrap(), fs::read(&expected).unwrap());

    let file_only = dir.join("file_only.binpb");
    let mut args = common(
        "ledare.parameters_test.Parameters",
        "//p:values_block on pdk",
        &file_only,
    );
    args.push(format!("--file-binpb={}", file.display()));
    let output = run_cli(&args);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(fs::read(&file_only).unwrap(), fs::read(&file).unwrap());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn errors_name_the_field_and_the_file() {
    let dir = temp_dir("errors");
    let out = dir.join("out.binpb");

    // A misspelled field of the dict, by its path.
    let mut args = common(
        "ledare.parameters_test.Parameters",
        "//p:values_block on pdk",
        &out,
    );
    args.extend([
        "--kind=parameters".to_owned(),
        r#"--values={"tail": {"fingerz": 3}}"#.to_owned(),
    ]);
    assert_refused(
        &run_cli(&args),
        &out,
        "//p:values_block on pdk, parameters: tail.fingerz: ledare.parameters_test.Size has no field",
    );

    // A quantity of the file without its unit, by the file's path.
    let partial = compile_txtpb(
        &dir,
        "partial",
        "ledare.parameters_test.Quantities",
        "area { value: 3 }",
    );
    let mut args = common(
        "ledare.parameters_test.Quantities",
        "//p:values_block on pdk",
        &out,
    );
    args.extend([
        format!("--file-binpb={}", partial.display()),
        "--file-path=p/partial.txtpb".to_owned(),
    ]);
    assert_refused(
        &run_cli(&args),
        &out,
        "//p:values_block on pdk (p/partial.txtpb): ",
    );

    // A dict's quantity of another kind than its field's, as a .bzl macro
    // passes a requirement in dB for a field of V/V, by its path.
    let mut args = common(
        "ledare.quantity_test.Kinds",
        "//p:values_block on pdk",
        &out,
    );
    args.extend([
        "--kind=requirements".to_owned(),
        r#"--values={"gain": {"unit": "dB", "value": 10.0}}"#.to_owned(),
    ]);
    assert_refused(
        &run_cli(&args),
        &out,
        r#"gain: "dB" is no unit of dimension "V/V": a field of "V/V" takes linear units"#,
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn variant_writes_an_overlay_of_what_it_states() {
    // The fields that the file and the dict set, and no others: the
    // variant's merge applies them over its block's.
    let dir = temp_dir("overlay");
    let file = compile_txtpb(
        &dir,
        "file",
        "ledare.parameters_test.Parameters",
        r#"tail { w { um: 5 } } [ledare.parameters_test.widened]: 3"#,
    );
    let out = dir.join("out.binpb");
    let mut args = common(
        "ledare.parameters_test.Parameters",
        "//v:values_var on pdk",
        &out,
    );
    args.extend([
        "--kind=parameters".to_owned(),
        format!("--file-binpb={}", file.display()),
        "--file-path=v/var.txtpb".to_owned(),
        r#"--values={"input_pair": "PLAIN", "tail": {"fingers": 4}}"#.to_owned(),
        "--variant-of=//a:block".to_owned(),
        "--exposed-by=//a:block".to_owned(),
        "--child=input|//c:input".to_owned(),
    ]);
    let output = run_cli(&args);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let expected = compile_txtpb(
        &dir,
        "expected",
        "ledare.parameters_test.Parameters",
        r#"tail { w { um: 5 } fingers: 4 } input_pair: PLAIN [ledare.parameters_test.widened]: 3"#,
    );
    assert_eq!(fs::read(&out).unwrap(), fs::read(&expected).unwrap());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn variant_is_checked_on_what_it_states() {
    let dir = temp_dir("refused");
    let out = dir.join("out.binpb");
    let variant = |values: &str, extra: &[&str]| -> Output {
        let mut args = common(
            "ledare.parameters_test.Parameters",
            "//v:values_var on pdk",
            &out,
        );
        args.extend([
            "--kind=parameters".to_owned(),
            format!("--values={values}"),
            "--variant-of=//a:block".to_owned(),
        ]);
        args.extend(extra.iter().map(|arg| (*arg).to_owned()));
        run_cli(&args)
    };

    // In another package a key that the block doesn't expose is refused,
    // also one that would leave nothing in the overlay, an empty list.
    assert_refused(
        &variant(r#"{"pins": []}"#, &["--exposed-by=//a:owner"]),
        &out,
        "//v:values_var on pdk, parameters: pins: //a:owner doesn't expose it to variants in other packages",
    );
    assert_refused(
        &variant(r#"{"name": "x"}"#, &["--exposed-by=//a:owner"]),
        &out,
        "name: //a:owner doesn't expose it",
    );

    // In the block's package it may set any.
    let output = variant(r#"{"pins": [], "name": "x"}"#, &[]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    fs::remove_file(&out).expect("remove the output");

    // Nowhere may it set a field that a child of the block fills in, by
    // its dict or by its file.
    assert_refused(
        &variant(r#"{"tail": {"fingers": 2}}"#, &["--child=tail|//c:tail"]),
        &out,
        "//v:values_var on pdk, parameters: tail: the field is //c:tail's parameters, which the build fills in from //a:block's children, so a variant can't set it",
    );
    let sets_child = compile_txtpb(
        &dir,
        "sets_child",
        "ledare.parameters_test.Parameters",
        r#"tail { fingers: 2 }"#,
    );
    let file = format!("--file-binpb={}", sets_child.display());
    assert_refused(
        &variant(
            "{}",
            &[
                file.as_str(),
                "--file-path=v/var.txtpb",
                "--child=tail|//c:tail",
            ],
        ),
        &out,
        "//v:values_var on pdk (v/var.txtpb): tail: the field is //c:tail's parameters",
    );

    // An extension that the block doesn't expose, by the file.
    let extension = compile_txtpb(
        &dir,
        "extension",
        "ledare.parameters_test.Parameters",
        "[ledare.parameters_test.tail]: 3",
    );
    let file = format!("--file-binpb={}", extension.display());
    assert_refused(
        &variant("{}", &[file.as_str(), "--exposed-by=//a:owner"]),
        &out,
        "[ledare.parameters_test.tail]: //a:owner doesn't expose it",
    );

    // A quantity that the file sets is set whole, as a variant's file
    // merges over its block's.
    let partial = compile_txtpb(
        &dir,
        "area_partial",
        "ledare.parameters_test.ExposedOneof",
        "area { value: 3 }",
    );
    let mut args = common(
        "ledare.parameters_test.ExposedOneof",
        "//a:b on sky130A",
        &out,
    );
    args.extend([
        "--kind=parameters".to_owned(),
        format!("--file-binpb={}", partial.display()),
        "--file-path=a/partial.txtpb".to_owned(),
        "--variant-of=//a:block".to_owned(),
        "--exposed-by=//a:o".to_owned(),
    ]);
    assert_refused(
        &run_cli(&args),
        &out,
        "//a:b on sky130A (a/partial.txtpb): area is overridden without its unit",
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn variant_requirements_may_set_any() {
    let dir = temp_dir("requirements");
    let out = dir.join("out.binpb");
    let mut args = common(
        "ledare.requirements_test.Requirements",
        "//r:values_var on pdk",
        &out,
    );
    args.extend([
        "--kind=requirements".to_owned(),
        r#"--values={"load": {"value": 2, "unit": "pF"}, "factor": 4}"#.to_owned(),
        "--variant-of=//r:block".to_owned(),
    ]);
    let output = run_cli(&args);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let expected = compile_txtpb(
        &dir,
        "expected",
        "ledare.requirements_test.Requirements",
        r#"load { value: 2 unit: "pF" } factor: 4"#,
    );
    assert_eq!(fs::read(&out).unwrap(), fs::read(&expected).unwrap());

    // A block's exposure and children are its parameters'.
    fs::remove_file(&out).expect("remove the output");
    args.push("--exposed-by=//r:block".to_owned());
    assert_refused(
        &run_cli(&args),
        &out,
        "--exposed-by and --child are only valid with --kind=parameters",
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn exact_float_roundtrip_and_large_integer_rejection() {
    let dir = temp_dir("exact_json");
    let out_ok = dir.join("exact_ok.binpb");
    let out_bad = dir.join("bigint_bad.binpb");

    let mut args = common(
        "ledare.params_test.ReviewCases",
        "//r:exact on pdk",
        &out_ok,
    );
    args.push(r#"--values={"exact_bound": 0.20609823213950174}"#.to_owned());
    let ok = run_cli(&args);
    assert!(
        ok.status.success(),
        "exact float right on at_most should pass: {}",
        stderr(&ok)
    );
    let expected = compile_txtpb(
        &dir,
        "exact_expected",
        "ledare.params_test.ReviewCases",
        "exact_bound: 0.20609823213950174",
    );
    assert_eq!(fs::read(&out_ok).unwrap(), fs::read(&expected).unwrap());

    let mut args = common(
        "ledare.params_test.ReviewCases",
        "//r:bigint on pdk",
        &out_bad,
    );
    args.push(r#"--values={"big_u": 18446744073709551616}"#.to_owned());
    assert_refused(&run_cli(&args), &out_bad, "out of range for uint64");
    let _ = fs::remove_dir_all(&dir);
}

/// A variant's file and dict, of `message`, over a base that sets every
/// required field, as `verdicts` checks them.
struct Case<'a> {
    message: &'a str,
    base: &'a str,
    file: &'a str,
    values: &'a str,
    exposed_by: Option<&'a str>,
    children: &'a [(&'a str, &'a str)],
}

/// What errors about a variant's file name, the target, the process and the
/// file, as `verdicts` passes them.
const ORIGIN: &str = "//v:var on pdk (v/var.txtpb)";

/// The verdicts of `check_variant_sets` and of `merge_parameters` on a
/// variant's file and dict, each Ok or its error.
fn verdicts(dir: &Path, case: &Case<'_>) -> (Result<(), String>, Result<(), String>) {
    let fds = fs::read(runfile("TEST_DESCRIPTORS")).expect("read descriptors");
    let schema = Schema::from_descriptor_sets(&[fds.as_slice()]).expect("schema");
    let decode = |name: &str, text: &str, of: &str| {
        let bytes = fs::read(compile_txtpb(dir, name, of, text)).expect("read binpb");
        schema.decode_message(of, &bytes).expect("decode")
    };
    let file_msg = decode("file", case.file, case.message);
    let base = decode("base", case.base, case.message);
    let child = decode("child", r#"w { um: 3 }"#, "ledare.parameters_test.Size");
    let values = ParamValue::from_json_str(case.values).expect("values");

    let checked = check_variant_sets(
        &schema,
        case.message,
        &VariantSets {
            file: &file_msg,
            origin: ORIGIN,
            values: Some(&values),
            values_source: "//v:var on pdk, parameters",
        },
        &Settable {
            block: "//a:block",
            exposed_by: case.exposed_by,
            children: case.children,
        },
    )
    .map_err(|e| e.to_string());
    let inputs: Vec<ChildInput<'_>> = case
        .children
        .iter()
        .map(|(field, target)| ChildInput {
            field,
            target,
            reference: None,
            message_type: "ledare.parameters_test.Size",
            message: &child,
        })
        .collect();
    let merged = merge_parameters(
        &schema,
        case.message,
        Some(&file_msg),
        Some("v/var.txtpb"),
        Some(&values),
        "//v:var on pdk",
        &inputs,
        Some(&VariantInput {
            block: "//a:block",
            base_path: "a/base.binpb",
            base_msg: &base,
            exposed_by: case.exposed_by,
        }),
    )
    .map(|_| ())
    .map_err(|e| e.to_string());
    (checked, merged)
}

#[test]
fn agrees_with_merge() {
    // What `write_values` refuses of a variant's file and dict is what the
    // merge refuses of them, with the same error, so that a variant states
    // the same whether its dict reaches the merge as a file or as a dict.
    let dir = temp_dir("agrees");
    let owner = Some("//a:owner");
    let tail = [("tail", "//c:tail")];
    let parameters = |file, values, exposed_by, children| Case {
        message: "ledare.parameters_test.Parameters",
        base: r#"input { w { um: 2 } } tail { w { um: 1 } }"#,
        file,
        values,
        exposed_by,
        children,
    };
    let holder = |file, exposed_by| Case {
        message: "ledare.params_test.MessageSetHolder",
        base: "",
        file,
        values: "{}",
        exposed_by,
        children: &[],
    };
    for (case, refused) in [
        (parameters(r#"name: "x""#, "{}", owner, &[][..]), true),
        (parameters("", r#"{"name": "x"}"#, owner, &[][..]), true),
        (parameters("", r#"{"pins": []}"#, owner, &[][..]), true),
        (
            parameters("[ledare.parameters_test.tail]: 3", "{}", owner, &[][..]),
            true,
        ),
        (
            parameters("", r#"{"tail": {"fingers": 2}}"#, None, &tail[..]),
            true,
        ),
        (
            parameters(r#"tail { fingers: 2 }"#, "{}", None, &tail[..]),
            true,
        ),
        (
            parameters(
                r#"tail { w { um: 5 } } [ledare.parameters_test.widened]: 3"#,
                r#"{"input_pair": "QUAD"}"#,
                owner,
                &[][..],
            ),
            false,
        ),
        (
            parameters("", r#"{"name": "x", "pins": []}"#, None, &[][..]),
            false,
        ),
        // A MessageSet's items: one that the block exposes, and one that it
        // doesn't, from another package.
        (
            holder("[ledare.params_test.SmallItem.ext] { count: 1 }", owner),
            false,
        ),
        (
            holder("[ledare.params_test.LargeIdItem.ext] { gain: 1 }", owner),
            true,
        ),
        (
            holder("[ledare.params_test.LargeIdItem.ext] { gain: 1 }", None),
            false,
        ),
    ] {
        let (checked, merged) = verdicts(&dir, &case);
        assert_eq!(checked.is_err(), refused, "{}: {checked:?}", case.file);
        assert_eq!(checked, merged, "{} {}", case.file, case.values);
    }

    // A oneof whose members the block exposes unalike is refused in the
    // block's package too, and `write_values` names the target and the
    // process, which the merge's error leaves out.
    let mixed = Case {
        message: "ledare.parameters_test.MixedOneof",
        base: "",
        file: "w { um: 1 }",
        values: "{}",
        exposed_by: None,
        children: &[],
    };
    let (checked, merged) = verdicts(&dir, &mixed);
    let merged = merged.expect_err("the merge refuses a oneof exposed unalike");
    assert!(merged.contains("exposed unalike"), "{merged}");
    assert_eq!(checked, Err(format!("{ORIGIN}: {merged}")));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn variant_overlay_holds_what_it_states() {
    // A field of implicit presence set to its default isn't written, so a
    // variant's overlay would leave its block's value: refused, naming the
    // target, the process and the field's path, of either kind.
    let dir = temp_dir("implicit");
    let out = dir.join("out.binpb");
    let run = |kind: &str, values: &str, variant: bool| -> Output {
        let mut args = common("ledare.params_test.Implicit", "//v:values_var on pdk", &out);
        args.push(format!("--kind={kind}"));
        args.push(format!("--values={values}"));
        if variant {
            args.push("--variant-of=//a:block".to_owned());
        }
        run_cli(&args)
    };
    for kind in ["parameters", "requirements"] {
        assert_refused(
            &run(kind, r#"{"n": 0}"#, true),
            &out,
            &format!(
                "//v:values_var on pdk, {kind}: n: 0 is the field's default, which a variant can't state"
            ),
        );
        assert_refused(
            &run(kind, r#"{"inner": {"label": ""}}"#, true),
            &out,
            &format!("//v:values_var on pdk, {kind}: inner.label: "),
        );
    }

    // Another value, and an explicit field's default, are held.
    let output = run("parameters", r#"{"n": 3, "explicit_n": 0}"#, true);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let expected = compile_txtpb(
        &dir,
        "expected",
        "ledare.params_test.Implicit",
        "n: 3 explicit_n: 0",
    );
    assert_eq!(fs::read(&out).unwrap(), fs::read(&expected).unwrap());

    // A block's file is its whole message, whose unwritten default is the
    // field's value.
    fs::remove_file(&out).expect("remove the output");
    let output = run("parameters", r#"{"n": 0}"#, false);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let _ = fs::remove_dir_all(&dir);
}
