// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic PNG rasterizer for schematic scenes and SVGs (`schematic_png`;
//! proposals/done/schematic_geometry.md, "The PNG" and step 2).
//!
//! Embeds pinned Roboto Regular and Bold TrueType fonts fetched by Bazel and
//! never queries host system fonts, ensuring identical pixel output across
//! machines and sandboxed Bazel workers.

#![deny(missing_docs)]

use std::fmt;
use std::sync::Arc;

use resvg::tiny_skia::{Color, Pixmap, Transform};
use resvg::usvg::{self, fontdb};
use scene_rust_proto::ledare::schematic::Scene;
use schematic_svg::{GRID_PITCH, GridWindow, SvgOptions, render_svg};

/// Default longest-side resolution in pixels for `schematic_png`.
pub const DEFAULT_PNG_SIZE: u32 = 1600;

/// Maximum permitted longest-side resolution in pixels to prevent runaway
/// allocations.
pub const MAX_PNG_SIZE: u32 = 16_384;

/// Roboto Regular TrueType font (Apache-2.0, googlefonts/roboto-2 v2.138).
const ROBOTO_REGULAR: &[u8] = include_bytes!(env!("ROBOTO_REGULAR"));

/// Roboto Bold TrueType font (Apache-2.0, googlefonts/roboto-2 v2.138).
const ROBOTO_BOLD: &[u8] = include_bytes!(env!("ROBOTO_BOLD"));

/// Options controlling PNG rendering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PngOptions {
    /// Target length of the output PNG's longest side in pixels.
    pub size: u32,
    /// Optional crop region in schematic grid coordinates (`x1,y1,x2,y2`).
    pub window: Option<GridWindow>,
    /// When rendering from a [`Scene`], include the coordinate grid and axis
    /// ruler (`--grid`).
    pub show_grid: bool,
}

impl Default for PngOptions {
    fn default() -> Self {
        Self {
            size: DEFAULT_PNG_SIZE,
            window: None,
            show_grid: false,
        }
    }
}

/// An error reported while rasterizing a schematic to PNG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PngError {
    /// Human-readable diagnostic message.
    pub message: String,
}

