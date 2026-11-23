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
                vec!["Bulk: PMOS = vdd, NMOS = vss (unless drawn)", "W/L in µm",]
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
