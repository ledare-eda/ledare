// Tests of the crate `eda`: a tool run as eda.py runs it, by a fake tool
// that records its arguments, its directory and its environment; its log
// and its failure; and Tcl's words as eda.py writes them.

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

/// A tool that writes its arguments, one a line, then its directory and
/// the environment's PDK_ROOT, TZ and RUNFILES_DIR to `seen` beside it,
/// prints "LEDARE one", a line of its own and "LEDARE two" and an error,
/// and exits with `status`.
fn fake(at: &Path, status: i32) -> PathBuf {
    let tool = at.join("tool");
    let seen = at.join("seen");
    std::fs::write(
        &tool,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do echo \"$a\"; done > {seen}\npwd >> {seen}\n\
             echo \"$PDK_ROOT $TZ ${{RUNFILES_DIR:+runfiles}}\" >> {seen}\n\
             echo 'LEDARE one'; echo other; echo 'LEDARE two'; echo error >&2\nexit {status}\n",
            seen = seen.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    tool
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
            "/pdk UTC runfiles".to_string(),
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
    let marked = run_magic_with_tech(&tool, Path::new("/pdk"), "sky/m.tech", "load x", &workdir)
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
            "/pdk UTC runfiles".to_string(),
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
        Path::new("/pdk"),
        Path::new("s.rb"),
        &BTreeMap::new(),
        &workdir,
    );
    assert_eq!(
        failed,
        Err(ToolError(format!(
            "KLayout failed; see {}",
            workdir.join("klayout.log").display()
        )))
    );
    let failed = run_magic_with_tech(&tool, Path::new("/pdk"), "t.tech", "", &workdir);
    assert_eq!(
        failed,
        Err(ToolError(format!(
            "magic failed; see {}",
            workdir.join("magic.log").display()
        )))
    );
    assert!(workdir.join("magic.log").exists());
}

#[test]
fn a_manifest_names_its_runfiles_directory_as_pythons_do() {
    assert_eq!(
        manifest_directory("/a/b.runfiles/MANIFEST"),
        "/a/b.runfiles"
    );
    assert_eq!(
        manifest_directory("/a/b.runfiles_manifest"),
        "/a/b.runfiles"
    );
    assert_eq!(manifest_directory("/a/other"), "");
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
