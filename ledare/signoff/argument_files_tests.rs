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
}
