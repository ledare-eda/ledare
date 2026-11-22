//! CLI tool `schematic_svg`: renders a binary `ledare.schematic.Scene` proto
//! (`.binpb`) to a deterministic SVG file.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use buffa::Message;
use scene_rust_proto::ledare::schematic::Scene;
use schematic_svg::{GridWindow, SvgOptions, render_svg, report_style_notes};

const USAGE: &str = "\
usage: schematic_svg --scene=<path.binpb> --out=<path.svg> [--grid] [--window=x1,y1,x2,y2]";

fn main() -> ExitCode {
    let mut scene_path: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut show_grid = false;
    let mut window: Option<GridWindow> = None;

    for arg in std::env::args().skip(1) {
        if let Some(val) = arg.strip_prefix("--scene=") {
            scene_path = Some(PathBuf::from(val));
        } else if let Some(val) = arg.strip_prefix("--out=") {
            out_path = Some(PathBuf::from(val));
        } else if arg == "--grid" {
            show_grid = true;
        } else if let Some(val) = arg.strip_prefix("--window=") {
            match GridWindow::parse(val) {
                Ok(w) => window = Some(w),
                Err(err) => {
                    eprintln!("schematic_svg: {err}");
                    return ExitCode::from(2);
                }
            }
        } else if arg == "--help" || arg == "-h" {
            eprintln!("{USAGE}");
            return ExitCode::SUCCESS;
        } else {
            eprintln!("schematic_svg: unrecognized argument `{arg}`\n{USAGE}");
            return ExitCode::from(2);
        }
    }

    let (Some(scene_path), Some(out_path)) = (scene_path, out_path) else {
        eprintln!("schematic_svg: missing required --scene and/or --out\n{USAGE}");
        return ExitCode::from(2);
    };

    let bytes = match fs::read(&scene_path) {
        Ok(b) => b,
        Err(err) => {
            eprintln!(
                "schematic_svg: failed to read `{}`: {err}",
                scene_path.display()
            );
            return ExitCode::from(2);
        }
    };

    let scene = match Scene::decode_from_slice(&bytes) {
        Ok(s) => s,
        Err(err) => {
            eprintln!(
                "schematic_svg: failed to decode `{}` as ledare.schematic.Scene: {err}",
                scene_path.display()
            );
            return ExitCode::from(1);
        }
    };

    let svg = match render_svg(&scene, &SvgOptions { show_grid, window }) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("schematic_svg: {err}");
            return ExitCode::from(1);
        }
    };

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(err) = fs::create_dir_all(parent)
    {
        eprintln!(
            "schematic_svg: failed to create output directory `{}`: {err}",
            parent.display()
        );
        return ExitCode::from(2);
    }

    if let Err(err) = fs::write(&out_path, svg) {
        eprintln!(
            "schematic_svg: failed to write `{}`: {err}",
            out_path.display()
        );
        return ExitCode::from(2);
    }

    // Report non-fatal style notes to stderr without failing the render
    // (proposals/schematic_geometry.md, "Style notes").
    let _ = report_style_notes(&scene, &mut std::io::stderr());

    ExitCode::SUCCESS
}
