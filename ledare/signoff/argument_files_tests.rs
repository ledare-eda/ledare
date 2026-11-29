// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Files of arguments read in place, as ledare/arguments.py reads them.

use std::path::PathBuf;

use super::*;

fn strings(argv: &[&str]) -> Vec<String> {
    argv.iter().map(|arg| arg.to_string()).collect()
}

/// A file of arguments is read in place, its lines split as Python's
/// `str.splitlines` splits them; a bare `@`, and a file that isn't there,
/// are refused in the Python's words.
#[test]
fn files_of_arguments_are_read_in_place() {
    let directory = std::env::var("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let file = directory.join("arguments_tests.args");
    std::fs::write(&file, "--layout\r\n--block=a\u{2028}b\n--spec\n").expect("written");
    let find = |rlocation: &str| (rlocation == "_main/x.args").then(|| file.clone());
    assert_eq!(
        expanded(
            &strings(&["--target=t", "@_main/x.args", "--diagram"]),
            &find
        ),
        Ok(strings(&[
            "--target=t",
            "--layout",
            "--block=a",
            "b",
            "--spec",
            "--diagram"
        ]))
    );
    assert_eq!(
        expanded(&strings(&["@"]), &find),
        Err("@ names no file of arguments: give its path, @<rlocation>".to_string())
    );
    assert_eq!(
        expanded(&strings(&["@_main/y.args"]), &find),
        Err("_main/y.args is not in the runfiles".to_string())
    );

    // An unreadable argument file (directory) reports `<path>: <Rust io::Error>`
    // whole, with lossy U+FFFD for non-UTF-8 paths (no `\udcXX`).
    let dir = directory.join("arguments_dir");
    std::fs::create_dir_all(&dir).expect("dir");
    let find_dir = |rlocation: &str| (rlocation == "_main/dir.args").then(|| dir.clone());
    assert_eq!(
        expanded(&strings(&["@_main/dir.args"]), &find_dir),
        Err(format!("{}: Is a directory (os error 21)", dir.display()))
    );

    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let non_utf8_dir = directory.join(OsStr::from_bytes(b"args_dir_\xff"));
    if std::fs::create_dir_all(&non_utf8_dir).is_ok() {
        let find_non_utf8 =
            |rlocation: &str| (rlocation == "_main/bad.args").then(|| non_utf8_dir.clone());
        let err = expanded(&strings(&["@_main/bad.args"]), &find_non_utf8).unwrap_err();
        assert_eq!(
            err,
            format!(
                "{}/args_dir_\u{fffd}: Is a directory (os error 21)",
                directory.display()
            )
        );
        assert!(!err.contains("\\udcff"), "{err}");
    }
}
