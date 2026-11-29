// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Helper tool to write canonical `.txtpb` fixtures, golden `.svg` files, and
//! visual inspection PNGs into `scratch/step2_renders/`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use buffa::Message;
use schematic_png::{PngOptions, render_scene_to_png};
use schematic_svg::{GridWindow, SvgOptions, render_svg};

const TXTPB_HEADER: &str = "\
# proto-file: ledare/schematic/geometry/scene.proto
# proto-message: ledare.schematic.Scene

";

fn runfile(rf: &runfiles::Runfiles, path: &str) -> PathBuf {
    rf.rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in runfiles"))
}

fn encode_txtpb(protoc: &Path, descriptor_set: &Path, binpb: &[u8]) -> String {
    let mut child = Command::new(protoc)
        .arg(format!("--descriptor_set_in={}", descriptor_set.display()))
        .arg("--decode=ledare.schematic.Scene")
        .arg("ledare/schematic/geometry/scene.proto")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn protoc");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(binpb)
        .expect("write binpb to protoc");
    let output = child.wait_with_output().expect("wait protoc");
    assert!(
        output.status.success(),
        "protoc --decode failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    format!(
        "{TXTPB_HEADER}{}",
        String::from_utf8(output.stdout).expect("utf8")
    )
}

fn main() -> ExitCode {
    let mut protoc_arg = None;
    let mut desc_arg = None;
    let mut write_fixtures = false;
    let mut png_dir: Option<PathBuf> = None;

    for arg in std::env::args().skip(1) {
        if let Some(v) = arg.strip_prefix("--protoc=") {
            protoc_arg = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--descriptors=") {
            desc_arg = Some(v.to_string());
        } else if arg == "--write-fixtures" {
            write_fixtures = true;
        } else if let Some(v) = arg.strip_prefix("--png-dir=") {
            png_dir = Some(PathBuf::from(v));
        }
    }

    let workspace = PathBuf::from(
        std::env::var("BUILD_WORKSPACE_DIRECTORY")
            .expect("run via `bazel run` so BUILD_WORKSPACE_DIRECTORY is set"),
    );
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let protoc = runfile(&rf, &protoc_arg.expect("--protoc"));
    let descriptors = runfile(&rf, &desc_arg.expect("--descriptors"));

    let fixtures_dir = workspace.join("ledare/schematic/render/fixtures");
    if write_fixtures {
        fs::create_dir_all(&fixtures_dir).expect("create fixtures dir");
    }

    let png_out = png_dir.map(|p| {
        if p.is_absolute() {
            p
        } else {
            workspace.join(p)
        }
    });
    if let Some(ref dir) = png_out {
        fs::create_dir_all(dir).expect("create png dir");
    }

    for (name, scene) in showcases::all_showcases() {
        let binpb = scene.encode_to_vec();
        let svg_plain = render_svg(&scene, &SvgOptions::default()).expect("render plain svg");

        if write_fixtures {
            let txtpb = encode_txtpb(&protoc, &descriptors, &binpb);
            fs::write(fixtures_dir.join(format!("{name}.txtpb")), txtpb).expect("write txtpb");
            fs::write(fixtures_dir.join(format!("{name}.svg")), &svg_plain).expect("write svg");
        }

        if let Some(ref dir) = png_out {
            let size = match name {
                "devices_orientations" | "outlines_orientations" => 2400,
                _ => 1800,
            };
            let png = render_scene_to_png(
                &scene,
                &PngOptions {
                    size,
                    window: None,
                    show_grid: false,
                },
            )
            .expect("render plain png");
            fs::write(dir.join(format!("{name}.png")), png).expect("write png");
        }

        if name == "wires_and_annotations" || name == "ota" {
            let svg_grid = render_svg(
                &scene,
                &SvgOptions {
                    show_grid: true,
                    window: None,
                },
            )
            .expect("render grid svg");
            if write_fixtures {
                fs::write(fixtures_dir.join(format!("{name}_grid.svg")), &svg_grid)
                    .expect("write grid svg");
            }
            if let Some(ref dir) = png_out {
                let png_grid = render_scene_to_png(
                    &scene,
                    &PngOptions {
                        size: 1800,
                        window: None,
                        show_grid: true,
                    },
                )
                .expect("render grid png");
                fs::write(dir.join(format!("{name}_grid.png")), png_grid).expect("write grid png");
            }
        }

        if name == "ota"
            && let Some(ref dir) = png_out
        {
            // Zoomed crop of the OTA core (shared vdd rail, M3/M4, M1/M2, diode loop, and tail).
            let zoom_win = GridWindow::new(10.0, 2.2, 25.5, 17.8).expect("valid zoom window");
            let png_zoom = render_scene_to_png(
                &scene,
                &PngOptions {
                    size: 1800,
                    window: Some(zoom_win),
                    show_grid: false,
                },
            )
            .expect("render ota zoom png");
            fs::write(dir.join("ota_zoom.png"), png_zoom).expect("write ota zoom png");
        }
    }

    println!("generated showcase artifacts cleanly");
    ExitCode::SUCCESS
}
