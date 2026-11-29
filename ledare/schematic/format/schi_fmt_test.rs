// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs `schi_fmt` on a canonical text, which it writes back as it is and
//! exits 0; on an untidy one, which it writes canonical; on one whose shape
//! doesn't read, which it writes nothing of, printing its diagnostics under
//! the name that `--name` gives on stderr and exiting 1; and with an
//! argument that it doesn't take, exiting 2.

use std::io::Write;
use std::process::{Command, Output, Stdio};

/// The file that an rlocation path, an argument of the test's, names.
fn runfile(runfiles: &runfiles::Runfiles, flag: &str) -> String {
    let path = std::env::args()
        .find_map(|arg| arg.strip_prefix(&format!("{flag}=")).map(String::from))
        .unwrap_or_else(|| panic!("{flag} is required"));
    runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
        .to_string_lossy()
        .into_owned()
}

/// `schi_fmt` run with `arguments`, given `text` on stdin.
fn run(runfiles: &runfiles::Runfiles, arguments: &[&str], text: &str) -> Output {
    let mut child = Command::new(runfile(runfiles, "--schi_fmt"))
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("schi_fmt runs");
    child
        .stdin
        .take()
        .expect("its stdin")
        .write_all(text.as_bytes())
        .expect("the text written");
    child.wait_with_output().expect("schi_fmt ends")
}

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let text = |flag: &str| std::fs::read_to_string(runfile(&runfiles, flag)).expect("a fixture");

    let canonical = text("--canonical");
    let written = run(&runfiles, &[], &canonical);
    assert_eq!(written.status.code(), Some(0), "{written:?}");
    assert_eq!(String::from_utf8_lossy(&written.stdout), canonical);
    assert!(written.stderr.is_empty(), "{written:?}");

    let untidy = text("--untidy");
    let formatted = run(&runfiles, &[], &untidy);
    assert_eq!(formatted.status.code(), Some(0), "{formatted:?}");
    let formatted = String::from_utf8_lossy(&formatted.stdout).into_owned();
    assert_ne!(formatted, untidy);
    // What it writes is canonical: it writes it back as it is.
    let again = run(&runfiles, &[], &formatted);
    assert_eq!(String::from_utf8_lossy(&again.stdout), formatted);

    let refused = run(&runfiles, &["--name=blocks/x/x.schi"], &text("--refused"));
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
    assert!(refused.stdout.is_empty(), "{refused:?}");
    let diagnostics = String::from_utf8_lossy(&refused.stderr);
    assert!(diagnostics.starts_with("blocks/x/x.schi:"), "{diagnostics}");
    assert!(diagnostics.contains("a comment"), "{diagnostics}");

    let usage = run(&runfiles, &["--width=80"], "");
    assert_eq!(usage.status.code(), Some(2), "{usage:?}");
}