impl PngError {
    /// Creates a [`PngError`].
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for PngError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PngError {}

/// Builds a hermetic [`fontdb::Database`] populated from the embedded Roboto
/// Regular and Bold fonts, with zero host font discovery.
pub fn bundled_fontdb() -> fontdb::Database {
    let mut db = fontdb::Database::new();
    db.load_font_data(ROBOTO_REGULAR.to_vec());
    db.load_font_data(ROBOTO_BOLD.to_vec());
    db.set_sans_serif_family("Roboto");
    db.set_serif_family("Roboto");
    db.set_monospace_family("Roboto");
    db
}

/// Renders `scene` directly to deterministic PNG bytes via `schematic_svg` and
/// `resvg`.
pub fn render_scene_to_png(scene: &Scene, options: &PngOptions) -> Result<Vec<u8>, PngError> {
    validate_size(options.size)?;
    if let Some(win) = options.window {
        GridWindow::new(win.x1, win.y1, win.x2, win.y2).map_err(|e| PngError::new(e.message))?;
    }
    if options.show_grid {
        // `--grid` frames the ruler gutters and artwork clip rect inside the SVG.
        let svg = render_svg(
            scene,
            &SvgOptions {
                show_grid: true,
                window: options.window,
            },
        )
        .map_err(|e| PngError::new(e.message))?;
        render_svg_to_png(&svg, options.size, None)
    } else {
        // Without `--grid`, crop via `render_svg_to_png` so `--scene --window`
        // and `--svg --window` share the exact same transform and produce
        // byte-identical PNGs even on arbitrary fractional windows.
        let svg = render_svg(
            scene,
            &SvgOptions {
                show_grid: false,
                window: None,
            },
        )
        .map_err(|e| PngError::new(e.message))?;
        render_svg_to_png(&svg, options.size, options.window)
    }
}

/// Maximum tolerated `f32` quantization error in rendered output pixels before
/// refusing to rasterize an extreme coordinate origin or scale.
const MAX_F32_PIXEL_ERROR: f64 = 0.25;

/// Rasterizes an SVG string to deterministic PNG bytes using only the
/// checked-in font database and disabling external filesystem image loads.
///
/// When `window` is `Some`, crops the SVG to the world grid region
/// `(x1 * GRID_PITCH, y1 * GRID_PITCH)..(x2 * GRID_PITCH, y2 * GRID_PITCH)`
/// in the SVG's user coordinate system, inverting the root `<svg>` element's
/// full viewport and `transform` mapping exactly as `usvg` resolves it.
pub fn render_svg_to_png(
    svg: &str,
    longest_side: u32,
    window: Option<GridWindow>,
) -> Result<Vec<u8>, PngError> {
    validate_size(longest_side)?;
    if let Some(win) = window {
        GridWindow::new(win.x1, win.y1, win.x2, win.y2).map_err(|e| PngError::new(e.message))?;
    }

    let xml_opt = usvg::roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = usvg::roxmltree::Document::parse_with_options(svg, xml_opt)
        .map_err(|err| PngError::new(format!("failed to parse SVG XML: {err}")))?;

    let mut usvg_opts = usvg::Options {
        font_family: "Roboto".to_string(),
        resources_dir: None,
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            // Never read files from the host filesystem when rasterizing SVGs.
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    usvg_opts.fontdb = Arc::new(bundled_fontdb());

    let tree = usvg::Tree::from_xmltree(&doc, &usvg_opts)
        .map_err(|err| PngError::new(format!("failed to parse SVG: {err}")))?;

    // Resolve the exact root affine mapping (`transform`, CSS `style`/`<style>`,
    // `viewBox`, `preserveAspectRatio`, and length units) via `usvg` itself.
    let root_ts = probe_root_transform(&doc)?;
    let a = f64::from(root_ts.sx);
    let b = f64::from(root_ts.ky);
    let c = f64::from(root_ts.kx);
    let d = f64::from(root_ts.sy);
    let e = f64::from(root_ts.tx);
    let f = f64::from(root_ts.ty);

    let det = a * d - b * c;
    if !a.is_finite()
        || !b.is_finite()
        || !c.is_finite()
        || !d.is_finite()
        || !e.is_finite()
        || !f.is_finite()
        || !det.is_finite()
        || det.abs() == 0.0
    {
        return Err(PngError::new("SVG root viewport transform is singular"));
    }

    let (px_w, px_h, transform) = if let Some(win) = window {
        let wx1 = win.x1 * GRID_PITCH;
        let wy1 = win.y1 * GRID_PITCH;
        let wx2 = win.x2 * GRID_PITCH;
        let wy2 = win.y2 * GRID_PITCH;
        let src_w = (win.x2 - win.x1) * GRID_PITCH;
        let src_h = (win.y2 - win.y1) * GRID_PITCH;
        let (px_w, px_h, scale_x, scale_y) = compute_output_dims(src_w, src_h, longest_side)?;

        let ia = d / det;
        let ib = -b / det;
        let ic = -c / det;
        let id = a / det;
        let ie = -(ia * e + ic * f);
        let if_ = -(ib * e + id * f);

        // Compose `M_desired * root_ts^{-1}` in f64.
        let ts_sx = scale_x * ia;
        let ts_kx = scale_x * ic;
        let ts_tx = scale_x * (ie - wx1);
        let ts_ky = scale_y * ib;
        let ts_sy = scale_y * id;
        let ts_ty = scale_y * (if_ - wy1);

        // Guard against f32 quantization collapsing geometry at extreme origins
        // in either user space or transformed tree space.
        let max_user_x = wx1.abs().max(wx2.abs());
        let max_user_y = wy1.abs().max(wy2.abs());
        check_f32_precision(max_user_x, scale_x, "crop window X")?;
        check_f32_precision(max_user_y, scale_y, "crop window Y")?;
        let (max_tree_x, max_tree_y) = [(wx1, wy1), (wx2, wy1), (wx1, wy2), (wx2, wy2)]
            .into_iter()
            .fold((0.0_f64, 0.0_f64), |(ax, ay), (ux, uy)| {
                let tx = (a * ux + c * uy + e).abs();
                let ty = (b * ux + d * uy + f).abs();
                (ax.max(tx), ay.max(ty))
            });
        let tree_px_per_x = ts_sx.hypot(ts_ky);
        let tree_px_per_y = ts_kx.hypot(ts_sy);
        check_f32_precision(max_tree_x, tree_px_per_x, "transformed SVG viewport X")?;
        check_f32_precision(max_tree_y, tree_px_per_y, "transformed SVG viewport Y")?;

        let ts = checked_render_transform(ts_sx, ts_ky, ts_kx, ts_sy, ts_tx, ts_ty)?;
        (px_w, px_h, ts)
    } else {
        let sz = tree.size();
        let src_w = f64::from(sz.width());
        let src_h = f64::from(sz.height());
        let (px_w, px_h, scale_x, scale_y) = compute_output_dims(src_w, src_h, longest_side)?;

        // Check f32 precision of user-space coordinates using the resolved
        // per-axis user-to-pixel scale (`diag(scale_x, scale_y) * root_ts`), as
        // well as viewport-space coordinates.
        let (vb_max_x, vb_max_y) = effective_viewbox_max_coords(&doc, sz)?;
        let user_px_per_x = (scale_x * a).hypot(scale_y * b);
        let user_px_per_y = (scale_x * c).hypot(scale_y * d);
        check_f32_precision(vb_max_x, user_px_per_x, "SVG viewBox X")?;
        check_f32_precision(vb_max_y, user_px_per_y, "SVG viewBox Y")?;
        check_f32_precision(src_w, scale_x, "SVG viewport X")?;
        check_f32_precision(src_h, scale_y, "SVG viewport Y")?;

        let ts = checked_render_transform(scale_x, 0.0, 0.0, scale_y, 0.0, 0.0)?;
        (px_w, px_h, ts)
    };

    // Validate `transform.pre_concat(root_ts)` using the exact `f32`
    // `Transform` passed to `resvg::render` so extreme scale composition (e.g.
    // a 1e-37 viewBox at `--size=63`) fails cleanly instead of overflowing
    // inside `resvg`.
    let composed = transform.pre_concat(root_ts);
    if !composed.sx.is_finite()
        || !composed.ky.is_finite()
        || !composed.kx.is_finite()
        || !composed.sy.is_finite()
        || !composed.tx.is_finite()
        || !composed.ty.is_finite()
        || !composed.is_valid()
    {
        return Err(PngError::new(
            "composed SVG root and output render transform overflows f32",
        ));
    }

    let mut pixmap = Pixmap::new(px_w, px_h)
        .ok_or_else(|| PngError::new(format!("failed to allocate {px_w}x{px_h} pixel buffer")))?;
    pixmap.fill(Color::WHITE);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    pixmap
        .encode_png()
        .map_err(|err| PngError::new(format!("failed to encode PNG: {err}")))
}

fn validate_size(size: u32) -> Result<(), PngError> {
    if size == 0 || size > MAX_PNG_SIZE {
        return Err(PngError::new(format!(
            "PNG --size must be in 1..={MAX_PNG_SIZE}, got {size}"
        )));
    }
    Ok(())
}

/// Rejects coordinate magnitudes where `usvg`/`tiny_skia`'s `f32` quantization
/// step exceeds [`MAX_F32_PIXEL_ERROR`] output pixels.
fn check_f32_precision(max_coord: f64, px_per_unit: f64, context: &str) -> Result<(), PngError> {
    if !max_coord.is_finite() || !px_per_unit.is_finite() {
        return Err(PngError::new(format!(
            "{context} has non-finite rasterization range"
        )));
    }
    let pixel_error = max_coord * f64::from(f32::EPSILON) * px_per_unit;
    if !pixel_error.is_finite() || pixel_error > MAX_F32_PIXEL_ERROR {
        return Err(PngError::new(format!(
            "{context} coordinate magnitude ({max_coord:.3e}) exceeds f32 rasterization precision ({pixel_error:.2} px quantization error)"
        )));
    }
    Ok(())
}

/// Computes target pixel dimensions `(px_w, px_h)` and exact `f64` scales
/// `(scale_x, scale_y)` from source dimensions `(src_w, src_h)`, rejecting
/// non-finite, zero, or overflowing scales before any pixel buffer is allocated.
fn compute_output_dims(
    src_w: f64,
    src_h: f64,
    longest_side: u32,
) -> Result<(u32, u32, f64, f64), PngError> {
    if !src_w.is_finite() || !src_h.is_finite() || src_w <= 0.0 || src_h <= 0.0 {
        return Err(PngError::new(format!(
            "SVG has invalid dimensions ({src_w} x {src_h})"
        )));
    }
    let longest_f = f64::from(longest_side);
    let max_src = src_w.max(src_h);
    let scale = longest_f / max_src;
    if !scale.is_finite() || scale <= 0.0 {
        return Err(PngError::new(format!(
            "SVG dimensions ({src_w} x {src_h}) overflow PNG scale"
        )));
    }
    let raw_w = (src_w * scale).round();
    let raw_h = (src_h * scale).round();
    if !raw_w.is_finite() || !raw_h.is_finite() || raw_w > longest_f || raw_h > longest_f {
        return Err(PngError::new(format!(
            "SVG dimensions ({src_w} x {src_h}) produce invalid PNG size ({raw_w} x {raw_h})"
        )));
    }
    let px_w = raw_w.clamp(1.0, longest_f) as u32;
    let px_h = raw_h.clamp(1.0, longest_f) as u32;
    let scale_x = f64::from(px_w) / src_w;
    let scale_y = f64::from(px_h) / src_h;
    if !scale_x.is_finite() || !scale_y.is_finite() || scale_x <= 0.0 || scale_y <= 0.0 {
        return Err(PngError::new(format!(
            "SVG dimensions ({src_w} x {src_h}) overflow PNG pixel transform"
        )));
    }
    Ok((px_w, px_h, scale_x, scale_y))
}

fn checked_render_transform(
    sx: f64,
    ky: f64,
    kx: f64,
    sy: f64,
    tx: f64,
    ty: f64,
) -> Result<Transform, PngError> {
    let sx32 = sx as f32;
    let ky32 = ky as f32;
    let kx32 = kx as f32;
    let sy32 = sy as f32;
    let tx32 = tx as f32;
    let ty32 = ty as f32;
    if !sx32.is_finite()
        || !ky32.is_finite()
        || !kx32.is_finite()
        || !sy32.is_finite()
        || !tx32.is_finite()
        || !ty32.is_finite()
    {
        return Err(PngError::new(
            "SVG crop window overflows f32 render transform",
        ));
    }
    let ts = Transform::from_row(sx32, ky32, kx32, sy32, tx32, ty32);
    if !ts.is_valid() {
        return Err(PngError::new("SVG crop window produces invalid transform"));
    }
    Ok(ts)
}

fn push_xml_attr_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
}

/// Resolves the exact root affine transform (`transform`, inline `style`,
/// `<style>` CSS rules, `viewBox`, `preserveAspectRatio`, and length units)
/// that `usvg` applies to root children by probing a childless copy of the root
/// `<svg>` element carrying its attributes and CSS stylesheets.
fn probe_root_transform(doc: &usvg::roxmltree::Document<'_>) -> Result<Transform, PngError> {
    let root = doc.root_element();
    let mut probe = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg""#);
    for attr in root.attributes() {
        // Skip namespace-prefixed attributes whose namespace isn't declared on
        // the probe element; copy all unqualified root attributes (including
        // `id`, `class`, `style`, `width`, `height`, `viewBox`,
        // `preserveAspectRatio`, `transform`, `transform-origin`).
        if attr.namespace().is_some() {
            continue;
        }
        probe.push(' ');
        probe.push_str(attr.name());
        probe.push_str("=\"");
        push_xml_attr_escaped(&mut probe, attr.value());
        probe.push('"');
    }
    probe.push('>');

    // Copy document CSS `<style>` elements using `usvg`'s exact `type` filter
    // (`None`, empty, or `text/css`) so CSS rules targeting `svg`, `#id`, or
    // `.class` apply identically to the root element while non-CSS styles
    // (e.g. `type="text/plain"`) remain ignored.
    for style_node in doc.descendants().filter(|n| {
        n.has_tag_name("style")
            && n.attribute("type")
                .is_none_or(|t| t.is_empty() || t.eq_ignore_ascii_case("text/css"))
    }) {
        probe.push_str("<style>");
        for child in style_node.children() {
            if child.is_text()
                && let Some(text) = child.text()
            {
                push_xml_attr_escaped(&mut probe, text);
            }
        }
        probe.push_str("</style>");
    }
    probe.push_str("</svg>");

    // Setting `background-color` on `<svg>` via `Options::style_sheet` (parsed
    // before document `<style>` rules, with `!important`) forces `usvg` to wrap
    // `root_ts` in a single top-level `Group` even when `root_ts` is identity,
    // with no drawable child elements in the DOM so child CSS rules (such as
    // `path { display: none !important; transform: ... !important; }`) can
    // never interfere. When the root `<svg>` has `display: none` or a singular
    // `transform="scale(0)"`, `usvg` leaves `root.children()` empty.
    let probe_opts = usvg::Options {
        resources_dir: None,
        style_sheet: Some("svg { background-color: #000 !important; }".to_string()),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        fontdb: Arc::new(fontdb::Database::new()),
        ..Default::default()
    };
    let probe_tree = usvg::Tree::from_str(&probe, &probe_opts)
        .map_err(|err| PngError::new(format!("failed to resolve SVG root transform: {err}")))?;
    match probe_tree.root().children() {
        [usvg::Node::Group(g)] => Ok(g.transform()),
        _ => Err(PngError::new(
            "SVG root viewport transform is singular or non-renderable",
        )),
    }
}

/// Returns the per-axis largest user-space coordinate magnitudes `(max_x, max_y)`
/// in the root `viewBox`, rejecting any positive `f64` `viewBox` that collapses
/// at `usvg`'s `f32` `NonZeroRect` precision.
fn effective_viewbox_max_coords(
    doc: &usvg::roxmltree::Document<'_>,
    img_size: usvg::Size,
) -> Result<(f64, f64), PngError> {
    let fallback = (f64::from(img_size.width()), f64::from(img_size.height()));
    let Some(raw) = doc.root_element().attribute("viewBox") else {
        return Ok(fallback);
    };
    let Some(nums) = raw
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<f64>().ok())
        .collect::<Option<Vec<f64>>>()
    else {
        return Ok(fallback);
    };
    if nums.len() != 4 || !nums.iter().all(|v| v.is_finite()) || nums[2] <= 0.0 || nums[3] <= 0.0 {
        return Ok(fallback);
    }
    if usvg::NonZeroRect::from_xywh(
        nums[0] as f32,
        nums[1] as f32,
        nums[2] as f32,
        nums[3] as f32,
    )
    .is_none()
    {
        return Err(PngError::new(
            "SVG viewBox collapses at f32 rasterization precision",
        ));
    }
    Ok((
        nums[0].abs().max((nums[0] + nums[2]).abs()),
        nums[1].abs().max((nums[1] + nums[3]).abs()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads PNG width and height from the standard 24-byte PNG + IHDR header.
    fn png_dimensions(bytes: &[u8]) -> (u32, u32) {
        assert!(bytes.len() > 24, "PNG output too short");
        assert_eq!(&bytes[0..8], b"\x89PNG\r\n\x1a\n", "missing PNG signature");
        assert_eq!(&bytes[12..16], b"IHDR", "missing IHDR chunk");
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        (w, h)
    }

    #[test]
    fn bundled_fontdb_contains_only_two_checked_in_roboto_faces() {
        let db = bundled_fontdb();
        assert_eq!(db.len(), 2, "expected exactly Roboto Regular and Bold");
        for face in db.faces() {
            assert!(
                face.families.iter().any(|(name, _)| name == "Roboto"),
                "unexpected font family: {:?}",
                face.families
            );
        }
        let regular = db
            .query(&fontdb::Query {
                families: &[fontdb::Family::Name("Roboto")],
                weight: fontdb::Weight::NORMAL,
                ..Default::default()
            })
            .expect("Roboto Regular must resolve");
        let bold = db
            .query(&fontdb::Query {
                families: &[fontdb::Family::Name("Roboto")],
                weight: fontdb::Weight::BOLD,
                ..Default::default()
            })
            .expect("Roboto Bold must resolve");
        assert_ne!(
            regular, bold,
            "Regular and Bold must resolve distinct faces"
        );
        assert_eq!(
            db.face(regular).expect("face").weight,
            fontdb::Weight::NORMAL
        );
        assert_eq!(db.face(bold).expect("face").weight, fontdb::Weight::BOLD);
    }

    #[test]
    fn greek_and_technical_symbols_render_non_empty_glyphs() {
        // Test every required Greek & technical glyph individually so a missing
        // glyph (blank output) cannot hide behind neighboring characters.
        let samples = [
            "µ", // U+00B5 micro sign
            "μ", // U+03BC Greek small letter mu
            "Ω", // U+03A9 Greek capital letter omega
            "×", // U+00D7 multiplication sign
            "−", // U+2212 minus sign
            "±", // U+00B1 plus-minus sign
            "°", // U+00B0 degree sign
            "·", // U+00B7 middle dot (legend separator)
            "=", // ASCII equals (legend bulk mapping)
            "+", // ASCII plus
            "-", // ASCII hyphen-minus
            "M1 2/0.5 ×4 10kΩ ±5% 27°C · Bulk: PMOS = vdd, NMOS = vss",
        ];

        for sample in samples {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 60" width="240" height="60">
  <style>
    .bg {{ fill: #ffffff; }}
    .t {{ fill: #0f172a; font-family: 'Roboto', sans-serif; font-size: 20px; font-weight: 400; }}
    .b {{ fill: #0f172a; font-family: 'Roboto', sans-serif; font-size: 20px; font-weight: 700; }}
  </style>
  <rect class="bg" x="0" y="0" width="240" height="60"/>
  <text class="t" x="10" y="25">{sample}</text>
  <text class="b" x="10" y="50">{sample}</text>
</svg>"#
            );
            let mut usvg_opts = usvg::Options {
                font_family: "Roboto".to_string(),
                ..Default::default()
            };
            usvg_opts.fontdb = Arc::new(bundled_fontdb());
            let tree = usvg::Tree::from_str(&svg, &usvg_opts).expect("parses");
            let mut pixmap = Pixmap::new(240, 60).expect("pixmap");
            pixmap.fill(Color::WHITE);
            resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());

            // Count non-white pixels in both Regular (top half) and Bold
            // (bottom half) rows.
            let mut top_dark = 0usize;
            let mut bot_dark = 0usize;
            for y in 0..60u32 {
                for x in 0..240u32 {
                    let px = pixmap.pixel(x, y).expect("in bounds");
                    if px.red() < 200 || px.green() < 200 || px.blue() < 200 {
                        if y < 30 {
                            top_dark += 1;
                        } else {
                            bot_dark += 1;
                        }
                    }
                }
            }
            assert!(
                top_dark > 5,
                "Regular glyph for `{sample}` rendered blank (dark pixels = {top_dark})"
            );
            assert!(
                bot_dark > 5,
                "Bold glyph for `{sample}` rendered blank (dark pixels = {bot_dark})"
            );
        }
    }

    #[test]
    fn png_rendering_is_deterministic_and_respects_size_and_window() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200" width="400" height="200">
  <style>
    .bg { fill: #ffffff; }
    .wire { fill: none; stroke: #15703a; stroke-width: 2; }
  </style>
  <rect class="bg" x="0" y="0" width="400" height="200"/>
  <line class="wire" x1="20" y1="20" x2="380" y2="180"/>
</svg>"#;
        let png1 = render_svg_to_png(svg, 800, None).expect("renders");
        let png2 = render_svg_to_png(svg, 800, None).expect("renders");
        assert_eq!(png1, png2, "PNG output must be byte-for-byte deterministic");
        assert_eq!(png_dimensions(&png1), (800, 400));

        // Window crop in grid units: (2, 2)..(10, 6) -> 8x4 grid steps (2:1 aspect).
        let win = GridWindow::new(2.0, 2.0, 10.0, 6.0).expect("valid window");
        let cropped = render_svg_to_png(svg, 600, Some(win)).expect("cropped renders");
        assert_eq!(png_dimensions(&cropped), (600, 300));
        assert_ne!(cropped, png1);
    }

    #[test]
    fn invalid_size_tiny_windows_and_extreme_origins_are_rejected() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100"/>"#;
        assert!(render_svg_to_png(svg, 0, None).is_err());
        assert!(render_svg_to_png(svg, MAX_PNG_SIZE + 1, None).is_err());

        // Windows smaller than MIN_WINDOW_SPAN_GRID (including 1e-38 and 0.00005)
        // are rejected consistently even if constructed via struct fields.
        for (w, h) in [
            (1.0e-38, 1.0e-38),
            (1.0e-38, 1.0),
            (0.00007, 0.00005),
            (1.0e-39, 1.0e-39),
        ] {
            let tiny = GridWindow {
                x1: 0.0,
                y1: 0.0,
                x2: w,
                y2: h,
            };
            assert!(
                render_svg_to_png(svg, 64, Some(tiny)).is_err(),
                "tiny window ({w:e}, {h:e}) must fail cleanly"
            );
        }

        // Extreme coordinate origins (e.g. i32::MIN) where f32 quantization
        // would silently collapse a 2-step wire must return a diagnostic error.
        let extreme_win = GridWindow::new(-2147483648.0, 0.0, -2147483646.0, 2.0).expect("window");
        assert!(render_svg_to_png(svg, 64, Some(extreme_win)).is_err());
    }

    #[test]
    fn svg_crop_accounts_for_viewport_scaling_alignment_root_transform_and_f32_collapse() {
        // Scaled viewport (`width=200` for `viewBox=0 0 100 100`), plus a
        // commented-out decoy `<svg>` tag and spaced `viewBox = "..."`.
        // The solid green rect fills exactly world grid window (1, 1)..(3, 3)
        // -> user coords (20, 20)..(60, 60).
        let scaled_svg = r##"<!-- <svg viewBox="999 999 10 10"> -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox = "0 0 100 100" width="200" height="200">
  <rect x="20" y="20" width="40" height="40" fill="#15703a"/>
</svg>"##;
        let blank_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="200" height="200"/>"#;
        let win = GridWindow::new(1.0, 1.0, 3.0, 3.0).expect("valid window");
        let cropped = render_svg_to_png(scaled_svg, 64, Some(win)).expect("renders");
        let blank = render_svg_to_png(blank_svg, 64, Some(win)).expect("renders");
        assert_eq!(png_dimensions(&cropped), (64, 64));
        assert_ne!(
            cropped, blank,
            "cropped scaled SVG must retain pixels inside the requested world window"
        );

        // Letterboxed `preserveAspectRatio="xMidYMid meet"` (`width=400, height=200`
        // for `viewBox="0 0 100 100"` -> offset +100 px horizontally).
        let letterboxed_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="400" height="200">
  <rect x="20" y="20" width="40" height="40" fill="#15703a"/>
</svg>"##;
        let cropped_lb = render_svg_to_png(letterboxed_svg, 64, Some(win)).expect("renders");
        assert_eq!(
            cropped_lb, cropped,
            "letterboxed viewport alignment must crop the exact same world window"
        );

        // Root `<svg transform="translate(150 0)">`, inline `style="transform: ..."`,
        // and `<style>` CSS rules on `<svg>` must all invert cleanly to match
        // the user-space crop.
        let shifted_root_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="200" height="200" transform="translate(150 0)">
  <rect x="20" y="20" width="40" height="40" fill="#15703a"/>
</svg>"##;
        let cropped_shifted =
            render_svg_to_png(shifted_root_svg, 64, Some(win)).expect("renders shifted root");
        assert_eq!(
            cropped_shifted, cropped,
            "root <svg transform> must invert cleanly to match user-space crop"
        );

        let inline_style_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="200" height="200" style="transform: matrix(1,0,0,1,150,0)">
  <rect x="20" y="20" width="40" height="40" fill="#15703a"/>
</svg>"##;
        let cropped_inline =
            render_svg_to_png(inline_style_svg, 64, Some(win)).expect("renders inline style");
        assert_eq!(
            cropped_inline, cropped,
            "inline root style transform must invert cleanly"
        );

        let css_rule_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" class="shifted" viewBox="0 0 100 100" width="200" height="200">
  <style>svg.shifted { transform: matrix(1,0,0,1,150,0); } path { display: none; }</style>
  <rect x="20" y="20" width="40" height="40" fill="#15703a"/>
</svg>"##;
        let cropped_css = render_svg_to_png(css_rule_svg, 64, Some(win)).expect("renders css rule");
        assert_eq!(
            cropped_css, cropped,
            "<style> rule root transform must invert cleanly even when CSS hides paths"
        );

        // `!important` rules on `path` (display:none and transform) must NEVER
        // override our injected probe stylesheet in either cropped or uncropped mode.
        let important_path_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" class="shifted" viewBox="0 0 100 100" width="200" height="200">
  <style>svg.shifted { transform: matrix(1,0,0,1,150,0); } path { display: none !important; transform: translate(150 0) !important; }</style>
  <rect x="20" y="20" width="40" height="40" fill="#15703a"/>
</svg>"##;
        let cropped_imp =
            render_svg_to_png(important_path_svg, 64, Some(win)).expect("renders !important path");
        assert_eq!(cropped_imp, cropped);
        let uncropped_imp = render_svg_to_png(important_path_svg, 64, None)
            .expect("uncropped survives !important path");
        assert_eq!(png_dimensions(&uncropped_imp), (64, 64));

        // Non-CSS `<style type="text/plain">` is ignored by `usvg` and must be
        // ignored by the root probe as well.
        let plain_style_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="200" height="200">
  <style type="text/plain">svg { transform: translate(150 0); }</style>
  <rect x="20" y="20" width="40" height="40" fill="#15703a"/>
</svg>"##;
        let cropped_plain_style =
            render_svg_to_png(plain_style_svg, 64, Some(win)).expect("renders text/plain style");
        assert_eq!(
            cropped_plain_style, cropped,
            "non-CSS <style type=text/plain> must not affect root probe transform"
        );

        // Uncropped composed transform overflow: 1x1 viewport with 1e-37 viewBox
        // renders cleanly at size=16 (composed scale 1.6e38 < f32::MAX) and
        // returns an error at size=64 (composed scale 6.4e38 > f32::MAX).
        let tiny_vb_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1e-37 1e-37" width="1" height="1">
  <rect x="0" y="0" width="1e-37" height="1e-37" fill="#15703a"/>
</svg>"##;
        let ok_16 = render_svg_to_png(tiny_vb_svg, 16, None).expect("size=16 fits f32");
        assert_eq!(png_dimensions(&ok_16), (16, 16));
        assert!(
            render_svg_to_png(tiny_vb_svg, 64, None).is_err(),
            "composed scale 6.4e38 overflows f32 and must return error"
        );

        // Exact f32::MAX rounding boundary where f64 composition fits but resvg's
        // f32 `ts.pre_concat(root_ts)` overflows to infinity at size=63.
        let boundary_vb_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="0.66819757" height="0.66819757" viewBox="0 0 1.8514036e-37 1.8514036e-37">
  <rect x="0" y="0" width="1.8514036e-37" height="1.8514036e-37" fill="#15703a"/>
</svg>"##;
        let ok_62 = render_svg_to_png(boundary_vb_svg, 62, None).expect("size=62 fits f32");
        assert_eq!(png_dimensions(&ok_62), (62, 62));
        assert!(
            render_svg_to_png(boundary_vb_svg, 63, None).is_err(),
            "size=63 overflows f32 ts.pre_concat(root_ts) and must return error"
        );

        // Singular `transform="scale(0)"` removes the probe node and must fail
        // explicitly rather than falling back to identity.
        let singular_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100" transform="scale(0)">
  <rect x="20" y="20" width="40" height="40" fill="#15703a"/>
</svg>"##;
        assert!(
            render_svg_to_png(singular_svg, 64, Some(win)).is_err(),
            "transform=scale(0) must be rejected"
        );

        // Positive viewBox that underflows to zero at usvg's f32 precision
        // (`1e-50`) falls back to identity just as usvg does, preserving the
        // rect; a subnormal viewBox (`1e-40`) whose viewport scale overflows
        // f32 is rejected cleanly in BOTH cropped and uncropped modes.
        let collapsed_vb_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1e-50 1e-50" width="100" height="100">
  <rect x="20" y="20" width="40" height="40" fill="#15703a"/>
</svg>"##;
        let cropped_collapsed =
            render_svg_to_png(collapsed_vb_svg, 64, Some(win)).expect("renders collapsed vb");
        assert_eq!(
            cropped_collapsed, cropped,
            "f32-collapsed viewBox must match usvg's identity fallback"
        );
        let subnormal_vb_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1e-40 1e-40" width="100" height="100">
  <rect x="0" y="0" width="1e-40" height="1e-40" fill="#15703a"/>
</svg>"##;
        assert!(render_svg_to_png(subnormal_vb_svg, 64, Some(win)).is_err());
        assert!(render_svg_to_png(subnormal_vb_svg, 64, None).is_err());

        // Uncropped precision check must use resolved user-to-pixel scale:
        // - 4000x4000 viewport with viewBox="100000000 0 32 32" at size=64 has
        //   user_px_per_x=2.0 (~23.8 px f32 error) -> must fail.
        // - 1x1 viewport with viewBox="0 0 100000 100000" at size=64 has
        //   user_px_per_x=0.00064 (~0.008 px f32 error) -> must succeed.
        let uncropped_huge_origin = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="100000000 0 32 32" width="4000" height="4000">
  <rect x="100000001" y="0" width="1" height="32" fill="#15703a"/>
</svg>"##;
        assert!(
            render_svg_to_png(uncropped_huge_origin, 64, None).is_err(),
            "uncropped high-zoom large-origin viewBox must fail f32 precision check"
        );
        let uncropped_small_viewport = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100000 100000" width="1" height="1">
  <rect x="0" y="0" width="100000" height="100000" fill="#15703a"/>
</svg>"##;
        let ok_small = render_svg_to_png(uncropped_small_viewport, 64, None)
            .expect("renderable large viewBox in 1x1 viewport must succeed");
        assert_eq!(png_dimensions(&ok_small), (64, 64));
        assert_ne!(ok_small, blank);
    }

    #[test]
    fn svg_rasterizer_ignores_external_filesystem_images() {
        let tmp =
            std::env::temp_dir().join(format!("schematic_png_hermetic_{}.svg", std::process::id()));
        std::fs::write(
            &tmp,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="#b91c1c"/></svg>"##,
        )
        .expect("write external svg");

        let host_svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">
  <image href="{}" x="0" y="0" width="64" height="64"/>
</svg>"#,
            tmp.display()
        );
        let with_file = render_svg_to_png(&host_svg, 64, None).expect("renders with file");
        let _ = std::fs::remove_file(&tmp);
        let without_file = render_svg_to_png(&host_svg, 64, None).expect("renders without file");
        assert_eq!(
            with_file, without_file,
            "external filesystem <image> references must be ignored"
        );
    }

    #[test]
    fn wide_glyph_legend_does_not_clip_at_right_edge() {
        for sample in ["W".repeat(40), "Ⅷ".repeat(40), "⸻".repeat(40)] {
            let scene = Scene {
                legend: vec![sample.clone()],
                ..Default::default()
            };
            let svg = render_svg(&scene, &SvgOptions::default()).expect("renders wide legend svg");
            let mut usvg_opts = usvg::Options {
                font_family: "Roboto".to_string(),
                ..Default::default()
            };
            usvg_opts.fontdb = Arc::new(bundled_fontdb());
            let tree = usvg::Tree::from_str(&svg, &usvg_opts).expect("parses");
            let w = tree.size().width().ceil() as u32;
            let h = tree.size().height().ceil() as u32;
            let mut pixmap = Pixmap::new(w, h).expect("pixmap");
            pixmap.fill(Color::WHITE);
            resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());

            // Confirm the legend actually drew dark pixels, and that the
            // rightmost 10 pixel columns stay pure white (no clipping).
            let mut any_dark = false;
            for y in 0..h {
                for x in 0..w {
                    let px = pixmap.pixel(x, y).expect("pixel");
                    if px.red() < 240 || px.green() < 240 || px.blue() < 240 {
                        any_dark = true;
                        assert!(
                            x + 10 < w,
                            "wide legend `{sample}` pixel at x={x} clipped within 10 px of right edge w={w}"
                        );
                    }
                }
            }
            assert!(any_dark, "expected rendered pixels for `{sample}` legend");
        }
    }
}
