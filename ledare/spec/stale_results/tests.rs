// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use super::{Removal, is_staging, remove_stale};

/// The test's temporary directory, which holds every test's own, as
/// `bazel-out` holds a results' directory.
fn tmp_root() -> PathBuf {
    std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from)
}

/// A new empty directory of the test's own, `name`, under the test's
/// temporary directory.
fn scratch(name: &str) -> PathBuf {
    let directory = tmp_root().join(format!("stale_results_{name}"));
    if directory.exists() {
        let _ = fs::set_permissions(&directory, fs::Permissions::from_mode(0o755));
        fs::remove_dir_all(&directory).expect("clear the scratch directory");
    }
    fs::create_dir_all(&directory).expect("make the scratch directory");
    directory
}

fn touch(directory: &Path, name: &str) {
    fs::write(directory.join(name), b"").expect("write a file");
}

/// A session's directory `digest` in `results`, of its protobuf and a plot,
/// as the solver writes it.
fn session(results: &Path, digest: &str) {
    let directory = results.join(digest);
    fs::create_dir_all(&directory).expect("make a session's directory");
    touch(&directory, "session.binpb");
    touch(&directory, "0_0.arrow");
}

fn names(directory: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(directory)
        .expect("list the directory")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .into_string()
                .expect("UTF-8")
        })
        .collect();
    found.sort();
    found
}

/// Bazel's expansion of a directory of requests, a path a line.
fn listing(requests: &[&str]) -> Vec<u8> {
    requests
        .iter()
        .map(|name| format!("bazel-out/cfg/bin/pkg/pool/requests_0/{name}\n"))
        .collect::<String>()
        .into_bytes()
}

fn removed(names: &[&str]) -> Vec<OsString> {
    names.iter().map(OsString::from).collect()
}

#[test]
fn keeps_each_current_requests_session_and_removes_the_others() {
    let results = scratch("removes");
    for digest in ["a", "b", "x", "y"] {
        session(&results, digest);
    }
    // A result of the format before sessions were directories, of a current
    // request and of another, and a hidden file.
    for name in ["a.binpb", "z.binpb", ".hidden"] {
        touch(&results, name);
    }
    let removal = remove_stale(
        &tmp_root(),
        &results,
        &listing(&["a.binpb", "b.binpb", "c.binpb"]),
    );
    assert_eq!(
        removal.removed,
        removed(&[".hidden", "a.binpb", "x", "y", "z.binpb"])
    );
    assert!(removal.warnings.is_empty(), "{:?}", removal.warnings);
    assert_eq!(names(&results), ["a", "b"]);
    assert_eq!(names(&results.join("a")), ["0_0.arrow", "session.binpb"]);
}

#[test]
fn removes_a_file_where_a_current_sessions_directory_goes() {
    let results = scratch("file_in_place");
    touch(&results, "a");
    let removal = remove_stale(&tmp_root(), &results, &listing(&["a.binpb"]));
    assert_eq!(removal.removed, removed(&["a"]));
    assert!(names(&results).is_empty());
}

#[test]
fn removes_everything_when_no_request_is_current() {
    let results = scratch("empty");
    touch(&results, "a.binpb");
    session(&results, "b");
    let removal = remove_stale(&tmp_root(), &results, b"");
    assert_eq!(removal.removed, removed(&["a.binpb", "b"]));
    assert!(names(&results).is_empty());
}

#[test]
fn a_missing_directory_has_nothing_to_remove() {
    let base = scratch("missing");
    assert_eq!(
        remove_stale(&tmp_root(), &base.join("results_0"), b""),
        Removal::default()
    );
}

#[test]
fn leaves_a_directory_given_as_a_symlink_and_what_it_names() {
    let base = scratch("symlinked");
    let elsewhere = base.join("elsewhere");
    fs::create_dir(&elsewhere).expect("make a directory");
    touch(&elsewhere, "unrelated.binpb");
    let results = base.join("results_0");
    symlink(&elsewhere, &results).expect("symlink the directory");
    let removal = remove_stale(&tmp_root(), &results, b"");
    assert!(removal.removed.is_empty());
    assert_eq!(removal.warnings.len(), 1, "{:?}", removal.warnings);
    assert_eq!(names(&elsewhere), ["unrelated.binpb"]);
}

