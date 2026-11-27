//! The runfiles as rules_python's library finds them, and a temporary
//! directory as `tempfile` makes one, in Python's classes and words.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt;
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

/// The variables of `set`, as `std::env::var_os` gives them.
fn variables(set: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
    move |name: &str| {
        set.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| OsString::from(v))
    }
}

fn unused(_: &OsStr) -> Option<PathBuf> {
    None
}

#[test]
fn the_runfiles_are_the_manifest_s_before_the_directory_s() {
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

/// What `Rlocation` refuses, of every strategy, each ValueError's words as
/// rules_python's: of a directory's runfiles, `scratch/./x` among them,
/// which a join would find.
#[test]
fn a_path_is_refused_as_rlocation_refuses_it() {
    let at = directory("refused_paths");
    let runfiles = Runfiles::Directory(at.clone().into_os_string());
    let found = |_: &OsStr| -> Option<PathBuf> { panic!("looked up a refused path") };
    for path in [
        "_main/ledare/pdk/subdir/../gf180mcuD.binpb",
        "_main/ledare/pdk/...binpb",
        "_main/ledare/pdk/subdir//missing.binpb",
        "_main/ledare/pdk/./x.binpb",
        "scratch/./review_report_manifest",
        "./x",
        "../x",
        "_main/ledare/pdk/x/.",
    ] {
        assert_eq!(
            rlocation(&runfiles, OsStr::new(path), MAIN, found),
            Err(("ValueError", format!("path is not normalized: \"{path}\""))),
            "{path}"
        );
    }
    assert_eq!(
        rlocation(&runfiles, OsStr::new(""), MAIN, found),
        Err(("ValueError", String::new()))
    );
    assert_eq!(
        rlocation(&runfiles, OsStr::new("\\x"), MAIN, found),
        Err((
            "ValueError",
            "path is absolute without a drive letter: \"\\x\"".to_string()
        ))
    );
    // An absolute path as it is, of every strategy.
    for runfiles in [&runfiles, &Runfiles::Found] {
        assert_eq!(
            rlocation(runfiles, OsStr::new("/a/b"), MAIN, found),
            Ok(Some(PathBuf::from("/a/b")))
        );
    }
    // A byte that isn't UTF-8 in the words as Python writes them.
    assert_eq!(
        rlocation(
            &runfiles,
            &OsString::from_vec(b"a/./\xff".to_vec()),
            MAIN,
            found
        ),
        Err((
            "ValueError",
            "path is not normalized: \"a/./\\udcff\"".to_string()
        ))
    );
}

/// A path by the manifest's own link, else its nearest directory's, as
/// rules_python's `RlocationChecked` finds it; a manifest that isn't there
/// raised as `open` raises it, before the path is refused.
#[test]
fn a_path_is_found_where_rules_python_finds_it() {
    let at = directory("manifests");
    let scratch = at.join("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::write(scratch.join("review_report_manifest"), b"x").unwrap();
    let manifest = at.join("MANIFEST");
    let mapping = at.join("repo_mapping");
    std::fs::write(&mapping, b",apparent,_main\n").unwrap();
    std::fs::write(
        &manifest,
        format!(
            "_repo_mapping {}\n_main/dir {}\n",
            mapping.display(),
            scratch.display()
        ),
    )
    .unwrap();
    let listed = Runfiles::Manifest(manifest.clone().into_os_string());
    let wanted = OsStr::new("_main/dir/review_report_manifest");
    assert_eq!(
        rlocation(&listed, wanted, MAIN, unused),
        Ok(Some(scratch.join("review_report_manifest")))
    );
    assert_eq!(
        rlocation(&listed, OsStr::new("_main/elsewhere/x"), MAIN, unused),
        Ok(None)
    );
    // Escaped links, and a line of no target, its link its own.
    std::fs::write(
        &manifest,
        format!(
            " _main/a\\sb/x {}/review_report_manifest\nalone \n",
            scratch.display()
        ),
    )
    .unwrap();
    assert_eq!(
        rlocation(&listed, OsStr::new("_main/a b/x"), MAIN, unused),
        Ok(Some(scratch.join("review_report_manifest")))
    );
    assert_eq!(
        rlocation(&listed, OsStr::new("alone"), MAIN, unused),
        Ok(Some(PathBuf::from("alone")))
    );
    std::fs::write(&manifest, "no target\nalone\n").unwrap();
    assert_eq!(
        rlocation(&listed, wanted, MAIN, unused),
        Err((
            "ValueError",
            "not enough values to unpack (expected 2, got 1)".to_string()
        ))
    );
    // Under a directory, joined as `posixpath.join` joins them.
    for root in [at.clone().into_os_string(), {
        let mut slashed = at.clone().into_os_string();
        slashed.push("/");
        slashed
    }] {
        assert_eq!(
            rlocation(
                &Runfiles::Directory(root),
                OsStr::new("scratch/review_report_manifest"),
                MAIN,
                unused
            ),
            Ok(Some(scratch.join("review_report_manifest")))
        );
    }
    // Found by the program where the environment names none.
    let mine = |path: &OsStr| Some(PathBuf::from("/mine").join(path));
    assert_eq!(
        rlocation(&Runfiles::Found, OsStr::new("_main/x"), MAIN, mine),
        Ok(Some(PathBuf::from("/mine/_main/x")))
    );
    // A manifest that isn't there, opened by its name as given, before the
    // path is refused.
    let gone = at.join("gone//MANIFEST");
    let raised = rlocation(
        &Runfiles::Manifest(gone.clone().into_os_string()),
        OsStr::new("a/../x"),
        MAIN,
        unused,
    );
    assert_eq!(
        raised,
        Err((
            "FileNotFoundError",
            format!("[Errno 2] No such file or directory: '{}'", gone.display())
        ))
    );
}

#[test]
fn a_manifest_that_is_not_utf_8_is_refused_in_cpython_s_words() {
    let at = directory("undecodable");
    let manifest = at.join("MANIFEST");
    let listed = Runfiles::Manifest(manifest.clone().into_os_string());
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
        assert_eq!(
            rlocation(&listed, wanted, MAIN, unused),
            Err(("UnicodeDecodeError", words.to_string()))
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
        rlocation(&listed, wanted, MAIN, unused).unwrap_err().0,
        "ValueError"
    );
    let mut bytes = b"a ".to_vec();
    bytes.resize(8191, b'a');
    bytes.extend_from_slice("€\n b \u{ff}".as_bytes());
    bytes.extend_from_slice(b"\xff\n");
    std::fs::write(&manifest, &bytes).unwrap();
    assert_eq!(
        rlocation(&listed, wanted, MAIN, unused).unwrap_err().1,
        "'utf-8' codec can't decode byte 0xff in position 9: invalid start byte"
    );
    // Chunks of 8,192 bytes whatever their characters' lengths, a byte at
    // 25,000 at 424 of the fourth.
    let mut bytes = "a é\n".repeat(5000).into_bytes();
    bytes.push(0xff);
    std::fs::write(&manifest, &bytes).unwrap();
    assert_eq!(
        rlocation(&listed, wanted, MAIN, unused).unwrap_err().1,
        "'utf-8' codec can't decode byte 0xff in position 424: invalid start byte"
    );
}

/// `Path.exists()`: a file or a directory; not one that isn't there, nor
/// one under a file, nor a path that isn't one.
#[test]
fn a_file_exists_as_path_exists_asks_it() {
    let at = directory("existing");
    std::fs::write(at.join("file"), b"x").unwrap();
    assert_eq!(exists(&at.join("file")), Ok(true));
    assert_eq!(exists(&at), Ok(true));
    assert_eq!(exists(&at.join("missing")), Ok(false));
    assert_eq!(exists(&at.join("file/under")), Ok(false));
    assert_eq!(exists(Path::new("a\0b")), Ok(false));
}

/// `os.path.normpath` of each, as Python 3.12 gives it.
#[test]
fn a_path_is_normalized_as_normpath_normalizes_it() {
    for (path, normal) in [
        ("", "."),
        (".", "."),
        ("/", "/"),
        ("//", "//"),
        ("///", "/"),
        ("//a//b/", "//a/b"),
        ("/a/./b/../c", "/a/c"),
        ("/..", "/"),
        ("/../a", "/a"),
        ("..", ".."),
        ("../../a", "../../a"),
        ("a/../..", ".."),
        ("a/..", "."),
        ("a/b/../../../c", "../c"),
    ] {
        assert_eq!(normpath(path.as_bytes()), normal.as_bytes(), "{path}");
    }
}

/// Where no `TMPDIR` is, `TEMP`, as `tempfile` searches them; one that
/// can't be written skipped; the working directory last, and the words of
/// none.
#[test]
fn the_temporary_directory_is_tempfile_s() {
    let at = directory("temporary");
    let temp = at.join("temp");
    std::fs::create_dir_all(&temp).unwrap();
    let cwd = || Ok(at.clone());
    let given = |set: Vec<(&'static str, OsString)>| {
        move |name: &str| set.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone())
    };
    let missing = at.join("missing").into_os_string();
    let found = temporary_directory_in(
        &given(vec![
            ("TMPDIR", missing.clone()),
            ("TEMP", temp.clone().into_os_string()),
        ]),
        &cwd,
        PLACES,
    );
    assert_eq!(found, Ok(temp.clone().into_os_string().into_vec()));
    // Relative, made absolute of the working directory and normalized; an
    // empty one skipped.
    let found = temporary_directory_in(
        &given(vec![
            ("TMPDIR", "".into()),
            ("TEMP", "./temp/../temp/".into()),
        ]),
        &cwd,
        PLACES,
    );
    assert_eq!(found, Ok(temp.clone().into_os_string().into_vec()));
    // Nothing left in the directory that it tried.
    assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
}

/// A new directory in the temporary directory, `tmp` and eight of
/// `tempfile`'s characters, of mode 0700 whatever the umask lets; its
/// absolute path.
#[test]
fn a_temporary_directory_is_made_as_mkdtemp_makes_it() {
    use std::os::unix::fs::PermissionsExt;
    let at = directory("mkdtemp");
    let cwd = || Ok(at.clone());
    let made = mkdtemp_in(&variables(&[("TMPDIR", "")]), &cwd, PLACES);
    let made = made.expect("made");
    assert!(made.is_absolute());
    let mode = std::fs::metadata(&made).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
    assert_eq!(mode & 0o700, 0o700, "{mode:o}");
    let name = made.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("tmp") && name.len() == 11, "{name}");
    assert!(
        name[3..]
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    );
    // Each new.
    let again = mkdtemp_in(&variables(&[("TMPDIR", "")]), &cwd, PLACES).expect("made");
    assert_ne!(made, again);
    // In TMPDIR where it is given, normalized.
    let tmpdir = at.join("t");
    std::fs::create_dir_all(&tmpdir).unwrap();
    let mut given = tmpdir.clone().into_os_string();
    given.push("//.");
    let set = given.clone();
    let made = mkdtemp_in(
        &move |name: &str| (name == "TMPDIR").then(|| set.clone()),
        &cwd,
        PLACES,
    )
    .expect("made");
    assert_eq!(made.parent(), Some(tmpdir.as_path()));
}

