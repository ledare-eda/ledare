// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The mismatched block's sign-off table as its binary, `name_signoff_table`,
//! prints and writes it, run as `bazel run` runs it (table_test.py's
//! MainTest.test_it_writes_the_table_where_output_says, on a real block):
//! printed, exiting 0; with `--output`, a path taken from where `bazel run`
//! started, its directories made, exiting 0, printing nothing, the file the
//! printed table byte for byte; and an argument that it doesn't take
//! refused, exiting 2, printing nothing.

use std::path::PathBuf;
use std::process::{Command, Output};

const TARGET: &str = "//ledare/tests/known_failure_test:mismatched_signoff_table";

/// The table's binary run with `args`, from `working` as `bazel run`'s
/// working directory.
fn run(working: &PathBuf, args: &[&str]) -> Output {
    let rlocation = std::env::var("TABLE").expect("TABLE is set");
    let binary = runfiles::Runfiles::create()
        .expect("the test's runfiles")
        .rlocation(&rlocation)
        .expect("in the runfiles");
    Command::new(binary)
        .args(args)
        .env("BUILD_WORKING_DIRECTORY", working)
        .output()
        .expect("it runs")
}

#[test]
fn it_prints_the_table_or_writes_it_where_output_says() {
    let working = PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR is set"));
    let printed = run(&working, &[]);
    assert_eq!(
        printed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&printed.stderr)
    );
    let table = String::from_utf8(printed.stdout).expect("UTF-8");
    assert!(
        table.starts_with(&format!(
            "<!-- Rendered by `bazel run {TARGET}`. -->\n\n# Sign-off of "
        )),
        "{table}"
    );
    assert!(table.contains("\n## gf180mcuD rules: "), "{table}");

    let path = "tables/ledare/tests/known_failure_test/mismatched_signoff.md";
    let written = run(&working, &[&format!("--output={path}")]);
    assert_eq!(
        written.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    assert!(written.stdout.is_empty());
    assert_eq!(
        std::fs::read_to_string(working.join(path)).expect("written"),
        table
    );

    let refused = run(&working, &["--bogus"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(refused.stdout.is_empty());
    assert!(!refused.stderr.is_empty());
}
