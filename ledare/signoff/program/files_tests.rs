use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use super::*;

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

fn os(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

#[test]
fn a_path_s_bytes_are_python_s_decoded_str() {
    // Python's `repr(os.fsdecode(b))` of each.
    assert_eq!(fs_repr(b"output\xff"), r"'output\udcff'");
    assert_eq!(fs_repr(b"a'b\xff"), r#""a'b\udcff""#);
    assert_eq!(fs_repr(b"a'\xff\""), r#"'a\'\udcff"'"#);
    assert_eq!(fs_repr(b"\xed\xa0\x80\n"), r"'\udced\udca0\udc80\n'");
    assert_eq!(fs_repr("M²é".as_bytes()), "'M²é'");
    assert_eq!(fs_words(b"missing\xff/r"), r"missing\udcff/r");
}

#[test]
fn a_path_is_kept_as_pathlib_keeps_it() {
    for (given, kept) in [
        ("", "."),
        (".", "."),
        ("./", "."),
        ("a//b/./c/", "a/b/c"),
        ("/", "/"),
        ("//a", "//a"),
        ("///a", "/a"),
        ("a/..", "a/.."),
    ] {
        assert_eq!(pathlib(OsStr::new(given)), Path::new(kept), "{given:?}");
    }
}

#[test]
fn a_system_error_is_python_s_class_and_words() {
    let at = directory("system_errors");
    let file = at.join("a file");
    std::fs::write(&file, b"").unwrap();
    let missing = at.join("missing");
    let raised = read(missing.as_os_str()).unwrap_err();
    assert_eq!(raised.class, "FileNotFoundError");
    assert_eq!(
        raised.words,
        format!(
            "[Errno 2] No such file or directory: '{}'",
            missing.display()
        )
    );
    let through = file.join("report");
    let raised = write(through.as_os_str(), b"").unwrap_err();
    assert_eq!(raised.class, "NotADirectoryError");
    assert_eq!(
        raised.words,
        format!("[Errno 20] Not a directory: '{}'", through.display())
    );
    // An empty path is pathlib's `.`, a directory.
    let raised = read(OsStr::new("")).unwrap_err();
    assert_eq!(
        (raised.class.as_str(), raised.words.as_str()),
        ("IsADirectoryError", "[Errno 21] Is a directory: '.'")
    );
    let mut undecodable = at.as_os_str().as_bytes().to_vec();
    undecodable.extend_from_slice(b"/missing\xff/r");
    let raised = write(&os(&undecodable), b"").unwrap_err();
    assert_eq!(
        raised.words,
        format!(
            "[Errno 2] No such file or directory: '{}/missing\\udcff/r'",
            at.display()
        )
    );
    // The codes of Python's errnomap, and one past it.
    for (code, class) in [
        (13, "PermissionError"),
        (1, "PermissionError"),
        (17, "FileExistsError"),
        (11, "BlockingIOError"),
        (5, "OSError"),
    ] {
        assert_eq!(os_class(code), class);
    }
    let raised = os_error(&std::io::Error::from_raw_os_error(5), Path::new("x"));
    assert_eq!(raised.words, "[Errno 5] Input/output error: 'x'");
}

/// Restores environment variables on drop (safe under `--test-threads=1`).
struct EnvGuard {
    saved: Vec<(&'static str, Option<OsString>)>,
}

impl EnvGuard {
    fn set(vars: &[(&'static str, Option<&OsStr>)]) -> Self {
        let mut saved = Vec::with_capacity(vars.len());
        for &(name, value) in vars {
            saved.push((name, std::env::var_os(name)));
            // SAFETY: program_rust_test runs with `--test-threads=1`.
            unsafe {
                match value {
                    Some(v) => std::env::set_var(name, v),
                    None => std::env::remove_var(name),
                }
            }
        }
        Self { saved }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (name, previous) in self.saved.drain(..).rev() {
            // SAFETY: program_rust_test runs with `--test-threads=1`.
            unsafe {
                match previous {
                    Some(value) => std::env::set_var(name, value),
                    None => std::env::remove_var(name),
                }
            }
        }
    }
}

#[test]
fn a_runfile_is_refused_when_not_normalized() {
    let at = directory("unnormalized");
    let dir = runfiles::Runfiles::builder()
        .directory(&at)
        .build()
        .expect("directory runfiles");
    for path in [
        "_main/ledare/pdk/subdir/../gf180mcuD.binpb",
        "_main/ledare/pdk/subdir//missing.binpb",
        "_main/ledare/pdk/./x.binpb",
        "_main/ledare/pdk/x/.",
    ] {
        let raised = runfile_in(&dir, OsStr::new(path)).unwrap_err();
        assert_eq!(raised.class, "ValueError");
        assert_eq!(raised.words, format!("path is not normalized: \"{path}\""));
    }
    // `...binpb` is a normal filename (not `..`), so it reports missing.
    let raised = runfile_in(&dir, OsStr::new("_main/ledare/pdk/...binpb")).unwrap_err();
    assert_eq!(
        (raised.class.as_str(), raised.words.as_str()),
        (
            "FileNotFoundError",
            "_main/ledare/pdk/...binpb is not in the runfiles; is the PDK a dependency?"
        )
    );
}

#[test]
fn a_runfile_is_found_through_rules_rust_runfiles() {
    let at = directory("runfiles");
    let pdks = at.join("tree/_main/ledare/pdk");
    std::fs::create_dir_all(&pdks).unwrap();
    std::fs::write(pdks.join("x.binpb"), b"x").unwrap();
    let wanted = OsStr::new("_main/ledare/pdk/x.binpb");
    // Under the directory.
    let dir = runfiles::Runfiles::builder()
        .directory(at.join("tree"))
        .build()
        .expect("directory runfiles");
    assert_eq!(runfile_in(&dir, wanted).unwrap(), pdks.join("x.binpb"));
    let raised = runfile_in(&dir, OsStr::new("_main/ledare/pdk/y.binpb")).unwrap_err();
    assert_eq!(raised.class, "FileNotFoundError");
    assert_eq!(
        raised.words,
        "_main/ledare/pdk/y.binpb is not in the runfiles; is the PDK a dependency?"
    );
    // By a manifest that names the file's directory, not the file, and a
    // repository mapping.
    let manifest_text = format!("_main/ledare/pdk {}\n", pdks.display());
    let listed = runfiles::Runfiles::builder()
        .manifest(&manifest_text)
        .repo_mapping(",ledare,_main\n")
        .build()
        .expect("manifest runfiles");
    assert_eq!(runfile_in(&listed, wanted).unwrap(), pdks.join("x.binpb"));
    assert_eq!(
        runfile_in(&listed, OsStr::new("ledare/ledare/pdk/x.binpb")).unwrap(),
        pdks.join("x.binpb")
    );
    // A name with non-ASCII components not present in the manifest.
    let raised = runfile_in(&listed, OsStr::new("_main/ledare/é/ü")).unwrap_err();
    assert_eq!(
        (raised.class.as_str(), raised.words.as_str()),
        (
            "FileNotFoundError",
            "_main/ledare/é/ü is not in the runfiles; is the PDK a dependency?"
        )
    );
    // Escaped spaces in manifest keys.
    let escaped = runfiles::Runfiles::builder()
        .manifest(format!(
            " _main/ledare\\spdk/x.binpb {}/x.binpb\n",
            pdks.display()
        ))
        .build()
        .expect("escaped manifest");
    assert_eq!(
        runfile_in(&escaped, OsStr::new("_main/ledare pdk/x.binpb")).unwrap(),
        pdks.join("x.binpb")
    );
    // Missing manifest via RUNFILES_MANIFEST_FILE: read before path validation,
    // holding Rust io::Error wording whole.
    let gone = at.join("gone//MANIFEST");
    {
        let _guard = EnvGuard::set(&[
            ("RUNFILES_MANIFEST_FILE", Some(gone.as_os_str())),
            ("RUNFILES_DIR", None),
        ]);
        let raised = runfile(wanted).unwrap_err();
        assert_eq!(
            (raised.class.as_str(), raised.words.as_str()),
            (
                "FileNotFoundError",
                "runfiles: No such file or directory (os error 2)"
            )
        );
        let refused = OsStr::new("_main/ledare/pdk/subdir/../x.binpb");
        assert_eq!(runfile(refused).unwrap_err().class, "FileNotFoundError");
    }
    // Non-UTF-8 manifest via RUNFILES_MANIFEST_FILE: holds Rust UTF-8 error whole.
    let bad_utf8 = at.join("BAD_MANIFEST");
    std::fs::write(&bad_utf8, b"_main/ledare/pdk /tmp\nx \xff\n").unwrap();
    {
        let _guard = EnvGuard::set(&[
            ("RUNFILES_MANIFEST_FILE", Some(bad_utf8.as_os_str())),
            ("RUNFILES_DIR", None),
        ]);
        let raised = runfile(wanted).unwrap_err();
        assert_eq!(
            (raised.class.as_str(), raised.words.as_str()),
            ("OSError", "runfiles: stream did not contain valid UTF-8")
        );
    }
    // Non-I/O RunfilesError variants hold our plain-English wordings whole.
    for (error, expected_class, expected_words) in [
        (
            runfiles::RunfilesError::RunfilesDirNotFound,
            "FileNotFoundError",
            "_main/ledare/pdk/x.binpb is not in the runfiles; is the PDK a dependency?",
        ),
        (
            runfiles::RunfilesError::RunfilesManifestInvalidFormat,
            "ValueError",
            "runfiles: manifest could not be parsed",
        ),
        (
            runfiles::RunfilesError::RepoMappingNotFound,
            "FileNotFoundError",
            "runfiles: repo mapping file was not found",
        ),
        (
            runfiles::RunfilesError::RepoMappingInvalidFormat,
            "ValueError",
            "runfiles: repo mapping file could not be parsed",
        ),
        (
            runfiles::RunfilesError::RunfileNotFound(PathBuf::from("_main/y")),
            "FileNotFoundError",
            "runfiles: _main/y was not found",
        ),
    ] {
        let raised = runfiles_error(error, wanted);
        assert_eq!(
            (raised.class.as_str(), raised.words.as_str()),
            (expected_class, expected_words)
        );
    }
}

#[test]
fn a_runfile_that_the_system_refuses_is_python_s_error() {
    use std::os::unix::fs::PermissionsExt;
    let at = directory("refused");
    let locked = at.join("_main/locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("x.binpb"), b"x").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let searched = std::fs::metadata(locked.join("x.binpb"));
    let dir = runfiles::Runfiles::builder()
        .directory(&at)
        .build()
        .expect("directory runfiles");
    let found = runfile_in(&dir, OsStr::new("_main/locked/x.binpb"));
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    // One who may search every directory, as root may, finds the file.
    if searched.is_ok() {
        return;
    }
    let raised = found.unwrap_err();
    assert_eq!(raised.class, "PermissionError");
    assert_eq!(
        raised.words,
        format!(
            "[Errno 13] Permission denied: '{}'",
            locked.join("x.binpb").display()
        )
    );
}

#[test]
fn runfiles_dir_ignores_a_stale_manifest_and_maps_non_utf8_and_absolute_needs_no_runfiles() {
    use std::os::unix::ffi::OsStrExt;
    let at = directory("stale_and_non_utf8");
    let pdk = at.join("_main/ledare/pdk/sky130A.binpb");
    std::fs::create_dir_all(pdk.parent().unwrap()).unwrap();
    std::fs::write(&pdk, b"pdk").unwrap();
    std::fs::write(
        at.join("MANIFEST"),
        "_main/ledare/pdk/sky130A.binpb /nonexistent/former/sky130A.binpb\n",
    )
    .unwrap();
    std::fs::write(at.join("_repo_mapping"), ",review_alias,review_canonical\n").unwrap();
    let tree = at.join("review_canonical/tree");
    std::fs::create_dir_all(&tree).unwrap();
    let non_utf8 = tree.join(OsStr::from_bytes(b"listed-\xff.binpb"));
    let created_non_utf8 = std::fs::write(&non_utf8, b"ok").is_ok();

    {
        let _guard = EnvGuard::set(&[
            ("RUNFILES_MANIFEST_FILE", None),
            ("RUNFILES_DIR", Some(at.as_os_str())),
            ("TEST_SRCDIR", None),
        ]);
        // Stale MANIFEST inside RUNFILES_DIR is ignored in favor of the directory.
        assert_eq!(
            runfile(OsStr::new("_main/ledare/pdk/sky130A.binpb")),
            Ok(pdk.clone())
        );
        // Repo mapping applies to non-UTF-8 paths in directory mode.
        if created_non_utf8 {
            assert_eq!(
                runfile(OsStr::from_bytes(b"review_alias/tree/listed-\xff.binpb")),
                Ok(non_utf8)
            );
        }
    }

    // Invalid RUNFILES_DIR (nonexistent or regular file) falls through to a
    // valid TEST_SRCDIR directory instead of masking it.
    let missing_dir = at.join("does_not_exist");
    let not_a_dir = at.join("regular_file");
    std::fs::write(&not_a_dir, b"not a dir").unwrap();
    for bad_dir in [&missing_dir, &not_a_dir] {
        let _guard = EnvGuard::set(&[
            ("RUNFILES_MANIFEST_FILE", None),
            ("RUNFILES_DIR", Some(bad_dir.as_os_str())),
            ("TEST_SRCDIR", Some(at.as_os_str())),
        ]);
        assert_eq!(
            runfile(OsStr::new("_main/ledare/pdk/sky130A.binpb")),
            Ok(pdk.clone())
        );
    }

    // Manifest mode with a mapped alias must never fall back to an unmapped
    // alias entry when looking up a non-UTF-8 path, even if the unmapped target
    // exists on disk.
    let wrong_tree = at.join("wrong-tree");
    let right_tree = at.join("right-tree");
    std::fs::create_dir_all(&wrong_tree).unwrap();
    std::fs::create_dir_all(&right_tree).unwrap();
    let wrong_file = wrong_tree.join(OsStr::from_bytes(b"bad-\xff"));
    let right_file = right_tree.join(OsStr::from_bytes(b"bad-\xff"));
    if std::fs::write(&wrong_file, b"wrong").is_ok()
        && std::fs::write(&right_file, b"right").is_ok()
    {
        let unmapped_only = runfiles::Runfiles::builder()
            .manifest(format!(
                "alias/tree {}\nunmapped/tree {}\n",
                wrong_tree.display(),
                right_tree.display()
            ))
            .repo_mapping(",alias,canonical\n")
            .build()
            .expect("manifest runfiles");
        let raised =
            runfile_in(&unmapped_only, OsStr::from_bytes(b"alias/tree/bad-\xff")).unwrap_err();
        assert_eq!(
            (raised.class.as_str(), raised.words.as_str()),
            (
                "FileNotFoundError",
                r"alias/tree/bad-\udcff is not in the runfiles; is the PDK a dependency?"
            )
        );
        assert_eq!(
            runfile_in(&unmapped_only, OsStr::from_bytes(b"unmapped/tree/bad-\xff")),
            Ok(right_file.clone())
        );
        let mapped = runfiles::Runfiles::builder()
            .manifest(format!(
                "alias/tree {}\ncanonical/tree {}\n",
                wrong_tree.display(),
                right_tree.display()
            ))
            .repo_mapping(",alias,canonical\n")
            .build()
            .expect("manifest runfiles");
        assert_eq!(
            runfile_in(&mapped, OsStr::from_bytes(b"alias/tree/bad-\xff")),
            Ok(right_file)
        );
    }

    // Absolute paths resolve without creating runfiles.
    assert_eq!(
        runfile_with(pdk.as_os_str(), || {
            Err(runfiles::RunfilesError::RunfilesDirNotFound)
        }),
        Ok(pdk)
    );
}