#[test]
fn removes_a_symlink_but_not_what_it_names() {
    let base = scratch("symlink_entry");
    let elsewhere = base.join("elsewhere");
    fs::create_dir(&elsewhere).expect("make a directory");
    touch(&elsewhere, "kept.binpb");
    let results = base.join("results_0");
    fs::create_dir(&results).expect("make the results");
    symlink(elsewhere.join("kept.binpb"), results.join("stale.binpb")).expect("symlink a file");
    let removal = remove_stale(&tmp_root(), &results, b"");
    assert_eq!(removal.removed, removed(&["stale.binpb"]));
    assert_eq!(names(&elsewhere), ["kept.binpb"]);
}

#[test]
fn a_name_with_a_newline_is_one_entry() {
    let results = scratch("newline");
    let current = "0e79b72c";
    session(&results, current);
    let odd = format!("x\n{current}");
    session(&results, &odd);
    let removal = remove_stale(&tmp_root(), &results, &listing(&["0e79b72c.binpb"]));
    assert_eq!(removal.removed, removed(&[odd.as_str()]));
    assert_eq!(names(&results), [current]);
}

#[test]
fn leaves_a_name_that_differs_from_a_current_one_only_in_case() {
    // On a case-insensitive filesystem this is the current session itself.
    let results = scratch("case");
    session(&results, "0E79B72C");
    let removal = remove_stale(&tmp_root(), &results, &listing(&["0e79b72c.binpb"]));
    assert!(removal.removed.is_empty());
    assert_eq!(removal.warnings.len(), 1, "{:?}", removal.warnings);
    assert_eq!(names(&results).len(), 1);
}

#[test]
fn removes_a_stale_sessions_directory_without_following_a_symlink_in_it() {
    let base = scratch("stale_session");
    let elsewhere = base.join("elsewhere");
    fs::create_dir(&elsewhere).expect("make a directory");
    touch(&elsewhere, "kept.arrow");
    let results = base.join("results_0");
    session(&results, "old");
    fs::create_dir(results.join("old").join("nested")).expect("make a subdirectory");
    symlink(&elsewhere, results.join("old").join("linked")).expect("symlink a directory");
    let removal = remove_stale(&tmp_root(), &results, b"");
    assert_eq!(removal.removed, removed(&["old"]));
    assert!(removal.warnings.is_empty(), "{:?}", removal.warnings);
    assert!(names(&results).is_empty());
    assert_eq!(names(&elsewhere), ["kept.arrow"]);
}

#[test]
fn spares_the_directory_that_a_kernel_writes_a_session_in() {
    // The directory that a kernel writes a session in beside the session's,
    // which a kernel running outside a sandbox may be writing, or one that a
    // killed kernel left: spared, and said so. A name of no other form that
    // a kernel writes is an entry of no current request: removed.
    let results = scratch("staging");
    session(&results, "a");
    session(&results, ".4242-0.writing");
    session(&results, ".4242-1.replaced");
    let removal = remove_stale(&tmp_root(), &results, &listing(&["a.binpb"]));
    assert_eq!(removal.removed, removed(&[".4242-1.replaced"]));
    assert_eq!(removal.warnings.len(), 1, "{:?}", removal.warnings);
    assert!(
        removal.warnings[0].contains(".4242-0.writing"),
        "{:?}",
        removal.warnings
    );
    assert_eq!(names(&results), [".4242-0.writing", "a"]);
    assert_eq!(
        names(&results.join(".4242-0.writing")),
        ["0_0.arrow", "session.binpb"]
    );
}