/// A directory that can't be written passed over; the words of none, the
/// candidates as Python's list writes them, of the system's places and the
/// working directory, `.` where there is none.
#[test]
fn no_temporary_directory_is_tempfile_s_error() {
    use std::os::unix::fs::PermissionsExt;
    let at = directory("unusable");
    let locked = at.join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();
    // One who may write anywhere, as root may, finds it usable.
    let writable = std::fs::write(locked.join("probe"), b"x").is_ok();
    let _ = std::fs::remove_file(locked.join("probe"));
    let set = locked.clone().into_os_string();
    let variable = move |name: &str| (name == "TMPDIR").then(|| set.clone());
    let cwd = || Ok(locked.clone());
    let passed = temporary_directory_in(&variable, &cwd, PLACES);
    let none = temporary_directory_in(&variable, &cwd, &[b"/nonexistent/it's"]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    if writable {
        return;
    }
    assert_ne!(passed, Ok(locked.clone().into_os_string().into_vec()));
    assert_eq!(
        none,
        Err((
            "FileNotFoundError",
            format!(
                "[Errno 2] No usable temporary directory found in ['{0}', \"/nonexistent/it's\", \
                 '{0}']",
                locked.display()
            )
        ))
    );
    assert_eq!(
        unusable_words(&[b"\xff".to_vec()]).1,
        "[Errno 2] No usable temporary directory found in ['\\udcff']"
    );
}

/// Of no working directory, `.`, in which the directory is made, and then
/// the working directory's error, as `os.path.abspath` raises it.
#[test]
fn a_temporary_directory_of_no_working_directory() {
    let at = directory("no_working_directory");
    let kept = std::env::current_dir().unwrap();
    std::env::set_current_dir(&at).unwrap();
    let gone = || Err(std::io::Error::from_raw_os_error(2));
    let made = mkdtemp_in(&|_: &str| None, &gone, &[]);
    std::env::set_current_dir(kept).unwrap();
    assert_eq!(
        made,
        Err((
            "FileNotFoundError",
            "[Errno 2] No such file or directory".to_string()
        ))
    );
    let named: Vec<String> = std::fs::read_dir(&at)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert!(named.len() == 1 && named[0].starts_with("tmp"), "{named:?}");
}

/// The repository mapping, as `runfiles.Create` loads it, of the manifest's
/// `_repo_mapping` or the directory's: none where it isn't there; else
/// read, its errors raised before any path is looked up, even a canonical
/// one's.
#[test]
fn the_repository_mapping_is_loaded_as_create_loads_it() {
    use std::os::unix::fs::PermissionsExt;
    let at = directory("mappings");
    let file = at.join("x");
    std::fs::write(&file, b"x").unwrap();
    let manifest = at.join("MANIFEST");
    let listed = Runfiles::Manifest(manifest.clone().into_os_string());
    let wanted = OsStr::new("_main/x");
    let mapped = |mapping: &Path| {
        std::fs::write(
            &manifest,
            format!(
                "_repo_mapping {}\n_main/x {}\n",
                mapping.display(),
                file.display()
            ),
        )
        .unwrap();
        rlocation(&listed, wanted, MAIN, unused)
    };
    // A directory, and a file that can't be read.
    assert_eq!(
        mapped(&at),
        Err((
            "IsADirectoryError",
            format!("[Errno 21] Is a directory: '{}'", at.display())
        ))
    );
    let locked = at.join("locked");
    std::fs::write(&locked, b"").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable = std::fs::read(&locked).is_ok();
    let raised = mapped(&locked);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o600)).unwrap();
    if !readable {
        assert_eq!(
            raised,
            Err((
                "PermissionError",
                format!("[Errno 13] Permission denied: '{}'", locked.display())
            ))
        );
    }
    // Lines that aren't three names, and bytes that aren't UTF-8.
    let mapping = at.join("repo_mapping");
    for (bytes, raised) in [
        (
            &b"a,b\n"[..],
            (
                "ValueError",
                "not enough values to unpack (expected 3, got 2)",
            ),
        ),
        (
            &b",a,b\n\n"[..],
            (
                "ValueError",
                "not enough values to unpack (expected 3, got 1)",
            ),
        ),
        (
            &b"a,b,c,d"[..],
            ("ValueError", "too many values to unpack (expected 3)"),
        ),
        (
            &b",a,b\n\xff"[..],
            (
                "UnicodeDecodeError",
                "'utf-8' codec can't decode byte 0xff in position 5: invalid start byte",
            ),
        ),
    ] {
        std::fs::write(&mapping, bytes).unwrap();
        assert_eq!(
            mapped(&mapping),
            Err((raised.0, raised.1.to_string())),
            "{bytes:?}"
        );
    }
    // A line of each boundary that `str.splitlines` splits at.
    std::fs::write(&mapping, ",a,b\r\n,c,d\x0b,e,f\u{2028}".as_bytes()).unwrap();
    assert_eq!(mapped(&mapping), Ok(Some(file.clone())));
    // None where the manifest has none, or it isn't there.
    std::fs::write(&manifest, format!("_main/x {}\n", file.display())).unwrap();
    assert_eq!(
        rlocation(&listed, wanted, MAIN, unused),
        Ok(Some(file.clone()))
    );
    let tree = directory("mapped_tree");
    std::fs::create_dir_all(tree.join("_main")).unwrap();
    std::fs::write(tree.join("_main/x"), b"x").unwrap();
    let under = Runfiles::Directory(tree.clone().into_os_string());
    assert_eq!(
        rlocation(&under, wanted, MAIN, unused),
        Ok(Some(tree.join("_main/x")))
    );
    // Of a directory, its own `_repo_mapping`.
    std::fs::create_dir_all(tree.join("_repo_mapping")).unwrap();
    assert_eq!(
        rlocation(&under, wanted, MAIN, unused),
        Err((
            "IsADirectoryError",
            format!(
                "[Errno 21] Is a directory: '{}'",
                tree.join("_repo_mapping").display()
            )
        ))
    );
}

