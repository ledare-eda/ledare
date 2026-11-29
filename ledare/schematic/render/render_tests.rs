// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Integration tests for `ledare/schematic/render`:
//! - verifies checked-in `.txtpb` showcase fixtures match `showcases` (including
//!   the 5-transistor OTA resolved with 0 errors and 0 style notes);
//! - verifies every rendered SVG has one `<style>` element and zero inline
//!   presentation attributes on drawn elements;
//! - verifies `schematic_svg` and `schematic_png` CLI binaries end-to-end
//!   (`--scene`, `--svg`, `--size`, `--window`, `--grid`, determinism, and
//!   error handling).

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use buffa::Message;
use scene_rust_proto::ledare::schematic::Scene;
use schematic_png::{PngOptions, render_scene_to_png, render_svg_to_png};
use schematic_svg::{GridWindow, SvgOptions, render_svg};

fn runfile(env_var: &str) -> PathBuf {
    let rf = runfiles::Runfiles::create().expect("test runfiles");
    let rel = std::env::var(env_var).unwrap_or_else(|_| panic!("missing env var {env_var}"));
    rf.rlocation(&rel)
        .unwrap_or_else(|| panic!("{rel} (from {env_var}) not found in runfiles"))
}

fn png_dimensions(bytes: &[u8]) -> (u32, u32) {
    assert!(bytes.len() > 24, "PNG too short");
    assert_eq!(&bytes[0..8], b"\x89PNG\r\n\x1a\n", "missing PNG header");
    assert_eq!(&bytes[12..16], b"IHDR", "missing IHDR");
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    (w, h)
}

#[test]
fn checked_in_fixtures_match_resolved_showcases_and_have_clean_svg_styling() {
    let fixture_envs = [
        ("devices_orientations", "FIXTURE_DEVICES_ORIENTATIONS"),
        ("outlines_orientations", "FIXTURE_OUTLINES_ORIENTATIONS"),
        ("example_symbols", "FIXTURE_EXAMPLE_SYMBOLS"),
        ("wires_and_annotations", "FIXTURE_WIRES_AND_ANNOTATIONS"),
        ("ota", "FIXTURE_OTA"),
    ];

    let generated = showcases::all_showcases();
    assert_eq!(generated.len(), fixture_envs.len());

    for ((expected_name, expected_scene), (name, env_var)) in
        generated.into_iter().zip(fixture_envs)
    {
        assert_eq!(expected_name, name);
        let bin_bytes = fs::read(runfile(env_var)).expect("read compiled fixture binpb");
        let decoded = Scene::decode_from_slice(&bin_bytes).expect("decode fixture scene");
        assert_eq!(
            decoded, expected_scene,
            "checked-in `{name}.txtpb` drifted from `showcases::{name}_scene()`"
        );
        if name == "ota" {
            assert!(
                decoded.notes.is_empty(),
                "OTA fixture must carry zero style notes"
            );
            assert_eq!(
                decoded.legend,
                vec!["Bulk: PMOS = vdd, NMOS = vss", "W/L in µm",]
            );
        }

        for show_grid in [false, true] {
            let svg = render_svg(
                &decoded,
                &SvgOptions {
                    show_grid,
                    window: None,
                },
            )
            .expect("render svg");
            assert_eq!(
                svg.matches("<style>").count(),
                1,
                "{name} (grid={show_grid}) must contain exactly one <style>"
            );
            let body = svg.split("</style>").nth(1).expect("svg body after style");
            for banned in [
                " stroke=",
                " fill=",
                " color=",
                " font-family=",
                " font-size=",
                " font-weight=",
                " style=",
                " transform=",
            ] {
                assert!(
                    !body.contains(banned),
                    "{name} (grid={show_grid}) has banned inline attribute `{banned}`"
                );
            }
        }
    }
}

