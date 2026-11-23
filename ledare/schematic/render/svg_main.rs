//! CLI tool `schematic_svg`: renders a binary `ledare.schematic.Scene` proto
//! (`--scene=<path.binpb>`) or standalone `ledare.schematic.Symbol` proto
//! (`--symbol=<path.binpb>`) to a deterministic SVG file.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use buffa::Message;
use scene_rust_proto::ledare::schematic::Scene;
use schematic_svg::{
    GridWindow, SvgOptions, is_empty_scene, render_svg, report_style_notes, symbol_preview_scene,
};
use symbol_rust_proto::ledare::schematic::Symbol;

const USAGE: &str = "\
usage: schematic_svg (--scene=<path.binpb> | --symbol=<path.binpb> [--module=<name>]) \
--out=<path.svg> [--grid] [--window=x1,y1,x2,y2]";

fn main() -> ExitCode {
    let mut scene_path: Option<PathBuf> = None;
    let mut symbol_path: Option<PathBuf> = None;
    let mut module_name: Option<String> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut show_grid = false;
    let mut window: Option<GridWindow> = None;

    for arg in std::env::args().skip(1) {
        if let Some(val) = arg.strip_prefix("--scene=") {
            scene_path = Some(PathBuf::from(val));
        } else if let Some(val) = arg.strip_prefix("--symbol=") {
            symbol_path = Some(PathBuf::from(val));
        } else if let Some(val) = arg.strip_prefix("--module=") {
            module_name = Some(val.to_string());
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

    let Some(out_path) = out_path else {
        eprintln!("schematic_svg: missing required --out\n{USAGE}");
        return ExitCode::from(2);
    };

    let scene = match (scene_path, symbol_path) {
        (Some(_), Some(_)) => {
            eprintln!("schematic_svg: pass either --scene or --symbol, not both\n{USAGE}");
            return ExitCode::from(2);
        }
        (None, None) => {
            eprintln!("schematic_svg: missing required --scene or --symbol\n{USAGE}");
            return ExitCode::from(2);
        }
        (Some(path), None) => {
            if module_name.is_some() {
                eprintln!("schematic_svg: --module is only valid with --symbol\n{USAGE}");
                return ExitCode::from(2);
            }
            let bytes = match fs::read(&path) {
                Ok(b) => b,
                Err(err) => {
                    eprintln!("schematic_svg: failed to read `{}`: {err}", path.display());
                    return ExitCode::from(2);
                }
            };
            let scene = match Scene::decode_from_slice(&bytes) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!(
                        "schematic_svg: failed to decode `{}` as ledare.schematic.Scene: {err}",
                        path.display()
                    );
                    return ExitCode::from(1);
                }
            };
            if is_empty_scene(&scene) {
                eprintln!(
                    "schematic_svg: `{}` has no schematic geometry — this block still uses an \
                     ASCII `drawing`; port it to geometry to render its schematic",
                    path.display()
                );
                return ExitCode::from(1);
            }
            scene
        }
        (None, Some(path)) => {
            let bytes = match fs::read(&path) {
                Ok(b) => b,
                Err(err) => {
                    eprintln!("schematic_svg: failed to read `{}`: {err}", path.display());
                    return ExitCode::from(2);
                }
            };
            let symbol = match Symbol::decode_from_slice(&bytes) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!(
                        "schematic_svg: failed to decode `{}` as ledare.schematic.Symbol: {err}",
                        path.display()
                    );
                    return ExitCode::from(1);
                }
            };
            let module = module_name.as_deref().unwrap_or("symbol");
            match symbol_preview_scene(&symbol, module) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("schematic_svg: {err}");
                    return ExitCode::from(1);
                }
            }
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