/// A path's first name mapped from an apparent repository's to its
/// canonical one's, as the main repository's mapping maps it, exactly or
/// by a prefix of every repository's, `*`; of no other repository's, and
/// not a path of one name.
#[test]
fn a_path_s_repository_is_mapped_as_rlocation_maps_it() {
    let at = directory("mapped");
    let tree = at.join("tree");
    std::fs::create_dir_all(tree.join("canonical+")).unwrap();
    std::fs::write(
        tree.join("_repo_mapping"),
        b"apparent,apparent,elsewhere\n,apparent,canonical+\nother,apparent,elsewhere\n*,starred,canonical+\nx*,prefixed,elsewhere\n",
    )
    .unwrap();
    let under = Runfiles::Directory(tree.clone().into_os_string());
    let found = |path: &str| rlocation(&under, OsStr::new(path), MAIN, unused);
    assert_eq!(found("apparent/x"), Ok(Some(tree.join("canonical+/x"))));
    assert_eq!(found("starred/x"), Ok(Some(tree.join("canonical+/x"))));
    assert_eq!(found("prefixed/x"), Ok(Some(tree.join("prefixed/x"))));
    assert_eq!(found("apparent"), Ok(Some(tree.join("apparent"))));
    // A first name and no other, as `not remainder` reads it.
    let mut slashed = tree.clone().into_os_string();
    slashed.push("/apparent/");
    assert_eq!(
        found("apparent/").map(|path| path.map(PathBuf::into_os_string)),
        Ok(Some(slashed))
    );
    assert_eq!(found("canonical+/x"), Ok(Some(tree.join("canonical+/x"))));
}

