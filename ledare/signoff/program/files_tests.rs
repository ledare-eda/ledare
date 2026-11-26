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
fn the_runfiles_are_the_manifest_s_before_the_directory_s() {
    let variables = |set: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            set.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| OsString::from(v))
        }
    };
    let both = Runfiles::of(variables(&[
        ("RUNFILES_DIR", "/d"),
        ("RUNFILES_MANIFEST_FILE", "/m"),
    ]));
    assert!(matches!(both, Runfiles::Manifest(m) if m == "/m"));
    let empty = Runfiles::of(variables(&[
        ("RUNFILES_DIR", "/d"),
        ("RUNFILES_MANIFEST_FILE", ""),
    ]));
    assert!(matches!(empty, Runfiles::Directory(d) if d == "/d"));
    assert!(matches!(
        Runfiles::of(variables(&[("RUNFILES_DIR", "")])),
        Runfiles::Found
    ));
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
    // By a manifest that names the file's directory, not the file.
    let manifest = at.join("MANIFEST");
    std::fs::write(
        &manifest,
        format!(
            "_repo_mapping {}\n_main/ledare/pdk {}\n",
            at.display(),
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
fn a_manifest_that_is_not_utf_8_is_refused_in_cpython_s_words() {
    let at = directory("undecodable");
    let manifest = at.join("MANIFEST");
    let listed = Runfiles::Manifest(manifest.clone().into_os_string());
    let unused = |_: &OsStr| -> Option<PathBuf> { None };
    let wanted = OsStr::new("_main/ledare/pdk/x.binpb");
    for (bytes, words) in [
        (
            &b"ab \xff\n"[..],
            "'utf-8' codec can't decode byte 0xff in position 3: invalid start byte",
        ),
        (
            &b"ab \xf0\x9f\x98A\n"[..],
            "'utf-8' codec can't decode bytes in position 3-5: invalid continuation byte",
        ),
        (
            &b"ab \xe2\x82"[..],
            "'utf-8' codec can't decode bytes in position 0-1: unexpected end of data",
        ),
    ] {
        std::fs::write(&manifest, bytes).unwrap();
        let raised = runfile(&listed, wanted, unused).unwrap_err();
        assert_eq!(
            (raised.class.as_str(), raised.words.as_str()),
            ("UnicodeDecodeError", words)
        );
    }
    // A line's error before a later chunk's byte, and a byte's place in
    // the chunk that it is decoded of, after a sequence that the chunk
    // before cut.
    let mut bytes = b"alone\n".to_vec();
    bytes.resize(9000, b'a');
    bytes.extend_from_slice(b" b\xff\n");
    std::fs::write(&manifest, &bytes).unwrap();
    assert_eq!(
        runfile(&listed, wanted, unused).unwrap_err().class,
        "ValueError"
    );
    let mut bytes = b"a ".to_vec();
    bytes.resize(8191, b'a');
    bytes.extend_from_slice("€\n b \u{ff}".as_bytes());
    bytes.extend_from_slice(b"\xff\n");
    std::fs::write(&manifest, &bytes).unwrap();
    assert_eq!(
        runfile(&listed, wanted, unused).unwrap_err().words,
        "'utf-8' codec can't decode byte 0xff in position 9: invalid start byte"
    );
    // Chunks of 8,192 bytes whatever their characters' lengths, a byte at
    // 25,000 at 424 of the fourth.
    let mut bytes = "a é\n".repeat(5000).into_bytes();
    bytes.push(0xff);
    std::fs::write(&manifest, &bytes).unwrap();
    assert_eq!(
        runfile(&listed, wanted, unused).unwrap_err().words,
        "'utf-8' codec can't decode byte 0xff in position 424: invalid start byte"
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
