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

#[test]
fn a_runfile_is_refused_as_rlocation_refuses_it() {
    let found = |_: &OsStr| -> Option<PathBuf> { panic!("looked up a refused path") };
    for path in [
        "_main/ledare/pdk/subdir/../gf180mcuD.binpb",
        "_main/ledare/pdk/...binpb",
        "_main/ledare/pdk/subdir//missing.binpb",
        "_main/ledare/pdk/./x.binpb",
        "_main/ledare/pdk/x/.",
    ] {
        let raised = runfile(&Runfiles::Found, OsStr::new(path), found).unwrap_err();
        assert_eq!(raised.class, "ValueError");
        assert_eq!(raised.words, format!("path is not normalized: \"{path}\""));
    }
}

#[test]
fn a_runfile_is_found_where_rules_python_finds_it() {
    let at = directory("runfiles");
    let pdks = at.join("tree/_main/ledare/pdk");
    std::fs::create_dir_all(&pdks).unwrap();
    std::fs::write(pdks.join("x.binpb"), b"x").unwrap();
    let wanted = OsStr::new("_main/ledare/pdk/x.binpb");
    let unused = |_: &OsStr| -> Option<PathBuf> { None };
    // Under the directory.
    let directory = Runfiles::Directory(at.join("tree").into_os_string());
    assert_eq!(
        runfile(&directory, wanted, unused).unwrap(),
        pdks.join("x.binpb")
    );
    let raised = runfile(&directory, OsStr::new("_main/ledare/pdk/y.binpb"), unused).unwrap_err();
    assert_eq!(raised.class, "FileNotFoundError");
    assert_eq!(
        raised.words,
        "_main/ledare/pdk/y.binpb is not in the runfiles; is the PDK a dependency?"
    );
    // By a manifest that names the file's directory, not the file, and a
    // repository mapping, which `runfiles.Create` reads.
    let manifest = at.join("MANIFEST");
    let mapping = at.join("repo_mapping");
    std::fs::write(&mapping, b",ledare,_main\n").unwrap();
    std::fs::write(
        &manifest,
        format!(
            "_repo_mapping {}\n_main/ledare/pdk {}\n",
            mapping.display(),
            pdks.display()
        ),
    )
    .unwrap();
    let listed = Runfiles::Manifest(manifest.clone().into_os_string());
    assert_eq!(
        runfile(&listed, wanted, unused).unwrap(),
        pdks.join("x.binpb")
    );
    // A name of characters past ASCII, its directories searched by
    // characters.
    let raised = runfile(&listed, OsStr::new("_main/ledare/é/ü"), unused).unwrap_err();
    assert_eq!(raised.class, "FileNotFoundError");
    // Escaped links, and a line of no target.
    std::fs::write(
        &manifest,
        format!(" _main/ledare\\spdk/x.binpb {}/x.binpb\n", pdks.display()),
    )
    .unwrap();
    assert_eq!(
        runfile(&listed, OsStr::new("_main/ledare pdk/x.binpb"), unused).unwrap(),
        pdks.join("x.binpb")
    );
    std::fs::write(&manifest, "no target\nalone\n").unwrap();
    let raised = runfile(&listed, wanted, unused).unwrap_err();
    assert_eq!(
        (raised.class.as_str(), raised.words.as_str()),
        (
            "ValueError",
            "not enough values to unpack (expected 2, got 1)"
        )
    );
    // A manifest that isn't there, opened as `open` opens it.
    let gone = Runfiles::Manifest(at.join("gone//MANIFEST").into_os_string());
    let raised = runfile(&gone, wanted, unused).unwrap_err();
    assert_eq!(raised.class, "FileNotFoundError");
    assert!(
        raised.words.ends_with("gone//MANIFEST'"),
        "{}",
        raised.words
    );
    // Read before the path is refused, as `runfiles.Create` read it.
    let refused = OsStr::new("_main/ledare/pdk/subdir/../x.binpb");
    assert_eq!(
        runfile(&gone, refused, unused).unwrap_err().class,
        "FileNotFoundError"
    );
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
    let directory = Runfiles::Directory(at.clone().into_os_string());
    let found = runfile(&directory, OsStr::new("_main/locked/x.binpb"), |_| None);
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
