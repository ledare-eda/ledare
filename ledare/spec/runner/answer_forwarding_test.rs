// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The answering tool as a spec check's actions run it (answer.rs), on a
//! program of the test's own that writes its arguments as its responses: a
//! type's calls whose results name their plots are answered by the program
//! with every argument, the results' directories among them, in their
//! order; and an empty file of calls is answered empty, the program not
//! started. Of the built tool, so that answer.rs's own code, which is in
//! every answering action's key, stays as it was.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The answering tool, of the test's runfiles (`ANSWER`).
fn answer() -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("ANSWER").expect("ANSWER, the tool's rlocation path");
    runfiles.rlocation(&path).expect("the tool in the runfiles")
}

/// A directory of the test's own, `name`, made empty.
fn scratch(name: &str) -> PathBuf {
    let base: PathBuf =
        std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), Into::into);
    let path = base.join(format!("{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a directory");
    path
}

/// A program, in `directory`, that writes each of its arguments on a line
/// of its own to the file that its `--responses=` names.
fn echo_program(directory: &Path) -> PathBuf {
    let program = directory.join("type_program");
    std::fs::write(
        &program,
        "#!/bin/sh\n\
         for argument in \"$@\"; do\n\
         \tcase \"$argument\" in --responses=*) out=\"${argument#--responses=}\" ;; esac\n\
         done\n\
         printf '%s\\n' \"$@\" > \"$out\"\n",
    )
    .expect("the program");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("executable");
    program
}

#[test]
fn a_programs_results_directories_are_forwarded_in_their_order() {
    let directory = scratch("answer_forwarding");
    let program = echo_program(&directory);
    let requests = directory.join("requests.binpb");
    let responses = directory.join("responses.binpb");
    std::fs::write(&requests, b"calls").expect("calls");
    let arguments = [
        format!("--requests={}", requests.display()),
        format!("--responses={}", responses.display()),
        "--results=out/results_0".to_string(),
        "--results=out/results_1".to_string(),
        "--mismatch-results=out/mismatch_results_0".to_string(),
        "--mismatch-results=out/mismatch_results_1".to_string(),
    ];
    let status = Command::new(answer())
        .arg(&program)
        .args(&arguments)
        .status()
        .expect("the tool ran");
    assert!(status.success(), "{status}");
    let written = std::fs::read_to_string(&responses).expect("the program's responses");
    assert_eq!(written.lines().collect::<Vec<_>>(), arguments);
    std::fs::remove_dir_all(directory).expect("removed");
}

#[test]
fn an_empty_file_of_calls_is_answered_empty_without_the_program() {
    let directory = scratch("answer_forwarding_empty");
    let requests = directory.join("requests.binpb");
    let responses = directory.join("responses.binpb");
    std::fs::write(&requests, b"").expect("no calls");
    std::fs::write(&responses, b"stale").expect("an old file");
    // A program that isn't there: the tool would fail to start it.
    let status = Command::new(answer())
        .arg(directory.join("no_program"))
        .arg(format!("--requests={}", requests.display()))
        .arg(format!("--responses={}", responses.display()))
        .arg("--results=out/results_0")
        .arg("--mismatch-results=out/mismatch_results_0")
        .status()
        .expect("the tool ran");
    assert!(status.success(), "{status}");
    assert_eq!(std::fs::read(&responses).expect("written"), b"");
    std::fs::remove_dir_all(directory).expect("removed");
}
