// Tests of the crate `eda`: a tool run as eda.py runs it, by a fake tool
// that records its arguments, its directory and its environment; its log,
// its output read as Python read it, and its failure; what Python raised;
// the runfiles that a Python program finds; and Tcl's words as eda.py
// writes them.

use super::*;
use std::os::unix::fs::PermissionsExt;

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// The runfiles' variables of a directory, as a test gives them.
fn runfiles() -> Vec<(OsString, OsString)> {
    vec![("RUNFILES_DIR".into(), "/r".into())]
}

/// A tool that writes its arguments, one a line, then its directory and
/// the environment's PDK_ROOT, TZ and RUNFILES_DIR to `seen` beside it,
/// runs `body`, and exits with `status`.
fn tool(at: &Path, body: &str, status: i32) -> PathBuf {
    let tool = at.join("tool");
    let seen = at.join("seen");
    std::fs::write(
        &tool,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do echo \"$a\"; done > {seen}\npwd >> {seen}\n\
             echo \"$PDK_ROOT $TZ $RUNFILES_DIR\" >> {seen}\n{body}\nexit {status}\n",
            seen = seen.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    tool
}

/// A tool that prints "LEDARE one", a line of its own and "LEDARE two" and
/// an error, and exits with `status` (`tool`).
fn fake(at: &Path, status: i32) -> PathBuf {
    tool(
        at,
        "echo 'LEDARE one'; echo other; echo 'LEDARE two'; echo error >&2",
        status,
    )
}

fn seen(at: &Path) -> Vec<String> {
    std::fs::read_to_string(at.join("seen"))
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn klayout_runs_its_script_with_its_variables_in_their_order() {
    let at = directory("klayout");
    let tool = fake(&at, 0);
    let workdir = at.join("run");
    let variables: BTreeMap<String, String> = [("output", "o.gds"), ("input", "i.gds")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    run_klayout(
        &tool,
        &runfiles(),
        Path::new("/pdk"),
        Path::new("/s/fill.rb"),
        &variables,
        &workdir,
    )
    .expect("ran");
    let workdir = std::fs::canonicalize(&workdir).unwrap();
    assert_eq!(
        seen(&at),
        [
            "/s/fill.rb".to_string(),
            "-v".to_string(),
            "input=i.gds".to_string(),
            "-v".to_string(),
            "output=o.gds".to_string(),
            workdir.display().to_string(),
            "/pdk UTC /r".to_string(),
        ]
    );
    assert_eq!(
        std::fs::read_to_string(workdir.join("klayout.log")).unwrap(),
        "LEDARE one\nother\nLEDARE two\nerror\n"
    );
}

#[test]
fn magic_runs_its_script_with_the_pdks_tech_file_alone() {
    let at = directory("magic");
    let tool = fake(&at, 0);
    let workdir = at.join("run");
    let marked = run_magic_with_tech(
        &tool,
        &runfiles(),
        Path::new("/pdk"),
        "sky/m.tech",
        "load x",
        &workdir,
    )
    .expect("ran");
    assert_eq!(marked, ["one", "two"]);
    let canonical = std::fs::canonicalize(&workdir).unwrap();
    assert_eq!(
        seen(&at),
        [
            "-dnull".to_string(),
            "-noconsole".to_string(),
            "-norcfile".to_string(),
            "-T".to_string(),
            "/pdk/sky/m.tech".to_string(),
            "script.tcl".to_string(),
            canonical.display().to_string(),
            "/pdk UTC /r".to_string(),
        ]
    );
    assert_eq!(
        std::fs::read_to_string(workdir.join("script.tcl")).unwrap(),
        "load x\nquit -noprompt\n"
    );
}

#[test]
fn a_tool_that_fails_names_its_log() {
    let at = directory("failing");
    let tool = fake(&at, 3);
    let workdir = at.join("run");
    let failed = run_klayout(
        &tool,
        &runfiles(),
        Path::new("/pdk"),
        Path::new("s.rb"),
        &BTreeMap::new(),
        &workdir,
    );
    assert_eq!(
        failed,
        Err(Failure::Tool(ToolError(format!(
            "KLayout failed; see {}",
            workdir.join("klayout.log").display()
        ))))
    );
    let failed = run_magic_with_tech(
        &tool,
        &runfiles(),
        Path::new("/pdk"),
        "t.tech",
        "",
        &workdir,
    );
    assert_eq!(
        failed,
        Err(Failure::Tool(ToolError(format!(
            "magic failed; see {}",
            workdir.join("magic.log").display()
        ))))
    );
    assert!(workdir.join("magic.log").exists());
}

#[test]
fn a_tool_that_isnt_there_is_pythons_file_not_found_error() {
    let at = directory("missing");
    let missing = at.join("no tool");
    let failed = run_klayout(
        &missing,
        &runfiles(),
        Path::new("/pdk"),
        Path::new("s.rb"),
        &BTreeMap::new(),
        &at.join("run"),
    );
    assert_eq!(
        failed,
        Err(Failure::Raised(Raised {
            class: "FileNotFoundError",
            words: format!(
                "[Errno 2] No such file or directory: '{}'",
                missing.display()
            ),
        }))
    );
    // As `subprocess.run` raised it before any log was written.
    assert!(!at.join("run/klayout.log").exists());
}

#[test]
fn a_path_that_isnt_utf8_is_named_as_pythons_str_names_it() {
    let at = directory("undecodable");
    let missing = at.join(OsStr::from_bytes(b"no tool\xff"));
    let failed = run_klayout(
        &missing,
        &runfiles(),
        Path::new("/pdk"),
        Path::new("s.rb"),
        &BTreeMap::new(),
        &at.join("run"),
    );
    assert_eq!(
        failed,
        Err(Failure::Raised(Raised {
            class: "FileNotFoundError",
            words: format!(
                "[Errno 2] No such file or directory: '{}/no tool\\udcff'",
                at.display()
            ),
        }))
    );
}

#[test]
fn a_path_is_quoted_as_python_quotes_a_str() {
    let repr = |bytes: &[u8]| path_repr(Path::new(OsStr::from_bytes(bytes)));
    assert_eq!(repr(b"/a b"), "'/a b'");
    assert_eq!(repr(b"it's"), "\"it's\"");
    assert_eq!(repr(b"it's \"x\""), "'it\\'s \"x\"'");
    assert_eq!(repr(b"a\\b\tc\xe2\x82"), "'a\\\\b\\tc\\udce2\\udc82'");
    assert_eq!(repr("é\u{200b}".as_bytes()), "'é\\u200b'");
}

#[test]
fn a_tools_output_is_read_as_python_read_it() {
    let at = directory("crlf");
    let tool = tool(
        &at,
        "printf 'LEDARE one\\r\\nother\\rLEDARE two\\r\\n'; printf 'failed\\r\\nagain\\r' >&2",
        0,
    );
    let workdir = at.join("run");
    let marked = run_magic_with_tech(
        &tool,
        &runfiles(),
        Path::new("/pdk"),
        "t.tech",
        "",
        &workdir,
    )
    .expect("ran");
    assert_eq!(marked, ["one", "two"]);
    assert_eq!(
        std::fs::read_to_string(workdir.join("magic.log")).unwrap(),
        "LEDARE one\nother\nLEDARE two\nfailed\nagain\n"
    );
}

#[test]
fn output_that_isnt_utf8_is_pythons_unicode_decode_error() {
    let at = directory("encoding");
    // Its errors first, its output second, which Python decoded first.
    let tool = tool(
        &at,
        "printf 'failed\\377\\r\\n' >&2; printf 'ok \\342\\202'",
        7,
    );
    let workdir = at.join("run");
    let failed = run_klayout(
        &tool,
        &runfiles(),
        Path::new("/pdk"),
        Path::new("s.rb"),
        &BTreeMap::new(),
        &workdir,
    );
    assert_eq!(
        failed,
        Err(Failure::Raised(Raised {
            class: "UnicodeDecodeError",
            words: "'utf-8' codec can't decode bytes in position 3-4: unexpected end of data"
                .to_string(),
        }))
    );
    assert!(!workdir.join("klayout.log").exists());
    let tool = self::tool(&at, "printf 'failed\\377\\r\\n' >&2", 7);
    let failed = run_magic_with_tech(
        &tool,
        &runfiles(),
        Path::new("/pdk"),
        "t.tech",
        "",
        &workdir,
    );
    assert_eq!(
        failed,
        Err(Failure::Raised(Raised {
            class: "UnicodeDecodeError",
            words: "'utf-8' codec can't decode byte 0xff in position 6: invalid start byte"
                .to_string(),
        }))
    );
}

#[test]
fn a_manifest_names_its_runfiles_directory_as_pythons_do() {
    assert_eq!(
        manifest_directory(OsStr::new("/a/b.runfiles/MANIFEST")),
        "/a/b.runfiles"
    );
    assert_eq!(
        manifest_directory(OsStr::new("/a/b.runfiles_manifest")),
        "/a/b.runfiles"
    );
    assert_eq!(manifest_directory(OsStr::new("/a/other")), "");
}

/// A runfiles tree at `at`, `prog.runfiles`, of a program `prog` beside
/// it, which holds the program's own file, a PDK's root by the repository
/// mapping, and a MANIFEST whose targets lie elsewhere.
fn tree(at: &Path) -> PathBuf {
    let root = at.join("prog.runfiles");
    for directory in ["_main/bin", "+pdk+family", "elsewhere"] {
        std::fs::create_dir_all(root.join(directory)).unwrap();
    }
    std::fs::write(root.join("_main/bin/prog"), "").unwrap();
    std::fs::write(root.join("+pdk+family/PDK_ROOT"), "").unwrap();
    std::fs::write(root.join("_repo_mapping"), ",family,+pdk+family\n").unwrap();
    std::fs::write(
        root.join("MANIFEST"),
        format!(
            "_repo_mapping {elsewhere}/mapping\n+pdk+family/PDK_ROOT {elsewhere}/PDK_ROOT\n",
            elsewhere = root.join("elsewhere").display()
        ),
    )
    .unwrap();
    std::fs::write(root.join("elsewhere/mapping"), ",family,+pdk+family\n").unwrap();
    std::fs::write(at.join("prog"), "").unwrap();
    root
}

#[test]
fn the_runfiles_root_is_the_launchers() {
    let at = directory("root");
    let root = tree(&at);
    let none = |_: &str| None::<OsString>;
    let here = at.as_os_str().as_bytes();
    // A program's own `.runfiles` beside it, of a relative path from the
    // shell's directory.
    assert_eq!(
        launcher_root(&none, OsStr::new("prog"), here, "_main/bin/prog"),
        Ok(root.clone().into_os_string())
    );
    // The caller's RUNFILES_DIR where it holds the program, and not where
    // it doesn't.
    let caller = at.join("caller.runfiles");
    std::fs::create_dir_all(caller.join("_main/bin")).unwrap();
    let given = |name: &str| (name == "RUNFILES_DIR").then(|| caller.clone().into_os_string());
    assert_eq!(
        launcher_root(&given, OsStr::new("prog"), here, "_main/bin/other"),
        Ok(root.clone().into_os_string())
    );
    std::fs::write(caller.join("_main/bin/prog"), "").unwrap();
    assert_eq!(
        launcher_root(&given, OsStr::new("prog"), here, "_main/bin/prog"),
        Ok(caller.clone().into_os_string())
    );
    // A manifest's tree.
    let manifest = |name: &str| {
        (name == "RUNFILES_MANIFEST_FILE")
            .then(|| at.join("caller.runfiles_manifest").into_os_string())
    };
    assert_eq!(
        launcher_root(&manifest, OsStr::new("prog"), here, "_main/bin/prog"),
        Ok(caller.into_os_string())
    );
    // A program in a tree, and one by a link.
    let inside = root.join("_main/bin/prog");
    assert_eq!(
        launcher_root(&none, inside.as_os_str(), b"/", "x"),
        Ok(root.clone().into_os_string())
    );
    std::os::unix::fs::symlink(at.join("prog"), at.join("link")).unwrap();
    assert_eq!(
        launcher_root(&none, at.join("link").as_os_str(), b"/", "x"),
        Ok(root.into_os_string())
    );
    assert!(launcher_root(&none, OsStr::new("/nowhere/prog"), b"/", "x").is_err());
}

#[test]
fn a_directorys_files_are_under_it_as_pythons_runfiles_give_them() {
    let at = directory("files");
    let root = tree(&at);
    // Of the directory, though a MANIFEST is in it, as `runfiles.Create`
    // reads a RUNFILES_DIR: each file under the tree.
    let files = Runfiles::of(None, root.clone().into_os_string()).expect("read");
    assert_eq!(
        files.rlocation("family/PDK_ROOT"),
        Some(root.join("+pdk+family/PDK_ROOT"))
    );
    assert_eq!(
        files.variables(),
        [
            (
                OsString::from("RUNFILES_DIR"),
                root.clone().into_os_string()
            ),
            (
                OsString::from("JAVA_RUNFILES"),
                root.clone().into_os_string()
            ),
        ]
    );
    // Of a manifest, where the caller names one: where it leads.
    let manifest = root.join("MANIFEST").into_os_string();
    let files = Runfiles::of(Some(manifest.clone()), root.clone().into_os_string()).expect("read");
    assert_eq!(
        files.rlocation("family/PDK_ROOT"),
        Some(root.join("elsewhere/PDK_ROOT"))
    );
    assert_eq!(
        files.variables(),
        [
            (OsString::from("RUNFILES_MANIFEST_FILE"), manifest),
            (
                OsString::from("RUNFILES_DIR"),
                root.clone().into_os_string()
            ),
            (OsString::from("JAVA_RUNFILES"), root.into_os_string()),
        ]
    );
}

#[test]
fn a_path_is_kept_as_pathlib_keeps_it() {
    assert_eq!(pathlib(OsStr::new("/a//b/./c/")), PathBuf::from("/a/b/c"));
    assert_eq!(pathlib(OsStr::new("//a/../b")), PathBuf::from("//a/../b"));
    assert_eq!(pathlib(OsStr::new("///a")), PathBuf::from("/a"));
    assert_eq!(pathlib(OsStr::new("./")), PathBuf::from("."));
}

#[test]
fn a_temporary_directory_is_new_and_its_owners_alone() {
    let root = directory("temporary");
    let made = temporary_directory(&root, "ledare_test").expect("made");
    let other = temporary_directory(&root, "ledare_test").expect("made");
    assert_ne!(made, other);
    for path in [&made, &other] {
        assert_eq!(path.parent(), Some(root.as_path()));
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{}: {mode:o}", path.display());
    }
    let missing = root.join("missing");
    let refused = temporary_directory(&missing, "ledare_test").expect_err("no root");
    assert_eq!(refused.class, "FileNotFoundError");
    assert!(
        refused.words.starts_with(&format!(
            "[Errno 2] No such file or directory: '{}/ledare_test_",
            missing.display()
        )),
        "{}",
        refused.words
    );
}

#[test]
fn tcl_words_are_eda_pys() {
    assert_eq!(tcl_string("/a b/c.gds"), Ok("{/a b/c.gds}".to_string()));
    assert!(tcl_string("a{b").is_err());
    assert!(tcl_string("a\nb").is_err());
    let script = load_top_cell(Path::new("/w/cell.gds")).expect("quoted");
    assert_eq!(
        script,
        "\ngds read {/w/cell.gds}\nset tops {}\nforeach name [cellname list top] {\n    if \
         {$name != \"(UNNAMED)\"} { lappend tops $name }\n}\nif {[llength $tops] != 1} {\n    \
         puts \"LEDARE TOPS $tops\"\n    quit -noprompt\n}\nset cell [lindex $tops 0]\nload \
         $cell\nputs \"LEDARE CELL $cell\"\n"
    );
}
