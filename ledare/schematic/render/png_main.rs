//! CLI tool `schematic_png`: rasterizes a binary `ledare.schematic.Scene`
//! (`.binpb`) or an SVG file (`.svg`) to a deterministic PNG image using only
//! the checked-in fonts.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use buffa::Message;
use scene_rust_proto::ledare::schematic::Scene;
use schematic_png::{DEFAULT_PNG_SIZE, PngOptions, render_scene_to_png, render_svg_to_png};
use schematic_svg::{GridWindow, is_empty_scene, report_style_notes};

const USAGE: &str = "\
usage: schematic_png (--scene=<in.binpb> | --svg=<in.svg>) --out=<out.png> \
[--size=<pixels>] [--window=x1,y1,x2,y2] [--grid]";

fn main() -> ExitCode {
    let mut scene_path: Option<PathBuf> = None;
    let mut svg_path: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut size: u32 = DEFAULT_PNG_SIZE;
    let mut window: Option<GridWindow> = None;
    let mut show_grid = false;

    for arg in std::env::args().skip(1) {
        if let Some(val) = arg.strip_prefix("--scene=") {
            scene_path = Some(PathBuf::from(val));
        } else if let Some(val) = arg.strip_prefix("--svg=") {
            svg_path = Some(PathBuf::from(val));
        } else if let Some(val) = arg.strip_prefix("--out=") {
            out_path = Some(PathBuf::from(val));
        } else if let Some(val) = arg.strip_prefix("--size=") {
            match val.parse::<u32>() {
                Ok(n) => size = n,
                Err(_) => {
                    eprintln!("schematic_png: invalid --size `{val}`: expected positive integer");
                    return ExitCode::from(2);
                }
            }
        } else if let Some(val) = arg.strip_prefix("--window=") {
            match GridWindow::parse(val) {
                Ok(w) => window = Some(w),
                Err(err) => {
                    eprintln!("schematic_png: {err}");
                    return ExitCode::from(2);
                }
            }
        } else if arg == "--grid" {
            show_grid = true;
        } else if arg == "--help" || arg == "-h" {
            eprintln!("{USAGE}");
            return ExitCode::SUCCESS;
        } else {
            eprintln!("schematic_png: unrecognized argument `{arg}`\n{USAGE}");
            return ExitCode::from(2);
        }
    }

    let Some(out_path) = out_path else {
        eprintln!("schematic_png: missing required --out\n{USAGE}");
        return ExitCode::from(2);
    };

    let (png_bytes, decoded_scene) = match (scene_path, svg_path) {
        (Some(_), Some(_)) => {
            eprintln!("schematic_png: pass either --scene or --svg, not both\n{USAGE}");
            return ExitCode::from(2);
        }
        (None, None) => {
            eprintln!("schematic_png: missing required --scene or --svg\n{USAGE}");
            return ExitCode::from(2);
        }
        (Some(path), None) => {
            let bytes = match fs::read(&path) {
                Ok(b) => b,
                Err(err) => {
                    eprintln!("schematic_png: failed to read `{}`: {err}", path.display());
                    return ExitCode::from(2);
                }
            };
            let scene = match Scene::decode_from_slice(&bytes) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!(
                        "schematic_png: failed to decode `{}` as ledare.schematic.Scene: {err}",
                        path.display()
                    );
                    return ExitCode::from(1);
                }
            };
            if is_empty_scene(&scene) {
                eprintln!(
                    "schematic_png: `{}` has no schematic geometry — this block still uses an \
                     ASCII `drawing`; port it to geometry to render its schematic",
                    path.display()
                );
                return ExitCode::from(1);
            }
            match render_scene_to_png(
                &scene,
                &PngOptions {
                    size,
                    window,
                    show_grid,
                },
            ) {
                Ok(b) => (b, Some(scene)),
                Err(err) => {
                    eprintln!("schematic_png: {err}");
                    return ExitCode::from(1);
                }
            }
        }
        (None, Some(path)) => {
            if show_grid {
                eprintln!("schematic_png: --grid requires --scene, not --svg");
                return ExitCode::from(2);
            }
            let svg = match fs::read_to_string(&path) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("schematic_png: failed to read `{}`: {err}", path.display());
                    return ExitCode::from(2);
                }
            };
            match render_svg_to_png(&svg, size, window) {
                Ok(b) => (b, None),
                Err(err) => {
                    eprintln!("schematic_png: {err}");
                    return ExitCode::from(1);
                }
            }
        }
    };

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(err) = fs::create_dir_all(parent)
    {
        eprintln!(
            "schematic_png: failed to create output directory `{}`: {err}",
            parent.display()
        );
        return ExitCode::from(2);
    }

    if let Err(err) = fs::write(&out_path, png_bytes) {
        eprintln!(
            "schematic_png: failed to write `{}`: {err}",
            out_path.display()
        );
        return ExitCode::from(2);
    }

    if let Some(scene) = decoded_scene {
        // Report non-fatal style notes to stderr without failing the render
        // (proposals/schematic_geometry.md, "Style notes").
        let _ = report_style_notes(&scene, &mut std::io::stderr());
    }

    ExitCode::SUCCESS
}
