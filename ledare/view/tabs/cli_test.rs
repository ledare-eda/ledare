// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end tests of the `tab_view` CLI binary.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env::var("TAB_VIEW_BIN").expect("TAB_VIEW_BIN env"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env::var("TEST_TMPDIR").expect("TEST_TMPDIR env")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn writes_standalone_page_with_alpine_and_creates_parent_directories() {
    let dir = temp_dir("standalone");
    let first = dir.join("schem.html");
    let second = dir.join("layout.html");
    fs::write(&first, r#"<div id="s">schematic</div>"#).expect("write first");
    fs::write(&second, r#"<div id="l">layout</div>"#).expect("write second");

    let output = dir.join("nested/out.html");
    let status = Command::new(bin())
        .arg(format!("--tab=Schematic={}", first.display()))
        .arg(format!("--tab=Layout={}", second.display()))
        .arg("--title=Miller OTA")
        .arg("--active=1")
        .arg("--id=tabs-demo")
        .arg(format!("--output={}", output.display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .status()
        .expect("run tab_view");
    assert!(status.success());

    let html = fs::read_to_string(&output).expect("read output");
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("<title>Miller OTA</title>"));
    assert!(html.contains(r#"<div id="tabs-demo" class="ledare-view tab-view""#));
    assert!(html.contains(r#"<div id="s">schematic</div>"#));
    assert!(html.contains(r#"<div id="l">layout</div>"#));
    assert!(html.contains(r#"data-tab="0" aria-selected="false""#));
    assert!(html.contains(r#"data-tab="1" aria-selected="true""#));
    assert_eq!(
        html.matches("Alpine has already been initialized").count(),
        1
    );
}

#[test]
fn resolves_relative_paths_against_build_working_directory_and_supports_fragment() {
    let dir = temp_dir("workdir");
    fs::write(dir.join("a.html"), "<div>A</div>").expect("write a");
    fs::write(dir.join("b.html"), "<div>B</div>").expect("write b");

    let status = Command::new(bin())
        .args([
            "--tab=First=a.html",
            "--tab=Second=b.html",
            "--fragment",
            "--output=out/tabs.fragment.html",
        ])
        .env("BUILD_WORKING_DIRECTORY", &dir)
        .status()
        .expect("run tab_view");
    assert!(status.success());

    let html = fs::read_to_string(dir.join("out/tabs.fragment.html")).expect("read fragment");
    assert!(html.starts_with(r#"<div id="tab-view-"#));
    assert!(!html.contains("<!DOCTYPE html>"));
    assert!(!html.contains("Alpine has already been initialized"));
    assert!(html.contains(">First<"));
    assert!(html.contains(">Second<"));
}

#[test]
fn refuses_to_overwrite_input_fragment() {
    let dir = temp_dir("no_overwrite");
    let input = dir.join("frag.html");
    let original = "<div>keep me</div>";
    fs::write(&input, original).expect("write input");

    let output = Command::new(bin())
        .arg(format!("--tab=One={}", input.display()))
        .arg(format!("--output={}", input.display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .output()
        .expect("run tab_view");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("refusing to overwrite input fragment"),
        "unexpected stderr: {stderr}"
    );
    assert_eq!(fs::read_to_string(&input).expect("read input"), original);

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let sym = dir.join("sym.html");
        symlink(&input, &sym).expect("create symlink");
        let sym_out = Command::new(bin())
            .arg(format!("--tab=One={}", input.display()))
            .arg(format!("--output={}", sym.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .output()
            .expect("run tab_view via symlink");
        assert!(!sym_out.status.success());
        assert_eq!(fs::read_to_string(&input).expect("read input"), original);
    }
}

#[test]
fn overwrites_longer_existing_output_cleanly_via_same_handle() {
    let dir = temp_dir("overwrite_shorter");
    let input = dir.join("frag.html");
    let output = dir.join("out.html");
    fs::write(&input, "<div>short</div>").expect("write input");
    fs::write(&output, "X".repeat(200_000)).expect("seed longer output");

    let status = Command::new(bin())
        .arg(format!("--tab=One={}", input.display()))
        .arg("--fragment")
        .arg(format!("--output={}", output.display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .status()
        .expect("run tab_view");
    assert!(status.success());
    let written = fs::read_to_string(&output).expect("read output");
    assert!(written.len() < 50_000);
    assert!(!written.contains("XXXX"));
    assert!(written.ends_with("</script></div>"));
}

#[test]
fn fails_cleanly_on_missing_fragment_or_bad_args() {
    let dir = temp_dir("errors");
    let missing = Command::new(bin())
        .arg(format!("--tab=Missing={}", dir.join("nope.html").display()))
        .arg(format!("--output={}", dir.join("out.html").display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .output()
        .expect("run tab_view");
    assert!(!missing.status.success());

    let no_tabs = Command::new(bin())
        .arg(format!("--output={}", dir.join("out.html").display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .output()
        .expect("run tab_view");
    assert!(!no_tabs.status.success());
    assert!(String::from_utf8_lossy(&no_tabs.stderr).contains("usage: tab_view"));
}