/// The temporary directory found once a process, as `tempfile` keeps it:
/// a TMPDIR set after it moves nothing. The one test of the process's.
#[test]
fn the_temporary_directory_is_found_once() {
    let at = directory("found_once");
    let (first, second) = (at.join("first"), at.join("second"));
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let cwd = || Ok(at.clone());
    let of = |tmpdir: &PathBuf| {
        let set = tmpdir.clone().into_os_string();
        move |name: &str| (name == "TMPDIR").then(|| set.clone())
    };
    let made = mkdtemp(&of(&first), &cwd).expect("made");
    assert_eq!(made.parent(), Some(first.as_path()));
    let again = mkdtemp(&of(&second), &cwd).expect("made");
    assert_eq!(again.parent(), Some(first.as_path()));
    // Not searched again: the working directory, a candidate, not asked.
    let asked = std::cell::Cell::new(0);
    let counted = || {
        asked.set(asked.get() + 1);
        Ok(at.clone())
    };
    assert_eq!(
        temporary_directory(&of(&second), &counted),
        Ok(first.into_os_string().into_vec())
    );
    assert_eq!(asked.get(), 0);
}

/// A name mapped to the main repository's, "", is a path from the root,
/// "/x": under a directory, that path itself, as `posixpath.join` drops
/// the root before it; by a manifest, its own link.
#[test]
fn a_name_mapped_to_the_main_repository_is_a_path_from_the_root() {
    let at = directory("mapped_to_main");
    let tree = at.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("_repo_mapping"), b",self,\n").unwrap();
    let under = Runfiles::Directory(tree.clone().into_os_string());
    assert_eq!(
        rlocation(&under, OsStr::new("self/x"), MAIN, unused),
        Ok(Some(PathBuf::from("/x")))
    );
    let manifest = at.join("MANIFEST");
    let listed = Runfiles::Manifest(manifest.clone().into_os_string());
    let file = at.join("file");
    std::fs::write(&file, b"x").unwrap();
    std::fs::write(
        &manifest,
        format!("_repo_mapping {}\n", tree.join("_repo_mapping").display()),
    )
    .unwrap();
    assert_eq!(
        rlocation(&listed, OsStr::new("self/x"), MAIN, unused),
        Ok(None)
    );
    std::fs::write(
        &manifest,
        format!(
            "_repo_mapping {}\n/x {}\n",
            tree.join("_repo_mapping").display(),
            file.display()
        ),
    )
    .unwrap();
    assert_eq!(
        rlocation(&listed, OsStr::new("self/x"), MAIN, unused),
        Ok(Some(file))
    );
}