#[test]
fn png_rendering_of_ota_is_deterministic_with_size_grid_and_window() {
    let ota_bytes = fs::read(runfile("FIXTURE_OTA")).expect("read ota binpb");
    let ota = Scene::decode_from_slice(&ota_bytes).expect("decode ota");

    let opts = PngOptions {
        size: 800,
        window: None,
        show_grid: false,
    };
    let png1 = render_scene_to_png(&ota, &opts).expect("render ota png");
    let png2 = render_scene_to_png(&ota, &opts).expect("render ota png again");
    assert_eq!(png1, png2, "OTA PNG render must be deterministic");
    let (w, h) = png_dimensions(&png1);
    assert_eq!(w.max(h), 800);

    let grid_png = render_scene_to_png(
        &ota,
        &PngOptions {
            size: 800,
            window: None,
            show_grid: true,
        },
    )
    .expect("render ota grid png");
    assert_ne!(grid_png, png1, "--grid must change rendered PNG");

    let win = GridWindow::parse("8,4.5,26.5,22.5").expect("valid window");
    let zoom_png = render_scene_to_png(
        &ota,
        &PngOptions {
            size: 600,
            window: Some(win),
            show_grid: false,
        },
    )
    .expect("render zoomed ota png");
    let (zw, zh) = png_dimensions(&zoom_png);
    assert_eq!(zw.max(zh), 600);
    assert_ne!(zoom_png, png1);

    // Cropping an already-rendered SVG with `--window` must match cropping via
    // Scene pixel-for-pixel (including fine fractional window coordinates).
    let full_svg = render_svg(&ota, &SvgOptions::default()).expect("full svg");
    assert!(full_svg.contains(r#"class="legend-text ta-start""#));
    let zoom_from_svg = render_svg_to_png(&full_svg, 600, Some(win)).expect("zoom from svg");
    assert_eq!(png_dimensions(&zoom_from_svg), (zw, zh));
    assert_eq!(
        zoom_from_svg, zoom_png,
        "cropping full SVG with --window must match cropping Scene directly"
    );

    let frac_win = GridWindow::parse("8.123456,4.54321,26.56789,22.45678").expect("frac window");
    let frac_scene = render_scene_to_png(
        &ota,
        &PngOptions {
            size: 600,
            window: Some(frac_win),
            show_grid: false,
        },
    )
    .expect("frac scene");
    let frac_svg = render_svg_to_png(&full_svg, 600, Some(frac_win)).expect("frac svg");
    assert_eq!(
        frac_svg, frac_scene,
        "fine fractional --window must produce byte-identical PNGs via --scene and --svg"
    );

    // Cropping over the footer legend region must stay consistent across SVG,
    // grid SVG/PNG, `--scene --window`, and `--svg --window`, actually drawing
    // the legend pixels inside the crop rather than clipping or misplacing them.
    let legend_win = GridWindow::parse("2,25.5,31,28.5").expect("legend window");
    let mut ota_no_legend = ota.clone();
    ota_no_legend.legend.clear();

    let legend_scene_png = render_scene_to_png(
        &ota,
        &PngOptions {
            size: 600,
            window: Some(legend_win),
            show_grid: false,
        },
    )
    .expect("legend scene png");
    let legend_from_svg_png =
        render_svg_to_png(&full_svg, 600, Some(legend_win)).expect("legend svg png");
    assert_eq!(
        legend_from_svg_png, legend_scene_png,
        "footer crop over legend must match identically across --scene and --svg"
    );

    let legend_win_svg = render_svg(
        &ota,
        &SvgOptions {
            show_grid: false,
            window: Some(legend_win),
        },
    )
    .expect("legend win svg");
    let legend_win_svg_png =
        render_svg_to_png(&legend_win_svg, 600, None).expect("rasterize windowed svg");
    assert_eq!(
        legend_win_svg_png, legend_scene_png,
        "windowed SVG rasterized directly must match --scene --window pixel-for-pixel over legend"
    );
    let no_legend_scene_png = render_scene_to_png(
        &ota_no_legend,
        &PngOptions {
            size: 600,
            window: Some(legend_win),
            show_grid: false,
        },
    )
    .expect("no-legend scene png");
    assert_ne!(
        legend_scene_png, no_legend_scene_png,
        "footer window must visibly render legend pixels"
    );

    let legend_grid_png = render_scene_to_png(
        &ota,
        &PngOptions {
            size: 600,
            window: Some(legend_win),
            show_grid: true,
        },
    )
    .expect("legend grid png");
    let no_legend_grid_png = render_scene_to_png(
        &ota_no_legend,
        &PngOptions {
            size: 600,
            window: Some(legend_win),
            show_grid: true,
        },
    )
    .expect("no-legend grid png");
    assert_ne!(
        legend_grid_png, no_legend_grid_png,
        "grid footer window must visibly render legend pixels inside the clip rect"
    );
}

#[test]
fn cli_binaries_render_scene_and_svg_and_reject_bad_flags() {
    let svg_bin = runfile("SCHEMATIC_SVG_BIN");
    let png_bin = runfile("SCHEMATIC_PNG_BIN");
    let ota_binpb = runfile("FIXTURE_OTA");
    let wires_binpb = runfile("FIXTURE_WIRES_AND_ANNOTATIONS");
    let tmp = PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"));

    let out_svg = tmp.join("ota.svg");
    let out = Command::new(&svg_bin)
        .arg(format!("--scene={}", ota_binpb.display()))
        .arg(format!("--out={}", out_svg.display()))
        .output()
        .expect("run schematic_svg");
    assert!(out.status.success(), "schematic_svg failed");
    assert!(
        out.stderr.is_empty(),
        "clean OTA scene must emit no style notes, got: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let svg_text = fs::read_to_string(&out_svg).expect("read out_svg");
    assert!(svg_text.contains(r#"data-part="M1""#));

    // Render PNG from `--scene` with `--grid` and `--size`.
    let out_png_scene = tmp.join("ota_scene.png");
    let out = Command::new(&png_bin)
        .arg(format!("--scene={}", ota_binpb.display()))
        .arg(format!("--out={}", out_png_scene.display()))
        .arg("--size=640")
        .arg("--grid")
        .output()
        .expect("run schematic_png --scene");
    assert!(out.status.success(), "schematic_png --scene failed");
    assert!(
        out.stderr.is_empty(),
        "clean OTA PNG render must emit no style notes, got: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (sw, sh) = png_dimensions(&fs::read(&out_png_scene).expect("read scene png"));
    assert_eq!(sw.max(sh), 640);

    // Style notes recorded on a Scene are reported to stderr by both CLIs
    // without failing the render.
    let out_wires_svg = tmp.join("wires.svg");
    let wires_svg_out = Command::new(&svg_bin)
        .arg(format!("--scene={}", wires_binpb.display()))
        .arg(format!("--out={}", out_wires_svg.display()))
        .output()
        .expect("run schematic_svg on wires");
    assert!(wires_svg_out.status.success(), "wires svg failed");
    let wires_svg_err = String::from_utf8_lossy(&wires_svg_out.stderr);
    assert!(
        wires_svg_err.contains("FOUR_WAY_JUNCTION"),
        "schematic_svg must report scene style notes to stderr, got: `{wires_svg_err}`"
    );

    let out_wires_png = tmp.join("wires.png");
    let wires_png_out = Command::new(&png_bin)
        .arg(format!("--scene={}", wires_binpb.display()))
        .arg(format!("--out={}", out_wires_png.display()))
        .arg("--size=400")
        .output()
        .expect("run schematic_png on wires");
    assert!(wires_png_out.status.success(), "wires png failed");
    let wires_png_err = String::from_utf8_lossy(&wires_png_out.stderr);
    assert!(
        wires_png_err.contains("FOUR_WAY_JUNCTION"),
        "schematic_png must report scene style notes to stderr, got: `{wires_png_err}`"
    );

    // Render PNG from `--svg` with `--window` and `--size`.
    let out_png_svg = tmp.join("ota_svg_zoom.png");
    let status = Command::new(&png_bin)
        .arg(format!("--svg={}", out_svg.display()))
        .arg(format!("--out={}", out_png_svg.display()))
        .arg("--size=500")
        .arg("--window=8,4.5,26.5,22.5")
        .status()
        .expect("run schematic_png --svg");
    assert!(status.success(), "schematic_png --svg failed");
    let (zw, zh) = png_dimensions(&fs::read(&out_png_svg).expect("read svg png"));
    assert_eq!(zw.max(zh), 500);

    // Reject `--grid` paired with `--svg`.
    let bad = Command::new(&png_bin)
        .arg(format!("--svg={}", out_svg.display()))
        .arg(format!("--out={}", tmp.join("bad.png").display()))
        .arg("--grid")
        .status()
        .expect("run schematic_png invalid");
    assert!(!bad.success(), "--svg + --grid must fail");
}

#[test]
fn extreme_origin_scene_wire_fails_png_with_precision_diagnostic() {
    let mut extreme_scene = Scene::default();
    extreme_scene
        .wires
        .push(scene_rust_proto::ledare::schematic::SceneWire {
            net: "sig".into(),
            points: vec![
                schematic_geometry::GridPoint::new(i32::MIN, 1).to_proto(),
                schematic_geometry::GridPoint::new(i32::MIN + 2, 1).to_proto(),
            ],
            ..Default::default()
        });
    let extreme_win =
        GridWindow::new(f64::from(i32::MIN), 0.0, f64::from(i32::MIN + 2), 2.0).expect("window");
    for show_grid in [false, true] {
        assert!(
            render_scene_to_png(
                &extreme_scene,
                &PngOptions {
                    size: 64,
                    window: Some(extreme_win),
                    show_grid,
                },
            )
            .is_err(),
            "i32::MIN wire (grid={show_grid}) must fail instead of silently dropping artwork"
        );
    }
}

#[test]
fn rotated_passive_svg_avoids_nearby_wire_point_supply_label() {
    use schematic_geometry::{
        CHAR_WIDTH_GRID, DeviceKind, Direction, FloatBox, GridBox, GridPoint, LabelAt, LabelInput,
        PartInput, PartKind, PinRef, PortDirection, PortInput, PortRole, SceneInput,
        TEXT_LINE_HEIGHT_GRID, WireInput, WireStep, layout_label, part_text_room_for_symbol,
        resolve,
    };
    use schematic_svg::GRID_PITCH;

    for supply_net in ["vdd_analog_domain", "vdd_analog_domain_supply"] {
        let scene_in = SceneInput {
            module: "res_wire_supply_label".into(),
            ports: vec![
                PortInput {
                    name: "inp".into(),
                    direction: PortDirection::Input,
                    role: PortRole::Signal,
                    at: None,
                    no_connect: false,
                    source: None,
                },
                PortInput {
                    name: supply_net.into(),
                    direction: PortDirection::Inout,
                    role: PortRole::Supply,
                    at: None,
                    no_connect: false,
                    source: None,
                },
                PortInput {
                    name: "vss".into(),
                    direction: PortDirection::Inout,
                    role: PortRole::Ground,
                    at: None,
                    no_connect: false,
                    source: None,
                },
            ],
            parts: vec![PartInput {
                name: "R1".into(),
                kind: PartKind::Device(DeviceKind::Resistor),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at: GridPoint::new(10, 10),
                flip: false,
                turn: 90,
                device_class: "poly_high".into(),
                size_text: "L=100.25µ".into(),
                size_formula: String::new(),
                child_module: String::new(),
                doc: String::new(),
                source: None,
            }],
            wires: vec![WireInput {
                net: supply_net.into(),
                steps: vec![
                    WireStep::Pin(PinRef::new("R1", "b")),
                    WireStep::Point(GridPoint::new(13, 10)),
                ],
                source: None,
            }],
            labels: vec![
                LabelInput {
                    net: "inp".into(),
                    at: LabelAt::Pin(PinRef::new("R1", "a")),
                    side: None,
                    source: None,
                },
                LabelInput {
                    net: supply_net.into(),
                    at: LabelAt::Point(GridPoint::new(13, 10)),
                    side: None,
                    source: None,
                },
                LabelInput {
                    net: "vss".into(),
                    at: LabelAt::Pin(PinRef::new("R1", "body")),
                    side: None,
                    source: None,
                },
            ],
            check_nets_rule: true,
            ..Default::default()
        };

        let resolved = resolve(&scene_in).expect("scene resolves");
        assert_eq!(resolved.scene.parts[0].symbol_id, "device:resistor_2t");
        assert!(
            resolved.scene.notes.is_empty(),
            "expected zero style notes for `{supply_net}`, got: {:?}",
            resolved.scene.notes
        );

        let svg = render_svg(&resolved.scene, &SvgOptions::default()).expect("render svg");
        let label_bounds = layout_label(
            GridPoint::new(13, 10),
            supply_net,
            scene_rust_proto::ledare::schematic::LabelKind::SUPPLY,
            Direction::Up,
            None,
            false,
        )
        .bounds;
        let eff_room = part_text_room_for_symbol(
            "device:resistor_2t",
            GridBox::new(8, 9, 12, 11),
            GridBox::new(8, 5, 12, 9),
        );

        let extract_attr = |line: &str, name: &str| -> String {
            let pat = format!(r#"{name}=""#);
            let start = line.find(&pat).expect("attr present") + pat.len();
            let rest = &line[start..];
            let end = rest.find('"').expect("closing quote");
            rest[..end].to_string()
        };

        let mut parsed_lines = 0usize;
        for svg_line in svg.lines() {
            let trimmed = svg_line.trim();
            if !trimmed.starts_with(r#"<text class="part-"#) {
                continue;
            }
            let cls = extract_attr(trimmed, "class");
            let x = extract_attr(trimmed, "x")
                .parse::<f64>()
                .expect("numeric x")
                / GRID_PITCH;
            let y = extract_attr(trimmed, "y")
                .parse::<f64>()
                .expect("numeric y")
                / GRID_PITCH;
            let text_start = trimmed.find('>').expect("tag end") + 1;
            let text_end = trimmed.rfind("</text>").expect("closing text tag");
            let text = &trimmed[text_start..text_end];
            let w = (text.chars().count() as f64) * CHAR_WIDTH_GRID;
            let half_h = TEXT_LINE_HEIGHT_GRID * 0.5;
            let (min_x, max_x) = if cls.contains("ta-start") {
                (x, x + w)
            } else if cls.contains("ta-end") {
                (x - w, x)
            } else {
                (x - w * 0.5, x + w * 0.5)
            };
            let bounds = FloatBox::new(min_x, y - half_h, max_x, y + half_h);
            assert!(
                bounds.min_x >= eff_room.min_x - 1e-6
                    && bounds.max_x <= eff_room.max_x + 1e-6
                    && bounds.min_y >= eff_room.min_y - 1e-6
                    && bounds.max_y <= eff_room.max_y + 1e-6,
                "SVG text `{text}` ({bounds:?}) overflows eff_room {eff_room:?} for `{supply_net}`"
            );
            let ox = bounds.max_x.min(label_bounds.max_x) - bounds.min_x.max(label_bounds.min_x);
            let oy = bounds.max_y.min(label_bounds.max_y) - bounds.min_y.max(label_bounds.min_y);
            assert!(
                ox <= 1e-6 || oy <= 1e-6,
                "SVG text `{text}` ({bounds:?}) overlaps wire-point label `{supply_net}` ({label_bounds:?})"
            );
            parsed_lines += 1;
        }
        assert_eq!(parsed_lines, 3, "expected 3 rendered part text lines");
    }
}

#[test]
fn upright_passive_side_room_and_unspecified_net_side_avoid_labels_in_svg() {
    use buffa::{EnumValue, MessageField};
    use scene_rust_proto::ledare::schematic::{LabelKind, NamedSymbol, SceneLabel, ScenePart};
    use schematic_geometry::symbol_proto::Direction as ProtoDirection;
    use schematic_geometry::{
        CHAR_WIDTH_GRID, DeviceKind, Direction, FloatBox, GridBox, GridPoint, LabelAt, LabelInput,
        PartInput, PartKind, PinRef, PortDirection, PortInput, PortRole, SceneInput,
        TEXT_LINE_HEIGHT_GRID, WireInput, WireStep, ideal_resistor_symbol, layout_label,
        part_text_room_for_symbol, resolve,
    };
    use schematic_svg::GRID_PITCH;

    let extract_attr = |line: &str, name: &str| -> String {
        let pat = format!(r#"{name}=""#);
        let start = line.find(&pat).expect("attr present") + pat.len();
        let rest = &line[start..];
        let end = rest.find('"').expect("closing quote");
        rest[..end].to_string()
    };
    let parse_part_text_boxes = |svg: &str, part_name: &str| -> Vec<(String, FloatBox)> {
        let part_marker = format!(r#"data-part="{part_name}""#);
        let mut in_part = false;
        let mut out = Vec::new();
        for svg_line in svg.lines() {
            let trimmed = svg_line.trim();
            if trimmed.starts_with("<g ") && trimmed.contains(&part_marker) {
                in_part = true;
                continue;
            }
            if in_part && trimmed == "</g>" {
                break;
            }
            if !in_part || !trimmed.starts_with(r#"<text class="part-"#) {
                continue;
            }
            let cls = extract_attr(trimmed, "class");
            let x = extract_attr(trimmed, "x")
                .parse::<f64>()
                .expect("numeric x")
                / GRID_PITCH;
            let y = extract_attr(trimmed, "y")
                .parse::<f64>()
                .expect("numeric y")
                / GRID_PITCH;
            let text_start = trimmed.find('>').expect("tag end") + 1;
            let text_end = trimmed.rfind("</text>").expect("closing text tag");
            let text = trimmed[text_start..text_end].to_string();
            let w = (text.chars().count() as f64) * CHAR_WIDTH_GRID;
            let half_h = TEXT_LINE_HEIGHT_GRID * 0.5;
            let (min_x, max_x) = if cls.contains("ta-start") {
                (x, x + w)
            } else if cls.contains("ta-end") {
                (x - w, x)
            } else {
                (x - w * 0.5, x + w * 0.5)
            };
            out.push((text, FloatBox::new(min_x, y - half_h, max_x, y + half_h)));
        }
        out
    };

    // 1. Upright `device:resistor_2t` at `(10, 10)` with nearby wire-point
    //    supply label `vdd_analog_domain_rail_x` at `(8, 11)`: rendered SVG
    //    text for `R1` must stay inside `eff_room` and clear the supply label.
    let side_scene_in = SceneInput {
        module: "upright_res_side_supply".into(),
        ports: vec![
            PortInput {
                name: "inp".into(),
                direction: PortDirection::Input,
                role: PortRole::Signal,
                at: None,
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "out".into(),
                direction: PortDirection::Output,
                role: PortRole::Signal,
                at: None,
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vdd_analog_domain_rail_x".into(),
                direction: PortDirection::Inout,
                role: PortRole::Supply,
                at: None,
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vss".into(),
                direction: PortDirection::Inout,
                role: PortRole::Ground,
                at: None,
                no_connect: false,
                source: None,
            },
        ],
        parts: vec![
            PartInput {
                name: "R1".into(),
                kind: PartKind::Device(DeviceKind::Resistor),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at: GridPoint::new(10, 10),
                flip: false,
                turn: 0,
                device_class: "poly_high".into(),
                size_text: "L=10µ".into(),
                size_formula: String::new(),
                child_module: String::new(),
                doc: String::new(),
                source: None,
            },
            PartInput {
                name: "R2".into(),
                kind: PartKind::Device(DeviceKind::Resistor),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at: GridPoint::new(8, 17),
                flip: false,
                turn: 0,
                device_class: "poly_high".into(),
                size_text: "L=10µ".into(),
                size_formula: String::new(),
                child_module: String::new(),
                doc: String::new(),
                source: None,
            },
        ],
        wires: vec![WireInput {
            net: "vdd_analog_domain_rail_x".into(),
            steps: vec![
                WireStep::Pin(PinRef::new("R2", "a")),
                WireStep::Point(GridPoint::new(8, 11)),
            ],
            source: None,
        }],
        labels: vec![
            LabelInput {
                net: "inp".into(),
                at: LabelAt::Pin(PinRef::new("R1", "a")),
                side: None,
                source: None,
            },
            LabelInput {
                net: "out".into(),
                at: LabelAt::Pin(PinRef::new("R1", "b")),
                side: None,
                source: None,
            },
            LabelInput {
                net: "vss".into(),
                at: LabelAt::Pin(PinRef::new("R1", "body")),
                side: None,
                source: None,
            },
            LabelInput {
                net: "vdd_analog_domain_rail_x".into(),
                at: LabelAt::Point(GridPoint::new(8, 11)),
                side: None,
                source: None,
            },
            LabelInput {
                net: "vss".into(),
                at: LabelAt::Pin(PinRef::new("R2", "b")),
                side: None,
                source: None,
            },
            LabelInput {
                net: "vss".into(),
                at: LabelAt::Pin(PinRef::new("R2", "body")),
                side: None,
                source: None,
            },
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let side_resolved = resolve(&side_scene_in).expect("side scene resolves");
    assert_eq!(side_resolved.scene.parts[0].symbol_id, "device:resistor_2t");
    assert!(
        side_resolved.scene.notes.is_empty(),
        "expected zero style notes, got: {:?}",
        side_resolved.scene.notes
    );
    let side_svg = render_svg(&side_resolved.scene, &SvgOptions::default()).expect("render svg");
    let supply_bounds = layout_label(
        GridPoint::new(8, 11),
        "vdd_analog_domain_rail_x",
        LabelKind::SUPPLY,
        Direction::Up,
        None,
        false,
    )
    .bounds;
    let eff_right = part_text_room_for_symbol(
        "device:resistor_2t",
        GridBox::new(9, 8, 11, 12),
        GridBox::new(11, 8, 15, 12),
    );
    let r1_boxes = parse_part_text_boxes(&side_svg, "R1");
    assert_eq!(r1_boxes.len(), 3, "expected 3 rendered text lines for R1");
    for (text, bounds) in &r1_boxes {
        assert!(
            bounds.min_x >= eff_right.min_x - 1e-6
                && bounds.max_x <= eff_right.max_x + 1e-6
                && bounds.min_y >= eff_right.min_y - 1e-6
                && bounds.max_y <= eff_right.max_y + 1e-6,
            "SVG text `{text}` ({bounds:?}) overflows eff_room {eff_right:?}"
        );
        let ox = bounds.max_x.min(supply_bounds.max_x) - bounds.min_x.max(supply_bounds.min_x);
        let oy = bounds.max_y.min(supply_bounds.max_y) - bounds.min_y.max(supply_bounds.min_y);
        assert!(
            ox <= 1e-6 || oy <= 1e-6,
            "SVG text `{text}` ({bounds:?}) overlaps supply label ({supply_bounds:?})"
        );
    }

    // 2. Standalone `Scene` with a 90° `device:ideal_resistor` and a pinless
    //    `LabelKind::NET` label `"motor"` at `(8, 9)` with `side = UNSPECIFIED`:
    //    must render identically to `side = RIGHT` and avoid overlapping `"motor"`.
    let make_standalone = |side: ProtoDirection| Scene {
        module: "unspecified_net_side".into(),
        symbols: vec![NamedSymbol {
            id: "device:ideal_resistor".into(),
            symbol: MessageField::some(ideal_resistor_symbol()),
            ..Default::default()
        }],
        parts: vec![ScenePart {
            name: "R1".into(),
            kind: "ideal_resistor".into(),
            symbol_id: "device:ideal_resistor".into(),
            at: MessageField::some(GridPoint::new(10, 10).to_proto()),
            flip: false,
            turn: 90,
            r#box: MessageField::some(GridBox::new(8, 9, 12, 11).to_proto()),
            text_room: MessageField::some(GridBox::new(8, 5, 12, 9).to_proto()),
            size_text: "10kΩ".into(),
            ..Default::default()
        }],
        labels: vec![SceneLabel {
            net: "motor".into(),
            at: MessageField::some(GridPoint::new(8, 9).to_proto()),
            kind: EnumValue::from(LabelKind::NET),
            side: EnumValue::from(side),
            ..Default::default()
        }],
        ..Default::default()
    };
    let svg_unspec = render_svg(
        &make_standalone(ProtoDirection::DIRECTION_UNSPECIFIED),
        &SvgOptions::default(),
    )
    .expect("render unspecified side");
    let svg_right = render_svg(
        &make_standalone(ProtoDirection::RIGHT),
        &SvgOptions::default(),
    )
    .expect("render explicit right side");
    assert_eq!(
        svg_unspec, svg_right,
        "pinless NET label with DIRECTION_UNSPECIFIED must match side = RIGHT identically"
    );
    let motor_bounds = layout_label(
        GridPoint::new(8, 9),
        "motor",
        LabelKind::NET,
        Direction::Right,
        None,
        false,
    )
    .bounds;
    let eff_above = part_text_room_for_symbol(
        "device:ideal_resistor",
        GridBox::new(8, 9, 12, 11),
        GridBox::new(8, 5, 12, 9),
    );
    let motor_part_boxes = parse_part_text_boxes(&svg_unspec, "R1");
    assert_eq!(motor_part_boxes.len(), 2);
    for (text, bounds) in &motor_part_boxes {
        assert!(
            bounds.min_x >= eff_above.min_x - 1e-6
                && bounds.max_x <= eff_above.max_x + 1e-6
                && bounds.min_y >= eff_above.min_y - 1e-6
                && bounds.max_y <= eff_above.max_y + 1e-6,
            "SVG text `{text}` ({bounds:?}) overflows eff_room {eff_above:?}"
        );
        let ox = bounds.max_x.min(motor_bounds.max_x) - bounds.min_x.max(motor_bounds.min_x);
        let oy = bounds.max_y.min(motor_bounds.max_y) - bounds.min_y.max(motor_bounds.min_y);
        assert!(
            ox <= 1e-6 || oy <= 1e-6,
            "SVG text `{text}` ({bounds:?}) overlaps `motor` label ({motor_bounds:?})"
        );
    }

    // 3. Upright `device:resistor_2t` at `(10, 10)` with BOTH a vertical wire
    //    at `x = 12` through its side room AND `vdd_analog_domain_rail_x` at
    //    `(8, 11)`: rendered SVG text for `R1` must stay inside `eff_room`,
    //    clear `x = 12`, and clear the supply label.
    let mut wire12_scene = side_scene_in;
    wire12_scene.module = "upright_res_wire12_and_supply".into();
    wire12_scene.wires.push(WireInput {
        net: "out".into(),
        steps: vec![
            WireStep::Pin(PinRef::new("R1", "b")),
            WireStep::Track(schematic_geometry::Track::Y(13)),
            WireStep::Track(schematic_geometry::Track::X(12)),
            WireStep::Point(GridPoint::new(12, 7)),
        ],
        source: None,
    });
    wire12_scene
        .labels
        .retain(|l| !matches!(&l.at, LabelAt::Pin(pr) if pr.part == "R1" && pr.pin == "b"));
    wire12_scene.labels.push(LabelInput {
        net: "out".into(),
        at: LabelAt::Point(GridPoint::new(12, 7)),
        side: Some(Direction::Up),
        source: None,
    });
    let wire12_resolved = resolve(&wire12_scene).expect("wire12 scene resolves");
    assert!(
        !wire12_resolved.scene.notes.iter().any(|n| matches!(
            n.kind.as_known(),
            Some(
                scene_rust_proto::ledare::schematic::StyleNoteKind::TEXT_OVER_WIRE
                    | scene_rust_proto::ledare::schematic::StyleNoteKind::TEXT_OVERFLOW
            )
        )),
        "expected no TEXT_OVER_WIRE or TEXT_OVERFLOW, got: {:?}",
        wire12_resolved.scene.notes
    );
    let wire12_svg =
        render_svg(&wire12_resolved.scene, &SvgOptions::default()).expect("render wire12 svg");
    let wire12_boxes = parse_part_text_boxes(&wire12_svg, "R1");
    assert_eq!(wire12_boxes.len(), 3);
    for (text, bounds) in &wire12_boxes {
        assert!(
            bounds.min_x >= eff_right.min_x - 1e-6
                && bounds.max_x <= eff_right.max_x + 1e-6
                && bounds.min_y >= eff_right.min_y - 1e-6
                && bounds.max_y <= eff_right.max_y + 1e-6,
            "SVG text `{text}` ({bounds:?}) overflows eff_room {eff_right:?}"
        );
        assert!(
            !bounds.intersects_segment(GridPoint::new(12, 7), GridPoint::new(12, 13)),
            "SVG text `{text}` ({bounds:?}) crosses vertical wire at x=12"
        );
        let ox = bounds.max_x.min(supply_bounds.max_x) - bounds.min_x.max(supply_bounds.min_x);
        let oy = bounds.max_y.min(supply_bounds.max_y) - bounds.min_y.max(supply_bounds.min_y);
        assert!(
            ox <= 1e-6 || oy <= 1e-6,
            "SVG text `{text}` ({bounds:?}) overlaps supply label ({supply_bounds:?})"
        );
    }
}