#[test]
fn the_form_of_a_kernels_staging_directorys_name() {
    for name in [
        ".1-0.writing",
        ".4242-17.writing",
        ".0-0.writing",
        ".10-0.writing",
        ".1-10.writing",
    ] {
        assert!(is_staging(OsStr::new(name)), "{name}");
    }
    for name in [
        ".0007-00.writing",
        ".01-0.writing",
        ".1-00.writing",
        ".1-01.writing",
        ".00-1.writing",
        ".writing",
        ".-0.writing",
        ".1-.writing",
        ".1.writing",
        "1-0.writing",
        ".a-0.writing",
        ".1-0x.writing",
        ".1-2-3.writing",
        ".1_0.writing",
        ".1-0.writing.old",
        ".1-0.replaced",
        "..1-0.writing",
        ".+1-0.writing",
    ] {
        assert!(!is_staging(OsStr::new(name)), "{name}");
    }
}

#[test]
fn removes_a_symlink_where_a_current_sessions_directory_goes_but_not_what_it_names() {
    let base = scratch("symlinked_session");
    let elsewhere = base.join("elsewhere");
    session(&base, "elsewhere");
    let results = base.join("results_0");
    fs::create_dir(&results).expect("make the results");
    symlink(&elsewhere, results.join("a")).expect("symlink a directory");
    let removal = remove_stale(&tmp_root(), &results, &listing(&["a.binpb"]));
    assert_eq!(removal.removed, removed(&["a"]));
    assert_eq!(names(&elsewhere), ["0_0.arrow", "session.binpb"]);
}

#[test]
fn says_what_it_cannot_remove_and_goes_on() {
    let results = scratch("read_only");
    touch(&results, "stale.binpb");
    fs::set_permissions(&results, fs::Permissions::from_mode(0o555)).expect("make it read-only");
    let removal = remove_stale(&tmp_root(), &results, b"");
    fs::set_permissions(&results, fs::Permissions::from_mode(0o755)).expect("make it writable");
    if removal.removed.is_empty() {
        assert_eq!(removal.warnings.len(), 1, "{:?}", removal.warnings);
        assert_eq!(names(&results), ["stale.binpb"]);
    } else {
        // Run as root, which writes a read-only directory.
        assert_eq!(removal.removed, removed(&["stale.binpb"]));
    }
}

#[test]
fn leaves_a_directory_that_a_symlinked_ancestor_leads_outside_the_tree() {
    let base = scratch("ancestor");
    let tree = base.join("bazel-out");
    fs::create_dir(&tree).expect("make the tree");
    let elsewhere = base.join("elsewhere");
    fs::create_dir_all(elsewhere.join("results_0")).expect("make a directory");
    touch(&elsewhere.join("results_0"), "unrelated.binpb");
    symlink(&elsewhere, tree.join("bin")).expect("symlink an ancestor");
    let removal = remove_stale(&tree, &tree.join("bin/results_0"), b"");
    assert!(removal.removed.is_empty());
    assert_eq!(removal.warnings.len(), 1, "{:?}", removal.warnings);
    assert_eq!(names(&elsewhere.join("results_0")), ["unrelated.binpb"]);
}

#[test]
fn removes_through_a_symlinked_ancestor_inside_the_tree() {
    let base = scratch("ancestor_inside");
    let tree = base.join("bazel-out");
    fs::create_dir_all(tree.join("real/results_0")).expect("make the tree");
    touch(&tree.join("real/results_0"), "stale.binpb");
    symlink(tree.join("real"), tree.join("bin")).expect("symlink an ancestor");
    let removal = remove_stale(&tree, &tree.join("bin/results_0"), b"");
    assert_eq!(removal.removed, removed(&["stale.binpb"]));
}

#[test]
fn leaves_the_tree_itself() {
    let tree = scratch("tree");
    touch(&tree, "stale.binpb");
    let removal = remove_stale(&tree, &tree, b"");
    assert!(removal.removed.is_empty());
    assert_eq!(removal.warnings.len(), 1, "{:?}", removal.warnings);
}