/// A mapping's file of a name that holds a NUL, which `open` refuses as
/// Python refuses it.
#[test]
fn a_mapping_of_a_name_of_a_nul_is_refused_as_open_refuses_it() {
    let at = directory("nul_mapping");
    let manifest = at.join("MANIFEST");
    std::fs::write(&manifest, b"_repo_mapping a\0b\n").unwrap();
    let listed = Runfiles::Manifest(manifest.into_os_string());
    assert_eq!(
        rlocation(&listed, OsStr::new("_main/x"), MAIN, unused),
        Err(("ValueError", "embedded null byte".to_string()))
    );
}

/// Of a mapping that maps anything, the caller's repository: the mapping
/// of its own source, and a caller outside the runfiles tree refused as
/// `CurrentRepository` refuses it, even of a canonical path; of no
/// mapping, no caller asked.
#[test]
fn a_lookup_is_of_its_caller_s_repository() {
    let at = directory("callers");
    let tree = at.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(
        tree.join("_repo_mapping"),
        b",self,main+\nother,self,other+\nother*,starred,prefixed+\n",
    )
    .unwrap();
    let under = Runfiles::Directory(tree.clone().into_os_string());
    let found =
        |path: &str, caller: Caller<'_>| rlocation(&under, OsStr::new(path), caller, unused);
    assert_eq!(found("self/x", MAIN), Ok(Some(tree.join("main+/x"))));
    let other = Caller::Repository(b"other");
    assert_eq!(found("self/x", other), Ok(Some(tree.join("other+/x"))));
    assert_eq!(
        found("starred/x", other),
        Ok(Some(tree.join("prefixed+/x")))
    );
    assert_eq!(found("starred/x", MAIN), Ok(Some(tree.join("starred/x"))));
    let outside = Caller::Outside {
        file: b"/elsewhere/report_files.py",
        root: b"/runfiles",
    };
    for path in ["self/x", "_main/x"] {
        assert_eq!(
            found(path, outside),
            Err((
                "ValueError",
                "/elsewhere/report_files.py does not lie under the runfiles root /runfiles"
                    .to_string()
            ))
        );
    }
    // Refused paths before the caller, and an absolute path as it is.
    assert_eq!(
        found("a/../x", outside).unwrap_err().1,
        "path is not normalized: \"a/../x\""
    );
    assert_eq!(found("/x", outside), Ok(Some(PathBuf::from("/x"))));
    // A prefixed line again its last's, as a dict's key keeps its place
    // and takes its last value; a mapping of prefixed lines alone maps
    // something, so that the caller is asked.
    std::fs::write(
        tree.join("_repo_mapping"),
        b"*,starred,first+\n*,starred,last+\n",
    )
    .unwrap();
    assert_eq!(found("starred/x", MAIN), Ok(Some(tree.join("last+/x"))));
    assert!(found("_main/x", outside).is_err());
    std::fs::write(tree.join("_repo_mapping"), b"").unwrap();
    assert_eq!(found("self/x", outside), Ok(Some(tree.join("self/x"))));
}
