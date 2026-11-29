// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Renders every `<fixture>.scene.binpb` in `--scenes-dir` into `<fixture>.svg`
//! and `<fixture>.png` in `--out-dir` (proposals/done/schematic_geometry.md,
//! Step 7).
//!
//! ```text
//! bench_render --scenes-dir=<dir> --out-dir=<dir> [--grid]
//! ```
//!
//! Fails cleanly with exit code 1 if `--scenes-dir` contains no fixture
//! scenes (for instance, when a block's `.bench` declares no fixtures). Input
//! reading, decoding, and rendering happen in memory before `--out-dir` is
//! touched, so input, decode, empty-scene, or render failures leave
//! `--out-dir` untouched. Filesystem write failures can leave partial output,
//! and existing files in `--out-dir` are not removed, so callers should pass
//! a fresh empty directory for a clean output tree.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::Message;
use schematic_geometry::scene_proto::Scene;
use schematic_png::{PngOptions, render_scene_to_png};
use schematic_svg::{SvgOptions, is_empty_scene, render_svg, report_style_notes};

const REQUIRED_FLAGS: &[&str] = &["--scenes-dir", "--out-dir"];

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("bench_render: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let mut flags: BTreeMap<&'static str, String> = BTreeMap::new();
    let mut show_grid = false;
    for arg in std::env::args().skip(1) {
        if arg == "--grid" {
            show_grid = true;
            continue;
        }
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        let Some(known) = REQUIRED_FLAGS.iter().find(|known| **known == flag) else {
            return Err(format!("{flag} is no flag of bench_render"));
        };
        if flags.insert(*known, value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    for required in REQUIRED_FLAGS {
        if !flags.contains_key(*required) {
            return Err(format!("{required} is required"));
        }
    }

    let scenes_dir = Path::new(&flags["--scenes-dir"]);
    let out_dir = Path::new(&flags["--out-dir"]);

    let mut scene_files: Vec<(String, PathBuf)> = Vec::new();
    let entries =
        std::fs::read_dir(scenes_dir).map_err(|e| format!("{}: {e}", scenes_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", scenes_dir.display()))?;
        let path = entry.path();
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Some(stem) = file_name.strip_suffix(".scene.binpb") {
            scene_files.push((stem.to_string(), path));
        }
    }
    scene_files.sort_by(|a, b| a.0.cmp(&b.0));

    if scene_files.is_empty() {
        eprintln!(
            "bench_render: no fixture scenes (*.scene.binpb) in {}",
            scenes_dir.display()
        );
        return Ok(false);
    }

    let svg_opts = SvgOptions {
        show_grid,
        ..SvgOptions::default()
    };
    let png_opts = PngOptions {
        show_grid,
        ..PngOptions::default()
    };

    let mut scenes: Vec<Scene> = Vec::with_capacity(scene_files.len());
    let mut staged: Vec<(String, Vec<u8>)> = Vec::with_capacity(scene_files.len() * 2);
    for (stem, path) in scene_files {
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let scene = Scene::decode_from_slice(&bytes)
            .map_err(|e| format!("{}: invalid Scene proto: {e}", path.display()))?;
        if is_empty_scene(&scene) {
            return Err(format!(
                "{}: empty scene (nothing to render)",
                path.display()
            ));
        }
        let svg = render_svg(&scene, &svg_opts)
            .map_err(|e| format!("{}: SVG render failed: {e}", path.display()))?;
        let png = render_scene_to_png(&scene, &png_opts)
            .map_err(|e| format!("{}: PNG render failed: {e}", path.display()))?;
        scenes.push(scene);
        staged.push((format!("{stem}.svg"), svg.into_bytes()));
        staged.push((format!("{stem}.png"), png));
    }

    for scene in &scenes {
        let _ = report_style_notes(scene, &mut io::stderr());
    }
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    for (file_name, bytes) in &staged {
        let path = out_dir.join(file_name);
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(true)
}
