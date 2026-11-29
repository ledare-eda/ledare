// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The updater's write: whole or not at all, the file that stood there as
//! it was where the write fails, and nothing left beside it.

use std::os::unix::fs::PermissionsExt;

use super::*;

/// A new, empty directory of the test's own.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).expect("a directory");
    made
}

/// The names in `directory`, sorted.
fn names(directory: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(directory)
        .expect("listed")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_write_replaces_the_file_whole() {
    let here = directory("replaced");
    let path = here.join("metric_expectations.txtpb");
    written(&path, b"first").expect("written");
    written(&path, b"second").expect("written again");
    assert_eq!(std::fs::read(&path).expect("read"), b"second");
    assert_eq!(names(&here), ["metric_expectations.txtpb"]);
}

#[test]
fn a_write_that_fails_leaves_the_file_as_it_was() {
    // Where the rename fails, over a directory that holds a file, after the
    // file beside it is written: the directory stays, and the file beside
    // it is removed.
    let here = directory("renamed");
    let path = here.join("metric_expectations.txtpb");
    std::fs::create_dir(&path).expect("a directory in its place");
    std::fs::write(path.join("inside"), b"kept").expect("written");
    assert!(written(&path, b"lost").is_err());
    assert_eq!(std::fs::read(path.join("inside")).expect("kept"), b"kept");
    assert_eq!(names(&here), ["metric_expectations.txtpb"]);
    // Where the file beside it can't be made, in a directory that can't be
    // written: the file that stood there is as it was. A user whom the
    // directory's mode doesn't hold, as root, can write there, so the case
    // reads nothing then.
    let here = directory("unwritable");
    let path = here.join("metric_expectations.txtpb");
    std::fs::write(&path, b"kept").expect("written");
    std::fs::set_permissions(&here, std::fs::Permissions::from_mode(0o555)).expect("its mode");
    let held = File::create_new(here.join("probe")).is_err();
    if held {
        assert!(written(&path, b"lost").is_err());
        assert_eq!(std::fs::read(&path).expect("kept"), b"kept");
        assert_eq!(names(&here), ["metric_expectations.txtpb"]);
    }
    std::fs::set_permissions(&here, std::fs::Permissions::from_mode(0o755)).expect("its mode");
}
