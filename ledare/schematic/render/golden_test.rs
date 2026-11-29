// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Golden SVG test for `schematic_svg` (`ledare/schematic/render/fixtures/`).
//!
//! Reads every compiled fixture scene (`.binpb`, encoded from `.txtpb` by
//! `protoc` in `BUILD.bazel`), renders it with `schematic_svg::render_svg`, and
//! compares the SVG byte-for-byte against its checked-in golden `.svg`.
//!
//! After an intentional change to symbol artwork or SVG styling, update all
//! golden SVGs with:
//! `bazel run //ledare/schematic/render:golden_test -- --update`

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::Message;
use scene_rust_proto::ledare::schematic::Scene;
use schematic_svg::{SvgOptions, render_svg};

fn runfile(rf: &runfiles::Runfiles, path: &str) -> PathBuf {
    rf.rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

struct Case {
    scene_rloc: String,
    golden_rloc: String,
    show_grid: bool,
}

fn parse_case(spec: &str) -> Case {
    let parts: Vec<&str> = spec.split(':').collect();
    assert_eq!(
        parts.len(),
        3,
        "invalid --case `{spec}`: expected `<scene.binpb>:<golden.svg>:<plain|grid>`"
    );
    let show_grid = match parts[2] {
        "plain" => false,
        "grid" => true,
        other => panic!("invalid grid mode `{other}` in --case `{spec}`"),
    };
    Case {
        scene_rloc: parts[0].to_string(),
        golden_rloc: parts[1].to_string(),
        show_grid,
    }
}

fn main() -> ExitCode {
    let mut update = false;
    let mut cases = Vec::new();

    for arg in std::env::args().skip(1) {
        if arg == "--update" {
            update = true;
        } else if let Some(spec) = arg.strip_prefix("--case=") {
            cases.push(parse_case(spec));
        } else {
            eprintln!("golden_test: unrecognized argument `{arg}`");
            return ExitCode::from(2);
        }
    }

    if cases.is_empty() {
        eprintln!("golden_test: no --case arguments supplied");
        return ExitCode::from(2);
    }

    let rf = runfiles::Runfiles::create().expect("test runfiles");

    if update {
        let Ok(workspace) = std::env::var("BUILD_WORKSPACE_DIRECTORY") else {
            eprintln!("--update writes into the source tree: run it with `bazel run`");
            return ExitCode::from(2);
        };
        for case in &cases {
            let bytes = fs::read(runfile(&rf, &case.scene_rloc)).expect("read scene binpb");
            let scene = Scene::decode_from_slice(&bytes).expect("decode scene");
            let actual = render_svg(
                &scene,
                &SvgOptions {
                    show_grid: case.show_grid,
                    window: None,
                },
            )
            .expect("render svg");
            let relative = case
                .golden_rloc
                .split_once('/')
                .map_or(case.golden_rloc.as_str(), |(_, p)| p);
            fs::write(Path::new(&workspace).join(relative), actual).expect("write golden svg");
            println!("updated {relative}");
        }
        return ExitCode::SUCCESS;
    }

    let mut failed = false;
    for case in &cases {
        let bytes = fs::read(runfile(&rf, &case.scene_rloc)).expect("read scene binpb");
        let scene = Scene::decode_from_slice(&bytes).expect("decode scene");
        let actual = render_svg(
            &scene,
            &SvgOptions {
                show_grid: case.show_grid,
                window: None,
            },
        )
        .expect("render svg");

        let expected = fs::read_to_string(runfile(&rf, &case.golden_rloc))
            .unwrap_or_else(|e| panic!("failed to read golden `{}`: {e}", case.golden_rloc));

        if actual != expected {
            failed = true;
            println!("MISMATCH for golden `{}`:", case.golden_rloc);
            let mut reported = false;
            for (i, (want, got)) in expected.lines().zip(actual.lines()).enumerate() {
                if want != got {
                    println!("  first diff at line {}:", i + 1);
                    println!("    golden: {want}");
                    println!("    actual: {got}");
                    reported = true;
                    break;
                }
            }
            if !reported {
                println!(
                    "  line count differs: golden={} lines, actual={} lines",
                    expected.lines().count(),
                    actual.lines().count()
                );
            }
        }
    }

    if failed {
        println!(
            "\nIf the SVG change is intended, update the golden files with:\n  \
             bazel run //ledare/schematic/render:golden_test -- --update"
        );
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}
